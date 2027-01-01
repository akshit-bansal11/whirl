//! The wheel as the editor: the picture the real wheel is made of, and what the mouse and the
//! keys do on it.

use whirl_core::config::{Body, Child};
use whirl_core::editor::{self, Dest, Spot};
use whirl_core::geometry::{self, ChildArc, HUB, Hit, SIZE, child_arc};
use whirl_core::view::{Mode, ViewItem, ViewSet, WheelModel};
use whirl_core::wheel_state::State as Wheel;

use super::drag::Carried;
use super::form::{Model, Page};
use super::layout::Rect;

/// The key numbers [`key`] takes. They are the ones Windows sends; the window of another system
/// translates its own to them.
pub mod keys {
    pub const TAB: u32 = 0x9;
    pub const ENTER: u32 = 0xd;
    pub const ESCAPE: u32 = 0x1b;
    pub const F4: u32 = 0x73;
    pub const LEFT: u32 = 0x25;
    pub const UP: u32 = 0x26;
    pub const RIGHT: u32 = 0x27;
    pub const DOWN: u32 = 0x28;
    pub const HOME: u32 = 0x24;
    pub const PAGE_UP: u32 = 0x21;
    pub const PAGE_DOWN: u32 = 0x22;
    pub const DELETE: u32 = 0x2e;
    /// The letter D: with Ctrl it duplicates.
    pub const D: u32 = 0x44;
}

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

fn child_item(child: &Child) -> ViewItem {
    let items = child.action.is_none();
    item(
        &child.label,
        &child.icon,
        items.then(|| child.items.iter().map(child_item).collect()),
    )
}

/// The selected wheel as the painter takes it, which is as the user will see it: what `over`
/// points at is lit while dragging.
pub fn picture_of(model: &Model, over: Option<Spot>) -> Wheel {
    let config = model.config();
    let name = editor::wheel_display_name(config, &model.wheel);
    let wheel = editor::find_wheel(config, &model.wheel);
    let slots = wheel
        .into_iter()
        .flat_map(|w| &w.slots)
        .map(|slot| {
            let children = match &slot.body {
                Body::Ring(children) => Some(children.iter().map(child_item).collect()),
                _ => None,
            };
            Some(item(&slot.label, &slot.icon, children))
        })
        .collect::<Vec<_>>();
    let some = !slots.is_empty();
    let lit = over.or((!model.hub && some).then_some(model.sel));
    let (on, kid) = match lit {
        Some(Spot::Slot(i)) => (Some(i), None),
        // With the third level open, the ring holds its item first and then that level.
        Some(Spot::Child(i, child)) => (
            Some(i),
            Some(if model.sub == Some(child) { 0 } else { child }),
        ),
        Some(Spot::Sub(i, _, k)) => (Some(i), Some(k + 1)),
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
        sub: model.sub,
        kid,
        ..Wheel::default()
    }
}

fn count(model: &Model, list: Spot) -> usize {
    editor::len_of(model.config(), &model.wheel, list)
}

/// The arc of the open ring: how many it holds and where.
fn open_fan(model: &Model) -> Option<(ChildArc, usize)> {
    let slot = model.ring?;
    let children = count(model, Spot::Child(slot, 0));
    let mut arc = child_arc(slot, count(model, Spot::Slot(0)), children);
    let held = match model.sub {
        None => children,
        Some(child) => {
            arc.start += child as f64 * arc.width;
            1 + count(model, Spot::Sub(slot, child, 0))
        }
    };
    (held > 0).then_some((arc, held))
}

/// A point of a picture `side` pixels square, in wheel units.
fn units(x: i32, y: i32, side: i32) -> (f64, f64) {
    let unit = SIZE / f64::from(side.max(1));
    (f64::from(x) * unit, f64::from(y) * unit)
}

/// What is at a point of a picture `side` pixels square.
pub fn hit(model: &Model, x: i32, y: i32, side: i32) -> Option<Target> {
    let (x, y) = units(x, y, side);
    let ring = model.ring.unwrap_or(0);
    match geometry::hit_fan(
        x as f32,
        y as f32,
        count(model, Spot::Slot(0)),
        open_fan(model),
    ) {
        Hit::Hub => Some(Target::Hub),
        Hit::Slot(i) => Some(Target::Spot(Spot::Slot(i))),
        Hit::Child(i) => Some(Target::Spot(match model.sub {
            None => Spot::Child(ring, i),
            Some(child) if i == 0 => Spot::Child(ring, child),
            Some(child) => Spot::Sub(ring, child, i - 1),
        })),
        _ => None,
    }
}

