//! The only place that sends keystrokes. It types only into the window it was told to expect, and
//! sends nothing when another one is in front. Nothing is written into a password field.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use index_apps::com::ComGuard;
use whirl_app::run::{NO_RETURN, PASSWORD, UNCHECKED};
use whirl_core::keys::{Chord, is_extended};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
    SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetCursorPos, GetGUIThreadInfo,
    GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WindowFromPoint,
};
use windows::core::BOOL;

use crate::{clip, window};

const BLOCKED: &str = "Windows blocked the keystrokes. The app may be running as administrator.";
/// An unassigned key.
const MASK: u16 = 0xE8;
const BETWEEN_CHORDS: Duration = Duration::from_millis(30);
/// How long a program may take to say what has the keyboard: one just started needs a moment.
const FIELD_WAIT: Duration = Duration::from_secs(1);
/// How long the program in front has to take a paste before the clipboard is given back. There is
/// no sign of it, so the same wait as on macOS.
const PASTE_WAIT: Duration = Duration::from_millis(400);

/// Left and right Alt, Ctrl, Shift and Win. The user may still hold the wheel shortcut.
const MODIFIERS: [u16; 8] = [0xA4, 0xA5, 0xA2, 0xA3, 0xA0, 0xA1, 0x5B, 0x5C];

/// One key going down or up.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    vk: u16,
    up: bool,
}

unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the `Vec` that `top_level_windows` passes in; the calls are synchronous.
    unsafe { &mut *(list.0 as *mut Vec<isize>) }.push(hwnd.0 as isize);
    BOOL(1)
}

/// Every top-level window there is now, hidden ones too.
pub fn top_level_windows() -> Result<Vec<isize>, String> {
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: `collect` matches the callback type and `found` outlives the call.
    unsafe { EnumWindows(Some(collect), LPARAM((&raw mut found) as isize)) }
        .map_err(|_| "Could not list the windows".to_owned())?;
    Ok(found)
}

pub fn is_visible(hwnd: isize) -> bool {
    // SAFETY: any handle value is accepted.
    unsafe { IsWindowVisible(HWND(hwnd as *mut _)) }.as_bool()
}

/// The window in front, and whether it is one of Whirl's.
pub fn foreground() -> (isize, bool) {
    let hwnd = window::foreground();
    (hwnd, is_ours(hwnd))
}

pub fn is_ours(hwnd: isize) -> bool {
    let mut pid = 0;
    // SAFETY: any handle value is accepted, and `pid` outlives the call.
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    pid == std::process::id()
}

/// Fails unless the expected window, a real one that is not Whirl's, is in front.
fn check(expected: isize, front: (isize, bool)) -> Result<(), String> {
    let (now, ours) = front;
    if expected != 0 && now == expected && !ours {
        Ok(())
    } else {
        Err(NO_RETURN.to_owned())
    }
}

/// The key-ups of the modifiers that are still down, and of no other: the window in front saw Alt
/// go down and, the wheel having had the keyboard since, not come up. An Alt let go out of nowhere
/// then opens its menu, which takes the keys that follow.
fn released_of(down: impl Fn(u16) -> bool) -> Vec<Key> {
    MODIFIERS
        .into_iter()
        .filter(|&vk| down(vk))
        .map(|vk| Key { vk, up: true })
        .collect()
}

fn released() -> Vec<Key> {
    // SAFETY: only reads the keyboard state.
    released_of(|vk| unsafe { GetAsyncKeyState(i32::from(vk)) < 0 })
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

/// Returns how many of the events Windows accepted.
fn send_input(keys: &[Key]) -> usize {
    let inputs: Vec<INPUT> = keys.iter().copied().map(input).collect();
    // SAFETY: `inputs` is a valid slice of INPUT and the size argument is that of INPUT.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    sent as usize
}

/// Sends one batch. When only part of it gets through, every key it put down is let up again, so
/// that no modifier stays stuck.
fn send_batch(keys: &[Key], mut raw: impl FnMut(&[Key]) -> usize) -> Result<(), String> {
    let sent = raw(keys);
    if sent == keys.len() {
        return Ok(());
    }
    let undo: Vec<Key> = keys
        .iter()
        .take(sent)
        .rev()
        .filter(|key| !key.up)
        .map(|key| Key { up: true, ..*key })
        .collect();
    if !undo.is_empty() {
        raw(&undo);
    }
    Err(BLOCKED.to_owned())
}

fn send(keys: &[Key]) -> Result<(), String> {
    send_batch(keys, send_input)
}

/// While Alt or Win is down, presses a key that does nothing, so that letting go of it next opens
/// no menu: the user may still hold the wheel shortcut.
pub fn mask() {
    // SAFETY: only reads the keyboard state.
    let down = |vk| unsafe { GetAsyncKeyState(vk) < 0 };
    if [0x12, 0x5B, 0x5C].into_iter().any(down) {
        let tap = events(&Chord {
            mods: Vec::new(),
            key: MASK,
        });
        // Refused only when the window in front takes no keys at all.
        let _ = send(&tap);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, (dx, dy): (i32, i32)) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// A screen coordinate on the 0 to 65535 scale of the whole virtual desktop, rounded up so that
/// Windows reads the same pixel back.
fn absolute(at: i32, origin: i32, extent: i32) -> i32 {
    let extent = i64::from(extent.max(2));
    ((i64::from(at - origin) * 65536 + extent - 1) / extent) as i32
}

/// The pointer put at `at`, in screen pixels, on any monitor.
fn move_to(at: POINT) -> INPUT {
    // SAFETY: only reads system settings.
    let metric = |m| unsafe { GetSystemMetrics(m) };
    mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        (
            absolute(at.x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN)),
            absolute(at.y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN)),
        ),
    )
}

