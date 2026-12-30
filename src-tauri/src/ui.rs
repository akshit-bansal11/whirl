//! The wheel on screen: it feeds mouse, keyboard and timer events to `wheel_state`, asks the
//! session for what they mean, and draws. Everything here runs on the window's thread. The state
//! is never held while a call can send a message back to the window.

use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::Instant;

use whirl_core::geometry::{Hit, SIZE};
use whirl_core::layout::Bounds;
use whirl_core::view::{ItemRef, ViewItem, WheelModel};
use whirl_core::wheel_state::{
    Event, Intent, Key, State, announcement, expires, hit_at, note_of, opens, ring_items, shown,
    step,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F4, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, KillTimer, SC_KEYMENU, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SystemParametersInfoW, WA_INACTIVE, WM_ACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_GETOBJECT, WM_HOTKEY,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSCOLORCHANGE, WM_SYSCOMMAND, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_TIMER,
};
use windows::core::BOOL;

use crate::escape::{self, Watch};
use crate::motion::{Clock, Lit, Motion, View, ease_out};
use crate::paint::{Colours, Frame, Painter, Surface};
use crate::wheel::{self, AppState};
use crate::{uia, window};

/// Blocks until the compositor has shown a frame.
fn screen_refreshed() -> bool {
    // SAFETY: only waits for the compositor.
    unsafe { DwmFlush() }.is_ok()
}

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_TABLET_QUERYSYSTEMGESTURESTATUS: u32 = 0x02CC;
const TABLET_DISABLE_PRESSANDHOLD: isize = 1;

const DWELL: usize = 1;
const HOLD: usize = 2;
const IDLE: usize = 3;
const NOTE: usize = 4;
const WARM: usize = 5;

const ENTER_MS: f32 = 90.0;
/// How opaque the fade starts: the first frame alone has to be seen, and to take a drop.
const FIRST_OPACITY: f32 = 0.6;
const DWELL_MS: u32 = 70;
/// The options of a child take the ring's place, so resting on one takes longer than on a slot.
const CHILD_DWELL_MS: u32 = 250;
const HOLD_MS: u32 = 1600;
const NOTE_MS: u32 = 5000;
const UNDO_NOTE_MS: u32 = 10_000;
/// A dropped file waits this long for a choice, counted from the last hover or key press.
const IDLE_MS: u32 = 20_000;
/// How long after start the fonts are loaded, so that the first open is as quick as the rest.
const WARM_MS: u32 = 1000;

#[derive(Default)]
struct Ui {
    state: State,
    /// Kept once made: the factories and fonts are what make a first draw slow.
    painter: Option<Painter>,
    surface: Option<Surface>,
    bounds: Option<Bounds>,
    /// The session on screen, for the opening motion.
    session: Option<u32>,
    painted: Option<u32>,
    entered: Option<Instant>,
    motion: Motion,
    /// The way the last set turned in: 1 or -1.
    way: f32,
    /// Runs only while the wheel is on screen and the keyboard is elsewhere.
    watch: Option<Watch>,
    /// Runs only while something moves.
    clock: Option<Clock>,
    /// The slot, or the child with options, that the pointer rests on.
    dwell: Option<Hit>,
    ring_sent: (Option<u32>, bool),
    hold: Option<(u32, ItemRef)>,
    lazy: Option<(u32, usize)>,
    dropped: Option<u32>,
    note: Option<(u32, bool, bool)>,
    held_since: Option<Instant>,
    undo_focused: bool,
    /// The key press was taken by its code, so the text that follows it is not typed.
    swallow: bool,
    undo_pressed: bool,
    tracking: bool,
    /// Where the mouse was last, on the screen.
    mouse: Option<(i32, i32)>,
    focused: bool,
    surrogate: u16,
    said: String,
    #[cfg(feature = "e2e")]
    line: String,
    /// Test builds only: the input last taken, and the set and ring last drawn.
    #[cfg(feature = "e2e")]
    asked: Option<Instant>,
    #[cfg(feature = "e2e")]
    view: (usize, Option<usize>),
    /// Test builds only: when each frame of the movement under way began, and how long it took.
    #[cfg(feature = "e2e")]
    frames: Vec<(Instant, f64)>,
}

/// What must happen once the state is no longer borrowed.
enum Effect {
    RingOpened(u32),
    Children(u32, ItemRef),
    Announce(String),
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::default();
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

/// `None` while the state is already borrowed, which only a message sent during a draw could do.
fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().map(|mut ui| f(&mut ui)))
}

fn app() -> Option<AppState> {
    APP.with(|app| app.borrow().clone())
}

/// Makes the wheel window on this thread, which must then run a message loop.
pub fn init(app: &AppState) -> windows::core::Result<HWND> {
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
    let hwnd = window::create()?;
    // Work posted before the window existed.
    window::wake();
    timer(WARM, WARM_MS);
    Ok(hwnd)
}

fn handle() -> Option<HWND> {
    window::handle().map(|hwnd| HWND(hwnd as *mut _))
}

fn timer(id: usize, ms: u32) {
    if let Some(hwnd) = handle() {
        // SAFETY: a timer on our own window.
        if unsafe { SetTimer(Some(hwnd), id, ms, None) } == 0 {
            tracing::warn!("timer {id} not set");
        }
    }
}

fn stop(id: usize) {
    if let Some(hwnd) = handle() {
        // SAFETY: as above. Stopping a timer that is not running fails, which is fine.
        let _ = unsafe { KillTimer(Some(hwnd), id) };
    }
}

/// Windows' "animation effects".
fn motion() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the call writes one BOOL.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

fn colours() -> Colours {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the call fills the struct, whose size it is told.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
        Colours::system()
    } else {
        Colours::slate()
    }
}

