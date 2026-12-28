//! The global shortcut that opens and closes the wheel.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{tray, wheel};

const DEBOUNCE: Duration = Duration::from_millis(250);

/// The shortcut Windows really holds for Whirl. It differs from the config's after a failure.
static REGISTERED: Mutex<Option<String>> = Mutex::new(None);

pub fn registered() -> Option<String> {
    REGISTERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn record(hotkey: Option<String>) {
    *REGISTERED.lock().unwrap_or_else(PoisonError::into_inner) = hotkey;
}

/// What a save has to do about the shortcut.
#[derive(Debug, PartialEq)]
pub enum Claim {
    /// It is registered already.
    Keep,
    /// A new one: the save fails without it.
    Must,
    /// The stored one that failed before: tried again, and other edits are saved either way.
    Try,
}

pub fn needed(registered: Option<&str>, stored: &str, new: &str) -> Claim {
    if registered == Some(new) {
        Claim::Keep
    } else if new != stored {
        Claim::Must
    } else {
        Claim::Try
    }
}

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
    let claimed = claimed(hotkey, shortcuts.is_registered(hotkey), || {
        shortcuts.register(hotkey).map_err(|e| {
            tracing::warn!("hotkey unavailable: {e}");
        })
    })?;
    if claimed {
        // A failure at startup may have left its message on the tray.
        tray::set_tooltip(app, "Whirl");
    }
    Ok(claimed)
}

/// Records `hotkey` as the one held, whether it already was registered or `register` does it now.
fn claimed(
    hotkey: &str,
    already: bool,
    register: impl FnOnce() -> Result<(), ()>,
) -> Result<bool, ()> {
    if !already {
        register()?;
    }
    record(Some(hotkey.to_owned()));
    Ok(!already)
}

pub fn release(app: &AppHandle, hotkey: &str) {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(hotkey)
        && let Err(e) = shortcuts.unregister(hotkey)
    {
        tracing::warn!("hotkey not released: {e}");
    }
    if registered().as_deref() == Some(hotkey) {
        record(None);
    }
}

pub fn register(app: &AppHandle, hotkey: &str) {
    let done = app.global_shortcut().register(hotkey);
    if done.is_ok() {
        record(Some(hotkey.to_owned()));
    }
    if let Err(e) = done {
        tracing::warn!("hotkey unavailable: {e}");
        let name = hotkey.replace("Key", "").replace("Digit", "");
        tray::set_tooltip(app, &format!("Whirl: shortcut {name} is not available"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claim_records_a_shortcut_that_was_registered_already() {
        assert_eq!(claimed("Alt+KeyJ", true, || Err(())), Ok(false));
        assert_eq!(registered().as_deref(), Some("Alt+KeyJ"));
        assert_eq!(claimed("Alt+KeyK", false, || Err(())), Err(()));
        assert_eq!(registered().as_deref(), Some("Alt+KeyJ"));
        record(None);
    }

    #[test]
    fn a_save_compares_with_what_is_really_registered() {
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyQ"),
            Claim::Keep
        );
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyW"),
            Claim::Must
        );
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyQ"), Claim::Try);
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyW"), Claim::Must);
    }
}
