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

/// Registers `hotkey` if it is not yet. `Ok(true)` means this call did it.
pub fn claim(app: &AppHandle, hotkey: &str) -> Result<bool, ()> {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(hotkey) {
        return Ok(false);
    }
    shortcuts.register(hotkey).map_err(|e| {
        tracing::warn!("hotkey unavailable: {e}");
    })?;
    // A failure at startup may have left its message on the tray.
    tray::set_tooltip(app, "Whirl");
    Ok(true)
}

pub fn release(app: &AppHandle, hotkey: &str) {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(hotkey)
        && let Err(e) = shortcuts.unregister(hotkey)
    {
        tracing::warn!("hotkey not released: {e}");
    }
}

pub fn register(app: &AppHandle, hotkey: &str) {
    if let Err(e) = app.global_shortcut().register(hotkey) {
        tracing::warn!("hotkey unavailable: {e}");
        let name = hotkey.replace("Key", "").replace("Digit", "");
        tray::set_tooltip(app, &format!("Whirl: shortcut {name} is not available"));
    }
}
