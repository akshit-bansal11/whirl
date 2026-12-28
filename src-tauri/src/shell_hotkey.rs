//! The global shortcut, through `RegisterHotKey`. Windows ties it to the shell window, so other
//! threads reach it with a message.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use whirl_core::keys::accelerator;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_APP};

use crate::{shell_tray, shell_window};

const DEBOUNCE: Duration = Duration::from_millis(250);
pub const REGISTER: u32 = WM_APP + 2;
pub const UNREGISTER: u32 = WM_APP + 3;

/// What Windows holds for us: the id, and the flags and key behind it.
struct Held {
    id: i32,
    chord: (u32, u16),
}

struct State {
    held: Vec<Held>,
    next: i32,
    /// The shortcut as written. It differs from the config's after a failure.
    registered: Option<String>,
    last: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    held: Vec::new(),
    next: 1,
    registered: None,
    last: None,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn registered() -> Option<String> {
    state().registered.clone()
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

fn send(message: u32, id: i32, chord: (u32, u16)) -> bool {
    let Some(window) = shell_window::handle() else {
        return false;
    };
    let packed = (chord.0 as isize) | ((chord.1 as isize) << 16);
    // SAFETY: our own window; both values are plain numbers.
    let result = unsafe {
        SendMessageW(
            window,
            message,
            Some(WPARAM(id as usize)),
            Some(LPARAM(packed)),
        )
    };
    result.0 != 0
}

/// The window's side of [`send`].
pub fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = wparam.0 as i32;
    let done = if message == REGISTER {
        let mods = HOT_KEY_MODIFIERS((lparam.0 & 0xFFFF) as u32) | MOD_NOREPEAT;
        let vk = ((lparam.0 >> 16) & 0xFFFF) as u32;
        // SAFETY: called on the thread that owns `window`.
        unsafe { RegisterHotKey(Some(window), id, mods, vk) }
    } else {
        // SAFETY: as above.
        unsafe { UnregisterHotKey(Some(window), id) }
    };
    if let Err(e) = &done {
        tracing::warn!("hotkey: {e}");
    }
    LRESULT(isize::from(done.is_ok()))
}

/// Registers `hotkey` if it is not yet. `Ok(true)` means this call did it.
pub fn claim(hotkey: &str) -> Result<bool, ()> {
    let chord = accelerator(hotkey).map_err(|e| {
        tracing::warn!("hotkey unavailable: {e}");
    })?;
    let id = {
        let mut state = state();
        if state.held.iter().any(|h| h.chord == chord) {
            return Ok(false);
        }
        state.next += 1;
        state.next
    };
    // Not under the lock: the window's thread may be waiting for it.
    if !send(REGISTER, id, chord) {
        return Err(());
    }
    {
        let mut state = state();
        state.held.push(Held { id, chord });
        state.registered = Some(hotkey.to_owned());
    }
    // A failure at startup may have left its message on the tray.
    shell_tray::set_tooltip("Whirl");
    Ok(true)
}

pub fn release(hotkey: &str) {
    let Ok(chord) = accelerator(hotkey) else {
        return;
    };
    let held = state().held.iter().find(|h| h.chord == chord).map(|h| h.id);
    if let Some(id) = held
        && send(UNREGISTER, id, chord)
    {
        state().held.retain(|h| h.id != id);
    }
    let mut state = state();
    if state.registered.as_deref() == Some(hotkey) {
        state.registered = None;
    }
}

/// The shortcut at startup: a failure is told on the tray.
pub fn register(hotkey: &str) {
    if claim(hotkey).is_err() {
        let name = hotkey.replace("Key", "").replace("Digit", "");
        shell_tray::set_tooltip(&format!("Whirl: shortcut {name} is not available"));
    }
}

/// Whether a press counts, or follows the last one too closely.
pub fn pressed() -> bool {
    let now = Instant::now();
    let previous = state().last.replace(now);
    previous.is_none_or(|p| now.duration_since(p) >= DEBOUNCE)
}

/// Forgets everything when the window goes, which takes its shortcuts with it.
pub fn forget() {
    let mut state = state();
    state.held.clear();
    state.registered = None;
}

#[cfg(test)]
mod tests {
    use super::*;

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
