//! The settings window: plain Win32 controls on a thread of its own. The thread, the window and
//! everything it holds exist only while the window is open.

mod addons_page;
mod canvas;
mod controls;
mod form;
mod grid;
pub mod icon_source;
mod look;
mod pages;
mod slide;
pub mod system;
#[cfg(test)]
mod tests;
mod window;

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Ole::OleUninitialize;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, IsDialogMessageW, IsWindow, MSG, PostMessageW, TranslateMessage,
    WM_CLOSE,
};

use crate::settings::App;

/// What a settings thread and the rest of the program share.
#[derive(Default)]
pub struct Shared {
    /// 0 until the window is made.
    pub window: AtomicIsize,
    /// The Add-ons page was asked for.
    pub addons: AtomicBool,
    /// The person chose to keep editing when asked whether to close.
    pub kept: AtomicBool,
}

struct Running {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

/// The thread that was started last. Never held while waiting for that thread.
static OPEN: Mutex<Option<Running>> = Mutex::new(None);

/// The next time the window shows, it shows the Add-ons page.
static WANT_ADDONS: AtomicBool = AtomicBool::new(false);

pub fn want_addons() {
    WANT_ADDONS.store(true, Ordering::SeqCst);
}

fn wanted_addons() -> bool {
    WANT_ADDONS.swap(false, Ordering::SeqCst)
}

fn lock() -> MutexGuard<'static, Option<Running>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut _)
}

fn post(window: isize, message: u32) {
    // SAFETY: posting to a window that is gone only fails.
    let _ = unsafe { PostMessageW(Some(handle(window)), message, WPARAM(0), LPARAM(0)) };
}

/// Whether the window is open or being made.
pub fn is_open() -> bool {
    lock()
        .as_ref()
        .is_some_and(|running| !running.thread.is_finished())
}

/// Shows the window, creating it when there is none. Returns at once: the window's thread calls
/// back into this one, so this one never waits for it.
pub fn open(app: Arc<dyn App>) {
    open_at(app, None);
}

/// Like `open`, on the Add-ons page.
pub fn open_addons(app: Arc<dyn App>) {
    let Some(shared) = open_at(app, None) else {
        return;
    };
    // The flag first: a window that is still being made looks at it once it is there.
    shared.addons.store(true, Ordering::SeqCst);
    let window = shared.window.load(Ordering::SeqCst);
    if window != 0 {
        post(window, window::APP_ADDONS);
    }
}

/// `dpi` overrides the monitor's, for the tests.
fn open_at(app: Arc<dyn App>, dpi: Option<u32>) -> Option<Arc<Shared>> {
    let mut open = lock();
    if let Some(running) = open.take() {
        let window = running.shared.window.load(Ordering::SeqCst);
        // SAFETY: only asks whether the handle is a window.
        let there = window == 0 || unsafe { IsWindow(Some(handle(window))) }.as_bool();
        if there && !running.thread.is_finished() {
            // One that is still being made shows itself.
            if window != 0 {
                post(window, window::APP_SHOW);
            }
            let shared = running.shared.clone();
            *open = Some(running);
            return Some(shared);
        }
        // Finished, or on its way out: its thread ends by itself.
    }
    let shared = Arc::new(Shared::default());
    let theirs = shared.clone();
    let thread = std::thread::Builder::new()
        .name("settings".to_owned())
        .spawn(move || run(app, dpi, &theirs));
    match thread {
        Ok(thread) => {
            *open = Some(Running {
                shared: shared.clone(),
                thread,
            });
            Some(shared)
        }
        Err(e) => {
            tracing::warn!("settings failed: {e}");
            None
        }
    }
}

/// Closes the window, after it has written a pending edit, and waits for its thread. `false`
/// when an edit cannot be saved and the person keeps editing. Not for the main thread.
#[must_use]
pub fn close() -> bool {
    let mut asked = false;
    loop {
        {
            let mut open = lock();
            let Some(running) = open.as_ref() else {
                return true;
            };
            if running.thread.is_finished() {
                if open.take().is_some_and(|r| r.thread.join().is_err()) {
                    tracing::warn!("settings thread failed");
                }
                return true;
            }
            if asked && running.shared.kept.swap(false, Ordering::SeqCst) {
                return false;
            }
            let window = running.shared.window.load(Ordering::SeqCst);
            if window != 0 && !asked {
                asked = true;
                running.shared.kept.store(false, Ordering::SeqCst);
                post(window, WM_CLOSE);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn run(app: Arc<dyn App>, dpi: Option<u32>, shared: &Arc<Shared>) {
    // SAFETY: changes only this thread.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // Held until the window is gone.
    let _styles = look::Styles::activate();
    let window = match window::create(app, dpi, shared.clone()) {
        Ok(window) => window,
        Err(e) => {
            tracing::warn!("settings failed: {e}");
            return;
        }
    };
    tracing::info!("settings open");
    shared.window.store(window.0 as isize, Ordering::SeqCst);
    if shared.addons.swap(false, Ordering::SeqCst) {
        post(window.0 as isize, window::APP_ADDONS);
    }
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
        // Pairs `create`'s OleInitialize, once the window and its dialogs are gone.
        OleUninitialize();
    }
}
