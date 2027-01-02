//! The settings window: an X11 window of its own, so that a Wayland desktop shows it through
//! `XWayland`, on a thread and a connection that last as long as it is open. The shared session
//! says what happens; here are the events, what the session asks of a window, and the painting.

use std::cell::RefCell;
use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use whirl_app::session::AppState;
use whirl_app::settings::App as _;
use whirl_app::settings_ui::form::{Cmd, Field, Item, Model, Value};
use whirl_app::settings_ui::layout::{self, Column, Frame, Kind, Rect};
use whirl_app::settings_ui::session::{Effect, Keyboard, Pick, Session, Timer, View, Work};
use whirl_app::settings_ui::wheel::keys as wheel_keys;
use whirl_core::editor;
use whirl_render::tiny_skia::Pixmap;
use whirl_render::{Colours, Renderer};
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::properties::{WmHints, WmSizeHints};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

use super::super::x11::{window as wheel_window, x};
use super::super::{desktop, files, portal};
use super::app::LinuxSettings;
use super::draw::{self, DARK, LIGHT, Painter, Part, Ruler, Scene, Type};
use super::field::{Edit, Key};
use super::keys::{self, Keymap};
use super::widgets::{Act, Widgets};

type R<T> = Result<T, Box<dyn Error>>;
type Then = Box<dyn FnOnce() + Send>;

/// The caret is on and off for this long each, and stops after a while without input.
const BLINK: Duration = Duration::from_millis(530);
const BLINKS_FOR: Duration = Duration::from_secs(10);
const DOUBLE_CLICK_MS: u32 = 400;
/// The wheel of the mouse, in rows to a notch.
const NOTCH: i32 = 2;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        _NET_WM_PING,
        _NET_WM_NAME,
        _NET_WM_ICON,
        _NET_WM_PID,
        _NET_ACTIVE_WINDOW,
        CLIPBOARD,
        XdndAware,
        XdndEnter,
        XdndPosition,
        XdndStatus,
        XdndLeave,
        XdndDrop,
        XdndFinished,
        XdndActionCopy,
        XdndSelection,
        URI_LIST: b"text/uri-list",
        WHIRL_DROP,
        TARGETS,
        UTF8_STRING,
        TEXT_PLAIN: b"text/plain;charset=utf-8",
    }
}

mod wheelview;

/// What wakes the window's thread.
enum Msg {
    Event(Event),
    /// The display is gone.
    Gone,
    Work(Work),
    /// The window is asked for again.
    Show,
    /// Show the Add-ons page.
    Addons,
    /// Close, and then do this, unless the person keeps the window.
    Close(Then),
    Picked(Pick, Option<String>),
    Dark(bool),
    Chooser(bool),
}

static OPEN: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

/// Opens the settings, or brings them to the front.
pub fn open(app: AppState) {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(sender) = open.as_ref()
        && sender.send(Msg::Show).is_ok()
    {
        return;
    }
    let (sender, queue) = mpsc::channel();
    *open = Some(sender.clone());
    let started = thread::Builder::new()
        .name("settings".to_owned())
        .spawn(move || run(app, sender, queue));
    if started.is_err() {
        tracing::warn!("settings failed: no thread");
        *open = None;
    }
}

/// Opens the settings on the Add-ons page.
pub fn open_addons(app: AppState) {
    open(app);
    if let Some(sender) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let _ = sender.send(Msg::Addons);
    }
}

/// Calls `then` once nothing of the settings is left to save: at once when they are not open,
/// and not at all when the person goes on editing.
pub fn close(then: Then) {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let then = match open.as_ref() {
        Some(sender) => match sender.send(Msg::Close(then)) {
            Ok(()) => return,
            Err(mpsc::SendError(Msg::Close(then))) => then,
            Err(_) => return,
        },
        None => then,
    };
    drop(open);
    then();
}

fn run(app: AppState, sender: Sender<Msg>, queue: Receiver<Msg>) {
    let began = Instant::now();
    let (then, again) = match Win::new(app.clone(), sender) {
        Ok(mut win) => {
            tracing::info!("settings window made");
            win.run(&queue, began);
            win.end()
        }
        Err(e) => {
            tracing::warn!("settings failed: {e}");
            (Vec::new(), false)
        }
    };
    // What came while the window went is not lost.
    let (mut then, mut again) = (then, again);
    {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        *open = None;
        for msg in queue.try_iter() {
            match msg {
                Msg::Show => again = true,
                Msg::Close(more) => then.push(more),
                _ => {}
            }
        }
    }
    drop(queue);
    // SAFETY: gives the freed pages back to the system.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
    tracing::info!("settings closed");
    if then.is_empty() {
        if again {
            open(app);
        }
    } else {
        then.into_iter().for_each(|f| f());
    }
}

/// What has the keyboard.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Zone {
    /// Undo, Reload, Keep editing, Close without saving.
    Top(usize),
    /// The list on the left, the row of new items, the panel.
    Column(usize),
    Wheel,
}

/// The Tab order.
const ZONES: [Zone; 8] = [
    Zone::Top(0),
    Zone::Top(1),
    Zone::Top(2),
    Zone::Top(3),
    Zone::Column(0),
    Zone::Wheel,
    Zone::Column(1),
    Zone::Column(2),
];

/// What the held mouse button is doing.
#[derive(Clone, Copy)]
enum Hold {
    Text(usize, usize),
    Step(usize, usize, usize),
    Scroll(usize),
}

struct Win {
    conn: Arc<RustConnection>,
    reader: Option<JoinHandle<()>>,
    window: Window,
    root: Window,
    gc: Gcontext,
    depth: u8,
    atoms: Atoms,
    ibeam: Cursor,
    keymap: Keymap,
    sender: Sender<Msg>,
    app: AppState,
    settings: Arc<LinuxSettings>,
    session: Session,
    view: View,
    frame: Frame,
    columns: [Column; 3],
    widgets: [Widgets; 3],
    renderer: Renderer,
    editing: wheelview::Editing,
    size: (i32, i32),
    scale: f32,
    dark: bool,
    /// The desktop has a file chooser.
    chooser: bool,
    zone: Zone,
    /// Rings show once the keyboard is in use.
    rings: bool,
    focused: bool,
    hover: Option<(usize, usize)>,
    hold: Option<Hold>,
    /// The time and place of the last click, and how many came there.
    clicked: (u32, i16, i16, u32),
    /// A dead key that waits for its letter.
    dead: Option<u32>,
    /// What Whirl has on the primary selection.
    primary: String,
    /// What was copied, where this window holds the clipboard itself.
    copied: String,
    save_at: Option<Instant>,
    blink_at: Option<Instant>,
    typed_at: Instant,
    caret: bool,
    /// A file dialog is open.
    modal: bool,
    /// The view is not what the session says, and the screen not what the view says.
    stale: bool,
    dirty: bool,
    /// What is on the window, rows of blue, green, red and a spare byte.
    pixels: Vec<u8>,
    /// What waits for the window to close.
    then: Vec<Then>,
    again: bool,
    done: bool,
    #[cfg(feature = "e2e")]
    reported: String,
}

