//! One Whirl per user session: a named mutex, and a message that asks the running one to open.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
    RegisterWindowMessageW,
};
use windows::core::{PCWSTR, w};

/// The class of the shell window, which the installer looks for too.
pub const CLASS: PCWSTR = w!("WhirlShell");
/// `Local\` keeps the name to this session.
const MUTEX: PCWSTR = w!("Local\\WhirlRunning");

/// The message a second start sends. It carries no data.
pub fn open_message() -> u32 {
    // SAFETY: a NUL-terminated literal.
    unsafe { RegisterWindowMessageW(w!("WhirlOpenWheel")) }
}

/// Held while this is the running Whirl.
pub struct Guard(HANDLE);

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once. A failure leaves it to process exit.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None` when another Whirl runs; it has then been asked to open the wheel.
pub fn claim() -> Option<Guard> {
    // SAFETY: a NUL-terminated literal and default security.
    let mutex = unsafe { CreateMutexW(None, false, MUTEX) };
    // SAFETY: reads the thread's last error, set by the call above.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    match mutex {
        Ok(handle) if !existed => Some(Guard(handle)),
        other => {
            drop(other.map(Guard));
            signal();
            None
        }
    }
}

fn signal() {
    // The running one may still be on its way to creating its window.
    for _ in 0..20 {
        // SAFETY: a NUL-terminated class name; the window handle is only used as a target.
        if let Ok(window) = unsafe { FindWindowW(CLASS, PCWSTR::null()) } {
            let mut process = 0;
            // SAFETY: plain calls; `process` outlives the first.
            unsafe {
                GetWindowThreadProcessId(window, Some(&mut process));
                // So that the wheel may come to the front. Refusal only costs the focus.
                let _ = AllowSetForegroundWindow(process);
                if let Err(e) =
                    PostMessageW(Some(window), open_message(), WPARAM(0), LPARAM(0))
                {
                    tracing::warn!("second start not passed on: {e}");
                }
            }
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    tracing::warn!("second start not passed on: no window");
}
