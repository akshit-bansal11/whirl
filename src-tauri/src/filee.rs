//! Running Filee's command line. Filee only ever writes into a new staging folder; the results
//! are then moved next to the originals without replacing anything. Nothing here logs a path.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use whirl_core::convert::{
    ConvertOp, FormatInfo, Report, ReportFile, args, parse_done, parse_progress,
};
use whirl_core::undo::{Created, fingerprint};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_ProgramFiles};
use windows::core::{HSTRING, PCWSTR};

use crate::shell::{known_folder, move_new};

const CLI: &str = "filee-cli.exe";
const UNINSTALL: &str =
    r"Microsoft\Windows\CurrentVersion\Uninstall\{C8686E06-8327-40A2-B0F7-3DEDD61D9248}_is1";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STAGING_PREFIX: &str = ".whirl-tmp-";
const CANCELLED: &str = "Conversion cancelled";
const FORMATS_LIMIT: Duration = Duration::from_secs(10);
/// Windows takes 32,767 characters on a command line; this leaves room to spare.
const LINE_LIMIT: usize = 30_000;

/// What one whole conversion left behind.
pub struct Outcome {
    pub report: Report,
    /// Every new file or folder, for undo.
    pub created: Vec<Created>,
    /// Names every staging folder that still holds something.
    pub leftover: Option<String>,
}

fn registry_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (subkey, value) = (HSTRING::from(subkey), HSTRING::from(value));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the names are NUL-terminated and `buffer` is writable for `size` bytes.
    let code = unsafe {
        RegGetValueW(
            root,
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if code.is_err() {
        return None;
    }
    let length = buffer.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// The version the installer recorded, if it did.
pub fn installed_version() -> Option<String> {
    [
        (HKEY_CURRENT_USER, format!(r"Software\{UNINSTALL}")),
        (HKEY_LOCAL_MACHINE, format!(r"Software\{UNINSTALL}")),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"Software\WOW6432Node\{UNINSTALL}"),
        ),
    ]
    .into_iter()
    .find_map(|(root, key)| registry_string(root, &key, "DisplayVersion"))
}

/// The installed CLI: the usual folders, then the installer's registry entry, then PATH.
pub fn find() -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(cli) = std::env::var_os("WHIRL_FILEE_CLI") {
        // Pointing it at nothing hides Filee.
        return Some(PathBuf::from(cli)).filter(|cli| cli.is_file());
    }
    let folder = |id, rest: &str| known_folder(id).map(|base| base.join(rest));
    let usual = [
        folder(&FOLDERID_ProgramFiles, "Filee"),
        folder(&FOLDERID_LocalAppData, r"Programs\Filee"),
    ];
    let registered = [
        (HKEY_CURRENT_USER, format!(r"Software\{UNINSTALL}")),
        (HKEY_LOCAL_MACHINE, format!(r"Software\{UNINSTALL}")),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"Software\WOW6432Node\{UNINSTALL}"),
        ),
    ]
    .into_iter()
    .filter_map(|(root, key)| registry_string(root, &key, "InstallLocation"))
    .map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let own = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let excluded: Vec<PathBuf> = own.into_iter().chain(std::env::current_dir()).collect();
    first_cli(usual.into_iter().flatten().chain(registered), &[])
        .or_else(|| first_cli(std::env::split_paths(&path), &excluded))
}

/// The CLI in the first of `dirs` that has it. An empty or relative entry would run whatever sits
/// in the current folder, and so would the folders in `excluded`.
fn first_cli(dirs: impl Iterator<Item = PathBuf>, excluded: &[PathBuf]) -> Option<PathBuf> {
    let excluded: Vec<PathBuf> = excluded
        .iter()
        .filter_map(|dir| fs::canonicalize(dir).ok())
        .collect();
    dirs.filter(|dir| dir.is_absolute())
        .filter(|dir| fs::canonicalize(dir).is_ok_and(|real| !excluded.contains(&real)))
        .map(|dir| dir.join(CLI))
        .find(|cli| cli.is_file())
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

/// What Filee can make from files with this extension.
pub fn formats(cli: &Path, ext: &str) -> Result<FormatInfo, String> {
    static CACHE: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    let parse = |json: &str| {
        serde_json::from_str::<FormatInfo>(json).map_err(|_| "No shared format".to_string())
    };
    let cached = CACHE.lock().ok().and_then(|cache| cache.get(ext).cloned());
    if let Some(json) = cached {
        return parse(&json);
    }
    let mut ask = command(cli);
    ask.args(["formats", ext, "--json"]);
    let json = answer(ask, FORMATS_LIMIT)?;
    let info = parse(&json)?;
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(ext.to_string(), json);
    }
    Ok(info)
}

