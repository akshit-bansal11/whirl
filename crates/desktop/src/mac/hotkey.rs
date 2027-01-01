//! The global shortcut and the Escape key of a wheel without the keyboard, by Carbon's
//! `RegisterEventHotKey`, which needs no permission and tells press and release. Also what is
//! physically down, as far as macOS says it without one.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};

use objc2::{class, msg_send};
use whirl_app::session::{self, AppState, quick};
use whirl_app::settings::TAKEN;
use whirl_core::keys::accelerator;

use super::sys::{Ref, guard, on_main};
use super::ui;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        handler: extern "C" fn(Ref, Ref, *mut c_void) -> i32,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut Ref,
    ) -> i32;
    fn GetEventKind(event: Ref) -> u32;
    fn GetEventParameter(
        event: Ref,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Ref,
        options: u32,
        out: *mut Ref,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey: Ref) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceFlagsState(state: i32) -> u64;
}

const SIGNATURE: u32 = u32::from_be_bytes(*b"WHRL");
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;
/// Escape with the modifiers of the Quick shortcut.
const HELD_ESCAPE: u32 = 1;
/// Escape alone, while the wheel does not have the keyboard.
const BARE_ESCAPE: u32 = 2;
/// Shortcuts that open the wheel count from here.
const SHORTCUT: u32 = 10;
const ESCAPE_CODE: u32 = 53;

/// The shortcut's own key is down.
static DOWN: AtomicBool = AtomicBool::new(false);
/// Its Windows key code, which is how the wheel's rules name keys.
static KEY: AtomicU16 = AtomicU16::new(0);
/// Return is down on the wheel.
static ENTER: AtomicBool = AtomicBool::new(false);

struct Registered {
    /// As the config writes it, or empty for an Escape.
    text: String,
    id: u32,
    reference: Ref,
}

thread_local! {
    static HELD: RefCell<Vec<Registered>> = const { RefCell::new(Vec::new()) };
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static NEXT: Cell<u32> = const { Cell::new(SHORTCUT) };
}

fn register(code: u32, modifiers: u32, id: u32, text: &str) -> bool {
    let mut reference: Ref = std::ptr::null();
    let name = HotKeyId {
        signature: SIGNATURE,
        id,
    };
    // SAFETY: the call fills `reference`; the target is the application's own.
    let status = unsafe {
        RegisterEventHotKey(
            code,
            modifiers,
            name,
            GetApplicationEventTarget(),
            0,
            &mut reference,
        )
    };
    if status != 0 {
        return false;
    }
    HELD.with_borrow_mut(|held| {
        held.push(Registered {
            text: text.to_owned(),
            id,
            reference,
        });
    });
    true
}

fn unregister(which: impl Fn(&Registered) -> bool) -> bool {
    HELD.with_borrow_mut(|held| {
        let mut done = true;
        held.retain(|one| {
            if !which(one) {
                return true;
            }
            // SAFETY: a reference that registering gave and that is still held.
            done &= unsafe { UnregisterEventHotKey(one.reference) } == 0;
            false
        });
        done
    })
}

/// The shortcut Whirl holds.
pub fn registered() -> Option<String> {
    HELD.with_borrow(|held| {
        held.iter()
            .rfind(|one| one.id >= SHORTCUT)
            .map(|one| one.text.clone())
    })
}

/// Registers a shortcut if it is not yet. `Ok(true)` means this call did it.
pub fn claim(hotkey: &str) -> Result<bool, &'static str> {
    if HELD.with_borrow(|held| held.iter().any(|one| one.text == hotkey)) {
        return Ok(false);
    }
    let (modifiers, key) = accelerator(hotkey).map_err(|_| "The shortcut cannot be read")?;
    let code = code_of(key).ok_or("This key cannot be a shortcut on macOS")?;
    let id = NEXT.get();
    NEXT.set(id + 1);
    if !register(code, carbon(modifiers), id, hotkey) {
        return Err(TAKEN);
    }
    KEY.store(key, Ordering::Relaxed);
    Ok(true)
}

pub fn release(hotkey: &str) -> Result<(), &'static str> {
    if unregister(|one| one.text == hotkey) {
        Ok(())
    } else {
        Err("The shortcut could not be released")
    }
}

