//! The Linux app: one process, one window for the wheel, an item in the tray where there is one.
//! What no display system decides is here; each one has a folder of its own.

mod desktop;
mod display;
mod files;
mod keys;
mod launched;
mod open;
mod portal;
mod remote;
mod run;
mod secret;
// The state of the window's controls is only tested until the window is there to draw it.
#[cfg(any(test, feature = "e2e"))]
mod settings {
    #[cfg(feature = "e2e")]
    pub mod app;
    #[cfg(test)]
    mod field;
    #[cfg(test)]
    mod widgets;
}
mod shell;
mod shortcuts;
mod sys;
mod system;
mod tray;
mod ui;
mod wayland;
mod x11;

use std::fs;
use std::path::Path;

use whirl_app::{logfile, places};
use whirl_core::store;

use crate::single::{self, Word};

/// Held while the program runs, so that only one copy does. `None` when another holds it.
fn lock(data: &Path) -> Option<fs::File> {
    fs::create_dir_all(data).ok()?;
    let file = fs::File::create(data.join("whirl.lock")).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub fn run() {
    let var = std::env::var_os;
    let Some(places) = places::linux(var("XDG_CONFIG_HOME"), var("XDG_DATA_HOME"), var("HOME"))
    else {
        std::process::exit(1);
    };
    let asked = |name: &str| std::env::args_os().any(|arg| arg == name);
    let word = if asked("--release") {
        Word::Release
    } else if asked("--open") {
        Word::Open
    } else {
        Word::Settings
    };
    logfile::init(&places.data);
    let socket = single::path(var("XDG_RUNTIME_DIR"), &places.data);
    let Some(_lock) = lock(&places.data) else {
        tracing::info!("already running");
        if single::ask(&socket, word).is_err() {
            tracing::warn!("the running copy did not answer");
        }
        return;
    };
    // Nothing is held open that a release could let go.
    if word == Word::Release {
        return;
    }
    let loaded = store::load(&places.config);
    // The reason can quote the file, so only the fact is logged.
    if loaded.problem.is_some() {
        tracing::warn!("config problem");
    }
    let config = places.config.clone();
    files::set_places(places);
    run::run(
        loaded,
        config,
        socket,
        asked("--settings"),
        word == Word::Open,
    );
}
