//! Quick mode: the wheel stays while the shortcut is held, and letting go picks. The keys are
//! only read, and only while such a wheel is open. No hook.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::keys::{all_down, any_down};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
    OpenInputDesktop, UOI_NAME,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};

use super::{AppState, close, current, lock};
use crate::{drag, ui, window};

/// The hotkey id, on the wheel window, of Escape pressed with the shortcut's modifiers.
pub const ESCAPE: i32 = 2;

const POLL: Duration = Duration::from_millis(30);
/// The longest an action waits for the shortcut to be let go.
const LIMIT: Duration = Duration::from_millis(1500);

/// The wheel the shortcut holds open.
pub struct Quick {
    session: u32,
    chord: (u32, u16),
}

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

/// Keys that read as up only mean a release on the user's own desktop, with the wheel in front.
fn may_pick(desktop: Option<&str>, front: isize, wheel: Option<isize>) -> bool {
    desktop == Some("Default") && wheel.is_none_or(|wheel| wheel == front)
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
            // Win pressed on top of the shortcut is meant for Windows.
            let win = chord.0 & 0x8 == 0 && (down(0x5B) || down(0x5C));
            if win || !all_down(chord, down) {
                app.post(move |app| {
                    // Not the wheel that was opened since.
                    if current(app) == Some(session) {
                        if win && !drag::active() {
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
    let (session, chord) = lock(&app.quick).as_ref().map(|q| (q.session, q.chord))?;
    (current(app) == Some(session)).then_some(chord)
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
    // While a file is carried the wheel stays: hiding it would drop the file on what is behind.
    if !drag::active() {
        let front = window::foreground();
        if may_pick(input_desktop().as_deref(), front, window::handle()) {
            ui::let_go();
        } else {
            close(app, "away");
        }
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

fn wait(held: impl Fn() -> bool, another: impl Fn() -> bool, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    loop {
        if another() {
            return false;
        }
        if !held() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(POLL / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wheel::fake;

    #[test]
    fn keys_up_on_another_desktop_or_in_front_of_another_program_pick_nothing() {
        assert!(may_pick(Some("Default"), 5, Some(5)));
        assert!(may_pick(Some("Default"), 5, None));
        assert!(!may_pick(Some("Winlogon"), 5, Some(5)));
        assert!(!may_pick(None, 5, Some(5)));
        assert!(!may_pick(Some("Default"), 0, Some(5)));
        assert!(!may_pick(Some("Default"), 6, Some(5)));
    }

    #[test]
    fn a_wait_fails_while_the_keys_stay_down_or_another_wheel_opens() {
        let limit = Duration::from_millis(50);
        assert!(wait(|| false, || false, limit));
        assert!(!wait(|| true, || false, limit));
        assert!(!wait(|| false, || true, limit));
        let began = Instant::now();
        assert!(!wait(|| true, || true, LIMIT));
        assert!(began.elapsed() < LIMIT);
    }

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