/// Escape pressed with the modifiers `modifiers` is the wheel's while `on`.
pub fn take_escape(modifiers: u32, on: bool) {
    unregister(|one| one.id == HELD_ESCAPE);
    if on && !register(ESCAPE_CODE, carbon(modifiers), HELD_ESCAPE, "") {
        tracing::warn!("escape not taken");
    }
}

/// Reads Escape while the wheel is on screen without the keyboard.
pub fn watch_escape(on: bool) {
    unregister(|one| one.id == BARE_ESCAPE);
    if on && !register(ESCAPE_CODE, 0, BARE_ESCAPE, "") {
        tracing::warn!("escape not watched");
    }
}

extern "C" fn handler(_next: Ref, event: Ref, _data: *mut c_void) -> i32 {
    guard(|| {
        let mut name = HotKeyId::default();
        // SAFETY: the event of this call; the direct object ('----') of a hotkey event is its id
        // ('hkid'), and `name` has its size.
        let (kind, status) = unsafe {
            let status = GetEventParameter(
                event,
                u32::from_be_bytes(*b"----"),
                u32::from_be_bytes(*b"hkid"),
                std::ptr::null_mut(),
                size_of::<HotKeyId>(),
                std::ptr::null_mut(),
                (&raw mut name).cast(),
            );
            (GetEventKind(event), status)
        };
        if status != 0 || name.signature != SIGNATURE {
            return;
        }
        let Some(app) = APP.with_borrow(Clone::clone) else {
            return;
        };
        if name.id >= SHORTCUT {
            DOWN.store(kind == PRESSED, Ordering::Relaxed);
            if kind == PRESSED {
                session::press(&app, registered().as_deref());
            } else {
                app.post(quick::key_up);
            }
        } else if kind == PRESSED {
            tracing::info!("escape by hotkey");
            on_main(ui::escape);
        }
    });
    0
}

/// Hands presses and releases to `app`. Once, on the main thread.
pub fn install(app: &AppState) {
    APP.with_borrow_mut(|slot| *slot = Some(app.clone()));
    let class = u32::from_be_bytes(*b"keyb");
    let types = [
        EventType {
            class,
            kind: PRESSED,
        },
        EventType {
            class,
            kind: RELEASED,
        },
    ];
    let mut out: Ref = std::ptr::null();
    // SAFETY: the types are read during the call; the handler lives as long as the program.
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            handler,
            types.len(),
            types.as_ptr(),
            std::ptr::null_mut(),
            &mut out,
        )
    };
    if status != 0 {
        tracing::warn!("no shortcut handler");
    }
}

/// The mouse buttons that are down, the main one first.
pub fn buttons() -> usize {
    // SAFETY: only reads the state of the mouse.
    unsafe { msg_send![class!(NSEvent), pressedMouseButtons] }
}

/// The modifiers that are down, as AppKit numbers them.
fn flags() -> u64 {
    // SAFETY: only reads the state; 0 is the combined state of the login session.
    unsafe { CGEventSourceFlagsState(0) }
}

pub const SHIFT: u64 = 1 << 17;
pub const CONTROL: u64 = 1 << 18;
pub const OPTION: u64 = 1 << 19;
pub const COMMAND: u64 = 1 << 20;

pub fn set_enter(down: bool) {
    ENTER.store(down, Ordering::Relaxed);
}

/// Whether the key of the Windows code `key` is down. Of the keys that are not modifiers only the
/// shortcut's and Return are known: reading others needs a permission.
pub fn is_down(key: u16) -> bool {
    let flag = |mask| flags() & mask != 0;
    match key {
        0x01 => buttons() & 1 != 0,
        0x02 => buttons() & 2 != 0,
        0x10 => flag(SHIFT),
        0x11 => flag(CONTROL),
        0x12 => flag(OPTION),
        0x5B | 0x5C => flag(COMMAND),
        key if key == KEY.load(Ordering::Relaxed) => DOWN.load(Ordering::Relaxed),
        0x0D => ENTER.load(Ordering::Relaxed),
        _ => false,
    }
}

/// The modifiers of `RegisterHotKey` as Carbon numbers them: Alt is Option, Win is Command.
fn carbon(modifiers: u32) -> u32 {
    [(0x1, 0x800), (0x2, 0x1000), (0x4, 0x200), (0x8, 0x100)]
        .into_iter()
        .filter(|(windows, _)| modifiers & windows != 0)
        .map(|(_, carbon)| carbon)
        .sum()
}

