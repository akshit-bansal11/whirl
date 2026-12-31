//! The Windows calls that touch the user's files: pick, list, move and recycle.
//! Nothing here replaces a file or deletes one for good, and nothing logs a path.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;

use whirl_core::convert::candidate;
use win::ComGuard;
use win::drives::{DriveKind, drive_kind};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_CANCELLED, HGLOBAL};
use windows::Win32::Storage::FileSystem::MoveFileW;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::{
    DragQueryFileW, FO_DELETE, FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NOCONFIRMATION,
    FOF_SILENT, FOF_WANTNUKEWARNING, FOLDERID_Downloads, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM,
    FileOpenDialog, HDROP, IFileOpenDialog, IShellItem, KF_FLAG_DEFAULT, SHFILEOPSTRUCTW,
    SHFileOperationW, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::core::{GUID, PCWSTR, PWSTR};

const NO_UNDO: &str = "Can't undo on this drive";
pub(crate) const MAX_NAMES: u32 = 999;

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// The longest path the shell's recycle call takes.
pub(crate) const SHELL_LIMIT: usize = 259;

/// `path` in the form that passes the 260 character limit of the file calls.
fn long(path: &Path) -> PathBuf {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    // Folders reach the limit a little before files do.
    if units.len() < 248 {
        return path.to_path_buf();
    }
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return path.to_path_buf();
    };
    let (mut out, skip) = match prefix.kind() {
        Prefix::Disk(_) => (OsString::from(r"\\?\"), 0),
        Prefix::UNC(..) => (OsString::from(r"\\?\UNC\"), 2),
        _ => return path.to_path_buf(),
    };
    out.push(OsString::from_wide(&units[skip..]));
    PathBuf::from(out)
}

/// Copies and frees a string that the shell allocated.
///
/// # Safety
/// `text` must be a NUL-terminated, CoTaskMem-allocated string that is not used again.
unsafe fn take_path(text: PWSTR) -> PathBuf {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let path = PathBuf::from(OsString::from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.0 as *const c_void));
        path
    }
}

/// Shows the file picker. Cancelling gives an empty list. Blocks until the dialog closes.
pub fn pick_files() -> Result<Vec<PathBuf>, String> {
    let failed = |_| "Could not open the file picker".to_string();
    let _com = ComGuard::new().map_err(|_| "Could not open the file picker".to_string())?;
    // SAFETY: COM is initialised for this thread by the guard, which outlives every interface.
    // Each display name is taken exactly once.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        let options = dialog.GetOptions().map_err(failed)?;
        dialog
            .SetOptions(options | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)
            .map_err(failed)?;
        match dialog.Show(None) {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(Vec::new()),
            Err(e) => return Err(failed(e)),
        }
        let items = dialog.GetResults().map_err(failed)?;
        let count = items.GetCount().map_err(failed)?;
        (0..count)
            .map(|i| {
                let item: IShellItem = items.GetItemAt(i).map_err(failed)?;
                let name = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(failed)?;
                Ok(take_path(name))
            })
            .collect()
    }
}

/// A folder as Windows knows it, whatever the environment variables say.
pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the GUID outlives the call and the returned string is taken exactly once.
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .ok()
            .map(|p| take_path(p))
    }
}

pub fn downloads() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_Downloads)
        .ok_or_else(|| "Could not find the Downloads folder".to_string())
}

/// The Windows system folder, asked of Windows, not read from a variable.
fn system_dir() -> Option<PathBuf> {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable for its whole length.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    (1..buffer.len())
        .contains(&length)
        .then(|| PathBuf::from(OsString::from_wide(&buffer[..length])))
}

/// A program of Windows itself, by absolute path. Its working folder is the system folder and it
/// does not search that folder first, so a file planted next to Whirl is never run.
pub fn system_command(name: &str) -> Option<Command> {
    let system = system_dir()?;
    let mut command = Command::new(system.join(name));
    command
        .current_dir(system)
        .env("NoDefaultCurrentDirectoryInExePath", "1");
    Some(command)
}

/// Closes the clipboard on every way out.
struct OpenedClipboard;

impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        // SAFETY: only built after `OpenClipboard` succeeded on this thread.
        // A failed close leaves nothing to do.
        let _ = unsafe { CloseClipboard() };
    }
}

/// The files copied in Explorer. Empty when the clipboard holds something else.
pub fn clipboard_files() -> Result<Vec<PathBuf>, String> {
    let failed = |_| "Could not read the clipboard".to_string();
    let format = u32::from(CF_HDROP.0);
    // SAFETY: the clipboard is open while its handle is read, and `OpenedClipboard` closes it.
    // Each buffer is one longer than the length Windows reported, for the NUL.
    unsafe {
        if IsClipboardFormatAvailable(format).is_err() {
            return Ok(Vec::new());
        }
        OpenClipboard(None).map_err(failed)?;
        let _open = OpenedClipboard;
        let handle = GetClipboardData(format).map_err(failed)?;
        let drop = HDROP(HGLOBAL(handle.0).0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        Ok((0..count)
            .map(|i| {
                let length = DragQueryFileW(drop, i, None) as usize;
                let mut buffer = vec![0u16; length + 1];
                let copied = DragQueryFileW(drop, i, Some(&mut buffer)) as usize;
                PathBuf::from(OsString::from_wide(&buffer[..copied]))
            })
            .collect())
    }
}

/// Moves `from` into `to_dir` as `name`, or as `name (2)` and so on. Never replaces anything.
pub fn move_new(from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let source = wide(&long(from));
    for n in 1..=MAX_NAMES {
        let target = to_dir.join(candidate(name, n));
        let wide_target = wide(&long(&target));
        // SAFETY: both strings are NUL-terminated and outlive the call. `MoveFileW` has no
        // replace flag, so an existing target makes it fail.
        match unsafe { MoveFileW(PCWSTR(source.as_ptr()), PCWSTR(wide_target.as_ptr())) } {
            Ok(()) => return Ok(target),
            Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => {}
            Err(_) => return Err("Could not move a converted file".to_string()),
        }
    }
    Err("Too many files with the same name".to_string())
}

/// Only fixed drives have a Recycle Bin that Windows can be relied on to use.
fn has_recycle_bin(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            path.is_absolute() && drive_kind(char::from(letter)) == DriveKind::Fixed
        }
        _ => false,
    }
}

