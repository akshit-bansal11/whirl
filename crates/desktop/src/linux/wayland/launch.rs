//! What running an action needs of a Wayland desktop. Opening and starting is as everywhere;
//! windows, keys and the clipboard are not there yet, and each says so.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use whirl_app::run::{Launch, Launched, NOT_HERE};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;

use crate::linux::open::{open_named, open_path, start, start_entry};
use crate::linux::{desktop, portal, system};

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

    fn window_of(&self, _program: &str) -> Result<Option<isize>, String> {
        Ok(None)
    }

    fn focus(&self, _window: isize) -> Result<bool, String> {
        Ok(false)
    }

    fn foreground(&self) -> Result<isize, String> {
        Ok(0)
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

    fn send_keys(&self, _chords: &[Chord], _expected: isize) -> Result<(), String> {
        not_here()
    }

    fn paste(&self, _text: &str, _expected: isize) -> Result<(), String> {
        not_here()
    }

    fn set_clipboard(&self, _text: &str) -> Result<(), String> {
        not_here()
    }
}