const LETTERS: [u32; 26] = [
    0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
];
const DIGITS: [u32; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
const PAD: [u32; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];
const FUNCTION: [u32; 20] = [
    122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
];
/// The other keys that have a name in a shortcut.
const NAMED: [(u32, &str); 25] = [
    (51, "Backspace"),
    (48, "Tab"),
    (36, "Enter"),
    (49, "Space"),
    (116, "PageUp"),
    (121, "PageDown"),
    (119, "End"),
    (115, "Home"),
    (123, "ArrowLeft"),
    (126, "ArrowUp"),
    (124, "ArrowRight"),
    (125, "ArrowDown"),
    (117, "Delete"),
    (41, "Semicolon"),
    (24, "Equal"),
    (43, "Comma"),
    (27, "Minus"),
    (47, "Period"),
    (44, "Slash"),
    (50, "Backquote"),
    (33, "BracketLeft"),
    (42, "Backslash"),
    (30, "BracketRight"),
    (39, "Quote"),
    (76, "NumpadEnter"),
];

/// The name a shortcut is stored with, for a key of a macOS keyboard.
pub(super) fn key_name(code: u16) -> Option<String> {
    let code = u32::from(code);
    let at = |table: &[u32]| table.iter().position(|&c| c == code);
    at(&LETTERS)
        .map(|i| format!("Key{}", char::from(b'A' + i as u8)))
        .or_else(|| at(&DIGITS).map(|i| format!("Digit{i}")))
        .or_else(|| at(&PAD).map(|i| format!("Numpad{i}")))
        .or_else(|| at(&FUNCTION).map(|i| format!("F{}", i + 1)))
        .or_else(|| {
            let named = NAMED.iter().find(|(c, _)| *c == code);
            named.map(|(_, name)| (*name).to_owned())
        })
}

/// The place on an ANSI keyboard of a Windows key code.
// ponytail: by position, so a letter is where a US keyboard has it; ask the current layout when
// someone with another one sets a letter.
pub(super) fn code_of(key: u16) -> Option<u32> {
    let at = |table: &[u32], first: u16| table.get(usize::from(key - first)).copied();
    match key {
        0x41..=0x5A => at(&LETTERS, 0x41),
        0x30..=0x39 => at(&DIGITS, 0x30),
        0x60..=0x69 => at(&PAD, 0x60),
        0x70..=0x87 => at(&FUNCTION, 0x70),
        0x08 => Some(51),
        0x09 => Some(48),
        0x0D => Some(36),
        0x1B => Some(ESCAPE_CODE),
        0x20 => Some(49),
        0x21 => Some(116),
        0x22 => Some(121),
        0x23 => Some(119),
        0x24 => Some(115),
        0x25 => Some(123),
        0x26 => Some(126),
        0x27 => Some(124),
        0x28 => Some(125),
        0x2E => Some(117),
        0xBA => Some(41),
        0xBB => Some(24),
        0xBC => Some(43),
        0xBD => Some(27),
        0xBE => Some(47),
        0xBF => Some(44),
        0xC0 => Some(50),
        0xDB => Some(33),
        0xDC => Some(42),
        0xDD => Some(30),
        0xDE => Some(39),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_key_is_the_key_that_is_registered() {
        // The keypad's Enter is registered as Return, as Windows does.
        for code in (0..128u16).filter(|&code| code != 76) {
            let Some(name) = key_name(code) else {
                continue;
            };
            let Ok((_, key)) = accelerator(&format!("Ctrl+{name}")) else {
                continue;
            };
            if let Some(back) = code_of(key) {
                assert_eq!(back, u32::from(code), "{name}");
            }
        }
        assert_eq!(key_name(12).as_deref(), Some("KeyQ"));
        assert_eq!(key_name(53), None);
    }

    #[test]
    fn the_saved_shortcut_is_option_q() {
        let (modifiers, key) = accelerator("Alt+KeyQ").expect("shortcut");
        assert_eq!((carbon(modifiers), code_of(key)), (0x800, Some(12)));
        assert_eq!(carbon(0xF), 0x1B00);
    }
}
