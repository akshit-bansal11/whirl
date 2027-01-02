//! Running `whirl-convert`, the built-in converter. It only ever writes into a new staging
//! folder; the results are then moved into place without replacing anything. Nothing here logs a
//! path.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use whirl_core::convert::{
    ConvertOp, Line, Menu, Setting, menu_args, parse_line, patterned, run_args,
};
use whirl_core::undo::{Created, fingerprint};

pub const EXE: &str = "whirl-convert";
pub const STAGING_PREFIX: &str = ".whirl-tmp-";
pub const CANCELLED: &str = "Conversion cancelled";
const MENU_LIMIT: Duration = Duration::from_secs(10);
/// Windows takes 32,767 characters on a command line; this leaves room to spare.
pub const LINE_LIMIT: usize = 30_000;
pub const STOPPED: &str = "The conversion stopped responding";
pub const MISSING: &str = "The converter is missing. Install Whirl again.";
pub const BROKEN: &str = "The converter does not work. Install Whirl again.";

/// A started program with everything it starts. Dropping it ends them all.
pub trait Tree {
    fn end(&self);
    /// Whether something in it was refused memory because of the limit.
    fn out_of_memory(&self) -> bool;
}

/// What only the system can do about the programs Whirl starts.
pub trait Processes {
    /// Takes hold of `child`, which may use `memory` bytes with all it starts.
    fn hold(&self, child: &Child, memory: u64) -> Option<Box<dyn Tree>>;
    /// Zero when it cannot be told, which gives the least limit.
    fn physical_memory(&self) -> u64;
    /// Whether the process is still there.
    fn running(&self, pid: u32) -> bool;
}

/// A finished result on its way: where it is, the folder it goes to and the name wished for.
pub type Placing = (PathBuf, PathBuf, String);

/// What only the system can do with the files of a conversion.
pub trait Files {
    /// Puts the results of one whole conversion in place, as [`Files::move_new`] does, all at
    /// once so that a system can undo them as one. None for one that stayed where it was.
    fn place(&self, results: &[Placing]) -> Vec<Option<PathBuf>> {
        results
            .iter()
            .map(|(from, to_dir, name)| self.move_new(from, to_dir, name).ok())
            .collect()
    }
    /// Moves `from` into `to_dir` as `name`, or as `name (2)` and so on. Never replaces anything.
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String>;
    /// Sends a folder to the bin, or leaves it. True when the system took it.
    fn recycle(&self, folder: &Path) -> bool;
    /// Where each staging folder is noted while it is in use, one file each.
    fn records(&self) -> Option<PathBuf>;
}

// A system handed over as a trait object is one too.
impl<T: Processes + ?Sized> Processes for &T {
    fn hold(&self, child: &Child, memory: u64) -> Option<Box<dyn Tree>> {
        (**self).hold(child, memory)
    }
    fn physical_memory(&self) -> u64 {
        (**self).physical_memory()
    }
    fn running(&self, pid: u32) -> bool {
        (**self).running(pid)
    }
}

impl<T: Files + ?Sized> Files for &T {
    fn place(&self, results: &[Placing]) -> Vec<Option<PathBuf>> {
        (**self).place(results)
    }
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
        (**self).move_new(from, to_dir, name)
    }
    fn recycle(&self, folder: &Path) -> bool {
        (**self).recycle(folder)
    }
    fn records(&self) -> Option<PathBuf> {
        (**self).records()
    }
}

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
    /// What to say instead of the usual summary.
    pub said: Option<String>,
    /// Names every staging folder that still holds something.
    pub leftover: Option<String>,
}

/// The converter beside this program, and nowhere else: a file of its name found elsewhere could
/// be anyone's.
pub fn find() -> Option<PathBuf> {
    let exe = std::env::current_exe()
        .ok()?
        .parent()?
        .join(format!("{EXE}{}", std::env::consts::EXE_SUFFIX));
    exe.is_file().then_some(exe)
}

pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    // A group of its own, so that it can be ended with everything it starts.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.stdin(Stdio::null());
    command
}

/// The wheel for files with these extensions.
pub fn menu(
    system: &impl Processes,
    exe: &Path,
    extensions: &[String],
    files: &[PathBuf],
) -> Result<Menu, String> {
    let mut ask = command(exe);
    ask.args(menu_args(extensions, files.len()));
    // For the sizes. Too many to say on one line: the wheel does without them.
    if files.iter().map(|f| length(f)).sum::<usize>() <= LINE_LIMIT - 200 {
        ask.arg("--").args(files);
    }
    let json = answer(system, ask, MENU_LIMIT)?;
    serde_json::from_str(&json).map_err(|_| BROKEN.to_string())
}

