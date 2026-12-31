//! The global shortcut and the Escape key of a wheel without the keyboard, by grabs of keys on the
//! root window, and what is physically down. The rules name keys by Windows codes.

use std::sync::{Mutex, MutexGuard, PoisonError};

use whirl_app::settings::TAKEN;
use whirl_core::keys::accelerator;
use x11rb::protocol::xproto::*;

pub use super::super::keys::{CONTROL, ESCAPE, MOD1, MOD4, SHIFT, char_of, named, syms, x_mods};
use super::x;

const LOCK: u16 = 2;
/// Num Lock.
const MOD2: u16 = 0x10;
/// The modifiers that make a shortcut another one.
const COUNTED: u16 = SHIFT | CONTROL | MOD1 | MOD4;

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

/// The key of the keyboard for a Windows key code.
pub fn code_of(key: u16) -> Option<u8> {
    x::get().keymap().codes(&syms(key)).first().copied()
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
