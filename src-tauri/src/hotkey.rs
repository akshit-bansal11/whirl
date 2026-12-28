//! The global shortcut that opens and closes the wheel.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{tray, wheel};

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

pub fn register(app: &AppHandle, hotkey: &str) {
    if let Err(e) = app.global_shortcut().register(hotkey) {
        tracing::warn!("hotkey unavailable: {e}");
        let name = hotkey.replace("Key", "");
        tray::set_tooltip(app, &format!("Whirl: shortcut {name} is not available"));
    }
}
