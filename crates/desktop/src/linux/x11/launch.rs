//! What running an action needs of an X11 desktop: opening, windows by the EWMH names, keys by
//! XTEST and the clipboard.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::run::{Launch, Launched, NOT_HERE};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::super::{desktop, portal, system};
use super::{keys, launched, secret, x};

const FAILED: &str = "Could not open it";
const NO_KEYS: &str = "Could not press the keys";
/// How long a starter gets to say that it failed.
const START_WAIT: Duration = Duration::from_secs(2);
/// How long the window manager gets to move the keyboard.
const FOCUS_WAIT: Duration = Duration::from_millis(300);
/// Terminals that paste with Ctrl+Shift+V.
const TERMINALS: [&str; 16] = [
    "alacritty",
    "foot",
    "gnome-terminal",
    "gnome-terminal-server",
    "kitty",
    "konsole",
    "lxterminal",
    "mate-terminal",
    "ptyxis",
    "qterminal",
    "terminator",
    "tilix",
    "com.mitchellh.ghostty",
    "org.wezfurlong.wezterm",
    "x-terminal-emulator",
    "xfce4-terminal",
];
/// Terminals that have no key for the clipboard unless the person set one up.
const NO_PASTE: [&str; 5] = ["xterm", "uxterm", "urxvt", "rxvt", "st-256color"];
const CANNOT_PASTE: &str = "This terminal cannot take a paste from Whirl";
const PASSWORD: &str = "This is a password field, so nothing was typed";
const CHANGED: &str = "The window changed, so nothing was typed";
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
fn program_of(window: u32) -> Option<String> {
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

/// What a program is called, by its window: its class, else the name of its process. The settings
/// list it by this, and in lower case its app wheel is chosen.
pub fn name_of(window: u32) -> Option<String> {
    class_of(window).or_else(|| program_of(window))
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
            let name = name_of(window)?;
            Some(Program {
                window,
                name,
                title: String::from_utf8_lossy(&title).into_owned(),
            })
        })
        .collect()
}

/// Starts `command` and reports only what fails at once. The program is waited for, so that none
/// stays behind as a zombie. `names` are what its windows may be called.
fn start(mut command: Command, names: Vec<String>) -> Result<Launched, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    launched::set(None, Vec::new());
    let mut child = command.spawn().map_err(|_| FAILED.to_owned())?;
    launched::set(i32::try_from(child.id()).ok(), names);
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

fn start_entry(entry: desktop::Entry) -> Result<Launched, String> {
    let (program, arguments) = entry.exec.split_first().ok_or(NOT_HERE)?;
    if entry.terminal {
        return terminal(&entry.exec, entry.directory);
    }
    let mut command = Command::new(program);
    command.args(arguments);
    if let Some(dir) = entry.directory.filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    start(command, entry.names)
}

/// The first terminal there is, running `words` when there are any.
fn terminal(words: &[String], directory: Option<PathBuf>) -> Result<Launched, String> {
    let own = std::env::var("TERMINAL").ok().filter(|v| !v.is_empty());
    // Each with what it wants before a command.
    let known = [
        ("xdg-terminal-exec", None),
        ("x-terminal-emulator", Some("-e")),
        ("gnome-terminal", Some("--")),
        ("konsole", Some("-e")),
        ("xfce4-terminal", Some("-x")),
        ("xterm", Some("-e")),
    ];
    let own = own.as_deref().map(|program| (program, Some("-e")));
    for (program, before) in own.into_iter().chain(known) {
        // Which window a starter of terminals brings up cannot be said, so any of them counts.
        let mut names: Vec<String> = TERMINALS
            .iter()
            .chain(&NO_PASTE)
            .map(|&name| name.to_owned())
            .collect();
        names.extend(desktop::file_name(program));
        let mut command = Command::new(program);
        if let Some(dir) = directory.as_ref().filter(|dir| dir.is_dir()) {
            command.current_dir(dir);
        }
        if words.is_empty() {
            if let Ok(done) = start(command, names) {
                return Ok(done);
            }
        } else if desktop::found(program) {
            // One try only: a command that failed must not run a second time.
            command.args(before).args(words);
            return start(command, names);
        }
    }
    Err(NOT_HERE.to_owned())
}

