//! The wheel's window: see-through, without a border, above the others, made once and kept. It is
//! override-redirect, so no window manager moves or decorates it. Without a compositor nothing is
//! see-through, so the window is cut to the wheel's circle instead.

use std::sync::OnceLock;

use whirl_core::layout::{Bounds, Rect, region_radius, wheel_bounds};
use x11rb::NONE;
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

use super::super::ui;
use super::x::{self, R};

struct Paint {
    gc: Gcontext,
    depth: u8,
}

static PAINT: OnceLock<Paint> = OnceLock::new();

pub fn create() -> R<()> {
    let x = x::get();
    let screen = &x.conn.setup().roots[x.screen];
    let deep = screen
        .allowed_depths
        .iter()
        .find(|d| d.depth == 32)
        .and_then(|d| {
            d.visuals
                .iter()
                .find(|v| v.class == VisualClass::TRUE_COLOR)
        });
    let (depth, visual) = deep.map_or((screen.root_depth, screen.root_visual), |v| {
        (32, v.visual_id)
    });
    let colormap = x.conn.generate_id()?;
    x.conn
        .create_colormap(ColormapAlloc::NONE, colormap, x.root, visual)?;
    let window = x.conn.generate_id()?;
    let events = EventMask::KEY_PRESS
        | EventMask::KEY_RELEASE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::LEAVE_WINDOW
        | EventMask::FOCUS_CHANGE
        | EventMask::EXPOSURE;
    let aux = CreateWindowAux::new()
        .override_redirect(1)
        .background_pixel(0)
        .border_pixel(0)
        .colormap(colormap)
        .event_mask(events);
    x.conn
        .create_window(
            depth,
            window,
            x.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )?
        .check()?;
    let a = &x.atoms;
    x.conn
        .change_property32(PropMode::REPLACE, window, a.XdndAware, AtomEnum::ATOM, &[5])?;
    x.conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"whirl\0Whirl\0",
    )?;
    x.conn.change_property8(
        PropMode::REPLACE,
        window,
        a._NET_WM_NAME,
        a.UTF8_STRING,
        b"Whirl",
    )?;
    x.conn.change_property32(
        PropMode::REPLACE,
        window,
        a._NET_WM_WINDOW_TYPE,
        AtomEnum::ATOM,
        &[a._NET_WM_WINDOW_TYPE_DOCK],
    )?;
    let gc = x.conn.generate_id()?;
    x.conn.create_gc(gc, window, &CreateGCAux::new())?;
    let _ = PAINT.set(Paint { gc, depth });
    x.set_wheel(window);
    Ok(())
}

/// A compositor runs, so clear pixels show what is behind.
fn composited() -> bool {
    let x = x::get();
    let name = format!("_NET_WM_CM_S{}", x.screen);
    let atom = x
        .conn
        .intern_atom(false, name.as_bytes())
        .ok()
        .and_then(|c| c.reply().ok());
    atom.is_some_and(|a| x.owner(a.atom) != NONE)
}

/// The pixels of one unit of the wheel: the desktop's text scale.
pub fn scale() -> f64 {
    let x = x::get();
    let resources = x.bytes(x.root, AtomEnum::RESOURCE_MANAGER);
    let dpi = String::from_utf8_lossy(&resources)
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|value| value.trim().parse::<f64>().ok());
    dpi.map_or(1.0, |dpi| (dpi / 96.0).clamp(1.0, 4.0))
}

/// The part of `monitor` that panels leave free; all of it when the work area says nothing.
fn free(monitor: Rect, area: &[u32]) -> Rect {
    let &[x, y, w, h, ..] = area else {
        return monitor;
    };
    let (x, y) = (x as i32, y as i32);
    let left = monitor.x.max(x);
    let top = monitor.y.max(y);
    let right = (monitor.x + monitor.w as i32).min(x + w as i32);
    let bottom = (monitor.y + monitor.h as i32).min(y + h as i32);
    if right <= left || bottom <= top {
        return monitor;
    }
    Rect {
        x: left,
        y: top,
        w: (right - left) as u32,
        h: (bottom - top) as u32,
    }
}

