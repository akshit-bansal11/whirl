//! The wheel on screen: it hands mouse, keys and timers to [`View`], carries out what comes back,
//! and draws. Everything here runs on the main thread. The state is never held while a call can
//! come back here: taking the panel off the screen takes the keyboard from it at once.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use objc2::{class, msg_send};
use whirl_app::session::{self, AppState, converting};
use whirl_app::swipe::Swipe;
use whirl_app::view::{Close, Effect, Input, TimerId, View};
use whirl_core::config::Look;
use whirl_core::geometry::SIZE;
use whirl_core::layout::Bounds;
use whirl_core::view::WheelModel;
use whirl_core::wheel_state::Key;
use whirl_render::{Order, Rect, Renderer, Surface};

use super::contrast::colours;
use super::sys::{Id, after, ns, text};
use super::{files, hotkey, panel};

/// How opaque the fade starts.
const FIRST_OPACITY: f64 = 0.6;
/// How long after start the fonts are loaded, so that the first open is as quick as the rest.
const WARM_MS: u32 = 1000;
/// The time of one frame of a movement.
const FRAME_MS: u32 = 16;
/// How far a touch pad scrolls for one set.
const SCROLL_STEP: f64 = 40.0;

#[derive(Default)]
struct Ui {
    view: View,
    surface: Option<Surface>,
    /// In points, and the pixels of one point.
    bounds: Option<(Bounds, f64)>,
    painted: Option<u32>,
    /// A next frame is asked for.
    ticking: bool,
    swipe: Swipe,
    #[cfg(feature = "e2e")]
    line: String,
}

thread_local! {
    /// The wheel size of the look, as a part of the usual one.
    static FACTOR: Cell<f64> = const { Cell::new(1.0) };
    static UI: RefCell<Ui> = RefCell::default();
    /// Kept once made: the fonts are what make a first draw slow.
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    /// The timers that are still wanted: a later start or stop makes an earlier one stale.
    static TIMERS: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
}

/// `None` while the state is already borrowed, which only a call back during a draw could do.
fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().map(|mut ui| f(&mut ui)))
}

pub fn app() -> Option<AppState> {
    APP.with_borrow(Clone::clone)
}

/// The look of the next wheel.
pub fn set_look(look: &Look) {
    FACTOR.set(f64::from(look.wheel_size) / 100.0);
    renderer(|renderer| renderer.set_look(look));
}

pub fn wheel_factor() -> f64 {
    FACTOR.get()
}

fn renderer<R>(f: impl FnOnce(&mut Renderer) -> R) -> R {
    RENDERER.with_borrow_mut(|slot| {
        f(slot.get_or_insert_with(|| {
            let mut renderer = Renderer::new();
            renderer.own_dir = files::icons();
            renderer.pictures_dir = files::icons();
            renderer
        }))
    })
}

/// Makes the hidden panel.
pub fn init(app: &AppState) {
    APP.with_borrow_mut(|slot| *slot = Some(app.clone()));
    if !panel::create() {
        tracing::error!("no wheel window");
        std::process::exit(1);
    }
    after(WARM_MS, warm);
}

/// Loads the fonts by drawing a wheel nobody sees. The pixels are freed again.
fn warm() {
    let Some(app) = app() else {
        return;
    };
    let model = session::sample(&app);
    let start = Instant::now();
    renderer(|renderer| {
        let _ = renderer.preview(model, 0, None, SIZE as u32, &colours());
    });
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    tracing::info!("warmed ms={ms:.1}");
}

/// macOS's "reduce motion", the other way round.
pub(super) fn motion() -> bool {
    // SAFETY: reads one setting of the workspace.
    let reduced: bool = unsafe {
        let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    };
    !reduced
}

/// The side of the wheel's pixels.
fn side(bounds: Bounds, scale: f64) -> u32 {
    (f64::from(bounds.size) * scale).round() as u32
}

impl Ui {
    /// A place in the panel in points, in wheel units.
    fn units(&self, (x, y): (f64, f64)) -> (f32, f32) {
        let size = self.bounds.map_or(SIZE, |(b, _)| f64::from(b.size.max(1)));
        ((x * SIZE / size) as f32, (y * SIZE / size) as f32)
    }

