//! The wheel window. It is shown and hidden with Win32 so that showing never activates it.

use std::ffi::c_void;

use tauri::{AppHandle, Manager};
use whirl_core::layout::{Bounds, Rect, region_radius, wheel_bounds};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, SetWindowRgn};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST,
    STYLESTRUCT, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    WM_NCACTIVATE, WM_NCPAINT, WM_STYLECHANGING, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

pub const LABEL: &str = "wheel";

fn raw(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

pub fn handle(app: &AppHandle) -> Option<isize> {
    let win = app.get_webview_window(LABEL)?;
    Some(win.hwnd().ok()?.0 as isize)
}

const FRAME: u32 =
    WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;

/// Keeps the frame from coming back and from being painted.
unsafe extern "system" fn frameless(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_NCPAINT => return LRESULT(0),
        // -1 passes the activation on but tells Windows not to repaint the frame.
        // SAFETY: the arguments are the ones this message arrived with, apart from that value.
        WM_NCACTIVATE => return unsafe { DefSubclassProc(hwnd, msg, wparam, LPARAM(-1)) },
        WM_STYLECHANGING if wparam.0 as i32 == GWL_STYLE.0 => {
            // SAFETY: for this message `lparam` points to a STYLESTRUCT that may be changed.
            let style = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
            if style.styleNew & FRAME != 0 {
                style.styleNew = (style.styleNew & !FRAME) | WS_POPUP.0;
                tracing::info!("wheel frame style kept off");
            }
        }
        _ => {}
    }
    // SAFETY: the arguments are the ones this message arrived with.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Takes the frame styles off the window. It draws no frame of its own, but with a window region
/// set Windows painted the hidden title bar over the wheel on activation.
pub fn strip_frame(hwnd: isize) {
    // SAFETY: our own window, called on its thread; the callback lives as long as the program.
    if !unsafe { SetWindowSubclass(raw(hwnd), Some(frameless), 1, 0) }.as_bool() {
        tracing::warn!("frame not guarded");
    }
    let (mut client, mut outer) = (RECT::default(), RECT::default());
    // SAFETY: plain window calls on our own window; both rects outlive the calls.
    let (before, after, done) = unsafe {
        let before = GetWindowLongPtrW(raw(hwnd), GWL_STYLE) as u32;
        let after = (before & !FRAME) | WS_POPUP.0;
        SetWindowLongPtrW(raw(hwnd), GWL_STYLE, after as isize);
        let done = SetWindowPos(
            raw(hwnd),
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        )
        .and_then(|()| GetClientRect(raw(hwnd), &mut client))
        .and_then(|()| GetWindowRect(raw(hwnd), &mut outer));
        (before, after, done)
    };
    if let Err(e) = done {
        tracing::warn!("frame not removed: {e}");
    }
    tracing::info!(
        "wheel frame style={before:#010x}->{after:#010x} client={}x{} window={}x{}",
        client.right - client.left,
        client.bottom - client.top,
        outer.right - outer.left,
        outer.bottom - outer.top,
    );
}

/// Bounds for a wheel at the cursor, inside the work area of the monitor under it.
pub fn place(app: &AppHandle) -> Option<Bounds> {
    let cursor = app.cursor_position().ok()?;
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    let work = Rect {
        x: area.position.x,
        y: area.position.y,
        w: area.size.width,
        h: area.size.height,
    };
    let point = (cursor.x as i32, cursor.y as i32);
    Some(wheel_bounds(point, work, monitor.scale_factor()))
}

pub fn show_noactivate(hwnd: isize, b: Bounds) {
    let size = b.size as i32;
    // Twice: moving to a monitor with another DPI rescales the window after the first call.
    for _ in 0..2 {
        // SAFETY: plain window call; a stale hwnd makes it return an error.
        let shown = unsafe {
            SetWindowPos(
                raw(hwnd),
                Some(HWND_TOPMOST),
                b.x,
                b.y,
                size,
                size,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        if let Err(e) = shown {
            tracing::warn!("show failed: {e}");
        }
    }
}

/// Clips the window to a circle so clicks and drops outside it go to Windows.
pub fn set_region(hwnd: isize, size: u32, ring_open: bool) {
    let c = size as i32 / 2;
    let r = region_radius(size, ring_open);
    // SAFETY: the system owns the region after SetWindowRgn succeeds; nothing else uses it.
    unsafe {
        let region = CreateEllipticRgn(c - r, c - r, c + r + 1, c + r + 1);
        SetWindowRgn(raw(hwnd), Some(region), true);
    }
}

pub fn hide(hwnd: isize) {
    // SAFETY: plain window call; a stale hwnd makes it return an error.
    let hidden = unsafe {
        SetWindowPos(
            raw(hwnd),
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        )
    };
    if let Err(e) = hidden {
        tracing::warn!("hide failed: {e}");
    }
}

pub fn foreground() -> isize {
    // SAFETY: takes no arguments and only reads system state.
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn set_foreground(hwnd: isize) {
    // SAFETY: a stale hwnd makes the call fail, which leaves focus where it is.
    let _ = unsafe { SetForegroundWindow(raw(hwnd)) };
}
