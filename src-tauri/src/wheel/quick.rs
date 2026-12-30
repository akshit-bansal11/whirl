//! Quick mode: the wheel stays while the shortcut is held, and letting go picks. The keys are
//! only read, and only while such a wheel is open. No hook.

use std::thread;
use std::time::{Duration, Instant};

use whirl_core::keys::{all_down, any_down};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use super::{AppState, close, current, lock};
use crate::ui;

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

/// Holds the wheel `session` open while `chord` is held. Keys already up let go at once.
pub fn arm(app: &AppState, session: u32, chord: (u32, u16)) {
    *lock(&app.quick) = Some(Quick { session, chord });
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
                        if win {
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
pub fn disarm(app: &AppState) {
    lock(&app.quick).take();
}

/// A key was released on the wheel: quicker than the watch, and in order with the mouse.
pub fn key_up(app: &AppState) {
    if chord(app).is_some_and(|chord| !all_down(chord, down)) {
        let_go(app);
    }
}

fn let_go(app: &AppState) {
    if chord(app).is_some() {
        ui::let_go();
        // A note stays; it is not let go of twice.
        disarm(app);
    }
}

/// Waits, not for ever, until no key of the shortcut is down.
pub fn wait_up(chord: (u32, u16)) {
    let end = Instant::now() + LIMIT;
    while any_down(chord, down) && Instant::now() < end {
        thread::sleep(POLL / 2);
    }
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
