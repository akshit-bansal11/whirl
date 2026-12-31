//! From dragged or picked files to new files next to them: the converter wheel, the one running
//! conversion, and undo. File paths stay in Rust, and nothing here logs one.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::config::ConvertSource;
use whirl_core::convert::{ConvertOp, Menu, extension, newest, summary};
use whirl_core::layout::Bounds;
use whirl_core::undo::{Created, plan};
use whirl_core::view::{Mode, Note, Session, WheelModel, convert_session};

use super::{AppState, DragStep, Handle, Job, Last, current, notify};
use crate::converter;

mod link;

pub use link::{dropped as link_dropped, enter as link_enter};

const MAX_FILES: usize = 200;
const NO_FORMAT: &str = "No shared format";

fn title(files: &[PathBuf]) -> String {
    match files {
        [one] => one
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        _ => format!("{} files", files.len()),
    }
}

/// A model with nothing to pick.
fn bare(session: u32, mode: Mode, title: String, waiting: bool) -> WheelModel {
    WheelModel {
        session,
        mode,
        title,
        waiting,
        sets: Vec::new(),
        active_set: 0,
        note: None,
        loading: None,
    }
}

/// Puts `next` in place of the open session `id`, keeping its files. False when it is gone.
fn replace(state: &AppState, id: u32, mut next: Session) -> bool {
    let model = next.model.clone();
    {
        let mut open = state.session();
        let Some(open) = open.as_mut().filter(|s| s.model.session == id) else {
            return false;
        };
        next.files = std::mem::take(&mut open.files);
        *open = next;
    }
    state.shell.set_model(model);
    true
}

/// Turns the open session `id` into a note.
fn show_in(state: &AppState, id: u32, text: String) {
    let mode = state
        .session()
        .as_ref()
        .map_or(Mode::Hotkey, |s| s.model.mode);
    let mut model = bare(id, mode, "Whirl".to_owned(), false);
    model.note = Some(Note { text });
    let next = Session {
        model,
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    };
    replace(state, id, next);
}

/// Checks the files of session `id` and draws the wheel for them. False when they are refused.
fn build(app: &AppState, state: &AppState, id: u32, mode: Mode) -> bool {
    let Some(files) = state
        .session()
        .as_ref()
        .filter(|s| s.model.session == id)
        .map(|s| s.files.clone())
    else {
        return false;
    };
    let exts = if files.iter().any(|f| f.is_dir()) {
        Err("Drop files, not folders")
    } else if files.len() > MAX_FILES {
        Err("Too many files at once")
    } else {
        files
            .iter()
            .map(|f| f.file_name().and_then(|n| extension(&n.to_string_lossy())))
            .collect::<Option<Vec<_>>>()
            .ok_or(NO_FORMAT)
    };
    let exts = match exts {
        Ok(exts) => exts,
        Err(text) => {
            // The note closes on its own timer, not with the drag.
            state.shell.drag(state, DragStep::End);
            show_in(state, id, text.to_owned());
            return false;
        }
    };
    let Some(exe) = converter::find() else {
        state.shell.drag(state, DragStep::End);
        show_in(state, id, converter::MISSING.to_owned());
        return false;
    };
    let waiting = Session {
        model: bare(id, mode, title(&files), true),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    };
    replace(state, id, waiting);
    let app = app.clone();
    thread::spawn(move || {
        let menu = converter::menu(&app.shell.system(), &exe, &exts, &files);
        app.post(move |app| offer(app, id, menu));
    });
    true
}

/// The menu arrived. Dropped when another wheel is open by now.
fn offer(app: &AppState, id: u32, menu: Result<Menu, String>) {
    let state = app;
    let Some((mode, files)) = state
        .session()
        .as_ref()
        .filter(|s| s.model.session == id)
        .map(|s| (s.model.mode, s.files.clone()))
    else {
        return;
    };
    match menu {
        Ok(menu) if !menu.pages.is_empty() => {
            let items: usize = menu.pages.iter().map(|p| p.items.len()).sum();
            tracing::info!(target: "whirl_lib::wheel::converting", "menu pages={} items={items}", menu.pages.len());
            replace(state, id, convert_session(&menu, title(&files), id, mode));
        }
        other => {
            state.shell.drag(state, DragStep::End);
            let text = other.err().unwrap_or_else(|| NO_FORMAT.to_owned());
            show_in(state, id, text);
        }
    }
}