/// What a drag or a drop at a point would do: go into the submenu of the item whose middle it
/// is, or between two items. `carried` is the item being dragged, if one is.
pub fn aim(model: &Model, x: i32, y: i32, side: i32, carried: Option<Spot>) -> Option<Target> {
    let at = hit(model, x, y, side);
    let (x, y) = units(x, y, side);
    let (dx, dy) = (x - SIZE / 2.0, y - SIZE / 2.0);
    let slots = count(model, Spot::Slot(0));
    let Some(Target::Spot(spot)) = at else {
        // An empty wheel has no item to be between: anywhere on it will do.
        let r = dx.hypot(dy);
        let on_empty = slots == 0 && at != Some(Target::Hub) && r <= geometry::OUTER;
        return if on_empty {
            Some(Target::Gap(Spot::Slot(0)))
        } else {
            at
        };
    };
    let angle = (dy.atan2(dx).to_degrees() + 450.0) % 360.0;
    // How far into the item's own arc the point is, 0 to 1.
    let along = match (spot, open_fan(model)) {
        (Spot::Slot(_), _) => (angle / (360.0 / slots as f64) + 0.5).fract(),
        (_, Some((arc, _))) => ((angle - arc.start) / arc.width + 0.5).rem_euclid(1.0),
        _ => 0.5,
    };
    // The item whose third level is showing can only be gone into.
    if matches!(spot, Spot::Child(_, child) if model.sub == Some(child)) {
        return at;
    }
    let inside = model.opens(spot) && carried != Some(spot);
    if inside && (0.25..=0.75).contains(&along) {
        return at;
    }
    let next = usize::from(along >= 0.5);
    Some(Target::Gap(spot.at(spot.index() + next)))
}

/// The line across the ring where a drop between two items lands, in wheel units.
pub fn mark(model: &Model, target: Target) -> Option<[(f64, f64); 2]> {
    let Target::Gap(spot) = target else {
        return None;
    };
    let before = spot.index() as f64 - 0.5;
    let (angle, from, to) = match spot {
        Spot::Slot(_) => {
            let slots = count(model, spot).max(1);
            (before * 360.0 / slots as f64, HUB + 8.0, geometry::R - 4.0)
        }
        _ => {
            let (arc, _) = open_fan(model)?;
            // The third level comes after its item.
            let shift = if matches!(spot, Spot::Sub(..)) {
                1.0
            } else {
                0.0
            };
            (
                arc.start + (before + shift) * arc.width,
                geometry::G + 4.0,
                geometry::OUTER - 3.0,
            )
        }
    };
    Some([geometry::pt(from, angle), geometry::pt(to, angle)])
}

/// Where the middle of what each row of [`Model::rows`] names is, in wheel units, in that order.
pub fn spots(model: &Model) -> Vec<(f64, f64)> {
    let slots = count(model, Spot::Slot(0));
    let mut out = vec![geometry::pt(0.0, 0.0)];
    let step = 360.0 / slots.max(1) as f64;
    out.extend((0..slots).map(|i| geometry::pt((HUB + geometry::R) / 2.0, i as f64 * step)));
    if let Some((arc, held)) = open_fan(model) {
        let r = (geometry::R + geometry::OUTER) / 2.0;
        out.extend((0..held).map(|i| geometry::pt(r, arc.start + i as f64 * arc.width)));
    }
    out
}

/// Something a drag can end on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Hub,
    /// An item: what is dropped goes into its submenu.
    Spot(Spot),
    /// Between two items: what is dropped goes before this place.
    Gap(Spot),
    Bin,
}