/// The options the Settings tab shows, as the converter lists them.
pub fn settings_list(system: &impl Processes, exe: &Path) -> Result<String, String> {
    let mut ask = command(exe);
    ask.arg("settings");
    answer(system, ask, MENU_LIMIT)
}

/// Every option some part of the converter reads. Starts it, so not for a UI thread.
pub fn options(system: &impl Processes, exe: &Path) -> Result<Vec<Setting>, String> {
    let json = settings_list(system, exe)?;
    serde_json::from_str(&json).map_err(|_| "The converter's options could not be read".to_owned())
}

/// Half of this PC's memory, at least 2 GB and at most 4 GB, for the converter and all it starts.
pub fn memory_limit(physical: u64) -> u64 {
    (physical / 2).clamp(2 << 30, 4 << 30)
}

/// Starts `command` inside a job. The converter does nothing until it has read its settings from
/// stdin, and `settings` is sent only once the job holds it, so nothing it starts can escape.
pub fn start<T>(
    mut command: Command,
    settings: Vec<u8>,
    hold: impl FnOnce(&Child) -> Option<T>,
) -> Option<(Child, T)> {
    let mut child = command.stdin(Stdio::piped()).spawn().ok()?;
    let Some(job) = hold(&child) else {
        // Without the job it could not be stopped for certain, so it does not run.
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    if let Some(mut pipe) = child.stdin.take() {
        // On its own thread, so a converter that does not read cannot hold up Cancel. If it does
        // not get the whole line it fails by itself.
        thread::spawn(move || {
            let _ = pipe.write_all(&settings);
        });
    }
    Some((child, job))
}

/// What `command` prints, from within a job that is ended when `limit` passes.
pub fn answer(
    system: &impl Processes,
    mut command: Command,
    limit: Duration,
) -> Result<String, String> {
    let failed = || BROKEN.to_string();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    let Some(job) = system.hold(&child, memory_limit(system.physical_memory())) else {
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

/// What the converter writes to stderr when nothing but the drawing is left to do.
const DRAWING: &str = r#"{"event":"drawing"}"#;

/// The memory reading an app's or a site's icon may take: those bytes come from strangers.
const ICON_MEMORY: u64 = 512 << 20;
/// The helper gives up on an app's or a site's icon by itself after 8 seconds.
const ICON_LIMIT: Duration = Duration::from_secs(15);

/// What `item-icon` prints for `input`: a PNG, or a sentence that says why not.
pub fn item_icon(system: &impl Processes, exe: &Path, input: Vec<u8>) -> Result<Vec<u8>, String> {
    let (out, _) = feed(
        system,
        exe,
        "item-icon",
        input,
        ICON_LIMIT,
        ICON_LIMIT,
        ICON_MEMORY,
    )
    .ok_or(BROKEN)?;
    Ok(out)
}

/// Sends `input` to `program what`, started like a conversion and held to `memory` bytes, and
/// returns what it wrote to stdout and stderr. `None` if it did not start, did not end within
/// `limit`, or did not end within `drawing` of saying that it has started to draw.
pub fn feed(
    system: &impl Processes,
    program: &Path,
    what: &str,
    input: Vec<u8>,
    limit: Duration,
    drawing: Duration,
    memory: u64,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut run = command(program);
    run.arg(what).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (mut child, job) = start(run, input, |child| system.hold(child, memory))?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (send, got) = mpsc::channel();
        if let Some(pipe) = pipe {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                // No more than is ever wanted, whatever is written.
                let _ = pipe.take(1 << 20).read_to_end(&mut bytes);
                let _ = send.send(bytes);
            });
        }
        got
    };
    let out = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let (mark, marked) = mpsc::channel();
    let (send, errors) = mpsc::channel();
    if let Some(pipe) = child.stderr.take() {
        thread::spawn(move || {
            let mut said = Vec::new();
            each_line(BufReader::new(pipe.take(1 << 20)), |line| {
                if line.trim_end() == DRAWING {
                    let _ = mark.send(Instant::now());
                } else {
                    said.extend_from_slice(line.as_bytes());
                    said.push(b'\n');
                }
                true
            });
            let _ = send.send(said);
        });
    }
    let mut end = Instant::now() + limit;
    // An error here is a program that ended, or never said it: the whole limit stands.
    if let Ok(at) = marked.recv_timeout(limit) {
        end = end.min(at + drawing);
    }
    let left = || end.saturating_duration_since(Instant::now());
    let got = out
        .recv_timeout(left())
        .and_then(|out| Ok((out, errors.recv_timeout(left())?)));
    if got.is_err() {
        job.end();
    }
    drop(job);
    let _ = child.wait();
    got.ok()
}

