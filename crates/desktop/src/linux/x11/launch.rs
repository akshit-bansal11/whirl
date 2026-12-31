//! What running an action needs of an X11 desktop: opening, windows by the EWMH names, keys by
//! XTEST and the clipboard.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::run::{Launch, Launched, NOT_HERE, NOT_YET};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::{keys, x};

const FAILED: &str = "Could not open it";
const NO_KEYS: &str = "Could not press the keys";
/// How long a starter gets to say that it failed.
const START_WAIT: Duration = Duration::from_secs(2);
/// How long the window manager gets to move the keyboard.
const FOCUS_WAIT: Duration = Duration::from_millis(300);
/// How long a paste has to read the clipboard before it gets its text back.
const PASTE_WAIT: Duration = Duration::from_millis(400);

pub struct Apps;

/// The window the keyboard is at: Whirl's own, else the one the window manager calls active.
pub fn front() -> u32 {
    let x = x::get();
    let focus = x.input_focus();
    if focus == x.wheel() {
        return focus;
    }
    match x.active() {
        NONE => focus,
        active => active,
    }
}

/// Asks for `window` to be given the keyboard.
pub fn activate(window: u32) {
    let x = x::get();
    if window == NONE {
        return;
    }
    if window == x.wheel() {
        let _ = x
            .conn
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME);
    } else {
        // 2: the asker acts for the person, as a pager does.
        let message = ClientMessageEvent::new(
            32,
            window,
            x.atoms._NET_ACTIVE_WINDOW,
            [2, CURRENT_TIME, 0, 0, 0],
        );
        let _ = x.conn.send_event(
            false,
            x.root,
            EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
            message,
        );
        // The window manager may think it is active already, and leave the keyboard with Whirl.
        if x.input_focus() == x.wheel() {
            let _ = x
                .conn
                .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME);
        }
    }
    let _ = x.conn.flush();
}

/// The program a window belongs to, by the name of its process.
pub fn program_of(window: u32) -> Option<String> {
    let x = x::get();
    let pid = x.numbers(window, x.atoms._NET_WM_PID).first().copied()?;
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(name.trim().to_owned())
}

pub struct Program {
    pub window: u32,
    pub name: String,
    pub title: String,
}

fn clients() -> Vec<u32> {
    let x = x::get();
    x.numbers(x.root, x.atoms._NET_CLIENT_LIST)
}

fn class_of(window: u32) -> Option<String> {
    let bytes = x::get().bytes(window, AtomEnum::WM_CLASS);
    let class = bytes.split(|&b| b == 0).rfind(|part| !part.is_empty())?;
    Some(String::from_utf8_lossy(class).into_owned())
}

/// The windows the window manager lists, without Whirl's.
pub fn programs() -> Vec<Program> {
    let x = x::get();
    clients()
        .into_iter()
        .filter(|&window| window != x.wheel())
        .filter_map(|window| {
            let mut title = x.bytes(window, x.atoms._NET_WM_NAME);
            if title.is_empty() {
                title = x.bytes(window, AtomEnum::WM_NAME);
            }
            let name = class_of(window).or_else(|| program_of(window))?;
            Some(Program {
                window,
                name,
                title: String::from_utf8_lossy(&title).into_owned(),
            })
        })
        .collect()
}

/// Starts `command` and reports only what fails at once. The program is waited for, so that none
/// stays behind as a zombie.
fn start(mut command: Command) -> Result<Launched, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|_| FAILED.to_owned())?;
    let end = Instant::now() + START_WAIT;
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(Launched::Done),
            Ok(Some(_)) | Err(_) => return Err(FAILED.to_owned()),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(Launched::Done)
}

/// Presses the modifiers, taps the key and lets go.
fn tap(mods: &[u16], key: u16) -> Result<(), String> {
    let x = x::get();
    let codes: Option<Vec<u8>> = mods
        .iter()
        .chain([&key])
        .map(|&k| keys::code_of(k))
        .collect();
    let codes = codes.ok_or_else(|| NO_KEYS.to_owned())?;
    let downs = codes.iter().map(|&c| (KEY_PRESS_EVENT, c));
    let ups = codes.iter().rev().map(|&c| (KEY_RELEASE_EVENT, c));
    for (kind, code) in downs.chain(ups) {
        x.conn
            .xtest_fake_input(kind, code, CURRENT_TIME, x.root, 0, 0, 0)
            .map_err(|_| NO_KEYS.to_owned())?;
    }
    x.conn.flush().map_err(|_| NO_KEYS.to_owned())
}

