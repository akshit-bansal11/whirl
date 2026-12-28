//! Alt+Q opens and closes the wheel.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{tray, wheel};

const HOTKEY: &str = "Alt+KeyQ";
const DEBOUNCE: Duration = Duration::from_millis(250);

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let last: Mutex<Option<Instant>> = Mutex::new(None);
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, _shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let now = Instant::now();
            let previous = last
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(now);
            if previous.is_some_and(|p| now.duration_since(p) < DEBOUNCE) {
                return;
            }
            wheel::open(app);
        })
        .build()
}

pub fn register(app: &AppHandle) {
    if let Err(e) = app.global_shortcut().register(HOTKEY) {
        tracing::warn!("hotkey unavailable: {e}");
        tray::set_tooltip(app, "Whirl: shortcut Alt+Q is taken");
    }
}
