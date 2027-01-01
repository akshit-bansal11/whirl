//! Keys as every display system on Linux names them: keysyms, and the modifiers as bits.

use whirl_core::wheel_state::Key;

pub const SHIFT: u16 = 1;
pub const CONTROL: u16 = 4;
/// Alt.
pub const MOD1: u16 = 8;
/// Super.
pub const MOD4: u16 = 0x40;
pub const ESCAPE: u32 = 0xff1b;

/// The modifiers of `RegisterHotKey` as X numbers them.
pub fn x_mods(windows: u32) -> u16 {
    [(0x1, MOD1), (0x2, CONTROL), (0x4, SHIFT), (0x8, MOD4)]
        .into_iter()
        .filter(|(flag, _)| windows & flag != 0)
        .map(|(_, mask)| mask)
        .sum()
}

/// The keysyms that count for a Windows key code.
pub fn syms(key: u16) -> Vec<u32> {
    let k = u32::from(key);
    match key {
        0x41..=0x5A => vec![k + 0x20],
        0x30..=0x39 => vec![k],
        0x60..=0x69 => vec![0xffb0 + k - 0x60],
        0x70..=0x87 => vec![0xffbe + k - 0x70],
        0x10 | 0xA0 | 0xA1 => vec![0xffe1, 0xffe2],
        0x11 | 0xA2 | 0xA3 => vec![0xffe3, 0xffe4],
        0x12 | 0xA4 | 0xA5 => vec![0xffe9, 0xffea],
        0x5B | 0x5C => vec![0xffeb, 0xffec],
        0x08 => vec![0xff08],
        0x09 => vec![0xff09],
        0x0D => vec![0xff0d, 0xff8d],
        0x13 => vec![0xff13],
        0x1B => vec![ESCAPE],
        0x20 => vec![0x20],
        0x21 => vec![0xff55],
        0x22 => vec![0xff56],
        0x23 => vec![0xff57],
        0x24 => vec![0xff50],
        0x25 => vec![0xff51],
        0x26 => vec![0xff52],
        0x27 => vec![0xff53],
        0x28 => vec![0xff54],
        0x2C => vec![0xff61],
        0x2D => vec![0xff63],
        0x2E => vec![0xffff],
        0xBA => vec![0x3b],
        0xBB => vec![0x3d],
        0xBC => vec![0x2c],
        0xBD => vec![0x2d],
        0xBE => vec![0x2e],
        0xBF => vec![0x2f],
        0xC0 => vec![0x60],
        0xDB => vec![0x5b],
        0xDC => vec![0x5c],
        0xDD => vec![0x5d],
        0xDE => vec![0x27],
        // Media keys.
        0xAD => vec![0x1008_ff12],
        0xAE => vec![0x1008_ff11],
        0xAF => vec![0x1008_ff13],
        0xB0 => vec![0x1008_ff17],
        0xB1 => vec![0x1008_ff16],
        0xB3 => vec![0x1008_ff14],
        _ => Vec::new(),
    }
}

/// The key of the wheel's rules a keysym is.
pub fn named(sym: u32) -> Option<Key> {
    Some(match sym {
        ESCAPE => Key::Escape,
        0xff0d | 0xff8d => Key::Enter,
        0xff51 | 0xff96 => Key::Left,
        0xff53 | 0xff98 => Key::Right,
        0xff52 | 0xff97 => Key::Up,
        0xff54 | 0xff99 => Key::Down,
        0xff55 | 0xff9a => Key::PageUp,
        0xff56 | 0xff9b => Key::PageDown,
        0xff08 => Key::Backspace,
        _ => return None,
    })
}

/// The character a keysym types.
pub fn char_of(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        // The number pad.
        0xffaa..=0xffb9 => char::from_u32(sym - 0xff80),
        0x0100_0100..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use whirl_core::keys::accelerator;

    use super::*;

    #[test]
    fn the_saved_shortcut_is_alt_q() {
        let (modifiers, key) = accelerator("Alt+KeyQ").expect("shortcut");
        assert_eq!((x_mods(modifiers), syms(key)), (MOD1, vec![u32::from('q')]));
        assert_eq!(x_mods(0xF), SHIFT | CONTROL | MOD1 | MOD4);
        assert_eq!(char_of(0xffb7), Some('7'));
        assert_eq!(named(ESCAPE), Some(Key::Escape));
    }
}