/// The window's opacity when the fade is `eased` of the way, from 0 to 1.
fn opacity(eased: f32) -> u8 {
    ((FIRST_OPACITY + (1.0 - FIRST_OPACITY) * eased) * 255.0).round() as u8
}

fn since(start: Instant, ms: f32) -> f32 {
    (start.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0)
}

/// Loads the fonts by drawing a wheel nobody sees. The bitmap is freed again.
fn warm() {
    stop(WARM);
    if with(|ui| ui.painter.is_some()) != Some(false) {
        return;
    }
    let Some(model) = app().map(|app| wheel::sample(&app)) else {
        return;
    };
    let start = Instant::now();
    let _ = with(|ui| {
        let drawn = Painter::new().and_then(|mut painter| {
            painter.preview(model, 0, None, SIZE as u32, &colours())?;
            Ok(painter)
        });
        match drawn {
            Ok(painter) => ui.painter = Some(painter),
            Err(e) => tracing::warn!("no painter: {e}"),
        }
    });
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    tracing::info!("warmed ms={ms:.1}");
}

impl Ui {
    fn model_session(&self) -> Option<u32> {
        self.state.model.as_ref().map(|m| m.session)
    }

    /// A point in window pixels, in wheel units.
    fn units(&self, x: f64, y: f64) -> (f32, f32) {
        let side = self.bounds.map_or(SIZE, |b| f64::from(b.size.max(1)));
        ((x * SIZE / side) as f32, (y * SIZE / side) as f32)
    }

    fn on_undo(&mut self, (x, y): (f32, f32)) -> bool {
        let Some(painter) = self.painter.as_mut() else {
            return false;
        };
        painter
            .undo_button(&self.state)
            .is_some_and(|[left, top, right, bottom]| {
                (left..=right).contains(&x) && (top..=bottom).contains(&y)
            })
    }

    fn restart_idle(&self) {
        stop(IDLE);
        if self.waits_for_a_pick() {
            timer(IDLE, IDLE_MS);
        }
    }

    /// A file was dropped and there is something to pick. While loading there is not, and the
    /// wheel does not close by itself.
    fn waits_for_a_pick(&self) -> bool {
        let loaded = self
            .state
            .model
            .as_ref()
            .is_some_and(|m| m.loading.is_none());
        loaded && self.state.dropped
    }

    fn stop_dwell(&mut self) {
        self.dwell = None;
        stop(DWELL);
    }

    /// Arms and stops timers for the state as it now is, and draws it.
    fn sync(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        let session = self.model_session();
        let ring = self.state.ring;

        let open = ring.is_some();
        if self.ring_sent.0 != session {
            self.ring_sent = (session, false);
        }
        if let Some(id) = session
            && self.ring_sent.1 != open
        {
            self.ring_sent.1 = open;
            if open {
                effects.push(Effect::RingOpened(id));
            }
        }

        let hold = session.zip(self.state.holding.clone());
        if hold != self.hold {
            stop(HOLD);
            if hold.is_some() {
                timer(HOLD, HOLD_MS);
            }
            self.held_since = hold.is_some().then(Instant::now);
            self.hold = hold;
        }

        // A lazy ring is asked for each time it opens, so the list is current.
        let lazy = session.zip(ring).filter(|&(_, slot)| {
            shown(&self.state)
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|s| s.item.lazy)
        });
        if lazy != self.lazy {
            self.lazy = lazy;
            if let Some((id, slot)) = lazy
                && let Some(Some(entry)) = shown(&self.state).get(slot)
            {
                effects.push(Effect::Children(id, entry.item_ref.clone()));
            }
        }

        let dropped = session.filter(|_| self.waits_for_a_pick());
        if dropped != self.dropped {
            self.dropped = dropped;
            self.restart_idle();
        }

        let undoable = note_of(&self.state).is_some_and(|note| note.undo);
        let note = session.map(|id| (id, expires(&self.state), undoable));
        if note != self.note {
            self.note = note;
            stop(NOTE);
            if let Some((_, true, undo)) = note {
                timer(NOTE, if undo { UNDO_NOTE_MS } else { NOTE_MS });
            }
            // Enter or Space then undoes, without a mouse.
            self.undo_focused = undoable;
        }

        self.draw();