/// Sends the paths to the Recycle Bin. Refuses all of them if one is not on a fixed drive. A path
/// too long for the shell stays where it is; the number of those is returned.
pub fn recycle(paths: &[PathBuf]) -> Result<usize, String> {
    if !paths.iter().all(|p| has_recycle_bin(p)) {
        return Err(NO_UNDO.to_string());
    }
    let all = paths.len();
    let paths: Vec<&PathBuf> = paths
        .iter()
        .filter(|p| p.as_os_str().encode_wide().count() <= SHELL_LIMIT)
        .collect();
    let kept = all - paths.len();
    if paths.is_empty() {
        return Ok(kept);
    }
    // A list of NUL-terminated strings, ended by one more NUL.
    let from: Vec<u16> = paths.iter().flat_map(|p| wide(p)).chain(Some(0)).collect();
    // Without the last one, `report.html` would take the person's `report_files` folder with it.
    let flags = FOF_ALLOWUNDO
        | FOF_NOCONFIRMATION
        | FOF_SILENT
        | FOF_WANTNUKEWARNING
        | FOF_NO_CONNECTED_ELEMENTS;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: flags.0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` is double-NUL terminated and outlives the call.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 || operation.fAnyOperationsAborted.as_bool() {
        return Err("Could not move the files to the Recycle Bin".to_string());
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use whirl_core::undo::{Created, fingerprint, plan};

    use super::*;
    use crate::converter::tests::Temp;

    #[test]
    fn move_new_never_replaces() {
        let dir = Temp::new("move");
        let kept = dir.file("name.ext", b"original");
        let new = dir.file("incoming", b"new");
        let moved = move_new(&new, dir.path(), "name.ext").expect("move");
        assert_eq!(moved, dir.path().join("name (2).ext"));
        assert_eq!(fs::read(&kept).expect("read"), b"original");
        assert_eq!(fs::read(&moved).expect("read"), b"new");
        assert!(!new.exists());
        println!("never overwrite: name.ext kept byte for byte, new file is name (2).ext");
    }

    #[test]
    fn system_programs_are_absolute_and_exist() {
        let command = system_command("cmd.exe").expect("system folder");
        let program = Path::new(command.get_program());
        assert!(program.is_absolute() && program.is_file());
        assert_eq!(command.get_current_dir(), program.parent());
    }

    #[test]
    fn long_paths_move_and_are_kept_by_recycle() {
        let dir = Temp::new("long");
        let deep = dir.path().join("d".repeat(120)).join("e".repeat(120));
        fs::create_dir_all(&deep).expect("mkdir");
        let new = dir.file("incoming", b"new");
        let moved = move_new(&new, &deep, "name.ext").expect("move");
        assert!(moved.as_os_str().len() > 260);
        assert_eq!(recycle(std::slice::from_ref(&moved)), Ok(1));
        assert_eq!(fs::read(&moved).expect("read"), b"new");
        let share = PathBuf::from(format!(r"\\server\share\{}", "a".repeat(260)));
        assert!(
            long(&share)
                .to_string_lossy()
                .starts_with(r"\\?\UNC\server\share")
        );
    }

    #[test]
    fn recycle_refuses_a_unc_path() {
        let paths = [PathBuf::from(r"\\server\share\a.txt")];
        assert_eq!(recycle(&paths), Err(NO_UNDO.to_string()));
        assert_eq!(recycle(&[PathBuf::from("a.txt")]), Err(NO_UNDO.to_string()));
    }

    #[test]
    fn recycle_removes_the_new_file_and_never_a_source() {
        let dir = Temp::new("recycle");
        let source = dir.file("source.txt", b"source");
        let made = dir.file("made.txt", b"made");
        let created: Vec<Created> = [&made, &source]
            .into_iter()
            .map(|path| Created {
                path: path.clone(),
                print: fingerprint(path).expect("fingerprint"),
            })
            .collect();
        let (gone, kept) = plan(&created, std::slice::from_ref(&source));
        assert_eq!(kept, std::slice::from_ref(&source));
        recycle(&gone).expect("recycle");
        assert!(!made.exists());
        assert_eq!(fs::read(&source).expect("read"), b"source");
    }

    #[test]
    fn undo_leaves_the_folder_a_page_is_connected_to() {
        let dir = Temp::new("connected");
        let page = dir.file("report.html", b"<html></html>");
        let folder = dir.path().join("report_files");
        fs::create_dir(&folder).expect("folder");
        fs::write(folder.join("mine.txt"), b"mine").expect("write");
        let created = [Created {
            print: fingerprint(&page).expect("fingerprint"),
            path: page.clone(),
        }];
        let (gone, _) = plan(&created, &[]);
        recycle(&gone).expect("recycle");
        assert!(!page.exists());
        assert_eq!(fs::read(folder.join("mine.txt")).expect("read"), b"mine");
    }
}
