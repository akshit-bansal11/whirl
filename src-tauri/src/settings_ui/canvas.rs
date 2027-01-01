//! The window procedures of the wheel, the steps and the new items, and the pictures on them.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{AlphaBlend, BLENDFUNCTION, HDC};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, GA_ROOT, GetAncestor, GetDlgCtrlID, GetParent, IDC_HAND, LoadCursorW, SendMessageW,
    SetCursor, WM_COMMAND, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR,
};

use super::controls::{LB_GETCURSEL, own_procedure, post, send};
use super::window::{APP_PRESS, APP_STEP};
use crate::paint::{Painter, Surface, rgb};

/// One icon as a picture, in a GDI colour.
pub fn glyph(painter: &mut Painter, name: &str, side: i32, ink: COLORREF) -> Option<Surface> {
    // GDI keeps red low, `rgb` wants it high.
    let ink = ((ink.0 & 0xff) << 16) | (ink.0 & 0xff00) | ((ink.0 >> 16) & 0xff);
    painter
        .glyph(name, u32::try_from(side).unwrap_or(1), rgb(ink))
        .ok()
}

/// Puts a premultiplied picture, `side` pixels square, on `dc`.
pub fn blend(dc: HDC, picture: &Surface, x: i32, y: i32, side: i32, alpha: u8) {
    let function = BLENDFUNCTION {
        BlendOp: 0, // AC_SRC_OVER
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: 1, // AC_SRC_ALPHA
    };
    let size = picture.size as i32;
    // SAFETY: both DCs live through the call.
    let _ = unsafe { AlphaBlend(dc, x, y, side, side, picture.dc, 0, 0, size, size, function) };
}

fn top_of(window: HWND) -> HWND {
    // SAFETY: a plain query.
    unsafe { GetAncestor(window, GA_ROOT) }
}

pub unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            super::window::paint_canvas(top_of(window), window);
            LRESULT(0)
        }
        // The list would choose a row by where the pointer is: the wheel chooses.
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            // SAFETY: our own control.
            let _ = unsafe { SetFocus(Some(window)) };
            super::window::press_canvas(top_of(window), lparam);
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_MOUSEMOVE => LRESULT(0),
        WM_KEYDOWN => {
            // SAFETY: a plain query.
            let ctrl = unsafe { GetKeyState(0x11) } < 0;
            post(top_of(window), APP_PRESS, wparam.0, isize::from(ctrl));
            LRESULT(0)
        }
        _ => own_procedure(window, message, wparam, lparam),
    }
}

/// The preview of the look: a picture, drawn by the window.
pub unsafe extern "system" fn preview_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            super::window::paint_preview(top_of(window), window);
            LRESULT(0)
        }
        _ => own_procedure(window, message, wparam, lparam),
    }
}

/// A step can be dragged onto another place, or moved with Ctrl and the arrows.
pub unsafe extern "system" fn steps_procedure(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    thread_local!(static FROM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });
    let under = || {
        // LB_ITEMFROMPOINT; the high word says the point is outside the rows.
        let found = send(list, 0x1a9, 0, lparam.0);
        ((found >> 16) & 0xffff == 0).then_some((found & 0xffff) as usize)
    };
    match message {
        WM_LBUTTONDOWN => FROM.set(under()),
        WM_LBUTTONUP => {
            if let (Some(from), Some(to)) = (FROM.take(), under())
                && from != to
            {
                post(top_of(list), APP_STEP, from, to as isize);
            }
        }
        // SAFETY: a plain query.
        WM_KEYDOWN if unsafe { GetKeyState(0x11) } < 0 && matches!(wparam.0, 0x26 | 0x28) => {
            if let Ok(from) = usize::try_from(send(list, LB_GETCURSEL, 0, 0)) {
                let to = if wparam.0 == 0x26 {
                    from.saturating_sub(1)
                } else {
                    from + 1
                };
                post(top_of(list), APP_STEP, from, to as isize);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    own_procedure(list, message, wparam, lparam)
}

/// A new item of the row can be dragged: the window takes the mouse from the button.
pub unsafe extern "system" fn tile_procedure(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A screen reader's "press" is BM_CLICK, which would otherwise arrive as a press of the
    // mouse that is never let go.
    if message == BM_CLICK {
        // SAFETY: our own button and its parent.
        unsafe {
            if let Ok(parent) = GetParent(button) {
                let id = GetDlgCtrlID(button) as u16 as usize;
                SendMessageW(
                    parent,
                    WM_COMMAND,
                    Some(WPARAM(id)),
                    Some(LPARAM(button.0 as isize)),
                );
            }
        }
        return LRESULT(0);
    }
    if message == WM_SETCURSOR {
        // SAFETY: a system cursor.
        unsafe {
            if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                SetCursor(Some(hand));
                return LRESULT(1);
            }
        }
    }
    if matches!(message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
        super::window::press_tile(top_of(button), button, lparam);
        return LRESULT(0);
    }
    own_procedure(button, message, wparam, lparam)
}
