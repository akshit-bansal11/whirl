//! Running `whirl-convert.exe`, the built-in converter. It only ever writes into a new staging
//! folder; the results are then moved into place without replacing anything. Nothing here logs a
//! path.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use whirl_core::convert::{ConvertOp, Line, Menu, menu_args, parse_line, patterned, run_args};
use whirl_core::undo::{Created, fingerprint};
use win::ComGuard;
use windows::Win32::Foundation::{
    CloseHandle, E_ABORT, ERROR_INVALID_PARAMETER, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::IO::{CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectAssociateCompletionPortInformation,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::SystemServices::JOB_OBJECT_MSG_JOB_MEMORY_LIMIT;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, PCWSTR, Ref, implement};

use crate::shell::move_new;

const EXE: &str = "whirl-convert.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STAGING_PREFIX: &str = ".whirl-tmp-";
const CANCELLED: &str = "Conversion cancelled";
const MENU_LIMIT: Duration = Duration::from_secs(10);
/// Windows takes 32,767 characters on a command line; this leaves room to spare.
const LINE_LIMIT: usize = 30_000;
const STOPPED: &str = "The conversion stopped responding";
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
    /// What to say instead of the usual summary.
    pub said: Option<String>,
    /// Names every staging folder that still holds something.
    pub leftover: Option<String>,
}

/// The converter beside this program, and nowhere else: a file of its name found elsewhere could
/// be anyone's.
pub fn find() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.parent()?.join(EXE);
    exe.is_file().then_some(exe)
}

pub(crate) fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

/// The wheel for files with these extensions.
pub fn menu(exe: &Path, extensions: &[String], files: &[PathBuf]) -> Result<Menu, String> {
    let mut ask = command(exe);
    ask.args(menu_args(extensions, files.len()));
    // For the sizes. Too many to say on one line: the wheel does without them.
    if files.iter().map(|f| length(f)).sum::<usize>() <= LINE_LIMIT - 200 {
        ask.arg("--").args(files);
    }
    let json = answer(ask, MENU_LIMIT)?;
    serde_json::from_str(&json).map_err(|_| BROKEN.to_string())
}

/// The options the Settings tab shows, as the converter lists them.
pub fn settings_list(exe: &Path) -> Result<String, String> {
    let mut ask = command(exe);
    ask.arg("settings");
    answer(ask, MENU_LIMIT)
}

/// Half of this PC's memory, at least 2 GB and at most 4 GB, for the converter and all it starts.
pub(crate) fn memory_limit(physical: u64) -> u64 {
    (physical / 2).clamp(2 << 30, 4 << 30)
}

pub(crate) fn physical_memory() -> u64 {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure says its own size. A failure leaves zero, which gives the least limit.
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status.ullTotalPhys
}

/// A job that holds the converter and every encoder it starts. Closing it ends them all.
pub(crate) struct Job {
    handle: HANDLE,
    /// Where Windows says that the memory limit was hit.
    port: HANDLE,
}

impl Job {
    pub(crate) fn holding(child: &Child, memory: u64) -> windows::core::Result<Self> {
        // SAFETY: a port of its own, tied to no file.
        let port = unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, None, 0, 1) }?;
        // SAFETY: no attributes and no name; both handles are owned by `Job` from here on.
        let handle = match unsafe { CreateJobObjectW(None, PCWSTR::null()) } {
            Ok(handle) => handle,
            Err(error) => {
                // SAFETY: the port is ours and nothing else holds it.
                let _ = unsafe { CloseHandle(port) };
                return Err(error);
            }
        };
        let job = Self { handle, port };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
        limits.JobMemoryLimit = usize::try_from(memory).unwrap_or(usize::MAX);
        let messages = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: std::ptr::null_mut(),
            CompletionPort: port,
        };
        // SAFETY: each structure is the one its class takes, with its size. The process handle
        // is open for as long as `child` is.
        unsafe {
            SetInformationJobObject(
                job.handle,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            SetInformationJobObject(
                job.handle,
                JobObjectAssociateCompletionPortInformation,
                (&raw const messages).cast(),
                size_of_val(&messages) as u32,
            )?;
            AssignProcessToJobObject(job.handle, HANDLE(child.as_raw_handle()))?;
        }
        Ok(job)
    }

    pub(crate) fn end(&self) {
        // SAFETY: the handle is open. A failure is followed by the close, which also ends it.
        let _ = unsafe { TerminateJobObject(self.handle, 1) };
    }

    /// Whether something in the job was refused memory because of the limit.
    fn out_of_memory(&self) -> bool {
        let (mut message, mut key) = (0u32, 0usize);
        let mut detail: *mut OVERLAPPED = std::ptr::null_mut();
        // SAFETY: the port is open and the three places are ours. It gives up after a moment.
        while unsafe {
            GetQueuedCompletionStatus(self.port, &mut message, &mut key, &mut detail, 100)
        }
        .is_ok()
        {
            if message == JOB_OBJECT_MSG_JOB_MEMORY_LIMIT {
                return true;
            }
        }
        false
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: both handles are ours and closed only here.
        unsafe {
            let _ = CloseHandle(self.handle);
            let _ = CloseHandle(self.port);
        }
    }
}

