//! The wheel window: a plain layered window with per-pixel alpha. Fully clear pixels let the mouse
//! through to what is behind.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use whirl_core::layout::{Bounds, Rect, wheel_bounds};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetMonitorInfoW, HDC, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetForegroundWindow, HWND_TOPMOST, IDC_HAND,
    LoadCursorW, PostMessageW, RegisterClassExW, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ULW_ALPHA,
    UpdateLayeredWindow, WM_APP, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{Result, w};

use crate::ui;

static HANDLE: AtomicIsize = AtomicIsize::new(0);

fn raw(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// The wheel window, once it is made. Readable from any thread.
pub fn handle() -> Option<isize> {
    Some(HANDLE.load(Ordering::Relaxed)).filter(|&hwnd| hwnd != 0)
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A panic must not cross into Windows.
    let handled = std::panic::catch_unwind(|| ui::message(hwnd.0 as isize, msg, wparam, lparam));
    match handled {
        Ok(Some(result)) => result,
        // SAFETY: the arguments are the ones this message arrived with.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Makes the hidden window on this thread. Once.
pub fn create() -> Result<HWND> {
    let class = w!("WhirlWheel");
    // SAFETY: the class and the procedure live as long as the program.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let registration = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&registration);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class,
            w!("Whirl"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    HANDLE.store(hwnd.0 as isize, Ordering::Relaxed);
    Ok(hwnd)
}

/// Tells the window that work is queued for its thread. From any thread.
pub fn wake() {
    let Some(hwnd) = handle() else {
        return;
    };
    // SAFETY: posting carries no pointers.
    if let Err(e) = unsafe { PostMessageW(Some(raw(hwnd)), WM_APP, WPARAM(0), LPARAM(0)) } {
        tracing::warn!("main thread unavailable: {e}");
    }
}

/// The message that asks the wheel to draw the next frame of a movement.
pub const WM_FRAME: u32 = WM_APP + 1;

/// Asks for a frame. From any thread. False when there is no window to ask.
pub fn frame() -> bool {
    // SAFETY: posting carries no pointers.
    handle().is_some_and(|hwnd| {
        unsafe { PostMessageW(Some(raw(hwnd)), WM_FRAME, WPARAM(0), LPARAM(0)) }.is_ok()
    })
}

/// Bounds for a wheel at the cursor, inside the work area of the monitor under it.
pub fn place() -> Option<Bounds> {
    let mut cursor = POINT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: plain calls that fill the values passed in, which outlive them.
    unsafe {
        GetCursorPos(&mut cursor).ok()?;
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        // On failure the wheel is drawn at 100 %.
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    let area = info.rcWork;
    let work = Rect {
        x: area.left,
        y: area.top,
        w: (area.right - area.left).unsigned_abs(),
        h: (area.bottom - area.top).unsigned_abs(),
    };
    Some(wheel_bounds(
        (cursor.x, cursor.y),
        work,
        f64::from(dpi) / 96.0 * ui::wheel_factor(),
    ))
}

#[cfg(test)]
thread_local! {
    /// How many of the next calls of `present` fail.
    pub static FAILS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Replaces what the window shows with the bitmap in `dc`, at `bounds`, faded to `alpha`.
pub fn present(dc: HDC, bounds: Bounds, alpha: u8) -> Result<()> {
    #[cfg(test)]
    if FAILS.with(|left| left.replace(left.get().saturating_sub(1))) > 0 {
        return Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::E_FAIL,
        ));
    }
    let Some(hwnd) = handle() else {
        return Ok(());
    };
    // Each test draws on its own thread, while the handle is the whole program's: a window another
    // test made, perhaps gone by now, counts as none.
    #[cfg(test)]
    // SAFETY: both only read; a handle that is no window gives 0.
    if unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(raw(hwnd), None)
            != windows::Win32::System::Threading::GetCurrentThreadId()
    } {
        return Ok(());
    }
    let position = POINT {
        x: bounds.x,
        y: bounds.y,
    };
    let size = SIZE {
        cx: bounds.size as i32,
        cy: bounds.size as i32,
    };
    let origin = POINT::default();
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the values outlive the call, and `dc` holds a bitmap of at least `size`.
    unsafe {
        UpdateLayeredWindow(
            raw(hwnd),
            None,
            Some(&position),
            Some(&size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}

/// Puts the window on top at `b` without giving it focus.
pub fn show_noactivate(b: Bounds) {
    let Some(hwnd) = handle() else {
        return;
    };
    let size = b.size as i32;
    // SAFETY: plain window call on our own window.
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

pub fn hide() {
    let Some(hwnd) = handle() else {
        return;
    };
    // SAFETY: plain window call on our own window.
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