fn centre(hwnd: isize) -> Option<POINT> {
    let mut r = RECT::default();
    // SAFETY: any handle value is accepted, and `r` outlives the call.
    unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut r) }.ok()?;
    Some(POINT {
        x: r.left + (r.right - r.left) / 2,
        y: r.top + (r.bottom - r.top) / 2,
    })
}

/// Whether `hwnd` is the window a click at `at` would reach.
fn under(at: POINT, hwnd: isize) -> bool {
    // SAFETY: a plain query.
    unsafe { WindowFromPoint(at) }.0 as isize == hwnd
}

fn send_mouse(inputs: &[INPUT]) -> bool {
    // SAFETY: a valid slice of INPUT and the size of INPUT.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Moves the pointer a pixel over the wheel, the other way with `back`, or to its middle first
/// when it is not over it.
pub fn nudge(wheel: isize, back: bool) {
    let mut at = POINT::default();
    // SAFETY: fills the point passed in.
    let read = unsafe { GetCursorPos(&mut at) }.is_ok();
    if !read || !under(at, wheel) {
        let Some(middle) = centre(wheel) else {
            return;
        };
        at = middle;
    }
    at.x += if back { -1 } else { 1 };
    // Refused only above an elevated program, where the drag cannot reach us either.
    let _ = send_mouse(&[move_to(at)]);
}

/// Lets the drag go in the middle of the wheel: the move and the button-up in one call, so that
/// nothing comes between them. Nothing is sent unless the wheel is what lies there.
pub fn release_drag_on(wheel: isize) -> bool {
    let Some(at) = centre(wheel).filter(|&at| under(at, wheel)) else {
        return false;
    };
    // These are the physical buttons; the primary one is the right one when swapped.
    // SAFETY: only reads a system setting.
    let up = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        MOUSEEVENTF_RIGHTUP
    } else {
        MOUSEEVENTF_LEFTUP
    };
    send_mouse(&[move_to(at), mouse(up, (0, 0))])
}

/// Whether what has the keyboard is a password field.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Plain,
    Password,
    /// It could not be told.
    Unknown,
}

fn allowed(field: Field) -> Result<(), String> {
    match field {
        Field::Plain => Ok(()),
        Field::Password => {
            tracing::info!("not typed: password field");
            Err(PASSWORD.to_owned())
        }
        Field::Unknown => {
            tracing::info!("not typed: field unknown");
            Err(UNCHECKED.to_owned())
        }
    }
}

/// Whether a chord would put a character into a text field, or change what is there. With Ctrl,
/// Alt or Win it is a command, except Ctrl with Alt, which is how `AltGr` writes.
fn writes(chord: &Chord) -> bool {
    let has = |keys: &[u16]| chord.mods.iter().any(|m| keys.contains(m));
    let ctrl = has(&[0x11, 0xA2, 0xA3]);
    let alt = has(&[0x12, 0xA4, 0xA5]);
    if has(&[0x5B, 0x5C]) || ctrl != alt {
        return false;
    }
    // Backspace, Tab, Enter, Space, Delete, digits, letters, the number pad and punctuation.
    matches!(
        chord.key,
        0x08 | 0x09 | 0x0D | 0x20 | 0x2E | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F
            | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2
    )
        // Shift+Insert pastes.
        || (!ctrl && chord.key == 0x2D && has(&[0x10, 0xA0, 0xA1]))
}

