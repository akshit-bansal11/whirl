//! Running `whirl-convert.exe`, the built-in converter. It only ever writes into a new staging
//! folder; the results are then moved into place without replacing anything. Nothing here logs a
//! path.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value};
use whirl_core::convert::{ConvertOp, Line, Menu, menu_args, parse_line, patterned, run_args};
use whirl_core::undo::{Created, fingerprint};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::core::PCWSTR;

use crate::shell::move_new;

const EXE: &str = "whirl-convert.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STAGING_PREFIX: &str = ".whirl-tmp-";
const CANCELLED: &str = "Conversion cancelled";
const MENU_LIMIT: Duration = Duration::from_secs(10);
/// Windows takes 32,767 characters on a command line; this leaves room to spare.
const LINE_LIMIT: usize = 30_000;
pub const MISSING: &str = "The converter is missing. Install Whirl again.";
const BROKEN: &str = "The converter does not work. Install Whirl again.";

/// What one whole conversion left behind.
#[derive(Default)]
pub struct Outcome {
    /// Jobs that did not finish: one for each file, or one for a joined run.
    pub failed: usize,
    /// Why, in the converter's words.
    pub error: Option<String>,
    /// What the converter said about its results.
    pub note: Option<String>,
    /// Every new file or folder, for undo.
    pub created: Vec<Created>,
    /// Names every staging folder that still holds something.
    pub leftover: Option<String>,
}

/// The converter beside this program, and nowhere else: a file of its name found elsewhere could
/// be anyone's.
pub fn find() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.parent()?.join(EXE);
    exe.is_file().then_some(exe)
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

/// The wheel for files with these extensions.
pub fn menu(exe: &Path, extensions: &[String], count: usize) -> Result<Menu, String> {
    let mut ask = command(exe);
    ask.args(menu_args(extensions, count));
    let json = answer(ask, MENU_LIMIT)?;
    serde_json::from_str(&json).map_err(|_| BROKEN.to_string())
}

/// The options the Settings tab shows, as the converter lists them.
pub fn settings_list(exe: &Path) -> Result<String, String> {
    let mut ask = command(exe);
    ask.arg("settings");
    answer(ask, MENU_LIMIT)
}

/// A job that holds the converter and every encoder it starts. Closing it ends them all.
struct Job(HANDLE);

impl Job {
    fn holding(child: &Child) -> windows::core::Result<Self> {
        // SAFETY: no attributes and no name; the handle is owned by `Job` from here on.
        let job = Self(unsafe { CreateJobObjectW(None, PCWSTR::null()) }?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `limits` is the structure this class takes, with its size. The process handle
        // is open for as long as `child` is.
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
        }
        Ok(job)
    }

    fn end(&self) {
        // SAFETY: the handle is open. A failure is followed by the close, which also ends it.
        let _ = unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// What `command` prints, from within a job that is ended when `limit` passes.
fn answer(mut command: Command, limit: Duration) -> Result<String, String> {
    let failed = || BROKEN.to_string();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    let Ok(job) = Job::holding(&child) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(failed());
    };
    let (send, text) = mpsc::channel();
    if let Some(mut pipe) = child.stdout.take() {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            // A broken pipe leaves text that does not parse, which is reported as a failure.
            let _ = pipe.read_to_end(&mut bytes);
            let _ = send.send(bytes);
        });
    }
    // The pipe closes only when the converter and everything it started have gone.
    let got = text.recv_timeout(limit);
    if got.is_err() {
        job.end();
    }
    drop(job);
    let _ = child.wait();
    let bytes = got.map_err(|_| "The converter did not answer".to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Gives `keep` each line, until it says no. Bytes that are not UTF-8 are replaced, so one odd
/// file name cannot stop the reading and leave the converter stuck on a full pipe.
fn each_line(mut from: impl BufRead, mut keep: impl FnMut(String) -> bool) {
    let mut line = Vec::new();
    while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&line);
        if !keep(text.trim_end_matches(['\r', '\n']).to_string()) {
            break;
        }
        line.clear();
    }
}