    fn draw(&mut self) {
        let (Some((_, scale)), Some(session)) = (self.bounds, self.view.model_session()) else {
            return;
        };
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let Some((frame, moves)) = self.view.picture(Instant::now(), motion()) else {
            return;
        };
        let changed =
            renderer(|renderer| renderer.draw(surface, &self.view.state, frame, &colours()));
        // ponytail: the whole picture each time, as a layer takes no part of one.
        if changed.is_some() {
            let size = surface.size() as usize;
            let mut pixels = vec![0; size * size * 4];
            let all = Rect {
                x: 0,
                y: 0,
                width: surface.size(),
                height: surface.size(),
            };
            if surface.copy_to(&mut pixels, size * 4, Order::Rgba, all) {
                panel::present(pixels, size, scale);
            }
        }
        panel::set_alpha(FIRST_OPACITY + (1.0 - FIRST_OPACITY) * f64::from(frame.enter));
        if moves && !self.ticking {
            self.ticking = true;
            after(FRAME_MS, || {
                let _ = with(|ui| ui.ticking = false);
                run(Input::Tick);
            });
        }
        if self.painted != Some(session) {
            self.painted = Some(session);
            panel::flush();
            if let Some(t0) = app().and_then(|app| session::opened_at(&app, session)) {
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                tracing::info!("painted session={session} ms={ms:.1}");
            }
        }
        #[cfg(feature = "e2e")]
        self.log_state();
    }

    /// What is on screen and where, so that a test can read it and point at it.
    #[cfg(feature = "e2e")]
    fn log_state(&mut self) {
        use whirl_app::look;
        use whirl_core::wheel_state::note_of;
        let Some((bounds, _)) = self.bounds else {
            return;
        };
        let k = f64::from(bounds.size) / SIZE;
        let (slots, kids) = look::sectors(&self.view.state);
        let mut at = String::new();
        for drawn in slots.iter().chain(&kids) {
            let Some(item) = drawn.item else {
                continue;
            };
            let place = look::place_of(drawn, item);
            let x = bounds.x + (f64::from(place.x) * k).round() as i32;
            let y = bounds.y + (f64::from(place.icon_y) * k).round() as i32;
            at.push_str(&format!("{}@{x},{y};", item.label));
        }
        let line = format!(
            "state session={:?} ring={:?} progress={} note={:?} at=[{at}]",
            self.view.model_session(),
            self.view.state.ring,
            self.view.state.progress.is_some(),
            note_of(&self.view.state).map(|n| n.text.as_str()),
        );
        if line != self.line {
            tracing::info!("{line}");
            self.line = line;
        }
    }
}

/// Hands `input` to the wheel and carries out what comes back.
pub fn run(input: Input) {
    let Some(effects) = with(|ui| ui.view.handle(input, Instant::now())) else {
        return;
    };
    for effect in effects {
        carry_out(effect);
    }
}

const fn timer(id: TimerId) -> usize {
    match id {
        TimerId::Dwell => 0,
        TimerId::Hold => 1,
        TimerId::Idle => 2,
        TimerId::Note => 3,
    }
}

/// Makes the timer `id` stale, and returns the number a new one has.
fn stop(id: TimerId) -> u32 {
    let mut all = TIMERS.get();
    all[timer(id)] = all[timer(id)].wrapping_add(1);
    TIMERS.set(all);
    all[timer(id)]
}

fn start(id: TimerId, ms: u32) {
    let number = stop(id);
    after(ms, move || {
        if TIMERS.get()[timer(id)] == number {
            run(Input::Timer(id));
        }
    });
}

/// Says `words` to VoiceOver.
pub(super) fn announce(words: &str) {
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        #[link_name = "NSAccessibilityAnnouncementRequestedNotification"]
        static ANNOUNCEMENT: Id;
        #[link_name = "NSAccessibilityAnnouncementKey"]
        static WORDS_KEY: Id;
        #[link_name = "NSAccessibilityPriorityKey"]
        static PRIORITY_KEY: Id;
        fn NSAccessibilityPostNotificationWithUserInfo(element: Id, notification: Id, info: Id);
    }
    // SAFETY: the constants are AppKit's own; the dictionary and the application outlive the
    // call. 90 is the priority "high".
    unsafe {
        let info: Id = msg_send![class!(NSMutableDictionary), dictionary];
        let words = ns(words);
        let high: Id = msg_send![class!(NSNumber), numberWithInteger: 90isize];
        let _: () = msg_send![info, setObject: &*words, forKey: WORDS_KEY];
        let _: () = msg_send![info, setObject: high, forKey: PRIORITY_KEY];
        let application: Id = msg_send![class!(NSApplication), sharedApplication];
        NSAccessibilityPostNotificationWithUserInfo(application, ANNOUNCEMENT, info);
    }
}

/// Reads Escape while the wheel is on screen and `keyboard` is elsewhere.
fn watch_escape(keyboard: bool) {
    let shown = with(|ui| ui.bounds.is_some()) == Some(true);
    hotkey::watch_escape(!keyboard && shown);
}

