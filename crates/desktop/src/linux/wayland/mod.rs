//! Whirl on Wayland. With layer-shell the wheel lies over the whole output; GNOME has none, so
//! there it lies on a maximised see-through window.
//! It learns the pointer from the first `enter` (sway is asked for one, see `sway`; where none
//! comes, the wheel opens in the middle of the output), and opens by `whirl --open`, which the
//! person binds to a key in the desktop's settings.

mod control;
mod data;
mod keys;
mod launch;
mod reader;
mod sway;
mod toplevel;
mod vkey;
mod window;

pub use vkey::keysym;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalList, registry_queue_init};
use wayland_client::protocol::{
    wl_compositor, wl_data_device_manager, wl_data_offer, wl_output, wl_seat, wl_shm,
    wl_subcompositor,
};
use wayland_client::{Connection, EventQueue, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1;
use wayland_protocols::wp::viewporter::client::wp_viewporter;
use wayland_protocols::xdg::shell::client::xdg_wm_base;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1;
use whirl_app::run::Launch;
use whirl_app::session::{AppState, DragStep, quick};
use whirl_app::swipe::Swipe;
use whirl_core::layout::{Bounds, Rect, region_radius, wheel_bounds};

use self::reader::State;
use self::window::{Buffer, Overlay};
use super::display::Display;
use super::run::{Msg, send};
use super::ui;

/// How long a new surface waits for the pointer to say where it is. None means no pointer: the
/// wheel then opens in the middle.
const ENTER: Duration = Duration::from_millis(150);
/// How long the compositor gets to give the surface a size.
const CONFIGURE: Duration = Duration::from_secs(1);
/// The one window there is, for the rules.
const WHEEL: isize = 1;
/// Whatever has the keyboard when the wheel has not: the compositor does not say what.
const OTHER: isize = 2;
static WAYLAND: OnceLock<&Wayland> = OnceLock::new();

/// How a surface lies over the other windows.
pub enum OnTop {
    Layer(zwlr_layer_shell_v1::ZwlrLayerShellV1),
    Window(xdg_wm_base::XdgWmBase),
}

/// What the compositor offers, bound once.
pub struct Globals {
    pub queue: QueueHandle<State>,
    pub compositor: wl_compositor::WlCompositor,
    subcompositor: wl_subcompositor::WlSubcompositor,
    shm: wl_shm::WlShm,
    on_top: OnTop,
    viewporter: Option<wp_viewporter::WpViewporter>,
    fractional: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    /// One clear pixel, stretched over the output where there is a viewporter.
    clear: Option<Buffer>,
    data: Option<wl_data_device_manager::WlDataDeviceManager>,
}

/// What the reader thread and the thread of the wheel both touch.
#[derive(Default)]
struct Shared {
    /// The last question of [`Wayland::synced`] the compositor answered.
    synced: u32,
    asked: u32,
    overlay: Option<Overlay>,
    /// Counts the overlays, so that an event of an earlier one is told apart.
    wheel: u32,
    /// Where the pointer was last seen, on the output.
    pointer: (i16, i16),
    /// It was seen on this overlay.
    entered: bool,
    mods: u16,
    enter_down: bool,
    outputs: HashMap<ObjectId, i32>,
    /// What is on the clipboard, told while a surface of ours has the keyboard.
    clipboard: Option<wl_data_offer::WlDataOffer>,
    /// The files it named when the last wheel went away: an item runs after that.
    copied: Vec<PathBuf>,
    /// The clipboard, told without the keyboard by the same protocol as `primary`.
    selection: Option<control::Offer>,
    /// The selected text, where the compositor tells it without the keyboard.
    primary: Option<control::Offer>,
    windows: toplevel::Windows,
}

pub struct Wayland {
    conn: Connection,
    pub globals: Globals,
    shared: Mutex<Shared>,
    changed: Condvar,
    button: AtomicBool,
    control: OnceLock<control::Control>,
    /// For a keyboard of our own.
    typist: OnceLock<(ZwpVirtualKeyboardManagerV1, wl_seat::WlSeat)>,
    /// Until the thread that reads it starts.
    queue: Mutex<Option<(EventQueue<State>, State)>>,
}

/// What the reader thread tells the thread of the wheel.
pub enum Event {
    Move((i16, i16)),
    Leave,
    Press,
    Release,
    Secondary,
    Scroll(f32),
    Focus(bool),
    Key {
        code: u8,
        mods: u16,
        down: bool,
    },
    Redraw,
    Closed,
    /// A drag of files or a link came over the wheel.
    Drag(wl_data_offer::WlDataOffer, (i16, i16)),
    Carried(String),
    DragMove((i16, i16)),
    DragLeave,
    Drop,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn bind(conn: &Connection) -> Option<(GlobalList, EventQueue<State>, Globals)> {
    let (list, events) = registry_queue_init::<State>(conn).ok()?;
    let queue = events.handle();
    let on_top = match list.bind(&queue, 1..=4, ()) {
        Ok(layers) => OnTop::Layer(layers),
        // GNOME has no layers, and XWayland does not know where the pointer rests there. Any
        // other compositor without them is served by X11.
        Err(_) if desktop("GNOME") => OnTop::Window(list.bind(&queue, 1..=2, ()).ok()?),
        Err(_) => return None,
    };
    let mut globals = Globals {
        compositor: list.bind(&queue, 4..=4, ()).ok()?,
        subcompositor: list.bind(&queue, 1..=1, ()).ok()?,
        shm: list.bind(&queue, 1..=1, ()).ok()?,
        on_top,
        viewporter: list.bind(&queue, 1..=1, ()).ok(),
        fractional: list.bind(&queue, 1..=1, ()).ok(),
        clear: None,
        data: list.bind(&queue, 1..=3, ()).ok(),
        queue: queue.clone(),
    };
    globals.clear = Buffer::new(&globals, 1, 1);
    Some((list, events, globals))
}

/// Connects. None when there is no compositor, or one that lets no window lie over the others.
pub fn connect() -> Option<&'static dyn Display> {
    let conn = Connection::connect_to_env().ok()?;
    let (list, events, globals) = bind(&conn)?;
    let queue = events.handle();
    let seat: wl_seat::WlSeat = list.bind(&queue, 1..=5, ()).ok()?;
    if let Some(manager) = &globals.data {
        manager.get_data_device(&seat, &queue, ());
    }
    let registry = list.registry();
    list.contents().with_list(|all| {
        for global in all.iter().filter(|g| g.interface == "wl_output") {
            let _: wl_output::WlOutput =
                registry.bind(global.name, global.version.min(2), &queue, ());
        }
    });
    // For the life of the program.
    let wayland: &'static Wayland = Box::leak(Box::new(Wayland {
        conn,
        globals,
        shared: Mutex::default(),
        changed: Condvar::new(),
        button: AtomicBool::new(false),
        control: OnceLock::new(),
        typist: OnceLock::new(),
        queue: Mutex::new(None),
    }));
    let state = State {
        wayland,
        pointer: None,
        keyboard: None,
        over: false,
        focused: false,
        lost: false,
        dragging: false,
        axis_source: None,
        swipe: Swipe::default(),
    };
    *lock(&wayland.queue) = Some((events, state));
    if let Some(control) = control::Control::bind(&list, &seat, &queue) {
        let _ = wayland.control.set(control);
    }
    if list
        .bind::<ZwlrForeignToplevelManagerV1, _, _>(&queue, 1..=3, ())
        .is_ok()
    {
        let mut shared = wayland.shared();
        shared.windows.seat = Some(seat.clone());
        shared.windows.known = true;
    }
    if let Ok(manager) = list.bind(&wayland.globals.queue, 1..=1, ()) {
        let _ = wayland.typist.set((manager, seat.clone()));
    }
    let _ = WAYLAND.set(wayland);
    tracing::info!(
        "backend=wayland viewporter={} fractional={} data-control={}",
        wayland.globals.viewporter.is_some(),
        wayland.globals.fractional.is_some(),
        wayland.control.get().is_some()
    );
    Some(wayland)
}

