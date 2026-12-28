//! One Whirl per user session: a named mutex, and a message that asks the running one to open.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, RegisterWindowMessageW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW,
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

/// What the running one answers to the message.
pub const OPENED: isize = 1;
pub const QUITTING: isize = 2;
/// Longer than a running Whirl takes to finish a conversion and go.
const TAKE_OVER: Duration = Duration::from_secs(20);

/// `None` when another Whirl runs; it has then been asked to open the wheel. One that is
/// quitting, or has no window yet, is waited for.
pub fn claim() -> Option<Guard> {
    let end = Instant::now() + TAKE_OVER;
    loop {
        // SAFETY: a NUL-terminated literal and default security.
        let mutex = unsafe { CreateMutexW(None, false, MUTEX) };
        // SAFETY: reads the thread's last error, set by the call above.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        match mutex {
            Ok(handle) if !existed => return Some(Guard(handle)),
            // Closed again at once, so that it does not keep the name alive.
            other => drop(other.map(Guard)),
        }
        if signal() {
            return None;
        }
        if Instant::now() >= end {
            tracing::warn!("second start not passed on");
            return None;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// True when the running one took the request.
fn signal() -> bool {
    // SAFETY: a NUL-terminated class name; the window handle is only used as a target.
    let Ok(window) = (unsafe { FindWindowW(CLASS, PCWSTR::null()) }) else {
        return false;
    };
    let mut process = 0;
    let mut answer = 0;
    // SAFETY: plain calls; `process` and `answer` outlive them, and the message carries no data.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        // So that the wheel may come to the front. Refusal only costs the focus.
        let _ = AllowSetForegroundWindow(process);
        SendMessageTimeoutW(
            window,
            open_message(),
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut answer),
        );
    }
    answer == OPENED as usize
}
