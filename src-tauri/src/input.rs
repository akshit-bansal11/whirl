//! The only place that sends keystrokes.

use std::thread;
use std::time::Duration;

use whirl_core::keys::{Chord, is_extended};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
};

const BLOCKED: &str = "Windows blocked the keystrokes. The app may be running as administrator.";
const BETWEEN_CHORDS: Duration = Duration::from_millis(30);

/// Left and right Alt, Ctrl, Shift and Win. The user may still hold the wheel shortcut.
const MODIFIERS: [u16; 8] = [0xA4, 0xA5, 0xA2, 0xA3, 0xA0, 0xA1, 0x5B, 0x5C];

/// One key going down or up.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    vk: u16,
    up: bool,
}

fn released() -> Vec<Key> {
    MODIFIERS.map(|vk| Key { vk, up: true }).to_vec()
}

/// Modifiers down, the key tapped, modifiers up in reverse order.
fn events(chord: &Chord) -> Vec<Key> {
    let down = |&vk: &u16| Key { vk, up: false };
    let up = |&vk: &u16| Key { vk, up: true };
    chord
        .mods
        .iter()
        .map(down)
        .chain([down(&chord.key), up(&chord.key)])
        .chain(chord.mods.iter().rev().map(up))
        .collect()
}

fn input(key: Key) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    // Right Alt, right Ctrl and right Win are extended too.
    if is_extended(key.vk) || matches!(key.vk, 0x5C | 0xA3 | 0xA5) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key.up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key.vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(keys: &[Key]) -> Result<(), String> {
    let inputs: Vec<INPUT> = keys.iter().copied().map(input).collect();
    // SAFETY: `inputs` is a valid slice of INPUT and the size argument is that of INPUT.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(BLOCKED.to_owned())
    }
}

/// Releases held modifiers, then presses the chords in order in the foreground window.
pub fn send_chords(chords: &[Chord]) -> Result<(), String> {
    send(&released())?;
    for (i, chord) in chords.iter().enumerate() {
        if i > 0 {
            thread::sleep(BETWEEN_CHORDS);
        }
        send(&events(chord))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_presses_and_releases_in_order() {
        let chord = Chord {
            mods: vec![0x11, 0x10],
            key: 0x50,
        };
        let got: Vec<(u16, bool)> = events(&chord).iter().map(|k| (k.vk, k.up)).collect();
        let want = [
            (0x11, false),
            (0x10, false),
            (0x50, false),
            (0x50, true),
            (0x10, true),
            (0x11, true),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn every_modifier_is_released_first() {
        assert!(released().iter().all(|k| k.up));
        assert_eq!(released().len(), MODIFIERS.len());
    }
}