impl Wayland {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }

    fn with<R>(&self, f: impl FnOnce(&Globals, &mut Overlay) -> R) -> Option<R> {
        let result = self.shared().overlay.as_mut().map(|o| f(&self.globals, o));
        let _ = self.conn.flush();
        result
    }

    /// Puts the clear surface over the output if it is not there, and waits for its size, the
    /// pointer and the scale. Gives the output's size.
    /// Waits until the compositor has all that was sent. The reader thread hears the answer:
    /// a roundtrip beside it can sleep until the compositor next says something, which on KWin
    /// was the next move of the mouse.
    fn synced(&self) {
        let mut shared = self.shared();
        shared.asked = shared.asked.wrapping_add(1);
        let asked = shared.asked;
        self.conn.display().sync(&self.globals.queue, asked);
        let _ = self.conn.flush();
        drop(
            self.changed
                .wait_timeout_while(shared, CONFIGURE, |s| s.synced != asked),
        );
    }

    /// The program of the window that has the focus, where the compositor tells.
    fn front_program(&self) -> Option<String> {
        self.synced();
        let shared = self.shared();
        let front = shared.windows.open.iter().find(|w| w.active);
        front.map(|w| w.program.clone())
    }

    fn overlay(&self) -> Option<(u32, u32)> {
        let mut shared = self.shared();
        if shared.overlay.is_none() {
            shared.wheel = shared.wheel.wrapping_add(1);
            shared.entered = false;
            shared.overlay = Some(Overlay::new(&self.globals));
            let _ = self.conn.flush();
            // The size first: the surface is then on screen.
            shared = self
                .changed
                .wait_timeout_while(shared, CONFIGURE, |s| {
                    s.overlay.as_ref().is_some_and(|o| o.size.is_none())
                })
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            if !shared.entered {
                drop(shared);
                // Once the compositor has the picture, not before.
                self.synced();
                sway::nudge();
                shared = self.shared();
            }
            let ready = |s: &mut Shared| {
                s.overlay
                    .as_ref()
                    .is_some_and(|o| o.size.is_some() && o.scale.is_some() && s.entered)
            };
            shared = self
                .changed
                .wait_timeout_while(shared, ENTER, |s| !ready(s))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let size = shared.overlay.as_ref().and_then(|o| o.size);
        if size.is_none() {
            shared.overlay = None;
        }
        size
    }

    fn switch_to(&self, window: isize) -> bool {
        let found = self.shared().windows.activate(window);
        let _ = self.conn.flush();
        found
    }

    fn scale(&self) -> f64 {
        self.shared()
            .overlay
            .as_ref()
            .and_then(|o| o.scale)
            .unwrap_or(1.0)
    }
}

