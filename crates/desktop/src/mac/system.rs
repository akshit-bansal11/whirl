//! The system commands and typed commands, done by macOS's own tools, which need no permission
//! of Whirl's. The media keys are in `input`.

use std::ffi::{CStr, c_int, c_void};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::run::{Launched, NOT_HERE};
use whirl_core::config::SystemCommand;

use super::input::{self, Media};
use super::launch;
use super::sys::on_main;
use super::ui;

const REFUSED: &str = "macOS would not do it";
const MUTE: &str = "set volume output muted not (output muted of (get volume settings))";
const RESTART: &str = "tell application \"loginwindow\" to «event aevtrest»";
const SHUT_DOWN: &str = "tell application \"loginwindow\" to «event aevtshut»";
/// How long a typed command gets to say that it failed.
const START_WAIT: Duration = Duration::from_secs(2);

/// What a tool wrote, when it ended well.
fn output(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| REFUSED.to_owned())?;
    if !output.status.success() {
        return Err(REFUSED.to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn script(script: &str) -> Result<(), String> {
    output("/usr/bin/osascript", &["-e", script]).map(drop)
}

/// The device of the Wi-Fi port, as `networksetup -listallhardwareports` writes the ports.
fn wifi_device(ports: &str) -> Option<&str> {
    ports
        .lines()
        .skip_while(|line| !matches!(*line, "Hardware Port: Wi-Fi" | "Hardware Port: AirPort"))
        .nth(1)?
        .strip_prefix("Device: ")
}

fn wifi() -> Result<(), String> {
    let tool = "/usr/sbin/networksetup";
    let ports = output(tool, &["-listallhardwareports"])?;
    let device = wifi_device(&ports).ok_or("No Wi-Fi adapter")?;
    let on = output(tool, &["-getairportpower", device])?
        .trim_end()
        .ends_with("On");
    let turn = if on { "off" } else { "on" };
    output(tool, &["-setairportpower", device, turn]).map(drop)
}

type LockNow = unsafe extern "C" fn() -> c_int;

/// macOS has no public call that locks the screen without a permission. This one of its login
/// framework is what Control+Command+Q does; a release without it gets a plain answer.
fn lock_call() -> Option<LockNow> {
    const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/login.framework/login";
    // SAFETY: both names end with a zero. The library stays loaded.
    let symbol = unsafe {
        let library = libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_LAZY);
        if library.is_null() {
            return None;
        }
        libc::dlsym(library, c"SACLockScreenImmediate".as_ptr())
    };
    // SAFETY: the function of that name takes nothing and returns a number.
    (!symbol.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, LockNow>(symbol) })
}

fn lock() -> Result<(), String> {
    let lock = lock_call().ok_or(NOT_HERE)?;
    // SAFETY: see `lock_call`.
    unsafe { lock() };
    Ok(())
}

pub fn run(command: SystemCommand) -> Result<(), String> {
    match command {
        SystemCommand::Lock => lock(),
        SystemCommand::Sleep => output("/usr/bin/pmset", &["sleepnow"]).map(drop),
        SystemCommand::Restart => script(RESTART),
        SystemCommand::ShutDown => script(SHUT_DOWN),
        SystemCommand::Mute => script(MUTE),
        SystemCommand::PlayPause => input::media(Media::PlayPause),
        SystemCommand::NextTrack => input::media(Media::Next),
        SystemCommand::PreviousTrack => input::media(Media::Previous),
        SystemCommand::Wifi => wifi(),
        // macOS keeps no history: what is on the clipboard is all of it.
        SystemCommand::ClearClipboardHistory => {
            launch::empty_clipboard();
            Ok(())
        }
        // Switching it needs a permission to steer another program.
        SystemCommand::DarkMode => {
            Err("Switch dark mode in System Settings, under Appearance".to_owned())
        }
        SystemCommand::WhirlSettings => {
            on_main(|| {
                if let Some(app) = ui::app() {
                    app.host().open_settings();
                }
            });
            Ok(())
        }

    }
}

/// Runs a typed command by the shell, and reports only what fails at once. The program is waited
/// for, so that none stays behind as a zombie.
/// `started` is told the process group of the command.
pub fn run_typed(typed: &str, started: impl FnOnce(i32)) -> Result<Launched, String> {
    let failed = || "The command failed".to_owned();
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", typed])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|_| failed())?;
    if let Ok(group) = i32::try_from(child.id()) {
        started(group);
    }
    let end = Instant::now() + START_WAIT;
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(Launched::Done),
            Ok(Some(_)) | Err(_) => return Err(failed()),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(Launched::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wifi_port_is_found_by_its_name() {
        let ports = "\nHardware Port: Ethernet\nDevice: en0\nEthernet Address: a\n\n\
                     Hardware Port: Wi-Fi\nDevice: en1\nEthernet Address: b\n";
        assert_eq!(wifi_device(ports), Some("en1"));
        assert_eq!(wifi_device("Hardware Port: Ethernet\nDevice: en0\n"), None);
    }

    /// Nothing is run: a lock or a restart would end the job.
    #[test]
    fn what_cannot_be_tried_is_there() {
        assert!(lock_call().is_some());
        let out = std::env::temp_dir().join(format!("whirl-{}.scpt", std::process::id()));
        let out = out.to_string_lossy();
        for script in [MUTE, RESTART, SHUT_DOWN] {
            assert!(
                output("/usr/bin/osacompile", &["-e", script, "-o", &out]).is_ok(),
                "{script}"
            );
        }
        let _ = std::fs::remove_file(&*out);
    }

    #[test]
    fn a_typed_command_that_fails_says_so() {
        assert_eq!(run_typed("true", drop), Ok(Launched::Done));
        assert!(run_typed("false", drop).is_err());
    }
}