/// What one run of the converter left behind.
#[derive(Default)]
struct Run {
    /// Jobs said to be done, and every output of them.
    done: usize,
    outputs: Vec<String>,
    error: Option<String>,
    note: Option<String>,
    /// The program ran to its end and reported no problem.
    success: bool,
}

impl Run {
    fn failed(error: &str) -> Run {
        Run {
            error: Some(error.to_string()),
            ..Run::default()
        }
    }
}

/// One run into `staging`. Setting `cancelled` ends the process. `on_fraction` gets the progress
/// over all `jobs`.
fn convert(
    exe: &Path,
    args: &[std::ffi::OsString],
    jobs: usize,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Run {
    let Ok(mut child) = command(exe)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return Run::failed(BROKEN);
    };
    let Ok(job) = Job::holding(&child) else {
        // Without the job it could not be stopped for certain, so it does not run.
        let _ = child.kill();
        let _ = child.wait();
        return Run::failed(BROKEN);
    };

    // The pipe is drained on its own thread, so it cannot fill up and stall the converter.
    let (send, lines) = mpsc::channel::<String>();
    let stderr = child.stderr.take().map(|pipe| {
        thread::spawn(move || {
            each_line(BufReader::new(pipe), |line| send.send(line).is_ok());
        })
    });

    let mut latest: HashMap<String, f64> = HashMap::new();
    let mut run = Run::default();
    let mut read = |line: String| match parse_line(&line) {
        Some(Line::Progress { source, fraction }) => {
            latest.insert(source, fraction.clamp(0.0, 1.0));
            on_fraction(latest.values().sum::<f64>() / jobs.max(1) as f64);
        }
        Some(Line::File {
            state,
            outputs,
            error,
            note,
            ..
        }) => {
            if state == "done" {
                run.note = run.note.take().or(note);
                run.done += 1;
                run.outputs.extend(outputs);
            } else if run.error.is_none() {
                run.error = error;
            }
        }
        Some(Line::Error { message }) => {
            run.error.get_or_insert(message);
        }
        // Anything else could quote a path, so it is not kept.
        None => {}
    };
    let mut killed = false;
    let status = loop {
        match child.try_wait() {
            Ok(None) => {}
            status => break status.ok().flatten(),
        }
        if !killed && cancelled.load(Ordering::SeqCst) {
            job.end();
            killed = true;
        }
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(50)) {
            read(line);
        } else {
            // Also reached at once when stderr is closed, so this never spins.
            thread::sleep(Duration::from_millis(10));
        }
    };
    // An encoder that outlived the converter holds the pipe open, so it goes before the join.
    drop(job);
    if let Some(thread) = stderr {
        // A reader that panicked has nothing left to give.
        let _ = thread.join();
    }
    lines.try_iter().for_each(&mut read);
    run.success = status.is_some_and(|s| s.success());
    run
}

/// What these files add to a command line, quotes and spaces included.
fn length(file: &Path) -> usize {
    file.as_os_str().encode_wide().count() + 3
}

/// False for a joined run that cannot be said on one command line.
pub fn fits(op: &ConvertOp, files: &[PathBuf]) -> bool {
    // The folder written to and the options come on top of the files.
    let extra = 200 + files.first().map_or(0, |f| length(f));
    !op.join || files.iter().map(|f| length(f)).sum::<usize>() + extra <= LINE_LIMIT
}

/// A joined run is one group, its files in the order of their names, saved beside the first of
/// them. Otherwise one group per folder. A chosen output folder takes them all.
fn groups(op: &ConvertOp, files: &[PathBuf], into: Option<&Path>) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let parent = |file: &Path| {
        into.map_or_else(
            || file.parent().map(Path::to_path_buf).unwrap_or_default(),
            Path::to_path_buf,
        )
    };
    if op.join {
        let mut files = files.to_vec();
        files.sort_by_key(|f| f.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        return files
            .first()
            .map(|f| (parent(f), files.clone()))
            .into_iter()
            .collect();
    }
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    for file in files {
        let folder = parent(file);
        let add = length(file);
        let open = groups
            .iter()
            .zip(&used)
            .position(|((dir, _), used)| *dir == folder && used + add <= LINE_LIMIT);
        match open {
            Some(i) => {
                groups[i].1.push(file.clone());
                used[i] += add;
            }
            None => {
                used.push(200 + length(&folder) + add);
                groups.push((folder, vec![file.clone()]));
            }
        }
    }
    groups
}