/// Gives `keep` each line, until it says no. Bytes that are not UTF-8 are replaced, so one odd
/// file name cannot stop the reading and leave the converter stuck on a full pipe.
pub fn each_line(mut from: impl BufRead, mut keep: impl FnMut(String) -> bool) {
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
pub struct Run {
    /// Jobs said to be done, and every output of them.
    pub done: usize,
    pub outputs: Vec<String>,
    pub error: Option<String>,
    pub note: Option<String>,
    /// The program ran to its end and reported no problem.
    pub success: bool,
}

impl Run {
    fn failed(error: &str) -> Run {
        Run {
            error: Some(error.to_string()),
            ..Run::default()
        }
    }
}

/// What one run of the converter may take, whatever it or its encoders print.
pub struct Watch {
    /// Without a single line from the converter, which sends one only while work advances. There
    /// is no limit on the whole run: a long video is not a stuck one.
    pub silent: Duration,
    pub memory: u64,
}

impl Watch {
    pub fn new(physical_memory: u64) -> Watch {
        Watch {
            silent: Duration::from_secs(10 * 60),
            memory: memory_limit(physical_memory),
        }
    }
}

/// Since when nothing has come from the converter, not counting time the PC slept.
pub struct Stall {
    seen: Instant,
    looked: Instant,
}

impl Stall {
    pub fn new(now: Instant) -> Stall {
        Stall {
            seen: now,
            looked: now,
        }
    }

    pub fn event(&mut self, now: Instant) {
        self.seen = now;
    }

    /// Asked many times a second, so a long gap since the last time is the PC having slept.
    pub fn over(&mut self, now: Instant, limit: Duration) -> bool {
        let gap = now.saturating_duration_since(self.looked);
        if gap > Duration::from_secs(60) {
            // A line may have come since the PC woke, so never later than now.
            self.seen = (self.seen + gap).min(now);
        }
        self.looked = now;
        now.saturating_duration_since(self.seen) > limit
    }
}

/// The command line of one run.
pub fn program(exe: &Path, args: &[OsString]) -> Command {
    let mut program = command(exe);
    program
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    program
}

/// One run into `staging`. Setting `cancelled` ends the process. `on_fraction` gets the progress
/// over all `jobs`.
pub fn convert(
    system: &impl Processes,
    program: Command,
    settings: &[u8],
    jobs: usize,
    watch: &Watch,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Run {
    let hold = |child: &Child| system.hold(child, watch.memory);
    let Some((mut child, job)) = start(program, settings.to_vec(), hold) else {
        return Run::failed(BROKEN);
    };

    // The pipe is drained on its own thread, so it cannot fill up and stall the converter.
    let (send, lines) = mpsc::channel::<String>();
    if let Some(pipe) = child.stderr.take() {
        // Never joined: nothing may make Cancel or Quit wait for a pipe.
        thread::spawn(move || {
            each_line(BufReader::new(pipe), |line| send.send(line).is_ok());
        });
    }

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
        // A sign of life, or anything else. It could quote a path, so it is not kept.
        None => {}
    };
    let mut ended = None;
    let mut killed = false;
    let mut stall = Stall::new(Instant::now());
    let status = loop {
        match child.try_wait() {
            Ok(None) => {}
            status => break status.ok().flatten(),
        }
        let stalled = stall.over(Instant::now(), watch.silent);
        if !killed {
            ended = stalled.then_some(STOPPED);
            if ended.is_some() || cancelled.load(Ordering::SeqCst) {
                job.end();
                killed = true;
            }
        }
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(50)) {
            stall.event(Instant::now());
            read(line);
        } else {
            // Also reached at once when stderr is closed, so this never spins.
            thread::sleep(Duration::from_millis(10));
        }
    };
    run_out(&lines, &mut read);
    let success = status.is_some_and(|s| s.success());
    let full = !success && !cancelled.load(Ordering::SeqCst) && job.out_of_memory();
    // An encoder that outlived the converter holds the pipe open, so the job goes first.
    drop(job);
    run_out(&lines, &mut read);
    run.success = success && ended.is_none();
    if full {
        run.error = Some(format!(
            "This needs more memory than Whirl may use ({} GB). Try a smaller file or size",
            watch.memory >> 30
        ));
    } else if let Some(why) = ended {
        run.error = Some(why.to_string());
    }
    run
}

