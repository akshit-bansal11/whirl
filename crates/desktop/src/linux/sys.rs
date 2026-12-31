//! The calls the standard library has none for. All `unsafe` of the Linux app is here.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Ends the process group `group`.
pub fn end_group(group: i32) {
    // Never 0 or 1: their negatives mean this group and every process.
    if group > 1 {
        // SAFETY: a signal and two numbers; a group that is gone gives an error.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}

/// Moves `from` to `to` without ever replacing what is there.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let c = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (source, target) = (c(from)?, c(to)?);
    // SAFETY: the system call `renameat2`, which glibc 2.28 and newer also wrap, with two strings
    // that end with a zero and live through the call. 1 is RENAME_NOREPLACE.
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            1u32,
        )
    };
    if done == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(libc::EINVAL) {
        return Err(error);
    }
    // A file system without the flag: a new link also refuses a name that is taken.
    std::fs::hard_link(from, to)?;
    std::fs::remove_file(from)
}

/// Gives the pages of freed memory back to the system.
pub fn trim_memory() {
    #[cfg(target_env = "gnu")]
    // SAFETY: takes no pointer and only releases free memory of the allocator.
    unsafe {
        libc::malloc_trim(0);
    }
}
