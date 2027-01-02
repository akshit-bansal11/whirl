//! Opening and starting programs, the same under every display system.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::run::{Launched, NOT_HERE};

use super::{desktop, launched};

const FAILED: &str = "Could not open it";
/// How long a starter gets to say that it failed.
const START_WAIT: Duration = Duration::from_secs(2);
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

/// Opens `target`, by name, address or path, as a double click would.
pub fn open(target: &str) -> Result<Launched, String> {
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

/// Runs `typed` as a command in a shell, as Win+R does.
pub fn run_typed(typed: &str) -> Result<Launched, String> {
    let first = typed.split_whitespace().next();
    let names = first.and_then(desktop::file_name).into_iter().collect();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", typed]);
    start(command, names)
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

/// The modifiers that with V paste into a window of the class `class`.
pub fn paste_keys(class: &str) -> Result<&'static [u16], String> {
    let class = class.to_lowercase();
    if NO_PASTE.contains(&class.as_str()) {
        Err(CANNOT_PASTE.to_owned())
    } else if TERMINALS.contains(&class.as_str()) {
        Ok(&[0x11, 0x10])
    } else {
        Ok(&[0x11])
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