impl Display for Wayland {
    fn start(&self) -> bool {
        let Some((mut events, mut state)) = lock(&self.queue).take() else {
            return false;
        };
        thread::spawn(move || {
            while events.blocking_dispatch(&mut state).is_ok() {
                state.settle();
            }
            // The compositor is gone.
            send(Msg::Quit);
        });
        true
    }

    fn pointer(&self) -> (i16, i16) {
        self.shared().pointer
    }

    fn drop_unshown(&self) {
        let mut shared = self.shared();
        if shared.overlay.as_ref().is_some_and(|o| o.bounds.is_none()) {
            shared.overlay = None;
        }
        drop(shared);
        let _ = self.conn.flush();
    }

    /// Of an open wheel, where it is: the compositor says where the pointer is only to a
    /// surface under it.
    fn place(&self) -> Option<Bounds> {
        let open = self.shared().overlay.as_ref().and_then(|o| o.bounds);
        if open.is_some() {
            return open;
        }
        let (w, h) = self.overlay()?;
        let mut shared = self.shared();
        if !shared.entered {
            shared.pointer = ((w / 2) as i16, (h / 2) as i16);
        }
        let cursor = (i32::from(shared.pointer.0), i32::from(shared.pointer.1));
        let output = Rect { x: 0, y: 0, w, h };
        Some(wheel_bounds(cursor, output, 1.0))
    }