/// Where a wheel at the pointer goes: inside the monitor that has the pointer.
pub fn place() -> Option<Bounds> {
    let x = x::get();
    let ((px, py), _) = x.pointer();
    let cursor = (i32::from(px), i32::from(py));
    let monitors: Vec<Rect> = x
        .conn
        .randr_get_monitors(x.root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|reply| reply.monitors)
        .unwrap_or_default()
        .iter()
        .map(|m| Rect {
            x: m.x.into(),
            y: m.y.into(),
            w: m.width.into(),
            h: m.height.into(),
        })
        .collect();
    let screen = &x.conn.setup().roots[x.screen];
    let whole = Rect {
        x: 0,
        y: 0,
        w: screen.width_in_pixels.into(),
        h: screen.height_in_pixels.into(),
    };
    let has = |m: &&Rect| {
        (m.x..m.x + m.w as i32).contains(&cursor.0) && (m.y..m.y + m.h as i32).contains(&cursor.1)
    };
    let monitor = monitors
        .iter()
        .find(has)
        .or_else(|| monitors.first())
        .copied()
        .unwrap_or(whole);
    let area = x.numbers(x.root, x.atoms._NET_WORKAREA);
    Some(wheel_bounds(
        cursor,
        free(monitor, &area),
        scale() * ui::wheel_factor(),
    ))
}

/// Cuts the window to the wheel: what takes the mouse, and without a compositor what is seen.
pub fn shape(size: u32, ring_open: bool) {
    let x = x::get();
    let window = x.wheel();
    let r = region_radius(size, ring_open);
    let middle = size as i32 / 2;
    let rows: Vec<Rectangle> = (0..size as i32)
        .filter_map(|y| {
            let dy = y - middle;
            let half = f64::from((r * r - dy * dy).max(0)).sqrt() as i32;
            let left = (middle - half).max(0);
            let width = (middle + half).min(size as i32) - left;
            (width > 0).then_some(Rectangle {
                x: left as i16,
                y: y as i16,
                width: width as u16,
                height: 1,
            })
        })
        .collect();
    let (cut, other) = if composited() {
        (shape::SK::INPUT, shape::SK::BOUNDING)
    } else {
        (shape::SK::BOUNDING, shape::SK::INPUT)
    };
    let _ = x.conn.shape_mask(shape::SO::SET, other, window, 0, 0, NONE);
    let _ = x.conn.shape_rectangles(
        shape::SO::SET,
        cut,
        ClipOrdering::UNSORTED,
        window,
        0,
        0,
        &rows,
    );
}

/// Puts the window on screen at `bounds`, on top, without the keyboard.
pub fn show(bounds: Bounds) -> bool {
    let x = x::get();
    let at = ConfigureWindowAux::new()
        .x(bounds.x)
        .y(bounds.y)
        .width(bounds.size)
        .height(bounds.size)
        .stack_mode(StackMode::ABOVE);
    shape(bounds.size, false);
    x.conn.configure_window(x.wheel(), &at).is_ok()
        && x.conn.map_window(x.wheel()).is_ok()
        && x.conn.flush().is_ok()
}

pub fn hide() {
    let x = x::get();
    let _ = x.conn.unmap_window(x.wheel());
    let _ = x.conn.flush();
}

/// Shows the rows `top..top + height` of `pixels`, a BGRA picture `size` pixels square.
pub fn present(pixels: &[u8], size: u32, top: u32, height: u32) {
    let x = x::get();
    let Some(paint) = PAINT.get() else {
        return;
    };
    let row = size as usize * 4;
    let most = (x.conn.maximum_request_bytes().saturating_sub(64) / row.max(1)).max(1);
    let mut at = top as usize;
    let end = (top + height) as usize;
    while at < end {
        let rows = most.min(end - at);
        let Some(data) = pixels.get(at * row..(at + rows) * row) else {
            return;
        };
        let _ = x.conn.put_image(
            ImageFormat::Z_PIXMAP,
            x.wheel(),
            paint.gc,
            size as u16,
            rows as u16,
            0,
            at as i16,
            0,
            paint.depth,
            data,
        );
        at += rows;
    }
    let _ = x.conn.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_are_left_free() {
        let monitor = Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(free(monitor, &[0, 30, 1920, 1050]).y, 30);
        assert_eq!(free(monitor, &[]), monitor);
        // A work area that lies elsewhere says nothing about this monitor.
        assert_eq!(free(monitor, &[1920, 0, 1920, 1080]), monitor);
    }
}