impl Launch for Apps {
    fn open(&self, target: &str) -> Result<Launched, String> {
        let path = match (target.strip_prefix("~/"), std::env::var_os("HOME")) {
            (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => PathBuf::from(target),
        };
        let runs = path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if runs {
            return start(Command::new(path));
        }
        let mut command = Command::new("xdg-open");
        if target.contains("://") || target.starts_with("mailto:") {
            command.arg(target);
        } else {
            command.arg(path);
        }
        start(command)
    }

    fn run_typed(&self, typed: &str) -> Result<Launched, String> {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", typed]);
        start(command)
    }

    fn snip(&self) -> Result<Launched, String> {
        Err(NOT_HERE.to_owned())
    }

    fn system(&self, command: SystemCommand) -> Result<(), String> {
        match command {
            SystemCommand::Mute => tap(&[], 0xAD),
            SystemCommand::PlayPause => tap(&[], 0xB3),
            SystemCommand::NextTrack => tap(&[], 0xB0),
            SystemCommand::PreviousTrack => tap(&[], 0xB1),
            _ => Err(NOT_YET.to_owned()),
        }
    }

    fn window_of(&self, program: &str) -> Result<Option<isize>, String> {
        let wanted = program.to_lowercase();
        let wanted = wanted.strip_suffix(".exe").unwrap_or(&wanted);
        Ok(programs()
            .into_iter()
            .find(|p| {
                p.name.to_lowercase() == wanted
                    || program_of(p.window).is_some_and(|n| n.to_lowercase() == wanted)
            })
            .map(|p| p.window as isize))
    }

    fn focus(&self, window: isize) -> Result<bool, String> {
        activate(window as u32);
        let end = Instant::now() + FOCUS_WAIT;
        loop {
            if front() == window as u32 {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn foreground(&self) -> Result<isize, String> {
        Ok(front() as isize)
    }

    fn is_ours(&self, window: isize) -> bool {
        window as u32 == x::get().wheel()
    }

    fn is_visible(&self, window: isize) -> bool {
        let reply = x::get()
            .conn
            .get_window_attributes(window as u32)
            .ok()
            .and_then(|c| c.reply().ok());
        reply.is_some_and(|r| r.map_state == MapState::VIEWABLE)
    }

    fn windows(&self) -> Result<Vec<isize>, String> {
        Ok(clients().into_iter().map(|w| w as isize).collect())
    }

    fn send_keys(&self, chords: &[Chord], expected: isize) -> Result<(), String> {
        for chord in chords {
            if front() as isize != expected {
                return Err("The window changed, so no more keys were pressed".to_owned());
            }
            tap(&chord.mods, chord.key)?;
        }
        Ok(())
    }

    // ponytail: Ctrl+V, which a terminal does not take; and only text is put back.
    fn paste(&self, text: &str, expected: isize) -> Result<(), String> {
        if front() as isize != expected {
            return Err("The window changed, so nothing was typed".to_owned());
        }
        let x = x::get();
        let owner = x.owner(x.atoms.CLIPBOARD);
        let before = x.selection(x.atoms.CLIPBOARD, x.atoms.UTF8_STRING);
        // What is not text could not be put back.
        if owner != NONE && owner != x.wheel() && before.is_none() {
            return Err("The clipboard holds something that is not text".to_owned());
        }
        self.set_clipboard(text)?;
        tap(&[0x11], 0x56)?;
        thread::sleep(PASTE_WAIT);
        if let Some(before) = before.and_then(|b| String::from_utf8(b).ok()) {
            self.set_clipboard(&before)?;
        }
        Ok(())
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        x::get()
            .set_clipboard(text)
            .map_err(|_| "Could not copy it".to_owned())
    }
}
