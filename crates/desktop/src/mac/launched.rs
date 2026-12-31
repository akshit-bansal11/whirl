//! Which program a launch was for, so that what a later step types goes to it and to no other
//! that happens to come to the front.

use std::sync::{Mutex, PoisonError};

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};

use super::sys::{Id, text};

/// What tells the launched program.
#[derive(Debug, PartialEq)]
enum Expected {
    /// The identifier of the bundle that opens what was asked for.
    Bundle(String),
    /// The process group of a typed command.
    Group(i32),
    /// Nothing can be told: no program counts.
    Nothing,
}

static LAST: Mutex<Expected> = Mutex::new(Expected::Nothing);

fn set(expected: Expected) {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = expected;
}

fn matches(expected: &Expected, bundle: Option<&str>, group: i32) -> bool {
    match expected {
        Expected::Bundle(wanted) => bundle.is_some_and(|it| it.eq_ignore_ascii_case(wanted)),
        Expected::Group(wanted) => group == *wanted,
        Expected::Nothing => false,
    }
}

/// The identifier of the application that is `url`, or that opens it. `url` is not nil.
fn bundle_for(url: Id) -> Option<String> {
    autoreleasepool(|_| {
        // SAFETY: reads properties of a URL and a bundle; each step of a nil gives nil.
        unsafe {
            let extension: Id = msg_send![url, pathExtension];
            let application: Id = if text(extension).is_some_and(|e| e == "app") {
                url
            } else {
                let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
                msg_send![workspace, URLForApplicationToOpenURL: url]
            };
            if application.is_null() {
                return None;
            }
            let bundle: Id = msg_send![class!(NSBundle), bundleWithURL: application];
            let identifier: Id = msg_send![bundle, bundleIdentifier];
            text(identifier)
        }
    })
}

/// A file, app, folder or address is being opened.
pub fn opening(url: Id) {
    let bundle = (!url.is_null()).then(|| bundle_for(url)).flatten();
    set(bundle.map_or(Expected::Nothing, Expected::Bundle));
}

/// A typed command runs as the process group `group`.
pub fn running(group: i32) {
    set(Expected::Group(group));
}

/// Whether the program `pid` is the one last launched.
pub fn is(pid: i32) -> bool {
    let bundle = autoreleasepool(|_| {
        // SAFETY: a program that has ended gives nil, and so does its identifier.
        unsafe {
            let program: Id = msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid];
            let identifier: Id = msg_send![program, bundleIdentifier];
            text(identifier)
        }
    });
    // SAFETY: only asks; one that has ended gives -1.
    let group = unsafe { libc::getpgid(pid) };
    let expected = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    matches(&expected, bundle.as_deref(), group)
}

#[cfg(test)]
mod tests {
    use super::super::sys::ns;
    use super::*;

    #[test]
    fn only_the_launched_program_counts() {
        let editor = Expected::Bundle("com.apple.TextEdit".to_owned());
        assert!(matches(&editor, Some("com.apple.textedit"), 7));
        assert!(!matches(&editor, Some("com.apple.Safari"), 7));
        assert!(!matches(&editor, None, 7));
        assert!(matches(&Expected::Group(7), None, 7));
        assert!(!matches(&Expected::Group(7), Some("com.apple.TextEdit"), 8));
        assert!(!matches(&Expected::Nothing, Some("com.apple.TextEdit"), 7));
    }

    #[test]
    fn an_app_is_known_by_its_bundle() {
        // SAFETY: a URL of a path.
        let url: Id = unsafe {
            msg_send![class!(NSURL), fileURLWithPath: &*ns("/System/Applications/TextEdit.app")]
        };
        assert_eq!(bundle_for(url).as_deref(), Some("com.apple.TextEdit"));
    }
}
