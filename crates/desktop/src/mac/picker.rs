//! The system's file picker. It runs on the main thread from the run loop, not from the main
//! queue, so that the wheel's own work goes on while it is open.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, PoisonError};

use objc2::runtime::{AnyObject, Sel};
use objc2::{class, msg_send};

use super::sys::{Id, guard, items, text};

/// Who waits for the choice.
static WAITING: Mutex<Option<Sender<Vec<PathBuf>>>> = Mutex::new(None);

thread_local! {
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

fn choose() -> Vec<PathBuf> {
    // SAFETY: an open panel made, shown and read on the main thread. 1 is "OK".
    unsafe {
        let application: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![application, activateIgnoringOtherApps: true];
        let panel: Id = msg_send![class!(NSOpenPanel), openPanel];
        let _: () = msg_send![panel, setAllowsMultipleSelection: true];
        let _: () = msg_send![panel, setCanChooseDirectories: false];
        let answer: isize = msg_send![panel, runModal];
        if answer != 1 {
            return Vec::new();
        }
        let urls: Id = msg_send![panel, URLs];
        items(urls)
            .into_iter()
            .filter_map(|url| {
                let path: Id = msg_send![url, path];
                text(path).map(PathBuf::from)
            })
            .collect()
    }
}

/// The action the menu's target runs for [`pick`].
pub extern "C-unwind" fn show(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| {
        // One picker at a time: a second request gets none.
        if OPEN.replace(true) {
            return;
        }
        let waiting = WAITING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let chosen = choose();
        tracing::info!("picker files={}", chosen.len());
        OPEN.set(false);
        if let Some(waiting) = waiting {
            let _ = waiting.send(chosen);
        }
    });
}

/// The files chosen; none when it was cancelled. Blocks, so never on the main thread.
/// `ask` has the main thread call [`show`].
pub fn pick(ask: impl FnOnce()) -> Vec<PathBuf> {
    let (sender, chosen) = mpsc::channel();
    *WAITING.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    ask();
    chosen.recv().unwrap_or_default()
}