        let said = match note_of(&self.state) {
            Some(note) => note.text.clone(),
            None => announcement(&self.state).unwrap_or_default(),
        };
        if said != self.said {
            self.said.clone_from(&said);
            if !said.is_empty() {
                effects.push(Effect::Announce(said));
            }
        }
        effects
    }

    /// Ends an opening fade that is over by the clock. `WM_TIMER` comes after everything else in
    /// the queue, so whatever does arrive finishes the fade too.
    fn settle(&mut self) {
        if self.entered.is_some_and(|at| since(at, ENTER_MS) >= 1.0) {
            self.draw();
        }
    }

    fn draw(&mut self) {
        let (Some(bounds), Some(session)) = (self.bounds, self.model_session()) else {
            return;
        };
        let (Some(painter), Some(surface)) = (self.painter.as_mut(), self.surface.as_ref()) else {
            return;
        };
        let moving = motion();
        let enter = match self.entered {
            Some(at) if moving => since(at, ENTER_MS),
            _ => 1.0,
        };
        let note = note_of(&self.state);
        let plain = self.state.query.is_empty()
            && note.is_none()
            && self.state.model.as_ref().is_some_and(|m| !m.waiting);
        let view = View {
            set: self.state.set,
            ring: self.state.ring,
            sub: self.state.sub,
            lit: self
                .state
                .kid
                .map(Lit::Child)
                .or(self.state.on.map(Lit::Slot)),
        };
        let (pose, shifting) = self.motion.frame(
            Instant::now(),
            (moving && plain).then_some(session),
            view,
            self.way,
        );
        // It fills even without animation effects: it is information.
        let hold = self.held_since.map_or(0.0, |at| since(at, HOLD_MS as f32));
        let eased = if enter < 1.0 { ease_out(enter) } else { 1.0 };
        let frame = Frame {
            enter: eased,
            pose,
            hold,
            undo_focused: self.undo_focused,
            focused: self.focused,
        };
        let alpha = opacity(eased);
        let colours = colours();
        #[cfg(feature = "e2e")]
        let begun = Instant::now();
        let paint = |painter: &mut Painter, surface: &Surface| {
            painter
                .draw(surface, &self.state, frame, &colours)
                .and_then(|()| window::present(surface.dc, bounds, alpha))
        };
        let drawn = paint(painter, surface).or_else(|e| {
            tracing::warn!("draw failed, trying a new surface: {e}");
            let new = painter.surface(bounds.size)?;
            paint(painter, &new)?;
            self.surface = Some(new);
            Ok::<_, windows::core::Error>(())
        });
        if let Err(e) = drawn {
            // An invisible wheel must not keep the keyboard. Closing has to wait: the state is
            // borrowed here.
            tracing::warn!("draw failed: {e}");
            self.surface = None;
            self.clock = None;
            if let Some(app) = app() {
                app.post(|app| wheel::close(app, "draw"));
            }
            return;
        }
        if enter >= 1.0 {
            self.entered = None;
        }
        let moves = enter < 1.0 || shifting || (self.held_since.is_some() && hold < 1.0);
        if !moves {
            self.clock = None;
        } else if self.clock.is_none() && window::handle().is_some() {
            self.clock = Some(Clock::start(screen_refreshed, window::frame));
        }
        if self.painted != Some(session) {
            self.painted = Some(session);
            if let Some(t0) = app().and_then(|app| wheel::opened_at(&app, session)) {
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                tracing::info!("painted session={session} ms={ms:.1}");
            }
        }
        #[cfg(feature = "e2e")]
        {
            let changed = self.log_view();
            self.meter(begun, changed, moves);
        }
        #[cfg(feature = "e2e")]
        self.log_state();
    }

    /// Test builds only: an input that may change the set or the ring arrived.
    #[cfg(feature = "e2e")]
    fn asked(&mut self) {
        self.asked = Some(Instant::now());
    }

    /// Test builds only: how long the input took to show its ring or set.
    #[cfg(feature = "e2e")]
    fn log_view(&mut self) -> bool {
        let view = (self.state.set, self.state.ring);
        if view == self.view {
            return false;
        }
        self.view = view;
        if let Some(at) = self.asked.take() {
            let ms = at.elapsed().as_secs_f64() * 1000.0;
            tracing::info!("view set={} ring={:?} ms={ms:.1}", view.0, view.1);
        }
        true
    }

    /// Test builds only: counts the frames from a new ring or set until nothing moves.
    #[cfg(feature = "e2e")]
    fn meter(&mut self, begun: Instant, changed: bool, moves: bool) {
        if changed {
            self.frames.clear();
        } else if self.frames.is_empty() {
            return;
        }
        self.frames
            .push((begun, begun.elapsed().as_secs_f64() * 1000.0));
        if moves {
            return;
        }
        let gap = self
            .frames
            .windows(2)
            .map(|w| w[1].0.duration_since(w[0].0).as_secs_f64() * 1000.0)
            .fold(0.0, f64::max);
        let mut took: Vec<f64> = self.frames.drain(..).map(|f| f.1).collect();
        took.sort_by(f64::total_cmp);
        tracing::info!(
            "frames set={} ring={:?} count={} median_ms={:.2} max_ms={:.2} gap_ms={gap:.1}",
            self.state.set,
            self.state.ring,
            took.len(),
            took[took.len() / 2],
            took[took.len() - 1],
        );
    }

    /// Test builds only: what is on screen and where, so that a test can read and click it.
    #[cfg(feature = "e2e")]
    fn log_state(&mut self) {
        use whirl_core::wheel_state::hub_text;
        let (Some(model), Some(bounds)) = (self.state.model.as_ref(), self.bounds) else {
            return;
        };
        let k = f64::from(bounds.size) / SIZE;
        let screen = |x: f32, y: f32| {
            (
                bounds.x + (f64::from(x) * k).round() as i32,
                bounds.y + (f64::from(y) * k).round() as i32,
            )
        };
        let (slots, kids) = crate::paint::places(&self.state);
        let mut at = String::new();
        for place in slots.iter().flatten().chain(&kids) {
            let (x, y) = screen(place.x, place.icon_y);
            at.push_str(&format!("{}@{x},{y};", place.label));
        }
        if let Some([left, top, right, bottom]) = self
            .painter
            .as_mut()
            .and_then(|p| p.undo_button(&self.state))
        {
            let (x, y) = screen((left + right) / 2.0, (top + bottom) / 2.0);
            at.push_str(&format!("Undo@{x},{y};"));
        }
        let set = model
            .sets
            .get(self.state.set)
            .map_or("-", |s| s.id.as_str());
        let line = format!(
            "state session={} set={set} ring={:?} on={:?} kid={:?} query={} holding={} progress={} note={:?} hub=[{}] at=[{at}]",
            model.session,
            self.state.ring,
            self.state.on,
            self.state.kid,
            self.state.query.chars().count(),
            u8::from(self.state.holding.is_some()),
            self.state.progress.is_some(),
            note_of(&self.state).map(|n| n.text.as_str()),
            hub_text(&self.state).join("|"),
        );
        if line != self.line {
            tracing::info!("{line}");
            self.line = line;
        }
    }

    fn step(&mut self, event: Event) -> Intent {
        let (before, was) = (self.state.set, self.model_session());
        let new_model = matches!(event, Event::Model(_));
        let back = matches!(event, Event::Spin(delta) if delta < 0.0)
            || matches!(
                event,
                Event::Key {
                    key: Key::PageUp,
                    ..
                }
            );
        let (next, intent) = step(std::mem::take(&mut self.state), event);
        self.state = next;
        let session = self.model_session();
        if new_model {
            self.motion = Motion::default();
            // A new session fades and grows in. A change within one does not.
            if session != was || session != self.session {
                self.entered = Some(Instant::now());
                self.session = session;
            }
        } else if self.state.set != before && session.is_some() {
            self.way = if back { -1.0 } else { 1.0 };
        }
        intent
    }
}

