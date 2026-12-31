//! The clipboard around a paste: what it held is kept, the pasted text is put there marked as
//! nobody's to remember, and the old contents come back unless someone else copied meanwhile.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::core::{PCWSTR, w};

const TEXT: u32 = 13; // CF_UNICODETEXT
const FILES: u32 = 15; // CF_HDROP
const DIB: u32 = 8; // CF_DIB
const DIB_V5: u32 = 17; // CF_DIBV5
/// Above this in all, nothing is kept.
const LIMIT: usize = 64 << 20;

/// Kept besides the standard ones. A fixed list: asking a program for every format it promised can
/// take long or hang.
const NAMED: [PCWSTR; 4] = [
    w!("HTML Format"),
    w!("Rich Text Format"),
    w!("PNG"),
    w!("Preferred DropEffect"),
];
/// What keeps a clipboard entry out of the history (Win+V) and off the cloud. Each holds 0.
const MARKS: [PCWSTR; 3] = [
    w!("ExcludeClipboardContentFromMonitorProcessing"),
    w!("CanIncludeInClipboardHistory"),
    w!("CanUploadToCloudClipboard"),
];

type Entries = Vec<(u32, Vec<u8>)>;

/// What [`borrow`] took the place of.
pub struct Borrowed {
    kept: Option<Entries>,
    /// The clipboard's number once the text was on it.
    ours: u32,
}

fn register(name: PCWSTR) -> u32 {
    // SAFETY: a constant name. Registering it again gives the same number.
    unsafe { RegisterClipboardFormatW(name) }
}

/// Closes the clipboard on every way out.
struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: only built after `OpenClipboard` succeeded on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Another program may hold the clipboard for a moment.
fn open() -> Option<Open> {
    for _ in 0..20 {
        // SAFETY: opened for this thread, closed by `Open`.
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Some(Open);
        }
        thread::sleep(Duration::from_millis(10));
    }
    None
}

/// Which of `present`, in the clipboard's own order, are kept. Of the two bitmap forms only the
/// first: Windows lists what a program put there before what it makes from it.
fn wanted(present: &[u32], named: &[u32]) -> Vec<u32> {
    let mut bitmap = false;
    present
        .iter()
        .copied()
        .filter(|&format| match format {
            DIB | DIB_V5 => !std::mem::replace(&mut bitmap, true),
            _ => format == TEXT || format == FILES || named.contains(&format),
        })
        .collect()
}

/// A copy of one format, unless it is larger than `room`. The clipboard is open.
fn read(format: u32, room: usize) -> Result<Vec<u8>, ()> {
    // SAFETY: every format asked for holds global memory, read while the clipboard is open.
    unsafe {
        let Ok(handle) = GetClipboardData(format) else {
            return Err(());
        };
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        if size > room {
            return Err(());
        }
        let at = GlobalLock(memory) as *const u8;
        if at.is_null() {
            return Err(());
        }
        let bytes = std::slice::from_raw_parts(at, size).to_vec();
        let _ = GlobalUnlock(memory);
        Ok(bytes)
    }
}

/// What is to be put back. None when there is nothing on the list, or not all of it can be had
/// within the limit: half of what was there is not given back as if it were all of it.
/// The clipboard is open.
fn keep() -> Option<Entries> {
    let mut present = Vec::new();
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        present.push(format);
    }
    let named: Vec<u32> = NAMED.into_iter().map(register).collect();
    let mut room = LIMIT;
    let mut kept = Entries::new();
    for format in wanted(&present, &named) {
        let bytes = read(format, room).ok()?;
        room -= bytes.len().min(room);
        kept.push((format, bytes));
    }
    (!kept.is_empty()).then_some(kept)
}

/// The clipboard is open and empty.
fn write(format: u32, bytes: &[u8]) -> bool {
    // SAFETY: memory of at least the length written, handed to the clipboard, which owns it from
    // then on; freed here only when it was not taken.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let at = GlobalLock(memory) as *mut u8;
        if !at.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(memory));
        false
    }
}

/// Empties the open clipboard and fills it with `entries`, marked.
fn fill(entries: &[(u32, Vec<u8>)]) -> bool {
    // SAFETY: the clipboard is open.
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    for mark in MARKS {
        write(register(mark), &0u32.to_le_bytes());
    }
    entries
        .iter()
        .fold(true, |all, (format, bytes)| write(*format, bytes) && all)
}

/// Puts `text` on the clipboard and keeps what was there.
pub fn borrow(text: &str) -> Option<Borrowed> {
    let wide: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let opened = open()?;
    let kept = keep();
    if !fill(&[(TEXT, wide)]) {
        if let Some(kept) = &kept {
            fill(kept);
        }
        return None;
    }
    drop(opened);
    // SAFETY: only reads a number.
    let ours = unsafe { GetClipboardSequenceNumber() };
    Some(Borrowed { kept, ours })
}

/// Whether the old contents go back: there is something to put, and nobody wrote since.
fn restores(kept: bool, ours: u32, now: u32) -> bool {
    kept && ours == now
}

pub fn give_back(borrowed: Borrowed) {
    let Some(_open) = open() else {
        tracing::warn!("clipboard not given back");
        return;
    };
    // SAFETY: only reads a number; the clipboard is open, so it cannot change under us.
    let now = unsafe { GetClipboardSequenceNumber() };
    if restores(borrowed.kept.is_some(), borrowed.ours, now)
        && let Some(kept) = &borrowed.kept
        && !fill(kept)
    {
        tracing::warn!("clipboard not given back");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_formats_are_kept_and_one_bitmap() {
        // 1 is CF_TEXT and 2 CF_BITMAP, which Windows makes again by itself.
        let present = [49_500, 1, TEXT, DIB_V5, 2, DIB, FILES, 49_600];
        assert_eq!(wanted(&present, &[49_600]), [TEXT, DIB_V5, FILES, 49_600]);
    }

    #[test]
    fn the_old_contents_go_back_only_when_nobody_wrote_meanwhile() {
        assert!(restores(true, 7, 7));
        assert!(!restores(true, 7, 8));
        assert!(!restores(false, 7, 7));
    }
}
