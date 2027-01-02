//! The soft look of buttons, rows, tiles and field frames, drawn by us. A contrast theme keeps
//! Windows' own, in the system's colours.

use std::cell::RefCell;
use std::collections::HashMap;

use whirl_core::geometry::HUE;
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject, HDC,
    MapWindowPoints, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, RoundRect, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    CDIS_DISABLED, CDIS_FOCUS, CDIS_HOT, CDIS_SELECTED, NMCUSTOMDRAW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{GetParent, GetWindowRect};

use super::super::canvas;
use super::super::controls::{send, text_of};
use super::super::form::{Cmd, Item, Style, TILES, Tile};
use super::super::look::{Look, colour};
use super::{Carried, Win};
use whirl_app::settings_ui::wheel::Target;

const SOFT: u32 = 0x26262a;
const HOVER: u32 = 0x303035;
const CURRENT: u32 = 0x2c2c31;
const ACCENT: u32 = 0xf0b429;
const DANGER: u32 = 0xf4655d;
const DROP: u32 = 0x5a2523;
const EDGE: u32 = 0x3a3a41;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Soft,
    Danger,
    /// A button of an add-on's row: only the first word of its name is drawn.
    Row,
    Nav,
    Tile(Tile),
    Bin,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Face {
    kind: Kind,
    icon: &'static str,
    tint: u32,
    current: bool,
}

thread_local! {
    static FACES: RefCell<HashMap<isize, Face>> = RefCell::default();
}

/// How the button of `cmd` looks.
pub fn face(cmd: Cmd, style: Style, current: bool) -> Face {
    let (mut icon, mut tint) = ("", 0xf4f4f5);
    let kind = match (cmd, style) {
        (_, Style::Nav(name)) => {
            icon = name;
            Kind::Nav
        }
        (Cmd::Add(tile), _) => {
            icon = tile.icon();
            let at = TILES.iter().position(|(t, _)| *t == tile).unwrap_or(0);
            tint = HUE[at % HUE.len()];
            Kind::Tile(tile)
        }
        (Cmd::More, _) => {
            icon = "lib:more";
            tint = 0xa5a5ab;
            Kind::Soft
        }
        (Cmd::Bin, _) => {
            icon = "lib:trash";
            tint = 0xa5a5ab;
            Kind::Bin
        }
        (Cmd::Delete | Cmd::DeleteWheel, _) => Kind::Danger,
        (_, Style::Row(_)) => Kind::Row,
        _ => Kind::Soft,
    };
    Face {
        kind,
        icon,
        tint,
        current,
    }
}

pub fn set(window: HWND, face: Face) {
    let changed =
        FACES.with(|faces| faces.borrow_mut().insert(window.0 as isize, face) != Some(face));
    if changed {
        // SAFETY: our own control.
        let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(Some(window), None, true) };
    }
}

pub fn forget(window: HWND) {
    FACES.with(|faces| faces.borrow_mut().remove(&(window.0 as isize)));
}

