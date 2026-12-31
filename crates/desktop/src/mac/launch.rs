//! What running an action needs of macOS, as far as no permission is asked for: opening files,
//! apps, folders and addresses, bringing an app to the front, the clipboard. A "window" is the
//! one of `mac::shell`: another program as its process number below zero.

use std::path::PathBuf;

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::run::{Launch, Launched, NOT_HERE, NOT_YET};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;

use super::shell::{activate, front, programs, workspace};
use super::sys::{Id, ns};

const FAILED: &str = "Could not open it";
const NO_TYPING: &str = "Typing into other apps is not available on macOS yet";

pub struct Apps;

/// The URL of what a config names to open: an address as it is, else a file, app or folder, where
/// `~/` is the person's own folder.
fn url(target: &str) -> Id {
    let address = target.contains("://") || target.starts_with("mailto:");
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

fn own(window: isize) -> bool {
    // A number above zero is the panel's.
    window > 0 || window.unsigned_abs() == std::process::id() as usize
}

impl Launch for Apps {
    fn open(&self, target: &str) -> Result<Launched, String> {
        autoreleasepool(|_| {
            let url = url(target);
            // SAFETY: the workspace takes a URL; nil is not handed to it.
            let opened: bool = !url.is_null() && unsafe { msg_send![workspace(), openURL: url] };
            opened
                .then_some(Launched::Done)
                .ok_or_else(|| FAILED.to_owned())
        })
    }

    fn run_typed(&self, _command: &str) -> Result<Launched, String> {
        Err(NOT_HERE.to_owned())
    }

    fn snip(&self) -> Result<Launched, String> {
        Err(NOT_HERE.to_owned())
    }

    fn system(&self, _command: SystemCommand) -> Result<(), String> {
        Err(NOT_YET.to_owned())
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

    fn send_keys(&self, _chords: &[Chord], _expected: isize) -> Result<(), String> {
        Err(NO_TYPING.to_owned())
    }

    fn paste(&self, _text: &str, _expected: isize) -> Result<(), String> {
        Err(NO_TYPING.to_owned())
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        autoreleasepool(|_| {
            // SAFETY: empties the general pasteboard and puts the text on it.
            let written: bool = unsafe {
                let board: Id = msg_send![class!(NSPasteboard), generalPasteboard];
                let _: isize = msg_send![board, clearContents];
                msg_send![board, setString: &*ns(text), forType: &*ns("public.utf8-plain-text")]
            };
            written
                .then_some(())
                .ok_or_else(|| "Could not copy it".to_owned())
        })
    }
}