fn apply(effects: Vec<Effect>) {
    let Some(app) = app() else {
        return;
    };
    for effect in effects {
        match effect {
            Effect::RingOpened(session) => wheel::ring_opened(&app, session),
            Effect::Children(session, item_ref) => {
                if let Ok(items) = wheel::ring_children(&app, session, &item_ref) {
                    children(session, item_ref, items);
                }
            }
            Effect::Announce(text) => {
                if let Some(hwnd) = window::handle() {
                    uia::announce(hwnd, &text);
                }
            }
        }
    }
}

/// Runs one event through the state, does what it means, then draws.
fn dispatch(event: Event) -> Intent {
    let pressed = matches!(event, Event::Press(_));
    let Some((session, intent)) = with(|ui| (ui.model_session(), ui.step(event))) else {
        return Intent::None;
    };
    if let (Some(app), Some(session)) = (app(), session) {
        // A refusal means the session changed in the meantime: the new one is drawn already.
        match intent.clone() {
            Intent::None => {}
            Intent::Activate(item) => {
                let _ = wheel::activate(&app, session, &item);
            }
            Intent::Hold(item) => {
                let by = if pressed {
                    wheel::mouse_button()
                } else {
                    VK_RETURN.0
                };
                let _ = wheel::begin_hold(&app, session, item, by);
            }
            Intent::LetGo => wheel::close(&app, "release"),
            Intent::CancelHold => wheel::cancel_hold(&app),
            Intent::CancelConvert => wheel::converting::cancel(&app),
            Intent::Close => wheel::close_wheel(&app, session, false),
        }
    }
    apply(with(Ui::sync).unwrap_or_default());
    intent
}

fn children(session: u32, item_ref: ItemRef, items: Vec<ViewItem>) {
    dispatch(Event::Children {
        session,
        item_ref,
        items,
    });
}

/// Puts an empty wheel at `bounds` without giving it focus. False when nothing can be drawn.
pub fn show(bounds: Bounds) -> bool {
    let ready = with(|ui| {
        if ui.painter.is_none() {
            ui.painter = Painter::new()
                .map_err(|e| tracing::warn!("no painter: {e}"))
                .ok();
        }
        let surface = ui.painter.as_ref().and_then(|painter| {
            painter
                .surface(bounds.size)
                .map_err(|e| tracing::warn!("no surface: {e}"))
                .ok()
        });
        let Some(surface) = surface else {
            return false;
        };
        // A layered window keeps its last picture: a clear one replaces it before it shows.
        let cleared = window::present(surface.dc, bounds, 0);
        ui.surface = Some(surface);
        ui.bounds = Some(bounds);
        // Showing a window under the mouse sends a move: that one is not a move.
        let mut cursor = POINT::default();
        // SAFETY: the call fills the point.
        ui.mouse = unsafe { GetCursorPos(&mut cursor) }
            .ok()
            .map(|()| (cursor.x, cursor.y));
        if let Err(e) = cleared {
            tracing::warn!("draw failed: {e}");
        }
        true
    })
    .unwrap_or(false);
    if ready {
        window::show_noactivate(bounds);
    }
    ready
}

pub fn set_model(model: WheelModel) {
    let _ = with(Ui::stop_dwell);
    dispatch(Event::Model(model));
    // Called once the keyboard was asked for, so a wheel that has it starts no thread.
    watch_escape(window::handle() == Some(window::foreground()));
}

/// Watches for Escape while the wheel is on screen and `keyboard` is elsewhere.
fn watch_escape(keyboard: bool) {
    let app = app();
    let _ = with(|ui| {
        if keyboard || ui.bounds.is_none() {
            ui.watch = None;
        } else if ui.watch.is_none()
            && let Some(app) = app
        {
            ui.watch = Some(Watch::start(escape::key, move |stopped| {
                app.post(move |app| {
                    if !stopped.load(Ordering::SeqCst) {
                        tracing::info!("escape without the keyboard");
                        escaped(app);
                    }
                });
            }));
        }
    });
}

/// Escape closes the wheel. A conversion goes on, and its result stays away unless it failed.
fn escaped(app: &AppState) {
    wheel::converting::hush(app);
    wheel::close(app, "esc");
}

/// Hides the window and frees what only an open wheel needs.
pub fn close() {
    window::hide();
    let _ = with(|ui| {
        for id in [DWELL, HOLD, IDLE, NOTE] {
            stop(id);
        }
        let mut painter = ui.painter.take();
        if let Some(painter) = painter.as_mut() {
            painter.trim();
        }
        *ui = Ui {
            painter,
            ..Ui::default()
        };
    });
}

/// What stands under "Working", as "12 of 240 MB".
pub fn amount(text: String) {
    dispatch(Event::Amount(text));
}

