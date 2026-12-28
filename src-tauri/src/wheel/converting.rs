//! From dragged or picked files to new files next to them: the converter wheel, the one running
//! conversion, and undo. File paths stay in Rust, and nothing here logs one.

use std::ffi::OsString;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::config::ConvertSource;
use whirl_core::convert::{ConvertOp, FormatInfo, Report, extension, menu, newest, summary};
use whirl_core::layout::Bounds;
use whirl_core::undo::{Created, plan};
use whirl_core::view::{Mode, Note, Session, WheelModel, convert_session, install_session};

use windows::Win32::UI::Shell::FOLDERID_LocalAppData;

use super::{AppState, Handle, current, lock, notify, show};
use crate::{drag, filee, shell, ui, window};

const MAX_FILES: usize = 200;
const CREATE_NEW_CONSOLE: u32 = 0x10;
const NO_WINGET: &str = "winget is missing. Get Filee from github.com/KnifeLemon/Filee";
const NO_FORMAT: &str = "No shared format";

/// The conversion that is running.
pub struct Job {
    /// The wheel that started it.
    session: u32,
    cancel: Arc<AtomicBool>,
    bounds: Option<Bounds>,
}

/// What the last conversion made, for undo.
pub struct Last {
    created: Vec<Created>,
    sources: Vec<PathBuf>,
}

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
    }
}

/// Puts `next` in place of the open session `id`, keeping its files. False when it is gone.
fn replace(state: &AppState, id: u32, mut next: Session) -> bool {
    let model = next.model.clone();
    {
        let mut open = lock(&state.session);
        let Some(open) = open.as_mut().filter(|s| s.model.session == id) else {
            return false;
        };
        next.files = std::mem::take(&mut open.files);
        *open = next;
    }
    ui::set_model(model);
    true
}

/// Turns the open session `id` into a note.
fn show_in(state: &AppState, id: u32, text: String, undo: bool) {
    let mode = lock(&state.session)
        .as_ref()
        .map_or(Mode::Hotkey, |s| s.model.mode);
    let mut model = bare(id, mode, "Whirl".to_owned(), false);
    model.note = Some(Note { text, undo });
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
    let Some(files) = lock(&state.session)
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
    let mut exts = match exts {
        Ok(exts) => exts,
        Err(text) => {
            // The note closes on its own timer, not with the drag.
            drag::end();
            show_in(state, id, text.to_owned(), false);
            return false;
        }
    };
    exts.sort_unstable();
    exts.dedup();
    let Some(cli) = filee::find() else {
        replace(state, id, install_session(id, mode));
        return true;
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
        let infos: Result<Vec<FormatInfo>, String> =
            exts.iter().map(|ext| filee::formats(&cli, ext)).collect();
        app.post(move |app| offer(app, id, infos));
    });
    true
}

/// The formats arrived. Dropped when another wheel is open by now.
fn offer(app: &AppState, id: u32, infos: Result<Vec<FormatInfo>, String>) {
    let state = app;
    let Some((mode, files)) = lock(&state.session)
        .as_ref()
        .filter(|s| s.model.session == id)
        .map(|s| (s.model.mode, s.files.clone()))
    else {
        return;
    };
    let items = infos.map(|infos| menu(&infos, files.len()));
    match items {
        Ok(items) if !items.is_empty() => {
            tracing::info!("menu items={}", items.len());
            replace(state, id, convert_session(&items, title(&files), id, mode));
        }
        other => {
            drag::end();
            let text = other.err().unwrap_or_else(|| NO_FORMAT.to_owned());
            show_in(state, id, text, false);
        }
    }
}

/// A drag with these files is over the drag wheel `id`. True when a drop would be taken.
pub fn drag_enter(app: &AppState, id: u32, paths: Vec<PathBuf>) -> bool {
    let state = app;
    {
        let mut open = lock(&state.session);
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
    let ready = lock(&state.session)
        .as_ref()
        .filter(|s| !s.actions.is_empty() && s.files == paths)
        .map(|s| s.model.session);
    if let Some(id) = ready {
        state.dropped.store(id, Ordering::Relaxed);
    }
    ready.is_some()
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
    *lock(&state.t0) = None;
    if !claim(show()?) {
        return None;
    }
    let id = state.next_session();
    *lock(&state.session) = Some(Session {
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
        && let Some(id) = take_files(app, files, show, super::claim_keyboard)
    {
        build(app, app, id, Mode::Hotkey);
    }
}

fn last_download() -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(shell::downloads()?)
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
            ConvertSource::Pick => shell::pick_files(),
            ConvertSource::LastDownload => last_download(),
            ConvertSource::ClipboardFiles => shell::clipboard_files().and_then(|files| {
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
            Ok(files) => super::open_for(app, files),
            Err(text) => notify(app, text),
        });
    });
}

