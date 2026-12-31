//! The global shortcut and the Escape key of a wheel without the keyboard, by grabs of keys on the
//! root window, and what is physically down. The rules name keys by Windows codes.

use std::sync::{Mutex, MutexGuard, PoisonError};

use whirl_app::settings::TAKEN;
use whirl_core::keys::accelerator;
use whirl_core::wheel_state::Key;
use x11rb::protocol::xproto::*;

use super::x;

pub const SHIFT: u16 = 1;
const LOCK: u16 = 2;
pub const CONTROL: u16 = 4;
/// Alt.
pub const MOD1: u16 = 8;
/// Num Lock.
const MOD2: u16 = 0x10;
/// Super.
pub const MOD4: u16 = 0x40;
/// The modifiers that make a shortcut another one.
const COUNTED: u16 = SHIFT | CONTROL | MOD1 | MOD4;
const ESCAPE: u32 = 0xff1b;

#[derive(PartialEq)]
enum Kind {
    Shortcut,
    /// Escape with the modifiers of the Quick shortcut.
    HeldEscape,
    /// Escape alone, while the wheel does not have the keyboard.
    BareEscape,
}

struct Grab {
    kind: Kind,
    /// As the config writes it, or empty for an Escape.
    text: String,
    code: u8,
    mods: u16,
}

static GRABS: Mutex<Vec<Grab>> = Mutex::new(Vec::new());

fn grabs() -> MutexGuard<'static, Vec<Grab>> {
    GRABS.lock().unwrap_or_else(PoisonError::into_inner)
}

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

/// The key of the keyboard for a Windows key code.
pub fn code_of(key: u16) -> Option<u8> {
    x::get().keymap().codes(&syms(key)).first().copied()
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

/// Grabs a key with `mods`, also with Caps Lock and Num Lock on. False when another program has
/// it; nothing stays grabbed then.
fn grab(code: u8, mods: u16) -> bool {
    let x = x::get();
    let all = [0, LOCK, MOD2, LOCK | MOD2].map(|locks| {
        x.conn
            .grab_key(
                // Events for Whirl's own window still go to it.
                true,
                x.root,
                ModMask::from(mods | locks),
                code,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .ok()
            .is_some_and(|cookie| cookie.check().is_ok())
    });
    let held = all.iter().all(|&ok| ok);
    if !held {
        ungrab(code, mods);
    }
    held
}

fn ungrab(code: u8, mods: u16) -> bool {
    let x = x::get();
    [0, LOCK, MOD2, LOCK | MOD2].into_iter().all(|locks| {
        x.conn
            .ungrab_key(code, x.root, ModMask::from(mods | locks))
            .ok()
            .is_some_and(|cookie| cookie.check().is_ok())
    })
}

/// The shortcut Whirl holds.
pub fn registered() -> Option<String> {
    let all = grabs();
    let last = all.iter().rfind(|g| g.kind == Kind::Shortcut);
    last.map(|g| g.text.clone())
}

/// Registers a shortcut if it is not yet. `Ok(true)` means this call did it.
pub fn claim(hotkey: &str) -> Result<bool, &'static str> {
    if grabs().iter().any(|g| g.text == hotkey) {
        return Ok(false);
    }
    let (modifiers, key) = accelerator(hotkey).map_err(|_| "The shortcut cannot be read")?;
    let code = code_of(key).ok_or("This key is not on the keyboard")?;
    let mods = x_mods(modifiers);
    if !grab(code, mods) {
        return Err(TAKEN);
    }
    grabs().push(Grab {
        kind: Kind::Shortcut,
        text: hotkey.to_owned(),
        code,
        mods,
    });
    Ok(true)
}

/// Lets go of the grabs `which` picks. False when one could not be let go.
fn drop_where(which: impl Fn(&Grab) -> bool) -> bool {
    let mut done = true;
    grabs().retain(|g| {
        let goes = which(g);
        if goes {
            done &= ungrab(g.code, g.mods);
        }
        !goes
    });
    done
}

// What a settings window calls, as on the other systems.
#[allow(dead_code)]
pub fn release(hotkey: &str) -> Result<(), &'static str> {
    if drop_where(|g| g.text == hotkey) {
        Ok(())
    } else {
        Err("The shortcut could not be released")
    }
}

fn escape_grab(kind: Kind, mods: u16, on: bool) {
    drop_where(|g| g.kind == kind);
    let Some(code) = code_of(0x1B).filter(|_| on) else {
        return;
    };
    // The bare one and a held one without modifiers would be the same grab.
    if grabs().iter().any(|g| g.code == code && g.mods == mods) {
        return;
    }
    if grab(code, mods) {
        grabs().push(Grab {
            kind,
            text: String::new(),
            code,
            mods,
        });
    } else {
        tracing::warn!("escape not taken");
    }
}

/// Escape pressed with the modifiers `modifiers` is the wheel's while `on`.
pub fn take_escape(modifiers: u32, on: bool) {
    escape_grab(Kind::HeldEscape, x_mods(modifiers), on);
}

/// Reads Escape while the wheel is on screen without the keyboard.
pub fn watch_escape(on: bool) {
    escape_grab(Kind::BareEscape, 0, on);
}

pub fn is_shortcut(code: u8, state: u16) -> bool {
    grabs()
        .iter()
        .any(|g| g.kind == Kind::Shortcut && g.code == code && g.mods == state & COUNTED)
}

pub fn is_escape(code: u8) -> bool {
    grabs()
        .iter()
        .any(|g| g.kind != Kind::Shortcut && g.code == code)
}

/// Whether the key of the Windows code `key` is down, as the server has it: a grab of another
/// program does not hide it.
pub fn is_down(key: u16) -> bool {
    let x = x::get();
    // The mouse buttons, the main one first.
    match key {
        0x01 => return x.pointer().1 & 0x100 != 0,
        0x02 => return x.pointer().1 & 0x400 != 0,
        _ => {}
    }
    let Some(down) = x.conn.query_keymap().ok().and_then(|c| c.reply().ok()) else {
        return false;
    };
    let codes = x.keymap().codes(&syms(key));
    codes
        .into_iter()
        .any(|code| down.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0)
}

#[cfg(test)]
mod tests {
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
