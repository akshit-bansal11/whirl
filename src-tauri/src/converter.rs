//! The Windows side of running the converter: the job that holds it, the Recycle Bin and the
//! other things `whirl_app::converter` asks of a system.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
#[cfg(test)]
use std::process::Command;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
#[cfg(test)]
use std::time::Duration;

#[cfg(test)]
use serde_json::{Map, Value};
use whirl_app::converter::{self as app, Files, Placing, Processes, Tree};
pub(crate) use whirl_app::converter::{MISSING, find};
#[cfg(test)]
pub(crate) use whirl_app::converter::{Outcome, fits};
#[cfg(test)]
pub(crate) use whirl_app::converter::{command, memory_limit};
use whirl_core::convert::candidate;
#[cfg(test)]
use whirl_core::convert::{ConvertOp, Menu};
use whirl_core::undo::fingerprint;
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
    FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOF_NOCONFIRMATION, FOF_NOERRORUI,
    FOF_RENAMEONCOLLISION, FOF_SILENT, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, PCWSTR, Ref, implement};

use crate::shell::{MAX_NAMES, SHELL_LIMIT, move_new};

/// What `whirl_app` asks of Windows.
#[derive(Clone, Copy)]
pub(crate) struct Windows;

impl Tree for Job {
    fn end(&self) {
        self.end();
    }

    fn out_of_memory(&self) -> bool {
        self.out_of_memory()
    }
}

impl Processes for Windows {
    fn hold(&self, child: &Child, memory: u64) -> Option<Box<dyn Tree>> {
        let job = Job::holding(child, memory).ok()?;
        Some(Box::new(job))
    }

    fn physical_memory(&self) -> u64 {
        physical_memory()
    }

    fn running(&self, pid: u32) -> bool {
        running(pid)
    }
}

impl Files for Windows {
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
        move_new(from, to_dir, name)
    }

    fn place(&self, results: &[Placing]) -> Vec<Option<PathBuf>> {
        place(results)
    }

    fn recycle(&self, folder: &Path) -> bool {
        recycle(folder).is_ok()
    }

    fn records(&self) -> Option<PathBuf> {
        records()
    }
}

#[cfg(test)]
pub(crate) fn menu(exe: &Path, extensions: &[String], files: &[PathBuf]) -> Result<Menu, String> {
    app::menu(&Windows, exe, extensions, files)
}

pub fn settings_list(exe: &Path) -> Result<String, String> {
    app::settings_list(&Windows, exe)
}

#[cfg(test)]
pub(crate) fn start(
    command: Command,
    settings: Vec<u8>,
    hold: impl FnOnce(&Child) -> windows::core::Result<Job>,
) -> Option<(Child, Job)> {
    app::start(command, settings, |child| hold(child).ok())
}

#[cfg(test)]
pub(crate) fn answer(command: Command, limit: Duration) -> Result<String, String> {
    app::answer(&Windows, command, limit)
}

#[cfg(test)]
pub(crate) fn feed(
    program: &Path,
    what: &str,
    input: Vec<u8>,
    limit: Duration,
    drawing: Duration,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let memory = memory_limit(Windows.physical_memory());
    app::feed(&Windows, program, what, input, limit, drawing, memory)
}

pub fn sweep_leftovers() {
    app::sweep_leftovers(Windows);
}

#[cfg(test)]
pub(crate) fn run_conversion(
    exe: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    values: &Map<String, Value>,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Outcome {
    app::run_conversion(&Windows, exe, op, files, values, cancelled, on_fraction)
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

/// Where each staging folder is noted while it is in use, one file each.
#[cfg(not(test))]
pub(crate) fn records() -> Option<PathBuf> {
    crate::data_dir().map(|dir| dir.join("staging"))
}

/// Tests keep theirs away from the person's own.
#[cfg(test)]
pub(crate) fn records() -> Option<PathBuf> {
    Some(std::env::var_os("WHIRL_TEST_RECORDS").map_or_else(
        || std::env::temp_dir().join(format!("whirl-records-{}", std::process::id())),
        PathBuf::from,
    ))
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
        // No `FOF_ALLOWUNDO`: the Recycle Bin is asked for by name, and Explorer's undo list is
        // left to what the person expects there.
        let flags = FOF_NO_UI | FOF_NO_CONNECTED_ELEMENTS | FOFX_RECYCLEONDELETE;
        operation.SetOperationFlags(flags)?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let sink: IFileOperationProgressSink = RecycleOnly.into();
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    }
}

/// Where `name` can go in `dir` without replacing anything, nor what `taken` holds already.
fn free_name(dir: &Path, name: &str, taken: &mut HashSet<String>) -> Option<PathBuf> {
    (1..=MAX_NAMES)
        .map(|n| dir.join(candidate(name, n)))
        .find(|to| {
            matches!(fs::symlink_metadata(to), Err(e) if e.kind() == ErrorKind::NotFound)
                && taken.insert(to.to_string_lossy().to_lowercase())
        })
}

/// A path as the shell reads it: without `\\?\`. None when it is too long for the shell.
fn shell_path(path: &Path) -> Option<Vec<u16>> {
    let text = path.to_str()?;
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).to_owned(),
    };
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    (wide.len() <= SHELL_LIMIT).then_some(wide)
}

