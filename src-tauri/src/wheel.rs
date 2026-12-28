//! Wheel sessions. A session starts in `open` or `notify` and ends when it is taken.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, State};
use whirl_core::config::{Action, Config};
use whirl_core::layout::Bounds;
use whirl_core::store::Loaded;
use whirl_core::view::{
    Context, Hold, ItemRef, Mode, Note, Session, SessionAction, ViewItem, WheelModel, add_windows,
    config_session, lookup, take_action,
};

use crate::{context, drag, drop_target, run, tray, window};

pub mod converting;

pub struct AppState {
    config: Mutex<Config>,
    /// A config load problem, shown with the first wheel only.
    problem: Mutex<Option<String>>,
    session: Mutex<Option<Session>>,
    hold: Mutex<Hold>,
    next: AtomicU32,
    previous: AtomicIsize,
    /// Side of the shown window in physical px.
    size: AtomicU32,
    t0: Mutex<Option<Instant>>,
    started: Instant,
    /// The session whose files were dropped and wait for a pick. 0 is none.
    dropped: AtomicU32,
    job: Mutex<Option<converting::Job>>,
    last: Mutex<Option<converting::Last>>,
    reader: context::Reader,
    /// An action is being carried out.
    running: Arc<AtomicBool>,
    page: Mutex<Page>,
}

/// How old a shortcut press may be and still open the wheel once the page is ready.
const EARLY_PRESS: Duration = Duration::from_secs(2);

/// Whether the wheel page can draw yet.
#[derive(Default)]
struct Page {
    mounted: bool,
    pressed: Option<Instant>,
}

impl Page {
    /// True when the wheel may open now. An earlier press is remembered.
    fn press(&mut self, now: Instant) -> bool {
        if !self.mounted {
            self.pressed = Some(now);
        }
        self.mounted
    }

    /// True when a press from just before the page was ready is waiting.
    fn mount(&mut self, now: Instant) -> bool {
        self.mounted = true;
        self.pressed
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) <= EARLY_PRESS)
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
    pub fn new(loaded: Loaded) -> Self {
        Self {
            config: Mutex::new(loaded.config),
            problem: Mutex::new(loaded.problem),
            session: Mutex::default(),
            hold: Mutex::default(),
            next: AtomicU32::new(0),
            previous: AtomicIsize::new(0),
            size: AtomicU32::new(0),
            t0: Mutex::default(),
            started: Instant::now(),
            dropped: AtomicU32::new(0),
            job: Mutex::default(),
            last: Mutex::default(),
            reader: context::Reader::start(),
            running: Arc::default(),
            page: Mutex::default(),
        }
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

/// Puts the window at the cursor without giving it focus.
fn show(app: &AppHandle, state: &AppState) -> Option<isize> {
    let (Some(hwnd), Some(bounds)) = (window::handle(app), window::place(app)) else {
        tracing::warn!("open failed: no window or monitor");
        return None;
    };
    state.size.store(bounds.size, Ordering::Relaxed);
    window::set_region(hwnd, bounds.size, false);
    window::show_noactivate(hwnd, bounds);
    Some(hwnd)
}

/// Gives the shown wheel the keyboard. Without it, keys meant for the wheel would go into the
/// user's document, so a refusal hides the window again.
fn claim_keyboard(hwnd: isize) -> bool {
    // Tauri's set_focus does nothing here: it never saw the window being shown.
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
        window::hide(hwnd);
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

fn send(app: &AppHandle, model: &WheelModel) {
    if let Err(e) = app.emit_to(window::LABEL, "wheel://model", model) {
        tracing::warn!("emit failed: {e}");
    }
}

/// The session number of the paint at launch. Real sessions start at 1.
const WARM: u32 = 0;

/// Draws the everyday wheel once, out of sight, so that the first open is as quick as the rest.
fn warm(app: &AppHandle, state: &AppState) {
    let Some(hwnd) = window::handle(app) else {
        return;
    };
    let away = Bounds {
        x: -32000,
        y: -32000,
        size: 520,
    };
    window::show_noactivate(hwnd, away);
    let session = config_session(&state.config(), Context::Everyday, WARM, Mode::Hotkey);
    send(app, &session.model);
}

/// Opens the wheel at the cursor, or closes it when it is already open.
pub fn open(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if current(&state).is_some() {
        // A drag wheel stays: the shortcut may repeat while the file is still held.
        if !drag::active() {
            close(app, "toggle");
        }
        return;
    }
    // Before the page is ready the window would be invisible and still take the keyboard.
    if !lock(&state.page).press(Instant::now()) {
        return;
    }
    lock(&state.hold).cancel();
    *lock(&state.t0) = Some(Instant::now());
    let foreground = window::foreground();
    // The hidden wheel can still be the foreground window after it launched something.
    if window::handle(app) != Some(foreground) {
        state.previous.store(foreground, Ordering::Relaxed);
    }
    let dragging = drag::primary_button_down();
    if dragging && !drop_target::installed() {
        tracing::warn!("drag unavailable: no drop target");
        tray::set_tooltip(app, "Whirl: file drag is unavailable");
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
                title: "Waiting".to_owned(),
                waiting: true,
                sets: Vec::new(),
                active_set: 0,
                note: None,
            },
            actions: Default::default(),
            files: Vec::new(),
            selection: None,
        }
    } else {
        context::session(&state.reader, &state.config, foreground, id)
    };
    let Some(hwnd) = show(app, &state) else {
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
    send(app, &model);
    if dragging {
        tracing::info!("open mode=drag session={id}");
        drag::watch(app, id);
    } else {
        tracing::info!("open mode=hotkey session={id}");
    }
}

/// Shows `text` in a wheel of its own, without taking focus. Main thread only.
fn notify(app: &AppHandle, text: String) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    // A wheel opened in the meantime is not replaced.
    if current(&state).is_some() {
        return;
    }
    let previous = state.previous.load(Ordering::Relaxed);
    if window::handle(app) == Some(window::foreground()) && previous != 0 {
        window::set_foreground(previous);
    }
    *lock(&state.t0) = None;
    if show(app, &state).is_none() {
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
    };
    *lock(&state.session) = Some(Session {
        model: model.clone(),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    });
    send(app, &model);
}

