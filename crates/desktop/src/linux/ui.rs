//! The wheel on screen: it hands mouse, keys and timers to [`View`], carries out what comes back,
//! and draws. Everything here runs on the thread of the wheel. The state is never held while a
//! call can come back here.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use whirl_app::session::{self, AppState, converting};
use whirl_app::view::{Close, Effect, Input, TimerId, View};
use whirl_core::config::Look;
use whirl_core::geometry::SIZE;
use whirl_core::layout::Bounds;
use whirl_core::view::WheelModel;
use whirl_core::wheel_state::Key;
use whirl_render::{Colours, Order, Renderer, Surface};

use super::display::get as display;
use super::keys;
use super::{files, sys};

/// How long after start the fonts are loaded, so that the first open is as quick as the rest.
const WARM: Duration = Duration::from_millis(1000);
/// The time of one frame of a movement.
const FRAME: Duration = Duration::from_millis(16);
const TIMERS: [TimerId; 4] = [TimerId::Dwell, TimerId::Hold, TimerId::Idle, TimerId::Note];

#[derive(Default)]
struct Ui {
    view: View,
    surface: Option<Surface>,
    /// The surface as the window takes it.
    pixels: Vec<u8>,
    bounds: Option<Bounds>,
    painted: Option<u32>,
    /// The window is cut for an open ring.
    ringed: bool,
    #[cfg(feature = "e2e")]
    line: String,
}

/// What is due, and when.
#[derive(Clone, Copy, Default)]
struct Due {
    timers: [Option<Instant>; 4],
    frame: Option<Instant>,
    warm: Option<Instant>,
}

thread_local! {
    /// The wheel size of the look, as a part of the usual one.
    static FACTOR: Cell<f64> = const { Cell::new(1.0) };
    static UI: RefCell<Ui> = RefCell::default();
    /// Kept once made: the fonts are what make a first draw slow.
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static DUE: Cell<Due> = Cell::new(Due::default());
}

/// `None` while the state is already borrowed, which only a call back during a draw could do.
fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().map(|mut ui| f(&mut ui)))
}