/// Reads what is still on its way, for a moment at most.
fn run_out(lines: &mpsc::Receiver<String>, read: &mut impl FnMut(String)) {
    let end = Instant::now() + Duration::from_millis(500);
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(100)) {
        read(line);
        if Instant::now() > end {
            break;
        }
    }
}

/// What these files add to a command line, quotes and spaces included.
pub fn length(file: &Path) -> usize {
    #[cfg(windows)]
    let length = std::os::windows::ffi::OsStrExt::encode_wide(file.as_os_str()).count();
    #[cfg(not(windows))]
    let length = file.as_os_str().len();
    length + 3
}

/// False for a joined run that cannot be said on one command line.
pub fn fits(op: &ConvertOp, files: &[PathBuf]) -> bool {
    // The folder written to and the options come on top of the files.
    let extra = 200 + files.first().map_or(0, |f| length(f));
    !op.join || files.iter().map(|f| length(f)).sum::<usize>() + extra <= LINE_LIMIT
}

/// A joined run is one group, its files in the order of their names, saved beside the first of
/// them. Otherwise one group per folder. A chosen output folder takes them all.
pub fn groups(
    op: &ConvertOp,
    files: &[PathBuf],
    into: Option<&Path>,
) -> Vec<(PathBuf, Vec<PathBuf>)> {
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

/// A path as a record holds it: in the system's own units, so that any name comes back.
#[cfg(windows)]
fn record_bytes(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn recorded_path(bytes: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    PathBuf::from(OsString::from_wide(&wide))
}

#[cfg(unix)]
use std::os::unix::ffi as os_ffi;
// The website's wheel builds this crate for wasm.
#[cfg(target_os = "wasi")]
use std::os::wasi::ffi as os_ffi;

#[cfg(not(windows))]
fn record_bytes(path: &Path) -> Vec<u8> {
    os_ffi::OsStrExt::as_bytes(path.as_os_str()).to_vec()
}

#[cfg(not(windows))]
fn recorded_path(bytes: &[u8]) -> PathBuf {
    let name: OsString = os_ffi::OsStringExt::from_vec(bytes.to_vec());
    PathBuf::from(name)
}

/// A real folder: not a file, and not a link to somewhere else.
fn real_folder(found: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        found.is_dir() && found.file_attributes() & REPARSE_POINT == 0
    }
    #[cfg(not(windows))]
    found.is_dir()
}

/// A new staging folder in `dest`, and the record of it, which is written first.
pub fn create_staging(system: &impl Files, dest: &Path) -> Result<(PathBuf, PathBuf), String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("{}-{n}", std::process::id());
    let staging = dest.join(format!("{STAGING_PREFIX}{name}"));
    let failed = |_| "Can't write next to the files".to_string();
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos());
    let records = system.records().ok_or("Can't write Whirl's data folder")?;
    let record = records.join(format!("{name}-{time}"));
    let bytes = record_bytes(&staging);
    fs::create_dir_all(&records)
        .and_then(|()| fs::write(&record, bytes))
        .map_err(|_| "Can't write Whirl's data folder".to_string())?;
    // `create_dir` fails on an existing folder, so the folder is always this run's own.
    if let Err(error) = fs::create_dir(&staging) {
        let _ = fs::remove_file(&record);
        return Err(failed(error));
    }
    Ok((staging, record))
}

/// The process id in a name of the exact form `.whirl-tmp-<pid>-<n>`.
pub fn owner(name: &str) -> Option<u32> {
    let (pid, n) = name.strip_prefix(STAGING_PREFIX)?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(pid) && digits(n)).then(|| pid.parse().ok())?
}

