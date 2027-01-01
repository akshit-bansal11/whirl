//! Wheel sessions. A session starts in `open` or `notify` and ends when it is taken. Everything
//! runs on the thread of the wheel window; other threads hand work over with `AppState::post`.
//! No system is called: the app of each system hands in a [`Host`] and a [`Shell`].

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::addons::Held;
use crate::run::{self, Launch};
use crate::video::{Downloader, Tools, Unready};
use whirl_core::config::{Action, Config, Look, PickMode};
use whirl_core::keys::accelerator;
use whirl_core::layout::Bounds;
use whirl_core::links::Plan;
use whirl_core::store::Loaded;
use whirl_core::undo::Created;
use whirl_core::view::{
    Context, Hold, ItemRef, Mode, Note, Session, SessionAction, ViewItem, WheelModel, add_windows,
    config_session, lookup, take_action,
};

pub mod converting;
pub mod quick;

#[cfg(test)]
mod tests;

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

/// What the watch of a drag wheel is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragStep {
    /// Start to watch the drag of this session.
    Watch(u32),
    /// Ask for a drop by hand if the drag of this session does not come over the wheel.
    Expect(u32),
    End,
}

/// What a wheel session needs of the system. Windows are numbers of the system's own; 0 is none.
pub trait Shell: Send + Sync {
    /// Has [`AppState::run_queued`] called on the wheel's thread. From any thread.
    fn wake(&self);
    /// The look of the wheel that is about to be shown. A system that draws only Whirl's own
    /// ignores it.
    fn set_look(&self, _look: &Look) {}
    /// Puts an empty wheel at the pointer without giving it focus. False when it cannot.
    fn show(&self) -> bool;
    /// Takes the wheel off the screen.
    fn hide(&self);
    fn set_model(&self, model: WheelModel);
    /// The wheel's window, once it is made.
    fn wheel(&self) -> Option<isize>;
    fn foreground(&self) -> isize;
    fn set_foreground(&self, window: isize);
    /// A second, stronger way to give `window` the keyboard. False when refused.
    fn focus(&self, window: isize) -> bool;
    /// The primary mouse button is down: a drag may be going on.
    fn button_down(&self) -> bool;
    fn takes_drops(&self) -> bool;
    fn drag(&self, app: &AppState, step: DragStep);
    /// The open wheel is a drag wheel.
    fn dragging(&self) -> bool;
    fn is_down(&self, key: u16) -> bool;
    /// The system's own key (Win) is down.
    fn system_down(&self) -> bool;
    /// Escape pressed with the modifiers `mods` is the wheel's while `on`.
    fn take_escape(&self, mods: u32, on: bool);
    /// The input goes to the user's own desktop, not to a lock screen or a prompt of the system.
    fn own_desktop(&self) -> bool;
    /// Picks what the pointer is on: the Quick shortcut was let go.
    fn let_go(&self);
    /// The release of Alt that follows must not open a menu.
    fn mask_release(&self);
    /// The open windows, without Whirl's own: number, program, title.
    fn windows(&self) -> Result<Vec<(isize, String, String)>, String>;
    /// The session of a press: reads what is in front, so it comes before the wheel takes focus.
    fn session(&self, app: &AppState, foreground: isize, id: u32) -> Session;
    /// What carries the actions out.
    fn launcher(&self) -> &dyn Launch;
    /// Where a wheel at the pointer would be.
    fn place(&self) -> Option<Bounds>;
    /// Puts an empty wheel there, where one was before, without giving it focus.
    fn show_at(&self, bounds: Bounds) -> bool;
    /// How far the running conversion or download is.
    fn progress(&self, fraction: f32);
    /// How much a download has fetched, in words.
    fn amount(&self, text: String);
    /// The user's Downloads folder.
    fn downloads(&self) -> Result<PathBuf, String>;
    /// The files chosen in the system's file picker; none when it was cancelled. Blocks.
    fn pick_files(&self) -> Result<Vec<PathBuf>, String>;
    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String>;
    /// Sends the paths to the bin, or refuses all. The number left where they are.
    fn recycle_all(&self, paths: &[PathBuf]) -> Result<usize, String>;
    /// What running the converter and a download need of the system.
    fn system(&self) -> &dyn Downloader;
    /// The download tools, checked and held. Reads files: not for the wheel's thread.
    fn tools(&self) -> Result<Tools, Unready>;
    /// The add-on `id`, checked and held while it is used. Reads files too.
    fn hold_addon(&self, id: &str) -> Result<Held, String>;
    /// The language the system is shown in, as "de".
    fn language(&self) -> String;
}

/// The conversion that is running.
pub struct Job {
    /// The wheel that started it.
    pub session: u32,
    pub cancel: Arc<AtomicBool>,
    pub bounds: Option<Bounds>,
    /// Escape closed its wheel: the result does not come back by itself, unless it failed.
    pub hushed: bool,
}

/// What the last conversion made, for undo.
pub struct Last {
    pub created: Vec<Created>,
    pub sources: Vec<PathBuf>,
}

