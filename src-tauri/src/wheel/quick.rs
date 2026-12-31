//! Quick mode: the wheel stays while the shortcut is held, and letting go picks. The keys are
//! only read, and only while such a wheel is open. No hook.

use std::sync::atomic::Ordering;
use std::thread;

use whirl_app::quick::{Keys, LIMIT, POLL, Released, read, released, wait};
use whirl_core::keys::{all_down, any_down};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
    OpenInputDesktop, UOI_NAME,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};

pub use whirl_app::quick::Quick;

use super::{AppState, close, current, lock};
use crate::{drag, ui, window};

/// The hotkey id, on the wheel window, of Escape pressed with the shortcut's modifiers.
pub const ESCAPE: i32 = 2;

fn down(vk: u16) -> bool {
    // SAFETY: only reads the keyboard state.
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// With the modifiers down, Escape is a shortcut of Windows that switches windows. It is taken
/// for as long as the wheel is held. On the wheel's thread.
fn take_escape(mods: u32, on: bool) {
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
fn input_desktop() -> Option<String> {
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


/// Holds the wheel `session` open while `chord` is held. Keys already up let go at once.
pub fn arm(app: &AppState, session: u32, chord: (u32, u16)) {
    disarm(app);
    *lock(&app.quick) = Some(Quick { session, chord });
    take_escape(chord.0, true);
    let app = app.clone();
    thread::spawn(move || {
        while lock(&app.quick)
            .as_ref()
            .is_some_and(|q| q.session == session)
        {
            let keys = read(chord, down(0x5B) || down(0x5C), all_down(chord, down));
            if keys != Keys::Held {
                app.post(move |app| {
                    // Not the wheel that was opened since.
                    if current(app) == Some(session) {
                        if keys == Keys::System && !drag::active() {
                            close(app, "release");
                        } else {
                            let_go(app);
                        }
                    }
                });
                return;
            }
            thread::sleep(POLL);
        }
    });
}

/// The shortcut of the open wheel, if it is held open by it.
pub fn chord(app: &AppState) -> Option<(u32, u16)> {
    let quick = (*lock(&app.quick))?;
    quick.chord_of(current(app))
}

/// The wheel now stays until something closes it.
pub fn disarm(app: &AppState) -> Option<(u32, u16)> {
    let chord = lock(&app.quick).take()?.chord;
    take_escape(chord.0, false);
    Some(chord)
}

/// A key was released on the wheel: quicker than the watch, and in order with the mouse.
pub fn key_up(app: &AppState) {
    if chord(app).is_some_and(|chord| !all_down(chord, down)) {
        let_go(app);
    }
}

fn let_go(app: &AppState) {
    if chord(app).is_none() {
        return;
    }
    let dragging = drag::active();
    // The desktop is only asked for when it counts.
    let own = !dragging && input_desktop().as_deref() == Some("Default");
    match released(dragging, own, window::foreground(), window::handle()) {
        Released::Stays => {}
        Released::Picks => ui::let_go(),
        Released::Away => close(app, "away"),
    }
    // A wheel that stays is not let go of twice.
    disarm(app);
}

/// Waits, not for ever, until no key of the shortcut is down. False when they stayed down, or
/// another wheel than the `opened`th one has opened since.
pub fn wait_up(app: &AppState, chord: (u32, u16), opened: u32) -> bool {
    let another = || app.next.load(Ordering::Relaxed) != opened;
    wait(|| any_down(chord, down), another, LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wheel::fake;

    #[test]
    fn only_the_open_wheel_is_held_by_the_shortcut() {
        let app = fake::app();
        *lock(&app.quick) = Some(Quick {
            session: 2,
            chord: (1, 0x51),
        });
        assert_eq!(chord(&app), None);
        *lock(&app.quick) = Some(Quick {
            session: 1,
            chord: (1, 0x51),
        });
        assert_eq!(chord(&app), Some((1, 0x51)));
        close(&app, "test");
        assert!(lock(&app.quick).is_none());
    }
}