fn cursor() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: the call fills the point.
    unsafe { GetCursorPos(&mut at) }.ok().map(|()| (at.x, at.y))
}

/// Highlights what is under the pointer at `at` on the screen, if it has moved since it was last
/// seen. A choice made by keys stays while the mouse rests.
fn catch_up(at: (i32, i32)) {
    let moved = with(|ui| {
        let new = ui.mouse.replace(at) != Some(at);
        let origin = ui.bounds.filter(|_| new)?;
        Some(ui.units(f64::from(at.0 - origin.x), f64::from(at.1 - origin.y)))
    })
    .flatten();
    if let Some((x, y)) = moved {
        pointer(x, y);
    }
}

/// The Quick shortcut was let go.
pub fn let_go() {
    // A move still in the queue counts.
    if let Some(at) = cursor() {
        catch_up(at);
    }
    let _ = with(Ui::stop_dwell);
    dispatch(Event::LetGo);
}

pub fn progress(fraction: f32) {
    let _ = with(Ui::stop_dwell);
    dispatch(Event::Progress(fraction));
}

/// Window pixels to wheel units.
pub fn units(x: f64, y: f64) -> Option<(f32, f32)> {
    with(|ui| ui.bounds.map(|_| ui.units(x, y))).flatten()
}

/// Pointer or file-drag movement, in wheel units.
pub fn pointer(x: f32, y: f32) {
    // A drag reaches the wheel here, not through its window.
    let _ = with(Ui::settle);
    let Some(under) = with(|ui| hit_at(&ui.state, x, y)) else {
        return;
    };
    dispatch(Event::Hover(under));
    let _ = with(|ui| {
        ui.restart_idle();
        match under {
            Hit::Slot(_) | Hit::Child(_) if ui.dwell == Some(under) => {}
            Hit::Child(i)
                if ui.state.sub.is_none()
                    && ring_items(&ui.state).get(i).is_some_and(|s| opens(s.item)) =>
            {
                ui.dwell = Some(under);
                timer(DWELL, CHILD_DWELL_MS);
            }
            Hit::Slot(_) => {
                ui.dwell = Some(under);
                #[cfg(feature = "e2e")]
                ui.asked();
                timer(DWELL, DWELL_MS);
            }
            _ => ui.stop_dwell(),
        }
    });
}

pub fn leave() {
    let _ = with(Ui::stop_dwell);
    dispatch(Event::Hover(Hit::None));
}

/// Files were let go at this point, in wheel units.
pub fn dropped(x: f32, y: f32) {
    let Some(under) = with(|ui| {
        ui.stop_dwell();
        hit_at(&ui.state, x, y)
    }) else {
        return;
    };
    let intent = dispatch(Event::Drop(under));
    let open = with(|ui| {
        ui.restart_idle();
        ui.model_session().map(|id| (id, ui.state.ring.is_some()))
    })
    .flatten();
    // The drag is over and the wheel stays: it takes the keyboard, so that Escape reaches it.
    if let (Some(app), Some((session, ringed))) = (app(), open) {
        // Even if the ring was already open: after a drop the wheel takes focus on this call.
        if ringed && intent == Intent::None {
            wheel::ring_opened(&app, session);
        } else {
            wheel::drop_kept(&app, session);
        }
    }
}

