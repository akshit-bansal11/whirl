//! A grid of icons: a list box that draws its rows as cells, so that the names, the selection and
//! the keyboard are the list's own.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawFocusRect, EndPaint, FillRect, InvalidateRect,
    PAINTSTRUCT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP,
};
use windows::core::Result;

use super::controls::{
    LB_GETCURSEL, client, drawn_list, own_procedure, post, send, set_rows, set_selected, subclass,
};
use super::icon_source::Icon;
use super::look::Look;
use super::window::{APP_FORGET, APP_GRID, faces};
use crate::paint::Painter;

/// The side of a cell, in logical units.
pub const CELL: i32 = 42;

#[derive(Default)]
struct Grid {
    icons: Vec<Icon>,
    /// The first row on screen.
    top: usize,
    /// The cell under the pointer.
    hover: Option<usize>,
}

/// The cells share the whole width, so their width is not quite their height.
fn across(window: HWND, cell: i32) -> i32 {
    let (columns, _) = shape(window, cell);
    client(window).right / i32::try_from(columns).unwrap_or(1).max(1)
}

thread_local! {
    static GRIDS: RefCell<HashMap<isize, Grid>> = RefCell::default();
}

fn with<R: Default>(window: HWND, f: impl FnOnce(&mut Grid) -> R) -> R {
    GRIDS.with(|grids| {
        grids
            .try_borrow_mut()
            .map(|mut grids| f(grids.entry(window.0 as isize).or_default()))
            .unwrap_or_default()
    })
}

pub fn create(look: &Look, panel: HWND, id: usize) -> Result<HWND> {
    let window = drawn_list(look, panel, id, 0)?;
    subclass(window, procedure);
    Ok(window)
}

pub fn update(window: HWND, icons: &[Icon], selected: Option<usize>) {
    let names: Vec<String> = icons.iter().map(|i| i.label.clone()).collect();
    set_rows(window, &names, true);
    let changed = with(window, |grid| {
        let changed = grid.icons != icons;
        if changed {
            grid.icons = icons.to_vec();
            grid.top = 0;
        }
        changed
    });
    if changed {
        set_selected(window, selected, true);
    }
    // SAFETY: our own control.
    let _ = unsafe { InvalidateRect(Some(window), None, true) };
}

/// The icon the grid holds at `index`.
pub fn icon_at(window: HWND, index: usize) -> Option<String> {
    with(window, |grid| {
        grid.icons.get(index).map(|icon| icon.name.clone())
    })
}

/// Cells across, and rows that fit.
fn shape(window: HWND, cell: i32) -> (usize, usize) {
    let area = client(window);
    let fit = |length: i32| usize::try_from((length / cell.max(1)).max(1)).unwrap_or(1);
    (fit(area.right), fit(area.bottom))
}

/// Scrolls so that the selected cell is on screen.
fn reveal(window: HWND, cell: i32) {
    let Ok(at) = usize::try_from(send(window, LB_GETCURSEL, 0, 0)) else {
        return;
    };
    let (columns, rows) = shape(window, cell);
    with(window, |grid| {
        let row = at / columns;
        grid.top = grid.top.min(row).max((row + 1).saturating_sub(rows));
    });
}

/// Draws the cells.
pub fn paint(window: HWND, look: &Look, painter: &mut Painter) {
    let mut paint = PAINTSTRUCT::default();
    let cell = look.px(CELL);
    let (columns, rows) = shape(window, cell);
    let wide = across(window, cell);
    let selected = usize::try_from(send(window, LB_GETCURSEL, 0, 0)).ok();
    // SAFETY: between BeginPaint and EndPaint of our own control.
    unsafe {
        let dc = BeginPaint(window, &mut paint);
        FillRect(dc, &client(window), look.card_brush);
        let focused = GetFocus() == window;
        with(window, |grid| {
            let first = grid.top * columns;
            let cells = grid
                .icons
                .iter()
                .enumerate()
                .skip(first)
                // One row more: the half that shows there are more.
                .take(columns * (rows + 1));
            for (i, icon) in cells {
                let at = i - first;
                let x = i32::try_from(at % columns).unwrap_or(0) * wide;
                let y = i32::try_from(at / columns).unwrap_or(0) * cell;
                let rect = windows::Win32::Foundation::RECT {
                    left: x,
                    top: y,
                    right: x + wide,
                    bottom: y + cell,
                };
                let on = selected == Some(i);
                let (back, fore, _) = look.row(0, on);
                let hot = grid.hover == Some(i);
                if look.contrast {
                    if on {
                        let brush = CreateSolidBrush(back);
                        FillRect(dc, &rect, brush);
                        let _ = DeleteObject(brush.into());
                    }
                } else if on || hot {
                    let mut body = rect;
                    body.left += 1;
                    body.right -= 1;
                    body.top += 1;
                    body.bottom -= 1;
                    faces::chip(dc, body, look.px(8), on);
                }
                let side = look.px(22);
                if let Some(glyph) = super::canvas::glyph(painter, &icon.name, side, fore) {
                    let inset = (cell - side) / 2;
                    let left = x + (wide - side) / 2;
                    super::canvas::blend(dc, &glyph, left, y + inset, side, 255);
                }
                if on && focused && look.contrast {
                    let _ = DrawFocusRect(dc, &rect);
                }
            }
        });
        let _ = EndPaint(window, &paint);
    }
}