/// A target of the default wheel that each desktop answers in its own way.
fn open_named(name: &str) -> Result<Launched, String> {
    let (key, fallback) = match name {
        "browser" => {
            return start_entry(desktop::handler("x-scheme-handler/https").ok_or(NOT_HERE)?);
        }
        "terminal" => return terminal(&[], None),
        "download" => ("DOWNLOAD", "Downloads"),
        "documents" => ("DOCUMENTS", "Documents"),
        "pictures" => ("PICTURES", "Pictures"),
        "desktop" => ("DESKTOP", "Desktop"),
        _ => return Err(NOT_HERE.to_owned()),
    };
    open_path(desktop::user_dir(key, fallback).ok_or(NOT_HERE)?)
}

fn open_path(path: PathBuf) -> Result<Launched, String> {
    let names = desktop::handler_of(&path).map(|entry| entry.names);
    let mut command = Command::new("xdg-open");
    command.arg(path);
    start(command, names.unwrap_or_default())
}

/// The process group of the program a window belongs to.
fn group_of(window: u32) -> Option<i32> {
    let x = x::get();
    let pid = x.numbers(window, x.atoms._NET_WM_PID).first().copied()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // After the name in brackets: state, parent, group.
    let after = stat.rsplit_once(')')?.1;
    after.split_whitespace().nth(2)?.parse().ok()
}

/// The modifiers that with V paste into a window of the class `class`.
fn paste_keys(class: &str) -> Result<&'static [u16], String> {
    let class = class.to_lowercase();
    if NO_PASTE.contains(&class.as_str()) {
        Err(CANNOT_PASTE.to_owned())
    } else if TERMINALS.contains(&class.as_str()) {
        Ok(&[0x11, 0x10])
    } else {
        Ok(&[0x11])
    }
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
            SystemCommand::Mute => tap(&[], 0xAD).map_err(|_| NOT_HERE.to_owned()),
            command => system::run(command),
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

    /// The shared rule asks this of a new front window before typing into it: only one of the
    /// program that was launched counts.
    fn is_visible(&self, window: isize) -> bool {
        let window = window as u32;
        let reply = x::get()
            .conn
            .get_window_attributes(window)
            .ok()
            .and_then(|c| c.reply().ok());
        let mut names: Vec<String> = class_of(window).into_iter().collect();
        names.extend(program_of(window));
        reply.is_some_and(|r| r.map_state == MapState::VIEWABLE)
            && launched::is(&names, group_of(window))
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

    fn paste(&self, text: &str, expected: isize) -> Result<(), String> {
        let ready = || {
            (front() as isize == expected)
                .then_some(())
                .ok_or_else(|| CHANGED.to_owned())
        };
        ready()?;
        let x = x::get();
        let window = expected as u32;
        let mods = paste_keys(&class_of(window).unwrap_or_default())?;
        let pid = x.numbers(window, x.atoms._NET_WM_PID).first().copied();
        if pid.is_some_and(secret::password) {
            return Err(PASSWORD.to_owned());
        }
        let owner = x.owner(x.atoms.CLIPBOARD);
        // What to put back: nothing empties the clipboard again, `None` leaves the pasted text.
        let before = if owner == NONE || x.clipboard_is_secret() {
            // A secret is not copied, and the clipboard is left empty afterwards.
            Some(Vec::new())
        } else if owner == x.wheel() {
            Some(x.own_clipboard())
        } else {
            x.keep_clipboard()
        };
        self.set_clipboard(text)?;
        let pressed = ready().and_then(|()| tap(mods, 0x56));
        if pressed.is_ok() {
            thread::sleep(PASTE_WAIT);
        }
        // What someone else copied meanwhile stays.
        if x.owner(x.atoms.CLIPBOARD) == x.wheel()
            && let Some(before) = before
        {
            x.restore_clipboard(before)
                .map_err(|_| "Could not put the clipboard back".to_owned())?;
        }
        pressed
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        x::get()
            .set_clipboard(text)
            .map_err(|_| "Could not copy it".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_paste_with_shift_or_not_at_all() {
        assert_eq!(paste_keys("Gedit"), Ok(&[0x11][..]));
        assert_eq!(paste_keys("Konsole"), Ok(&[0x11, 0x10][..]));
        assert_eq!(paste_keys("XTerm"), Err(CANNOT_PASTE.to_owned()));
    }
}
