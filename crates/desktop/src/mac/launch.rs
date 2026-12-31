//! What running an action needs of macOS: opening files, apps, folders and addresses, bringing
//! a program or one of its windows to the front, typing and the clipboard. A "window" is the one
//! of `mac::shell`.

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::run::{Launch, Launched};
use whirl_core::config::SystemCommand;
use whirl_core::keys::{self, Chord};

use super::shell::{activate, front, programs, workspace};
use super::sys::{Id, items, ns};
use super::{access, input, system};

const FAILED: &str = "Could not open it";
/// The system's own tool for pictures of the screen, which holds its own permission.
const SCREENSHOT: &str = "/System/Applications/Utilities/Screenshot.app";
/// How long a paste has to read the clipboard before it gets its content back.
const PASTE_WAIT: Duration = Duration::from_millis(400);
/// Clipboard managers keep nothing that carries this type.
const TRANSIENT: &str = "org.nspasteboard.TransientType";

pub struct Apps;

/// The URL of what a config names to open: an address as it is, else a file, app or folder, where
/// `~/` is the person's own folder.
fn url(target: &str) -> Id {
    let address = target.contains("://")
        || target.starts_with("mailto:")
        || target.starts_with("x-apple.systempreferences:");
    let path = match (target.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(target),
    };
    // SAFETY: both make a URL, or nil, of a string.
    unsafe {
        if address {
            msg_send![class!(NSURL), URLWithString: &*ns(target)]
        } else {
            msg_send![class!(NSURL), fileURLWithPath: &*ns(&path.to_string_lossy())]
        }
    }
}

/// Opens a path or an address as a double click would.
pub fn open(target: &str) -> Result<Launched, String> {
    autoreleasepool(|_| {
        let url = url(target);
        // SAFETY: the workspace takes a URL; nil is not handed to it.
        let opened: bool = !url.is_null() && unsafe { msg_send![workspace(), openURL: url] };
        opened
            .then_some(Launched::Done)
            .ok_or_else(|| FAILED.to_owned())
    })
}

fn board() -> Id {
    // SAFETY: the general pasteboard of the system.
    unsafe { msg_send![class!(NSPasteboard), generalPasteboard] }
}

pub fn empty_clipboard() {
    autoreleasepool(|_| {
        // SAFETY: empties the general pasteboard.
        unsafe {
            let _: isize = msg_send![board(), clearContents];
        }
    });
}

/// Puts `text` on the pasteboard, with the type `also` beside it.
fn put(text: &str, also: Option<&str>) -> bool {
    empty_clipboard();
    // SAFETY: sets strings on the pasteboard that was just emptied.
    unsafe {
        let written: bool =
            msg_send![board(), setString: &*ns(text), forType: &*ns("public.utf8-plain-text")];
        if let Some(kind) = also {
            let _: bool = msg_send![board(), setString: &*ns(""), forType: &*ns(kind)];
        }
        written
    }
}

/// A copy of everything on the pasteboard, to be put back.
fn keep() -> Id {
    // SAFETY: reads each item of the pasteboard and each of its types into items of our own,
    // which live in the autorelease pool of the caller.
    unsafe {
        let kept: Id = msg_send![class!(NSMutableArray), array];
        let all: Id = msg_send![board(), pasteboardItems];
        for item in items(all) {
            let copy: Id = msg_send![class!(NSPasteboardItem), new];
            let copy: Id = msg_send![copy, autorelease];
            let types: Id = msg_send![item, types];
            for kind in items(types) {
                let data: Id = msg_send![item, dataForType: kind];
                if !data.is_null() {
                    let _: bool = msg_send![copy, setData: data, forType: kind];
                }
            }
            let _: () = msg_send![kept, addObject: copy];
        }
        kept
    }
}

fn change_count() -> isize {
    // SAFETY: reads a number.
    unsafe { msg_send![board(), changeCount] }
}

/// Pastes `text` into `expected` and gives the clipboard back what it held.
fn paste(text: &str, expected: isize) -> Result<(), String> {
    access::needed()?;
    autoreleasepool(|_| {
        let before = keep();
        if !put(text, Some(TRANSIENT)) {
            return Err("Could not paste it".to_owned());
        }
        let ours = change_count();
        let chords = keys::parse("Win+V").map_err(|_| "Could not paste it")?;
        let pressed = input::send_chords(&chords, expected);
        if pressed.is_ok() {
            thread::sleep(PASTE_WAIT);
        }
        // What someone else copied meanwhile stays.
        if change_count() == ours {
            empty_clipboard();
            if !items(before).is_empty() {
                // SAFETY: the items made above, written once.
                let _: bool = unsafe { msg_send![board(), writeObjects: before] };
            }
        }
        pressed
    })
}

/// A window of the list is its number below this, far from any process number.
pub const LISTED: isize = 1 << 40;

fn own(window: isize) -> bool {
    // A number above zero is the panel's.
    window > 0 || window.unsigned_abs() == std::process::id() as usize
}

impl Launch for Apps {
    fn open(&self, target: &str) -> Result<Launched, String> {
        open(target)
    }

    fn run_typed(&self, command: &str) -> Result<Launched, String> {
        system::run_typed(command)
    }

    fn snip(&self) -> Result<Launched, String> {
        open(SCREENSHOT)
    }

    fn system(&self, command: SystemCommand) -> Result<(), String> {
        system::run(command)
    }

    fn window_of(&self, program: &str) -> Result<Option<isize>, String> {
        autoreleasepool(|_| {
            Ok(programs()
                .into_iter()
                .find(|(_, name)| name.eq_ignore_ascii_case(program))
                .map(|(number, _)| -(number as isize)))
        })
    }

    fn focus(&self, window: isize) -> Result<bool, String> {
        Ok(autoreleasepool(|_| activate(window)))
    }

    fn foreground(&self) -> Result<isize, String> {
        Ok(-(front().0 as isize))
    }

    fn is_ours(&self, window: isize) -> bool {
        own(window)
    }

    fn is_visible(&self, _window: isize) -> bool {
        true
    }

    fn windows(&self) -> Result<Vec<isize>, String> {
        autoreleasepool(|_| {
            Ok(programs()
                .into_iter()
                .map(|(number, _)| -(number as isize))
                .collect())
        })
    }

    fn send_keys(&self, chords: &[Chord], expected: isize) -> Result<(), String> {
        input::send_chords(chords, expected)
    }

    fn paste(&self, text: &str, expected: isize) -> Result<(), String> {
        paste(text, expected)
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        autoreleasepool(|_| {
            put(text, None)
                .then_some(())
                .ok_or_else(|| "Could not copy it".to_owned())
        })
    }
}