/// What a pointer at `at` in the window is over, with the wheel drawn in `canvas` and the Bin at
/// `bin`. `carried` is what is dragged, `None` for something from outside.
pub fn under(
    model: &Model,
    at: (i32, i32),
    canvas: Rect,
    bin: Option<Rect>,
    carried: Option<Carried>,
) -> Option<Target> {
    // Nothing of the wheel is on screen elsewhere.
    if model.page != Page::Wheels || model.new_wheel.is_some() {
        return None;
    }
    let inside = |r: Rect| at.0 >= r.x && at.0 < r.x + r.w && at.1 >= r.y && at.1 < r.y + r.h;
    if bin.is_some_and(inside) {
        return Some(Target::Bin);
    }
    if !inside(canvas) {
        return None;
    }
    let carried = match carried {
        Some(Carried::Item(spot)) => Some(spot),
        _ => None,
    };
    aim(model, at.0 - canvas.x, at.1 - canvas.y, canvas.w, carried)
}

impl Target {
    /// Where something that ends a drag here goes. `None`: nowhere on the wheel.
    pub fn dest(self) -> Option<Dest> {
        match self {
            Self::Spot(spot) => Some(Dest::Into(spot)),
            Self::Gap(spot) => Some(Dest::Before(spot)),
            Self::Hub | Self::Bin => None,
        }
    }
}

/// Ctrl+Up and Ctrl+Down, or Left and Right: one place back or on, round the end.
fn step(model: &mut Model, on: bool) {
    let sel = model.sel;
    let (i, n) = (sel.index(), count(model, sel));
    if model.face().is_none() || n < 2 {
        return;
    }
    let before = match (on, i) {
        (true, i) if i + 1 == n => 0,
        (true, i) => i + 2,
        (false, 0) => n,
        (false, i) => i - 1,
    };
    model.move_item(sel, Dest::Before(sel.at(before)));
    // A level-2 item that moved stays among its neighbours.
    if matches!(model.sel, Spot::Child(..)) {
        model.open(model.sel, false);
    }
}

/// Ctrl+PageUp takes an item out of its submenu, to the place after it. Ctrl+PageDown puts an
/// item into a submenu beside it.
fn move_in_or_out(model: &mut Model, out: bool) {
    let sel = model.sel;
    if model.face().is_none() {
        return;
    }
    let to = if out {
        sel.parent().map(|p| Dest::Before(p.at(p.index() + 1)))
    } else {
        let n = count(model, sel);
        let beside = [(sel.index() + n - 1) % n, (sel.index() + 1) % n]
            .into_iter()
            .map(|i| sel.at(i))
            .find(|&at| at != sel && model.opens(at));
        if beside.is_none() {
            model.message = Some("There is no submenu beside it.".to_owned());
        }
        beside.map(Dest::Into)
    };
    if let Some(to) = to {
        model.move_item(sel, to);
    }
}

/// What a key on the wheel does. The numbers are those of [`keys`].
pub fn key(model: &mut Model, key: u32, ctrl: bool) {
    if model.page != Page::Wheels {
        return;
    }
    use keys::{D, DELETE, DOWN, ENTER, HOME, LEFT, PAGE_DOWN, PAGE_UP, RIGHT, UP};
    let sel = model.sel;
    if model.hub {
        if matches!(key, UP | LEFT | RIGHT | ENTER) {
            model.select(sel, false);
        }
        return;
    }
    match key {
        UP | LEFT if ctrl => step(model, false),
        DOWN | RIGHT if ctrl => step(model, true),
        PAGE_UP | PAGE_DOWN if ctrl => move_in_or_out(model, key == PAGE_UP),
        LEFT | RIGHT => {
            let n = count(model, sel).max(1);
            let next = (sel.index() + if key == RIGHT { 1 } else { n - 1 }) % n;
            model.select(sel.at(next), false);
            // Going past a submenu does not open it.
            model.open(model.sel, false);
        }
        ENTER | UP => {
            if let Some(first) = sel.child(0)
                && model.opens(sel)
            {
                model.open(sel, true);
                model.select(first, false);
            }
        }
        DOWN => {
            let open = match sel {
                Spot::Slot(slot) => model.ring == Some(slot),
                Spot::Child(_, child) => model.sub == Some(child),
                Spot::Sub(..) => false,
            };
            match sel.parent() {
                _ if open => model.open(sel, false),
                Some(parent) => {
                    model.select(parent, false);
                    model.open(parent, false);
                }
                None if model.ring.is_some() => model.ring = None,
                None => model.hub = true,
            }
        }
        HOME => model.hub = true,
        DELETE => model.delete(sel),
        D if ctrl => model.duplicate(),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