fn empty_view() -> View {
    View {
        title: String::new(),
        status: "",
        banner: String::new(),
        reload: false,
        asking: false,
        undo: None,
        wheels: false,
        nav: Vec::new(),
        tray: Vec::new(),
        panel: Vec::new(),
        rows: Vec::new(),
        row: 0,
        hint: String::new(),
        announce: None,
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// The class by which a `.desktop` file's windows go, else the name of its program.
fn program_of(path: PathBuf) -> PathBuf {
    if path.extension().is_none_or(|e| e != "desktop") {
        return path;
    }
    let class = desktop::text(&path)
        .and_then(|text| desktop::value(&text, "StartupWMClass").map(str::to_owned));
    let program = || desktop::from_file(&path).and_then(|entry| entry.exec.into_iter().next());
    class.or_else(program).map_or(path.clone(), PathBuf::from)
}

fn put_icon(conn: &RustConnection, window: Window, atom: Atom, renderer: &mut Renderer) -> R<()> {
    const SIDE: u32 = 48;
    let amber = whirl_app::look::rgb(0xf0b429);
    let surface = renderer.glyph("lib:app-window", SIDE, amber, false);
    let Some(pixels) = surface.as_ref().and_then(|s| s.pixmap()) else {
        return Ok(());
    };
    let mut words = vec![SIDE, SIDE];
    words.extend(pixels.pixels().iter().map(|p| {
        let c = p.demultiply();
        u32::from_be_bytes([c.alpha(), c.red(), c.green(), c.blue()])
    }));
    conn.change_property32(PropMode::REPLACE, window, atom, AtomEnum::CARDINAL, &words)?;
    Ok(())
}

impl Win {
    fn new(app: AppState, sender: Sender<Msg>) -> R<Self> {
        // For the clipboard and the list of running programs.
        if !x::ready() {
            return Err("no X display".into());
        }
        let (conn, screen) = x11rb::connect(None)?;
        let conn = Arc::new(conn);
        let screen = &conn.setup().roots[screen];
        let (root, depth, visual) = (screen.root, screen.root_depth, screen.root_visual);
        let (wide, high) = (screen.width_in_pixels, screen.height_in_pixels);
        let atoms = Atoms::new(&*conn)?.reply()?;
        let keymap = Keymap::read(&conn)?;
        let scale = wheel_window::scale() as f32;
        let px = |v: f32| (v * scale).round() as i32;
        let width = px(960.0).min(wide.into());
        let height = px(640.0).min(high.into());
        let window = conn.generate_id()?;
        let events = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::LEAVE_WINDOW
            | EventMask::FOCUS_CHANGE;
        let at = |all: u16, size: i32| ((i32::from(all) - size) / 2).max(0) as i16;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            at(wide, width),
            at(high, height),
            width as u16,
            height as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .event_mask(events)
                .background_pixel(DARK.background),
        )?
        .check()?;
        let text = |property: Atom, kind: Atom, value: &[u8]| {
            conn.change_property8(PropMode::REPLACE, window, property, kind, value)
                .map(drop)
        };
        let class = AtomEnum::WM_CLASS.into();
        text(class, AtomEnum::STRING.into(), b"whirl-settings\0Whirl\0")?;
        let title = b"Whirl settings";
        text(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into(), title)?;
        text(atoms._NET_WM_NAME, atoms.UTF8_STRING, title)?;
        let machine = AtomEnum::WM_CLIENT_MACHINE.into();
        let host = std::fs::read("/proc/sys/kernel/hostname").unwrap_or_default();
        text(machine, AtomEnum::STRING.into(), host.trim_ascii_end())?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            atoms._NET_WM_PID,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            atoms.WM_PROTOCOLS,
            AtomEnum::ATOM,
            &[atoms.WM_DELETE_WINDOW, atoms._NET_WM_PING],
        )?;
        let mut size = WmSizeHints::new();
        size.min_size = Some((
            px(860.0).min(wide.into()),
            px(600.0).min(i32::from(high) - px(48.0)),
        ));
        size.set_normal_hints(&*conn, window)?;
        let mut hints = WmHints::new();
        hints.input = Some(true);
        hints.set(&*conn, window)?;
        wheelview::prepare(&conn, window, &atoms)?;
        let font = conn.generate_id()?;
        conn.open_font(font, b"cursor")?;
        let ibeam = conn.generate_id()?;
        // XC_xterm, black with a white edge.
        conn.create_glyph_cursor(ibeam, font, font, 152, 153, 0, 0, 0, 0xffff, 0xffff, 0xffff)?;
        conn.close_font(font)?;
        let gc = conn.generate_id()?;
        conn.create_gc(gc, window, &CreateGCAux::new())?;

        let mut renderer = Renderer::new();
        renderer.own_dir = files::icons();
        renderer.pictures_dir = files::icons();
        put_icon(&conn, window, atoms._NET_WM_ICON, &mut renderer)?;

        let settings = Arc::new(LinuxSettings(app.clone()));
        let to_window = sender.clone();
        let session = Session::new(
            settings.clone(),
            Arc::new(move |work| {
                // Only fails once the window is gone.
                let _ = to_window.send(Msg::Work(work));
            }),
        );
        let reader = {
            let (conn, sender) = (conn.clone(), sender.clone());
            thread::spawn(move || {
                loop {
                    match conn.wait_for_event() {
                        Ok(Event::DestroyNotify(e)) if e.window == window => break,
                        Ok(event) => {
                            if sender.send(Msg::Event(event)).is_err() {
                                break;
                            }
                        }
                        Err(_) => {
                            let _ = sender.send(Msg::Gone);
                            break;
                        }
                    }
                }
            })
        };
        let now = Instant::now();
        let mut win = Self {
            conn,
            reader: Some(reader),
            window,
            root,
            gc,
            depth,
            atoms,
            ibeam,
            keymap,
            sender,
            app,
            settings,
            session,
            view: empty_view(),
            frame: Frame::default(),
            columns: Default::default(),
            widgets: Default::default(),
            renderer,
            editing: wheelview::Editing::default(),
            size: (width, height),
            scale,
            dark: true,
            chooser: false,
            zone: Zone::Wheel,
            rings: false,
            focused: false,
            hover: None,
            hold: None,
            clicked: (0, 0, 0, 0),
            dead: None,
            primary: String::new(),
            copied: String::new(),
            save_at: None,
            blink_at: None,
            typed_at: now,
            caret: true,
            modal: false,
            stale: true,
            dirty: true,
            pixels: Vec::new(),
            then: Vec::new(),
            again: false,
            done: false,
            #[cfg(feature = "e2e")]
            reported: String::new(),
        };
        win.load();
        win.ask_desktop();
        win.conn.map_window(window)?;
        win.conn.flush()?;
        Ok(win)
    }

    /// What the desktop has to say, asked off this thread.
    fn ask_desktop(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            let _ = sender.send(Msg::Dark(portal::prefers_dark()));
            let _ = sender.send(Msg::Chooser(portal::has_chooser()));
        });
    }

    fn run(&mut self, queue: &Receiver<Msg>, began: Instant) {
        let mut first = true;
        while !self.done {
            if self.stale {
                self.refresh();
            }
            // Painted once all that waits is taken in.
            let mut next = queue.try_recv().ok();
            if next.is_none() {
                if self.dirty {
                    self.paint();
                    if std::mem::take(&mut first) {
                        tracing::info!("settings open ms={}", began.elapsed().as_millis());
                    }
                }
                let _ = self.conn.flush();
                let at = [
                    self.save_at,
                    self.blink_at,
                    self.editing.rest_at,
                    self.editing.frame_at,
                ]
                .into_iter()
                .flatten()
                .min();
                next = match at {
                    Some(at) => {
                        match queue.recv_timeout(at.saturating_duration_since(Instant::now())) {
                            Ok(msg) => Some(msg),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    None => match queue.recv() {
                        Ok(msg) => Some(msg),
                        Err(_) => break,
                    },
                };
            }
            if let Some(msg) = next {
                self.message(msg);
            }
            self.timers();
        }
    }

    fn end(&mut self) -> (Vec<Then>, bool) {
        let effects = self.session.destroy();
        self.perform(effects);
        // The reader ends at the notice of this.
        let _ = self.conn.destroy_window(self.window);
        let _ = self.conn.flush();
        if let Some(reader) = self.reader.take()
            && reader.join().is_err()
        {
            tracing::warn!("settings reader failed");
        }
        (std::mem::take(&mut self.then), self.again)
    }

    fn message(&mut self, msg: Msg) {
        match msg {
            Msg::Event(event) => self.event(event),
            Msg::Gone => {
                let effects = self.session.shutdown();
                self.perform(effects);
                self.done = true;
            }
            Msg::Work(work) => {
                let effects = self.session.work(work);
                self.perform(effects);
            }
            Msg::Show => {
                self.raise();
                if !self.modal {
                    let effects = self.session.shown_again();
                    self.perform(effects);
                }
            }
            Msg::Addons => {
                let effects = self.session.press(Cmd::Addons);
                self.perform(effects);
            }
            Msg::Close(then) => {
                self.then.push(then);
                if self.modal {
                    // Nobody can be asked under a file dialog.
                    let effects = self.session.shutdown();
                    self.perform(effects);
                    self.done = true;
                } else {
                    self.close_request();
                }
            }
            Msg::Picked(then, path) => {
                self.modal = false;
                let effects = self.session.picked(then, path);
                self.perform(effects);
                self.stale = true;
            }
            Msg::Dark(dark) => {
                self.dirty |= dark != self.dark;
                self.dark = dark;
            }
            Msg::Chooser(chooser) => {
                self.stale |= chooser != self.chooser;
                self.chooser = chooser;
            }
        }
    }

    fn timers(&mut self) {
        let now = Instant::now();
        self.wheel_timers(now);
        if self.save_at.is_some_and(|at| at <= now) {
            self.save_at = None;
            let effects = self.session.timer(Timer::Save);
            self.perform(effects);
        }
        if self.blink_at.is_some_and(|at| at <= now) {
            let on = now.duration_since(self.typed_at) < BLINKS_FOR;
            self.caret = !on || !self.caret;
            self.blink_at = on.then(|| now + BLINK);
            self.dirty = true;
        }
    }

    /// Something was typed or clicked: the caret shows, and blinks for a while.
    fn touched(&mut self) {
        self.typed_at = Instant::now();
        self.caret = true;
        self.blink_at = None;
        self.dirty = true;
    }

    fn load(&mut self) {
        let downloads = self.settings.downloads();
        let effects = self.session.load(downloads);
        self.perform(effects);
        self.stale = true;
    }

    fn perform(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Refresh | Effect::Progress => self.stale = true,
                Effect::Start(Timer::Save, ms) => {
                    self.save_at = Some(Instant::now() + Duration::from_millis(ms.into()));
                }
                Effect::Stop(Timer::Save) => self.save_at = None,
                Effect::PickPath { folder, then } => self.pick(folder, then),
                Effect::PasteSvg => {
                    let text = self.selected(false);
                    let effects = self.session.pasted(text);
                    self.perform(effects);
                }
                Effect::ListPrograms => {
                    let programs = self.settings.programs();
                    let effects = self.session.programs(programs);
                    self.perform(effects);
                }
                Effect::RemoveIcon(name) => {
                    if let Some(editing) = self.session.editing() {
                        let removed = self.settings.remove_icon(&name, &editing);
                        let effects = self.session.icon_removed(removed);
                        self.perform(effects);
                    }
                }
                Effect::Load => self.load(),
                Effect::PanelLeft(page) => {
                    // The old column is still there: it is made again at the refresh.
                    let left = self.widgets[2].scroll();
                    let to = self.session.panel_scrolled(page, left);
                    self.widgets[2].set_scroll(to);
                    self.stale = true;
                }
                Effect::FocusKeep => {
                    self.refresh();
                    self.blur();
                    self.zone = Zone::Top(2);
                    self.rings = true;
                    self.raise();
                }
                Effect::FocusWheel => {
                    self.blur();
                    self.zone = Zone::Wheel;
                    self.stale = true;
                }
                Effect::Kept => {
                    if !self.then.is_empty() {
                        self.then.clear();
                        self.app.set_quitting(false);
                    }
                }
                Effect::Discard | Effect::Close => self.done = true,
                Effect::CloseRequest => self.close_request(),
            }
        }
    }

    fn close_request(&mut self) {
        // Not under a dialog: the answer would find no window.
        if self.modal {
            return;
        }
        self.hold = None;
        let effects = self.session.close_request();
        self.perform(effects);
    }

    fn pick(&mut self, folder: bool, then: Pick) {
        if self.modal {
            return;
        }
        self.modal = true;
        let parent = format!("x11:{:x}", self.window);
        let sender = self.sender.clone();
        thread::spawn(move || {
            let found = portal::pick_path(&parent, folder);
            let found = match then {
                Pick::Program => found.map(program_of),
                _ => found,
            };
            let path = found.and_then(|p| p.into_os_string().into_string().ok());
            let _ = sender.send(Msg::Picked(then, path));
        });
    }

    fn raise(&self) {
        let _ = self.conn.map_window(self.window);
        let message = ClientMessageEvent::new(
            32,
            self.window,
            self.atoms._NET_ACTIVE_WINDOW,
            [2, CURRENT_TIME, 0, 0, 0],
        );
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, mask, message);
    }

    fn blur(&mut self) {
        self.widgets.iter_mut().for_each(Widgets::blur);
    }

    /// Brings the view, the places and the controls in line with the session.
    fn refresh(&mut self) {
        self.stale = false;
        self.dirty = true;
        let mut view = self.session.view();
        if !self.chooser {
            without_chooser(&mut view.panel);
        }
        let size = self.size;
        let ruler = Ruler {
            text: RefCell::new(Type {
                renderer: &mut self.renderer,
                scale: self.scale,
            }),
        };
        let frame =
            |tray| layout::frame(size, view.wheels, &view.banner, view.asking, tray, &ruler);
        let mut at = frame(0);
        let nav = layout::column(Kind::Nav, &view.nav, at.nav.w, at.nav.h, &ruler);
        let mut tray = Column::default();
        if view.wheels {
            let tall = (400.0 * self.scale) as i32;
            tray = layout::column(Kind::Tray, &view.tray, at.tray.w, tall, &ruler);
            at = frame(tray.height);
            tray = layout::column(Kind::Tray, &view.tray, at.tray.w, at.tray.h, &ruler);
        }
        let panel = layout::column(Kind::Panel, &view.panel, at.panel.w, at.panel.h, &ruler);
        let columns = [nav, tray, panel];
        let areas = [at.nav, at.tray, at.panel];
        let items = [&view.nav, &view.tray, &view.panel];
        for i in 0..3 {
            self.widgets[i].sync(items[i], &columns[i], &ruler, areas[i].h);
        }
        self.columns = columns;
        self.frame = at;
        self.view = view;
        self.draw_wheel_again();
        self.draw_preview(self.frame.panel.w);
        let gone = match self.zone {
            Zone::Top(i) => !self.top(i),
            Zone::Wheel => !self.view.wheels,
            Zone::Column(i) => self.widgets[i].focused().is_none(),
        };
        if gone {
            // As on Windows: the wheel, else the first control there is.
            if self.view.wheels {
                self.zone = Zone::Wheel;
            } else {
                self.zone = Zone::Column(0);
                self.widgets[0].focus_next(false);
            }
        }
        #[cfg(feature = "e2e")]
        self.report();
    }

    /// Whether the button of the top is there to be pressed.
    fn top(&self, i: usize) -> bool {
        match i {
            0 => self.view.undo == Some(true),
            1 => self.view.reload,
            _ => self.view.asking,
        }
    }

    fn top_rect(&self, i: usize) -> Rect {
        [
            self.frame.undo,
            self.frame.reload,
            self.frame.keep,
            self.frame.discard,
        ][i]
    }

    fn press_top(&mut self, i: usize) {
        match i {
            0 => {
                let effects = self.session.undo();
                self.perform(effects);
            }
            1 => self.load(),
            2 => {
                let effects = self.session.keep_editing();
                self.perform(effects);
            }
            _ => self.done = true,
        }
    }

    fn area(&self, i: usize) -> Rect {
        [self.frame.nav, self.frame.tray, self.frame.panel][i]
    }

    fn items(&self, i: usize) -> &[Item] {
        [&self.view.nav, &self.view.tray, &self.view.panel][i]
    }

    /// The column and item with the keyboard.
    fn item(&self) -> Option<(usize, usize)> {
        match self.zone {
            Zone::Column(i) => self.widgets[i].focused().map(|item| (i, item)),
            _ => None,
        }
    }

    /// The field that has the keyboard.
    fn edit(&self) -> Option<Field> {
        let (column, item) = self.item()?;
        match self.items(column).get(item) {
            Some(Item::Edit { field, .. }) => Some(*field),
            _ => None,
        }
    }

    /// Does what moves the keyboard, and tells the session of a field that was left.
    fn moving(&mut self, f: impl FnOnce(&mut Self)) {
        let before = self.edit();
        f(self);
        #[cfg(feature = "e2e")]
        tracing::info!("settings focus {:?} {:?}", self.zone, self.item());
        if before.is_some() && before != self.edit() && !self.done {
            let effects = self.session.field_left(Keyboard::Ours(self.edit()));
            self.perform(effects);
        }
        self.dirty = true;
    }

    fn tab(&mut self, back: bool) {
        if let Zone::Column(i) = self.zone
            && self.widgets[i].focus_next(back)
        {
            return;
        }
        let mut at = ZONES.iter().position(|&z| z == self.zone).unwrap_or(0);
        for _ in 0..ZONES.len() {
            at = (at + if back { ZONES.len() - 1 } else { 1 }) % ZONES.len();
            let there = match ZONES[at] {
                Zone::Top(i) => self.top(i),
                Zone::Wheel => self.view.wheels,
                Zone::Column(i) => {
                    self.blur();
                    (i != 1 || self.view.wheels) && self.widgets[i].focus_next(back)
                }
            };
            if there {
                self.zone = ZONES[at];
                if !matches!(self.zone, Zone::Column(_)) {
                    self.blur();
                }
                return;
            }
        }
    }

    fn change(&mut self, field: Field, value: Value) {
        let effects = self.session.change(field, value);
        self.perform(effects);
    }

    fn model(&mut self, change: impl FnOnce(&mut Model)) {
        let effects = self.session.edit(change);
        self.perform(effects);
    }

    /// The text of the field with the keyboard.
    fn value(&self) -> Option<String> {
        let (column, item) = self.item()?;
        self.widgets[column].field(item).map(|f| f.text.clone())
    }

    /// Does what a control of column `column` says.
    fn act(&mut self, column: usize, act: Act) {
        self.dirty = true;
        match act {
            Act::None => {}
            Act::Press(cmd) => {
                let effects = self.session.press(cmd);
                self.perform(effects);
            }
            Act::Check(field, on) => self.change(field, Value::Index(usize::from(on))),
            Act::Choose(field, mut at) => {
                // Without a chooser its line is not in the list.
                if field == Field::OutputFolder && !self.chooser && at >= 2 {
                    at += 1;
                }
                self.change(field, Value::Index(at));
                self.stale = true;
            }
            Act::Text(field, edit) => match edit {
                Edit::None => {}
                Edit::Changed => {
                    if let Some(text) = self.value() {
                        self.change(field, Value::Text(text));
                    }
                }
                Edit::Copy(text) => self.copy(text),
                Edit::Cut(cut) => {
                    self.copy(cut.clone());
                    if let Some(text) = self.value() {
                        self.change(field, Value::Text(text));
                    }
                }
                Edit::Paste => self.paste(false),
            },
            Act::Pick(grid, at) => {
                if let Some(name) = self.icon_of(column, grid, at) {
                    self.model(|m| m.pick_icon(&name));
                }
            }
            Act::Select(step) => self.change(Field::Steps, Value::Index(step)),
            Act::MoveStep { from, to } => self.model(|m| m.move_step(from, to)),
            Act::Forget(at) => {
                if let Some(name) = self.icon_of(column, Field::OwnGrid, at) {
                    let effects = self.session.forget_icon(&name);
                    self.perform(effects);
                }
            }
        }
    }

    /// The icon in place `at` of the grid `grid`.
    fn icon_of(&self, column: usize, grid: Field, at: usize) -> Option<String> {
        self.items(column).iter().find_map(|item| match item {
            Item::Grid { field, icons, .. } if *field == grid => {
                icons.get(at).map(|icon| icon.name.clone())
            }
            _ => None,
        })
    }

    /// The text of a selection, the clipboard or the primary one.
    fn selected(&self, primary: bool) -> String {
        let x = x::get();
        let selection = if primary {
            AtomEnum::PRIMARY.into()
        } else {
            x.atoms.CLIPBOARD
        };
        // Asked of itself, this thread would wait for itself.
        if x.owner(selection) == self.window {
            let held = if primary { &self.primary } else { &self.copied };
            return held.clone();
        }
        let bytes = x.selection(selection, x.atoms.UTF8_STRING);
        String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
    }

    fn paste(&mut self, primary: bool) {
        if self.edit().is_none() {
            return;
        }
        let text = self.selected(primary);
        if let Some((column, _)) = self.item()
            && !text.is_empty()
        {
            let act = self.widgets[column].text(&text);
            self.act(column, act);
        }
    }

    /// What is marked in a field is the primary selection, as Linux users expect.
    fn own_primary(&mut self) {
        let marked = self.item().and_then(|(column, item)| {
            let field = self.widgets[column].field(item)?;
            let range = field.selection();
            (!range.is_empty()).then(|| field.text[range].to_owned())
        });
        if let Some(text) = marked
            && text != self.primary
        {
            self.primary = text;
            let _ =
                self.conn
                    .set_selection_owner(self.window, AtomEnum::PRIMARY.into(), CURRENT_TIME);
        }
    }

    /// By the wheel's connection, which keeps it after this window has gone. On Wayland there
    /// is no wheel window to own it and nobody reads that connection, so this one does.
    fn copy(&mut self, text: String) {
        let x = x::get();
        let done = if x.wheel() == NONE {
            self.copied = text;
            self.conn
                .set_selection_owner(self.window, self.atoms.CLIPBOARD, CURRENT_TIME)
                .is_ok()
        } else {
            x.set_clipboard(&text).is_ok()
        };
        if !done {
            tracing::warn!("nothing copied");
        }
    }

    fn give_selection(&self, e: &SelectionRequestEvent) {
        let a = &self.atoms;
        let property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        let held = if e.selection == a.CLIPBOARD {
            &self.copied
        } else {
            &self.primary
        };
        let text = [a.UTF8_STRING, a.TEXT_PLAIN, AtomEnum::STRING.into()];
        let given = if e.target == a.TARGETS {
            let all = [a.TARGETS, text[0], text[1], text[2]];
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    AtomEnum::ATOM,
                    &all,
                )
                .is_ok()
        } else if text.contains(&e.target) {
            self.conn
                .change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    e.target,
                    held.as_bytes(),
                )
                .is_ok()
        } else {
            false
        };
        let note = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: if given { property } else { NONE },
        };
        let _ = self
            .conn
            .send_event(false, e.requestor, EventMask::NO_EVENT, note);
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Expose(e) if e.count == 0 => self.put(0, self.size.1),
            Event::ConfigureNotify(e) => {
                let size = (i32::from(e.width), i32::from(e.height));
                if e.window == self.window && size != self.size {
                    self.size = size;
                    self.pixels = Vec::new();
                    self.stale = true;
                }
            }
            Event::SelectionNotify(e) => self.drop_data(&e),
            Event::ClientMessage(e) if e.type_ != self.atoms.WM_PROTOCOLS => self.xdnd(&e),
            Event::ClientMessage(e) if e.type_ == self.atoms.WM_PROTOCOLS => {
                let data = e.data.as_data32();
                if data[0] == self.atoms.WM_DELETE_WINDOW {
                    self.close_request();
                } else if data[0] == self.atoms._NET_WM_PING {
                    let mut pong = e;
                    pong.window = self.root;
                    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
                    let _ = self.conn.send_event(false, self.root, mask, pong);
                }
            }
            Event::FocusIn(_) => {
                self.focused = true;
                self.touched();
                self.ask_desktop();
            }
            Event::FocusOut(_) => {
                self.focused = false;
                self.editing.down = None;
                self.caret = true;
                self.blink_at = None;
                self.dirty = true;
            }
            Event::MappingNotify(_) | Event::XkbNewKeyboardNotify(_) | Event::XkbMapNotify(_) => {
                if let Ok(keymap) = Keymap::read(&self.conn) {
                    self.keymap = keymap;
                }
            }
            Event::SelectionRequest(e) => self.give_selection(&e),
            Event::SelectionClear(e) if e.selection == self.atoms.CLIPBOARD => self.copied.clear(),
            Event::SelectionClear(_) => self.primary.clear(),
            Event::KeyPress(e) if !self.modal => {
                self.touched();
                let repeated = self.editing.down.replace(e.detail) == Some(e.detail);
                self.moving(|win| win.key(e.detail, u16::from(e.state), repeated));
                self.own_primary();
            }
            Event::KeyRelease(e) => {
                if self.editing.down == Some(e.detail) {
                    self.editing.down = None;
                }
            }
            Event::ButtonPress(e) if !self.modal => {
                self.touched();
                let near = e.time.wrapping_sub(self.clicked.0) < DOUBLE_CLICK_MS
                    && (e.event_x - self.clicked.1).abs() < 5
                    && (e.event_y - self.clicked.2).abs() < 5;
                let count = if near && e.detail == 1 {
                    self.clicked.3 + 1
                } else {
                    1
                };
                self.clicked = (e.time, e.event_x, e.event_y, count);
                let at = (i32::from(e.event_x), i32::from(e.event_y));
                let shift = u16::from(e.state) & 1 != 0;
                self.moving(|win| win.button(e.detail, at, shift, count));
            }
            Event::ButtonRelease(e) if e.detail == 1 => {
                let at = (i32::from(e.event_x), i32::from(e.event_y));
                self.release(at);
            }
            Event::MotionNotify(e) => {
                self.motion((i32::from(e.event_x), i32::from(e.event_y)));
            }
            Event::LeaveNotify(_) => {
                self.dirty |= self.hover.take().is_some();
            }
            _ => {}
        }
    }

    fn key(&mut self, code: u8, state: u16, repeated: bool) {
        let sym = self.keymap.sym(code, state);
        // Shift and its like, and the keys that change the layout.
        if matches!(sym, 0 | 0xffe1..=0xffee | 0xfe01..=0xfe0f | 0xff7e | 0xff7f) {
            return;
        }
        let [shift, ctrl, alt, windows] = [1, 4, 8, 0x40].map(|bit| state & bit != 0);
        self.rings = true;
        let (tab, back_tab, escape) = (sym == 0xff09, sym == 0xfe20, sym == 0xff1b);
        // A recorder takes every key but the ones that leave it.
        if let Some(field @ (Field::Shortcut | Field::Keys | Field::StepKeys(_))) = self.edit() {
            if tab || back_tab {
                self.tab(back_tab || shift);
            } else if escape {
                self.tab(false);
            } else {
                let (scan, extended) = keys::scan(code);
                if let Some(name) = editor::key_code(scan, extended) {
                    let mods = [ctrl, alt, shift, windows];
                    let effects = self.session.record(field, mods, &name);
                    self.perform(effects);
                }
            }
            return;
        }
        if tab || back_tab {
            self.dead = None;
            return self.tab(back_tab || shift);
        }
        if keys::is_dead(sym) {
            self.dead = Some(sym);
            return;
        }
        let open = self
            .item()
            .is_some_and(|(column, _)| self.widgets[column].popup().is_some());
        if escape && !open {
            if self.cancel_drag() {
                return;
            }
            if self.dead.take().is_none() {
                self.hold = None;
                let effects = self.session.escape();
                self.perform(effects);
            }
            return;
        }
        let letter = self.keymap.letter(code);
        if ctrl && !alt && !windows && !shift && letter == Some('z') {
            let effects = self.session.undo();
            return self.perform(effects);
        }
        // The other keys for the clipboard.
        let insert = sym == 0xff63 || sym == 0xff9e;
        let delete = sym == 0xffff || sym == 0xff9f;
        let key = if insert && ctrl {
            Some((Key::Letter('c'), true))
        } else if insert && shift {
            Some((Key::Letter('v'), true))
        } else if delete && shift {
            Some((Key::Letter('x'), true))
        } else if ctrl {
            letter
                .map(|c| (Key::Letter(c), true))
                .or_else(|| keys::named(sym).map(|k| (k, true)))
        } else {
            keys::named(sym).map(|k| (k, false))
        };
        let typed = (!ctrl && !alt && !windows)
            .then(|| keys::char_of(sym))
            .flatten();
        match self.zone {
            Zone::Top(i) => {
                if matches!(key, Some((Key::Enter | Key::Space, _))) {
                    self.press_top(i);
                }
            }
            Zone::Wheel => {
                let number = match key {
                    Some((Key::Enter, _)) => wheel_keys::ENTER,
                    Some((Key::Left, _)) => wheel_keys::LEFT,
                    Some((Key::Up, _)) => wheel_keys::UP,
                    Some((Key::Right, _)) => wheel_keys::RIGHT,
                    Some((Key::Down, _)) => wheel_keys::DOWN,
                    Some((Key::Home, _)) => wheel_keys::HOME,
                    // A key held down deletes one item, not the wheel.
                    Some((Key::Delete, _)) if !repeated => wheel_keys::DELETE,
                    Some((Key::PageUp, _)) => wheel_keys::PAGE_UP,
                    Some((Key::PageDown, _)) => wheel_keys::PAGE_DOWN,
                    Some((Key::Letter('d'), _)) => wheel_keys::D,
                    _ => return,
                };
                let effects = self.session.key(number, ctrl);
                self.perform(effects);
            }
            Zone::Column(column) => {
                let edit = self.edit().is_some();
                // In a field, Space is text like any other.
                if let Some(c) = typed
                    && (edit || key.is_none())
                {
                    let text = match self.dead.take() {
                        Some(dead) => keys::compose(dead, c),
                        None => c.to_string(),
                    };
                    let act = self.widgets[column].text(&text);
                    return self.act(column, act);
                }
                let Some((mut key, ctrl_key)) = key else {
                    return;
                };
                let turned = self.value().is_some_and(|text| draw::right_to_left(&text));
                key = match key {
                    Key::Left if turned => Key::Right,
                    Key::Right if turned => Key::Left,
                    other => other,
                };
                let act = self.widgets[column].key(key, shift, ctrl_key);
                let entered = key == Key::Enter
                    && edit
                    && matches!(act, Act::None | Act::Text(_, Edit::None));
                self.act(column, act);
                if entered {
                    let effects = self.session.enter_field();
                    self.perform(effects);
                }
            }
        }
    }

    /// The column at a point of the window, and the point in it.
    fn column_at(&self, (x, y): (i32, i32)) -> Option<(usize, i32, i32)> {
        (0..3)
            .filter(|&i| i != 1 || self.view.wheels)
            .find(|&i| inside(self.area(i), x, y))
            .map(|i| (i, x - self.area(i).x, y - self.area(i).y))
    }

    /// The column with an open list, where that list is, and how a point of the window is one of
    /// the column's for it.
    fn popup(&self) -> Option<(usize, Rect, i32, i32)> {
        (0..3).find_map(|i| {
            let open = self.widgets[i].popup()?;
            let area = self.area(i);
            let at = draw::popup_rect(open.rect, area, self.size.1);
            Some((i, at, area.x, at.y - open.rect.y))
        })
    }

    /// The place in a field's text that a point of the window is at.
    fn caret_at(&mut self, column: usize, item: usize, (x, y): (i32, i32)) -> Option<usize> {
        let area = self.area(column);
        let place = self.columns[column]
            .places
            .iter()
            .find(|p| p.item == item && !p.beside)?;
        let widgets = &self.widgets[column];
        let room = Rect {
            y: place.rect.y - widgets.scroll(),
            ..place.rect
        };
        let focused = widgets.focused() == Some(item);
        let mut text = Type {
            renderer: &mut self.renderer,
            scale: self.scale,
        };
        let field = widgets.field(item)?;
        let at = (x - area.x, y - area.y);
        Some(draw::caret_at(&mut text, field, room, focused, at))
    }

    fn button(&mut self, button: u8, at: (i32, i32), shift: bool, count: u32) {
        let (x, y) = at;
        self.rings = false;
        self.dead = None;
        if matches!(button, 4 | 5) {
            let rows = if button == 4 { -NOTCH } else { NOTCH };
            if let Some((i, list, left, moved)) = self.popup()
                && inside(list, x, y)
            {
                let area = self.area(i);
                self.widgets[i].wheel(x - left, y - area.y - (moved - area.y), rows);
            } else if let Some((i, lx, ly)) = self.column_at(at) {
                self.widgets[i].wheel(lx, ly, rows);
            }
            return;
        }
        if let Some((i, list, left, moved)) = self.popup() {
            // A click beside the open list only closes it.
            let act = if inside(list, x, y) && button == 1 {
                self.widgets[i].click(x - left, y - moved)
            } else {
                self.widgets[i].click(-1, -1)
            };
            return self.act(i, act);
        }
        if button == 1 {
            self.cancel_drag();
            if let Some(i) = (0..4).find(|&i| self.top(i) && inside(self.top_rect(i), x, y)) {
                self.blur();
                self.zone = Zone::Top(i);
                return self.press_top(i);
            }
            if self.press_canvas(at) {
                return;
            }
        }
        let Some((column, lx, ly)) = self.column_at(at) else {
            return;
        };
        let area = self.area(column);
        let bar = (10.0 * self.scale) as i32;
        if button == 1 && lx >= area.w - bar && self.columns[column].height > area.h {
            self.hold = Some(Hold::Scroll(column));
            return self.motion(at);
        }
        if button == 3 {
            if let Some((item, cell)) = self.widgets[column].cell_at(lx, ly)
                && matches!(
                    self.items(column).get(item),
                    Some(Item::Grid {
                        field: Field::OwnGrid,
                        ..
                    })
                )
            {
                self.act(column, Act::Forget(cell));
            }
            return;
        }
        let Some(item) = self.widgets[column].hit(lx, ly) else {
            return;
        };
        for (i, widgets) in self.widgets.iter_mut().enumerate() {
            if i != column {
                widgets.blur();
            }
        }
        self.zone = Zone::Column(column);
        let act = self.widgets[column].click(lx, ly);
        if button == 1
            && column == 1
            && let Some(Item::Button {
                cmd: Cmd::Add(tile),
                ..
            }) = self.items(column).get(item)
        {
            let tile = *tile;
            return self.press_tile(tile, at);
        }
        match self.items(column).get(item) {
            Some(Item::Edit { .. }) => {
                if let Some(caret) = self.caret_at(column, item, at) {
                    let widgets = &mut self.widgets[column];
                    match count {
                        2 => widgets.select(item, caret, false),
                        3.. => widgets.select(item, caret, true),
                        _ => widgets.pointer(item, caret, shift),
                    }
                }
                if button == 2 {
                    self.paste(true);
                } else if button == 1 && count == 1 {
                    self.hold = Some(Hold::Text(column, item));
                }
            }
            Some(Item::Steps { .. }) if button == 1 => {
                if let Act::Select(from) = act {
                    self.hold = Some(Hold::Step(column, item, from));
                }
                self.act(column, act);
            }
            _ if button == 1 => self.act(column, act),
            _ => {}
        }
    }

    fn motion(&mut self, at: (i32, i32)) {
        if self.drag_to(at) {
            return;
        }
        match self.hold {
            Some(Hold::Text(column, item)) => {
                if let Some(caret) = self.caret_at(column, item, at) {
                    self.widgets[column].pointer(item, caret, true);
                    self.dirty = true;
                }
            }
            Some(Hold::Scroll(column)) => {
                let area = self.area(column);
                let all = self.columns[column].height;
                let to = (at.1 - area.y) * all / area.h.max(1) - area.h / 2;
                self.widgets[column].scroll_to(to);
                self.dirty = true;
            }
            _ => {
                let hover = self
                    .column_at(at)
                    .and_then(|(i, x, y)| self.widgets[i].hit(x, y).map(|item| (i, item)));
                if hover != self.hover {
                    self.hover = hover;
                    self.dirty = true;
                    let text = hover.is_some_and(|(i, item)| {
                        matches!(self.items(i).get(item), Some(Item::Edit { .. }))
                    });
                    let cursor = if text { self.ibeam } else { NONE };
                    let _ = self.conn.change_window_attributes(
                        self.window,
                        &ChangeWindowAttributesAux::new().cursor(cursor),
                    );
                }
            }
        }
    }

    fn release(&mut self, at: (i32, i32)) {
        if self.drop_drag(at) {
            return;
        }
        match self.hold.take() {
            Some(Hold::Step(column, item, from)) => {
                let y = at.1 - self.area(column).y + self.widgets[column].scroll();
                let top = self.columns[column]
                    .places
                    .iter()
                    .find(|p| p.item == item)
                    .map_or(0, |p| p.rect.y);
                let row = (y - top) / ((28.0 * self.scale) as i32).max(1);
                let count = match self.items(column).get(item) {
                    Some(Item::Steps { names, .. }) => names.len(),
                    _ => 0,
                };
                if let Ok(to) = usize::try_from(row)
                    && to < count
                    && to != from
                {
                    self.model(|m| m.move_step(from, to));
                }
            }
            Some(Hold::Text(..)) => self.own_primary(),
            _ => {}
        }
    }

    fn paint(&mut self) {
        self.dirty = false;
        let (width, height) = self.size;
        let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
            return;
        };
        let Some(pix) = Pixmap::new(w, h) else {
            return;
        };
        let typing = self.edit().is_some() && self.focused;
        if typing && self.blink_at.is_none() && self.typed_at.elapsed() < BLINKS_FOR {
            self.blink_at = Some(Instant::now() + BLINK);
        } else if !typing {
            self.blink_at = None;
        }
        let pal = if self.dark { DARK } else { LIGHT };
        let wheel = self.editing.wheel.picture(
            &mut self.renderer,
            &Colours::slate(),
            whirl_app::look::rgb(pal.text),
            self.scale,
        );
        self.next_frame();
        let icon = self
            .session
            .model()
            .and_then(Model::face)
            .map(|face| face.icon.to_owned());
        let part = |i: usize| Part {
            items: [&self.view.nav, &self.view.tray, &self.view.panel][i],
            column: &self.columns[i],
            widgets: &self.widgets[i],
            area: [self.frame.nav, self.frame.tray, self.frame.panel][i],
            focused: self.widgets[i]
                .focused()
                .filter(|_| self.zone == Zone::Column(i)),
            hover: self.hover.filter(|h| h.0 == i).map(|h| h.1),
            card: i == 2,
        };
        let scene = Scene {
            view: &self.view,
            frame: &self.frame,
            parts: [part(0), part(1), part(2)],
            top: match self.zone {
                Zone::Top(i) => Some(i),
                _ => None,
            },
            wheel_focused: self.zone == Zone::Wheel,
            rings: self.rings,
            caret: self.caret,
            icon: icon.as_deref(),
            wheel: wheel.as_ref(),
            preview: self
                .editing
                .preview
                .as_ref()
                .map(|(_, _, _, picture)| picture),
            ghost: self
                .editing
                .ghost
                .as_ref()
                .map(|(text, at)| (text.as_str(), *at)),
        };
        let mut painter = Painter {
            pix,
            text: Type {
                renderer: &mut self.renderer,
                scale: self.scale,
            },
            pal,
        };
        painter.scene(&scene);
        let mut pixels = painter.pix.take();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        // Only the rows that are not as they were are sent.
        let row = w as usize * 4;
        let (first, last) = if pixels.len() == self.pixels.len() {
            let differs = |(a, b): (&[u8], &[u8])| a != b;
            let mut rows = pixels.chunks_exact(row).zip(self.pixels.chunks_exact(row));
            let first = rows.position(differs);
            let mut rows = pixels.chunks_exact(row).zip(self.pixels.chunks_exact(row));
            match (first, rows.rposition(differs)) {
                (Some(first), Some(last)) => (first, last + 1),
                _ => (0, 0),
            }
        } else {
            (0, h as usize)
        };
        self.pixels = pixels;
        self.put(first as i32, (last - first) as i32);
        if self.renderer.held_bytes() > 4 << 20 {
            self.renderer.trim();
        }
    }

    /// Sends `rows` rows of the picture from row `from` to the window.
    fn put(&self, from: i32, rows: i32) {
        let width = self.size.0;
        let row = usize::try_from(width).unwrap_or(0) * 4;
        if row == 0 || rows <= 0 || self.pixels.len() < row * (from + rows) as usize {
            return;
        }
        // As many rows as one request takes.
        let most = (self.conn.maximum_request_bytes() - 64) / row;
        let start = from as usize * row;
        let part = &self.pixels[start..start + rows as usize * row];
        for (i, chunk) in part.chunks(most.max(1) * row).enumerate() {
            let y = from + (i * most.max(1)) as i32;
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                width as u16,
                (chunk.len() / row) as u16,
                0,
                y as i16,
                0,
                self.depth,
                chunk,
            );
        }
    }

    /// For the run that drives the window: where each control is.
    #[cfg(feature = "e2e")]
    fn report(&mut self) {
        let mut all = Vec::new();
        let mut put = |name: &str, r: Rect| {
            all.push(format!("{name}@{},{}", r.x + r.w / 2, r.y + r.h / 2));
        };
        for (i, name) in ["Undo", "Reload", "Keep editing", "Close without saving"]
            .into_iter()
            .enumerate()
        {
            if self.top(i) {
                put(name, self.top_rect(i));
            }
        }
        self.report_wheel(&mut put);
        for i in 0..3 {
            let area = self.area(i);
            for place in self.columns[i]
                .places
                .iter()
                .filter(|p| p.shown && !p.beside)
            {
                let items = self.items(i);
                let label = || {
                    let before = items[..place.item].iter().rev();
                    before
                        .filter_map(|item| match item {
                            Item::Label(text) => Some(text.to_string()),
                            _ => None,
                        })
                        .next()
                        .unwrap_or_default()
                };
                let name = match &items[place.item] {
                    Item::Button { text, .. } => text.clone(),
                    Item::Check { text, .. } => text.to_string(),
                    Item::Edit { .. } | Item::Choice { .. } => label(),
                    Item::Grid { .. } => "grid".to_owned(),
                    Item::Steps { .. } => "steps".to_owned(),
                    _ => continue,
                };
                let mut r = place.rect;
                if matches!(items[place.item], Item::Choice { .. }) {
                    r.h = (32.0 * self.scale) as i32;
                }
                r.x += area.x;
                r.y += area.y - self.widgets[i].scroll();
                put(&name, r);
            }
        }
        let line = format!("title={} at=[{}]", self.view.title, all.join(";"));
        if line != self.reported {
            tracing::info!("settings ui {line}");
            self.reported = line;
        }
    }
}

/// Without a file chooser there is no button that would ask for one: the fields stay.
fn without_chooser(panel: &mut Vec<Item>) {
    panel.retain(|item| {
        !matches!(
            item,
            Item::Button {
                cmd: Cmd::BrowseFile(_)
                    | Cmd::BrowseFolder(_)
                    | Cmd::BrowseProgram
                    | Cmd::ChooseIcon,
                ..
            }
        )
    });
    for item in panel {
        if let Item::Choice {
            field: Field::OutputFolder,
            names,
            selected,
        } = item
            && names.len() > 2
        {
            names.remove(2);
            *selected = selected.map(|i| if i > 2 { i - 1 } else { i });
        }
    }
}
