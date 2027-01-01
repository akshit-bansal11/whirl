//! The keyboard of the settings window: what a key types in the layout that is on (XKB's own
//! map, so `AltGr` is as the system has it), dead keys, and the names the shared code uses.

use std::error::Error;

use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

use super::field::Key;

/// One key: for each group, which type it has and its symbols.
struct Row {
    kind: [u8; 4],
    groups: u8,
    width: u8,
    syms: Vec<u32>,
}

/// A type of key: the modifiers that count, and the level each set of them leads to.
struct Kind {
    mask: u8,
    levels: Vec<(u8, u8)>,
}

pub struct Keymap {
    min: u8,
    kinds: Vec<Kind>,
    rows: Vec<Row>,
}

impl Keymap {
    pub fn read(conn: &RustConnection) -> Result<Self, Box<dyn Error>> {
        conn.xkb_use_extension(1, 0)?.reply()?;
        let parts = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS;
        // A client of XKB is told of a new layout by these, not by the core protocol.
        let told = xkb::EventType::NEW_KEYBOARD_NOTIFY | xkb::EventType::MAP_NOTIFY;
        let none = xkb::EventType::from(0u8);
        conn.xkb_select_events(0x100, none, told, parts, parts, &Default::default())?
            .check()?;
        let reply = conn
            .xkb_get_map(
                0x100,
                parts,
                0u16.into(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0u16.into(),
                0,
                0,
                0,
                0,
                0,
                0,
            )?
            .reply()?;
        let kinds = reply.map.types_rtrn.unwrap_or_default();
        let rows = reply.map.syms_rtrn.unwrap_or_default();
        Ok(Self {
            min: reply.first_key_sym,
            kinds: kinds
                .into_iter()
                .map(|kind| Kind {
                    mask: u16::from(kind.mods_mask) as u8,
                    levels: kind
                        .map
                        .into_iter()
                        .filter(|entry| entry.active)
                        .map(|entry| (u16::from(entry.mods_mask) as u8, entry.level))
                        .collect(),
                })
                .collect(),
            rows: rows
                .into_iter()
                .map(|row| Row {
                    kind: row.kt_index,
                    groups: row.group_info & 0x0f,
                    width: row.width,
                    syms: row.syms,
                })
                .collect(),
        })
    }

    fn row(&self, code: u8) -> Option<&Row> {
        self.rows.get(usize::from(code.checked_sub(self.min)?))
    }

    /// The symbol of a key with the modifiers and the group of `state`.
    pub fn sym(&self, code: u8, state: u16) -> u32 {
        let Some(row) = self.row(code).filter(|row| row.groups > 0) else {
            return 0;
        };
        let group = usize::from((state >> 13) & 3) % usize::from(row.groups);
        let level = self
            .kinds
            .get(usize::from(row.kind[group]))
            .and_then(|kind| {
                let mods = state as u8 & kind.mask;
                kind.levels.iter().find(|(wanted, _)| *wanted == mods)
            })
            .map_or(0, |&(_, level)| usize::from(level));
        let at = group * usize::from(row.width) + level;
        row.syms.get(at).copied().unwrap_or(0)
    }

    /// The Latin letter of a key in any of its groups, so that Ctrl+C works in every layout.
    pub fn letter(&self, code: u8) -> Option<char> {
        let row = self.row(code)?;
        (0..usize::from(row.groups))
            .filter_map(|group| row.syms.get(group * usize::from(row.width)))
            .filter_map(|&sym| char::from_u32(sym))
            .find(char::is_ascii_lowercase)
    }
}

/// The key a field or a control knows a symbol as.
pub fn named(sym: u32) -> Option<Key> {
    Some(match sym {
        0xff51 | 0xff96 => Key::Left,
        0xff53 | 0xff98 => Key::Right,
        0xff52 | 0xff97 => Key::Up,
        0xff54 | 0xff99 => Key::Down,
        0xff50 | 0xff95 => Key::Home,
        0xff57 | 0xff9c => Key::End,
        0xff55 | 0xff9a => Key::PageUp,
        0xff56 | 0xff9b => Key::PageDown,
        0xff08 => Key::Backspace,
        0xffff | 0xff9f => Key::Delete,
        0xff0d | 0xff8d => Key::Enter,
        0x20 => Key::Space,
        0xff1b => Key::Escape,
        _ => return None,
    })
}

/// The number [`editor::key_code`](whirl_core::editor::key_code) takes, and whether it is one of
/// the extended keys, for a key of an X server with the usual evdev keycodes.
pub fn scan(code: u8) -> (u8, bool) {
    let extended = match code.wrapping_sub(8) {
        96 => 0x1c,
        98 => 0x35,
        102 => 0x47,
        103 => 0x48,
        104 => 0x49,
        105 => 0x4b,
        106 => 0x4d,
        107 => 0x4f,
        108 => 0x50,
        109 => 0x51,
        110 => 0x52,
        111 => 0x53,
        // Up to F12 the numbers are those of a PC keyboard.
        plain @ 0..=88 => return (plain, false),
        _ => return (0, false),
    };
    (extended, true)
}

/// Keysyms of the old sets, by the byte they end in, from 0xA1 on.
const LATIN2: &str = "Ą˘Ł¤ĽŚ§¨ŠŞŤŹ\u{ad}ŽŻ°ą˛ł´ľśˇ¸šşťź˝žżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
const CYRILLIC: &str = "ђѓёєѕіїјљњћќґўџ№ЂЃЁЄЅІЇЈЉЊЋЌҐЎЏюабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
/// Keysym and character, where a set has no order to lean on.
const PAIRS: &[(u32, &str)] = &[
    (0x2a1, "Ħ"),
    (0x2a6, "Ĥ"),
    (0x2a9, "İ"),
    (0x2ab, "Ğ"),
    (0x2ac, "Ĵ"),
    (0x2b1, "ħ"),
    (0x2b6, "ĥ"),
    (0x2b9, "ı"),
    (0x2bb, "ğ"),
    (0x2bc, "ĵ"),
    (0x2c5, "Ċ"),
    (0x2c6, "Ĉ"),
    (0x2d5, "Ġ"),
    (0x2d8, "Ĝ"),
    (0x2dd, "Ŭ"),
    (0x2de, "Ŝ"),
    (0x2e5, "ċ"),
    (0x2e6, "ĉ"),
    (0x2f5, "ġ"),
    (0x2f8, "ĝ"),
    (0x2fd, "ŭ"),
    (0x2fe, "ŝ"),
    (0x3a2, "ĸ"),
    (0x3a3, "Ŗ"),
    (0x3a5, "Ĩ"),
    (0x3a6, "Ļ"),
    (0x3aa, "Ē"),
    (0x3ab, "Ģ"),
    (0x3ac, "Ŧ"),
    (0x3b3, "ŗ"),
    (0x3b5, "ĩ"),
    (0x3b6, "ļ"),
    (0x3ba, "ē"),
    (0x3bb, "ģ"),
    (0x3bc, "ŧ"),
    (0x3bd, "Ŋ"),
    (0x3bf, "ŋ"),
    (0x3c0, "Ā"),
    (0x3c7, "Į"),
    (0x3cc, "Ė"),
    (0x3cf, "Ī"),
    (0x3d1, "Ņ"),
    (0x3d2, "Ō"),
    (0x3d3, "Ķ"),
    (0x3d9, "Ų"),
    (0x3dd, "Ũ"),
    (0x3de, "Ū"),
    (0x3e0, "ā"),
    (0x3e7, "į"),
    (0x3ec, "ė"),
    (0x3ef, "ī"),
    (0x3f1, "ņ"),
    (0x3f2, "ō"),
    (0x3f3, "ķ"),
    (0x3f9, "ų"),
    (0x3fd, "ũ"),
    (0x3fe, "ū"),
    (0x13bc, "Œ"),
    (0x13bd, "œ"),
    (0x13be, "Ÿ"),
    (0x20ac, "€"),
    (0x7a1, "Ά"),
    (0x7a2, "Έ"),
    (0x7a3, "Ή"),
    (0x7a4, "Ί"),
    (0x7a5, "Ϊ"),
    (0x7a7, "Ό"),
    (0x7a8, "Ύ"),
    (0x7a9, "Ϋ"),
    (0x7ab, "Ώ"),
    (0x7ae, "΅"),
    (0x7af, "―"),
    (0x7b1, "ά"),
    (0x7b2, "έ"),
    (0x7b3, "ή"),
    (0x7b4, "ί"),
    (0x7b5, "ϊ"),
    (0x7b6, "ΐ"),
    (0x7b7, "ό"),
    (0x7b8, "ύ"),
    (0x7b9, "ϋ"),
    (0x7ba, "ΰ"),
    (0x7bb, "ώ"),
    (0x7d2, "Σ"),
    (0x7d4, "Τ"),
    (0x7d5, "Υ"),
    (0x7d6, "Φ"),
    (0x7d7, "Χ"),
    (0x7d8, "Ψ"),
    (0x7d9, "Ω"),
    (0x7f2, "σ"),
    (0x7f3, "ς"),
    (0x5ac, "،"),
    (0x5bb, "؛"),
    (0x5bf, "؟"),
];

/// The character a symbol types, if it types one.
pub fn char_of(sym: u32) -> Option<char> {
    // The character `by` after `first`.
    let from = |first: u32, by: u32| char::from_u32(first + by);
    let nth = |set: &str, at: u32| set.chars().nth(at as usize);
    if let Some((_, c)) = PAIRS.iter().find(|(s, _)| *s == sym) {
        return c.chars().next();
    }
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        // The number pad.
        0xff80 => Some(' '),
        0xffaa..=0xffb9 | 0xffbd => char::from_u32(sym - 0xff80),
        0x1a1..=0x1ff => nth(LATIN2, sym - 0x1a1),
        0x6a1..=0x6ff => nth(CYRILLIC, sym - 0x6a1),
        0x5c1..=0x5da => from(0x621, sym - 0x5c1),
        0x5e0..=0x5f2 => from(0x640, sym - 0x5e0),
        0x7c1..=0x7d1 => from(0x391, sym - 0x7c1),
        0x7e1..=0x7f1 => from(0x3b1, sym - 0x7e1),
        0x7f4..=0x7f9 => from(0x3c4, sym - 0x7f4),
        0xce0..=0xcfa => from(0x5d0, sym - 0xce0),
        0xda1..=0xdf9 => from(0xe01, sym - 0xda1),
        0x0100_0100..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        _ => None,
    }
}

