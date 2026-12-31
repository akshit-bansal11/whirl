//! Escape for a wheel or note that is on screen without the keyboard. The key is only read, never
//! taken: the program in front still gets it. No hook and no hotkey.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

pub use whirl_app::escape::Watch;

/// Whether Escape is down now, and whether it was pressed since the last call.
pub fn key() -> (bool, bool) {
    // SAFETY: only reads the keyboard state.
    let state = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) };
    (state < 0, state & 1 != 0)
}
