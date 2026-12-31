//! The only place that presses keys. It types only while the program it was told to expect is in
//! front, and never into a password field. All of it needs Accessibility.

use std::thread;
use std::time::Duration;

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use objc2_foundation::NSPoint;
use whirl_app::run::NO_RETURN;
use whirl_core::keys::Chord;

use super::ax::{self, Field};
use super::sys::{Id, Ref};
use super::{access, hotkey, shell};

const PASSWORD: &str = "Whirl does not type into password fields";
const NO_KEY: &str = "macOS has no such key";
const UNCHECKED: &str = "Could not check the text field, so nothing was typed";
const BETWEEN_CHORDS: Duration = Duration::from_millis(30);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(source: Ref, code: u16, down: bool) -> Ref;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventPost(tap: u32, event: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Ref);
}

fn post_key(code: u16, down: bool, flags: u64) {
    // SAFETY: an event made, posted to the system as hardware would (0), and released.
    unsafe {
        let event = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
        if !event.is_null() {
            CGEventSetFlags(event, flags);
            CGEventPost(0, event);
            CFRelease(event);
        }
    }
}

/// The key code and the flag of a modifier's Windows code. Win is Command.
fn modifier(key: u16) -> Option<(u16, u64)> {
    Some(match key {
        0x10 => (56, hotkey::SHIFT),
        0x11 => (59, hotkey::CONTROL),
        0x12 => (58, hotkey::OPTION),
        0x5B => (55, hotkey::COMMAND),
        _ => return None,
    })
}

/// What one chord presses: its modifiers, then its key.
fn codes(chord: &Chord) -> Option<(Vec<(u16, u64)>, u16)> {
    let mods = chord
        .mods
        .iter()
        .map(|&key| modifier(key))
        .collect::<Option<_>>()?;
    let key = u16::try_from(hotkey::code_of(chord.key)?).ok()?;
    Some((mods, key))
}

fn press((mods, key): &(Vec<(u16, u64)>, u16)) {
    let mut flags = 0;
    for &(code, flag) in mods {
        flags |= flag;
        post_key(code, true, flags);
    }
    post_key(*key, true, flags);
    post_key(*key, false, flags);
    for &(code, flag) in mods.iter().rev() {
        flags &= !flag;
        post_key(code, false, flags);
    }
}

/// Fails unless the expected program, which is not Whirl, is in front, with a field that is surely
/// no password field.
pub(super) fn check(expected: isize) -> Result<(), String> {
    let now = -(shell::front().0 as isize);
    if expected >= 0 || now != expected {
        return Err(NO_RETURN.to_owned());
    }
    match ax::field() {
        Field::Plain => Ok(()),
        Field::Password => {
            tracing::info!("not typed: password field");
            Err(PASSWORD.to_owned())
        }
        Field::Unknown => Err(UNCHECKED.to_owned()),
    }
}

/// Presses the chords in order, looking before each one.
pub fn send_chords(chords: &[Chord], expected: isize) -> Result<(), String> {
    access::needed()?;
    let all: Vec<_> = chords
        .iter()
        .map(codes)
        .collect::<Option<_>>()
        .ok_or(NO_KEY)?;
    for (i, chord) in all.iter().enumerate() {
        if i > 0 {
            thread::sleep(BETWEEN_CHORDS);
        }
        check(expected)?;
        press(chord);
    }
    Ok(())
}

/// The media keys, by the numbers of `IOKit`'s `ev_keymap.h`.
#[derive(Clone, Copy)]
pub enum Media {
    PlayPause = 16,
    Next = 17,
    Previous = 18,
}

/// A `CGEventRef`, named so that Objective-C's description of it matches.
#[repr(C)]
struct CgEvent {
    _private: [u8; 0],
}

// SAFETY: the encoding of `struct __CGEvent *`.
unsafe impl RefEncode for CgEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

/// A media key goes down and up, as a system event of the auxiliary buttons (14, 8).
pub fn media(key: Media) -> Result<(), String> {
    access::needed()?;
    autoreleasepool(|_| {
        for state in [0xA_isize, 0xB] {
            // SAFETY: makes an event, takes its CoreGraphics form, which lives as long as it
            // does, and posts that.
            unsafe {
                let event: Id = msg_send![
                    class!(NSEvent),
                    otherEventWithType: 14usize,
                    location: NSPoint::new(0.0, 0.0),
                    modifierFlags: (state << 8) as usize,
                    timestamp: 0.0f64,
                    windowNumber: 0isize,
                    context: std::ptr::null_mut::<objc2::runtime::AnyObject>(),
                    subtype: 8i16,
                    data1: ((key as isize) << 16) | (state << 8),
                    data2: -1isize
                ];
                if event.is_null() {
                    return Err("macOS would not do it".to_owned());
                }
                let posted: *const CgEvent = msg_send![event, CGEvent];
                CGEventPost(0, posted.cast());
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use whirl_core::keys::parse;

    use super::*;

    #[test]
    fn the_shortcuts_of_the_default_menu_have_keys() {
        let chords = parse("Win+Space Ctrl+Win+Space Win+V").unwrap_or_default();
        let found: Vec<_> = chords.iter().filter_map(codes).collect();
        let command = (55, hotkey::COMMAND);
        assert_eq!(
            found,
            [
                (vec![command], 49),
                (vec![(59, hotkey::CONTROL), command], 49),
                (vec![command], 9)
            ]
        );
    }
}
