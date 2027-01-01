//! What Quick mode asks of Windows. Its rules are in `whirl_app::session::quick`. The keys are
//! only read, and only while such a wheel is open. No hook.

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
    OpenInputDesktop, UOI_NAME,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};

pub use whirl_app::session::quick::{chord, disarm, key_up};

use crate::window;

/// The hotkey id, on the wheel window, of Escape pressed with the shortcut's modifiers.
pub const ESCAPE: i32 = 2;

pub(super) fn down(vk: u16) -> bool {
    // SAFETY: only reads the keyboard state.
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// With the modifiers down, Escape is a shortcut of Windows that switches windows. It is taken
/// for as long as the wheel is held. On the wheel's thread.
pub(super) fn take_escape(mods: u32, on: bool) {
    let Some(hwnd) = window::handle().map(|hwnd| HWND(hwnd as *mut _)) else {
        return;
    };
    if on {
        let mods = HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT;
        // SAFETY: registers a hotkey of our own window.
        let taken = unsafe { RegisterHotKey(Some(hwnd), ESCAPE, mods, u32::from(VK_ESCAPE.0)) };
        if let Err(e) = taken {
            tracing::warn!("escape unavailable: {e}");
        }
    } else {
        // SAFETY: as above. It fails when nothing was taken.
        let _ = unsafe { UnregisterHotKey(Some(hwnd), ESCAPE) };
    }
}

/// The name of the desktop that gets the input. `None` when it may not be opened, as on the
/// lock screen, a UAC prompt and Ctrl+Alt+Del.
pub(super) fn input_desktop() -> Option<String> {
    let mut name = [0u16; 64];
    // SAFETY: the handle is closed here, and `name` is as long as the length passed says.
    let read = unsafe {
        let desktop =
            OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).ok()?;
        let read = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        );
        let _ = CloseDesktop(desktop);
        read
    };
    read.ok()?;
    name.split(|&c| c == 0).next().map(String::from_utf16_lossy)
}