/// A drag with these files is over the drag wheel `id`. True when a drop would be taken.
pub fn drag_enter(app: &AppState, id: u32, paths: Vec<PathBuf>) -> bool {
    let state = app;
    {
        let mut open = state.session();
        let Some(open) = open.as_mut().filter(|s| s.model.session == id) else {
            return false;
        };
        // The same drag came back: the wheel is already drawn for it.
        if open.files == paths {
            return true;
        }
        open.files = paths;
    }
    build(app, state, id, Mode::Drag)
}

/// The files were released on the wheel. True when it stays to take the pick.
pub fn mark_dropped(state: &AppState, paths: &[PathBuf]) -> bool {
    let ready = state
        .session()
        .as_ref()
        .filter(|s| {
            // The formats may still be on their way.
            (!s.actions.is_empty() || s.model.loading.is_some() || s.model.waiting)
                && s.files == paths
        })
        .map(|s| s.model.session);
    if let Some(id) = ready {
        state.set_dropped(id);
    }
    ready.is_some()
}

/// Shows `text` in the middle of the open wheel `id` while its entries are being fetched. The
/// flag goes up if the wheel closes first. `None` when that wheel is gone. The wheel's thread
/// only, as `loaded` and `load_failed` are.
pub fn loading(state: &AppState, id: u32, text: &str) -> Option<Arc<AtomicBool>> {
    let (mode, title) = state
        .session()
        .as_ref()
        .filter(|s| s.model.session == id)
        .map(|s| (s.model.mode, s.model.title.clone()))?;
    let mut model = bare(id, mode, title, false);
    model.loading = Some(text.to_owned());
    let next = Session {
        model,
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    };
    if !replace(state, id, next) {
        return None;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    state.set_loading(id, Arc::clone(&cancel));
    Some(cancel)
}

/// Puts the entries of `menu` in the loading wheel `id`, in the window it has. False when it
/// was closed meanwhile.
pub fn loaded(state: &AppState, id: u32, menu: &Menu) -> bool {
    // The mode is the session's: a drop in the meantime has changed it.
    let Some((mode, title)) = state
        .session()
        .as_ref()
        .filter(|s| s.model.session == id)
        .map(|s| (s.model.mode, s.model.title.clone()))
    else {
        return false;
    };
    state.end_loading(id) && replace(state, id, convert_session(menu, title, id, mode))
}

/// Says why there is nothing to pick, and closes as a result does. False when the wheel was
/// closed meanwhile.
pub fn load_failed(state: &AppState, id: u32, text: String) -> bool {
    if !state.end_loading(id) {
        return false;
    }
    // The note closes on its own timer, not with the drag.
    state.shell.drag(state, DragStep::End);
    show_in(state, id, text);
    true
}

/// The session of a wheel for files that were not dragged, once the shown window has the
/// keyboard. `None`, and nothing kept, when it cannot show or focus is refused.
fn take_files(
    state: &AppState,
    files: Vec<PathBuf>,
    show: impl FnOnce() -> Option<isize>,
    claim: impl FnOnce(isize) -> bool,
) -> Option<u32> {
    // A wheel opened in the meantime is not replaced.
    if current(state).is_some() {
        return None;
    }
    state.clear_t0();
    if !claim(show()?) {
        return None;
    }
    let id = state.next_session();
    *state.session() = Some(Session {
        model: bare(id, Mode::Hotkey, title(&files), true),
        actions: Default::default(),
        files,
        selection: None,
    });
    Some(id)
}

/// Opens a hotkey wheel on files that were not dragged. The wheel's thread only.
pub fn open_for(app: &AppState, files: Vec<PathBuf>) {
    if !app.quitting()
        && let Some(id) = take_files(app, files, || app.show(), |wheel| app.claim_keyboard(wheel))
    {
        build(app, app, id, Mode::Hotkey);
    }
}

fn last_download(app: &AppState) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(app.shell.downloads()?)
        .map_err(|_| "Could not read the Downloads folder".to_owned())?;
    let files: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok().filter(|m| m.is_file())?;
            Some((entry.path(), meta.modified().ok()?))
        })
        .collect();
    let found = newest(&files).ok_or("Downloads is empty")?;
    Ok(vec![found])
}