fn create_staging(dest: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let staging = dest.join(format!("{STAGING_PREFIX}{}-{n}", std::process::id()));
    // `create_dir` fails on an existing folder, so the folder is always this run's own.
    fs::create_dir(&staging).map_err(|_| "Can't write next to the files".to_string())?;
    Ok(staging)
}

/// Collects what may be moved from `dir`. True when everything in it is finished output.
fn finished(dir: &Path, wanted: &HashSet<PathBuf>, out: &mut Vec<PathBuf>) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut all = true;
    for entry in entries {
        let Ok(entry) = entry else {
            all = false;
            continue;
        };
        let path = entry.path();
        if wanted.contains(&path) {
            out.push(path);
        } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let mut inside = Vec::new();
            if finished(&path, wanted, &mut inside) && !inside.is_empty() {
                out.push(path);
            } else {
                out.append(&mut inside);
                all = false;
            }
        } else {
            all = false;
        }
    }
    all
}

/// Moves the finished outputs into place and records them, then clears the staging folder.
/// What is left after a run that was not `clean` is partial output and is deleted. After a clean
/// run it is something unexpected and stays. True when the folder is still there.
fn settle(
    staging: &Path,
    dest: &Path,
    outputs: &[&String],
    clean: bool,
    pattern: &str,
    created: &mut Vec<Created>,
) -> bool {
    let Ok(root) = fs::canonicalize(staging) else {
        return staging.exists();
    };
    // Only what really lies inside the staging folder, however the path was written.
    let wanted: HashSet<PathBuf> = outputs
        .iter()
        .filter_map(|output| fs::canonicalize(output).ok())
        .filter(|path| *path != root && path.starts_with(&root))
        .collect();
    let mut ready = Vec::new();
    finished(&root, &wanted, &mut ready);
    let mut stuck = false;
    for from in ready {
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        match move_new(&from, dest, &patterned(&name, pattern)) {
            // Without a fingerprint undo leaves the file alone.
            Ok(path) => {
                if let Ok(print) = fingerprint(&path) {
                    created.push(Created { path, print });
                }
            }
            Err(_) => stuck = true,
        }
    }
    // A failed removal is found by the `exists` check.
    if !stuck {
        let _ = if clean {
            fs::remove_dir(staging)
        } else {
            fs::remove_dir_all(staging)
        };
    }
    staging.exists()
}

/// A leftover folder as the note names it: its own name and the one above, never the path.
fn named(staging: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    format!("{} in {}", name(Some(staging)), name(staging.parent()))
}

/// The stored settings as a file for the converter, if there are any.
fn settings_file(values: &Map<String, Value>) -> Option<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    if values.is_empty() {
        return None;
    }
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("whirl-settings-{}-{n}.json", std::process::id());
    let path = std::env::temp_dir().join(name);
    // Without it the defaults are used.
    let bytes = serde_json::to_vec(values).ok()?;
    fs::write(&path, bytes).ok().map(|()| path)
}

