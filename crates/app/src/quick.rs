//! The rules of Quick mode: the wheel stays while the shortcut is held, and letting go picks.
//! Each system reads the keys.

use std::thread;
use std::time::{Duration, Instant};

/// How often the keys of the shortcut are read.
pub const POLL: Duration = Duration::from_millis(30);
/// The longest an action waits for the shortcut to be let go.
pub const LIMIT: Duration = Duration::from_millis(1500);

/// The wheel the shortcut holds open.
#[derive(Clone, Copy)]
pub struct Quick {
    pub session: u32,
    pub chord: (u32, u16),
}

impl Quick {
    /// The shortcut, if the open wheel is the one it holds.
    pub fn chord_of(self, open: Option<u32>) -> Option<(u32, u16)> {
        (open == Some(self.session)).then_some(self.chord)
    }
}

/// What a reading of the keys means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    Held,
    /// The system key was pressed on top of the shortcut: that is meant for the system.
    System,
    LetGo,
}

/// `system` is whether the system key (Win) is down, `held` whether the whole shortcut is.
pub fn read(chord: (u32, u16), system: bool, held: bool) -> Keys {
    if chord.0 & 0x8 == 0 && system {
        Keys::System
    } else if held {
        Keys::Held
    } else {
        Keys::LetGo
    }
}

/// What letting the shortcut go does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// While a file is carried the wheel stays: hiding it would drop the file on what is behind.
    Stays,
    Picks,
    /// The keys only seem up: nothing is picked and the wheel closes.
    Away,
}

/// Keys that read as up only mean a release on the user's own desktop (`own`), with the wheel in
/// front.
pub fn released(dragging: bool, own: bool, front: isize, wheel: Option<isize>) -> Released {
    if dragging {
        Released::Stays
    } else if own && wheel.is_none_or(|wheel| wheel == front) {
        Released::Picks
    } else {
        Released::Away
    }
}

/// Waits, not for ever, until no key of the shortcut is down. False when they stayed down, or
/// `another` wheel has opened since.
pub fn wait(held: impl Fn() -> bool, another: impl Fn() -> bool, limit: Duration) -> bool {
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

    #[test]
    fn keys_up_on_another_desktop_or_in_front_of_another_program_pick_nothing() {
        assert_eq!(released(false, true, 5, Some(5)), Released::Picks);
        assert_eq!(released(false, true, 5, None), Released::Picks);
        assert_eq!(released(false, false, 5, Some(5)), Released::Away);
        assert_eq!(released(false, true, 0, Some(5)), Released::Away);
        assert_eq!(released(false, true, 6, Some(5)), Released::Away);
        assert_eq!(released(true, false, 6, Some(5)), Released::Stays);
    }

    #[test]
    fn the_system_key_counts_only_on_top_of_the_shortcut() {
        assert_eq!(read((1, 0x51), false, true), Keys::Held);
        assert_eq!(read((1, 0x51), false, false), Keys::LetGo);
        assert_eq!(read((1, 0x51), true, true), Keys::System);
        assert_eq!(read((0x8, 0x51), true, true), Keys::Held);
    }

    #[test]
    fn only_the_open_wheel_is_held() {
        let quick = Quick {
            session: 2,
            chord: (1, 0x51),
        };
        assert_eq!(quick.chord_of(Some(1)), None);
        assert_eq!(quick.chord_of(None), None);
        assert_eq!(quick.chord_of(Some(2)), Some((1, 0x51)));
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
}
