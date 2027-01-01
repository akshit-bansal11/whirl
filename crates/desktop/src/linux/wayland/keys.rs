//! Keys by their evdev numbers, which name the place on the keyboard: no keymap is read, so
//! letters are those of the US layout.
// ponytail: an own reader of the keymap text is what typed characters of other layouts need.

/// The rows of letters and digits, each with the number of its first key.
const ROWS: [(u8, &str); 4] = [
    (2, "1234567890-="),
    (16, "qwertyuiop"),
    (30, "asdfghjkl"),
    (44, "zxcvbnm"),
];

pub const ENTER: u8 = 28;
const KEYPAD_ENTER: u8 = 96;

/// The keysym of the key `code` with the modifiers `state`, as X has it.
pub fn sym(code: u8, state: u16) -> u32 {
    let named = match code {
        1 => 0xff1b,
        14 => 0xff08,
        15 => 0xff09,
        ENTER => 0xff0d,
        57 => 0x20,
        KEYPAD_ENTER => 0xff8d,
        // The number pad, as digits.
        71..=73 => 0xffb7 + u32::from(code - 71),
        75..=77 => 0xffb4 + u32::from(code - 75),
        79..=81 => 0xffb1 + u32::from(code - 79),
        82 => 0xffb0,
        102 => 0xff50,
        103 => 0xff52,
        104 => 0xff55,
        105 => 0xff51,
        106 => 0xff53,
        107 => 0xff57,
        108 => 0xff54,
        109 => 0xff56,
        111 => 0xffff,
        _ => 0,
    };
    if named != 0 {
        return named;
    }
    let typed = ROWS.iter().find_map(|&(first, row)| {
        let at = usize::from(code.checked_sub(first)?);
        row.as_bytes().get(at).copied()
    });
    typed.map_or(0, |key| {
        let shifted = state & crate::linux::keys::SHIFT != 0;
        u32::from(if shifted {
            key.to_ascii_uppercase()
        } else {
            key
        })
    })
}

#[cfg(test)]
mod tests {
    use whirl_core::wheel_state::Key;

    use super::*;
    use crate::linux::keys::{SHIFT, char_of, named};

    #[test]
    fn places_on_the_keyboard() {
        assert_eq!(named(sym(1, 0)), Some(Key::Escape));
        assert_eq!(named(sym(ENTER, 0)), Some(Key::Enter));
        assert_eq!(named(sym(103, 0)), Some(Key::Up));
        for (code, char) in [(2, '1'), (11, '0'), (16, 'q'), (50, 'm'), (72, '8')] {
            assert_eq!(char_of(sym(code, 0)), Some(char));
        }
        assert_eq!(char_of(sym(44, SHIFT)), Some('Z'));
        assert_eq!(sym(29, 0), 0);
    }
}