/// Nothing is borrowed here: most of this can come back.
fn carry_out(effect: Effect) {
    match effect {
        Effect::Draw => {
            let _ = with(Ui::draw);
        }
        Effect::StartTimer(id, ms) => start(id, ms),
        Effect::StopTimer(id) => {
            stop(id);
        }
        Effect::Then(after) => run(Input::Then(after)),
        Effect::WatchEscape(wanted) => watch_escape(!wanted),
        Effect::Announce(words) => announce(&words),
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
            let _ = session::activate(app, session, &item);
        }
        Effect::Hold {
            session,
            item,
            by_pointer,
        } => {
            // The main button, or Return, by their Windows codes.
            let by = if by_pointer { 0x01 } else { 0x0D };
            let _ = session::begin_hold(app, session, item, by);
        }
        Effect::Held { session, item } => {
            if session::still_held(app) {
                let _ = session::activate(app, session, &item);
            } else {
                // Its release never arrived.
                run(Input::Release);
            }
        }
        Effect::CancelHold => session::cancel_hold(app),
        Effect::CancelConvert => converting::cancel(app),
        Effect::Hush => converting::hush(app),
        Effect::Undo => converting::undo(app),
        Effect::Close(Close::Released) => session::close(app, "release"),
        Effect::Close(Close::Escape) => session::close(app, "esc"),
        Effect::Close(Close::Session { session, idle }) => {
            session::close_wheel(app, session, idle);
        }
        Effect::RingOpened(session) => session::ring_opened(app, session),
        Effect::DropKept(session) => session::drop_kept(app, session),
        Effect::Children { session, item } => {
            if let Ok(items) = session::ring_children(app, session, &item) {
                run(Input::Children {
                    session,
                    item_ref: item,
                    items,
                });
            }
        }
        Effect::Blur => session::blur(app),
        // Carried out before.
        Effect::Draw
        | Effect::StartTimer(..)
        | Effect::StopTimer(_)
        | Effect::Then(_)
        | Effect::WatchEscape(_)
        | Effect::Announce(_) => {}
    }
}

/// Puts an empty wheel at `bounds` without the keyboard. False when nothing can be drawn.
pub fn show(bounds: Bounds, scale: f64) -> bool {
    let Some(surface) = Surface::new(side(bounds, scale)) else {
        tracing::warn!("no surface");
        return false;
    };
    let at = panel::pointer();
    let ready = with(|ui| {
        ui.surface = Some(surface);
        ui.bounds = Some((bounds, scale));
        // A panel that opens under the pointer may get a move: that one is not a move.
        ui.view.mouse = Some(at);
    })
    .is_some();
    if ready {
        panel::show(bounds);
        #[cfg(feature = "e2e")]
        tracing::info!(
            "shown pointer={},{} x={} y={} size={} scale={scale}",
            at.0,
            at.1,
            bounds.x,
            bounds.y,
            bounds.size
        );
    }
    ready
}

pub fn set_model(model: WheelModel) {
    run(Input::Model(model));
    // Called once the keyboard was asked for, so a wheel that has it takes no Escape.
    watch_escape(panel::is_key());
}

unsafe extern "C" {
    /// Gives the pages of freed memory back to the system.
    fn malloc_zone_pressure_relief(zone: *const u8, goal: usize) -> usize;
}

/// Takes the panel off the screen and frees what only an open wheel needs.
pub fn close() {
    for id in [TimerId::Dwell, TimerId::Hold, TimerId::Idle, TimerId::Note] {
        stop(id);
    }
    // Before the panel goes, so that losing the keyboard finds no wheel.
    let _ = with(|ui| *ui = Ui::default());
    panel::hide();
    hotkey::watch_escape(false);
    RENDERER.with_borrow_mut(|renderer| {
        if let Some(renderer) = renderer {
            renderer.trim();
        }
    });
    // SAFETY: no zone and no goal mean all of every zone.
    unsafe { malloc_zone_pressure_relief(std::ptr::null(), 0) };
}

/// The pointer, or a dragged file, is at this place in the panel.
fn pointer(at: (f64, f64)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Pointer { x, y });
    }
}

/// The mouse moved. A choice made by keys stays while it rests.
pub fn moved(at: (f64, f64)) {
    let now = panel::pointer();
    if with(|ui| ui.view.moved(now)) == Some(true) {
        pointer(at);
    }
}

pub fn drag_over(at: (f64, f64)) {
    pointer(at);
}

pub fn press(at: (f64, f64)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Press { x, y });
    }
}

pub fn release() {
    run(Input::Release);
}

/// Command+Z takes the last conversion back; a held key does it once. False for any other key.
pub fn undo_key(event: Id) -> bool {
    // SAFETY: `event` is the key event this call arrived with.
    let (flags, repeat, typed): (usize, bool, Id) = unsafe {
        (
            msg_send![event, modifierFlags],
            msg_send![event, isARepeat],
            msg_send![event, charactersIgnoringModifiers],
        )
    };
    let flags = flags as u64;
    let others = flags & !hotkey::COMMAND;
    if flags & hotkey::COMMAND == 0
        || others & hotkey::SHIFT != 0
        || modified(others)
        || !text(typed).is_some_and(|it| it.eq_ignore_ascii_case("z"))
    {
        return false;
    }
    if !repeat {
        run(Input::Undo);
    }
    true
}

