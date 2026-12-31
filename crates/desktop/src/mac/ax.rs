//! What Accessibility is used to read and do: the selected text, whether a password field has
//! the keyboard, the windows of a program and raising one. Without the permission every call
//! here answers with nothing. What another program hands over is looked at before it is used.

use std::sync::{Mutex, PoisonError};

use super::sys::{Id, Ref, items, ns, text};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, attribute: Ref, value: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(element: Ref, attribute: Ref, value: Ref) -> i32;
    fn AXUIElementPerformAction(element: Ref, action: Ref) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementGetTypeID() -> usize;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    #[link_name = "kCFBooleanTrue"]
    static CF_TRUE: Ref;
    fn CFRetain(object: Ref) -> Ref;
    fn CFRelease(object: Ref);
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
}

/// How long the program in front has to answer when the wheel opens.
const SELECTION_WAIT: f32 = 0.06;
/// How long any other question waits for a program that hangs.
const WAIT: f32 = 0.25;

// Errors of `AXError.h`.
const WRONG_TYPE: i32 = -25201;
const UNSUPPORTED: i32 = -25205;
const NOT_IMPLEMENTED: i32 = -25208;
const NO_VALUE: i32 = -25212;

/// What the field with the keyboard is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Password,
    Plain,
    /// The program did not say in time, or not in a way that can be read.
    Unknown,
}

/// What an answer for the field's subrole, or an error on the way to it, says. A program that
/// offers no field or no subrole at all, as many terminals do, is not a password field.
fn judge(subrole: Result<&str, i32>) -> Field {
    match subrole {
        Ok("AXSecureTextField") => Field::Password,
        Ok(_) | Err(NO_VALUE | UNSUPPORTED | NOT_IMPLEMENTED) => Field::Plain,
        Err(_) => Field::Unknown,
    }
}

/// An object that was made or copied for us, released when dropped.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: not null, and ours to release once.
        unsafe { CFRelease(self.0) };
    }
}

// SAFETY: an accessibility element may be used from any thread; it is only read from the list
// under its lock.
unsafe impl Send for Owned {}

fn owned(object: Ref) -> Option<Owned> {
    (!object.is_null()).then_some(Owned(object))
}

/// Whether `object`, which is not null, is of the kind `kind` numbers.
fn is_a(object: Ref, kind: unsafe extern "C" fn() -> usize) -> bool {
    // SAFETY: a live CoreFoundation object; `kind` only names a type.
    unsafe { CFGetTypeID(object) == kind() }
}

/// A string as CoreFoundation takes it: the same object.
fn cf(string: &objc2_foundation::NSString) -> Ref {
    std::ptr::from_ref(string).cast()
}

fn attribute(element: Ref, name: &str) -> Result<Owned, i32> {
    let mut value: Ref = std::ptr::null();
    let name = ns(name);
    // SAFETY: a live element and a string; the call fills `value` with an object of our own.
    let status = unsafe { AXUIElementCopyAttributeValue(element, cf(&name), &mut value) };
    if status == 0 {
        owned(value).ok_or(NO_VALUE)
    } else {
        Err(status)
    }
}

fn string(element: Ref, name: &str) -> Result<String, i32> {
    let value = attribute(element, name)?;
    if !is_a(value.0, CFStringGetTypeID) {
        return Err(WRONG_TYPE);
    }
    text(value.0 as Id).ok_or(NO_VALUE)
}

/// The element that has the keyboard.
fn focused(wait: f32) -> Result<Owned, i32> {
    // SAFETY: makes the element of the whole system; the time set on it holds for every question.
    let system = owned(unsafe { AXUIElementCreateSystemWide() }).ok_or(WRONG_TYPE)?;
    // SAFETY: a live element.
    unsafe { AXUIElementSetMessagingTimeout(system.0, wait) };
    let element = attribute(system.0, "AXFocusedUIElement")?;
    if is_a(element.0, AXUIElementGetTypeID) {
        Ok(element)
    } else {
        Err(WRONG_TYPE)
    }
}

/// The system keeps what is typed from other programs: a password is being entered.
fn secure_input() -> bool {
    // SAFETY: only asks; a password field turns this on in AppKit and in the browsers.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Whether a password field has the keyboard.
pub fn field() -> Field {
    if secure_input() {
        return Field::Password;
    }
    match focused(WAIT) {
        Ok(element) => judge(string(element.0, "AXSubrole").as_deref().map_err(|&e| e)),
        Err(error) => judge(Err(error)),
    }
}

/// The selected text of the program in front. Nothing read here is logged.
pub fn selection() -> Option<String> {
    if secure_input() {
        return None;
    }
    let element = focused(SELECTION_WAIT).ok()?;
    let subrole = string(element.0, "AXSubrole");
    if judge(subrole.as_deref().map_err(|&e| e)) != Field::Plain {
        return None;
    }
    string(element.0, "AXSelectedText")
        .ok()
        .filter(|text| !text.trim().is_empty())
}

/// The windows last listed: their program and element.
static LISTED: Mutex<Vec<(i32, Owned)>> = Mutex::new(Vec::new());

/// Forgets the windows of an earlier list.
pub fn forget() {
    LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

/// The windows of the program `pid` that have a title: each as its number in the list, and the
/// title.
pub fn windows(pid: i32) -> Vec<(usize, String)> {
    // SAFETY: makes the element of a program; one that has ended answers no question.
    let Some(program) = owned(unsafe { AXUIElementCreateApplication(pid) }) else {
        return Vec::new();
    };
    // SAFETY: a live element.
    unsafe { AXUIElementSetMessagingTimeout(program.0, WAIT) };
    let Ok(all) = attribute(program.0, "AXWindows") else {
        return Vec::new();
    };
    if !is_a(all.0, CFArrayGetTypeID) {
        return Vec::new();
    }
    let mut listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    items(all.0 as Id)
        .into_iter()
        .filter_map(|window| {
            let window: Ref = window.cast_const().cast();
            if window.is_null() || !is_a(window, AXUIElementGetTypeID) {
                return None;
            }
            let title = string(window, "AXTitle")
                .ok()
                .filter(|title| !title.trim().is_empty())?;
            // SAFETY: an element of the array, kept beyond it.
            let kept = owned(unsafe { CFRetain(window) })?;
            listed.push((pid, kept));
            Some((listed.len() - 1, title))
        })
        .collect()
}

/// Puts the listed window `number` in front of the others of its program: the program, or none
/// when the window is gone.
pub fn raise(number: usize) -> Option<i32> {
    let listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    let (pid, window) = listed.get(number)?;
    let (action, main) = (ns("AXRaise"), ns("AXMain"));
    // SAFETY: a live element; a window that is gone answers with an error.
    let raised = unsafe {
        AXUIElementSetAttributeValue(window.0, cf(&main), CF_TRUE);
        AXUIElementPerformAction(window.0, cf(&action))
    };
    (raised == 0).then_some(*pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_does_not_answer_is_not_typed_into() {
        assert_eq!(judge(Ok("AXSecureTextField")), Field::Password);
        assert_eq!(judge(Ok("AXSearchField")), Field::Plain);
        for none in [NO_VALUE, UNSUPPORTED, NOT_IMPLEMENTED] {
            assert_eq!(judge(Err(none)), Field::Plain);
        }
        // Could not complete, a failure, an element that is gone, a value of another type.
        for error in [-25204, -25200, -25202, WRONG_TYPE] {
            assert_eq!(judge(Err(error)), Field::Unknown);
        }
    }
}