/// The wheel ended the drag itself, and has the files or the link.
pub fn took() {
    let _ = with(Ui::stop_dwell);
    dispatch(Event::Took);
    let _ = with(|ui| ui.restart_idle());
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: only reads the keyboard state.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// The Quick shortcut holding the wheel open: its modifiers do not count as held.
fn quick() -> Option<(u32, u16)> {
    app().and_then(|app| wheel::quick::chord(&app))
}

fn modified() -> bool {
    let held = quick().map_or(0, |chord| chord.0);
    [
        (VK_MENU, 0x1),
        (VK_CONTROL, 0x2),
        (VK_LWIN, 0x8),
        (VK_RWIN, 0x8),
    ]
    .into_iter()
    .any(|(key, flag)| held & flag == 0 && down(key))
}

/// A digit, or with Ctrl a letter: with such keys held Windows types other text or none.
fn by_code(code: u16, mods: u32) -> Option<char> {
    let byte = u8::try_from(code).ok()?;
    match byte {
        b'0'..=b'9' => Some(char::from(byte)),
        // The number pad.
        0x60..=0x69 => Some(char::from(byte - 0x30)),
        b'A'..=b'Z' if mods & 0x2 != 0 => Some(char::from(byte.to_ascii_lowercase())),
        _ => None,
    }
}

fn key_down(code: u16, repeat: bool) {
    let _ = with(|ui| ui.swallow = false);
    if let Some((mods, vk)) = quick() {
        // A key was used last: the mouse counts again once it moves from here.
        if let Some(at) = cursor() {
            let _ = with(|ui| ui.mouse = Some(at));
        }
        // The shortcut's own key repeats for as long as it is held.
        if repeat && code == vk {
            return;
        }
        if let Some(c) = by_code(code, mods)
            && !modified()
        {
            let _ = with(|ui| ui.swallow = true);
            key(Key::Char(c), repeat);
            return;
        }
    }
    if let Some(name) = named(code)
        // Escape closes even while Ctrl or Shift is down.
        && (name == Key::Escape || !modified())
    {
        key(name, repeat);
    }
}

fn named(code: u16) -> Option<Key> {
    Some(match VIRTUAL_KEY(code) {
        VK_ESCAPE => Key::Escape,
        VK_RETURN => Key::Enter,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        _ => return None,
    })
}

fn key(key: Key, repeat: bool) {
    let Some((open, undo)) = with(|ui| (ui.state.model.is_some(), ui.undo_focused)) else {
        return;
    };
    if !open {
        return;
    }
    // The Undo button takes its own keys.
    if undo && matches!(key, Key::Enter | Key::Char(' ')) {
        if !repeat && let Some(app) = app() {
            wheel::converting::undo(&app);
        }
        return;
    }
    if key == Key::Escape
        && let Some(app) = app()
    {
        wheel::converting::hush(&app);
    }
    dispatch(Event::Key { key, repeat });
    let _ = with(|ui| ui.restart_idle());
}

/// One UTF-16 unit of typed text. A character outside the first plane comes as two.
fn typed(unit: u16, repeat: bool) {
    if with(|ui| std::mem::take(&mut ui.swallow)) == Some(true) || (repeat && quick().is_some()) {
        return;
    }
    let Some(high) = with(|ui| std::mem::replace(&mut ui.surrogate, 0)) else {
        return;
    };
    if (0xD800..0xDC00).contains(&unit) {
        let _ = with(|ui| ui.surrogate = unit);
        return;
    }
    let units = [high, unit];
    let units = if high == 0 { &units[1..] } else { &units[..] };
    for c in char::decode_utf16(units.iter().copied()).flatten() {
        if !c.is_control() && !modified() {
            key(Key::Char(c), repeat);
        }
    }
}

fn point(lparam: LPARAM) -> (f64, f64) {
    let low = lparam.0 as u16 as i16;
    let high = (lparam.0 >> 16) as u16 as i16;
    (f64::from(low), f64::from(high))
}

fn tick(id: usize) {
    match id {
        DWELL => {
            stop(DWELL);
            match with(|ui| ui.dwell).flatten() {
                Some(Hit::Slot(slot)) => {
                    dispatch(Event::Dwell(slot));
                }
                Some(Hit::Child(child)) => {
                    dispatch(Event::DwellChild(child));
                }
                _ => {}
            }
        }
        HOLD => {
            stop(HOLD);
            if let (Some(app), Some(Some((session, item)))) = (app(), with(|ui| ui.hold.clone())) {
                if wheel::still_held(&app) {
                    let _ = wheel::activate(&app, session, &item);
                } else {
                    // Its release never arrived.
                    dispatch(Event::Release);
                }
            }
        }
        IDLE => {
            stop(IDLE);
            if let (Some(app), Some(Some(session))) = (app(), with(|ui| ui.model_session())) {
                wheel::close_wheel(&app, session, true);
            }
        }
        NOTE => {
            stop(NOTE);
            dispatch(Event::Expire);
        }
        WARM => warm(),
        _ => {}
    }
}

/// A message of the wheel window. `None` leaves it to Windows.
pub fn message(hwnd: isize, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    // Bit 30 of a key message: the key was down already.
    let repeat = lparam.0 & (1 << 30) != 0;
    let window = HWND(hwnd as *mut _);
    let _ = with(Ui::settle);
    match msg {
        window::WM_FRAME => {
            let _ = with(|ui| {
                if let Some(clock) = &ui.clock {
                    clock.taken();
                }
                ui.draw();
            });
        }
        WM_APP => {
            if let Some(app) = app() {
                app.run_queued();
            }
        }
        // Else a finger held down is taken for a right click.
        WM_TABLET_QUERYSYSTEMGESTURESTATUS => return Some(LRESULT(TABLET_DISABLE_PRESSANDHOLD)),
        WM_GETOBJECT => return uia::object(hwnd, wparam, lparam),
        WM_MOUSEMOVE => {
            let (x, y) = point(lparam);
            let moved = with(|ui| {
                let origin = ui.bounds.map_or((0, 0), |b| (b.x, b.y));
                let at = Some((origin.0 + x as i32, origin.1 + y as i32));
                std::mem::replace(&mut ui.mouse, at) != at
            });
            if moved == Some(true)
                && let Some((x, y)) = units(x, y)
            {
                if with(|ui| !std::mem::replace(&mut ui.tracking, true)) == Some(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    // SAFETY: the struct outlives the call.
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
                pointer(x, y);
            }
        }
        WM_MOUSELEAVE => {
            let _ = with(|ui| ui.tracking = false);
            leave();
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point(lparam);
            // SAFETY: our own window, on its thread.
            unsafe { SetCapture(window) };
            let under = with(|ui| {
                let at = ui.units(x, y);
                ui.undo_pressed = ui.on_undo(at);
                if ui.undo_pressed {
                    return None;
                }
                ui.stop_dwell();
                #[cfg(feature = "e2e")]
                ui.asked();
                Some(hit_at(&ui.state, at.0, at.1))
            })
            .flatten();
            if let Some(under) = under {
                dispatch(Event::Press(under));
            }
        }
        WM_RBUTTONDOWN => {
            dispatch(Event::Back);
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            let undo = with(|ui| {
                let at = ui.units(x, y);
                std::mem::take(&mut ui.undo_pressed) && ui.on_undo(at)
            });
            // SAFETY: releases the capture taken on the press, if it is still ours.
            let _ = unsafe { ReleaseCapture() };
            if undo == Some(true)
                && let Some(app) = app()
            {
                wheel::converting::undo(&app);
            } else {
                dispatch(Event::Release);
            }
        }
        // A lost capture cancels a hold.
        WM_CAPTURECHANGED => {
            dispatch(Event::Release);
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as u16 as i16;
            // Down is the next set.
            #[cfg(feature = "e2e")]
            let _ = with(Ui::asked);
            dispatch(Event::Spin(-f32::from(delta)));
        }
        WM_KEYDOWN => key_down(wparam.0 as u16, repeat),
        // With Alt down a release is a system one.
        WM_KEYUP | WM_SYSKEYUP => {
            if let Some(name) = named(wparam.0 as u16) {
                dispatch(Event::Keyup(name));
            }
            if let Some(app) = app() {
                wheel::quick::key_up(&app);
            }
        }
        WM_CHAR => typed(wparam.0 as u16, repeat),
        // The wheel opens while Alt may still be down: no menu loop, no beep. Alt+F4 still closes.
        // With the shortcut held, Alt keys are the wheel's keys.
        WM_SYSKEYDOWN => {
            if VIRTUAL_KEY(wparam.0 as u16) == VK_F4 {
                return None;
            }
            if quick().is_some() {
                key_down(wparam.0 as u16, repeat);
            }
        }
        WM_SYSCHAR => {
            if quick().is_some() {
                typed(wparam.0 as u16, repeat);
            }
        }
        WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_KEYMENU as usize => {}
        WM_ACTIVATE => {
            let active = wparam.0 as u16 != WA_INACTIVE as u16;
            let _ = with(|ui| {
                ui.focused = active;
                ui.draw();
            });
            if !active && let Some(app) = app() {
                wheel::blur(&app);
            }
            watch_escape(active);
            return None;
        }
        WM_HOTKEY if wparam.0 == wheel::quick::ESCAPE as usize => {
            if let Some(app) = app() {
                escaped(&app);
            }
        }
        WM_CLOSE => {
            if let Some(app) = app() {
                wheel::close(&app, "request");
            }
        }
        WM_TIMER => tick(wparam.0),
        // Each open places and sizes the window itself.
        WM_DPICHANGED => {}
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            let _ = with(Ui::draw);
            return None;
        }
        _ => return None,
    }
    Some(LRESULT(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wheel::{converting, fake};
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    /// The everyday wheel, as the window thread holds it. There is no window.
    fn open() -> AppState {
        let app = fake::app();
        APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
        let model = wheel::sample(&app);
        let _ = with(|ui| ui.step(Event::Model(model)));
        app
    }

    fn hold() -> ItemRef {
        let item = ItemRef {
            set: "everyday".to_owned(),
            slot: 6,
            child: Some(1),
            sub: None,
        };
        let _ = with(|ui| {
            ui.state.holding = Some(item.clone());
            ui.hold = ui.model_session().zip(Some(item.clone()));
        });
        item
    }

    fn holding() -> bool {
        with(|ui| ui.state.holding.is_some()) == Some(true)
    }

    fn send(msg: u32, wparam: usize, lparam: isize) -> Option<LRESULT> {
        message(0, msg, WPARAM(wparam), LPARAM(lparam))
    }

    #[test]
    fn quit_during_a_conversion_says_finishing_up() {
        let app = fake::app();
        init(&app).expect("window");
        converting::arm_job(&app);
        let theirs = app.clone();
        std::thread::spawn(move || theirs.post(converting::quit))
            .join()
            .expect("posted");
        let said = || {
            with(|ui| {
                let note = ui.state.model.as_ref().and_then(|m| m.note.as_ref());
                note.is_some_and(|n| n.text == "Finishing up")
            }) == Some(true)
        };
        let end = Instant::now() + std::time::Duration::from_secs(2);
        let mut message = MSG::default();
        while !said() && Instant::now() < end {
            // SAFETY: `message` outlives each call.
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
        }
        converting::disarm_job(&app);
        assert!(said());
    }

    /// Puts the pointer on the middle of the first place that is `hit`.
    fn point_at(hit: Hit) {
        let found = with(|ui| {
            [118.0, 215.0]
                .into_iter()
                .flat_map(|r| (0..360).map(move |a| whirl_core::geometry::pt(r, f64::from(a))))
                .map(|(x, y)| (x as f32, y as f32))
                .filter(|&(x, y)| hit_at(&ui.state, x, y) == hit)
                .nth(10)
        })
        .flatten();
        let (x, y) = found.expect("a place");
        pointer(x, y);
    }

    #[test]
    fn pointing_opens_the_third_level_and_the_right_button_leaves_it() {
        let app = open();
        assert!(converting::loading(&app, 1, "Asking").is_some());
        assert!(converting::loaded(&app, 1, &fake::three_levels()));
        let levels = || with(|ui| (ui.state.ring, ui.state.sub)).expect("state");
        point_at(Hit::Slot(0));
        tick(DWELL);
        assert_eq!(levels(), (Some(0), None));
        point_at(Hit::Child(1));
        tick(DWELL);
        assert_eq!(levels(), (Some(0), Some(1)));
        send(WM_RBUTTONDOWN, 0, 0);
        assert_eq!(levels(), (Some(0), None));
        close();
    }

    #[test]
    fn a_loading_wheel_waits_through_a_drop_until_escape() {
        let app = open();
        let cancel = converting::loading(&app, 1, "Asking the site...").expect("loading");
        let _ = with(|ui| {
            ui.bounds = Some(Bounds {
                x: 0,
                y: 0,
                size: 520,
            });
        });
        dropped(260.0, 100.0);
        let state =
            || with(|ui| (ui.state.dropped, ui.waits_for_a_pick(), ui.session)).expect("state");
        assert!(fake::is_open(&app));
        // No idle timer while there is nothing to pick.
        let (let_go, waits, seen) = state();
        assert!(let_go && !waits);
        assert!(converting::loaded(&app, 1, &fake::three_levels()));
        let (let_go, waits, after) = state();
        assert!(let_go && waits);
        assert_eq!(after, seen, "the same showing: no new fade");

        let again = converting::loading(&app, 1, "Asking").expect("loading");
        send(WM_KEYDOWN, usize::from(VK_ESCAPE.0), 0);
        assert!(!fake::is_open(&app));
        assert!(again.load(Ordering::SeqCst));
        // The first load ended with its entries.
        assert!(!cancel.load(Ordering::SeqCst));
        close();
    }

    #[test]
    fn a_move_not_yet_heard_of_counts_when_the_shortcut_is_let_go() {
        let _app = open();
        // A point of the wheel over the second slot.
        let (px, py) = with(|ui| {
            (0..520)
                .step_by(10)
                .flat_map(|x| (0..520).step_by(10).map(move |y| (x, y)))
                .find(|&(x, y)| hit_at(&ui.state, x as f32, y as f32) == Hit::Slot(1))
        })
        .flatten()
        .expect("slot");
        let _ = with(|ui| {
            ui.bounds = Some(Bounds {
                x: 1000 - px,
                y: 1000 - py,
                size: SIZE as u32,
            });
            ui.mouse = Some((1000, 1000));
            ui.state.on = Some(3);
        });
        // It rests: a choice by keys stays.
        catch_up((1000, 1000));
        assert_eq!(with(|ui| ui.state.on), Some(Some(3)));
        let _ = with(|ui| ui.mouse = Some((0, 0)));
        catch_up((1000, 1000));
        assert_eq!(with(|ui| ui.state.on), Some(Some(1)));
    }

    #[test]
    fn a_finger_may_hold() {
        assert_eq!(send(0x02CC, 0, 0), Some(LRESULT(1)));
    }

    #[test]
    fn a_release_with_alt_down_ends_a_hold() {
        open();
        hold();
        let answer = send(WM_SYSKEYUP, usize::from(VK_RETURN.0), 0);
        assert_eq!(answer, Some(LRESULT(0)));
        assert!(!holding());
    }

    #[test]
    fn a_fade_is_seen_at_once_and_ends_by_the_clock() {
        assert!(opacity(0.0) >= 150);
        assert_eq!(opacity(1.0), 255);
        let _app = open();
        let _ = with(|ui| {
            let painter = Painter::new().expect("painter");
            ui.surface = Some(painter.surface(520).expect("surface"));
            ui.painter = Some(painter);
            ui.bounds = Some(Bounds {
                x: 0,
                y: 0,
                size: 520,
            });
            ui.entered = Instant::now().checked_sub(std::time::Duration::from_secs(1));
        });
        // Any message but the fade's own timer.
        let _ = send(WM_MOUSEMOVE, 0, 0);
        assert_eq!(with(|ui| ui.entered.is_none()), Some(true));
    }

    #[test]
    fn closing_stops_the_escape_watch() {
        let _app = open();
        let _ = with(|ui| {
            ui.bounds = Some(Bounds {
                x: 0,
                y: 0,
                size: 520,
            });
        });
        watch_escape(false);
        assert_eq!(with(|ui| ui.watch.is_some()), Some(true));
        watch_escape(true);
        assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
        watch_escape(false);
        close();
        assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
        // Nothing on screen, nothing watched.
        watch_escape(false);
        assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
    }

    #[test]
    fn closing_in_mid_movement_stops_the_clock() {
        let _app = open();
        let _ = with(|ui| ui.clock = Some(Clock::start(screen_refreshed, || true)));
        close();
        assert_eq!(with(|ui| ui.clock.is_none()), Some(true));
    }

    #[test]
    fn a_wheel_that_cannot_be_drawn_closes() {
        let app = open();
        let _ = with(|ui| {
            let painter = Painter::new().expect("painter");
            ui.surface = Some(painter.surface(520).expect("surface"));
            ui.painter = Some(painter);
            ui.bounds = Some(Bounds {
                x: 0,
                y: 0,
                size: 520,
            });
        });
        let painted = || with(|ui| ui.painted).flatten();
        window::FAILS.set(2);
        let _ = with(Ui::draw);
        assert_eq!(painted(), None);
        app.run_queued();
        assert!(!fake::is_open(&app));

        // One failure is mended by a new surface. The wheel is drawn anew for it: the close above
        // empties it only if some other test has made the window by now.
        let _app = open();
        let _ = with(|ui| {
            let painter = ui.painter.take().expect("painter");
            ui.surface = Some(painter.surface(520).expect("surface"));
            ui.painter = Some(painter);
            ui.bounds = Some(Bounds {
                x: 0,
                y: 0,
                size: 520,
            });
        });
        window::FAILS.set(1);
        let _ = with(Ui::draw);
        assert!(painted().is_some());
    }

    #[test]
    fn a_move_to_the_same_place_highlights_nothing() {
        open();
        let _ = with(|ui| {
            ui.bounds = Some(Bounds {
                x: 100,
                y: 100,
                size: 520,
            });
            ui.mouse = Some((360, 188));
        });
        let highlighted = || with(|ui| ui.state.on).flatten();
        // The first slot, 172 above the centre.
        send(WM_MOUSEMOVE, 0, 260 | (88 << 16));
        assert_eq!(highlighted(), None);
        send(WM_MOUSEMOVE, 0, 260 | (90 << 16));
        assert_eq!(highlighted(), Some(0));
    }

    #[test]
    fn a_repeated_enter_does_not_undo() {
        let app = open();
        wheel::converting::arm_undo(&app);
        let _ = with(|ui| ui.undo_focused = true);
        send(WM_KEYDOWN, usize::from(VK_RETURN.0), 1 << 30);
        assert!(wheel::converting::undo_armed(&app));
    }

    #[test]
    fn a_hold_timer_with_nothing_down_cancels() {
        open();
        hold();
        tick(HOLD);
        assert!(!holding());
    }
}
