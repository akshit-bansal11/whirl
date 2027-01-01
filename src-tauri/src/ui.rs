//! The wheel on screen: it hands mouse, keyboard and timer messages to [`View`], carries out what
//! comes back, and draws. Everything here runs on the window's thread. The state is never held
//! while a call can send a message back to the window.

use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::Instant;

use whirl_app::swipe::Swipe;
#[cfg(feature = "e2e")]
use whirl_app::view::DWELL_MS;
use whirl_app::view::{Close, Effect, Input, TimerId, View};
use whirl_core::config::Look;
use whirl_core::geometry::SIZE;
use whirl_core::layout::Bounds;
use whirl_core::view::WheelModel;
use whirl_core::wheel_state::Key;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F4, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, KillTimer, SC_KEYMENU, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SystemParametersInfoW, WA_INACTIVE, WM_ACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_GETOBJECT, WM_HOTKEY,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSCOLORCHANGE, WM_SYSCOMMAND,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};
use windows::core::BOOL;

use crate::escape::{self, Watch};
use crate::motion::Clock;
use crate::paint::{Colours, Painter, Surface};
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

/// How opaque the fade starts: the first frame alone has to be seen, and to take a drop.
const FIRST_OPACITY: f32 = 0.6;
/// How long after start the fonts are loaded, so that the first open is as quick as the rest.
const WARM_MS: u32 = 1000;