/// A job that holds Filee and every engine it starts. Closing it ends them all.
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
    let failed = || "Could not start Filee".to_string();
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
    // The pipe closes only when Filee and everything it started have gone.
    let got = text.recv_timeout(limit);
    if got.is_err() {
        job.end();
    }
    drop(job);
    let _ = child.wait();
    let bytes = got.map_err(|_| "Filee did not answer".to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Gives `keep` each line, until it says no. Bytes that are not UTF-8 are replaced, so one odd
/// file name cannot stop the reading and leave Filee stuck on a full pipe.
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

fn failure(op: &ConvertOp, stdout: &str, last_line: Option<String>) -> String {
    let unknown_preset = serde_json::from_str::<serde_json::Value>(stdout)
        .is_ok_and(|v| v["errorKey"] == "cli.unknown_preset");
    match op {
        ConvertOp::Preset { id, .. } if unknown_preset => {
            format!("Filee no longer has the preset this needs ({id})")
        }
        _ => last_line.unwrap_or_else(|| "Filee stopped without a result".to_string()),
    }
}

/// What one run of the CLI left behind.
pub struct Run {
    result: Result<Report, String>,
    /// Source and outputs of every item Filee said it finished, however the run ended.
    done: Vec<(String, Vec<String>)>,
}

/// One run of the CLI into `staging`. Setting `cancelled` ends the process.
/// `on_fraction` gets the progress over all of `files`.
pub fn convert(
    cli: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    staging: &Path,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Run {
    let failed_to_start = || Run {
        result: Err("Could not start Filee".to_string()),
        done: Vec::new(),
    };
    let Ok(mut child) = command(cli)
        .args(args(op, files, staging))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return failed_to_start();
    };
    let Ok(job) = Job::holding(&child) else {
        // Without the job it could not be stopped for certain, so it does not run.
        let _ = child.kill();
        let _ = child.wait();
        return failed_to_start();
    };

    // Both pipes are drained on their own threads, so neither can fill up and stall Filee.
    let stdout = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut text = String::new();
            // A broken pipe leaves text that does not parse, which is reported as a failure.
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });
    let (send, lines) = mpsc::channel::<String>();
    let stderr = child.stderr.take().map(|pipe| {
        thread::spawn(move || {
            each_line(BufReader::new(pipe), |line| send.send(line).is_ok());
        })
    });

    let mut latest: HashMap<String, f64> = HashMap::new();
    let mut last_line = None;
    let mut done = Vec::new();
    let mut read = |line: String| {
        if let Some(finished) = parse_done(&line) {
            done.push(finished);
        } else if let Some((source, fraction)) = parse_progress(&line) {
            latest.insert(source, fraction);
            on_fraction(latest.values().sum::<f64>() / files.len().max(1) as f64);
        } else if !line.trim().is_empty() && !line.starts_with('{') {
            last_line = Some(line);
        }
    };
    let mut killed = false;
    while matches!(child.try_wait(), Ok(None)) {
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
    }
    // An engine that outlived Filee holds the pipes open, so it goes before they are joined.
    drop(job);
    if let Some(thread) = stderr {
        // A reader that panicked has nothing left to give.
        let _ = thread.join();
    }
    lines.try_iter().for_each(&mut read);
    let stdout = stdout.and_then(|t| t.join().ok()).unwrap_or_default();

    let result = serde_json::from_str(stdout.trim()).map_err(|_| failure(op, &stdout, last_line));
    Run { result, done }
}

fn is_merge(op: &ConvertOp) -> bool {
    matches!(op, ConvertOp::Preset { id, .. } if id == "merge-pdf")
}

/// What these files add to a command line, quotes and spaces included.
fn length(file: &Path) -> usize {
    file.as_os_str().encode_wide().count() + 3
}

/// False for a merge that cannot be said on one command line.
pub fn fits(op: &ConvertOp, files: &[PathBuf]) -> bool {
    // The folder written to and the options come on top of the files.
    let extra = 200 + files.first().map_or(0, |f| length(f));
    !is_merge(op) || files.iter().map(|f| length(f)).sum::<usize>() + extra <= LINE_LIMIT
}