fn app() -> Option<AppState> {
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

fn due(change: impl FnOnce(&mut Due)) {
    let mut all = DUE.get();
    change(&mut all);
    DUE.set(all);
}

pub fn init(app: &AppState) {
    APP.with_borrow_mut(|slot| *slot = Some(app.clone()));
    due(|d| d.warm = Some(Instant::now() + WARM));
}

/// When the loop has to call [`fire`] next.
pub fn deadline() -> Option<Instant> {
    let d = DUE.get();
    d.timers
        .into_iter()
        .chain([d.frame, d.warm])
        .flatten()
        .min()
}

/// Carries out what is due.
pub fn fire() {
    let now = Instant::now();
    let past = |at: Option<Instant>| at.is_some_and(|at| at <= now);
    if past(DUE.get().warm) {
        due(|d| d.warm = None);
        warm();
    }
    if past(DUE.get().frame) {
        due(|d| d.frame = None);
        run(Input::Tick);
    }
    for (i, id) in TIMERS.into_iter().enumerate() {
        if past(DUE.get().timers[i]) {
            due(|d| d.timers[i] = None);
            run(Input::Timer(id));
        }
    }
}

/// Loads the fonts by drawing a wheel nobody sees. The pixels are freed again.
fn warm() {
    let Some(app) = app() else {
        return;
    };
    let model = session::sample(&app);
    let start = Instant::now();
    renderer(|renderer| {
        let _ = renderer.preview(model, 0, None, SIZE as u32, &Colours::slate());
        renderer.trim();
    });
    sys::trim_memory();
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    tracing::info!("warmed ms={ms:.1}");
}

impl Ui {
    /// A place in the window in pixels, in wheel units.
    fn units(&self, (x, y): (i16, i16)) -> (f32, f32) {
        let size = self.bounds.map_or(SIZE, |b| f64::from(b.size.max(1)));
        let unit = |v: i16| (f64::from(v) * SIZE / size) as f32;
        (unit(x), unit(y))
    }

    fn draw(&mut self) {
        let (Some(bounds), Some(session)) = (self.bounds, self.view.model_session()) else {
            return;
        };
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        // ponytail: always animated; Linux has no setting for that which every desktop keeps.
        let Some((frame, moves)) = self.view.picture(Instant::now(), true) else {
            return;
        };
        let ringed = self.view.state.ring.is_some();
        if ringed != self.ringed {
            self.ringed = ringed;
            display().shape(bounds.size, ringed);
        }
        let changed =
            renderer(|renderer| renderer.draw(surface, &self.view.state, frame, &Colours::slate()));
        let size = surface.size();
        if let Some(rect) = changed
            && surface.copy_to(&mut self.pixels, size as usize * 4, Order::Bgra, rect)
        {
            display().present(&self.pixels, size, rect.y, rect.height);
        }
        if moves {
            due(|d| {
                d.frame.get_or_insert_with(|| Instant::now() + FRAME);
            });
        }
        if self.painted != Some(session) {
            self.painted = Some(session);
            if let Some(t0) = app().and_then(|app| session::opened_at(&app, session)) {
                // A round trip, so that the time holds the server's work.
                display().sync();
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
        let Some(bounds) = self.bounds else {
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

fn timer(id: TimerId, at: Option<Instant>) {
    if let Some(i) = TIMERS.iter().position(|&t| t == id) {
        due(|d| d.timers[i] = at);
    }
}

/// Reads Escape while the wheel is on screen and `keyboard` is elsewhere.
fn watch_escape(keyboard: bool) {
    let shown = with(|ui| ui.bounds.is_some()) == Some(true);
    display().watch_escape(!keyboard && shown);
}

/// Nothing is borrowed here: most of this can come back.
fn carry_out(effect: Effect) {
    let Some(app) = app() else {
        return;
    };
    match effect {
        Effect::Draw => {
            let _ = with(Ui::draw);
        }
        Effect::StartTimer(id, ms) => {
            timer(id, Some(Instant::now() + Duration::from_millis(ms.into())));
        }
        Effect::StopTimer(id) => timer(id, None),
        Effect::Then(after) => run(Input::Then(after)),
        Effect::WatchEscape(wanted) => watch_escape(!wanted),
        // ponytail: nothing is said aloud; a screen reader needs the wheel on the AT-SPI bus.
        Effect::Announce(_) => {}
        Effect::Run { session, item } => {
            let _ = session::activate(&app, session, &item);
        }
        Effect::Hold {
            session,
            item,
            by_pointer,
        } => {
            // The main button, or Return, by their Windows codes.
            let by = if by_pointer { 0x01 } else { 0x0D };
            let _ = session::begin_hold(&app, session, item, by);
        }
        Effect::Held { session, item } => {
            if session::still_held(&app) {
                let _ = session::activate(&app, session, &item);
            } else {
                // Its release never arrived.
                run(Input::Release);
            }
        }
        Effect::CancelHold => session::cancel_hold(&app),
        Effect::CancelConvert => converting::cancel(&app),
        Effect::Hush => converting::hush(&app),
        Effect::Undo => converting::undo(&app),
        Effect::Close(Close::Released) => session::close(&app, "release"),
        Effect::Close(Close::Escape) => session::close(&app, "esc"),
        Effect::Close(Close::Session { session, idle }) => {
            session::close_wheel(&app, session, idle);
        }
        Effect::RingOpened(session) => session::ring_opened(&app, session),
        Effect::DropKept(session) => session::drop_kept(&app, session),
        Effect::Children { session, item } => {
            if let Ok(items) = session::ring_children(&app, session, &item) {
                run(Input::Children {
                    session,
                    item_ref: item,
                    items,
                });
            }
        }
        Effect::Blur => session::blur(&app),
    }
}

/// Puts an empty wheel at `bounds` without the keyboard. False when nothing can be drawn.
pub fn show(bounds: Bounds) -> bool {
    let size = display().pixels(bounds.size);
    let Some(surface) = Surface::new(size) else {
        tracing::warn!("no surface");
        return false;
    };
    let (px, py) = display().pointer();
    let at = (i32::from(px), i32::from(py));
    let ready = with(|ui| {
        ui.surface = Some(surface);
        ui.pixels = vec![0; (size * size * 4) as usize];
        ui.bounds = Some(bounds);
        ui.ringed = false;
        // A window that opens under the pointer may get a move: that one is not a move.
        ui.view.mouse = Some(at);
    })
    .is_some()
        && display().show(bounds);
    #[cfg(feature = "e2e")]
    if ready {
        tracing::info!(
            "shown pointer={px},{py} x={} y={} size={}",
            bounds.x,
            bounds.y,
            bounds.size
        );
    }
    ready
}

pub fn set_model(model: WheelModel) {
    run(Input::Model(model));
    display().settle();
    // Called once the keyboard was asked for, so a wheel that has it takes no Escape.
    watch_escape(display().has_keyboard());
}

/// Takes the window off the screen and frees what only an open wheel needs.
pub fn close() {
    due(|d| {
        d.timers = [None; 4];
        d.frame = None;
    });
    // Before the window goes, so that losing the keyboard finds no wheel.
    let _ = with(|ui| *ui = Ui::default());
    display().hide();
    display().watch_escape(false);
    RENDERER.with_borrow_mut(|renderer| {
        if let Some(renderer) = renderer {
            renderer.trim();
        }
    });
    sys::trim_memory();
}

/// The window has to be painted again.
pub fn expose() {
    let _ = with(|ui| {
        if let Some(bounds) = ui.bounds {
            let size = display().pixels(bounds.size);
            display().present(&ui.pixels, size, 0, size);
        }
    });
}

/// The pointer, or a dragged file, is at this place in the window.
fn pointer(at: (i16, i16)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Pointer { x, y });
    }
}

/// The place on the screen in the window.
pub fn local((x, y): (i16, i16)) -> (i16, i16) {
    let corner = with(|ui| ui.bounds.map(|b| (b.x, b.y))).flatten();
    let (left, top) = corner.unwrap_or_default();
    ((i32::from(x) - left) as i16, (i32::from(y) - top) as i16)
}

/// The mouse moved. A choice made by keys stays while it rests.
pub fn moved(at: (i16, i16), (x, y): (i16, i16)) {
    if with(|ui| ui.view.moved((x.into(), y.into()))) == Some(true) {
        pointer(at);
    }
}

pub fn drag_over(at: (i16, i16)) {
    pointer(at);
}

pub fn press(at: (i16, i16)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Press { x, y });
    }
}

pub fn release() {
    run(Input::Release);
}

pub fn secondary() {
    run(Input::Secondary);
}

pub fn leave() {
    run(Input::Left);
}

/// Below zero is the set before.
pub fn scroll(delta: f32) {
    run(Input::Scroll(delta));
}

/// Where the Quick shortcut's modifiers are not counted as held.
fn modified(state: u16) -> bool {
    let held = app()
        .and_then(|app| session::quick::chord(&app))
        .map_or(0, |chord| chord.0);
    let held = keys::x_mods(held);
    [keys::MOD1, keys::CONTROL, keys::MOD4]
        .into_iter()
        .any(|mask| held & mask == 0 && state & mask != 0)
}

pub fn key_down(code: u8, state: u16, repeat: bool) {
    let sym = display().sym(code, state);
    let quick = app().is_some_and(|app| session::quick::chord(&app).is_some());
    if quick {
        // A key was used last: the mouse counts again once it moves from here.
        let (px, py) = display().pointer();
        let _ = with(|ui| ui.view.mouse = Some((px.into(), py.into())));
    }
    // Ctrl+Z takes the last conversion back. A held key does it once.
    let held = state & (keys::CONTROL | keys::MOD1 | keys::SHIFT);
    if keys::char_of(sym).is_some_and(|c| c.eq_ignore_ascii_case(&'z')) && held == keys::CONTROL {
        if !repeat {
            run(Input::Undo);
        }
        return;
    }
    if let Some(key) = keys::named(sym) {
        // Escape closes even while Control or Super is down.
        if key == Key::Escape || !modified(state) {
            run(Input::Key { key, repeat });
        }
        return;
    }
    if (repeat && quick) || modified(state) {
        return;
    }
    if let Some(char) = keys::char_of(sym) {
        run(Input::Typed { char, repeat });
    }
}

pub fn key_up(code: u8, state: u16) {
    let sym = display().sym(code, state);
    if let Some(key) = keys::named(sym) {
        run(Input::KeyUp(key));
    }
}

pub fn focus(focused: bool) {
    // A window taken off the screen loses the keyboard: that is not a loss of the wheel's.
    if with(|ui| ui.bounds.is_some()) == Some(true) {
        run(Input::Focus(focused));
    }
}

pub fn escape() {
    run(Input::Escape);
}

/// The Quick shortcut was let go.
pub fn let_go() {
    #[cfg(feature = "e2e")]
    tracing::info!("let go");
    // A move still in the queue counts.
    let (px, py) = display().pointer();
    if with(|ui| ui.bounds.is_some() && ui.view.moved((px.into(), py.into()))) == Some(true) {
        pointer(local((px, py)));
    }
    run(Input::LetGo);
}

pub fn progress(fraction: f32) {
    run(Input::Progress(fraction));
}

pub fn amount(words: String) {
    run(Input::Amount(words));
}

pub fn dropped(at: (i16, i16)) {
    if let Some((x, y)) = with(|ui| ui.units(at)) {
        run(Input::Dropped { x, y });
    }
}