#[derive(Default)]
struct Ui {
    view: View,
    /// Kept once made: the factories and fonts are what make a first draw slow.
    painter: Option<Painter>,
    /// The look of the wheel that is shown, or was last.
    look: Look,
    surface: Option<Surface>,
    bounds: Option<Bounds>,
    painted: Option<u32>,
    /// Runs only while the wheel is on screen and the keyboard is elsewhere.
    watch: Option<Watch>,
    /// Runs only while something moves.
    clock: Option<Clock>,
    /// The key press was taken by its code, so the text that follows it is not typed.
    swallow: bool,
    tracking: bool,
    surrogate: u16,
    swipe: Swipe,
    #[cfg(feature = "e2e")]
    line: String,
    /// Test builds only: the input last taken, and the set and ring last drawn.
    #[cfg(feature = "e2e")]
    asked: Option<Instant>,
    #[cfg(feature = "e2e")]
    seen: (usize, Option<usize>),
    /// Test builds only: when each frame of the movement under way began, and how long it took.
    #[cfg(feature = "e2e")]
    frames: Vec<(Instant, f64)>,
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

/// The look of the next wheel.
pub fn set_look(look: &Look) {
    let _ = with(|ui| ui.look = look.clone());
}

/// How many times the usual size the wheel window is.
pub fn wheel_factor() -> f64 {
    with(|ui| f64::from(ui.look.wheel_size) / 100.0).unwrap_or(1.0)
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

/// Loads the fonts by drawing a wheel nobody sees. The bitmap is freed again.
fn warm() {
    stop(WARM);
    if with(|ui| ui.painter.is_some()) != Some(false) {
        return;
    }
    let Some((model, look)) = app().map(|app| (wheel::sample(&app), app.config().look())) else {
        return;
    };
    let start = Instant::now();
    let _ = with(|ui| {
        let drawn = Painter::new().and_then(|mut painter| {
            painter.set_look(&look);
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
    /// A point in window pixels, in wheel units.
    fn units(&self, x: f64, y: f64) -> (f32, f32) {
        let side = self.bounds.map_or(SIZE, |b| f64::from(b.size.max(1)));
        ((x * SIZE / side) as f32, (y * SIZE / side) as f32)
    }

    /// Ends an opening fade that is over by the clock. `WM_TIMER` comes after everything else in
    /// the queue, so whatever does arrive finishes the fade too.
    fn settle(&mut self) {
        if self.view.fade_over(Instant::now()) {
            self.draw();
        }
    }

    fn draw(&mut self) {
        let (Some(bounds), Some(session)) = (self.bounds, self.view.model_session()) else {
            return;
        };
        let (Some(painter), Some(surface)) = (self.painter.as_mut(), self.surface.as_ref()) else {
            return;
        };
        let Some((frame, moves)) = self.view.picture(Instant::now(), motion()) else {
            return;
        };
        let alpha = opacity(frame.enter);
        let colours = colours();
        #[cfg(feature = "e2e")]
        let begun = Instant::now();
        let paint = |painter: &mut Painter, surface: &Surface| {
            painter
                .draw(surface, &self.view.state, frame, &colours)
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
        let view = (self.view.state.set, self.view.state.ring);
        if view == self.seen {
            return false;
        }
        self.seen = view;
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
            self.view.state.set,
            self.view.state.ring,
            took.len(),
            took[took.len() / 2],
            took[took.len() - 1],
        );
    }

    /// Test builds only: what is on screen and where, so that a test can read and click it.
    #[cfg(feature = "e2e")]
    fn log_state(&mut self) {
        use whirl_core::wheel_state::{hub_text, note_of};
        let (Some(model), Some(bounds)) = (self.view.state.model.as_ref(), self.bounds) else {
            return;
        };
        let k = f64::from(bounds.size) / SIZE;
        let screen = |x: f32, y: f32| {
            (
                bounds.x + (f64::from(x) * k).round() as i32,
                bounds.y + (f64::from(y) * k).round() as i32,
            )
        };
        let (slots, kids) = crate::paint::places(&self.view.state);
        let mut at = String::new();
        for place in slots.iter().flatten().chain(&kids) {
            let (x, y) = screen(place.x, place.icon_y);
            at.push_str(&format!("{}@{x},{y};", place.label));
        }
        let set = model
            .sets
            .get(self.view.state.set)
            .map_or("-", |s| s.id.as_str());
        let line = format!(
            "state session={} set={set} ring={:?} on={:?} kid={:?} query={} holding={} progress={} note={:?} hub=[{}] at=[{at}]",
            model.session,
            self.view.state.ring,
            self.view.state.on,
            self.view.state.kid,
            self.view.state.query.chars().count(),
            u8::from(self.view.state.holding.is_some()),
            self.view.state.progress.is_some(),
            note_of(&self.view.state).map(|n| n.text.as_str()),
            hub_text(&self.view.state).join("|"),
        );
        if line != self.line {
            tracing::info!("{line}");
            self.line = line;
        }
    }
}

/// Hands `input` to the wheel and carries out what comes back.
fn run(input: Input) {
    let Some(effects) = with(|ui| ui.view.handle(input, Instant::now())) else {
        return;
    };
    for effect in effects {
        carry_out(effect);
    }
}

const fn timer_id(id: TimerId) -> usize {
    match id {
        TimerId::Dwell => DWELL,
        TimerId::Hold => HOLD,
        TimerId::Idle => IDLE,
        TimerId::Note => NOTE,
    }
}

/// Nothing is borrowed here: most of this can send a message back to the window.
fn carry_out(effect: Effect) {
    match effect {
        Effect::Draw => {
            let _ = with(Ui::draw);
        }
        Effect::StartTimer(id, ms) => {
            // A slot is rested on: what opens is timed from here.
            #[cfg(feature = "e2e")]
            if ms == DWELL_MS {
                let _ = with(Ui::asked);
            }
            timer(timer_id(id), ms);
        }
        Effect::StopTimer(id) => stop(timer_id(id)),
        Effect::Then(after) => run(Input::Then(after)),
        Effect::WatchEscape(wanted) => watch_escape(!wanted),
        Effect::Announce(text) => {
            if let Some(hwnd) = window::handle() {
                uia::announce(hwnd, &text);
            }
        }
        effect => {
            if let Some(app) = app() {
                in_session(&app, effect);
            }
        }
    }
}

/// What the wheel means for the session.
fn in_session(app: &AppState, effect: Effect) {
    match effect {
        Effect::Run { session, item } => {
            let _ = wheel::activate(app, session, &item);
        }
        Effect::Hold {
            session,
            item,
            by_pointer,
        } => {
            let by = if by_pointer {
                wheel::mouse_button()
            } else {
                VK_RETURN.0
            };
            let _ = wheel::begin_hold(app, session, item, by);
        }
        Effect::Held { session, item } => {
            if wheel::still_held(app) {
                let _ = wheel::activate(app, session, &item);
            } else {
                // Its release never arrived.
                run(Input::Release);
            }
        }
        Effect::CancelHold => wheel::cancel_hold(app),
        Effect::CancelConvert => wheel::converting::cancel(app),
        Effect::Hush => wheel::converting::hush(app),
        Effect::Undo => wheel::converting::undo(app),
        Effect::Close(Close::Released) => wheel::close(app, "release"),
        Effect::Close(Close::Escape) => wheel::close(app, "esc"),
        Effect::Close(Close::Session { session, idle }) => wheel::close_wheel(app, session, idle),
        Effect::RingOpened(session) => wheel::ring_opened(app, session),
        Effect::DropKept(session) => wheel::drop_kept(app, session),
        Effect::Children { session, item } => {
            if let Ok(items) = wheel::ring_children(app, session, &item) {
                run(Input::Children {
                    session,
                    item_ref: item,
                    items,
                });
            }
        }
        Effect::Blur => wheel::blur(app),
        // Carried out before.
        Effect::Draw
        | Effect::StartTimer(..)
        | Effect::StopTimer(_)
        | Effect::Then(_)
        | Effect::WatchEscape(_)
        | Effect::Announce(_) => {}
    }
}

/// Puts an empty wheel at `bounds` without giving it focus. False when nothing can be drawn.
pub fn show(bounds: Bounds) -> bool {
    let ready = with(|ui| {
        if ui.painter.is_none() {
            ui.painter = Painter::new()
                .map_err(|e| tracing::warn!("no painter: {e}"))
                .ok();
        }
        let surface = ui.painter.as_mut().and_then(|painter| {
            painter.set_look(&ui.look);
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
        ui.view.mouse = unsafe { GetCursorPos(&mut cursor) }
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
    run(Input::Model(model));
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
                app.post(move |_| {
                    if !stopped.load(Ordering::SeqCst) {
                        tracing::info!("escape without the keyboard");
                        run(Input::Escape);
                    }
                });
            }));
        }
    });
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
            look: std::mem::take(&mut ui.look),
            ..Ui::default()
        };
    });
}

/// What stands under "Working", as "12 of 240 MB".
pub fn amount(text: String) {
    run(Input::Amount(text));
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
        let new = ui.view.moved(at);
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
    run(Input::LetGo);
}

pub fn progress(fraction: f32) {
    run(Input::Progress(fraction));
}

/// Window pixels to wheel units.
pub fn units(x: f64, y: f64) -> Option<(f32, f32)> {
    with(|ui| ui.bounds.map(|_| ui.units(x, y))).flatten()
}

/// Pointer or file-drag movement, in wheel units.
pub fn pointer(x: f32, y: f32) {
    // A drag reaches the wheel here, not through its window.
    let _ = with(Ui::settle);
    run(Input::Pointer { x, y });
}

pub fn leave() {
    run(Input::Left);
}

/// Files were let go at this point, in wheel units.
pub fn dropped(x: f32, y: f32) {
    run(Input::Dropped { x, y });
}

/// The wheel ended the drag itself, and has the files or the link.
pub fn took() {
    run(Input::Took);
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
            let _ = with(|ui| ui.view.mouse = Some(at));
        }
        // The shortcut's own key repeats for as long as it is held.
        if repeat && code == vk {
            return;
        }
        if let Some(c) = by_code(code, mods)
            && !modified()
        {
            let _ = with(|ui| ui.swallow = true);
            run(Input::Typed { char: c, repeat });
            return;
        }
    }
    // Ctrl+Z takes the last conversion back. A held key does it once.
    if code == u16::from(b'Z') && down(VK_CONTROL) && !down(VK_MENU) && !down(VK_SHIFT) {
        let _ = with(|ui| ui.swallow = true);
        if !repeat {
            run(Input::Undo);
        }
        return;
    }
    if let Some(name) = named(code)
        // Escape closes even while Ctrl or Shift is down.
        && (name == Key::Escape || !modified())
    {
        run(Input::Key { key: name, repeat });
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
            run(Input::Typed { char: c, repeat });
        }
    }
}