/// One whole conversion, group by group. Groups finished before a cancel are kept. `values` is
/// what is stored under `convert` in config.json.
pub fn run_conversion(
    exe: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    values: &Map<String, Value>,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Outcome {
    let mut outcome = Outcome::default();
    let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default();
    let pattern = text("output.pattern");
    let folder = Some(text("output.folder"))
        .filter(|f| !f.is_empty())
        .map(Path::new);
    let jobs = |group: &[PathBuf]| if op.join { 1 } else { group.len() };
    if folder.is_some_and(|f| !f.is_absolute() || !f.is_dir()) {
        outcome.failed = jobs(files);
        outcome.error = Some("The output folder in Settings is not there".to_string());
        return outcome;
    }
    let settings = settings_file(values);
    let total = files.len().max(1) as f64;
    let mut done = 0;
    let mut leftovers = Vec::new();
    for (dest, group) in groups(op, files, folder) {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let staging = match create_staging(&dest) {
            Ok(staging) => staging,
            Err(error) => {
                outcome.failed += jobs(&group);
                outcome.error.get_or_insert(error);
                done += group.len();
                continue;
            }
        };
        let share = group.len() as f64 / total;
        let before = done as f64 / total;
        let args = run_args(op, &group, &staging, settings.as_deref());
        let run = convert(exe, &args, jobs(&group), cancelled, &mut |fraction| {
            on_fraction(before + share * fraction);
        });
        done += group.len();
        let stopped = cancelled.load(Ordering::SeqCst);
        let failed = jobs(&group).saturating_sub(run.done);
        outcome.failed += failed;
        outcome.note = outcome.note.take().or_else(|| run.note.clone());
        if failed > 0 {
            let error = if stopped {
                Some(CANCELLED.to_string())
            } else {
                run.error.or_else(|| Some(BROKEN.to_string()))
            };
            if outcome.error.is_none() {
                outcome.error = error;
            }
        }
        let clean = !stopped && failed == 0 && run.success;
        let outputs: Vec<&String> = run.outputs.iter().collect();
        if settle(
            &staging,
            &dest,
            &outputs,
            clean,
            pattern,
            &mut outcome.created,
        ) {
            leftovers.push(named(&staging));
        }
    }
    if let Some(file) = settings {
        // Left for the system to clear if it is held.
        let _ = fs::remove_file(file);
    }
    if !leftovers.is_empty() {
        outcome.leftover = Some(format!("Some files are still in {}", leftovers.join(", ")));
    }
    outcome
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_line_that_is_not_utf8_does_not_stop_the_reader() {
        let mut got = Vec::new();
        each_line(&b"one\r\n\xff odd\nthree"[..], |line| {
            got.push(line);
            true
        });
        assert_eq!(got, ["one", "\u{fffd} odd", "three"]);
    }

    #[test]
    fn a_silent_converter_is_given_up_on() {
        let cmd = |line: &str| {
            let mut cmd = crate::shell::system_command("cmd.exe").expect("system folder");
            cmd.raw_arg(line);
            cmd
        };
        let limit = Duration::from_secs(10);
        assert_eq!(
            answer(cmd("/d /c echo hi"), limit).map(|s| s.trim().to_string()),
            Ok("hi".to_string())
        );
        let started = std::time::Instant::now();
        assert_eq!(
            answer(cmd("/d /c ping -n 60 127.0.0.1"), Duration::from_secs(1)),
            Err("The converter did not answer".to_string())
        );
        assert!(started.elapsed() < limit);
    }

    /// A temp folder that is removed with its contents.
    pub(crate) struct Temp(PathBuf);

    impl Temp {
        pub(crate) fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("whirl-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).expect("temp dir");
            Self(dir)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }

        pub(crate) fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).expect("write");
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            // Left for the runner to clear if something still holds it.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn to_jpg() -> ConvertOp {
        ConvertOp {
            to: "jpg".to_string(),
            ..ConvertOp::default()
        }
    }

    fn one_pdf() -> ConvertOp {
        ConvertOp {
            to: "pdf".to_string(),
            option: Some("one".to_string()),
            join: true,
        }
    }

    fn no_staging(dir: &Path) -> bool {
        fs::read_dir(dir).expect("read_dir").all(|entry| {
            let name = entry.expect("entry").file_name();
            !name.to_string_lossy().starts_with(STAGING_PREFIX)
        })
    }

    /// A stand-in converter. The fifth argument of a run is the output folder.
    fn fake(dir: &Temp, script: &str) -> PathBuf {
        dir.file("fake.cmd", format!("@echo off\r\n{script}\r\n").as_bytes())
    }

    /// Writes `name` into the output folder and says on stderr that it is finished.
    fn done_line(name: &str) -> String {
        format!(
            "echo {name}> \"%~5\\{name}\"\r\nset \"o=%~5\"\r\n\
             echo {{\"event\":\"file\",\"source\":\"{name}\",\"state\":\"done\",\
             \"outputs\":[\"%o:\\=\\\\%\\\\{name}\"]}} 1>&2"
        )
    }

    fn two_done_then(rest: &str) -> String {
        format!(
            "{}\r\n{}\r\necho part> \"%~5\\half.jpg\"\r\n{rest}",
            done_line("one.jpg"),
            done_line("two.jpg")
        )
    }

    #[test]
    fn only_the_program_beside_this_one_is_found() {
        let beside = std::env::current_exe().ok();
        let beside = beside.as_deref().and_then(Path::parent);
        assert!(find().is_none_or(|exe| exe.parent() == beside && exe.ends_with(EXE)));
    }

    fn assert_two_saved(dir: &Temp, outcome: &Outcome) {
        assert_eq!(outcome.created.len(), 2);
        assert!(dir.path().join("one.jpg").is_file());
        assert!(dir.path().join("two.jpg").is_file());
        assert!(!dir.path().join("half.jpg").exists());
    }

    #[test]
    fn finished_files_survive_a_death_and_a_broken_line() {
        let dir = Temp::new("dies");
        let exe = fake(&dir, &two_done_then("echo {broken 1>&2\r\nexit /b 1"));
        assert_two_saved(&dir, &run(&dir, &exe, &AtomicBool::new(false)));
    }

    #[test]
    fn finished_files_survive_a_cancel() {
        let dir = Temp::new("hangs");
        let exe = fake(&dir, &two_done_then("ping -n 60 127.0.0.1 >nul"));
        let cancelled = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_secs(3));
                cancelled.store(true, Ordering::SeqCst);
            });
            run(&dir, &exe, &cancelled)
        });
        assert_two_saved(&dir, &outcome);
    }

    #[test]
    fn an_engine_holding_the_pipe_does_not_hang_the_run() {
        let dir = Temp::new("orphan");
        let exe = fake(
            &dir,
            &two_done_then("start \"\" /b ping -n 60 127.0.0.1 1>&2\r\nexit /b 1"),
        );
        let start = std::time::Instant::now();
        assert_two_saved(&dir, &run(&dir, &exe, &AtomicBool::new(false)));
        assert!(start.elapsed() < Duration::from_secs(40));
    }

    #[test]
    fn only_finished_outputs_inside_the_staging_folder_move() {
        let dir = Temp::new("outside");
        let outside = dir.file("mine.txt", b"mine");
        let json = outside.to_string_lossy().replace('\\', "\\\\");
        let exe = fake(
            &dir,
            &format!(
                "echo part> \"%~5\\bad.jpg\"\r\necho {{\"event\":\"file\",\"source\":\"a\",\
                 \"state\":\"done\",\"outputs\":[\"{json}\"]}} 1>&2\r\nexit /b 1"
            ),
        );
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert!(outcome.created.is_empty());
        assert!(dir.path().join("mine.txt").is_file());
        assert_eq!(fs::read(outside).expect("read"), b"mine");
    }

    /// `run`, without the checks that expect the staging folder to be gone.
    fn plain(exe: &Path, files: &[PathBuf], values: &Map<String, Value>) -> Outcome {
        let go = AtomicBool::new(false);
        run_conversion(exe, &to_jpg(), files, values, &go, &mut |_| {})
    }

    #[test]
    fn something_unexpected_is_kept_and_named() {
        let dir = Temp::new("unexpected");
        let exe = fake(
            &dir,
            &format!("echo x> \"%~5\\odd.txt\"\r\n{}", done_line("a.jpg")),
        );
        let source = dir.file("a.png", b"source");
        let outcome = plain(&exe, &[source], &Map::new());
        let note = outcome.leftover.expect("named");
        assert!(note.contains(STAGING_PREFIX) && note.contains("whirl-unexpected-"));
        assert!(!note.contains('\\'));
    }

    #[test]
    fn the_output_folder_and_name_pattern_are_kept_to() {
        let dir = Temp::new("chosen");
        let into = dir.path().join("into");
        fs::create_dir_all(&into).expect("folder");
        // The stand-in gets `--settings FILE` too, so its output folder is still the fifth.
        let exe = fake(&dir, &done_line("a.jpg"));
        let source = dir.file("a.png", b"source");
        let mut values = Map::new();
        values.insert("output.folder".into(), into.to_string_lossy().into());
        values.insert("output.pattern".into(), "{name} small".into());
        let outcome = plain(&exe, std::slice::from_ref(&source), &values);
        assert_eq!(outcome.created.len(), 1);
        assert_eq!(outcome.created[0].path, into.join("a small.jpg"));
        assert_eq!(fs::read(&source).expect("read"), b"source");

        values.insert("output.folder".into(), "relative".into());
        let outcome = plain(&exe, &[source], &values);
        assert_eq!(outcome.failed, 1);
        assert!(outcome.created.is_empty());
    }

    #[test]
    fn long_command_lines_split_and_a_long_join_is_refused() {
        let files: Vec<PathBuf> = (0..200)
            .map(|i| PathBuf::from(format!(r"C:\{}\{i}.png", "x".repeat(200))))
            .collect();
        assert!(!fits(&one_pdf(), &files));
        assert!(fits(&one_pdf(), &files[..100]));
        assert!(fits(&to_jpg(), &files));
        let split = groups(&to_jpg(), &files, None);
        assert_eq!(split.len(), 2);
        assert_eq!(split.iter().map(|(_, g)| g.len()).sum::<usize>(), 200);
        for (_, group) in split {
            assert!(group.iter().map(|f| length(f)).sum::<usize>() < LINE_LIMIT);
        }
    }

    fn run(dir: &Temp, exe: &Path, cancelled: &AtomicBool) -> Outcome {
        let source = dir.file("a.png", b"source");
        let outcome = run_conversion(
            exe,
            &to_jpg(),
            std::slice::from_ref(&source),
            &Map::new(),
            cancelled,
            &mut |_| {},
        );
        assert_eq!(fs::read(source).expect("read"), b"source");
        assert!(no_staging(dir.path()));
        assert_eq!(outcome.leftover, None);
        outcome
    }

    #[test]
    fn staging_is_gone_after_success() {
        let dir = Temp::new("success");
        dir.file("a.jpg", b"older");
        let exe = fake(&dir, &done_line("a.jpg"));
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert_eq!(outcome.failed, 0);
        assert_eq!(outcome.created.len(), 1);
        assert_eq!(outcome.created[0].path, dir.path().join("a (2).jpg"));
        assert_eq!(fs::read(dir.path().join("a.jpg")).expect("read"), b"older");
    }

    #[test]
    fn staging_is_gone_after_failure() {
        let dir = Temp::new("failure");
        let exe = fake(
            &dir,
            "echo part> \"%~5\\a.jpg\"\r\necho {\"event\":\"error\",\"message\":\"Broke\"} 1>&2\r\nexit /b 1",
        );
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert_eq!(outcome.failed, 1);
        assert_eq!(outcome.error.as_deref(), Some("Broke"));
        assert!(!dir.path().join("a.jpg").exists());
        assert!(outcome.created.is_empty());
    }

    #[test]
    fn staging_is_gone_after_cancel() {
        let dir = Temp::new("cancel");
        let exe = fake(
            &dir,
            "echo part> \"%~5\\a.jpg\"\r\nping -n 60 127.0.0.1 >nul",
        );
        let cancelled = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_secs(2));
                cancelled.store(true, Ordering::SeqCst);
            });
            run(&dir, &exe, &cancelled)
        });
        assert_eq!(outcome.error.as_deref(), Some(CANCELLED));
        assert!(outcome.created.is_empty());
    }

    #[test]
    fn a_damaged_converter_says_so() {
        let dir = Temp::new("damaged");
        let exe = dir.file(EXE, b"not a program");
        assert_eq!(
            menu(&exe, &["png".to_string()], 1).err(),
            Some(BROKEN.to_string())
        );
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert_eq!(outcome.error.as_deref(), Some(BROKEN));
    }
}
