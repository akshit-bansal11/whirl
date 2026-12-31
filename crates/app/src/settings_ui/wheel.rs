//! The wheel as the editor: the picture the real wheel is made of, and what the mouse and the
//! keys do on it.

use whirl_core::config::{Body, SLOTS};
use whirl_core::editor::{self, Spot};
use whirl_core::geometry::{self, Hit, Ring, SIZE};
use whirl_core::view::{Mode, ViewItem, ViewSet, WheelModel};
use whirl_core::wheel_state::State as Wheel;

use super::PLUS;
use super::form::{Model, Page};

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

/// The places on the picture: the wheel's items, and one for a new item while it has room.
pub fn places(model: &Model) -> usize {
    let items = editor::find_wheel(model.config(), &model.wheel).map_or(0, |w| w.slots.len());
    (items + 1).min(SLOTS)
}

/// The selected wheel as the painter takes it: what `over` points at is lit while dragging.
pub fn picture_of(model: &Model, over: Option<Spot>) -> Wheel {
    let config = model.config();
    let name = editor::wheel_display_name(config, &model.wheel);
    let wheel = editor::find_wheel(config, &model.wheel);
    let slots = (0..places(model))
        .map(|i| {
            let slot = wheel.and_then(|w| w.slots.get(i));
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
    match geometry::hit(x as f32, y as f32, places(model), ring) {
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
            let count = places(model);
            let empty = (1..=count)
                .map(|d| (from + d) % count)
                .find(|&i| editor::slot(model.config(), &model.wheel, i).is_none());
            if empty.is_none() {
                model.message = Some("The wheel is full.".to_owned());
            }
            empty.map(Spot::Slot)
        }
        Spot::Slot(i) if !out => {
            let count = places(model);
            let beside = [
                model.ring,
                Some((i + count - 1) % count),
                Some((i + 1) % count),
            ]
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

/// What a key on the wheel does. The numbers are those of [`keys`].
pub fn key(model: &mut Model, key: u32, ctrl: bool) {
    if model.page != Page::Wheels {
        return;
    }
    use keys::{D, DELETE, DOWN, ENTER, HOME, LEFT, RIGHT, UP};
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
                Spot::Slot(i) => (places(model), i),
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
        D if ctrl => model.duplicate(),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