    fn show(&self, bounds: Bounds) -> bool {
        if self.overlay().is_none() {
            return false;
        }
        self.with(|globals, overlay| overlay.show(globals, bounds))
            .is_some()
    }

    fn hide(&self) {
        let offer = self.shared().clipboard.clone();
        let copied = offer.map(|offer| data::copied_files(&self.conn, &offer));
        self.shared().copied = copied.unwrap_or_default();
        self.shared().overlay = None;
        self.button.store(false, Ordering::Release);
        // What an action starts next must not find the surface still there.
        self.synced();
    }

    fn settle(&self) {
        self.with(|_, overlay| overlay.settle());
    }

    fn shape(&self, _size: u32, ring_open: bool) {
        self.with(|globals, overlay| overlay.shape(globals, ring_open));
    }

    fn pixels(&self, size: u32) -> u32 {
        // A wheel shown where an earlier one was has no surface yet, and so no scale.
        let _ = self.overlay();
        let scale = self.scale();
        // Without a viewporter only whole scales can be shown.
        let scale = if self.globals.viewporter.is_some() {
            scale
        } else {
            scale.ceil()
        };
        let side = (f64::from(size) * scale).round() as u32;
        #[cfg(feature = "e2e")]
        tracing::info!("picture side={side}");
        side
    }

    fn present(&self, pixels: &[u8], size: u32, top: u32, height: u32) {
        self.with(|globals, overlay| overlay.present(globals, pixels, size, top, height));
    }

    fn sync(&self) {
        self.synced();
    }

    fn flush(&self) {
        let _ = self.conn.flush();
    }

    fn has_keyboard(&self) -> bool {
        self.shared().overlay.as_ref().is_some_and(|o| o.keyboard)
    }

    fn sym(&self, code: u8, state: u16) -> u32 {
        keys::sym(code, state)
    }

    fn grabs(&self) -> bool {
        false
    }

    fn registered(&self) -> Option<String> {
        None
    }

    fn claim(&self, _hotkey: &str) -> Result<bool, &'static str> {
        Ok(false)
    }

    fn release(&self, _hotkey: &str) -> Result<(), &'static str> {
        Ok(())
    }

    /// The wheel that takes Escape has the keyboard here.
    fn take_escape(&self, _mods: u32, _on: bool) {}

    fn watch_escape(&self, _on: bool) {}

    /// Only what was seen on the wheel: the main button and Return.
    fn is_down(&self, key: u16) -> bool {
        match key {
            0x01 => self.button.load(Ordering::Acquire),
            0x0D => self.shared().enter_down,
            _ => false,
        }
    }

    fn wheel(&self) -> Option<isize> {
        Some(WHEEL)
    }

    /// The compositor gives a surface that asked for the keyboard alone that keyboard.
    fn foreground(&self) -> isize {
        if self.has_keyboard() { WHEEL } else { OTHER }
    }

    fn activate(&self, window: isize) {
        if window == WHEEL {
            self.with(|globals, overlay| overlay.take_keyboard(globals));
        }
    }

    fn launcher(&self) -> &'static dyn Launch {
        &launch::Apps
    }

    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        let shared = self.shared();
        if !shared.windows.known {
            return Err(no_windows().to_owned());
        }
        let open = shared.windows.open.iter();
        Ok(open
            .map(|w| (w.id, w.program.clone(), w.title.clone()))
            .collect())
    }

    fn front(&self, _front: isize) -> (Option<String>, Option<String>) {
        let selected = self.selected();
        tracing::info!("selected={}", selected.is_some());
        (selected, None)
    }

    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        // A wheel that has just taken the keyboard is told what is copied.
        self.synced();
        let offer = self.shared().clipboard.clone();
        let files = offer.map(|offer| data::copied_files(&self.conn, &offer));
        Ok(files
            .filter(|files| !files.is_empty())
            .unwrap_or_else(|| self.shared().copied.clone()))
    }

    fn takes_drops(&self) -> bool {
        false
    }

    fn drag(&self, _app: &AppState, _step: DragStep) {}

    fn dragging(&self) -> bool {
        data::active()
    }
}