/// merge-pdf is one group, saved beside the first file by name. Otherwise one per folder.
fn groups(op: &ConvertOp, files: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let parent = |file: &Path| file.parent().map(Path::to_path_buf).unwrap_or_default();
    if is_merge(op) {
        let first = files
            .iter()
            .min_by_key(|f| f.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        return first
            .map(|f| (parent(f), files.to_vec()))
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

/// Moves the finished outputs next to the files and records them, then clears the staging folder.
/// What is left after a run that was not `clean` is partial output and is deleted. After a clean
/// run it is something unexpected and stays. True when the folder is still there.
fn settle(
    staging: &Path,
    dest: &Path,
    outputs: &[&String],
    clean: bool,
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
        match move_new(&from, dest, &name) {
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

fn add(total: &mut Report, report: Report) {
    total.converted += report.converted;
    total.skipped += report.skipped;
    total.failed += report.failed;
    total.files.extend(report.files);
}

fn failed(files: &[PathBuf], error: &str) -> Report {
    Report {
        converted: 0,
        skipped: 0,
        failed: u32::try_from(files.len()).unwrap_or(u32::MAX),
        files: files
            .iter()
            .map(|file| ReportFile {
                source: file.to_string_lossy().into_owned(),
                state: "failed".to_string(),
                outputs: Vec::new(),
                error: Some(error.to_string()),
                error_key: None,
                needs_engines: Vec::new(),
            })
            .collect(),
    }
}

/// One whole conversion, group by group. Groups finished before a cancel are kept.
pub fn run_conversion(
    cli: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Outcome {
    let mut outcome = Outcome {
        report: failed(&[], ""),
        created: Vec::new(),
        leftover: None,
    };
    let total = files.len().max(1) as f64;
    let mut done = 0;
    let mut leftovers = Vec::new();
    for (dest, group) in groups(op, files) {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let staging = match create_staging(&dest) {
            Ok(staging) => staging,
            Err(error) => {
                add(&mut outcome.report, failed(&group, &error));
                done += group.len();
                continue;
            }
        };
        let share = group.len() as f64 / total;
        let before = done as f64 / total;
        let run = convert(cli, op, &group, &staging, cancelled, &mut |fraction| {
            on_fraction(before + share * fraction);
        });
        done += group.len();
        let stopped = cancelled.load(Ordering::SeqCst);
        let mut outputs: Vec<&String> = run.done.iter().flat_map(|(_, o)| o).collect();
        let (report, clean) = match run.result {
            Ok(report) => {
                let clean = !stopped && report.files.iter().all(|f| f.state == "done");
                (report, clean)
            }
            Err(error) => {
                let error = if stopped { CANCELLED } else { &error };
                let finished: HashSet<&String> = run.done.iter().map(|(s, _)| s).collect();
                let count = finished.len().min(group.len());
                let mut report = failed(&group[count..], error);
                report.converted = u32::try_from(count).unwrap_or(u32::MAX);
                (report, false)
            }
        };
        outputs.extend(
            report
                .files
                .iter()
                .filter(|f| f.state == "done")
                .flat_map(|f| &f.outputs),
        );
        if settle(&staging, &dest, &outputs, clean, &mut outcome.created) {
            leftovers.push(named(&staging));
        }
        add(&mut outcome.report, report);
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
    fn a_silent_filee_is_given_up_on() {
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
            Err("Filee did not answer".to_string())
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

    #[test]
    fn path_never_finds_the_current_or_own_folder() {
        let own = Temp::new("own");
        own.file(CLI, b"planted");
        let dirs = || {
            ["", ".", "relative"]
                .into_iter()
                .map(PathBuf::from)
                .chain([own.path().to_path_buf()])
        };
        assert_eq!(first_cli(dirs(), &[own.path().to_path_buf()]), None);
        assert_eq!(first_cli(dirs(), &[]), Some(own.path().join(CLI)));
    }

    fn to_jpg() -> ConvertOp {
        ConvertOp::To {
            format: "jpg".to_string(),
            quality: None,
        }
    }

    fn no_staging(dir: &Path) -> bool {
        fs::read_dir(dir).expect("read_dir").all(|entry| {
            let name = entry.expect("entry").file_name();
            !name.to_string_lossy().starts_with(STAGING_PREFIX)
        })
    }

    /// A stand-in CLI. The seventh argument of a `--to` run is the output folder.
    fn fake(dir: &Temp, script: &str) -> PathBuf {
        dir.file("fake.cmd", format!("@echo off\r\n{script}\r\n").as_bytes())
    }

    /// Writes `name` into the output folder and says on stderr that it is finished.
    fn done_line(name: &str) -> String {
        format!(
            "echo {name}> \"%~7\\{name}\"\r\nset \"o=%~7\"\r\n\
             echo {{\"event\":\"file\",\"source\":\"{name}\",\"state\":\"done\",\
             \"outputs\":[\"%o:\\=\\\\%\\\\{name}\"]}} 1>&2"
        )
    }

    fn two_done_then(rest: &str) -> String {
        format!(
            "{}\r\n{}\r\necho part> \"%~7\\half.jpg\"\r\n{rest}",
            done_line("one.jpg"),
            done_line("two.jpg")
        )
    }

    fn assert_two_saved(dir: &Temp, outcome: &Outcome) {
        assert_eq!(outcome.created.len(), 2);
        assert!(dir.path().join("one.jpg").is_file());
        assert!(dir.path().join("two.jpg").is_file());
        assert!(!dir.path().join("half.jpg").exists());
    }

    #[test]
    fn finished_files_survive_a_death_and_broken_json() {
        let dir = Temp::new("dies");
        let cli = fake(&dir, &two_done_then("echo {broken\r\nexit /b 1"));
        assert_two_saved(&dir, &run(&dir, &cli, &AtomicBool::new(false)));
    }

    #[test]
    fn finished_files_survive_a_cancel() {
        let dir = Temp::new("hangs");
        let cli = fake(&dir, &two_done_then("ping -n 60 127.0.0.1 >nul"));
        let cancelled = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_secs(3));
                cancelled.store(true, Ordering::SeqCst);
            });
            run(&dir, &cli, &cancelled)
        });
        assert_two_saved(&dir, &outcome);
    }

    #[test]
    fn an_engine_holding_the_pipe_does_not_hang_the_run() {
        let dir = Temp::new("orphan");
        let cli = fake(
            &dir,
            &two_done_then("start \"\" /b ping -n 60 127.0.0.1 1>&2\r\nexit /b 0"),
        );
        let start = std::time::Instant::now();
        assert_two_saved(&dir, &run(&dir, &cli, &AtomicBool::new(false)));
        assert!(start.elapsed() < Duration::from_secs(40));
    }

    #[test]
    fn only_finished_outputs_inside_the_staging_folder_move() {
        let dir = Temp::new("outside");
        let outside = dir.file("mine.txt", b"mine");
        let json = outside.to_string_lossy().replace('\\', "\\\\");
        let cli = fake(
            &dir,
            &format!(
                "echo part> \"%~7\\bad.jpg\"\r\necho {{\"converted\":0,\"skipped\":0,\
                 \"failed\":1,\"files\":[{{\"source\":\"a\",\"state\":\"done\",\"outputs\":[\"{json}\"]}},\
                 {{\"source\":\"b\",\"state\":\"failed\"}}]}}"
            ),
        );
        let outcome = run(&dir, &cli, &AtomicBool::new(false));
        assert!(outcome.created.is_empty());
        assert!(!dir.path().join("bad.jpg").exists());
        assert_eq!(fs::read(outside).expect("read"), b"mine");
    }

    #[test]
    fn something_unexpected_is_kept_and_named() {
        let dir = Temp::new("unexpected");
        let cli = fake(
            &dir,
            "echo x> \"%~7\\odd.txt\"\r\necho {\"converted\":1,\"skipped\":0,\"failed\":0,\"files\":[]}",
        );
        let source = dir.file("a.png", b"source");
        let go = AtomicBool::new(false);
        let outcome = run_conversion(&cli, &to_jpg(), &[source], &go, &mut |_| {});
        let note = outcome.leftover.expect("named");
        assert!(note.contains(STAGING_PREFIX) && note.contains("whirl-unexpected-"));
        assert!(!note.contains('\\'));
    }

    #[test]
    fn long_command_lines_split_and_a_long_merge_is_refused() {
        let files: Vec<PathBuf> = (0..200)
            .map(|i| PathBuf::from(format!(r"C:\{}\{i}.png", "x".repeat(200))))
            .collect();
        let merge = ConvertOp::Preset {
            id: "merge-pdf".to_string(),
            sort_name: true,
        };
        assert!(!fits(&merge, &files));
        assert!(fits(&merge, &files[..100]));
        assert!(fits(&to_jpg(), &files));
        let split = groups(&to_jpg(), &files);
        assert_eq!(split.len(), 2);
        assert_eq!(split.iter().map(|(_, g)| g.len()).sum::<usize>(), 200);
        for (_, group) in split {
            assert!(group.iter().map(|f| length(f)).sum::<usize>() < LINE_LIMIT);
        }
    }

    fn run(dir: &Temp, cli: &Path, cancelled: &AtomicBool) -> Outcome {
        let source = dir.file("a.png", b"source");
        let outcome = run_conversion(
            cli,
            &to_jpg(),
            std::slice::from_ref(&source),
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
        let cli = fake(
            &dir,
            &format!(
                "{}\r\necho {{\"converted\":1,\"skipped\":0,\"failed\":0,\"files\":[]}}",
                done_line("a.jpg")
            ),
        );
        let outcome = run(&dir, &cli, &AtomicBool::new(false));
        assert_eq!(outcome.report.converted, 1);
        assert_eq!(outcome.created.len(), 1);
        assert_eq!(outcome.created[0].path, dir.path().join("a (2).jpg"));
        assert_eq!(fs::read(dir.path().join("a.jpg")).expect("read"), b"older");
    }

    #[test]
    fn staging_is_gone_after_failure() {
        let dir = Temp::new("failure");
        let cli = fake(
            &dir,
            "echo part> \"%~7\\a.jpg\"\r\necho broke 1>&2\r\nexit /b 1",
        );
        let outcome = run(&dir, &cli, &AtomicBool::new(false));
        assert_eq!(outcome.report.failed, 1);
        assert_eq!(outcome.report.files[0].error.as_deref(), Some("broke "));
        assert!(!dir.path().join("a.jpg").exists());
        assert!(outcome.created.is_empty());
    }

    #[test]
    fn staging_is_gone_after_cancel() {
        let dir = Temp::new("cancel");
        let cli = fake(
            &dir,
            "echo part> \"%~7\\a.jpg\"\r\nping -n 60 127.0.0.1 >nul",
        );
        let cancelled = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_secs(2));
                cancelled.store(true, Ordering::SeqCst);
            });
            run(&dir, &cli, &cancelled)
        });
        assert_eq!(outcome.report.files[0].error.as_deref(), Some(CANCELLED));
        assert!(outcome.created.is_empty());
    }

    /// Run by the filee-contract workflow, where Filee is installed.
    #[test]
    #[ignore = "needs Filee and WHIRL_REAL_DIR holding a.png and b.png"]
    fn real_filee() {
        let dir = PathBuf::from(std::env::var_os("WHIRL_REAL_DIR").expect("WHIRL_REAL_DIR"));
        let cli = find().expect("Filee is installed");
        let files = [dir.join("a.png"), dir.join("b.png")];
        let before = files.each_ref().map(|f| fs::read(f).expect("read"));
        let taken = dir.join("a.jpg");
        fs::write(&taken, b"not mine").expect("write");
        let go = AtomicBool::new(false);
        assert!(formats(&cli, "png").expect("formats").targets.len() > 1);

        let jpg = run_conversion(&cli, &to_jpg(), &files[..1], &go, &mut |_| {});
        assert_eq!(jpg.created.len(), 1);
        assert_eq!(jpg.created[0].path, dir.join("a (2).jpg"));
        assert_eq!(fs::read(&taken).expect("read"), b"not mine");
        println!("never overwrite: a.jpg unchanged, result saved as a (2).jpg");

        let merge = ConvertOp::Preset {
            id: "merge-pdf".to_string(),
            sort_name: true,
        };
        let pdf = run_conversion(&cli, &merge, &files, &go, &mut |_| {});
        assert_eq!(pdf.report.converted, 2);
        assert_eq!(pdf.created.len(), 1);
        assert_eq!(pdf.created[0].path, dir.join("a_merged.pdf"));

        assert_eq!(files.each_ref().map(|f| fs::read(f).expect("read")), before);
        assert!(no_staging(&dir));
        assert_eq!((jpg.leftover, pdf.leftover), (None, None));
    }
}
