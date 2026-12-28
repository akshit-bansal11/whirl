//! The settings window: plain Win32 controls on a thread of its own. The thread, the window and
//! everything it holds exist only while the window is open.

mod form;
mod look;
#[cfg(test)]
mod tests;
mod window;

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, IsDialogMessageW, IsWindow, MSG, PostMessageW, TranslateMessage,
    WM_CLOSE,
};

use crate::settings::App;

/// The window of the thread that was started last.
static OPEN: Mutex<Option<(isize, JoinHandle<()>)>> = Mutex::new(None);

fn handle(window: isize) -> HWND {
    HWND(window as *mut _)
}

fn post(window: isize, message: u32) {
    // SAFETY: posting to a window that is gone only fails.
    let _ = unsafe { PostMessageW(Some(handle(window)), message, WPARAM(0), LPARAM(0)) };
}

/// Shows the window, creating it when there is none.
pub fn open(app: Arc<dyn App>) {
    open_at(app, None);
}

/// `dpi` overrides the monitor's, for the tests.
fn open_at(app: Arc<dyn App>, dpi: Option<u32>) -> Option<isize> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((window, thread)) = open.take() {
        // SAFETY: only asks whether the handle is a window.
        if !thread.is_finished() && unsafe { IsWindow(Some(handle(window))) }.as_bool() {
            post(window, window::APP_SHOW);
            *open = Some((window, thread));
            return Some(window);
        }
        // It is on its way out, or gone.
        let _ = thread.join();
    }
    let (send, receive) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("settings".to_owned())
        .spawn(move || run(app, dpi, &send));
    let thread = match thread {
        Ok(thread) => thread,
        Err(e) => {
            tracing::warn!("settings failed: {e}");
            return None;
        }
    };
    let Ok(window) = receive.recv() else {
        let _ = thread.join();
        return None;
    };
    *open = Some((window, thread));
    Some(window)
}

/// Closes the window, after it has written a pending edit, and waits for its thread.
pub fn close() {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some((window, thread)) = open {
        post(window, WM_CLOSE);
        if thread.join().is_err() {
            tracing::warn!("settings thread failed");
        }
    }
}

fn run(app: Arc<dyn App>, dpi: Option<u32>, created: &mpsc::Sender<isize>) {
    // SAFETY: changes only this thread.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // Held until the window is gone.
    let _styles = look::Styles::activate();
    let window = match window::create(app, dpi) {
        Ok(window) => window,
        Err(e) => {
            tracing::warn!("settings failed: {e}");
            return;
        }
    };
    tracing::info!("settings open");
    let _ = created.send(window.0 as isize);
    let mut message = MSG::default();
    // SAFETY: a plain message loop for the windows of this thread.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if !window::before_dialog(window, &message)
                && !IsDialogMessageW(window, &message).as_bool()
            {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            window::follow_focus(window);
        }
    }
}
