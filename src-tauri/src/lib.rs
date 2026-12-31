//! Whirl shell: one tray process. The wheel is a native window (`wheel::create`).

// What the user typed can be a command or a path: it is logged by name only, never printed.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod addons;
pub mod auto_icons;
mod autostart;
mod clip;
mod context;
pub mod converter;
mod drag;
mod drop_target;
mod escape;
mod input;
mod launched;
pub mod own_icons;
mod paint;
mod run;
mod settings;
mod settings_ui;
pub mod shell;
mod shell_autostart;
mod shell_hotkey;
mod shell_instance;
mod shell_tray;
mod shell_window;
mod ui;
mod uia;
mod video;
mod wheel;
mod window;

pub(crate) use whirl_app::{icons, library_icons, logfile, motion, svg};

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use index_apps::com::ComGuard;
use index_apps::launch::open_path;
use whirl_core::defaults::defaults;
use whirl_core::store::{self, Loaded};

use crate::shell_tray::Command;

/// The state of the running program, for what the tray and the wheel ask of it.
static STATE: OnceLock<wheel::AppState> = OnceLock::new();

/// `%APPDATA%\Whirl`, where the config and the logs live.
fn data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Whirl"))
}

fn load_config() -> Loaded {
    let loaded = data_dir().map_or_else(
        || Loaded {
            config: defaults(),
            problem: None,
            bytes: None,
        },
        |dir| store::load(&dir),
    );
    // The reason can quote the file, so only the fact is logged.
    if loaded.problem.is_some() {
        tracing::warn!("config problem");
    }
    loaded
}

/// What the wheel asks of the program around it.
struct Shell;

impl wheel::Host for Shell {
    fn set_tooltip(&self, text: &str) {
        shell_tray::set_tooltip(text);
    }

    fn set_converting(&self, converting: bool) {
        shell_tray::set_converting(converting);
    }

    fn set_undo(&self, available: bool) {
        shell_tray::set_undo(available);
    }

    fn open_settings(&self) {
        if let Some(state) = STATE.get() {
            settings::open(state);
        }
    }

    fn open_addons(&self) {
        if let Some(state) = STATE.get() {
            settings::open_addons(state);
        }
    }

    fn set_quitting(&self, quitting: bool) {
        shell_window::set_quitting(quitting);
    }

    fn quit(&self) {
        shell_window::exit();
    }
}

/// Off the main thread, because opening blocks.
fn show(path: &Path) {
    let path = path.to_owned();
    std::thread::spawn(move || {
        // The errors hold the path, so only the fact is logged.
        let opened = ComGuard::new().is_ok_and(|_com| open_path(&path).is_ok());
        if !opened {
            tracing::warn!("licences did not open");
        }
    });
}

fn on_command(command: Command) {
    let Some(state) = STATE.get() else {
        return;
    };
    match command {
        Command::Open => wheel::open(state),
        Command::Hotkey => wheel::press(state),
        Command::Settings => settings::open(state),
        Command::Cancel => wheel::converting::cancel(state),
        Command::Undo => wheel::converting::undo(state),
        Command::Licences => {
            if let Some(path) = shell_tray::notices() {
                show(&path);
            }
        }
        Command::Quit => {
            // A second Quit leaves the first one to finish, and the settings to be saved.
            if state.quitting() {
                return;
            }
            state.set_quitting(true);
            // Off this thread: a last save may need it for the shortcut.
            let state = state.clone();
            std::thread::spawn(move || {
                // Not while there is an edit the person still wants to fix. The wheel belongs to
                // the main thread.
                if settings_ui::close() {
                    state.post(wheel::converting::quit);
                } else {
                    state.post(|app| app.set_quitting(false));
                }
            });
        }
    }
}

/// Once the tray icon is there. False when there can be no wheel.
fn start() -> bool {
    // Loading writes the defaults when there is no file.
    let created = data_dir().is_some_and(|dir| !dir.join("config.json").exists());
    let loaded = load_config();
    let hotkey = loaded.config.hotkey.clone();
    let state = STATE.get_or_init(|| wheel::new(loaded, Box::new(Shell)));
    // Before the shortcut, so that a press with a file held finds the drop target.
    if let Err(e) = wheel::create(state) {
        tracing::error!("no wheel window: {e}");
        return false;
    }
    shell_hotkey::register(&hotkey);
    converter::sweep_leftovers();
    video::sweep_asks();
    // What a download left when Whirl or the PC died.
    if let Some(dir) = addons::folder() {
        whirl_core::addons::sweep(&dir);
    }
    auto_icons::start(state, created);
    tracing::info!("ready");
    #[cfg(feature = "e2e")]
    if std::env::args().any(|arg| arg == "--settings") {
        settings::open(state);
    }
    true
}

pub fn run() {
    if let Some(dir) = data_dir() {
        logfile::init(&dir);
    }
    let Some(_instance) = shell_instance::claim() else {
        return;
    };
    let mut started = false;
    let done = shell_window::run(on_command, || {
        started = start();
        if !started {
            shell_window::exit();
        }
    });
    if let Err(e) = &done {
        tracing::error!("run failed: {e}");
    }
    if done.is_err() || !started {
        std::process::exit(1);
    }
}