pub fn secondary() {
    run(Input::Secondary);
}

pub fn leave() {
    run(Input::Left);
}

/// Scrolling down or moving the content left is the next set. A touch pad sends many small steps.
pub fn scroll(x: f64, y: f64, precise: bool) {
    let now = Instant::now();
    let step = with(|ui| {
        if !precise {
            let delta = if y != 0.0 { y } else { x };
            return (delta != 0.0 && delta.is_finite()).then_some(-delta as f32);
        }
        let delta = if x.abs() > y.abs() { x } else { y };
        ui.swipe.add(-delta / SCROLL_STEP, now)
    })
    .flatten();
    if let Some(step) = step {
        run(Input::Scroll(step));
    }
}

/// Where the Quick shortcut's modifiers are not counted as held.
fn modified(flags: u64) -> bool {
    let held = app()
        .and_then(|app| session::quick::chord(&app))
        .map_or(0, |chord| chord.0);
    [
        (hotkey::OPTION, 0x1),
        (hotkey::CONTROL, 0x2),
        (hotkey::COMMAND, 0x8),
    ]
    .into_iter()
    .any(|(mask, flag)| held & flag == 0 && flags & mask != 0)
}

fn named(code: u16) -> Option<Key> {
    Some(match code {
        53 => Key::Escape,
        36 | 76 => Key::Enter,
        123 => Key::Left,
        124 => Key::Right,
        126 => Key::Up,
        125 => Key::Down,
        116 => Key::PageUp,
        121 => Key::PageDown,
        51 => Key::Backspace,
        _ => return None,
    })
}

fn code_of(event: Id) -> u16 {
    // SAFETY: `event` is a key event.
    unsafe { msg_send![event, keyCode] }
}

pub fn key_down(event: Id) {
    let code = code_of(event);
    // SAFETY: `event` is the key event this call arrived with.
    let (flags, repeat): (usize, bool) =
        unsafe { (msg_send![event, modifierFlags], msg_send![event, isARepeat]) };
    let flags = flags as u64;
    let quick = app().is_some_and(|app| session::quick::chord(&app).is_some());
    if quick {
        // A key was used last: the mouse counts again once it moves from here.
        let at = panel::pointer();
        let _ = with(|ui| ui.view.mouse = Some(at));
    }
    if let Some(key) = named(code) {
        if key == Key::Enter {
            hotkey::set_enter(true);
        }
        // Escape closes even while Control or Command is down.
        if key == Key::Escape || !modified(flags) {
            run(Input::Key { key, repeat });
        }
        return;
    }
    if (repeat && quick) || modified(flags) {
        return;
    }
    // SAFETY: as above. While the shortcut is held, what Option makes of a key is not meant.
    let typed: Id = unsafe {
        if quick {
            msg_send![event, charactersIgnoringModifiers]
        } else {
            msg_send![event, characters]
        }
    };
    for char in text(typed).unwrap_or_default().chars() {
        // AppKit names the function keys by characters of the private use area.
        if !char.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&char) {
            run(Input::Typed { char, repeat });
        }
    }
}

pub fn key_up(event: Id) {
    if let Some(key) = named(code_of(event)) {
        if key == Key::Enter {
            hotkey::set_enter(false);
        }
        run(Input::KeyUp(key));
    }
    modifiers_changed();
}

/// A key of the Quick shortcut may have come up.
pub fn modifiers_changed() {
    if let Some(app) = app() {
        app.post(session::quick::key_up);
    }
}

pub fn focus(focused: bool) {
    // A panel taken off the screen loses the keyboard: that is not a loss of the wheel's.
    if with(|ui| ui.bounds.is_some()) == Some(true) {
        run(Input::Focus(focused));
    }
}

pub fn escape() {
    run(Input::Escape);
}

/// The Quick shortcut was let go.
pub fn let_go() {
    // A move still in the queue counts.
    let now = panel::pointer();
    let at = with(|ui| {
        let new = ui.view.moved(now);
        let (bounds, _) = ui.bounds.filter(|_| new)?;
        Some((f64::from(now.0 - bounds.x), f64::from(now.1 - bounds.y)))
    })
    .flatten();
    if let Some(at) = at {
        pointer(at);
    }
    run(Input::LetGo);
}

pub fn progress(fraction: f32) {
    run(Input::Progress(fraction));
}

pub fn amount(words: String) {
    run(Input::Amount(words));
}

pub fn dropped(at: (f64, f64)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Dropped { x, y });
    }
}
