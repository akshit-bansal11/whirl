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
pub(crate) mod tests;
