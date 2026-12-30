//! Wheel sessions. A session starts in `open` or `notify` and ends when it is taken. Everything
//! runs on the thread of the wheel window; other threads hand work over with `AppState::post`.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use whirl_core::config::{Action, Config, PickMode};
use whirl_core::keys::accelerator;
use whirl_core::store::Loaded;
use whirl_core::view::{
    Context, Hold, ItemRef, Mode, Note, Session, SessionAction, ViewItem, WheelModel, add_windows,
    config_session, lookup, take_action,
};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::{context, drag, drop_target, input, run, shell_hotkey, ui, window};

pub mod converting;
pub mod quick;

pub use converting::open_for;

/// What the program around the wheel does for it. Each may be called from the wheel's thread
/// only, except `quit`.
pub trait Host: Send + Sync {
    fn set_tooltip(&self, text: &str);
    fn set_converting(&self, converting: bool);
    fn set_undo(&self, available: bool);
    fn open_settings(&self);
    /// Settings on the Add-ons page.
    fn open_addons(&self) {}
    /// Quit has started, or was given up.
    fn set_quitting(&self, _quitting: bool) {}
    /// Ends the program. From any thread.
    fn quit(&self);
}

/// Work for the wheel's thread.
type Task = Box<dyn FnOnce(&AppState) + Send>;

/// The one shared state of the program. Cloning it shares it.
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

pub struct Shared {
    config: Mutex<Config>,
    /// A config load problem, shown with the first wheel only.
    problem: Mutex<Option<String>>,
    session: Mutex<Option<Session>>,
    hold: Mutex<Hold>,
    /// Set while the Quick shortcut holds a wheel open.
    quick: Mutex<Option<quick::Quick>>,
    next: AtomicU32,
    previous: AtomicIsize,
    /// The key or mouse button that started the hold.
    held_by: AtomicU16,
    t0: Mutex<Option<Instant>>,
    started: Instant,
    /// The session whose files were dropped and wait for a pick. 0 is none.
    dropped: AtomicU32,
    /// The session that took the keyboard after a drop with no ring: a blur leaves it open.
    kept: AtomicU32,
    job: Mutex<Option<converting::Job>>,
    /// The dragged link of the wheel that shows one.
    link: Mutex<Option<converting::Open>>,
    /// The session that is loading, and what tells its caller that the wheel has closed.
    loading: Mutex<Option<(u32, Arc<AtomicBool>)>>,
    last: Mutex<Option<converting::Last>>,
    reader: context::Reader,
    /// An action is being carried out.
    running: Arc<AtomicBool>,
    /// Quit has started: nothing new opens or runs.
    quitting: AtomicBool,
    queue: Mutex<Vec<Task>>,
    pub(crate) host: Box<dyn Host>,
}

impl std::ops::Deref for AppState {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.0
    }
}

/// Something the shared state can be had from.
pub trait Handle {
    fn state(&self) -> Option<AppState>;
}

impl Handle for AppState {
    fn state(&self) -> Option<AppState> {
        Some(self.clone())
    }
}

/// Held while an action runs; dropping it lets the next one start.
struct Running(Arc<AtomicBool>);

