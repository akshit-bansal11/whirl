use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use whirl_app::logfile;
use whirl_app::settings::needed;
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
};

use crate::shell_tray::Command;
use crate::{shell_autostart, shell_hotkey, shell_instance, shell_tray, shell_window};

const HOTKEY: &str = "Alt+KeyQ";
const SPARE: &str = "Ctrl+Alt+F24";
/// Held by the test script, so claiming it fails.
const TAKEN: &str = "Ctrl+Alt+F23";

pub fn main() -> ExitCode {
    if let Some(data) = std::env::var_os("APPDATA") {
        logfile::init(&PathBuf::from(data).join("Whirl"));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--autostart", what] => autostart(what),
        ["--cycle"] => cycle(),
        _ => {
            let Some(_instance) = shell_instance::claim() else {
                return ExitCode::SUCCESS;
            };
            run(&args)
        }
    }
}

fn autostart(what: &str) -> ExitCode {
    let Ok(exe) = std::env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let done = match what {
        "status" => {
            // The exit code is the answer: this program has no console.
            return ExitCode::from(u8::from(!shell_autostart::enabled("Whirl")));
        }
        on => shell_autostart::set("Whirl", &exe, on == "on"),
    };
    done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS)
}

fn run(args: &[&str]) -> ExitCode {
    let (busy, stuck) = (args.contains(&"--busy"), args.contains(&"--stuck"));
    let slow = args.contains(&"--slow-quit");
    let (swap, late) = (args.contains(&"--swap"), args.contains(&"--late"));
    shell_tray::set_converting(busy || stuck);
    shell_tray::set_undo(false);
    let result = shell_window::run(
        move |command| {
            tracing::info!("event {command:?}");
            match command {
                Command::Cancel if !stuck => {
                    thread::spawn(|| {
                        thread::sleep(Duration::from_secs(1));
                        shell_tray::set_converting(false);
                    });
                }
                Command::Quit if slow => {
                    shell_window::set_quitting(true);
                    thread::spawn(|| {
                        thread::sleep(Duration::from_secs(2));
                        shell_window::exit();
                    });
                }
                Command::Quit => shell_window::exit(),
                _ => {}
            }
        },
        move || {
            // A second shortcut taken and given back first: the last claim is the one remembered.
            let spare = shell_hotkey::claim(SPARE);
            let _ = shell_hotkey::release(SPARE);
            shell_hotkey::register(HOTKEY);
            let held = shell_hotkey::registered();
            let next = needed(held.as_deref(), HOTKEY, SPARE);
            tracing::info!(
                "ready held={held:?} spare={spare:?} next={next:?} notices={}",
                shell_tray::notices().is_some()
            );
            if swap {
                let next = shell_hotkey::claim(SPARE);
                let taken = shell_hotkey::claim(TAKEN);
                let held = shell_hotkey::registered();
                tracing::info!("swap next={next:?} taken={taken:?} held={held:?}");
            }
            if late {
                // This thread serves no messages while it waits, so the request times out.
                let asked = thread::spawn(|| shell_hotkey::claim(SPARE)).join();
                tracing::info!("late={asked:?}");
            }
        },
    );
    match result {
        Ok(()) => {
            tracing::info!("quit");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!("run failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Handles, USER objects and GDI objects of this process.
fn held() -> (u32, u32, u32) {
    let mut handles = 0;
    // SAFETY: the pseudo handle of this process; `handles` outlives the call.
    unsafe {
        let process = GetCurrentProcess();
        if GetProcessHandleCount(process, &mut handles).is_err() {
            handles = u32::MAX;
        }
        (
            handles,
            GetGuiResources(process, GR_USEROBJECTS),
            GetGuiResources(process, GR_GDIOBJECTS),
        )
    }
}

fn once() -> bool {
    let done = shell_window::run(
        |_| {},
        || {
            shell_hotkey::register(HOTKEY);
            shell_window::exit();
        },
    );
    done.is_ok()
}

fn cycle() -> ExitCode {
    // The first rounds load libraries and start system threads, which stay.
    let mut ok = (0..3).all(|_| once());
    let before = held();
    ok &= (0..30).all(|_| once());
    let after = held();
    tracing::info!("cycle before={before:?} after={after:?}");
    // Thirty rounds: one leaked object a round would show. Handles vary a little by themselves.
    let kept = after.0 < before.0 + 20 && after.1 <= before.1 + 2 && after.2 <= before.2 + 2;
    if ok && kept {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