/// Hides the window after its session was taken. Focus goes back only when the wheel holds it.
fn finish(app: &AppHandle, state: &AppState, reason: &str, restore_focus: bool) {
    lock(&state.hold).cancel();
    drag::end();
    state.dropped.store(0, Ordering::Relaxed);
    if let Some(hwnd) = window::handle(app) {
        let had_focus = window::foreground() == hwnd;
        window::hide(hwnd);
        let previous = state.previous.load(Ordering::Relaxed);
        if restore_focus && had_focus && previous != 0 {
            window::set_foreground(previous);
        }
    }
    if let Err(e) = app.emit_to(window::LABEL, "wheel://closed", serde_json::json!({})) {
        tracing::warn!("emit failed: {e}");
    }
    tracing::info!("close reason={reason}");
}

/// Ends the open session and hides the window.
fn finish_session(app: &AppHandle, state: &AppState, reason: &str, restore_focus: bool) {
    let taken = lock(&state.session).take();
    if taken.is_some() {
        finish(app, state, reason, restore_focus);
    }
}

/// Ends the session, if any.
pub fn close(app: &AppHandle, reason: &str) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let taken = lock(&state.session).take();
    if taken.is_some() {
        finish(app, &state, reason, true);
    }
}

/// The window lost focus. A notice never had it, and closes on its own timer.
pub fn blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let notice = lock(&state.session)
        .as_ref()
        .is_some_and(|s| is_notice(&s.model));
    if !notice {
        close(app, "blur");
    }
}

#[tauri::command]
pub fn wheel_mounted(app: AppHandle, state: State<'_, AppState>) {
    tracing::info!("ready");
    // Here, not at startup: a reloaded page has new child windows. It goes first, so that a held
    // press that opens now finds the drop target.
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || drop_target::install(&handle)) {
        tracing::warn!("drop target not installed: {e}");
    }
    if lock(&state.page).mount(Instant::now()) {
        open(&app);
    } else if current(&state).is_none() {
        warm(&app, &state);
    }
}

#[tauri::command]
pub fn painted(app: AppHandle, state: State<'_, AppState>, session: u32) {
    // A wheel opened in the meantime has the window now.
    if session == WARM && current(&state).is_none() {
        if let Some(hwnd) = window::handle(&app) {
            window::hide(hwnd);
        }
        if let Err(e) = app.emit_to(window::LABEL, "wheel://closed", serde_json::json!({})) {
            tracing::warn!("emit failed: {e}");
        }
        tracing::info!("warmed");
        return;
    }
    if current(&state) != Some(session) {
        return;
    }
    let t0 = *lock(&state.t0);
    if let Some(t0) = t0 {
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        tracing::info!("painted session={session} ms={ms:.1}");
    }
}

#[tauri::command]
pub fn close_wheel(app: AppHandle, state: State<'_, AppState>, session: u32, idle: Option<bool>) {
    if current(&state) == Some(session) {
        close(&app, if idle == Some(true) { "idle" } else { "esc" });
    }
}