/// A convert item of the configured wheels: fetches its files, then offers the formats.
pub fn from_source(app: &AppState, source: ConvertSource) {
    let app = app.clone();
    thread::spawn(move || {
        let files = match source {
            ConvertSource::Pick => app.shell.pick_files(),
            ConvertSource::LastDownload => last_download(&app),
            ConvertSource::ClipboardFiles => app.shell.clipboard_files().and_then(|files| {
                if files.is_empty() {
                    Err("No files copied".to_owned())
                } else {
                    Ok(files)
                }
            }),
        };
        app.post(move |app| match files {
            // The picker was cancelled.
            Ok(files) if files.is_empty() => {}
            Ok(files) => open_for(app, files),
            Err(text) => notify(app, text),
        });
    });
}

/// Starts the conversion of session `id`. The wheel stays and shows its progress.
pub fn start(app: &AppState, id: u32, op: ConvertOp) -> Result<(), String> {
    let state = app;
    if let Some(started) = link::start(state, id, &op) {
        return started;
    }
    let mut job = state.job();
    if job.is_some() {
        drop(job);
        show_in(state, id, "Still converting".to_owned());
        return Ok(());
    }
    let files = {
        let mut open = state.session();
        let open = open
            .as_mut()
            .filter(|s| s.model.session == id)
            .ok_or("Stale session")?;
        // No second start from this wheel.
        open.actions.clear();
        open.files.clone()
    };
    if files.is_empty() {
        return Err("Unknown item".to_owned());
    }
    if !converter::fits(&op, &files) {
        drop(job);
        let text = "Too many files to join".to_owned();
        show_in(state, id, text);
        return Ok(());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *job = Some(Job {
        session: id,
        cancel: Arc::clone(&cancel),
        bounds: state.shell.place(),
        hushed: false,
    });
    drop(job);
    state.set_dropped(0);
    app.host().set_converting(true);
    state.shell.progress(0.0);
    tracing::info!(target: "whirl_lib::wheel::converting", "run kind=convert");
    // Read now: a change in Settings does not alter a run that has started.
    let values = app.config().convert.clone();
    let app = app.clone();
    thread::spawn(move || {
        // Held until the run has ended, so the model is neither updated nor removed under it.
        // Taking it reads the files, so not on the wheel's thread.
        let model = op.option.as_deref().and_then(whirl_core::upscale::option);
        let held = model
            .filter(|_| op.to == whirl_core::upscale::OFFER)
            .map(|(_, model)| app.shell.hold_addon(model.addon))
            .transpose();
        let outcome = converter::find().map(|exe| {
            if let Err(why) = &held {
                return converter::Outcome {
                    failed: files.len(),
                    error: Some(why.clone()),
                    ..Default::default()
                };
            }
            converter::run_conversion(
                &app.shell.system(),
                &exe,
                &op,
                &files,
                &values,
                &cancel,
                &mut |fraction| {
                    if current(&app) == Some(id) {
                        progress(&app, fraction);
                    }
                },
            )
        });
        app.post(move |app| done(app, outcome, files));
    });
    Ok(())
}

/// Escape is closing the wheel: when it shows the running conversion, the result stays away.
pub fn hush(app: &AppState) {
    let open = current(app);
    if let Some(job) = app.job().as_mut()
        && open == Some(job.session)
    {
        job.hushed = true;
    }
}

/// Sends how far the conversion is to the wheel. From any thread.
fn progress(app: &AppState, fraction: f64) {
    app.post(move |app| app.shell.progress(fraction as f32));
}

/// The line the wheel shows for a finished run. It holds file names at most, never a path.
fn note_text(failed: usize, error: Option<&str>, saved: &[String], cancelled: bool) -> String {
    if cancelled {
        return match saved.len() {
            0 => "Conversion cancelled".to_owned(),
            n => format!("Cancelled, saved {n}"),
        };
    }
    let mut text = summary(failed, error, saved);
    // An error text may quote a path.
    if text.contains('\\') || text.contains('/') {
        text = "The file could not be converted".to_owned();
    }
    if saved.is_empty() && failed > 0 {
        text = format!("{text} ({failed} failed)");
    }
    text
}

/// A run that made nothing leaves the one before it undoable.
fn remember(last: &mut Option<Last>, created: Vec<Created>, sources: Vec<PathBuf>) {
    if !created.is_empty() {
        *last = Some(Last { created, sources });
    }
}

fn done(app: &AppState, outcome: Option<converter::Outcome>, sources: Vec<PathBuf>) {
    let state = app;
    let Some(job) = state.job().take() else {
        return;
    };
    app.host().set_converting(false);
    let failed_run = outcome
        .as_ref()
        .is_none_or(|o| !job.cancel.load(Ordering::SeqCst) && (o.failed > 0 || o.error.is_some()));
    let mut worked = false;
    // None: it worked with nothing to say, and the new file is the answer.
    let text = match outcome {
        None => Some(converter::MISSING.to_owned()),
        Some(outcome) => {
            let failed = outcome.failed;
            let made = outcome.created.len();
            tracing::info!(target: "whirl_lib::wheel::converting", "convert done converted={made} failed={failed}");
            let saved: Vec<String> = outcome
                .created
                .iter()
                .filter_map(|c| c.path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .collect();
            let cancelled = job.cancel.load(Ordering::SeqCst);
            worked = !failed_run && !cancelled && made > 0 && outcome.leftover.is_none();
            // A run that worked says only what the converter remarked on, if anything.
            let text = if worked {
                outcome.note
            } else {
                let mut text = outcome.said.unwrap_or_else(|| {
                    note_text(failed, outcome.error.as_deref(), &saved, cancelled)
                });
                for more in [outcome.note, outcome.leftover].into_iter().flatten() {
                    text = format!("{text}. {more}");
                }
                Some(text)
            };
            let mut last = state.last();
            remember(&mut last, outcome.created, sources);
            app.host().set_undo(last.is_some());
            text
        }
    };
    match (current(state), text) {
        (Some(open), Some(text)) if open == job.session => show_in(state, open, text),
        (Some(open), None) if open == job.session => super::close(state, "done"),
        // Another wheel is open: the tray still offers undo.
        (Some(_), _) | (None, None) => {}
        // Once the wheel is closed, a run that worked stays quiet.
        (None, Some(_)) if (job.hushed || worked) && !failed_run => {}
        (None, Some(text)) => reshow(state, job.bounds, text),
    }
}

/// The wheel was closed while converting: back where it was, without taking focus.
fn reshow(state: &AppState, bounds: Option<Bounds>, text: String) {
    let Some(bounds) = bounds else {
        return;
    };
    state.clear_t0();
    if !state.shell.show_at(bounds) {
        return;
    }
    let id = state.next_session();
    let mut model = bare(id, Mode::Hotkey, "Whirl".to_owned(), false);
    model.note = Some(Note { text });
    *state.session() = Some(Session {
        model: model.clone(),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    });
    state.shell.set_model(model);
}

/// How long Quit waits for a cancelled conversion to put its finished files in place.
const QUIT_WAIT: Duration = Duration::from_secs(10);

fn running(app: &AppState) -> bool {
    app.job().is_some()
}

/// The tray's Quit.
pub fn quit(app: &impl Handle) {
    super::on_quit(app);
}

pub(super) fn wind_down(app: &AppState) {
    if !running(app) {
        app.host().quit();
        return;
    }
    cancel(app);
    let text = "Finishing up".to_owned();
    match current(app) {
        Some(id) => show_in(app, id, text),
        None => notify(app, text),
    }
    let app = app.clone();
    thread::spawn(move || {
        let end = Instant::now() + QUIT_WAIT;
        while running(&app) && Instant::now() < end {
            thread::sleep(Duration::from_millis(100));
        }
        app.host().quit();
    });
}

/// Ends the running conversion. Groups already finished stay, and undo covers them.
pub fn cancel(app: &impl Handle) {
    if let Some(state) = app.state() {
        let job = state.job();
        // Says whether a click on the hub got here, and whether there was a run to end.
        tracing::info!(target: "whirl_lib::wheel::converting", "cancel asked running={}", job.is_some());
        if let Some(job) = job.as_ref() {
            job.cancel.store(true, Ordering::SeqCst);
        }
    }
}

/// Recycles what the last conversion made, keeping anything that changed since.
pub fn undo(app: &impl Handle) {
    let Some(state) = app.state() else {
        return;
    };
    if state.quitting() {
        return;
    }
    let Some(last) = state.last().take() else {
        return;
    };
    state.host().set_undo(false);
    let app = state.clone();
    thread::spawn(move || {
        let (gone, kept) = plan(&last.created, &last.sources);
        // Nothing of it is there any more: Explorer's own undo, or the user, was first.
        let result = if gone.is_empty() && kept.is_empty() {
            Ok(None)
        } else {
            app.shell
                .recycle_all(&gone)
                .map(|long| Some(kept.len() + long))
        };
        app.post(move |app| undone(app, result, last));
    });
}

fn undone(app: &AppState, result: Result<Option<usize>, String>, last: Last) {
    let state = app;
    let (text, again) = match result {
        Ok(None) => ("Already undone".to_owned(), false),
        Ok(Some(0)) => ("Undone".to_owned(), false),
        Ok(Some(1)) => ("Kept 1 changed file".to_owned(), false),
        Ok(Some(n)) => (format!("Kept {n} changed files"), false),
        Err(text) => (text, true),
    };
    tracing::info!(target: "whirl_lib::wheel::converting", "undo done failed={}", u8::from(again));
    if again {
        // Nothing is forgotten, unless a newer conversion has taken its place.
        let mut slot = state.last();
        if slot.is_none() {
            *slot = Some(last);
            app.host().set_undo(true);
        }
    }
    let note = state
        .session()
        .as_ref()
        .map(|s| (s.model.session, s.model.note.is_some()));
    match note {
        Some((id, true)) => show_in(state, id, text),
        // Ctrl+Z in a wheel of items: it says so there. A running one keeps its progress.
        Some((id, false)) if state.job().is_none() => show_in(state, id, text),
        Some(_) => {}
        None => notify(app, text),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::tests::{NoHost, app as fake_app, closed_with, is_open, three_levels};
    use super::*;

    fn shown(app: &AppState) -> Option<WheelModel> {
        app.session().as_ref().map(|s| s.model.clone())
    }

    /// A conversion that runs until something ends it.
    fn arm_job(app: &AppState) {
        *app.job() = Some(Job {
            session: 0,
            cancel: Arc::default(),
            bounds: None,
            hushed: false,
        });
    }

    #[test]
    fn a_loading_wheel_takes_a_drop_and_is_filled_in_place() {
        let app = fake_app().0;
        let files = vec![PathBuf::from("a.png")];
        if let Some(open) = app.session().as_mut() {
            open.files.clone_from(&files);
            open.actions.clear();
        }
        // Nothing to pick and nothing on the way: a drop is not taken.
        assert!(!mark_dropped(&app, &files));
        let cancel = loading(&app, 1, "Asking the site...").expect("loading");
        let model = shown(&app).expect("open");
        assert_eq!(model.loading.as_deref(), Some("Asking the site..."));
        assert!(model.sets.is_empty());
        assert!(mark_dropped(&app, &files));
        assert_eq!(app.dropped(), 1);

        assert!(loaded(&app, 1, &three_levels()));
        let model = shown(&app).expect("open");
        assert_eq!((model.session, model.loading), (1, None));
        assert_eq!(model.sets.len(), 1);
        assert_eq!(app.session().as_ref().map(|s| s.files.clone()), Some(files));
        // Filled once. Closing it now cancels nothing.
        assert!(!loaded(&app, 1, &three_levels()));
        crate::session::close(&app, "test");
        assert!(!cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn closing_a_loading_wheel_tells_the_caller() {
        let app = fake_app().0;
        assert!(loading(&app, 2, "Asking").is_none());
        let cancel = loading(&app, 1, "Asking").expect("loading");
        crate::session::close_wheel(&app, 1, false);
        assert!(cancel.load(Ordering::SeqCst));
        assert!(!loaded(&app, 1, &three_levels()));
        assert!(!load_failed(&app, 1, "No".to_owned()));
        assert!(!is_open(&app));
    }

    #[test]
    fn a_failed_load_says_why_and_closes_as_a_result_does() {
        let app = fake_app().0;
        let cancel = loading(&app, 1, "Asking").expect("loading");
        assert!(load_failed(&app, 1, "The site did not answer".to_owned()));
        let model = shown(&app).expect("open");
        assert_eq!(model.loading, None);
        assert!(model.sets.is_empty());
        assert_eq!(
            model.note.map(|n| n.text).as_deref(),
            Some("The site did not answer")
        );
        crate::session::close(&app, "test");
        assert!(!cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn files_are_kept_only_by_a_wheel_that_has_the_keyboard() {
        let (state, _) = closed_with(Box::new(NoHost));
        let files = || vec![PathBuf::from("a.png")];
        assert_eq!(take_files(&state, files(), || None, |_| true), None);
        assert_eq!(take_files(&state, files(), || Some(1), |_| false), None);
        assert!(state.session().is_none());
        let id = take_files(&state, files(), || Some(1), |_| true);
        assert!(id.is_some());
        assert_eq!(current(&state), id);
        // The open wheel stays.
        assert_eq!(
            take_files(&state, files(), || panic!("shown"), |_| true),
            None
        );
    }

    fn outcome(failed: usize) -> converter::Outcome {
        converter::Outcome {
            failed,
            error: None,
            note: None,
            created: Vec::new(),
            leftover: None,
            said: None,
        }
    }

    #[test]
    fn escape_leaves_the_conversion_running_and_only_a_failure_comes_back() {
        for (failures, comes_back) in [(0, false), (1, true)] {
            let app = fake_app().0;
            arm_job(&app);
            if let Some(job) = app.job().as_mut() {
                job.session = 1;
                job.bounds = Some(Bounds {
                    x: 0,
                    y: 0,
                    size: 520,
                });
            }
            hush(&app);
            crate::session::close(&app, "esc");
            let running = app
                .job()
                .as_ref()
                .is_some_and(|job| job.hushed && !job.cancel.load(Ordering::SeqCst));
            assert!(running, "the conversion was stopped");
            done(&app, Some(outcome(failures)), Vec::new());
            // Only a failure brings the wheel back.
            assert_eq!(app.session().is_some(), comes_back);
        }
    }

    #[test]
    fn a_run_that_worked_closes_its_wheel_and_shows_no_note() {
        for open in [true, false] {
            let app = fake_app().0;
            arm_job(&app);
            if let Some(job) = app.job().as_mut() {
                job.session = 1;
                job.bounds = Some(Bounds {
                    x: 0,
                    y: 0,
                    size: 520,
                });
            }
            if !open {
                crate::session::close(&app, "test");
            }
            let file = std::env::temp_dir().join(format!("whirl-done-{}", std::process::id()));
            fs::write(&file, b"x").expect("write");
            let mut worked = outcome(0);
            worked.created.push(Created {
                print: whirl_core::undo::fingerprint(&file).expect("fingerprint"),
                path: file,
            });
            done(&app, Some(worked), Vec::new());
            assert!(!is_open(&app));
        }
    }

    #[test]
    fn a_run_that_worked_with_a_remark_says_it_only_in_an_open_wheel() {
        for open in [true, false] {
            let app = fake_app().0;
            arm_job(&app);
            if let Some(job) = app.job().as_mut() {
                job.session = 1;
                job.bounds = Some(Bounds {
                    x: 0,
                    y: 0,
                    size: 520,
                });
            }
            if !open {
                crate::session::close(&app, "test");
            }
            let name = format!("whirl-remark-{open}-{}", std::process::id());
            let file = std::env::temp_dir().join(name);
            fs::write(&file, b"x").expect("write");
            let mut worked = outcome(0);
            worked.note = Some("Values only".to_owned());
            worked.created.push(Created {
                print: whirl_core::undo::fingerprint(&file).expect("fingerprint"),
                path: file.clone(),
            });
            done(&app, Some(worked), Vec::new());
            let _ = fs::remove_file(&file);
            let note = shown(&app).and_then(|m| m.note).map(|n| n.text);
            assert_eq!(note.as_deref(), open.then_some("Values only"));
            assert_eq!(is_open(&app), open);
        }
    }

    #[test]
    fn a_run_that_made_nothing_keeps_the_earlier_undo() {
        let file = std::env::temp_dir().join(format!("whirl-undo-{}", std::process::id()));
        fs::write(&file, b"x").expect("write");
        let made = Created {
            print: whirl_core::undo::fingerprint(&file).expect("fingerprint"),
            path: file.clone(),
        };
        let mut last = None;
        remember(&mut last, vec![made], vec![PathBuf::from("first")]);
        remember(&mut last, Vec::new(), vec![PathBuf::from("second")]);
        let _ = fs::remove_file(&file);
        let kept = last.map(|l| l.sources);
        assert_eq!(kept, Some(vec![PathBuf::from("first")]));
    }

    #[test]
    fn a_note_says_how_many_failed() {
        let saved = ["a.jpg".to_owned()];
        assert_eq!(note_text(2, None, &saved, false), "Saved 1, 2 failed");
        assert_eq!(note_text(3, None, &[], false), "Nothing saved (3 failed)");
        assert_eq!(note_text(1, None, &saved, true), "Cancelled, saved 1");
        assert_eq!(note_text(1, None, &[], true), "Conversion cancelled");
    }

    #[test]
    fn the_title_is_a_name_never_a_path() {
        let one = [Path::new("some").join("folder").join("a.png")];
        assert_eq!(title(&one), "a.png");
        assert_eq!(title(&[PathBuf::from("a"), PathBuf::from("b")]), "2 files");
    }

    #[test]
    fn quit_cancels_a_conversion_and_waits_for_it() {
        struct Quits(Arc<AtomicBool>);
        impl crate::session::Host for Quits {
            fn set_tooltip(&self, _: &str) {}
            fn set_converting(&self, _: bool) {}
            fn set_undo(&self, _: bool) {}
            fn open_settings(&self) {}
            fn quit(&self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        // One conversion that ends after a while, and one that never does.
        for stuck in [false, true] {
            let quit = Arc::new(AtomicBool::new(false));
            let (state, _) = closed_with(Box::new(Quits(Arc::clone(&quit))));
            let cancel = Arc::new(AtomicBool::new(false));
            *state.job() = Some(Job {
                session: 1,
                cancel: Arc::clone(&cancel),
                bounds: None,
                hushed: false,
            });
            let asked = Instant::now();
            wind_down(&state);
            assert!(cancel.load(Ordering::SeqCst));
            thread::sleep(Duration::from_millis(300));
            assert!(!quit.load(Ordering::SeqCst));
            if !stuck {
                *state.job() = None;
            }
            while !quit.load(Ordering::SeqCst) && asked.elapsed() < QUIT_WAIT * 2 {
                thread::sleep(Duration::from_millis(50));
            }
            assert!(quit.load(Ordering::SeqCst));
            assert_eq!(asked.elapsed() >= QUIT_WAIT, stuck);
        }
    }
}