/// Starts `command` inside a job. The converter does nothing until it has read its settings from
/// stdin, and `settings` is sent only once the job holds it, so nothing it starts can escape.
pub(crate) fn start(
    mut command: Command,
    settings: Vec<u8>,
    hold: impl FnOnce(&Child) -> windows::core::Result<Job>,
) -> Option<(Child, Job)> {
    let mut child = command.stdin(Stdio::piped()).spawn().ok()?;
    let Ok(job) = hold(&child) else {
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
pub(crate) fn answer(mut command: Command, limit: Duration) -> Result<String, String> {
    let failed = || BROKEN.to_string();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    let Ok(job) = Job::holding(&child, memory_limit(physical_memory())) else {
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
pub(crate) fn item_icon(exe: &Path, input: Vec<u8>) -> Result<Vec<u8>, String> {
    let (out, _) = feed(exe, "item-icon", input, ICON_LIMIT, ICON_LIMIT).ok_or(BROKEN)?;
    Ok(out)
}

/// Sends `input` to `program what`, started and limited like a conversion, and returns what it
/// wrote to stdout and stderr. `None` if it did not start, did not end within `limit`, or did not
/// end within `drawing` of saying that it has started to draw.
pub(crate) fn feed(
    program: &Path,
    what: &str,
    input: Vec<u8>,
    limit: Duration,
    drawing: Duration,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut run = command(program);
    run.arg(what).stdout(Stdio::piped()).stderr(Stdio::piped());
    let memory = if what == "item-icon" {
        ICON_MEMORY
    } else {
        memory_limit(physical_memory())
    };
    let (mut child, job) = start(run, input, |child| Job::holding(child, memory))?;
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
pub(crate) fn each_line(mut from: impl BufRead, mut keep: impl FnMut(String) -> bool) {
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

/// What one run of the converter may take, whatever it or its encoders print.
struct Watch {
    /// Without a single line from the converter, which sends one only while work advances. There
    /// is no limit on the whole run: a long video is not a stuck one.
    silent: Duration,
    memory: u64,
}

impl Watch {
    fn new() -> Watch {
        Watch {
            silent: Duration::from_secs(10 * 60),
            memory: memory_limit(physical_memory()),
        }
    }
}

/// Since when nothing has come from the converter, not counting time the PC slept.
pub(crate) struct Stall {
    seen: Instant,
    looked: Instant,
}

impl Stall {
    pub(crate) fn new(now: Instant) -> Stall {
        Stall {
            seen: now,
            looked: now,
        }
    }

    pub(crate) fn event(&mut self, now: Instant) {
        self.seen = now;
    }

    /// Asked many times a second, so a long gap since the last time is the PC having slept.
    pub(crate) fn over(&mut self, now: Instant, limit: Duration) -> bool {
        let gap = now.saturating_duration_since(self.looked);
        if gap > Duration::from_secs(60) {
            // A line may have come since the PC woke, so never later than now.
            self.seen = (self.seen + gap).min(now);
        }
        self.looked = now;
        now.saturating_duration_since(self.seen) > limit
    }
}

/// One run into `staging`. Setting `cancelled` ends the process. `on_fraction` gets the progress
/// over all `jobs`.
fn convert(
    exe: &Path,
    args: &[OsString],
    settings: &[u8],
    jobs: usize,
    watch: &Watch,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Run {
    let mut program = command(exe);
    program
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let hold = |child: &Child| Job::holding(child, watch.memory);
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

/// Where each staging folder is noted while it is in use, one file each.
#[cfg(not(test))]
fn records() -> Option<PathBuf> {
    crate::data_dir().map(|dir| dir.join("staging"))
}

/// Tests keep theirs away from the person's own.
#[cfg(test)]
fn records() -> Option<PathBuf> {
    Some(std::env::var_os("WHIRL_TEST_RECORDS").map_or_else(
        || std::env::temp_dir().join(format!("whirl-records-{}", std::process::id())),
        PathBuf::from,
    ))
}

/// A new staging folder in `dest`, and the record of it, which is written first.
pub(crate) fn create_staging(dest: &Path) -> Result<(PathBuf, PathBuf), String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("{}-{n}", std::process::id());
    let staging = dest.join(format!("{STAGING_PREFIX}{name}"));
    let failed = |_| "Can't write next to the files".to_string();
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos());
    let records = records().ok_or("Can't write Whirl's data folder")?;
    let record = records.join(format!("{name}-{time}"));
    let bytes: Vec<u8> = staging
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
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
fn owner(name: &str) -> Option<u32> {
    let (pid, n) = name.strip_prefix(STAGING_PREFIX)?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(pid) && digits(n)).then(|| pid.parse().ok())?
}

fn running(pid: u32) -> bool {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: no inherited handle; it is closed below.
    match unsafe { OpenProcess(access, false, pid) } {
        Ok(process) => {
            // SAFETY: the handle is open.
            let ended = unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0;
            // SAFETY: the handle is ours and closed only here.
            let _ = unsafe { CloseHandle(process) };
            !ended
        }
        // No such process. Any other refusal means there is one.
        Err(error) => error.code() != ERROR_INVALID_PARAMETER.to_hresult(),
    }
}

/// Lets an item go only when Windows says it goes to the Recycle Bin.
#[implement(IFileOperationProgressSink)]
struct RecycleOnly;

impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Sends a folder to the Recycle Bin, or leaves it. It is never deleted for good.
pub(crate) fn recycle(folder: &Path) -> windows::core::Result<()> {
    let _com = ComGuard::new().map_err(|_| windows::core::Error::from(E_ABORT))?;
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: COM is initialised for this thread by the guard, which outlives every interface,
    // and `name` is NUL-terminated and outlives the calls.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let flags = FOF_ALLOWUNDO | FOF_NO_UI | FOF_NO_CONNECTED_ELEMENTS | FOFX_RECYCLEONDELETE;
        operation.SetOperationFlags(flags)?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let sink: IFileOperationProgressSink = RecycleOnly.into();
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    }
}

/// Recycles the recorded staging folders of runs that never cleaned up, and says how many.
/// Only a real folder of the exact name, whose Whirl no longer runs, is touched.
fn sweep(records: &Path) -> usize {
    const REPARSE_POINT: u32 = 0x400;
    let mut recycled = 0;
    for entry in fs::read_dir(records).into_iter().flatten().flatten() {
        let record = entry.path();
        let Ok(bytes) = fs::read(&record) else {
            continue;
        };
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        let folder = PathBuf::from(OsString::from_wide(&wide));
        let pid = folder
            .file_name()
            .and_then(|name| owner(&name.to_string_lossy()))
            .filter(|_| folder.is_absolute());
        let forget = match (pid, fs::symlink_metadata(&folder)) {
            (None, _) => true,
            (Some(pid), _) if running(pid) => false,
            (Some(_), Ok(found))
                if found.is_dir() && found.file_attributes() & REPARSE_POINT == 0 =>
            {
                let gone = recycle(&folder).is_ok() && !folder.exists();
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
pub fn sweep_leftovers() {
    thread::spawn(|| {
        if let Some(records) = records() {
            let recycled = sweep(&records);
            if recycled > 0 {
                tracing::info!("leftovers recycled={recycled}");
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

/// Moves the finished outputs into place and records them, then clears the staging folder.
/// What is left after a run that was not `clean` is partial output and is deleted. After a clean
/// run it is something unexpected and stays. True when the folder is still there.
fn settle(
    staging: &Path,
    record: &Path,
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
    let left = staging.exists();
    // What the person is told about is theirs to look at, so no later start touches it.
    if !left || clean || stuck {
        let _ = fs::remove_file(record);
    }
    left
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
    // One line, so the converter knows it has all of them.
    let mut settings = serde_json::to_vec(values).unwrap_or_default();
    settings.push(b'\n');
    let watch = Watch::new();
    let total = files.len().max(1) as f64;
    let mut done = 0;
    let mut leftovers = Vec::new();
    for (dest, group) in groups(op, files, folder) {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let (staging, record) = match create_staging(&dest) {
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
        let run = convert(exe, &args, &settings, count, &watch, cancelled, &mut |f| {
            on_fraction(before + share * f);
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
            &record,
            &dest,
            &outputs,
            clean,
            pattern,
            &mut outcome.created,
        ) {
            leftovers.push(named(&staging));
        }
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
    pub(crate) fn fake(dir: &Temp, script: &str) -> PathBuf {
        // Like the converter, it waits for its settings before it does anything.
        let script = format!("@echo off\r\nset /p settings=\r\n{script}\r\n");
        dir.file("fake.cmd", script.as_bytes())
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
    fn the_drawing_is_timed_from_when_the_fonts_are_read() {
        let dir = Temp::new("feed-times");
        // A script in place of the converter; a ping waits one second less than its count.
        let script = |name: &str, lines: &str| {
            dir.file(name, format!("@echo off\r\n{lines}\r\n").as_bytes())
        };
        let wait = |seconds: u32| format!("ping -n {} 127.0.0.1 >nul", seconds + 1);
        let said = r#"echo {"event":"drawing"}>&2"#;
        let run = |program: &Path, limit: u64, drawing: u64| {
            let (limit, drawing) = (Duration::from_secs(limit), Duration::from_secs(drawing));
            feed(program, "icon", Vec::new(), limit, drawing)
        };
        // Fonts slower than the drawing may take.
        let fonts = script("fonts.cmd", &format!("{}\r\n{said}\r\necho done", wait(4)));
        let (out, errors) = run(&fonts, 20, 2).expect("in time");
        assert_eq!(out.trim_ascii(), b"done");
        assert!(errors.trim_ascii().is_empty());
        let drawing = script("drawing.cmd", &format!("{said}\r\n{}", wait(8)));
        assert!(run(&drawing, 20, 2).is_none());
        let silent = script("silent.cmd", &wait(8));
        assert!(run(&silent, 2, 20).is_none());
    }

    #[test]
    fn nothing_runs_until_the_job_holds_the_converter() {
        let dir = Temp::new("held");
        let marker = dir.path().join("ran");
        let exe = fake(&dir, &format!("echo x> \"{}\"", marker.display()));
        let mut program = command(&exe);
        program.stdout(Stdio::null()).stderr(Stdio::null());
        let started = start(program, b"{}\n".to_vec(), |_| {
            thread::sleep(Duration::from_secs(2));
            assert!(!marker.exists(), "ran before the job held it");
            // The job cannot be had: the converter must end without having done anything.
            Err(E_ABORT.into())
        });
        assert!(started.is_none());
        thread::sleep(Duration::from_secs(1));
        assert!(!marker.exists());
    }

    #[test]
    fn the_settings_go_through_the_pipe() {
        let dir = Temp::new("piped");
        let said = dir.path().join("said");
        let exe = fake(
            &dir,
            &format!(
                "echo %settings%> \"{}\"\r\n{}",
                said.display(),
                done_line("a.jpg")
            ),
        );
        let source = dir.file("a.png", b"source");
        let mut values = Map::new();
        values.insert("jpg.metadata".into(), "remove".into());
        let outcome = plain(&exe, &[source], &values);
        assert_eq!(outcome.failed, 0);
        let said = fs::read_to_string(said).expect("read");
        assert_eq!(said.trim(), r#"{"jpg.metadata":"remove"}"#);
    }

    fn watched(exe: &Path, silent: u64, memory: u64) -> Run {
        let watch = Watch {
            silent: Duration::from_secs(silent),
            memory,
        };
        let args: Vec<OsString> = Vec::new();
        let started = Instant::now();
        let go = AtomicBool::new(false);
        let run = convert(exe, &args, b"{}\n", 1, &watch, &go, &mut |_| {});
        assert!(started.elapsed() < Duration::from_secs(40));
        run
    }

    #[test]
    fn a_silent_run_is_ended() {
        let dir = Temp::new("watched");
        let exe = fake(&dir, "ping -n 60 127.0.0.1 >nul");
        let run = watched(&exe, 3, 2 << 30);
        assert_eq!(run.error.as_deref(), Some(STOPPED));
        assert!(!run.success);
    }

    #[test]
    fn only_a_stall_ends_a_run_and_sleep_is_not_one() {
        let limit = Watch::new().silent;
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

    #[test]
    fn the_memory_limit_is_kept_and_said() {
        assert_eq!(memory_limit(0), 2 << 30);
        assert_eq!(memory_limit(6 << 30), 3 << 30);
        assert_eq!(memory_limit(64 << 30), 4 << 30);
        let dir = Temp::new("memory");
        let exe = fake(
            &dir,
            "powershell -NoProfile -Command \"$a = New-Object byte[] 900MB\"\r\nexit /b 1",
        );
        let run = watched(&exe, 60, 400 << 20);
        let error = run.error.expect("error");
        assert!(error.contains("more memory"), "{error}");
    }

    /// Run by the next test in a process of its own, which it kills.
    #[test]
    fn killed_helper() {
        let Some(dir) = std::env::var_os("WHIRL_TEST_KILLED") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let go = AtomicBool::new(false);
        let source = [dir.join("a.png")];
        run_conversion(
            &dir.join("fake.cmd"),
            &to_jpg(),
            &source,
            &Map::new(),
            &go,
            &mut |_| {},
        );
    }

    #[test]
    fn what_a_killed_whirl_left_is_recycled_at_the_next_start() {
        let dir = Temp::new("killed");
        let records = dir.path().join("records");
        fake(
            &dir,
            "echo part> \"%~5\\half.jpg\"\r\nping -n 60 127.0.0.1 >nul",
        );
        let source = dir.file("a.png", b"source");
        let this = std::env::current_exe().expect("test program");
        let mut whirl = Command::new(this)
            .args(["--exact", "converter::tests::killed_helper"])
            .env("WHIRL_TEST_KILLED", dir.path())
            .env("WHIRL_TEST_RECORDS", &records)
            .stdout(Stdio::null())
            .spawn()
            .expect("helper");
        let staging = dir.path().join(format!("{STAGING_PREFIX}{}-0", whirl.id()));
        let until = Instant::now() + Duration::from_secs(30);
        while !staging.join("half.jpg").exists() && Instant::now() < until {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(staging.join("half.jpg").exists());
        // While it runs, its folder is left alone.
        assert_eq!(sweep(&records), 0);
        assert!(staging.exists());
        whirl.kill().expect("kill");
        whirl.wait().expect("wait");
        // The converter goes with its job a moment later and lets go of the folder.
        let until = Instant::now() + Duration::from_secs(30);
        while sweep(&records) == 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(500));
        }
        assert!(!staging.exists());
        assert_eq!(fs::read_dir(&records).expect("records").count(), 0);
        assert_eq!(fs::read(source).expect("read"), b"source");
    }

    #[test]
    fn only_a_dead_runs_own_folder_is_recycled() {
        assert_eq!(owner(".whirl-tmp-12-3"), Some(12));
        for name in [
            ".whirl-tmp-12",
            ".whirl-tmp-12-3 (2)",
            ".whirl-tmp--3",
            "x.whirl-tmp-1-2",
        ] {
            assert_eq!(owner(name), None, "{name}");
        }
        assert!(running(std::process::id()));
        let dir = Temp::new("sweep");
        let records = dir.path().join("records");
        fs::create_dir(&records).expect("records");
        // No process has this id: ids are multiples of four.
        let dead = format!("{STAGING_PREFIX}4294967291");
        let named = dir.path().join("keep-me");
        let live = dir
            .path()
            .join(format!("{STAGING_PREFIX}{}-9", std::process::id()));
        let target = dir.path().join("target");
        for folder in [&named, &live, &target] {
            fs::create_dir(folder).expect("folder");
        }
        fs::write(target.join("mine"), b"mine").expect("write");
        let link = dir.path().join(format!("{dead}-1"));
        let made = crate::shell::system_command("cmd.exe")
            .expect("system folder")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .status()
            .expect("mklink");
        assert!(made.success());
        for (i, folder) in [&named, &live, &link].into_iter().enumerate() {
            let bytes: Vec<u8> = folder
                .as_os_str()
                .encode_wide()
                .flat_map(u16::to_le_bytes)
                .collect();
            fs::write(records.join(i.to_string()), bytes).expect("record");
        }
        assert_eq!(sweep(&records), 0);
        assert!(named.is_dir() && live.is_dir() && link.join("mine").is_file());
        // Only the record of the running process is still wanted.
        assert_eq!(fs::read_dir(&records).expect("records").count(), 1);
        fs::remove_dir(&link).expect("unlink");
    }

    #[test]
    fn a_damaged_converter_says_so() {
        let dir = Temp::new("damaged");
        let exe = dir.file(EXE, b"not a program");
        assert_eq!(
            menu(&exe, &["png".to_string()], &[PathBuf::from("a.png")]).err(),
            Some(BROKEN.to_string())
        );
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert_eq!(outcome.error.as_deref(), Some(BROKEN));
    }
}
