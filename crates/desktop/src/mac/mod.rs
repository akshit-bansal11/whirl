//! The macOS app: one process in the menu bar, one panel for the wheel. All of it that touches
//! the screen runs on the main thread.

mod access;
mod ax;
mod contrast;
mod drag;
mod files;
mod hotkey;
mod input;
mod launch;
mod launched;
mod panel;
mod picker;
#[cfg(feature = "e2e")]
mod settings {
    pub mod app;
    mod login;
}
mod shell;
mod sys;
mod system;
mod tray;
mod ui;

use std::fs;
use std::os::fd::AsRawFd;
use std::path::Path;

use objc2::{class, msg_send};
use whirl_app::{converter, logfile, places, video};
use whirl_core::store;

use self::sys::{Id, on_main};
use crate::single;

/// Held while the program runs, so that only one copy does. `None` when another holds it.
fn lock(data: &Path) -> Option<fs::File> {
    fs::create_dir_all(data).ok()?;
    let file = fs::File::create(data.join("whirl.lock")).ok()?;
    // SAFETY: a lock on a file that is open for as long as the value lives.
    let held = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    held.then_some(file)
}

pub fn run() {
    let Some(places) = places::macos(std::env::var_os("HOME")) else {
        std::process::exit(1);
    };
    logfile::init(&places.data);
    let socket = single::path(None, &places.data);
    let Some(_lock) = lock(&places.data) else {
        tracing::info!("already running");
        if single::ask(&socket, single::Word::Settings).is_err() {
            tracing::warn!("the running copy did not answer");
        }
        return;
    };
    // SAFETY: the shared application, made and set up on the main thread. An accessory has no
    // icon in the Dock and no menu of its own.
    let application: Id = unsafe {
        let application: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![application, setActivationPolicy: 1isize];
        application
    };
    let loaded = store::load(&places.config);
    // The reason can quote the file, so only the fact is logged.
    if loaded.problem.is_some() {
        tracing::warn!("config problem");
    }
    let hotkey = loaded.config.hotkey.clone();
    files::set_places(places);
    let app = shell::new(loaded);
    // Before the shortcut, so that a press with a file held finds the drop target.
    ui::init(&app);
    tray::create(&app);
    hotkey::install(&app);
    let asking = app.clone();
    // The shortcut is the system's own here, so only the settings are asked for this way.
    let asked = move |word| {
        if word == single::Word::Settings {
            asking.post(|app| app.host().open_settings());
        }
    };
    if single::listen(&socket, asked).is_err() {
        tracing::warn!("a second start cannot open the settings");
    }
    if std::env::args_os().any(|arg| arg == "--settings") {
        // Once the loop runs, which the wheel that answers needs.
        on_main(|| {
            if let Some(app) = ui::app() {
                app.host().open_settings();
            }
        });
    }
    if let Err(why) = hotkey::claim(&hotkey) {
        tracing::warn!("shortcut not registered");
        let text = format!("{why}. Open Whirl from its menu bar item.");
        app.post(move |app| whirl_app::session::notify(app, text));
    }
    converter::sweep_leftovers(files::Mac);
    video::sweep_asks();
    tracing::info!("accessibility trusted={}", access::trusted());
    tracing::info!("ready");
    // SAFETY: the loop of the application, on the main thread. It ends with the process.
    unsafe {
        let _: () = msg_send![application, run];
    }
}
