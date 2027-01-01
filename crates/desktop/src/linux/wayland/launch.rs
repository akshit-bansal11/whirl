//! What running an action needs of a Wayland desktop. Opening and starting is as everywhere;
//! keys and text go by the `RemoteDesktop` portal where there is one; other programs' windows
//! cannot be seen.

use std::cell::OnceCell;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::run::{Launch, Launched, NOT_HERE, PASSWORD};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;

use super::{OTHER, WAYLAND};
use crate::linux::display::Display as _;
use crate::linux::open::{open_named, open_path, paste_keys, start, start_entry};
use crate::linux::remote::{self, Refused};
use crate::linux::{desktop, portal, secret, system};

/// For the program in front to read what was pasted.
const PASTE_WAIT: Duration = Duration::from_millis(400);
/// How much longer one that has not asked yet is waited for.
const PASTE_LIMIT: Duration = Duration::from_secs(2);

pub struct Apps;

fn not_here<T>() -> Result<T, String> {
    Err(NOT_HERE.to_owned())
}

impl Launch for Apps {
    fn open(&self, target: &str) -> Result<Launched, String> {
        if let Some(name) = target.strip_prefix("xdg:") {
            return open_named(name);
        }
        if target.contains("://") || target.starts_with("mailto:") {
            let scheme = target.split(':').next().unwrap_or_default();
            let entry = desktop::handler(&format!("x-scheme-handler/{scheme}"));
            let mut command = Command::new("xdg-open");
            command.arg(target);
            return start(command, entry.map(|entry| entry.names).unwrap_or_default());
        }
        let path = match (target.strip_prefix("~/"), std::env::var_os("HOME")) {
            (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => PathBuf::from(target),
        };
        if path.extension().is_some_and(|e| e == "desktop") && path.is_file() {
            return start_entry(desktop::from_file(&path).ok_or(NOT_HERE)?);
        }
        let runs = path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if runs {
            let names = desktop::file_name(target).into_iter().collect();
            return start(Command::new(path), names);
        }
        open_path(path)
    }

    fn run_typed(&self, typed: &str) -> Result<Launched, String> {
        let first = typed.split_whitespace().next();
        let names = first.and_then(desktop::file_name).into_iter().collect();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", typed]);
        start(command, names)
    }

    fn snip(&self) -> Result<Launched, String> {
        portal::screenshot().map(|()| Launched::Done)
    }

    fn system(&self, command: SystemCommand) -> Result<(), String> {
        match command {
            SystemCommand::Mute => not_here(),
            command => system::run(command),
        }
    }

    fn window_of(&self, program: &str) -> Result<Option<isize>, String> {
        let wanted = program.to_lowercase();
        let wanted = wanted.strip_suffix(".exe").unwrap_or(&wanted);
        let windows = WAYLAND.get().ok_or(NOT_HERE)?.windows()?;
        Ok(windows
            .into_iter()
            .find(|(_, name, _)| name.to_lowercase() == wanted)
            .map(|(id, _, _)| id))
    }

    fn focus(&self, window: isize) -> Result<bool, String> {
        // The wheel has gone by now, and the compositor gives the keyboard back by itself.
        Ok(window == OTHER
            || WAYLAND
                .get()
                .is_some_and(|wayland| wayland.switch_to(window)))
    }

    fn foreground(&self) -> Result<isize, String> {
        Ok(OTHER)
    }

    fn is_ours(&self, _window: isize) -> bool {
        false
    }

    fn is_visible(&self, _window: isize) -> bool {
        false
    }

    fn windows(&self) -> Result<Vec<isize>, String> {
        Ok(Vec::new())
    }

    /// The compositor does not say which window is in front, so `expected` cannot be checked.
    fn send_keys(&self, chords: &[Chord], _expected: isize) -> Result<(), String> {
        if let Some(wayland) = WAYLAND.get().filter(|wayland| wayland.can_type()) {
            if secret::password(None) {
                return Err(PASSWORD.to_owned());
            }
            return if wayland.type_chords(chords) {
                Ok(())
            } else {
                Err("Those keys could not be pressed".to_owned())
            };
        }
        remote::send_keys(chords, needs_clipboard()).map_err(|why| why.text().to_owned())
    }

    /// Typed, not pasted, where that can be, so that the clipboard is left alone. Where nothing
    /// may type, the text is copied for the person to paste.
    fn paste(&self, text: &str, _expected: isize) -> Result<(), String> {
        // A line break typed is Enter, which runs a line in a terminal and sends a chat.
        if text.contains(['\n', '\r']) {
            return paste_lines(text);
        }
        if let Some(wayland) = WAYLAND.get().filter(|wayland| wayland.can_type()) {
            if secret::password(None) {
                return Err(PASSWORD.to_owned());
            }
            if wayland.type_text(text) {
                return Ok(());
            }
        }
        // GNOME types only what is on the keyboard's layout: the rest goes by the clipboard,
        // which then keeps it.
        let typed = if needs_clipboard() && !text.is_ascii() && remote::copy(text) {
            let ctrl_v = Chord {
                mods: vec![0x11],
                key: 0x56,
            };
            remote::send_keys(&[ctrl_v], true)
        } else {
            remote::type_text(text, needs_clipboard())
        };
        let Err(why) = typed else {
            return Ok(());
        };
        if why == Refused::Password || self.set_clipboard(text).is_err() {
            return Err(why.text().to_owned());
        }
        Err(format!(
            "{}. The text is copied: it can be pasted with Ctrl+V",
            why.text()
        ))
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        let copied = WAYLAND.get().is_some_and(|wayland| wayland.copy(text));
        if copied || remote::copy(text) {
            Ok(())
        } else {
            Err("Could not copy it".to_owned())
        }
    }
}

/// Puts `text` into the window in front by the clipboard and Ctrl+V, and gives the clipboard
/// back what it held. On GNOME, which lets it be read by no such way, the text stays on it.
fn paste_lines(text: &str) -> Result<(), String> {
    if secret::password(None) {
        return Err(PASSWORD.to_owned());
    }
    let wayland = WAYLAND.get();
    let program = wayland.and_then(|wayland| wayland.front_program());
    let copied = |why: &str| format!("{why}. The text is copied: it can be pasted with Ctrl+V");
    let mine = OnceCell::new();
    in_order(
        // None when it could not all be had: the pasted text then stays, as everywhere.
        || wayland.and_then(|wayland| wayland.keep_clipboard()),
        || {
            let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
            let kinds = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"]
                .map(|kind| (kind.to_owned(), bytes.clone()));
            if let Some(offered) = wayland.and_then(|wayland| wayland.offer(kinds.to_vec())) {
                // Set once: this runs once.
                let _ = mine.set(offered);
            }
            if mine.get().is_none() && !remote::copy(text) {
                return Err("Could not copy it, so nothing was typed".to_owned());
            }
            Ok(())
        },
        // Saving the clipboard took a while: look again where the keys would go.
        || {
            if secret::password(None) {
                return Err(PASSWORD.to_owned());
            }
            if wayland.and_then(|wayland| wayland.front_program()) != program {
                return Err("The window changed, so nothing was typed".to_owned());
            }
            Ok(())
        },
        || {
            let mods = paste_keys(program.as_deref().unwrap_or_default())
                .map_err(|why| Stop::Keep(copied(&why)))?;
            let chords = [Chord {
                mods: mods.to_vec(),
                key: 0x56,
            }];
            if let Some(wayland) = wayland.filter(|wayland| wayland.can_type()) {
                return wayland
                    .type_chords(&chords)
                    .then_some(())
                    .ok_or_else(|| Stop::Keep(copied("Those keys could not be pressed")));
            }
            remote::send_keys(&chords, needs_clipboard()).map_err(|why| match why {
                Refused::Password => Stop::Back(why.text().to_owned()),
                why => Stop::Keep(copied(why.text())),
            })
        },
        |before, pressed| {
            let (Some(wayland), Some(mine), Some(before)) = (wayland, mine.get(), before) else {
                return Ok(());
            };
            if pressed {
                thread::sleep(PASTE_WAIT);
                // A program that is slow to ask for the text is not given the old clipboard.
                let end = Instant::now() + PASTE_LIMIT;
                while !mine.asked() && Instant::now() < end {
                    thread::sleep(Duration::from_millis(20));
                }
            }
            wayland.synced();
            // What someone else copied meanwhile stays.
            if !mine.replaced() && wayland.offer(before).is_none() {
                return Err("Could not put the clipboard back".to_owned());
            }
            Ok(())
        },
    )
}

/// Why the keys of a paste did not go out.
enum Stop {
    /// They must not: the clipboard gets back what it held.
    Back(String),
    /// They cannot: the text stays copied, for the person to paste.
    Keep(String),
}

/// A paste, in its order: `save` what the clipboard holds, `copy` the text, `look` where the keys
/// would go, directly before `press`, and `restore`, which is told whether the keys went out.
/// `look` returning an error means nothing is typed.
fn in_order<T>(
    save: impl FnOnce() -> T,
    copy: impl FnOnce() -> Result<(), String>,
    look: impl FnOnce() -> Result<(), String>,
    press: impl FnOnce() -> Result<(), Stop>,
    restore: impl FnOnce(T, bool) -> Result<(), String>,
) -> Result<(), String> {
    let before = save();
    copy()?;
    match look().map_err(Stop::Back).and_then(|()| press()) {
        Ok(()) => restore(before, true),
        Err(Stop::Back(why)) => {
            restore(before, false)?;
            Err(why)
        }
        Err(Stop::Keep(why)) => Err(why),
    }
}

/// Whether the clipboard has to go through the portal as well.
fn needs_clipboard() -> bool {
    WAYLAND
        .get()
        .is_some_and(|wayland| wayland.control.get().is_none())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_focus_that_moved_after_the_clipboard_was_saved_gets_nothing() {
        for why in [PASSWORD, "The window changed, so nothing was typed"] {
            let done = RefCell::new(Vec::new());
            let step = |name: &'static str| done.borrow_mut().push(name);
            let said = in_order(
                || step("save"),
                || {
                    step("copy");
                    Ok(())
                },
                || {
                    step("look");
                    Err(why.to_owned())
                },
                || {
                    step("press");
                    Ok(())
                },
                |(), pressed| {
                    assert!(!pressed);
                    step("restore");
                    Ok(())
                },
            );
            assert_eq!(said, Err(why.to_owned()));
            assert_eq!(*done.borrow(), ["save", "copy", "look", "restore"]);
        }
    }
}