/// The link of the open wheel.
pub struct OpenLink {
    pub session: u32,
    pub url: String,
    pub title: String,
    /// What the entries download, once the site has answered.
    pub plans: Vec<Plan>,
}

/// Work for the wheel's thread.
type Task = Box<dyn FnOnce(&AppState) + Send>;

/// Which wheel a press gets: selected text wins, then a listed app, then the everyday one.
pub fn choose<'a>(cfg: &Config, selection: Option<&str>, exe: Option<&'a str>) -> Context<'a> {
    if selection.is_some() {
        return Context::Text;
    }
    match exe {
        Some(exe) if cfg.apps.iter().any(|app| app.exe == exe) => Context::App(exe),
        _ => Context::Everyday,
    }
}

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
    quick: Mutex<Option<crate::quick::Quick>>,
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
    job: Mutex<Option<Job>>,
    /// The dragged link of the wheel that shows one.
    link: Mutex<Option<OpenLink>>,
    /// The session that is loading, and what tells its caller that the wheel has closed.
    loading: Mutex<Option<(u32, Arc<AtomicBool>)>>,
    last: Mutex<Option<Last>>,
    /// An action is being carried out.
    running: Arc<AtomicBool>,
    /// Quit has started: nothing new opens or runs.
    quitting: AtomicBool,
    queue: Mutex<Vec<Task>>,
    host: Box<dyn Host>,
    shell: Box<dyn Shell>,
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
    pub fn new(loaded: Loaded, host: Box<dyn Host>, shell: Box<dyn Shell>) -> Self {
        crate::look::set_weight(loaded.config.icon_weight);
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
            running: Arc::default(),
            quitting: AtomicBool::new(false),
            queue: Mutex::default(),
            host,
            shell,
        }))
    }

    /// Runs `task` on the wheel's thread, after what it is doing now. From any thread.
    pub fn post(&self, task: impl FnOnce(&AppState) + Send + 'static) {
        lock(&self.queue).push(Box::new(task));
        self.shell.wake();
    }

    /// What was posted. Only the wheel window calls this.
    pub fn run_queued(&self) {
        let tasks = std::mem::take(&mut *lock(&self.queue));
        for task in tasks {
            task(self);
        }
    }

    pub fn host(&self) -> &dyn Host {
        &*self.host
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

    /// The open session, if any.
    pub fn session(&self) -> MutexGuard<'_, Option<Session>> {
        lock(&self.session)
    }

    pub fn job(&self) -> MutexGuard<'_, Option<Job>> {
        lock(&self.job)
    }

    pub fn link(&self) -> MutexGuard<'_, Option<OpenLink>> {
        lock(&self.link)
    }

    pub fn last(&self) -> MutexGuard<'_, Option<Last>> {
        lock(&self.last)
    }

    /// The session whose files were dropped and wait for a pick. 0 is none.
    pub fn dropped(&self) -> u32 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn set_dropped(&self, session: u32) {
        self.dropped.store(session, Ordering::Relaxed);
    }

    /// `cancel` goes up if the wheel of `session` closes while it is loading.
    pub fn set_loading(&self, session: u32, cancel: Arc<AtomicBool>) {
        *lock(&self.loading) = Some((session, cancel));
    }

    /// Ends the loading of `session`. False when it was not loading any more.
    pub fn end_loading(&self, session: u32) -> bool {
        lock(&self.loading)
            .take_if(|(of, _)| *of == session)
            .is_some()
    }

    /// The next wheel was not opened by a press, so its drawing is not timed.
    pub fn clear_t0(&self) {
        *lock(&self.t0) = None;
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub fn next_session(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Puts an empty wheel at the pointer without giving it focus: its window.
    pub fn show(&self) -> Option<isize> {
        let look = self.config().look();
        self.shell.set_look(&look);
        if self.shell.show() {
            self.shell.wheel()
        } else {
            None
        }
    }

    /// Gives the shown wheel the keyboard. Without it, keys meant for the wheel would go into the
    /// user's document, so a refusal hides the window again.
    pub fn claim_keyboard(&self, wheel: isize) -> bool {
        let shell = &self.shell;
        let focused = take_keyboard(
            wheel,
            || shell.set_foreground(wheel),
            || {
                // A refusal shows in the check that follows.
                let _ = shell.focus(wheel);
            },
            || shell.foreground(),
        );
        if !focused {
            shell.hide();
            tracing::info!(target: "whirl_lib::wheel", "close reason=nofocus");
        }
        focused
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number of the open session.
pub fn current(state: &AppState) -> Option<u32> {
    lock(&state.session).as_ref().map(|s| s.model.session)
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

/// Opens the wheel at the pointer, or closes it when it is already open. From any thread.
pub fn open(app: &impl Handle) {
    if let Some(app) = app.state() {
        app.post(|app| toggle(app, None));
    }
}

/// [`open`] by the shortcut `shortcut`, as the config writes it, which is then held down.
pub fn press(app: &impl Handle, shortcut: Option<&str>) {
    if let Some(app) = app.state() {
        let chord = shortcut.and_then(|text| accelerator(text).ok());
        app.post(move |app| toggle(app, chord));
    }
}

fn toggle(state: &AppState, chord: Option<(u32, u16)>) {
    let app = state;
    let shell = &state.shell;
    if current(state).is_some() {
        // A drag wheel stays: the shortcut may repeat while the file is still held.
        if shell.dragging() {
            return;
        }
        let dragging = shell.button_down();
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
    let foreground = shell.foreground();
    // The hidden wheel can still be the foreground window after it launched something.
    if shell.wheel() != Some(foreground) {
        state.previous.store(foreground, Ordering::Relaxed);
    }
    let dragging = shell.button_down();
    if dragging && !shell.takes_drops() {
        tracing::warn!(target: "whirl_lib::wheel", "drag unavailable: no drop target");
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
        shell.session(app, foreground, id)
    };
    let Some(hwnd) = app.show() else {
        return;
    };
    if !dragging {
        if !app.claim_keyboard(hwnd) {
            return;
        }
        session.model.note = lock(&state.problem).take().map(|text| Note { text });
    }
    let model = session.model.clone();
    *lock(&state.session) = Some(session);
    shell.set_model(model);
    if dragging {
        tracing::info!(target: "whirl_lib::wheel", "open mode=drag session={id}");
        shell.drag(app, DragStep::Watch(id));
        shell.drag(app, DragStep::Expect(id));
    } else {
        tracing::info!(target: "whirl_lib::wheel", "open mode=hotkey session={id}");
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
    app.shell.set_model(model);
}

/// Shows `text` in a wheel of its own, without taking focus. Main thread only.
pub fn notify(app: &AppState, text: String) {
    let state = app;
    let shell = &state.shell;
    // A wheel opened in the meantime is not replaced.
    if current(state).is_some() {
        return;
    }
    let previous = state.previous.load(Ordering::Relaxed);
    if shell.wheel() == Some(shell.foreground()) && previous != 0 {
        shell.set_foreground(previous);
    }
    *lock(&state.t0) = None;
    if app.show().is_none() {
        return;
    }
    let model = WheelModel {
        session: state.next_session(),
        mode: Mode::Hotkey,
        title: "Whirl".to_owned(),
        waiting: false,
        sets: Vec::new(),
        active_set: 0,
        note: Some(Note { text }),
        loading: None,
    };
    *lock(&state.session) = Some(Session {
        model: model.clone(),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    });
    shell.set_model(model);
}

/// Hides the window after its session was taken. Focus goes back only when the wheel holds it.
fn finish(state: &AppState, reason: &str, restore_focus: bool) {
    let shell = &state.shell;
    lock(&state.hold).cancel();
    shell.drag(state, DragStep::End);
    // Entries still on their way are no longer wanted.
    if let Some((_, cancel)) = lock(&state.loading).take() {
        cancel.store(true, Ordering::SeqCst);
    }
    state.dropped.store(0, Ordering::Relaxed);
    if let Some(hwnd) = shell.wheel() {
        let had_focus = shell.foreground() == hwnd;
        shell.hide();
        let previous = state.previous.load(Ordering::Relaxed);
        if restore_focus && had_focus && previous != 0 {
            shell.set_foreground(previous);
        }
    }
    // After the focus: the program that gets it must not take a release of Alt for its menu.
    if quick::disarm(state).is_some() {
        shell.mask_release();
    }
    tracing::info!(target: "whirl_lib::wheel", "close reason={reason}");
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
    let Some(hwnd) = app.shell.wheel() else {
        return;
    };
    // The source had the last input, so a plain focus call can be refused.
    if !app.shell.focus(hwnd) {
        tracing::warn!(target: "whirl_lib::wheel", "focus refused");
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

/// What started the hold is physically down.
pub fn still_held(app: &AppState) -> bool {
    app.shell.is_down(app.held_by.load(Ordering::Relaxed))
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
    let windows = app.shell.windows()?;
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
        SessionAction::Convert(op) => return converting::start(app, session, op),
        SessionAction::Config(Action::Convert { source }) => {
            finish_session(state, "run", false);
            tracing::info!(target: "whirl_lib::wheel", "run kind=convert");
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
    tracing::info!(target: "whirl_lib::wheel", "run kind={kind}");
    let app = app.clone();
    std::thread::spawn(move || {
        // Keys sent or a program started with the shortcut still down would come out wrong.
        if let Some(chord) = chord
            && !quick::wait_up(&app, chord, opened)
            && types
        {
            tracing::info!(target: "whirl_lib::wheel", "run skipped kind={kind}");
            drop(running);
            app.post(|app| notify(app, "Let go of the keys, then try again.".to_owned()));
            return;
        }
        let note = run::run(
            app.shell.launcher(),
            action,
            taken,
            previous,
            &|| app.quitting(),
            &|| app.host().open_settings(),
        )
        .unwrap_or_else(|text| {
            tracing::warn!(target: "whirl_lib::wheel", "run failed kind={kind}");
            Some(text)
        });
        drop(running);
        if let Some(text) = note.filter(|text| text != run::QUIET) {
            app.post(move |app| notify(app, text));
        }
    });
    Ok(())
}