fn pick(window: HWND) {
    let at = send(window, LB_GETCURSEL, 0, 0);
    // SAFETY: a plain query.
    let top = unsafe { GetAncestor(window, GA_ROOT) };
    if at >= 0 {
        post(top, APP_GRID, at as usize, window.0 as isize);
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: a plain query.
    let top = unsafe { GetAncestor(window, GA_ROOT) };
    let cell = super::window::scaled(top, CELL);
    let redraw = || {
        // SAFETY: our own control.
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    };
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            super::window::paint_grid(top, window);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let x = i32::from((lparam.0 & 0xffff) as u16 as i16);
            let y = i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16);
            let (columns, _) = shape(window, cell);
            let column = usize::try_from(x / across(window, cell).max(1)).unwrap_or(0);
            let row = usize::try_from(y / cell.max(1)).unwrap_or(0);
            let (first, count) = with(window, |g| (g.top * columns, g.icons.len()));
            let at = first + row * columns + column;
            // SAFETY: our own control.
            let _ = unsafe { SetFocus(Some(window)) };
            if column < columns && at < count {
                set_selected(window, Some(at), true);
                pick(window);
            }
            redraw();
            LRESULT(0)
        }
        WM_LBUTTONUP => LRESULT(0),
        // WM_MOUSELEAVE
        0x2a3 => {
            with(window, |g| g.hover = None);
            redraw();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = i32::from((lparam.0 & 0xffff) as u16 as i16);
            let y = i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16);
            let (columns, _) = shape(window, cell);
            let column = usize::try_from(x / across(window, cell).max(1)).unwrap_or(0);
            let row = usize::try_from(y / cell.max(1)).unwrap_or(0);
            let changed = with(window, |g| {
                let at = g.top * columns + row * columns + column;
                let hover = (column < columns && at < g.icons.len()).then_some(at);
                std::mem::replace(&mut g.hover, hover) != hover
            });
            if changed {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                // SAFETY: the struct is as large as it says.
                let _ = unsafe { TrackMouseEvent(&mut track) };
                redraw();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let turned = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
            let (columns, rows) = shape(window, cell);
            with(window, |grid| {
                let last = grid.icons.len().div_ceil(columns).saturating_sub(rows);
                grid.top = if turned > 0 {
                    grid.top.saturating_sub(1)
                } else {
                    (grid.top + 1).min(last)
                };
            });
            redraw();
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x = usize::from((lparam.0 & 0xffff) as u16);
            let y = usize::from(((lparam.0 >> 16) & 0xffff) as u16);
            let (columns, _) = shape(window, cell);
            let side = usize::try_from(cell.max(1)).unwrap_or(1);
            let wide = usize::try_from(across(window, cell).max(1)).unwrap_or(1);
            let (first, count) = with(window, |g| (g.top * columns, g.icons.len()));
            let at = first + y / side * columns + x / wide;
            if x / wide < columns && at < count {
                post(top, APP_FORGET, at, window.0 as isize);
            }
            LRESULT(0)
        }
        // Delete
        WM_KEYDOWN if wparam.0 == 0x2e => {
            if let Ok(at) = usize::try_from(send(window, LB_GETCURSEL, 0, 0)) {
                post(top, APP_FORGET, at, window.0 as isize);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let count = with(window, |g| g.icons.len());
            let (columns, _) = shape(window, cell);
            let at = usize::try_from(send(window, LB_GETCURSEL, 0, 0)).ok();
            let next = match wparam.0 as u32 {
                0xd | 0x20 => {
                    pick(window);
                    return LRESULT(0);
                }
                0x25 => at.map(|i| i.saturating_sub(1)),
                0x27 => at.map(|i| i + 1),
                0x26 => at.map(|i| i.saturating_sub(columns)),
                0x28 => at.map(|i| i + columns),
                0x24 => Some(0),
                0x23 => count.checked_sub(1),
                _ => return own_procedure(window, message, wparam, lparam),
            };
            let next = next.unwrap_or(0).min(count.saturating_sub(1));
            set_selected(window, Some(next), true);
            reveal(window, cell);
            redraw();
            LRESULT(0)
        }
        WM_NCDESTROY => {
            GRIDS.with(|grids| {
                if let Ok(mut grids) = grids.try_borrow_mut() {
                    grids.remove(&(window.0 as isize));
                }
            });
            own_procedure(window, message, wparam, lparam)
        }
        _ => own_procedure(window, message, wparam, lparam),
    }
}