#[tauri::command]
pub fn set_ring(
    app: AppHandle,
    state: State<'_, AppState>,
    session: u32,
    open: bool,
) -> Result<(), String> {
    if current(&state) != Some(session) {
        return Err("Stale session".to_owned());
    }
    let hwnd = window::handle(&app).ok_or("No window")?;
    window::set_region(hwnd, state.size.load(Ordering::Relaxed), open);
    // Only after the drop: taking focus during the drag would break it in the source.
    if open && state.dropped.load(Ordering::Relaxed) == session {
        // The source had the last input, so a plain focus call can be refused.
        if win::windows::focus(hwnd).is_err() {
            tracing::warn!("focus refused");
        }
        if let Some(open) = lock(&state.session).as_mut() {
            open.model.mode = Mode::Hotkey;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn begin_hold(state: State<'_, AppState>, session: u32, item: ItemRef) -> Result<(), String> {
    lookup(lock(&state.session).as_ref(), session, &item)?;
    lock(&state.hold).begin(item, state.now_ms());
    Ok(())
}

#[tauri::command]
pub fn cancel_hold(state: State<'_, AppState>) {
    lock(&state.hold).cancel();
}

/// The open windows as the children of the open-windows slot at `item`.
#[tauri::command]
pub fn ring_children(
    state: State<'_, AppState>,
    session: u32,
    item: ItemRef,
) -> Result<Vec<ViewItem>, String> {
    let windows: Vec<(isize, String, String)> = win::windows::list_windows()
        .map_err(|_| "Could not list the windows")?
        .into_iter()
        .filter(|w| !w.exe.eq_ignore_ascii_case("whirl.exe"))
        .map(|w| (w.hwnd, w.exe, w.title))
        .collect();
    let mut open = lock(&state.session);
    let open = open
        .as_mut()
        .filter(|s| s.model.session == session)
        .ok_or("Stale session")?;
    add_windows(open, &item, &windows)
}

#[tauri::command]
pub fn activate(
    app: AppHandle,
    state: State<'_, AppState>,
    session: u32,
    item: ItemRef,
) -> Result<(), String> {
    let found = lookup(lock(&state.session).as_ref(), session, &item)?.clone();
    match found {
        SessionAction::Convert(op) => return converting::start(&app, &state, session, op),
        SessionAction::InstallFilee => {
            let dragging = lock(&state.session)
                .as_ref()
                .is_some_and(|s| s.model.mode == Mode::Drag);
            finish_session(&app, &state, "run", false);
            // A drag wheel is never clicked, so this came from a drop, which installs nothing.
            if !dragging {
                tracing::info!("run kind=install");
                if let Err(text) = converting::install() {
                    notify(&app, text);
                }
            }
            return Ok(());
        }
        SessionAction::Config(Action::Convert { source }) => {
            finish_session(&app, &state, "run", false);
            tracing::info!("run kind=convert");
            converting::from_source(&app, source);
            return Ok(());
        }
        _ => {}
    }
    // Checked and taken under one lock, so an action cannot run twice.
    let (action, taken) = take_action(
        &mut lock(&state.session),
        &mut lock(&state.hold),
        session,
        &item,
        state.now_ms(),
    )?;
    let kind = run::kind(&action);
    let running = Running::claim(&state.running);
    // Something being launched can only come to the front if focus was not handed back first.
    let restore = running.is_none() || !run::launches(&action);
    finish(&app, &state, "run", restore);
    let Some(running) = running else {
        notify(&app, "Still running the last action".to_owned());
        return Ok(());
    };
    let previous = state.previous.load(Ordering::Relaxed);
    tracing::info!("run kind={kind}");
    tauri::async_runtime::spawn_blocking(move || {
        let note = run::run(&app, action, taken, previous).unwrap_or_else(|text| {
            tracing::warn!("run failed kind={kind}");
            Some(text)
        });
        drop(running);
        if let Some(text) = note {
            let handle = app.clone();
            if let Err(e) = app.run_on_main_thread(move || notify(&handle, text)) {
                tracing::warn!("notify failed: {e}");
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_before_the_page_is_ready_opens_once_when_recent() {
        let start = Instant::now();
        let mut page = Page::default();
        assert!(!page.press(start));
        assert!(page.mount(start + EARLY_PRESS));
        assert!(!page.mount(start));
        assert!(page.press(start));

        let mut slow = Page::default();
        assert!(!slow.press(start));
        assert!(!slow.mount(start + EARLY_PRESS + Duration::from_millis(1)));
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
    fn only_one_action_runs_at_a_time() {
        let flag = Arc::default();
        let first = Running::claim(&flag);
        assert!(first.is_some());
        assert!(Running::claim(&flag).is_none());
        drop(first);
        assert!(Running::claim(&flag).is_some());
    }
}
