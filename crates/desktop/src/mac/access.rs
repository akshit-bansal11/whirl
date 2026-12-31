//! Accessibility, the one permission Whirl asks for: not at the start, but the first time an
//! action needs it. macOS gives it to the running program, so the same action works right after.

use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::run::QUIET;

use super::launch;
use super::sys::{Id, ns, on_main};

/// Said in the wheel when an action cannot run without the permission, from the second time on.
pub const NEEDED: &str = "Whirl needs Accessibility to type and to reach windows. Turn it on in \
                          System Settings, then try again.";
const PANE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// The system's prompt has been asked for.
static ASKED: AtomicBool = AtomicBool::new(false);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Id) -> u8;
}

pub fn trusted() -> bool {
    // SAFETY: only asks about this program.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// The system's own prompt, which also puts Whirl into the list of the settings page.
fn prompt() {
    autoreleasepool(|_| {
        // SAFETY: a dictionary of one entry, `kAXTrustedCheckOptionPrompt`, which the call reads.
        unsafe {
            let yes: Id = msg_send![class!(NSNumber), numberWithBool: true];
            let options: Id = msg_send![class!(NSDictionary), dictionaryWithObject: yes, forKey: &*ns("AXTrustedCheckOptionPrompt")];
            AXIsProcessTrustedWithOptions(options);
        }
    });
}

/// `Ok` with the permission. Without it: the first time the system's prompt alone, since the wheel's
/// message would cover its button, and later the words why.
pub fn needed() -> Result<(), String> {
    if trusted() {
        return Ok(());
    }
    if !ASKED.swap(true, Ordering::Relaxed) {
        tracing::info!("accessibility asked");
        on_main(prompt);
        return Err(QUIET.to_owned());
    }
    Err(NEEDED.to_owned())
}

/// The settings page where it is turned on.
pub fn open_settings() {
    if launch::open(PANE).is_err() {
        tracing::warn!("settings page did not open");
    }
}
