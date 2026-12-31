//! What Accessibility is used to read and do: the selected text, whether a password field has
//! the keyboard, the windows of a program and raising one. Without the permission every call
//! here answers with nothing.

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
}

/// How long the program in front has to answer when the wheel opens.
const SELECTION_WAIT: f32 = 0.06;
/// How long any other question waits for a program that hangs.
const WAIT: f32 = 0.25;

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

/// A string as CoreFoundation takes it: the same object.
fn cf(string: &objc2_foundation::NSString) -> Ref {
    std::ptr::from_ref(string).cast()
}

fn attribute(element: Ref, name: &str) -> Option<Owned> {
    let mut value: Ref = std::ptr::null();
    let name = ns(name);
    // SAFETY: a live element and a string; the call fills `value` with an object of our own.
    let status = unsafe { AXUIElementCopyAttributeValue(element, cf(&name), &mut value) };
    if status == 0 { owned(value) } else { None }
}

fn string(element: Ref, name: &str) -> Option<String> {
    let value = attribute(element, name)?;
    // These attributes are strings.
    text(value.0 as Id)
}

/// The element that has the keyboard.
fn focused(wait: f32) -> Option<Owned> {
    // SAFETY: makes the element of the whole system; the time set on it holds for every question.
    let system = owned(unsafe { AXUIElementCreateSystemWide() })?;
    // SAFETY: a live element.
    unsafe { AXUIElementSetMessagingTimeout(system.0, wait) };
    attribute(system.0, "AXFocusedUIElement")
}

fn is_secure(element: Ref) -> bool {
    string(element, "AXSubrole").as_deref() == Some("AXSecureTextField")
}

/// A password field has the keyboard: nothing is typed or pasted into it, or read from it.
pub fn password() -> bool {
    // SAFETY: only asks; a password field turns this on in AppKit and in the browsers.
    let secure = unsafe { IsSecureEventInputEnabled() } != 0;
    secure || focused(WAIT).is_some_and(|element| is_secure(element.0))
}

/// The selected text of the program in front. Nothing read here is logged.
pub fn selection() -> Option<String> {
    let element = focused(SELECTION_WAIT)?;
    if is_secure(element.0) {
        return None;
    }
    string(element.0, "AXSelectedText").filter(|text| !text.trim().is_empty())
}

/// The windows last listed: their program and element.
static LISTED: Mutex<Vec<(i32, Owned)>> = Mutex::new(Vec::new());

/// Forgets the windows of an earlier list.
pub fn forget() {
    LISTED.lock().unwrap_or_else(PoisonError::into_inner).clear();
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
    let Some(all) = attribute(program.0, "AXWindows") else {
        return Vec::new();
    };
    let mut listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
    items(all.0 as Id)
        .into_iter()
        .filter_map(|window| {
            let window: Ref = window.cast_const().cast();
            let title = string(window, "AXTitle").filter(|title| !title.trim().is_empty())?;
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