/// The dead keys from 0xfe50 on: the accent alone, then each letter before what it becomes.
const DEAD: [(char, &str); 13] = [
    ('`', "aàeèiìoòuùAÀEÈIÌOÒUÙ"),
    (
        '´',
        "aáeéiíoóuúyýcćlĺnńrŕsśzźAÁEÉIÍOÓUÚYÝCĆLĹNŃRŔSŚZŹαάεέηήιίοόυύωώΑΆΕΈΗΉΙΊΟΌΥΎΩΏгѓкќГЃКЌ",
    ),
    ('^', "aâeêiîoôuûcĉgĝhĥjĵsŝwŵyŷAÂEÊIÎOÔUÛCĈGĜHĤJĴSŜWŴYŶ"),
    ('~', "aãnñoõiĩuũAÃNÑOÕIĨUŨ"),
    ('¯', "aāeēiīoōuūAĀEĒIĪOŌUŪ"),
    ('˘', "aăgğuŭAĂGĞUŬуўУЎ"),
    ('˙', "cċeėgġzżIİCĊEĖGĠZŻ"),
    ('¨', "aäeëiïoöuüyÿAÄEËIÏOÖUÜYŸιϊυϋΙΪΥΫеёЕЁ"),
    ('˚', "aåuůAÅUŮ"),
    ('˝', "oőuűOŐUŰ"),
    ('ˇ', "cčdďeělľnňrřsštťzžCČDĎEĚLĽNŇRŘSŠTŤZŽ"),
    ('¸', "cçsştţgģkķlļnņrŗCÇSŞTŢGĢKĶLĻNŅRŖ"),
    ('˛', "aąeęiįuųAĄEĘIĮUŲ"),
];

