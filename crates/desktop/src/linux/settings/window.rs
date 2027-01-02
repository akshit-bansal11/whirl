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

mod clipboard;
mod columns;
mod input;
mod paint;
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