/// A Win32 edit control made for passwords. Read without sending the window anything, so a hung
/// program holds nothing up.
fn password_edit(front: isize) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut class = [0u16; 128];
    // SAFETY: any handle value is accepted; the structure says its size and the buffers outlive
    // the calls.
    unsafe {
        let thread = GetWindowThreadProcessId(HWND(front as *mut _), None);
        if thread == 0 || GetGUIThreadInfo(thread, &mut info).is_err() {
            return false;
        }
        let length = GetClassNameW(info.hwndFocus, &mut class).max(0) as usize;
        let name = String::from_utf16_lossy(class.get(..length).unwrap_or_default());
        // ES_PASSWORD is 0x20.
        name.to_lowercase().contains("edit")
            && GetWindowLongW(info.hwndFocus, GWL_STYLE) & 0x20 != 0
    }
}

/// Asks UI Automation on a thread of its own, so that a hung program is left behind after
/// [`FIELD_WAIT`] and not waited for. Never call it on the wheel's thread.
fn focused_field() -> Field {
    if password_edit(window::foreground()) {
        return Field::Password;
    }
    let (reply, answer) = mpsc::channel();
    let asked = thread::Builder::new()
        .name("field".to_owned())
        .spawn(move || {
            let _com = ComGuard::new().ok();
            // SAFETY: COM was initialised on this thread just above and stays so while it runs.
            let uia: Result<IUIAutomation, _> =
                unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
            let Ok(uia) = uia else {
                return;
            };
            let end = Instant::now() + FIELD_WAIT;
            loop {
                // SAFETY: a live interface made on this thread, and the element it returned.
                let password = unsafe {
                    uia.GetFocusedElement()
                        .and_then(|focused| focused.CurrentIsPassword())
                };
                if let Ok(password) = password {
                    let _ = reply.send(password.as_bool());
                    return;
                }
                if Instant::now() >= end {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
    if asked.is_err() {
        return Field::Unknown;
    }
    match answer.recv_timeout(FIELD_WAIT) {
        Ok(true) => Field::Password,
        Ok(false) => Field::Plain,
        Err(_) => Field::Unknown,
    }
}

/// Releases held modifiers, then presses the chords in order. Before each one that writes, the
/// field with the keyboard is asked about, and before every one the window in front, last. `pastes`
/// marks chords that write though they hold Ctrl. The release only lets keys up, so it is sent
/// whatever is in front.
fn type_chords(
    chords: &[Chord],
    pastes: bool,
    expected: isize,
    mut front: impl FnMut() -> (isize, bool),
    mut field: impl FnMut() -> Field,
    mut send: impl FnMut(&[Key]) -> Result<(), String>,
) -> Result<(), String> {
    send(&released())?;
    for (i, chord) in chords.iter().enumerate() {
        if i > 0 {
            thread::sleep(BETWEEN_CHORDS);
        }
        if pastes || writes(chord) {
            // Not asked about a window that will get nothing anyway.
            check(expected, front())?;
            allowed(field())?;
        }
        check(expected, front())?;
        send(&events(chord))?;
    }
    Ok(())
}

pub fn send_chords(chords: &[Chord], expected: isize) -> Result<(), String> {
    mask();
    type_chords(chords, false, expected, foreground, focused_field, send)
}

/// The clipboard is left alone unless the expected window is in front, with no password field.
/// `restore` is told whether the keys went out.
fn paste_with<T>(
    expected: isize,
    mut front: impl FnMut() -> (isize, bool),
    mut field: impl FnMut() -> Field,
    write: impl FnOnce() -> Result<T, String>,
    send: impl FnMut(&[Key]) -> Result<(), String>,
    restore: impl FnOnce(T, bool),
) -> Result<(), String> {
    check(expected, front())?;
    allowed(field())?;
    let borrowed = write()?;
    let ctrl_v = Chord {
        mods: vec![0x11],
        key: 0x56,
    };
    let pressed = type_chords(&[ctrl_v], true, expected, front, field, send);
    restore(borrowed, pressed.is_ok());
    pressed
}

pub fn paste(text: &str, expected: isize) -> Result<(), String> {
    let write = || clip::borrow(text).ok_or_else(|| "Could not copy it".to_owned());
    let restore = |borrowed, pressed| {
        if pressed {
            thread::sleep(PASTE_WAIT);
        }
        clip::give_back(borrowed);
    };
    mask();
    paste_with(expected, foreground, focused_field, write, send, restore)
}

/// A key Windows itself acts on, such as mute, so no window is expected.
pub fn press_system_key(vk: u16) -> Result<(), String> {
    mask();
    send(&released())?;
    send(&events(&Chord {
        mods: Vec::new(),
        key: vk,
    }))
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

    fn chord(key: u16) -> Chord {
        Chord {
            mods: Vec::new(),
            key,
        }
    }

    #[test]
    fn only_the_expected_window_may_be_typed_into() {
        assert!(check(5, (5, false)).is_ok());
        for (expected, front) in [
            (5, (6, false)),
            (5, (0, false)),
            (0, (0, false)),
            (5, (5, true)),
        ] {
            assert_eq!(check(expected, front), Err(NO_RETURN.to_owned()));
        }
    }

    #[test]
    fn a_focus_change_between_chords_sends_only_the_first() {
        let mut fronts = [5, 6].into_iter();
        let mut sent = Vec::new();
        let got = type_chords(
            &[chord(0x74), chord(0x75)],
            false,
            5,
            || (fronts.next().unwrap_or(0), false),
            || panic!("F5 writes nothing"),
            |keys| {
                sent.push(keys.to_vec());
                Ok(())
            },
        );
        assert_eq!(got, Err(NO_RETURN.to_owned()));
        assert_eq!(sent, [released(), events(&chord(0x74))]);
    }

    #[test]
    fn only_chords_that_write_are_kept_out_of_password_fields() {
        let with = |mods: &[u16], key| {
            writes(&Chord {
                mods: mods.to_vec(),
                key,
            })
        };
        for (mods, key) in [
            (&[][..], 0x41),
            (&[0x10], 0x31),
            (&[], 0x0D),
            (&[0x11, 0x12], 0x45),
            (&[0x10], 0x2D),
        ] {
            assert!(with(mods, key), "{mods:?} {key}");
        }
        for (mods, key) in [
            (&[0x11][..], 0x57),
            (&[0x12], 0x41),
            (&[0x5B], 0x52),
            (&[], 0x74),
            (&[], 0x1B),
            (&[], 0x25),
        ] {
            assert!(!with(mods, key), "{mods:?} {key}");
        }
    }

    #[test]
    fn a_password_field_or_an_unknown_one_gets_nothing() {
        for (field, why) in [(Field::Password, PASSWORD), (Field::Unknown, UNCHECKED)] {
            let pasted = paste_with(
                5,
                || (5, false),
                || field,
                || -> Result<(), String> { panic!("the clipboard was written") },
                |_| panic!("keys were sent"),
                |(), _| panic!("nothing to give back"),
            );
            assert_eq!(pasted, Err(why.to_owned()));
            let mut sent = Vec::new();
            let typed = type_chords(
                &[chord(0x41)],
                false,
                5,
                || (5, false),
                || field,
                |keys| {
                    sent.push(keys.to_vec());
                    Ok(())
                },
            );
            assert_eq!(typed, Err(why.to_owned()));
            assert_eq!(sent, [released()]);
        }
    }

    #[test]
    fn the_clipboard_is_given_back_when_the_field_changes_before_the_keys() {
        let mut fields = [Field::Plain, Field::Password].into_iter();
        let mut restored = None;
        let got = paste_with(
            5,
            || (5, false),
            || fields.next().unwrap_or(Field::Unknown),
            || Ok(()),
            |_| Ok(()),
            |(), pressed| restored = Some(pressed),
        );
        assert_eq!(got, Err(PASSWORD.to_owned()));
        assert_eq!(restored, Some(false));
    }

    #[test]
    fn a_paste_into_the_wrong_window_touches_nothing() {
        let got = paste_with(
            5,
            || (6, false),
            || panic!("asked about another window"),
            || -> Result<(), String> { panic!("the clipboard was written") },
            |_| panic!("keys were sent"),
            |(), _| panic!("nothing to give back"),
        );
        assert_eq!(got, Err(NO_RETURN.to_owned()));
    }

    #[test]
    fn a_partly_accepted_batch_lets_its_keys_up_again() {
        let batch = events(&Chord {
            mods: vec![0x11, 0x10],
            key: 0x50,
        });
        let mut calls = Vec::new();
        let got = send_batch(&batch, |keys| {
            calls.push(keys.to_vec());
            2
        });
        assert_eq!(got, Err(BLOCKED.to_owned()));
        let up = |vk| Key { vk, up: true };
        assert_eq!(calls[1..], [vec![up(0x10), up(0x11)]]);
    }

    #[test]
    fn only_the_modifiers_still_down_are_released() {
        let all = released_of(|_| true);
        assert!(all.iter().all(|k| k.up));
        assert_eq!(all.len(), MODIFIERS.len());
        assert_eq!(released_of(|vk| vk == 0x5B), [Key { vk: 0x5B, up: true }]);
        assert!(released_of(|_| false).is_empty());
    }
}
