//! Moving things about on a wheel: what a drag, the bin and Duplicate do to a config.

use crate::config::{Action, Body, Child, Config, SLOTS, Slot};

use super::{MAX_CHILDREN, find_wheel, find_wheel_mut, new_id};

/// A place on a wheel: one of its slots, or an item of the submenu in a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Slot(usize),
    Child(usize, usize),
}

impl Spot {
    /// The slot it is in or on.
    pub fn slot(self) -> usize {
        match self {
            Self::Slot(slot) | Self::Child(slot, _) => slot,
        }
    }
}

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    WheelFull,
    RingFull,
    /// A submenu or the open windows cannot go into a submenu.
    Nested,
    /// An item of a submenu only goes to an empty slot.
    Taken,
    /// There is nothing there.
    Gone,
}

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Self::WheelFull => {
                "This wheel is full. Drop it on a submenu, or take something out first."
            }
            Self::RingFull => "This submenu is full. Take something out first.",
            Self::Nested => "A submenu cannot hold another submenu.",
            Self::Taken => "Drop it on an empty slot, or on the ring.",
            Self::Gone => "There is nothing there.",
        }
    }
}

fn slots<'a>(c: &'a mut Config, set: &str) -> Result<&'a mut Vec<Option<Slot>>, Refused> {
    let set = find_wheel_mut(c, set).ok_or(Refused::Gone)?;
    Ok(&mut set.slots)
}

fn ring_of(slots: &mut [Option<Slot>], slot: usize) -> Result<&mut Vec<Child>, Refused> {
    match slots.get_mut(slot).and_then(Option::as_mut) {
        Some(Slot {
            body: Body::Ring(children),
            ..
        }) => Ok(children),
        _ => Err(Refused::Gone),
    }
}

/// The items of the submenu in a slot.
pub fn ring<'a>(c: &'a Config, set: &str, slot: usize) -> Option<&'a [Child]> {
    match &find_wheel(c, set)?.slots.get(slot)?.as_ref()?.body {
        Body::Ring(children) => Some(children),
        _ => None,
    }
}

/// The label of what is at a place.
pub fn label_at<'a>(c: &'a Config, set: &str, at: Spot) -> Option<&'a str> {
    match at {
        Spot::Slot(i) => find_wheel(c, set)?
            .slots
            .get(i)?
            .as_ref()
            .map(|s| s.label.as_str()),
        Spot::Child(i, child) => ring(c, set, i)?.get(child).map(|c| c.label.as_str()),
    }
}

/// What a slot's item is as an item of a submenu.
fn as_child(slot: &Slot) -> Result<Child, Refused> {
    match &slot.body {
        Body::Action(action) => Ok(Child {
            id: slot.id.clone(),
            label: slot.label.clone(),
            icon: slot.icon.clone(),
            action: action.clone(),
        }),
        _ => Err(Refused::Nested),
    }
}

fn as_slot(child: Child) -> Slot {
    Slot {
        id: child.id,
        label: child.label,
        icon: child.icon,
        body: Body::Action(child.action),
    }
}

/// Puts an item into the submenu of `slot`, at `at` or at its end.
fn into_ring(
    slots: &mut [Option<Slot>],
    slot: usize,
    at: usize,
    mut item: Child,
) -> Result<Spot, Refused> {
    let ring = ring_of(slots, slot)?;
    if ring.len() >= MAX_CHILDREN {
        return Err(Refused::RingFull);
    }
    let at = at.min(ring.len());
    // An id is only its own within a submenu: a newcomer with a taken one gets another.
    if ring.iter().any(|c| c.id == item.id) {
        item.id = new_id();
    }
    ring.insert(at, item);
    Ok(Spot::Child(slot, at))
}

/// Puts a new item on a wheel. On a submenu it goes inside. On a filled slot the others move
/// along, clockwise, up to the next empty one.
pub fn insert(c: &mut Config, set: &str, at: Spot, item: Slot) -> Result<Spot, Refused> {
    let slots = slots(c, set)?;
    let index = match at {
        Spot::Child(slot, child) => return into_ring(slots, slot, child, as_child(&item)?),
        Spot::Slot(index) if index < slots.len() => index,
        Spot::Slot(_) => return Err(Refused::Gone),
    };
    if ring_of(slots, index).is_ok() && matches!(item.body, Body::Action(_)) {
        return into_ring(slots, index, MAX_CHILDREN, as_child(&item)?);
    }
    if slots[index].is_some() {
        let count = slots.len();
        let mut to = (1..count)
            .map(|d| (index + d) % count)
            .find(|&i| slots[i].is_none())
            .ok_or(Refused::WheelFull)?;
        while to != index {
            let from = (to + count - 1) % count;
            slots.swap(from, to);
            to = from;
        }
    }
    slots[index] = Some(item);
    Ok(Spot::Slot(index))
}

/// Takes an item of a submenu out of it. A submenu with nothing left goes too: an empty one is
/// not valid.
fn take_child(slots: &mut [Option<Slot>], slot: usize, child: usize) -> Result<Child, Refused> {
    let ring = ring_of(slots, slot)?;
    if child >= ring.len() {
        return Err(Refused::Gone);
    }
    let taken = ring.remove(child);
    if ring.is_empty() {
        slots[slot] = None;
    }
    Ok(taken)
}

