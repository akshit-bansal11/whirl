//! The calls the standard library has none for. All `unsafe` of the Linux app is here.

use std::ffi::CString;
use std::io::{self, Read as _};
use std::os::fd::FromRawFd;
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

/// Calls `changed` on a thread of its own each time the file `name` in `dir` was written or put
/// there. Without the system's help nothing is called.
pub fn watch(dir: &Path, name: &'static str, changed: impl Fn() + Send + 'static) {
    let Ok(dir) = CString::new(dir.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: takes a flag and returns a new descriptor or -1.
    let handle = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if handle < 0 {
        return;
    }
    // SAFETY: the descriptor is new and nothing else owns it.
    let mut events = unsafe { std::fs::File::from_raw_fd(handle) };
    let wanted = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO;
    // SAFETY: the descriptor is open and the string ends with a zero.
    if unsafe { libc::inotify_add_watch(handle, dir.as_ptr(), wanted) } < 0 {
        return;
    }
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(read @ 1..) = events.read(&mut buffer) {
            if names(&buffer[..read]).any(|found| found == name.as_bytes()) {
                changed();
            }
        }
    });
}

/// The file names in a read of inotify events: each is 16 bytes of numbers, the last of them
/// the length of the name that follows, which zeros fill.
fn names(mut events: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let length = events.get(12..16)?;
        let length = u32::from_ne_bytes(length.try_into().ok()?) as usize;
        let name = events.get(16..16 + length)?;
        events = &events[16 + length..];
        name.split(|&byte| byte == 0).next()
    })
}

/// Gives the pages of freed memory back to the system.
pub fn trim_memory() {
    #[cfg(target_env = "gnu")]
    // SAFETY: takes no pointer and only releases free memory of the allocator.
    unsafe {
        libc::malloc_trim(0);
    }
}
