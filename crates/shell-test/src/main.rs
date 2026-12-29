//! The shell alone, for CI: it logs what the real app would do.
//! `--busy` and `--stuck` pretend a conversion runs, ending or not ending when cancelled,
//! for the tests of a shutdown.
//! `--cycle` starts and quits the shell repeatedly and fails if handles pile up.
//! `--autostart on|off|status` drives "Start with Windows".

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "../../../src-tauri/src/autostart.rs"]
mod autostart;
#[cfg(windows)]
#[path = "../../../src-tauri/src/logfile.rs"]
mod logfile;
#[cfg(windows)]
mod program;
#[cfg(windows)]
#[path = "../../../src-tauri/src/shell_autostart.rs"]
mod shell_autostart;
#[cfg(windows)]
#[path = "../../../src-tauri/src/shell_hotkey.rs"]
mod shell_hotkey;
#[cfg(windows)]
#[path = "../../../src-tauri/src/shell_instance.rs"]
mod shell_instance;
#[cfg(windows)]
#[path = "../../../src-tauri/src/shell_tray.rs"]
mod shell_tray;
#[cfg(windows)]
#[path = "../../../src-tauri/src/shell_window.rs"]
mod shell_window;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    program::main()
}

#[cfg(not(windows))]
fn main() {}
