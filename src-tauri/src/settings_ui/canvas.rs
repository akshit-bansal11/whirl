//! The wheel as the editor: the picture the real wheel is made of, the mouse and the keys on it,
//! and what is dragged.

use whirl_core::config::Body;
use whirl_core::editor::{self, Spot};
use whirl_core::geometry::{self, Hit, Ring, SIZE};
use whirl_core::view::{Mode, ViewItem, ViewSet, WheelModel};
use whirl_core::wheel_state::State as Wheel;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{AlphaBlend, BLENDFUNCTION, HDC};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, GA_ROOT, GetAncestor, GetDlgCtrlID, GetParent, IDC_HAND, LoadCursorW, SendMessageW,
    SetCursor, WM_COMMAND, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR,
};

use super::controls::{LB_GETCURSEL, own_procedure, post, send};
use super::form::{Model, Page};
use super::window::{APP_PRESS, APP_STEP};
use crate::paint::{Painter, Surface, rgb};

/// What an empty place holds in the picture. The painter draws only a plus for it.
pub const PLUS: &str = "+";

fn item(label: &str, icon: &str, children: Option<Vec<ViewItem>>) -> ViewItem {
    ViewItem {
        label: label.to_owned(),
        icon: icon.to_owned(),
        hold: false,
        lazy: false,
        children,
        default_child: None,
        direct: false,
        detail: None,
        off: None,
    }
}

/// The selected wheel as the painter takes it: what `over` points at is lit while dragging.
pub fn picture_of(model: &Model, over: Option<Spot>) -> Wheel {
    let config = model.config();
    let name = editor::wheel_display_name(config, &model.wheel);
    let wheel = editor::find_wheel(config, &model.wheel);
    let slots = (0..8)
        .map(|i| {
            let slot = wheel.and_then(|w| w.slots.get(i)).and_then(Option::as_ref);
            Some(slot.map_or_else(
                || item("Empty", PLUS, None),
                |slot| {
                    let children = match &slot.body {
                        Body::Ring(children) => {
                            let mut shown: Vec<ViewItem> = children
                                .iter()
                                .map(|c| item(&c.label, &c.icon, None))
                                .collect();
                            if shown.len() < editor::MAX_CHILDREN {
                                shown.push(item("Empty", PLUS, None));
                            }
                            Some(shown)
                        }
                        _ => None,
                    };
                    item(&slot.label, &slot.icon, children)
                },
            ))
        })
        .collect();
    let lit = over.or((!model.hub).then_some(model.sel));
    let (on, kid) = match lit {
        Some(Spot::Slot(i)) => (Some(i), None),
        Some(Spot::Child(i, child)) => (Some(i), Some(child)),
        None => (None, None),
    };
    Wheel {
        model: Some(WheelModel {
            session: 0,
            mode: Mode::Hotkey,
            title: name.clone(),
            waiting: false,
            sets: vec![ViewSet {
                id: model.wheel.clone(),
                name,
                slots,
            }],
            active_set: 0,
            note: None,
            loading: None,
        }),
        on,
        ring: model.ring,
        kid,
        ..Wheel::default()
    }
}

/// What is at a point of a picture `side` pixels square.
pub fn hit(model: &Model, x: i32, y: i32, side: i32) -> Option<Target> {
    let unit = SIZE / f64::from(side.max(1));
    let (x, y) = (f64::from(x) * unit, f64::from(y) * unit);
    let ring = model.ring.and_then(|slot| {
        let count = editor::ring(model.config(), &model.wheel, slot)?.len();
        Some(Ring {
            slot,
            count: (count + 1).min(editor::MAX_CHILDREN),
        })
    });
    match geometry::hit(x as f32, y as f32, 8, ring) {
        Hit::Hub => Some(Target::Hub),
        Hit::Slot(i) => Some(Target::Spot(Spot::Slot(i))),
        Hit::Child(i) => ring.map(|r| Target::Spot(Spot::Child(r.slot, i))),
        _ => None,
    }
}

/// Something a drag can end on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Hub,
    Spot(Spot),
    Bin,
}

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