/// Whether a symbol is a dead key that [`compose`] knows.
pub fn is_dead(sym: u32) -> bool {
    (0xfe50..0xfe50 + DEAD.len() as u32).contains(&sym)
}

/// What the dead key `dead` and then `typed` write.
pub fn compose(dead: u32, typed: char) -> String {
    let (accent, pairs) = DEAD[(dead - 0xfe50) as usize % DEAD.len()];
    let mut letters = pairs.chars();
    while let (Some(plain), Some(made)) = (letters.next(), letters.next()) {
        if plain == typed {
            return made.to_string();
        }
    }
    if typed == ' ' {
        accent.to_string()
    } else {
        format!("{accent}{typed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_keys_type() {
        let typed: String = [
            0x61,
            0x1b1,
            0x6c1,
            0x6e1,
            0x7e1,
            0x7f9,
            0x7d9,
            0xce0,
            0x0100_0451,
        ]
        .into_iter()
        .filter_map(char_of)
        .collect();
        assert_eq!(typed, "aąаАαωΩאё");
        assert_eq!(LATIN2.chars().count(), 95);
        assert_eq!(CYRILLIC.chars().count(), 95);
        assert_eq!(compose(0xfe51, 'e'), "é");
        assert_eq!(compose(0xfe57, ' '), "¨");
        assert_eq!(compose(0xfe53, 'q'), "~q");
        assert!(is_dead(0xfe5c) && !is_dead(0xfe5d));
    }

    #[test]
    fn a_recorded_key_has_the_name_of_its_place() {
        let name = |code| {
            let (scan, extended) = scan(code);
            whirl_core::editor::key_code(scan, extended)
        };
        assert_eq!(name(24).as_deref(), Some("KeyQ"));
        assert_eq!(name(111).as_deref(), Some("ArrowUp"));
        assert_eq!(name(96).as_deref(), Some("F12"));
        assert_eq!(name(200), None);
    }
}