thread_local! {
    /// The pointer is on the wheel's circle.
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

/// Whether the place on the output is on the wheel.
fn on_wheel(at: (i16, i16), bounds: Bounds, ring_open: bool) -> bool {
    let (x, y) = ui::local(at);
    let middle = bounds.size as i32 / 2;
    let (dx, dy) = (i32::from(x) - middle, i32::from(y) - middle);
    let r = region_radius(bounds.size, ring_open);
    dx * dx + dy * dy <= r * r
}

/// On the thread of the wheel.
pub fn handle(app: &AppState, wheel: u32, event: Event) {
    let Some(wayland) = WAYLAND.get() else {
        return;
    };
    let (current, at, bounds, ringed) = {
        let shared = wayland.shared();
        let bounds = shared.overlay.as_ref().and_then(|o| o.bounds);
        let ringed = shared.overlay.as_ref().is_some_and(|o| o.ringed);
        (shared.wheel, shared.pointer, bounds, ringed)
    };
    // An event of an earlier wheel, or one with nothing on screen yet.
    let Some(bounds) = bounds.filter(|_| wheel == current) else {
        return;
    };
    match event {
        Event::Move(at) => {
            if on_wheel(at, bounds, ringed) {
                INSIDE.set(true);
                ui::moved(ui::local(at), at);
            } else if INSIDE.replace(false) {
                ui::leave();
            }
        }
        Event::Leave => {
            INSIDE.set(false);
            ui::leave();
        }
        Event::Press => {
            if on_wheel(at, bounds, ringed) {
                ui::press(ui::local(at));
            } else {
                // Beside the wheel: as a click on another window.
                ui::focus(false);
            }
        }
        Event::Release => ui::release(),
        Event::Secondary => ui::secondary(),
        Event::Scroll(delta) => ui::scroll(delta),
        Event::Focus(focused) => ui::focus(focused),
        Event::Key { code, mods, down } => {
            if down {
                // ponytail: no repeat of a held key; it needs a timer of our own.
                ui::key_down(code, mods, false);
            } else {
                ui::key_up(code, mods);
                app.post(quick::key_up);
            }
        }
        Event::Redraw => ui::expose(),
        Event::Closed => ui::focus(false),
        Event::Drag(offer, at) => data::enter(app, offer, at),
        Event::Carried(list) => data::carried(app, &list),
        Event::DragMove(at) => data::moved(at),
        Event::DragLeave => data::leave(app),
        Event::Drop => data::drop_here(app),
    }
}

fn send_event(wheel: u32, event: Event) {
    send(Msg::Wayland(wheel, event));
}

/// Where the open wheel is.
fn bounds() -> Option<Bounds> {
    let wayland = WAYLAND.get()?;
    wayland.shared().overlay.as_ref().and_then(|o| o.bounds)
}

fn desktop(name: &str) -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|all| all.split(':').any(|one| one == name))
}

/// Why there is no list of windows here, and so no switching to one.
fn no_windows() -> &'static str {
    if desktop("GNOME") {
        "GNOME does not let a program list or switch windows"
    } else if desktop("KDE") {
        "KDE does not let Whirl list or switch windows"
    } else {
        "The list of windows is not available on this desktop yet"
    }
}