fn fill(dc: HDC, area: RECT, rgb: u32) {
    // SAFETY: the brush is made and deleted here.
    unsafe {
        let brush = CreateSolidBrush(colour(rgb));
        FillRect(dc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// A rounded box: filled, outlined, or both.
fn round(dc: HDC, area: RECT, radius: i32, inside: Option<u32>, edge: Option<(u32, i32)>) {
    // SAFETY: what is made here is selected out and deleted here.
    unsafe {
        let brush = inside.map(|rgb| CreateSolidBrush(colour(rgb)));
        let (rgb, width) = edge.or(inside.map(|rgb| (rgb, 1))).unwrap_or((SOFT, 1));
        let pen = CreatePen(PS_SOLID, width, colour(rgb));
        let old_pen = SelectObject(dc, pen.into());
        let old_brush = SelectObject(
            dc,
            brush.map_or_else(|| GetStockObject(NULL_BRUSH), Into::into),
        );
        let _ = RoundRect(
            dc,
            area.left,
            area.top,
            area.right,
            area.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(pen.into());
        if let Some(brush) = brush {
            let _ = DeleteObject(brush.into());
        }
    }
}

fn text(dc: HDC, value: &str, mut area: RECT, rgb: COLORREF, centred: bool) {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    let mut flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
    if centred {
        flags |= DT_CENTER;
    }
    // SAFETY: drawing on the DC we were given.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, rgb);
        DrawTextW(dc, &mut wide, &mut area, flags);
    }
}

fn icon(win: &Win, dc: HDC, name: &str, (x, y): (i32, i32), side: i32, rgb: u32) {
    if let Ok(mut art) = win.art.try_borrow_mut()
        && let Some(painter) = art.painter()
        && let Some(glyph) = canvas::glyph(painter, name, side, colour(rgb))
    {
        canvas::blend(dc, &glyph, x, y, side, 255);
    }
}

pub(super) fn paint(win: &Win, draw: &NMCUSTOMDRAW) {
    let look = &win.look;
    let px = |v| look.px(v);
    let window = draw.hdr.hwndFrom;
    let (dc, mut area) = (draw.hdc, draw.rc);
    let state = draw.uItemState.0;
    let hot = state & CDIS_HOT.0 != 0;
    let pressed = state & CDIS_SELECTED.0 != 0;
    let off = state & CDIS_DISABLED.0 != 0;
    let face = FACES
        .with(|faces| faces.borrow().get(&(window.0 as isize)).copied())
        .unwrap_or_else(|| face(Cmd::Retry, Style::Push, false));
    // SAFETY: a plain query.
    let in_panel = unsafe { GetParent(window) }.is_ok_and(|parent| parent == win.panel);
    let behind = if in_panel { look.card } else { look.background };
    // SAFETY: the brush is made and deleted here.
    unsafe {
        let brush = CreateSolidBrush(behind);
        FillRect(dc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
    let label = text_of(window);
    let drag = win.drag.get().filter(|d| d.moving);
    let ink = if off { colour(0x8b8b92) } else { look.text };
    let radius = px(8);
    let soft = if pressed || hot { HOVER } else { SOFT };
    let small = look.fonts().small;
    match face.kind {
        Kind::Nav => {
            if face.current {
                round(dc, area, radius, Some(CURRENT), None);
                let bar = RECT {
                    left: area.left,
                    top: area.top + px(7),
                    right: area.left + px(3),
                    bottom: area.bottom - px(7),
                };
                fill(dc, bar, ACCENT);
            } else if hot {
                round(dc, area, radius, Some(SOFT), None);
            }
            area.left += px(12);
            area.right -= px(12);
            if !face.icon.is_empty() {
                let side = px(16);
                let y = area.top + (area.bottom - area.top - side) / 2;
                icon(win, dc, face.icon, (area.left, y), side, 0xa5a5ab);
                area.left += side + px(8);
            }
            text(dc, &label, area, ink, false);
        }
        Kind::Tile(tile) => {
            // The one being carried lifts a little.
            let carried = drag.is_some_and(|d| d.what == Carried::New(tile));
            let lift = if carried { px(2) } else { 0 };
            let mut body = area;
            body.top += px(2) - lift;
            body.bottom -= lift;
            let back = if carried { HOVER } else { soft };
            round(dc, body, radius, Some(back), None);
            let side = px(20);
            let x = (body.left + body.right - side) / 2;
            icon(win, dc, face.icon, (x, body.top + px(6)), side, face.tint);
            body.top += px(28);
            // SAFETY: a font of the window.
            let old = unsafe { SelectObject(dc, small.into()) };
            text(dc, &label, body, ink, true);
            // SAFETY: as above.
            unsafe { SelectObject(dc, old) };
        }
        Kind::Bin => {
            let over = drag.is_some_and(|d| d.over == Some(Target::Bin));
            if drag.is_some() {
                let back = over.then_some(DROP);
                round(dc, area, radius, back, Some((DANGER, px(2))));
            } else if hot {
                round(dc, area, radius, Some(SOFT), None);
            }
            let side = px(20);
            let x = (area.left + area.right - side) / 2;
            let tint = if drag.is_some() { DANGER } else { face.tint };
            icon(win, dc, face.icon, (x, area.top + px(7)), side, tint);
            area.top += px(28);
            let (words, rgb) = if drag.is_some() {
                ("Delete", look.text)
            } else {
                (label.as_str(), look.hint)
            };
            // SAFETY: a font of the window.
            let old = unsafe { SelectObject(dc, small.into()) };
            text(dc, words, area, rgb, true);
            // SAFETY: as above.
            unsafe { SelectObject(dc, old) };
        }
        Kind::Soft | Kind::Danger | Kind::Row => {
            let back = if face.current { CURRENT } else { soft };
            // "More" is a tile among the tiles, as high as they are.
            if !face.icon.is_empty() {
                area.top += px(2);
            }
            round(dc, area, radius, Some(back), None);
            let ink = if face.kind == Kind::Danger && !off {
                colour(DANGER)
            } else {
                ink
            };
            if face.kind == Kind::Row {
                let word = label.split(' ').next().unwrap_or_default();
                text(dc, word, area, ink, true);
            } else if face.icon.is_empty() {
                text(dc, &label, area, ink, true);
            } else {
                let side = px(20);
                let x = (area.left + area.right - side) / 2;
                icon(win, dc, face.icon, (x, area.top + px(6)), side, face.tint);
                area.top += px(28);
                // SAFETY: a font of the window.
                let old = unsafe { SelectObject(dc, small.into()) };
                text(dc, &label, area, ink, true);
                // SAFETY: as above.
                unsafe { SelectObject(dc, old) };
            }
        }
    }
    // The focus ring shows once the keyboard is in use, as Windows does it. WM_QUERYUISTATE.
    if state & CDIS_FOCUS.0 != 0 && send(window, 0x129, 0, 0) & 1 == 0 {
        round(dc, draw.rc, radius, None, Some((0xf4f4f5, px(2))));
    }
}

/// The fill of a cell of the icon grid: under the pointer, or the chosen one, which is marked.
pub fn chip(dc: HDC, area: RECT, radius: i32, chosen: bool) {
    if chosen {
        round(dc, area, radius, Some(CURRENT), Some((ACCENT, 2)));
    } else {
        round(dc, area, radius, Some(HOVER), None);
    }
}

/// The soft frame around each text field of a column, lit where the keyboard is.
pub(super) fn frames(win: &Win, panel: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: between BeginPaint and EndPaint of our own window.
    unsafe {
        let dc = BeginPaint(panel, &mut paint);
        if let Ok(state) = win.state.try_borrow()
            && let Some(column) = [&state.nav, &state.tray, &state.panel]
                .into_iter()
                .find(|c| c.panel == panel)
        {
            for (item, control) in column.items.iter().zip(&column.controls) {
                if matches!(item, Item::Edit { .. }) {
                    frame(&win.look, dc, panel, control.window);
                }
            }
        }
        let _ = EndPaint(panel, &paint);
    }
}

fn frame(look: &Look, dc: HDC, panel: HWND, field: HWND) {
    let mut rect = RECT::default();
    // SAFETY: the out pointers are valid. A rect is two points.
    let (mut corners, focused) = unsafe {
        let _ = GetWindowRect(field, &mut rect);
        let mut corners = [
            windows::Win32::Foundation::POINT {
                x: rect.left,
                y: rect.top,
            },
            windows::Win32::Foundation::POINT {
                x: rect.right,
                y: rect.bottom,
            },
        ];
        MapWindowPoints(None, Some(panel), &mut corners);
        (corners, GetFocus() == field)
    };
    let tall = corners[1].y - corners[0].y;
    // As the layout placed it: 32 high around a line, 76 around several.
    let down = if tall > look.px(32) {
        look.px(6)
    } else {
        (look.px(32) - tall) / 2
    };
    corners[0].x -= look.px(8);
    corners[1].x += look.px(8);
    let area = RECT {
        left: corners[0].x,
        top: corners[0].y - down,
        right: corners[1].x,
        bottom: corners[1].y + down,
    };
    let edge = if focused {
        (ACCENT, look.px(2))
    } else {
        (EDGE, 1)
    };
    // The field's own colour, so that the two are one.
    round(dc, area, look.px(7), Some(0x1d1d1f), Some(edge));
}