/// What a key on the wheel does.
/// Ctrl+Up takes an item out of its submenu, to the next empty slot. Ctrl+Down puts an item
/// into the open submenu, or into one beside it.
fn move_in_or_out(model: &mut Model, out: bool) {
    let sel = model.sel;
    if model.face().is_none() {
        return;
    }
    let ring = |model: &Model, i: usize| editor::ring(model.config(), &model.wheel, i).is_some();
    let to = match sel {
        Spot::Child(from, _) if out => {
            let empty = (1..8)
                .map(|d| (from + d) % 8)
                .find(|&i| editor::slot(model.config(), &model.wheel, i).is_none());
            if empty.is_none() {
                model.message = Some("The wheel is full.".to_owned());
            }
            empty.map(Spot::Slot)
        }
        Spot::Slot(i) if !out => {
            let beside = [model.ring, Some((i + 7) % 8), Some((i + 1) % 8)]
                .into_iter()
                .flatten()
                .find(|&j| j != i && ring(model, j));
            if beside.is_none() {
                model.message = Some("There is no submenu beside it.".to_owned());
            }
            beside.map(|j| Spot::Child(j, editor::MAX_CHILDREN))
        }
        _ => None,
    };
    if let Some(to) = to {
        model.move_item(sel, to);
    }
}

pub fn key(model: &mut Model, key: u32, ctrl: bool) {
    if model.page != Page::Wheels {
        return;
    }
    const ENTER: u32 = 0xd;
    const LEFT: u32 = 0x25;
    const UP: u32 = 0x26;
    const RIGHT: u32 = 0x27;
    const DOWN: u32 = 0x28;
    const HOME: u32 = 0x24;
    const DELETE: u32 = 0x2e;
    let sel = model.sel;
    if model.hub {
        if matches!(key, UP | LEFT | RIGHT | ENTER) {
            model.select(sel, false);
        }
        return;
    }
    match key {
        UP | DOWN if ctrl => move_in_or_out(model, key == UP),
        LEFT | RIGHT => {
            let (count, at) = match sel {
                Spot::Slot(i) => (8, i),
                Spot::Child(slot, i) => {
                    let n = editor::ring(model.config(), &model.wheel, slot).map_or(0, <[_]>::len);
                    // Moving an item stops at the last one; choosing goes on to the plus.
                    let n = if ctrl { n } else { n + 1 };
                    (n.min(editor::MAX_CHILDREN), i)
                }
            };
            let next = (at + if key == RIGHT { 1 } else { count - 1 }) % count.max(1);
            match sel {
                Spot::Slot(i) if ctrl => {
                    if model.face().is_some()
                        || editor::slot(model.config(), &model.wheel, i).is_some()
                    {
                        let wheel = model.wheel.clone();
                        model
                            .editor
                            .apply(None, |c| editor::move_slot(c, &wheel, i, next));
                        model.select(Spot::Slot(next), false);
                        model.ring = editor::ring(model.config(), &model.wheel, next).map(|_| next);
                    }
                }
                Spot::Slot(_) => {
                    model.select(Spot::Slot(next), false);
                    model.ring = None;
                }
                Spot::Child(slot, _) if ctrl => {
                    if model.face().is_some() {
                        model.move_item(sel, Spot::Child(slot, next));
                    }
                }
                Spot::Child(slot, _) => model.select(Spot::Child(slot, next), false),
            }
        }
        ENTER | UP => {
            if let Spot::Slot(slot) = sel
                && editor::ring(model.config(), &model.wheel, slot).is_some()
            {
                model.ring = Some(slot);
                model.select(Spot::Child(slot, 0), false);
            }
        }
        DOWN => match sel {
            Spot::Child(slot, _) => {
                model.select(Spot::Slot(slot), false);
                model.ring = None;
            }
            Spot::Slot(_) if model.ring.is_some() => model.ring = None,
            Spot::Slot(_) => model.hub = true,
        },
        HOME => model.hub = true,
        DELETE => model.delete(sel),
        0x44 if ctrl => model.duplicate(),
        _ => {}
    }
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