/// What `cmd` is told. `/s` strips only the outer quotes, so the quoted path survives spaces and
/// `&`; `/d` skips AutoRun; `/k` keeps the console open so the result can be read.
fn install_line(winget: &Path) -> OsString {
    let mut line = OsString::from("/d /s /k \"\"");
    line.push(winget);
    line.push("\" install --id KnifeLemon.Filee -e\"");
    line
}

/// Fixed arguments only: the person sees and answers winget's own prompts.
pub fn install() -> Result<(), String> {
    let winget = shell::known_folder(&FOLDERID_LocalAppData)
        .map(|base| base.join(r"Microsoft\WindowsApps\winget.exe"))
        // An app alias cannot be opened, only seen.
        .filter(|path| path.symlink_metadata().is_ok())
        .ok_or(NO_WINGET)?;
    let mut cmd = shell::system_command("cmd.exe").ok_or("Could not start the install")?;
    cmd.raw_arg(install_line(&winget))
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map_err(|_| "Could not start the install")?;
    Ok(())
}

/// Starts the conversion of session `id`. The wheel stays and shows its progress.
pub fn start(app: &AppState, state: &AppState, id: u32, op: ConvertOp) -> Result<(), String> {
    let mut job = lock(&state.job);
    if job.is_some() {
        drop(job);
        show_in(state, id, "Still converting".to_owned(), false);
        return Ok(());
    }
    let files = {
        let mut open = lock(&state.session);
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
    if !filee::fits(&op, &files) {
        drop(job);
        let text = "Too many files for one PDF".to_owned();
        show_in(state, id, text, false);
        return Ok(());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *job = Some(Job {
        session: id,
        cancel: Arc::clone(&cancel),
        bounds: window::place(),
    });
    drop(job);
    state.dropped.store(0, Ordering::Relaxed);
    app.host.set_converting(true);
    ui::progress(0.0);
    tracing::info!("run kind=convert");
    let app = app.clone();
    thread::spawn(move || {
        let outcome = filee::find().map(|cli| {
            filee::run_conversion(&cli, &op, &files, &cancel, &mut |fraction| {
                if current(&app) == Some(id) {
                    progress(&app, fraction);
                }
            })
        });
        app.post(move |app| done(app, outcome, files));
    });
    Ok(())
}

/// Sends how far the conversion is to the wheel. From any thread.
fn progress(app: &AppState, fraction: f64) {
    app.post(move |_| ui::progress(fraction as f32));
}

/// The line the wheel shows for a finished run. It holds file names at most, never a path.
fn note_text(report: &Report, saved: &[String], cancelled: bool) -> String {
    if cancelled {
        return match saved.len() {
            0 => "Conversion cancelled".to_owned(),
            n => format!("Cancelled, saved {n}"),
        };
    }
    let mut text = summary(report, saved);
    // Filee's own error text may quote a path.
    if text.contains('\\') || text.contains('/') {
        text = "Filee could not convert it".to_owned();
    }
    if saved.is_empty() && report.failed > 0 {
        text = format!("{text} ({} failed)", report.failed);
    }
    text
}

/// A run that made nothing leaves the one before it undoable.
fn remember(last: &mut Option<Last>, created: Vec<Created>, sources: Vec<PathBuf>) {
    if !created.is_empty() {
        *last = Some(Last { created, sources });
    }
}

fn done(app: &AppState, outcome: Option<filee::Outcome>, sources: Vec<PathBuf>) {
    let state = app;
    let Some(job) = lock(&state.job).take() else {
        return;
    };
    app.host.set_converting(false);
    let (text, undo) = match outcome {
        None => ("Needs Filee".to_owned(), false),
        Some(outcome) => {
            let report = &outcome.report;
            tracing::info!(
                "convert done converted={} failed={}",
                report.converted,
                report.failed
            );
            let saved: Vec<String> = outcome
                .created
                .iter()
                .filter_map(|c| c.path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .collect();
            let mut text = note_text(report, &saved, job.cancel.load(Ordering::SeqCst));
            if let Some(leftover) = outcome.leftover {
                text = format!("{text}. {leftover}");
            }
            let undo = !outcome.created.is_empty();
            let mut last = lock(&state.last);
            remember(&mut last, outcome.created, sources);
            app.host.set_undo(last.is_some());
            (text, undo)
        }
    };
    match current(state) {
        Some(open) if open == job.session => show_in(state, open, text, undo),
        // Another wheel is open: the tray still offers undo.
        Some(_) => {}
        None => reshow(state, job.bounds, text, undo),
    }
}

/// The wheel was closed while converting: back where it was, without taking focus.
fn reshow(state: &AppState, bounds: Option<Bounds>, text: String, undo: bool) {
    let Some(bounds) = bounds else {
        return;
    };
    *lock(&state.t0) = None;
    if !ui::show(bounds) {
        return;
    }
    let id = state.next_session();
    let mut model = bare(id, Mode::Hotkey, "Whirl".to_owned(), false);
    model.note = Some(Note { text, undo });
    *lock(&state.session) = Some(Session {
        model: model.clone(),
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    });
    ui::set_model(model);
}

/// How long Quit waits for a cancelled conversion to put its finished files in place.
const QUIT_WAIT: Duration = Duration::from_secs(10);

fn running(app: &AppState) -> bool {
    lock(&app.job).is_some()
}

/// The tray's Quit.
pub fn quit(app: &impl Handle) {
    super::on_quit(app);
}

pub(super) fn wind_down(app: &AppState) {
    if !running(app) {
        app.host.quit();
        return;
    }
    cancel(app);
    let text = "Finishing up".to_owned();
    match current(app) {
        Some(id) => show_in(app, id, text, false),
        None => notify(app, text),
    }
    let app = app.clone();
    thread::spawn(move || {
        let end = Instant::now() + QUIT_WAIT;
        while running(&app) && Instant::now() < end {
            thread::sleep(Duration::from_millis(100));
        }
        app.host.quit();
    });
}

#[cfg(test)]
pub(crate) fn arm_undo(app: &AppState) {
    *lock(&app.last) = Some(Last {
        created: Vec::new(),
        sources: Vec::new(),
    });
}

/// A conversion that runs until the test drops it.
#[cfg(test)]
pub(crate) fn arm_job(app: &AppState) {
    *lock(&app.job) = Some(Job {
        session: 0,
        cancel: Arc::default(),
        bounds: None,
    });
}

#[cfg(test)]
pub(crate) fn disarm_job(app: &AppState) {
    *lock(&app.job) = None;
}

#[cfg(test)]
pub(crate) fn undo_armed(app: &AppState) -> bool {
    lock(&app.last).is_some()
}

/// Ends the running conversion. Groups already finished stay, and undo covers them.
pub fn cancel(app: &impl Handle) {
    if let Some(state) = app.state()
        && let Some(job) = lock(&state.job).as_ref()
    {
        job.cancel.store(true, Ordering::SeqCst);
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
    let Some(last) = lock(&state.last).take() else {
        return;
    };
    state.host.set_undo(false);
    let app = state.clone();
    thread::spawn(move || {
        let (gone, kept) = plan(&last.created, &last.sources);
        let result = shell::recycle(&gone).map(|long| kept.len() + long);
        app.post(move |app| undone(app, result, last));
    });
}

fn undone(app: &AppState, result: Result<usize, String>, last: Last) {
    let state = app;
    let (text, again) = match result {
        Ok(0) => ("Undone".to_owned(), false),
        Ok(1) => ("Kept 1 changed file".to_owned(), false),
        Ok(n) => (format!("Kept {n} changed files"), false),
        Err(text) => (text, true),
    };
    tracing::info!("undo done failed={}", u8::from(again));
    if again {
        // Nothing is forgotten, unless a newer conversion has taken its place.
        let mut slot = lock(&state.last);
        if slot.is_none() {
            *slot = Some(last);
            app.host.set_undo(true);
        }
    }
    let note = lock(&state.session)
        .as_ref()
        .map(|s| (s.model.session, s.model.note.is_some()));
    match note {
        Some((id, true)) => show_in(state, id, text, false),
        Some(_) => {}
        None => notify(app, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(failed: u32) -> Report {
        Report {
            converted: 0,
            skipped: 0,
            failed,
            files: Vec::new(),
        }
    }

    #[test]
    fn the_install_line_survives_spaces_and_ampersands() {
        let winget = Path::new(r"C:\Users\A & B\AppData\Local\Microsoft\WindowsApps\winget.exe");
        assert_eq!(
            install_line(winget),
            r#"/d /s /k ""C:\Users\A & B\AppData\Local\Microsoft\WindowsApps\winget.exe" install --id KnifeLemon.Filee -e""#
        );
    }

    /// The same line, run for real against a stand-in that only echoes.
    #[test]
    fn cmd_runs_the_quoted_path() {
        let dir = std::env::temp_dir().join(format!("whirl A & B {}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        let fake = dir.join("fake winget.cmd");
        fs::write(&fake, "@echo ran %*\r\n").expect("write");
        let line = install_line(&fake)
            .to_string_lossy()
            .replacen("/k", "/c", 1);
        let output = shell::system_command("cmd.exe")
            .expect("system folder")
            .raw_arg(line)
            .output()
            .expect("cmd");
        // Left for the system to clear if something still holds it.
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "ran install --id KnifeLemon.Filee -e"
        );
    }

    struct NoHost;

    impl super::super::Host for NoHost {
        fn set_tooltip(&self, _: &str) {}
        fn set_converting(&self, _: bool) {}
        fn set_undo(&self, _: bool) {}
        fn open_settings(&self) {}
        fn quit(&self) {}
    }

    #[test]
    fn files_are_kept_only_by_a_wheel_that_has_the_keyboard() {
        let loaded = whirl_core::store::Loaded {
            config: whirl_core::defaults::defaults(),
            problem: None,
            bytes: None,
        };
        let state = AppState::new(loaded, Box::new(NoHost));
        let files = || vec![PathBuf::from("a.png")];
        assert_eq!(take_files(&state, files(), || None, |_| true), None);
        assert_eq!(take_files(&state, files(), || Some(1), |_| false), None);
        assert!(lock(&state.session).is_none());
        let id = take_files(&state, files(), || Some(1), |_| true);
        assert!(id.is_some());
        assert_eq!(current(&state), id);
        // The open wheel stays.
        assert_eq!(
            take_files(&state, files(), || panic!("shown"), |_| true),
            None
        );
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
        assert_eq!(note_text(&report(2), &saved, false), "Saved 1, 2 failed");
        assert_eq!(
            note_text(&report(3), &[], false),
            "Nothing saved (3 failed)"
        );
        assert_eq!(note_text(&report(1), &saved, true), "Cancelled, saved 1");
        assert_eq!(note_text(&report(1), &[], true), "Conversion cancelled");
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
        impl super::super::Host for Quits {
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
            let loaded = whirl_core::store::Loaded {
                config: whirl_core::defaults::defaults(),
                problem: None,
                bytes: None,
            };
            let quit = Arc::new(AtomicBool::new(false));
            let state = AppState::new(loaded, Box::new(Quits(Arc::clone(&quit))));
            let cancel = Arc::new(AtomicBool::new(false));
            *lock(&state.job) = Some(Job {
                session: 1,
                cancel: Arc::clone(&cancel),
                bounds: None,
            });
            let asked = Instant::now();
            wind_down(&state);
            assert!(cancel.load(Ordering::SeqCst));
            thread::sleep(Duration::from_millis(300));
            assert!(!quit.load(Ordering::SeqCst));
            if !stuck {
                *lock(&state.job) = None;
            }
            while !quit.load(Ordering::SeqCst) && asked.elapsed() < QUIT_WAIT * 2 {
                thread::sleep(Duration::from_millis(50));
            }
            assert!(quit.load(Ordering::SeqCst));
            assert_eq!(asked.elapsed() >= QUIT_WAIT, stuck);
        }
    }
}