fn point(lparam: LPARAM) -> (f64, f64) {
    let low = lparam.0 as u16 as i16;
    let high = (lparam.0 >> 16) as u16 as i16;
    (f64::from(low), f64::from(high))
}

fn tick(id: usize) {
    let id = match id {
        DWELL => TimerId::Dwell,
        HOLD => TimerId::Hold,
        IDLE => TimerId::Idle,
        NOTE => TimerId::Note,
        WARM => return warm(),
        _ => return,
    };
    run(Input::Timer(id));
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
            });
            run(Input::Tick);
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
                at.is_some_and(|at| ui.view.moved(at))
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
            if let Some((x, y)) = with(|ui| ui.units(x, y)) {
                #[cfg(feature = "e2e")]
                let _ = with(Ui::asked);
                run(Input::Press { x, y });
            }
        }
        WM_RBUTTONDOWN => run(Input::Secondary),
        WM_LBUTTONUP => {
            // SAFETY: releases the capture taken on the press, if it is still ours.
            let _ = unsafe { ReleaseCapture() };
            run(Input::Release);
        }
        // A lost capture cancels a hold.
        WM_CAPTURECHANGED => run(Input::Release),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = (wparam.0 >> 16) as u16 as i16;
            // Down (negative vertical) and right (positive horizontal) are the next set.
            let raw = if msg == WM_MOUSEWHEEL {
                -f64::from(delta)
            } else {
                f64::from(delta)
            };
            let now = Instant::now();
            let turn = with(|ui| {
                if delta % 120 == 0 && !ui.swipe.running(now) {
                    (delta != 0).then_some(raw as f32)
                } else {
                    ui.swipe.add(raw / 120.0, now)
                }
            })
            .flatten();
            if let Some(turn) = turn {
                #[cfg(feature = "e2e")]
                let _ = with(Ui::asked);
                run(Input::Scroll(turn));
            }
        }
        WM_KEYDOWN => key_down(wparam.0 as u16, repeat),
        // With Alt down a release is a system one.
        WM_KEYUP | WM_SYSKEYUP => {
            if let Some(name) = named(wparam.0 as u16) {
                run(Input::KeyUp(name));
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
            run(Input::Focus(wparam.0 as u16 != WA_INACTIVE as u16));
            return None;
        }
        WM_HOTKEY if wparam.0 == wheel::quick::ESCAPE as usize => run(Input::Escape),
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
    use whirl_core::geometry::Hit;
    use whirl_core::view::ItemRef;
    use whirl_core::wheel_state::hit_at;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    /// The everyday wheel, as the window thread holds it. There is no window.
    fn open() -> AppState {
        let app = fake::app();
        APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
        let model = wheel::sample(&app);
        let _ = with(|ui| ui.view.handle(Input::Model(model), Instant::now()));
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
            ui.view.state.holding = Some(item.clone());
            ui.view.hold = ui.view.model_session().zip(Some(item.clone()));
        });
        item
    }

    fn holding() -> bool {
        with(|ui| ui.view.state.holding.is_some()) == Some(true)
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
                let note = ui.view.state.model.as_ref().and_then(|m| m.note.as_ref());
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
                .filter(|&(x, y)| hit_at(&ui.view.state, x, y) == hit)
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
        let levels = || with(|ui| (ui.view.state.ring, ui.view.state.sub)).expect("state");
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
        let state = || {
            with(|ui| {
                (
                    ui.view.state.dropped,
                    ui.view.waits_for_a_pick(),
                    ui.view.session,
                )
            })
            .expect("state")
        };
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
                .find(|&(x, y)| hit_at(&ui.view.state, x as f32, y as f32) == Hit::Slot(1))
        })
        .flatten()
        .expect("slot");
        let _ = with(|ui| {
            ui.bounds = Some(Bounds {
                x: 1000 - px,
                y: 1000 - py,
                size: SIZE as u32,
            });
            ui.view.mouse = Some((1000, 1000));
            ui.view.state.on = Some(3);
        });
        // It rests: a choice by keys stays.
        catch_up((1000, 1000));
        assert_eq!(with(|ui| ui.view.state.on), Some(Some(3)));
        let _ = with(|ui| ui.view.mouse = Some((0, 0)));
        catch_up((1000, 1000));
        assert_eq!(with(|ui| ui.view.state.on), Some(Some(1)));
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
            ui.view.entered = Instant::now().checked_sub(std::time::Duration::from_secs(1));
        });
        // Any message but the fade's own timer.
        let _ = send(WM_MOUSEMOVE, 0, 0);
        assert_eq!(with(|ui| ui.view.entered.is_none()), Some(true));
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
            ui.view.mouse = Some((360, 188));
        });
        let highlighted = || with(|ui| ui.view.state.on).flatten();
        // The first slot, 172 above the centre.
        send(WM_MOUSEMOVE, 0, 260 | (88 << 16));
        assert_eq!(highlighted(), None);
        send(WM_MOUSEMOVE, 0, 260 | (90 << 16));
        assert_eq!(highlighted(), Some(0));
    }

    #[test]
    fn a_hold_timer_with_nothing_down_cancels() {
        open();
        hold();
        tick(HOLD);
        assert!(!holding());
    }
}