/// Recycles the recorded staging folders of runs that never cleaned up, and says how many.
/// Only a real folder of the exact name, whose Whirl no longer runs, is touched.
pub fn sweep(system: &(impl Processes + Files), records: &Path) -> usize {
    let mut recycled = 0;
    for entry in fs::read_dir(records).into_iter().flatten().flatten() {
        let record = entry.path();
        let Ok(bytes) = fs::read(&record) else {
            continue;
        };
        let folder = recorded_path(&bytes);
        let pid = folder
            .file_name()
            .and_then(|name| owner(&name.to_string_lossy()))
            .filter(|_| folder.is_absolute());
        let forget = match (pid, fs::symlink_metadata(&folder)) {
            (None, _) => true,
            (Some(pid), _) if system.running(pid) => false,
            (Some(_), Ok(found)) if real_folder(&found) => {
                let gone = system.recycle(&folder) && !folder.exists();
                recycled += usize::from(gone);
                gone
            }
            // A link or a file: not ours to touch.
            (Some(_), Ok(_)) => true,
            // Gone, unless its whole place is away for now, as on a drive that is unplugged.
            (Some(_), Err(_)) => folder.parent().is_some_and(Path::is_dir),
        };
        if forget {
            let _ = fs::remove_file(&record);
        }
    }
    recycled
}

