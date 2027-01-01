//! The folders, the files and the programs Whirl starts, as macOS does them: what
//! `whirl_app::converter` asks of a system, the bin and the clipboard.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::converter::{Files, Processes, Tree};
use whirl_app::places::Places;
use whirl_app::video::Downloader;
use whirl_core::convert::candidate;

use super::sys::{Id, items, ns, text};

/// The most copies of one name that are tried.
const MAX_NAMES: u32 = 999;

static PLACES: OnceLock<Places> = OnceLock::new();

pub fn set_places(places: Places) {
    let _ = PLACES.set(places);
}

/// Where the person's own icons and the pictures of items are.
pub fn icons() -> Option<PathBuf> {
    PLACES.get().map(|places| places.data.join("icons"))
}

pub fn places() -> Option<Places> {
    PLACES.get().map(|places| Places {
        config: places.config.clone(),
        data: places.data.clone(),
    })
}

/// What `whirl_app` asks of macOS.
pub struct Mac;

/// A started program and what it starts: a process group of its own.
struct Group(i32);

impl Tree for Group {
    fn end(&self) {
        // SAFETY: a signal to the group the converter was started as; one that is gone gives an
        // error.
        unsafe { libc::kill(-self.0, libc::SIGKILL) };
    }

    /// macOS sets no such limit.
    fn out_of_memory(&self) -> bool {
        false
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

// ponytail: if Whirl itself dies, what it started lives on until it ends by itself.
impl Processes for Mac {
    fn hold(&self, child: &Child, _memory: u64) -> Option<Box<dyn Tree>> {
        let number = i32::try_from(child.id()).ok()?;
        Some(Box::new(Group(number)))
    }

    fn physical_memory(&self) -> u64 {
        let mut bytes = 0u64;
        let mut size = size_of::<u64>();
        // SAFETY: the name ends with a zero, and `bytes` has the size that is told.
        let read = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&raw mut bytes).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if read == 0 { bytes } else { 0 }
    }

    fn running(&self, pid: u32) -> bool {
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 sends nothing and only asks.
        let there = unsafe { libc::kill(pid, 0) } == 0;
        there || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

fn c_path(path: &Path) -> Option<CString> {
    CString::new(path.as_os_str().as_bytes()).ok()
}

impl Files for Mac {
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
        let failed = || "Could not move a converted file".to_string();
        let source = c_path(from).ok_or_else(failed)?;
        for n in 1..=MAX_NAMES {
            let target = to_dir.join(candidate(name, n));
            let to = c_path(&target).ok_or_else(failed)?;
            // SAFETY: both strings end with a zero. With this flag nothing is ever replaced.
            if unsafe { libc::renamex_np(source.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
                return Ok(target);
            }
            let mut error = io::Error::last_os_error();
            // A file system without the flag.
            if matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
                match whirl_app::converter::move_unflagged(from, &target) {
                    Ok(()) => return Ok(target),
                    Err(other) => error = other,
                }
            }
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(failed());
            }
        }
        Err("Too many files with the same name".to_string())
    }

    fn recycle(&self, folder: &Path) -> bool {
        trash(folder)
    }

    fn records(&self) -> Option<PathBuf> {
        PLACES.get().map(|places| places.data.join("staging"))
    }
}

impl Downloader for Mac {
    fn programs(&self) -> PathBuf {
        // Nothing: never a program of the system's or the person's, such as another ffmpeg.
        PathBuf::from("/dev/null")
    }

    /// The quarantine mark of a browser's download. A drive without such marks has none.
    fn mark_downloaded(&self, file: &Path) {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_secs());
        // Downloaded, and not yet opened.
        let mark = format!("0081;{seconds:08x};Whirl;");
        let Some(path) = c_path(file) else {
            return;
        };
        // SAFETY: both names end with a zero, and the value is read for its length only.
        unsafe {
            libc::setxattr(
                path.as_ptr(),
                c"com.apple.quarantine".as_ptr(),
                mark.as_ptr().cast(),
                mark.len(),
                0,
                0,
            );
        }
    }
}

/// Moves `path` to the bin. False when it stays where it is.
pub fn trash(path: &Path) -> bool {
    let Some(path) = path.to_str() else {
        return false;
    };
    autoreleasepool(|_| {
        let none = std::ptr::null_mut::<Id>();
        // SAFETY: a file URL of the path; the two results are not asked for.
        unsafe {
            let url: Id = msg_send![class!(NSURL), fileURLWithPath: &*ns(path)];
            let manager: Id = msg_send![class!(NSFileManager), defaultManager];
            msg_send![manager, trashItemAtURL: url, resultingItemURL: none, error: none]
        }
    })
}

/// The files the items of a pasteboard name.
pub fn paths(pasteboard_items: Id) -> Vec<PathBuf> {
    items(pasteboard_items)
        .into_iter()
        .filter_map(|item| {
            // SAFETY: a pasteboard item; each step of a nil gives nil. Finder gives a reference
            // to the file, which `filePathURL` turns into its path.
            let path: Id = unsafe {
                let address: Id = msg_send![item, stringForType: &*ns("public.file-url")];
                if address.is_null() {
                    return None;
                }
                let url: Id = msg_send![class!(NSURL), URLWithString: address];
                let url: Id = msg_send![url, filePathURL];
                msg_send![url, path]
            };
            text(path).map(PathBuf::from)
        })
        .collect()
}

/// The files that were copied.
pub fn clipboard() -> Vec<PathBuf> {
    autoreleasepool(|_| {
        // SAFETY: reads the general pasteboard.
        let all: Id = unsafe {
            let board: Id = msg_send![class!(NSPasteboard), generalPasteboard];
            msg_send![board, pasteboardItems]
        };
        paths(all)
    })
}

#[cfg(test)]
use self::Mac as System;

#[cfg(test)]
#[path = "../download_tests.rs"]
mod download_tests;