/// What a drag from one place to another does. Returns where the dragged item ends up. Nothing
/// changes when it is refused.
pub fn move_item(c: &mut Config, set: &str, from: Spot, to: Spot) -> Result<Spot, Refused> {
    let slots = slots(c, set)?;
    if from == to {
        return Ok(to);
    }
    match (from, to) {
        (Spot::Slot(i), Spot::Slot(j)) => {
            if j >= slots.len() {
                return Err(Refused::Gone);
            }
            let item = slots.get(i).and_then(Option::as_ref).ok_or(Refused::Gone)?;
            let child = as_child(item);
            // Onto a submenu with room it goes inside; else the two change places.
            if ring_of(slots, j).is_ok_and(|ring| ring.len() < MAX_CHILDREN)
                && let Ok(child) = child
            {
                let spot = into_ring(slots, j, MAX_CHILDREN, child)?;
                slots[i] = None;
                return Ok(spot);
            }
            slots.swap(i, j);
            Ok(to)
        }
        (Spot::Child(i, a), Spot::Child(j, b)) if i == j => {
            let ring = ring_of(slots, i)?;
            if a >= ring.len() {
                return Err(Refused::Gone);
            }
            let child = ring.remove(a);
            let b = b.min(ring.len());
            ring.insert(b, child);
            Ok(Spot::Child(i, b))
        }
        (Spot::Child(i, a), Spot::Child(j, b)) => {
            if ring_of(slots, j)?.len() >= MAX_CHILDREN {
                return Err(Refused::RingFull);
            }
            let child = take_child(slots, i, a)?;
            into_ring(slots, j, b, child)
        }
        (Spot::Child(i, a), Spot::Slot(j)) => {
            if ring_of(slots, j).is_ok() {
                // Onto a submenu: to its end.
                let end = if i == j {
                    ring_of(slots, j)?.len()
                } else {
                    MAX_CHILDREN
                };
                return move_item(c, set, from, Spot::Child(j, end));
            }
            if slots.get(j).is_none_or(Option::is_some) {
                return Err(Refused::Taken);
            }
            let mut item = as_slot(take_child(slots, i, a)?);
            if slots.iter().flatten().any(|s| s.id == item.id) {
                item.id = new_id();
            }
            slots[j] = Some(item);
            Ok(to)
        }
        (Spot::Slot(i), Spot::Child(j, b)) => {
            if i == j {
                return Err(Refused::Nested);
            }
            let child = as_child(slots.get(i).and_then(Option::as_ref).ok_or(Refused::Gone)?)?;
            let spot = into_ring(slots, j, b, child)?;
            slots[i] = None;
            Ok(spot)
        }
    }
}

/// What the bin and Delete do.
pub fn remove(c: &mut Config, set: &str, at: Spot) -> Result<(), Refused> {
    let slots = slots(c, set)?;
    match at {
        Spot::Slot(i) => slots
            .get_mut(i)
            .and_then(Option::take)
            .map(drop)
            .ok_or(Refused::Gone),
        Spot::Child(i, child) => take_child(slots, i, child).map(drop),
    }
}

/// A copy with ids of its own: after the item in its submenu, or in the next empty slot.
pub fn duplicate(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    let slots = slots(c, set)?;
    match at {
        Spot::Child(i, a) => {
            let mut copy = ring_of(slots, i)?.get(a).ok_or(Refused::Gone)?.clone();
            copy.id = new_id();
            into_ring(slots, i, a + 1, copy)
        }
        Spot::Slot(i) => {
            let mut copy = slots
                .get(i)
                .and_then(Option::as_ref)
                .ok_or(Refused::Gone)?
                .clone();
            copy.id = new_id();
            if let Body::Ring(children) = &mut copy.body {
                for child in children {
                    child.id = new_id();
                }
            }
            let empty = (1..SLOTS)
                .map(|d| (i + d) % SLOTS)
                .find(|&j| slots.get(j).is_some_and(Option::is_none))
                .ok_or(Refused::WheelFull)?;
            slots[empty] = Some(copy);
            Ok(Spot::Slot(empty))
        }
    }
}

/// A new item with an id of its own.
pub fn fresh(label: &str, icon: &str, action: Action) -> Slot {
    Slot {
        id: new_id(),
        label: label.to_owned(),
        icon: icon.to_owned(),
        body: Body::Action(action),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_item_takes_a_new_id_on_a_clash() {
        let mut c = crate::defaults::defaults();
        let set = c.sets[0].id.clone();
        let taken = c.sets[0].slots[1].as_ref().map(|s| s.id.clone());
        let taken = taken.unwrap_or_default();
        if let Some(Slot {
            body: Body::Ring(children),
            ..
        }) = &mut c.sets[0].slots[0]
        {
            children[0].id.clone_from(&taken);
        }
        c.sets[0].slots[7] = None;
        move_item(&mut c, &set, Spot::Child(0, 0), Spot::Slot(7)).expect("out");
        assert_ne!(c.sets[0].slots[7].as_ref().map(|s| &s.id), Some(&taken));
        assert!(crate::validate::validate(&c).is_ok());
    }
}