/// Copies each `(from, to)` as one operation that goes on Explorer's undo list.
fn copy_undoably(copies: &[(&Path, &Path)]) -> windows::core::Result<()> {
    let _com = ComGuard::new().map_err(|_| windows::core::Error::from(E_ABORT))?;
    let item = |path: &Path| -> windows::core::Result<IShellItem> {
        let wide = shell_path(path).ok_or_else(|| windows::core::Error::from(E_ABORT))?;
        // SAFETY: COM is initialised by the guard, and `wide` is NUL-terminated.
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }
    };
    // SAFETY: COM is initialised for this thread by the guard, which outlives every interface,
    // and each name is NUL-terminated and outlives the call that takes it.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // Nothing is asked or shown, and a name that is taken after all is not replaced.
        operation.SetOperationFlags(
            FOF_ALLOWUNDO
                | FOFX_ADDUNDORECORD
                | FOF_SILENT
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_RENAMEONCOLLISION
                | FOF_NO_CONNECTED_ELEMENTS,
        )?;
        for &(from, to) in copies {
            let (Some(dir), Some(name)) = (to.parent(), to.file_name()) else {
                continue;
            };
            // One that cannot be queued is left to the move.
            if shell_path(to).is_none() {
                continue;
            }
            let (Ok(from), Ok(dir)) = (item(from), item(dir)) else {
                continue;
            };
            let name: Vec<u16> = name.encode_wide().chain(Some(0)).collect();
            operation.CopyItem(&from, &dir, PCWSTR(name.as_ptr()), None)?;
        }
        operation.PerformOperations()
    }
}

/// Puts the results of one conversion in their folders, so that Ctrl+Z in Explorer takes them
/// away again. By copy: a move would be undone back into the staging folder.
fn place(results: &[Placing]) -> Vec<Option<PathBuf>> {
    let mut taken = HashSet::new();
    let targets: Vec<Option<PathBuf>> = results
        .iter()
        .map(|(_, dir, name)| free_name(dir, name, &mut taken))
        .collect();
    let copies: Vec<(&Path, &Path)> = results
        .iter()
        .zip(&targets)
        .filter_map(|((from, ..), to)| Some((from.as_path(), to.as_deref()?)))
        .collect();
    // What arrived is looked at file by file, whatever the shell says of the whole.
    let _ = copy_undoably(&copies);
    results
        .iter()
        .zip(targets)
        .map(|((from, dir, name), to)| {
            let arrived = to.filter(
                |to| matches!((fingerprint(from), fingerprint(to)), (Ok(a), Ok(b)) if a == b),
            );
            if arrived.is_none() {
                // A path too long for the shell, or it refused: moved, with nothing to undo.
                return move_new(from, dir, name).ok();
            }
            // The one in the staging folder is our own.
            let _ = if from.is_dir() {
                fs::remove_dir_all(from)
            } else {
                fs::remove_file(from)
            };
            arrived
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Instant;

    use whirl_app::converter::{
        BROKEN, CANCELLED, EXE, LINE_LIMIT, Run, STAGING_PREFIX, STOPPED, Watch, groups, length,
        owner,
    };
    use windows::Win32::Foundation::E_ABORT;

    use super::*;

    fn sweep(records: &Path) -> usize {
        app::sweep(&Windows, records)
    }

    fn convert(
        exe: &Path,
        args: &[OsString],
        settings: &[u8],
        jobs: usize,
        watch: &Watch,
        cancelled: &AtomicBool,
        on_fraction: &mut dyn FnMut(f64),
    ) -> Run {
        let program = app::program(exe, args);
        app::convert(
            &Windows,
            program,
            settings,
            jobs,
            watch,
            cancelled,
            on_fraction,
        )
    }

    #[test]
    fn placed_results_replace_nothing_and_keep_their_mark_and_time() {
        let dir = Temp::new("place");
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).expect("staging");
        fs::write(dir.path().join("a.txt"), "mine").expect("write");
        let from = staging.join("a.txt");
        fs::write(&from, "new").expect("write");
        fs::write(staging.join("a.txt:Zone.Identifier"), "ZoneId=3").expect("mark");
        let time = fs::metadata(&from)
            .expect("metadata")
            .modified()
            .expect("time");
        let placing = (from.clone(), dir.path().to_path_buf(), "a.txt".to_owned());
        let placed = place(&[placing]).pop().flatten().expect("placed");
        assert_eq!(placed, dir.path().join("a (2).txt"));
        assert_eq!(fs::read(dir.path().join("a.txt")).expect("read"), b"mine");
        assert_eq!(fs::read(&placed).expect("read"), b"new");
        let mark = dir.path().join("a (2).txt:Zone.Identifier");
        assert_eq!(fs::read(mark).expect("mark"), b"ZoneId=3");
        assert_eq!(
            fs::metadata(&placed)
                .expect("metadata")
                .modified()
                .expect("time"),
            time
        );
        assert!(!from.exists());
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
        assert!(
            find().is_none_or(|exe| exe.parent() == beside && exe.ends_with(format!("{EXE}.exe")))
        );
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
        let exe = dir.file(&format!("{EXE}.exe"), b"not a program");
        assert_eq!(
            menu(&exe, &["png".to_string()], &[PathBuf::from("a.png")]).err(),
            Some(BROKEN.to_string())
        );
        let outcome = run(&dir, &exe, &AtomicBool::new(false));
        assert_eq!(outcome.error.as_deref(), Some(BROKEN));
    }
}
