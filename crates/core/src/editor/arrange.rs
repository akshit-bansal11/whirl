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
    /// An item of a submenu only goes to an empty place.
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

fn slots<'a>(c: &'a mut Config, set: &str) -> Result<&'a mut Vec<Slot>, Refused> {
    let set = find_wheel_mut(c, set).ok_or(Refused::Gone)?;
    Ok(&mut set.slots)
}

fn ring_of(slots: &mut [Slot], slot: usize) -> Result<&mut Vec<Child>, Refused> {
    match slots.get_mut(slot) {
        Some(Slot {
            body: Body::Ring(children),
            ..
        }) => Ok(children),
        _ => Err(Refused::Gone),
    }
}

/// The items of the submenu in a slot.
pub fn ring<'a>(c: &'a Config, set: &str, slot: usize) -> Option<&'a [Child]> {
    match &find_wheel(c, set)?.slots.get(slot)?.body {
        Body::Ring(children) => Some(children),
        _ => None,
    }
}

/// The label of what is at a place.
pub fn label_at<'a>(c: &'a Config, set: &str, at: Spot) -> Option<&'a str> {
    match at {
        Spot::Slot(i) => find_wheel(c, set)?.slots.get(i).map(|s| s.label.as_str()),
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
            action: Some(action.clone()),
            items: Vec::new(),
        }),
        _ => Err(Refused::Nested),
    }
}

fn as_slot(child: Child) -> Slot {
    let body = match child.action {
        Some(action) => Body::Action(action),
        None => Body::Ring(child.items),
    };
    Slot {
        id: child.id,
        label: child.label,
        icon: child.icon,
        body,
    }
}

/// Puts an item into the submenu of `slot`, at `at` or at its end.
fn into_ring(slots: &mut [Slot], slot: usize, at: usize, mut item: Child) -> Result<Spot, Refused> {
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

/// Puts a new item on a wheel. On a submenu it goes inside. On another item the ones from there
/// on move along; past the last it is added at the end.
pub fn insert(c: &mut Config, set: &str, at: Spot, item: Slot) -> Result<Spot, Refused> {
    let slots = slots(c, set)?;
    let index = match at {
        Spot::Child(slot, child) => return into_ring(slots, slot, child, as_child(&item)?),
        Spot::Slot(index) => index.min(slots.len()),
    };
    if ring_of(slots, index).is_ok() && matches!(item.body, Body::Action(_)) {
        return into_ring(slots, index, MAX_CHILDREN, as_child(&item)?);
    }
    if slots.len() >= SLOTS {
        return Err(Refused::WheelFull);
    }
    slots.insert(index, item);
    Ok(Spot::Slot(index))
}

/// Takes an item of a submenu out of it. A submenu with nothing left goes too: an empty one is
/// not valid.
fn take_child(slots: &mut Vec<Slot>, slot: usize, child: usize) -> Result<Child, Refused> {
    let ring = ring_of(slots, slot)?;
    if child >= ring.len() {
        return Err(Refused::Gone);
    }
    let taken = ring.remove(child);
    if ring.is_empty() {
        slots.remove(slot);
    }
    Ok(taken)
}

/// Where the slot `at` is after the one at `gone` was removed.
fn after_removing(at: Spot, gone: usize) -> Spot {
    let shifted = |i: usize| i - usize::from(i > gone);
    match at {
        Spot::Slot(i) => Spot::Slot(shifted(i)),
        Spot::Child(i, child) => Spot::Child(shifted(i), child),
    }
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
            if j >= SLOTS {
                return Err(Refused::Gone);
            }
            let child = as_child(slots.get(i).ok_or(Refused::Gone)?);
            // Past the last item: it goes to the end.
            if j >= slots.len() {
                let item = slots.remove(i);
                slots.push(item);
                return Ok(Spot::Slot(slots.len() - 1));
            }
            // Onto a submenu with room it goes inside; else the two change places.
            if ring_of(slots, j).is_ok_and(|ring| ring.len() < MAX_CHILDREN)
                && let Ok(child) = child
            {
                let spot = into_ring(slots, j, MAX_CHILDREN, child)?;
                slots.remove(i);
                return Ok(after_removing(spot, i));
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
            let count = slots.len();
            let child = take_child(slots, i, a)?;
            let j = if slots.len() < count && j > i {
                j - 1
            } else {
                j
            };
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
            if j < slots.len() || j >= SLOTS {
                return Err(Refused::Taken);
            }
            // The submenu keeps its place unless this was its last item.
            if slots.len() >= SLOTS && ring_of(slots, i)?.len() > 1 {
                return Err(Refused::WheelFull);
            }
            let mut item = as_slot(take_child(slots, i, a)?);
            if slots.iter().any(|s| s.id == item.id) {
                item.id = new_id();
            }
            slots.push(item);
            Ok(Spot::Slot(slots.len() - 1))
        }
        (Spot::Slot(i), Spot::Child(j, b)) => {
            if i == j {
                return Err(Refused::Nested);
            }
            let child = as_child(slots.get(i).ok_or(Refused::Gone)?)?;
            let spot = into_ring(slots, j, b, child)?;
            slots.remove(i);
            Ok(after_removing(spot, i))
        }
    }
}

/// What the bin and Delete do.
pub fn remove(c: &mut Config, set: &str, at: Spot) -> Result<(), Refused> {
    let slots = slots(c, set)?;
    match at {
        Spot::Slot(i) if i < slots.len() => {
            slots.remove(i);
            Ok(())
        }
        Spot::Slot(_) => Err(Refused::Gone),
        Spot::Child(i, child) => take_child(slots, i, child).map(drop),
    }
}

/// A copy with ids of its own, right after the item.
pub fn duplicate(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    let slots = slots(c, set)?;
    match at {
        Spot::Child(i, a) => {
            let mut copy = ring_of(slots, i)?.get(a).ok_or(Refused::Gone)?.clone();
            renew(&mut copy);
            into_ring(slots, i, a + 1, copy)
        }
        Spot::Slot(i) => {
            let mut copy = slots.get(i).ok_or(Refused::Gone)?.clone();
            if slots.len() >= SLOTS {
                return Err(Refused::WheelFull);
            }
            copy.id = new_id();
            if let Body::Ring(children) = &mut copy.body {
                children.iter_mut().for_each(renew);
            }
            slots.insert(i + 1, copy);
            Ok(Spot::Slot(i + 1))
        }
    }
}

fn renew(child: &mut Child) {
    child.id = new_id();
    child.items.iter_mut().for_each(renew);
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
        let taken = c.sets[0].slots[1].id.clone();
        if let Body::Ring(children) = &mut c.sets[0].slots[0].body {
            children[0].id.clone_from(&taken);
        }
        c.sets[0].slots.truncate(7);
        move_item(&mut c, &set, Spot::Child(0, 0), Spot::Slot(7)).expect("out");
        assert_ne!(c.sets[0].slots[7].id, taken);
        assert!(crate::validate::validate(&c).is_ok());
    }
}