impl Running {
    fn claim(flag: &Arc<AtomicBool>) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then(|| Self(Arc::clone(flag)))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl AppState {
    pub fn new(loaded: Loaded, host: Box<dyn Host>) -> Self {
        Self(Arc::new(Shared {
            config: Mutex::new(loaded.config),
            problem: Mutex::new(loaded.problem),
            session: Mutex::default(),
            hold: Mutex::default(),
            quick: Mutex::default(),
            next: AtomicU32::new(0),
            held_by: AtomicU16::default(),
            previous: AtomicIsize::new(0),
            t0: Mutex::default(),
            started: Instant::now(),
            dropped: AtomicU32::new(0),
            kept: AtomicU32::new(0),
            job: Mutex::default(),
            link: Mutex::default(),
            loading: Mutex::default(),
            last: Mutex::default(),
            reader: context::Reader::start(),
            running: Arc::default(),
            quitting: AtomicBool::new(false),
            queue: Mutex::default(),
            host,
        }))
    }

    /// Runs `task` on the wheel's thread, after what it is doing now. From any thread.
    pub fn post(&self, task: impl FnOnce(&AppState) + Send + 'static) {
        lock(&self.queue).push(Box::new(task));
        window::wake();
    }

    /// What was posted. Only the wheel window calls this.
    pub fn run_queued(&self) {
        let tasks = std::mem::take(&mut *lock(&self.queue));
        for task in tasks {
            task(self);
        }
    }

    pub fn quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn set_quitting(&self, quitting: bool) {
        self.quitting.store(quitting, Ordering::SeqCst);
        self.host.set_quitting(quitting);
    }

    /// The loaded config. A wheel copies what it needs when it opens.
    pub fn config(&self) -> MutexGuard<'_, Config> {
        lock(&self.config)
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn next_session(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn current(state: &AppState) -> Option<u32> {
    lock(&state.session).as_ref().map(|s| s.model.session)
}

/// Makes the wheel window on this thread, which must then run a message loop.
pub fn create(app: &AppState) -> windows::core::Result<HWND> {
    let hwnd = ui::init(app)?;
    drop_target::install(app);
    Ok(hwnd)
}

/// Puts an empty wheel at the cursor without giving it focus.
fn show() -> Option<isize> {
    let (Some(hwnd), Some(bounds)) = (window::handle(), window::place()) else {
        tracing::warn!("open failed: no window or monitor");
        return None;
    };
    ui::show(bounds).then_some(hwnd)
}

/// Gives the shown wheel the keyboard. Without it, keys meant for the wheel would go into the
/// user's document, so a refusal hides the window again.
fn claim_keyboard(hwnd: isize) -> bool {
    let focused = take_keyboard(
        hwnd,
        || window::set_foreground(hwnd),
        || {
            // A refusal shows in the check that follows.
            let _ = win::windows::focus(hwnd);
        },
        window::foreground,
    );
    if !focused {
        ui::close();
        tracing::info!("close reason=nofocus");
    }
    focused
}

/// A wheel that only shows a note. It closes on its own timer.
fn is_notice(model: &WheelModel) -> bool {
    model.note.is_some() && model.sets.is_empty()
}

/// Brings `hwnd` to the front, trying a second way once. True when it is there.
fn take_keyboard(
    hwnd: isize,
    first: impl FnOnce(),
    retry: impl FnOnce(),
    front: impl Fn() -> isize,
) -> bool {
    first();
    if front() == hwnd {
        return true;
    }
    retry();
    front() == hwnd
}

/// The everyday wheel as it opens, to draw once out of sight.
pub fn sample(app: &AppState) -> WheelModel {
    config_session(&app.config(), Context::Everyday, 0, Mode::Hotkey).model
}

/// When the shortcut was pressed for the session `id`, if a press opened it.
pub fn opened_at(app: &AppState, id: u32) -> Option<Instant> {
    if current(app) != Some(id) {
        return None;
    }
    *lock(&app.t0)
}

/// Opens the wheel at the cursor, or closes it when it is already open. From any thread.
pub fn open(app: &impl Handle) {
    if let Some(app) = app.state() {
        app.post(|app| toggle(app, None));
    }
}

/// [`open`] by the shortcut, which is then held down.
pub fn press(app: &impl Handle) {
    if let Some(app) = app.state() {
        let chord = shell_hotkey::registered().and_then(|text| accelerator(&text).ok());
        app.post(move |app| toggle(app, chord));
    }
}

fn toggle(state: &AppState, chord: Option<(u32, u16)>) {
    let app = state;
    if current(state).is_some() {
        // A drag wheel stays: the shortcut may repeat while the file is still held.
        if drag::active() {
            return;
        }
        let dragging = drag::primary_button_down();
        close(app, "toggle");
        // A new drag gets a wheel of its own, whatever was open: a note, Undo or a running one.
        if !dragging {
            return;
        }
    }
    if state.quitting() {
        return;
    }
    lock(&state.hold).cancel();
    *lock(&state.t0) = Some(Instant::now());
    let foreground = window::foreground();
    // The hidden wheel can still be the foreground window after it launched something.
    if window::handle() != Some(foreground) {
        state.previous.store(foreground, Ordering::Relaxed);
    }
    let dragging = drag::primary_button_down();
    if dragging && !drop_target::installed() {
        tracing::warn!("drag unavailable: no drop target");
        app.host.set_tooltip("Whirl: file drag is unavailable");
        return;
    }
    let id = state.next_session();
    // A drag wheel never takes focus and never reads the selection: the drag belongs to the other
    // program. Otherwise the context is read before the wheel takes focus.
    let mut session = if dragging {
        Session {
            model: WheelModel {
                session: id,
                mode: Mode::Drag,
                title: String::new(),
                waiting: true,
                sets: Vec::new(),
                active_set: 0,
                note: None,
                loading: None,
            },
            actions: Default::default(),
            files: Vec::new(),
            selection: None,
        }
    } else {
        context::session(&state.reader, &state.config, foreground, id)
    };
    let Some(hwnd) = show() else {
        return;
    };
    if !dragging {
        if !claim_keyboard(hwnd) {
            return;
        }
        session.model.note = lock(&state.problem)
            .take()
            .map(|text| Note { text, undo: false });
    }
    let model = session.model.clone();
    *lock(&state.session) = Some(session);
    ui::set_model(model);
    if dragging {
        tracing::info!("open mode=drag session={id}");
        drag::watch(app, id);
        drag::expect(app, id);
    } else {
        tracing::info!("open mode=hotkey session={id}");
    }
    if let Some(chord) = chord.filter(|_| app.config().pick == PickMode::Quick) {
        quick::arm(app, id, chord);
    }
}

/// The wheel could not take the drag by itself: it now asks for the drop.
pub fn ask_for_drop(app: &AppState, session: u32) {
    let model = {
        let mut open = lock(&app.session);
        let Some(open) = open.as_mut().filter(|s| s.model.session == session) else {
            return;
        };
        let mut changed = false;
        if open.model.waiting && open.model.title.is_empty() {
            open.model.title = "Waiting".to_owned();
            changed = true;
        }
        if open.model.loading.as_deref() == Some("") {
            open.model.loading = Some("Drop the link here".to_owned());
            changed = true;
        }
        if !changed {
            return;
        }
        open.model.clone()
    };
    ui::set_model(model);
}

/// Shows `text` in a wheel of its own, without taking focus. Main thread only.
fn notify(app: &AppState, text: String) {
    let state = app;
    // A wheel opened in the meantime is not replaced.
    if current(state).is_some() {
        return;
    }
    let previous = state.previous.load(Ordering::Relaxed);
    if window::handle() == Some(window::foreground()) && previous != 0 {
        window::set_foreground(previous);
    }
    *lock(&state.t0) = None;
    if show().is_none() {
        return;
    }
    let model = WheelModel {
        session: state.next_session(),
        mode: Mode::Hotkey,
        title: "Whirl".to_owned(),
        waiting: false,
        sets: Vec::new(),
        active_set: 0,
        note: Some(Note { text, undo: false }),
        loading: None,
    };
    *lock(&state.session) = Some(Session {
        model: model.clone(),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    });
    ui::set_model(model);
}

/// Hides the window after its session was taken. Focus goes back only when the wheel holds it.
fn finish(state: &AppState, reason: &str, restore_focus: bool) {
    lock(&state.hold).cancel();
    drag::end();
    // Entries still on their way are no longer wanted.
    if let Some((_, cancel)) = lock(&state.loading).take() {
        cancel.store(true, Ordering::SeqCst);
    }
    state.dropped.store(0, Ordering::Relaxed);
    if let Some(hwnd) = window::handle() {
        let had_focus = window::foreground() == hwnd;
        ui::close();
        let previous = state.previous.load(Ordering::Relaxed);
        if restore_focus && had_focus && previous != 0 {
            window::set_foreground(previous);
        }
    }
    // After the focus: the program that gets it must not take a release of Alt for its menu.
    if quick::disarm(state).is_some() {
        input::mask();
    }
    tracing::info!("close reason={reason}");
}

/// Ends the open session and hides the window.
fn finish_session(state: &AppState, reason: &str, restore_focus: bool) {
    let taken = lock(&state.session).take();
    if taken.is_some() {
        finish(state, reason, restore_focus);
    }
}

/// Ends the session, if any.
pub fn close(state: &AppState, reason: &str) {
    let taken = lock(&state.session).take();
    if taken.is_some() {
        finish(state, reason, true);
    }
}

/// The window lost focus. A notice never had it, and closes on its own timer.
pub fn blur(app: &AppState) {
    let state = app;
    let notice = lock(&state.session)
        .as_ref()
        .is_some_and(|s| is_notice(&s.model));
    let kept = current(app) == Some(state.kept.load(Ordering::Relaxed));
    if !notice && !kept {
        close(app, "blur");
    }
}

pub fn close_wheel(app: &AppState, session: u32, idle: bool) {
    if current(app) == Some(session) {
        close(app, if idle { "idle" } else { "esc" });
    }
}

/// Quits, after a running conversion has been stopped and tidied up.
pub fn on_quit(app: &impl Handle) {
    if let Some(app) = app.state() {
        converting::wind_down(&app);
    }
}

/// A ring opened. After a drop, this is when the wheel takes the keyboard.
pub fn ring_opened(app: &AppState, session: u32) {
    // Only after the drop: taking focus during the drag would break it in the source.
    if current(app) != Some(session) || app.dropped.load(Ordering::Relaxed) != session {
        return;
    }
    // From here a click elsewhere closes it.
    app.kept.store(0, Ordering::Relaxed);
    focus_after_drop(app, session);
}

/// A drop went straight to a run or a page, and the wheel stays: Escape needs the keyboard. Such
/// a wheel never had it before, so a click elsewhere still leaves it open.
pub fn drop_kept(app: &AppState, session: u32) {
    if current(app) != Some(session) {
        return;
    }
    app.kept.store(session, Ordering::Relaxed);
    focus_after_drop(app, session);
}

fn focus_after_drop(app: &AppState, session: u32) {
    let Some(hwnd) = window::handle() else {
        return;
    };
    // The source had the last input, so a plain focus call can be refused.
    if win::windows::focus(hwnd).is_err() {
        tracing::warn!("focus refused");
    }
    if let Some(open) = lock(&app.session)
        .as_mut()
        .filter(|s| s.model.session == session)
    {
        open.model.mode = Mode::Hotkey;
    }
}

pub fn begin_hold(app: &AppState, session: u32, item: ItemRef, by: u16) -> Result<(), String> {
    lookup(lock(&app.session).as_ref(), session, &item)?;
    app.held_by.store(by, Ordering::Relaxed);
    lock(&app.hold).begin(item, app.now_ms());
    Ok(())
}

/// The left mouse button as the hardware numbers it: the right one when the buttons are swapped.
pub fn mouse_button() -> u16 {
    // SAFETY: only reads a system setting.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 }
}

/// What started the hold is physically down.
pub fn still_held(app: &AppState) -> bool {
    let key = i32::from(app.held_by.load(Ordering::Relaxed));
    // SAFETY: only reads the keyboard state.
    unsafe { GetAsyncKeyState(key) < 0 }
}

pub fn cancel_hold(app: &AppState) {
    lock(&app.hold).cancel();
}

/// The open windows as the children of the open-windows slot at `item`.
pub fn ring_children(
    app: &AppState,
    session: u32,
    item: &ItemRef,
) -> Result<Vec<ViewItem>, String> {
    let windows: Vec<(isize, String, String)> = win::windows::list_windows()
        .map_err(|_| "Could not list the windows")?
        .into_iter()
        .filter(|w| !w.exe.eq_ignore_ascii_case("whirl.exe"))
        .map(|w| (w.hwnd, w.exe, w.title))
        .collect();
    let mut open = lock(&app.session);
    let open = open
        .as_mut()
        .filter(|s| s.model.session == session)
        .ok_or("Stale session")?;
    add_windows(open, item, &windows)
}

pub fn activate(app: &AppState, session: u32, item: &ItemRef) -> Result<(), String> {
    let state = app;
    if state.quitting() {
        return Ok(());
    }
    let found = lookup(lock(&state.session).as_ref(), session, item)?.clone();
    match found {
        // Upscale without a model: the page that has them.
        SessionAction::Convert(op)
            if op.to == whirl_core::upscale::OFFER && op.option.is_none() =>
        {
            finish_session(state, "run", false);
            state.host.open_addons();
            return Ok(());
        }
        SessionAction::Convert(op) => return converting::start(app, state, session, op),
        SessionAction::Config(Action::Convert { source }) => {
            finish_session(state, "run", false);
            tracing::info!("run kind=convert");
            converting::from_source(app, source);
            return Ok(());
        }
        _ => {}
    }
    let chord = quick::chord(app);
    // A release that never reached the window.
    if !still_held(app) {
        cancel_hold(app);
    }
    // Checked and taken under one lock, so an action cannot run twice.
    let (action, taken) = take_action(
        &mut lock(&state.session),
        &mut lock(&state.hold),
        session,
        item,
        state.now_ms(),
    )?;
    let kind = run::kind(&action);
    let types = matches!(
        action,
        SessionAction::Config(
            Action::Paste { .. } | Action::Keys { .. } | Action::Text { .. } | Action::Combo { .. }
        )
    );
    let running = Running::claim(&state.running);
    // Something being launched can only come to the front if focus was not handed back first.
    let restore = running.is_none() || !run::launches(&action);
    finish(state, "run", restore);
    let Some(running) = running else {
        notify(app, "Still running the last action".to_owned());
        return Ok(());
    };
    let previous = state.previous.load(Ordering::Relaxed);
    let opened = state.next.load(Ordering::Relaxed);
    tracing::info!("run kind={kind}");
    let app = app.clone();
    std::thread::spawn(move || {
        // Keys sent or a program started with the shortcut still down would come out wrong.
        if let Some(chord) = chord
            && !quick::wait_up(&app, chord, opened)
            && types
        {
            tracing::info!("run skipped kind={kind}");
            drop(running);
            app.post(|app| notify(app, "Let go of the keys, then try again.".to_owned()));
            return;
        }
        let note = run::run(&app, action, taken, previous).unwrap_or_else(|text| {
            tracing::warn!("run failed kind={kind}");
            Some(text)
        });
        drop(running);
        if let Some(text) = note {
            app.post(move |app| notify(app, text));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_leaves_a_wheel_that_got_the_keyboard_after_a_drop() {
        let app = fake::app();
        drop_kept(&app, 1);
        blur(&app);
        assert!(fake::is_open(&app));
        // A ring opened since: a click elsewhere closes it, as before.
        app.kept.store(0, Ordering::Relaxed);
        blur(&app);
        assert!(!fake::is_open(&app));
    }

    #[test]
    fn only_a_wheel_with_a_note_survives_a_blur() {
        let mut model = WheelModel {
            session: 1,
            mode: Mode::Hotkey,
            title: String::new(),
            waiting: true,
            sets: Vec::new(),
            active_set: 0,
            note: None,
            loading: None,
        };
        assert!(!is_notice(&model));
        model.note = Some(Note {
            text: String::new(),
            undo: false,
        });
        assert!(is_notice(&model));
    }

    #[test]
    fn a_refused_focus_is_tried_once_more() {
        let front = std::cell::Cell::new(1);
        assert!(take_keyboard(
            5,
            || front.set(5),
            || panic!("retried"),
            || front.get()
        ));
        front.set(1);
        assert!(take_keyboard(5, || {}, || front.set(5), || front.get()));
        front.set(1);
        assert!(!take_keyboard(5, || {}, || {}, || front.get()));
    }

    #[test]
    fn a_hold_whose_key_is_up_does_not_run() {
        let app = fake::app();
        // Clear the clipboard history: harmless if it did run.
        let item = ItemRef {
            set: "everyday".to_owned(),
            slot: 6,
            child: Some(1),
            sub: None,
        };
        begin_hold(&app, 1, item.clone(), 0x0D).expect("held");
        std::thread::sleep(std::time::Duration::from_millis(1600));
        assert!(activate(&app, 1, &item).is_err());
        assert!(fake::is_open(&app));
    }

    #[test]
    fn nothing_opens_or_runs_while_quitting() {
        let app = fake::app();
        app.set_quitting(true);
        // An item that does not exist: only the gate makes this succeed.
        let item = ItemRef {
            set: "everyday".to_owned(),
            slot: 99,
            child: None,
            sub: None,
        };
        assert!(activate(&app, 1, &item).is_ok());
        lock(&app.session).take();
        toggle(&app, None);
        assert!(!fake::is_open(&app));
        app.set_quitting(false);
        assert!(activate(&app, 1, &item).is_err());
    }

    #[test]
    fn only_one_action_runs_at_a_time() {
        let flag = Arc::default();
        let first = Running::claim(&flag);
        assert!(first.is_some());
        assert!(Running::claim(&flag).is_none());
        drop(first);
        assert!(Running::claim(&flag).is_some());
    }
}

/// A program around the wheel that does nothing, for tests.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;

    struct NoHost;

    impl Host for NoHost {
        fn set_tooltip(&self, _: &str) {}
        fn set_converting(&self, _: bool) {}
        fn set_undo(&self, _: bool) {}
        fn open_settings(&self) {}
        fn quit(&self) {}
    }

    /// The program with the everyday wheel open as session 1.
    pub fn app() -> AppState {
        let cfg = whirl_core::defaults::defaults();
        let loaded = whirl_core::store::Loaded {
            config: cfg.clone(),
            problem: None,
            bytes: None,
        };
        let app = AppState::new(loaded, Box::new(NoHost));
        *lock(&app.session) = Some(whirl_core::view::config_session(
            &cfg,
            whirl_core::view::Context::Everyday,
            1,
            Mode::Hotkey,
        ));
        app
    }

    pub fn is_open(app: &AppState) -> bool {
        lock(&app.session).is_some()
    }

    /// A menu three levels deep with things that cannot be used. No feature offers it.
    pub fn three_levels() -> whirl_core::convert::Menu {
        serde_json::from_str(
            r#"{"pages":[{"title":"Formats","items":[
            {"id":"up","label":"Upscale","icon":"Image","choose":true,"options":[
                {"id":"2x","label":"2x","options":[{"id":"2x:a","label":"Photo"}]},
                {"id":"4x","label":"4x","note":"8000 x 6000 px","options":[
                    {"id":"4x:a","label":"Photo"},
                    {"id":"4x:b","label":"Anime"},
                    {"id":"4x:c","label":"Sharp","off":"Needs 8 GB"}]},
                {"id":"8x","label":"8x","off":"Too large"}]},
            {"id":"png","label":"PNG","icon":"Image"},
            {"id":"crop","label":"Crop","icon":"Image","off":"One file only"}]}]}"#,
        )
        .expect("menu")
    }
}
