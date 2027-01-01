//! Typing on sway, by the virtual keyboard protocol: a keyboard of Whirl's own, with a keymap
//! made of just the keys that are needed, so that every character arrives as it is whatever the
//! layout. It has its own modifiers, so keys the person still holds do not count. KDE and GNOME
//! do not offer it.

use std::fmt::Write as _;
use std::io::Write as _;
use std::os::fd::AsFd as _;
use std::thread;
use std::time::Duration;

use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use whirl_core::keys::Chord;

use super::Wayland;
use super::window::memory;
use crate::linux::keys::syms;

/// `WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1`.
const XKB: u32 = 1;
/// A keymap holds this many keys: XKB ends at 255 and starts at 8.
const KEYS: usize = 200;
/// For a program to take in a new keymap, and to read its keys before the keyboard goes.
const SETTLE: Duration = Duration::from_millis(30);
const BETWEEN: Duration = Duration::from_millis(3);

/// The keysym that types `c`.
pub fn keysym(c: char) -> u32 {
    match c {
        '\n' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => u32::from(c),
        other => 0x0100_0000 | u32::from(other),
    }
}

/// Where a to z are on a keyboard, by evdev.
#[rustfmt::skip]
const LETTERS: [u32; 26] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
    45, 21, 44,
];

/// The number (by evdev) of each of `keys`. In a shortcut a letter is where a keyboard has it,
/// since a program may go by the place: GTK does not paste on Ctrl and a `v` that is elsewhere.
fn places(keys: &[u32], shortcut: bool) -> Vec<u32> {
    let letter = |sym: u32| {
        let at = usize::try_from(sym.checked_sub(u32::from('a'))?).ok()?;
        LETTERS.get(at).copied().filter(|_| shortcut)
    };
    // The others of a shortcut are kept clear of the letters.
    let first = if shortcut { 100 } else { 1 };
    (first..)
        .zip(keys)
        .map(|(next, &sym)| letter(sym).unwrap_or(next))
        .collect()
}

/// A keymap in which the key numbered `code` (by evdev) gives `sym`, for each `(code, sym)`.
fn keymap(keys: &[(u32, u32)]) -> String {
    let mut codes = String::new();
    let mut symbols = String::new();
    for &(code, sym) in keys {
        let n = code - 1;
        // XKB's numbers are evdev's and eight more.
        let _ = writeln!(codes, "<K{n}> = {};", n + 9);
        let _ = writeln!(symbols, "key <K{n}> {{ [ 0x{sym:x} ] }};");
    }
    format!(
        "xkb_keymap {{\n\
         xkb_keycodes \"whirl\" {{\nminimum = 8;\nmaximum = 255;\n{codes}}};\n\
         xkb_types \"whirl\" {{ include \"complete\" }};\n\
         xkb_compatibility \"whirl\" {{ include \"complete\" }};\n\
         xkb_symbols \"whirl\" {{\n{symbols}}};\n\
         }};\n"
    )
}

/// `mods` of `RegisterHotKey`'s key codes as the bits of XKB's real modifiers.
fn modifiers(mods: &[u16]) -> u32 {
    mods.iter()
        .map(|key| match key {
            0x10 | 0xA0 | 0xA1 => 1,
            0x11 | 0xA2 | 0xA3 => 4,
            0x12 | 0xA4 | 0xA5 => 8,
            0x5B | 0x5C => 0x40,
            _ => 0,
        })
        .fold(0, |all, bit| all | bit)
}

/// Presses each key with its modifiers, in order. `presses` name keys by their keysyms.
fn press(wayland: &Wayland, keyboard: &ZwpVirtualKeyboardV1, presses: &[(u32, u32)]) -> Option<()> {
    let mut keys: Vec<u32> = Vec::new();
    for &(sym, _) in presses {
        if !keys.contains(&sym) {
            keys.push(sym);
        }
    }
    let places = places(&keys, presses.iter().any(|&(_, mods)| mods != 0));
    let placed: Vec<(u32, u32)> = places.iter().copied().zip(keys.iter().copied()).collect();
    let map = keymap(&placed);
    let size = u32::try_from(map.len() + 1).ok()?;
    let mut file = memory(u64::from(size)).ok()?;
    file.write_all(map.as_bytes()).ok()?;
    keyboard.keymap(XKB, file.as_fd(), size);
    wayland.synced();
    thread::sleep(SETTLE);
    for (time, &(sym, mods)) in (0u32..).step_by(2).zip(presses) {
        let code = places[keys.iter().position(|&k| k == sym)?];
        keyboard.modifiers(mods, 0, 0, 0);
        keyboard.key(time, code, 1);
        keyboard.key(time + 1, code, 0);
        keyboard.modifiers(0, 0, 0, 0);
        wayland.conn.flush().ok()?;
        thread::sleep(BETWEEN);
    }
    wayland.synced();
    Some(())
}

impl Wayland {
    /// Whether the compositor takes a keyboard of Whirl's own.
    pub(super) fn can_type(&self) -> bool {
        self.typist.get().is_some()
    }

    /// `presses` are keysyms with their modifiers. False when not all could be pressed.
    fn type_presses(&self, presses: &[(u32, u32)]) -> bool {
        let Some((manager, seat)) = self.typist.get() else {
            return false;
        };
        let keyboard = manager.create_virtual_keyboard(seat, &self.globals.queue, ());
        // Text with more different characters than a keymap holds is typed in parts.
        let mut done = true;
        let mut rest = presses;
        while done && !rest.is_empty() {
            let mut seen = Vec::new();
            let end = rest
                .iter()
                .position(|(sym, _)| {
                    if !seen.contains(sym) {
                        seen.push(*sym);
                    }
                    seen.len() > KEYS
                })
                .unwrap_or(rest.len());
            let (part, more) = rest.split_at(end);
            done = press(self, &keyboard, part).is_some();
            rest = more;
        }
        thread::sleep(SETTLE);
        keyboard.destroy();
        let _ = self.conn.flush();
        done
    }

    pub(super) fn type_text(&self, text: &str) -> bool {
        let presses: Vec<(u32, u32)> = text
            .chars()
            // Never Enter: a text with line breaks is pasted.
            .filter(|c| !matches!(c, '\r' | '\n'))
            .map(|c| (keysym(c), 0))
            .collect();
        self.type_presses(&presses)
    }

    pub(super) fn type_chords(&self, chords: &[Chord]) -> bool {
        let presses: Vec<(u32, u32)> = chords
            .iter()
            .filter_map(|chord| Some((*syms(chord.key).first()?, modifiers(&chord.mods))))
            .collect();
        presses.len() == chords.len() && self.type_presses(&presses)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keymap_of_the_keys_needed() {
        assert_eq!(keysym('\u{fc}'), 0xfc);
        assert_eq!(keysym('\u{1f600}'), 0x0101_f600);
        assert_eq!(places(&[0x61, 0xff0d], false), [1, 2]);
        // Ctrl+V and Return in a shortcut.
        assert_eq!(places(&[0x76, 0xff0d], true), [47, 101]);
        let map = keymap(&[(1, 0x61), (2, 0xff0d)]);
        assert!(map.contains("<K1> = 10;"));
        assert!(map.contains("key <K1> { [ 0xff0d ] };"));
        assert_eq!(modifiers(&[0x11, 0x10]), 5);
    }
}
