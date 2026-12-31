//! Quick mode in a session: the wheel stays while the shortcut is held, and letting go picks. The
//! keys are only read, and only while such a wheel is open.

use std::sync::atomic::Ordering;
use std::thread;

use whirl_core::keys::{all_down, any_down};

use super::{AppState, close, current, lock};
use crate::quick::{Keys, LIMIT, POLL, Quick, Released, read, released, wait};

/// Holds the wheel `session` open while `chord` is held. Keys already up let go at once.
pub(super) fn arm(app: &AppState, session: u32, chord: (u32, u16)) {
    disarm(app);
    *lock(&app.quick) = Some(Quick { session, chord });
    app.shell.take_escape(chord.0, true);
    let app = app.clone();
    thread::spawn(move || {
        while lock(&app.quick)
            .as_ref()
            .is_some_and(|q| q.session == session)
        {
            let down = |key| app.shell.is_down(key);
            let keys = read(chord, app.shell.system_down(), all_down(chord, down));
            if keys != Keys::Held {
                app.post(move |app| {
                    // Not the wheel that was opened since.
                    if current(app) == Some(session) {
                        if keys == Keys::System && !app.shell.dragging() {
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
    app.shell.take_escape(chord.0, false);
    Some(chord)
}

/// A key was released on the wheel: quicker than the watch, and in order with the mouse.
pub fn key_up(app: &AppState) {
    if chord(app).is_some_and(|chord| !all_down(chord, |key| app.shell.is_down(key))) {
        let_go(app);
    }
}

fn let_go(app: &AppState) {
    if chord(app).is_none() {
        return;
    }
    let shell = &app.shell;
    let dragging = shell.dragging();
    // The desktop is only asked for when it counts.
    let own = !dragging && shell.own_desktop();
    match released(dragging, own, shell.foreground(), shell.wheel()) {
        Released::Stays => {}
        Released::Picks => shell.let_go(),
        Released::Away => close(app, "away"),
    }
    // A wheel that stays is not let go of twice.
    disarm(app);
}

/// Waits, not for ever, until no key of the shortcut is down. False when they stayed down, or
/// another wheel than the `opened`th one has opened since.
pub(super) fn wait_up(app: &AppState, chord: (u32, u16), opened: u32) -> bool {
    let another = || app.next.load(Ordering::Relaxed) != opened;
    wait(
        || any_down(chord, |key| app.shell.is_down(key)),
        another,
        LIMIT,
    )
}