/// At the start of Whirl, off the main thread.
pub fn sweep_leftovers(system: impl Processes + Files + Send + 'static) {
    thread::spawn(move || {
        if let Some(records) = system.records() {
            let recycled = sweep(&system, &records);
            if recycled > 0 {
                // The log has said this name since before the move.
                tracing::info!(target: "whirl_lib::converter", "leftovers recycled={recycled}");
            }
        }
    });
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

/// A staging folder after its run, with what may be moved out of it.
struct Staged {
    staging: PathBuf,
    record: PathBuf,
    dest: PathBuf,
    ready: Vec<PathBuf>,
    clean: bool,
}

/// The finished outputs in `staging`. None when the folder cannot be read.
fn ready_in(staging: &Path, outputs: &[String]) -> Option<Vec<PathBuf>> {
    let root = fs::canonicalize(staging).ok()?;
    // Only what really lies inside the staging folder, however the path was written.
    let wanted: HashSet<PathBuf> = outputs
        .iter()
        .filter_map(|output| fs::canonicalize(output).ok())
        .filter(|path| *path != root && path.starts_with(&root))
        .collect();
    let mut ready = Vec::new();
    finished(&root, &wanted, &mut ready);
    Some(ready)
}

/// Puts the finished outputs of every run into place and records them, then clears the staging
/// folders. What is left after a run that was not `clean` is partial output and is deleted. After
/// a clean run it is something unexpected and stays. Names each folder that is still there.
fn settle(
    system: &impl Files,
    runs: Vec<Staged>,
    pattern: &str,
    created: &mut Vec<Created>,
) -> Vec<String> {
    let placing: Vec<Placing> = runs
        .iter()
        .flat_map(|run| {
            run.ready.iter().map(|from| {
                let name = from.file_name().unwrap_or_default().to_string_lossy();
                (from.clone(), run.dest.clone(), patterned(&name, pattern))
            })
        })
        .collect();
    let mut placed = system.place(&placing).into_iter();
    let mut leftovers = Vec::new();
    for run in runs {
        let mut stuck = false;
        let mut moved = Vec::new();
        for from in &run.ready {
            match placed.next().flatten() {
                Some(path) => moved.push((from.as_path(), path)),
                None => stuck = true,
            }
        }
        // Before the fingerprints, which have to be of what stays.
        relink(&moved);
        for (_, path) in moved {
            // Without a fingerprint undo leaves the file alone.
            if let Ok(print) = fingerprint(&path) {
                created.push(Created { path, print });
            }
        }
        // A failed removal is found by the `exists` check.
        if !stuck {
            let _ = if run.clean {
                fs::remove_dir(&run.staging)
            } else {
                fs::remove_dir_all(&run.staging)
            };
        }
        let left = run.staging.exists();
        // What the person is told about is theirs to look at, so no later start touches it.
        if !left || run.clean || stuck {
            let _ = fs::remove_file(&run.record);
        }
        if left {
            leftovers.push(named(&run.staging));
        }
    }
    leftovers
}

/// An OBJ names the file of its materials. Where that one was put under another name than it was
/// made with, the line says the new one. `moved` is each result as it was made and where it is now.
fn relink(moved: &[(&Path, PathBuf)]) {
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    for (_, obj) in moved {
        if obj.extension().is_none_or(|e| e != "obj") {
            continue;
        }
        let Ok(text) = fs::read_to_string(obj) else {
            continue;
        };
        let Some((first, rest)) = text.split_once('\n') else {
            continue;
        };
        let Some(old) = first.strip_prefix("mtllib ") else {
            continue;
        };
        if let Some((_, library)) = moved.iter().find(|(from, _)| name(from) == old)
            && name(library) != old
        {
            // A failure leaves the line as it was.
            let _ = fs::write(obj, format!("mtllib {}\n{rest}", name(library)));
        }
    }
}

/// Moves `from` to `to` without replacing anything, on a file system that cannot refuse that in
/// one step. A file gets a second name and loses the first. A folder cannot have two, so one is made
/// at `to`, which fails when the name is taken, and what it holds is moved into it. After an error
/// part way nothing is lost: what has not moved is still in `from`.
#[cfg(unix)]
pub fn move_unflagged(from: &Path, to: &Path) -> std::io::Result<()> {
    if !fs::symlink_metadata(from)?.is_dir() {
        fs::hard_link(from, to)?;
        return fs::remove_file(from);
    }
    fs::create_dir(to)?;
    let rest = || -> std::io::Result<()> {
        for entry in fs::read_dir(from)?.collect::<std::io::Result<Vec<_>>>()? {
            move_unflagged(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::remove_dir(from)
    };
    // Never "the name is taken" from here on: the caller would go on with another name.
    rest().map_err(std::io::Error::other)
}

/// A leftover folder as the note names it: its own name and the one above, never the path.
pub(crate) fn named(staging: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    format!("{} in {}", name(Some(staging)), name(staging.parent()))
}

/// One whole conversion, group by group. Groups finished before a cancel are kept. `values` is
/// what is stored under `convert` in config.json.
pub fn run_conversion(
    system: &(impl Processes + Files),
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
    // One line, so the converter knows it has all of them.
    let mut settings = serde_json::to_vec(values).unwrap_or_default();
    settings.push(b'\n');
    let watch = Watch::new(system.physical_memory());
    let total = files.len().max(1) as f64;
    let mut done = 0;
    let mut leftovers = Vec::new();
    let mut runs = Vec::new();
    for (dest, group) in groups(op, files, folder) {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let (staging, record) = match create_staging(system, &dest) {
            Ok(made) => made,
            Err(error) => {
                outcome.failed += jobs(&group);
                outcome.error.get_or_insert(error);
                done += group.len();
                continue;
            }
        };
        let share = group.len() as f64 / total;
        let before = done as f64 / total;
        let args = run_args(op, &group, &staging);
        let count = jobs(&group);
        let program = program(exe, &args);
        let run = convert(
            system,
            program,
            &settings,
            count,
            &watch,
            cancelled,
            &mut |f| on_fraction(before + share * f),
        );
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
        match ready_in(&staging, &run.outputs) {
            Some(ready) => runs.push(Staged {
                staging,
                record,
                dest,
                ready,
                clean,
            }),
            None if staging.exists() => leftovers.push(named(&staging)),
            None => {}
        }
    }
    leftovers.extend(settle(system, runs, pattern, &mut outcome.created));
    if !leftovers.is_empty() {
        outcome.leftover = Some(format!("Some files are still in {}", leftovers.join(", ")));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_folder_moves_without_the_flag_and_replaces_nothing() {
        let root = std::env::temp_dir().join(format!("whirl-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (from, to) = (root.join("from"), root.join("to"));
        fs::create_dir_all(from.join("inner")).expect("folder");
        fs::write(from.join("inner").join("a"), "a").expect("file");
        fs::create_dir(&to).expect("folder");
        let taken = move_unflagged(&from, &to).expect_err("the name is taken");
        assert_eq!(taken.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(from.join("inner").join("a").is_file());
        let free = root.join("free");
        move_unflagged(&from, &free).expect("moved");
        assert!(!from.exists());
        let moved = fs::read_to_string(free.join("inner").join("a"));
        assert_eq!(moved.expect("there"), "a");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_obj_names_its_materials_by_their_final_name() {
        let root = std::env::temp_dir().join(format!("whirl-obj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("folder");
        let (obj, mtl) = (root.join("a (2).obj"), root.join("a (2).mtl"));
        fs::write(&obj, "mtllib a.mtl\nv 0 0 0\n").expect("file");
        let made = root.join("made");
        let (first, second) = (made.join("a.obj"), made.join("a.mtl"));
        relink(&[(&first, obj.clone()), (&second, mtl)]);
        let text = fs::read_to_string(&obj).expect("there");
        assert_eq!(text, "mtllib a (2).mtl\nv 0 0 0\n");
        let _ = fs::remove_dir_all(root);
    }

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
    fn only_a_stall_ends_a_run_and_sleep_is_not_one() {
        let limit = Watch::new(0).silent;
        assert_eq!(limit, Duration::from_secs(10 * 60));
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        // 7 hours asleep: nothing was looked at, then the next look comes.
        let mut stall = Stall::new(start);
        assert!(!stall.over(at(1), limit));
        assert!(!stall.over(at(7 * 3600), limit));
        // 8 hours of work that advances.
        let mut stall = Stall::new(start);
        for second in 1..=8 * 3600 {
            if second % 30 == 0 {
                stall.event(at(second));
            }
            assert!(!stall.over(at(second), limit), "{second}");
        }
        // Stuck: 10 minutes pass with nothing new.
        let mut stall = Stall::new(start);
        for second in 1..=600 {
            assert!(!stall.over(at(second), limit), "{second}");
        }
        assert!(stall.over(at(601), limit));
        // A line read right after waking does not buy the hours slept.
        let mut stall = Stall::new(start);
        stall.event(at(7 * 3600));
        assert!(!stall.over(at(7 * 3600), limit));
        for second in 1..=600 {
            assert!(!stall.over(at(7 * 3600 + second), limit), "{second}");
        }
        assert!(stall.over(at(7 * 3600 + 601), limit));
    }

    /// A system without the parts only a real one has: nothing is held, and nothing is binned.
    #[cfg(unix)]
    struct Fake(PathBuf);

    #[cfg(unix)]
    impl Tree for Fake {
        fn end(&self) {}
        fn out_of_memory(&self) -> bool {
            false
        }
    }

    #[cfg(unix)]
    impl Processes for Fake {
        fn hold(&self, _: &Child, _: u64) -> Option<Box<dyn Tree>> {
            Some(Box::new(Fake(PathBuf::new())))
        }
        fn physical_memory(&self) -> u64 {
            0
        }
        fn running(&self, _: u32) -> bool {
            false
        }
    }

    #[cfg(unix)]
    impl Files for Fake {
        fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
            let target = to_dir.join(name);
            fs::rename(from, &target).map_err(|e| e.to_string())?;
            Ok(target)
        }
        fn recycle(&self, folder: &Path) -> bool {
            fs::remove_dir_all(folder).is_ok()
        }
        fn records(&self) -> Option<PathBuf> {
            Some(self.0.join("records"))
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_conversion_lands_beside_its_file_and_leftovers_are_swept() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("whirl-app-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let exe = dir.join("fake.sh");
        // The fifth argument of a run is the output folder.
        let script = "#!/bin/sh\nread settings\necho new > \"$5/a.jpg\"\n\
            echo \"{\\\"event\\\":\\\"file\\\",\\\"source\\\":\\\"a\\\",\\\"state\\\":\\\"done\\\",\
            \\\"outputs\\\":[\\\"$5/a.jpg\\\"]}\" 1>&2\n";
        fs::write(&exe, script).expect("script");
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).expect("mode");
        let source = dir.join("a.png");
        fs::write(&source, b"source").expect("source");
        let system = Fake(dir.clone());
        let op = ConvertOp {
            to: "jpg".to_string(),
            ..ConvertOp::default()
        };
        let go = AtomicBool::new(false);
        let outcome = run_conversion(
            &system,
            &exe,
            &op,
            std::slice::from_ref(&source),
            &Map::new(),
            &go,
            &mut |_| {},
        );
        assert_eq!((outcome.failed, outcome.created.len()), (0, 1));
        assert_eq!(outcome.leftover, None);
        assert_eq!(fs::read(&source).expect("read"), b"source");
        assert!(dir.join("a.jpg").is_file());

        // What a run that never cleaned up left is taken at the next start.
        let (staging, _) = create_staging(&system, &dir).expect("staging");
        assert_eq!(sweep(&system, &dir.join("records")), 1);
        assert!(!staging.exists());
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
