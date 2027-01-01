//! Typing on sway, by the virtual keyboard protocol: a keyboard of Whirl's own. Text has a
//! keymap made of just the keys that are needed, so that every character arrives as it is
//! whatever the layout. A shortcut has an ordinary US keymap and presses the keys a real
//! keyboard would. The keyboard has its own modifiers, so keys the person still holds do not
//! count. KDE and GNOME do not offer it.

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

/// An ordinary keymap of a US keyboard, as the system has it.
const US: &str = "xkb_keymap {\n\
    xkb_keycodes { include \"evdev+aliases(qwerty)\" };\n\
    xkb_types { include \"complete\" };\n\
    xkb_compatibility { include \"complete\" };\n\
    xkb_symbols { include \"pc+us+inet(evdev)\" };\n\
    };\n";

/// The number (by evdev) of the key of a US keyboard that gives `sym` without Shift.
fn us_key(sym: u32) -> Option<u32> {
    // The rows of the keyboard, each from the number of its first key.
    const ROWS: [(u32, &str); 5] = [
        (2, "1234567890-="),
        (16, "qwertyuiop[]"),
        (30, "asdfghjkl;'`"),
        (43, "\\zxcvbnm,./"),
        (57, " "),
    ];
    Some(match sym {
        // F1 to F10, then F11 and F12. Further ones give other symbols in this keymap.
        0xffbe..=0xffc7 => 59 + sym - 0xffbe,
        0xffc8 => 87,
        0xffc9 => 88,
        0xff08 => 14,
        0xff09 => 15,
        0xff0d => 28,
        0xff1b => 1,
        0xff50 => 102,
        0xff51 => 105,
        0xff52 => 103,
        0xff53 => 106,
        0xff54 => 108,
        0xff55 => 104,
        0xff56 => 109,
        0xff57 => 107,
        0xff63 => 110,
        0xffff => 111,
        _ => {
            let c = char::from_u32(sym)?;
            return ROWS
                .iter()
                .find_map(|&(first, row)| (first..).zip(row.chars()).find(|&(_, k)| k == c))
                .map(|(code, _)| code);
        }
    })
}

/// The modifier keys of a US keyboard for the bits of `mods`.
fn held(mods: u32) -> impl DoubleEndedIterator<Item = u32> {
    [(4, 29), (1, 42), (8, 56), (0x40, 125)]
        .into_iter()
        .filter(move |&(bit, _)| mods & bit != 0)
        .map(|(_, code)| code)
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

/// Gives the keyboard its keymap.
fn set_keymap(wayland: &Wayland, keyboard: &ZwpVirtualKeyboardV1, map: &str) -> Option<()> {
    let size = u32::try_from(map.len() + 1).ok()?;
    let mut file = memory(u64::from(size)).ok()?;
    file.write_all(map.as_bytes()).ok()?;
    keyboard.keymap(XKB, file.as_fd(), size);
    wayland.synced();
    thread::sleep(SETTLE);
    Some(())
}

/// Presses each key with its modifiers, in order. `presses` name keys by their keysyms.
fn press(wayland: &Wayland, keyboard: &ZwpVirtualKeyboardV1, presses: &[(u32, u32)]) -> Option<()> {
    let mut keys: Vec<u32> = Vec::new();
    for &(sym, _) in presses {
        if !keys.contains(&sym) {
            keys.push(sym);
        }
    }
    let placed: Vec<(u32, u32)> = (1..).zip(keys.iter().copied()).collect();
    set_keymap(wayland, keyboard, &keymap(&placed))?;
    for (time, &(sym, mods)) in (0u32..).step_by(2).zip(presses) {
        let &(code, _) = placed.iter().find(|&&(_, k)| k == sym)?;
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

/// Presses shortcuts as a person does on a US keyboard: the modifier keys go down, the key is
/// tapped, and they come up again. `presses` are key numbers with their modifiers.
fn press_us(
    wayland: &Wayland,
    keyboard: &ZwpVirtualKeyboardV1,
    presses: &[(u32, u32)],
) -> Option<()> {
    set_keymap(wayland, keyboard, US)?;
    let mut time = 0;
    let mut key = |code, state| {
        keyboard.key(time, code, state);
        time += 1;
    };
    // Nothing returns early in here, so that no key stays down.
    let mut sent = true;
    for &(code, mods) in presses {
        held(mods).for_each(|m| key(m, 1));
        keyboard.modifiers(mods, 0, 0, 0);
        key(code, 1);
        key(code, 0);
        held(mods).rev().for_each(|m| key(m, 0));
        keyboard.modifiers(0, 0, 0, 0);
        sent &= wayland.conn.flush().is_ok();
        thread::sleep(BETWEEN);
    }
    wayland.synced();
    sent.then_some(())
}

impl Wayland {
    /// Whether the compositor takes a keyboard of Whirl's own.
    pub(super) fn can_type(&self) -> bool {
        self.typist.get().is_some()
    }

    /// Runs `with` on a keyboard made for it. False when there is none to be had.
    fn with_keyboard(&self, with: impl FnOnce(&ZwpVirtualKeyboardV1) -> bool) -> bool {
        let Some((manager, seat)) = self.typist.get() else {
            return false;
        };
        let keyboard = manager.create_virtual_keyboard(seat, &self.globals.queue, ());
        let done = with(&keyboard);
        thread::sleep(SETTLE);
        keyboard.destroy();
        let _ = self.conn.flush();
        done
    }

    /// `presses` are keysyms with their modifiers. False when not all could be pressed.
    fn type_presses(&self, presses: &[(u32, u32)]) -> bool {
        self.with_keyboard(|keyboard| {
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
                done = press(self, keyboard, part).is_some();
                rest = more;
            }
            done
        })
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
        if presses.len() != chords.len() {
            return false;
        }
        let us: Option<Vec<(u32, u32)>> = presses
            .iter()
            .map(|&(sym, mods)| Some((us_key(sym)?, mods)))
            .collect();
        match us {
            Some(us) => self.with_keyboard(|keyboard| press_us(self, keyboard, &us).is_some()),
            None => self.type_presses(&presses),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keymap_of_the_keys_needed() {
        assert_eq!(keysym('\u{fc}'), 0xfc);
        assert_eq!(keysym('\u{1f600}'), 0x0101_f600);
        // v, t, 1, Return, Delete and F12 where a US keyboard has them; F13 is not there.
        let syms = [0x76, 0x74, 0x31, 0xff0d, 0xffff, 0xffc9];
        assert_eq!(syms.map(us_key), [47, 20, 2, 28, 111, 88].map(Some));
        assert_eq!(
            (us_key(0x5c), us_key(0x20), us_key(0xffca)),
            (Some(43), Some(57), None)
        );
        assert_eq!(held(5).collect::<Vec<_>>(), [29, 42]);
        let map = keymap(&[(1, 0x61), (2, 0xff0d)]);
        assert!(map.contains("<K1> = 10;"));
        assert!(map.contains("key <K1> { [ 0xff0d ] };"));
        assert_eq!(modifiers(&[0x11, 0x10]), 5);
    }
}
