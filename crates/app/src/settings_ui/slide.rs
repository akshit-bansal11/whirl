//! Where the items of the wheel were, so that they slide to where they are.

use whirl_core::config::{MAX_CHILDREN, SLOTS};
use whirl_core::geometry::{HUB, OUTER, R, child_arc, pt};
use whirl_core::wheel_state::State as Wheel;

/// The way from each item's place to where it is drawn: the slots, then the ring's places.
pub type Shift = [(f32, f32); SLOTS + MAX_CHILDREN];

/// An item's index, its label and icon, and where it is.
type Placed<'a> = (usize, (&'a str, &'a str), (f32, f32));

/// The items of the picture: index, name and icon, and the middle of where it is.
fn items(wheel: &Wheel) -> Vec<Placed<'_>> {
    let Some(set) = wheel.model.as_ref().and_then(|m| m.sets.first()) else {
        return Vec::new();
    };
    let at = |r: f64, deg: f64| {
        let (x, y) = pt(r, deg);
        (x as f32, y as f32)
    };
    let mut out = Vec::new();
    for (i, item) in set.slots.iter().enumerate() {
        let Some(item) = item else {
            continue;
        };
        let name = (item.label.as_str(), item.icon.as_str());
        out.push((
            i,
            name,
            at((HUB + R) / 2.0, i as f64 * 360.0 / set.slots.len() as f64),
        ));
    }
    let ring = wheel.ring.and_then(|i| {
        let children = set.slots.get(i)?.as_ref()?.children.as_ref()?;
        Some((i, children))
    });
    if let Some((slot, children)) = ring {
        let arc = child_arc(slot, set.slots.len(), children.len());
        for (i, item) in children.iter().enumerate() {
            let name = (item.label.as_str(), item.icon.as_str());
            let angle = arc.start + i as f64 * arc.width;
            out.push((SLOTS + i, name, at((R + OUTER) / 2.0, angle)));
        }
    }
    out
}

pub fn scaled(shift: &Shift, by: f32) -> Shift {
    shift.map(|(x, y)| (x * by, y * by))
}

/// What each item of `new` has to come back from: its place in `old`, moved by `now`.
/// Items of the same name keep their places if they can. A new item does not move.
pub fn between(old: &Wheel, now: &Shift, new: &Wheel) -> Shift {
    let (old, new) = (items(old), items(new));
    let mut shift = Shift::default();
    let mut used = [false; SLOTS + MAX_CHILDREN];
    let mut find = |index: usize, name: (&str, &str), same_place: bool| {
        let found = old
            .iter()
            .find(|(i, n, _)| *n == name && !used[*i] && (!same_place || *i == index))?;
        used[found.0] = true;
        Some(*found)
    };
    let mut moved = Vec::new();
    for &(i, name, at) in &new {
        // A plus is a place, not a thing: it stays.
        if name.1 == super::PLUS {
            continue;
        }
        match find(i, name, true) {
            Some(from) => moved.push((i, from, at)),
            None => moved.push((i, (usize::MAX, name, at), at)),
        }
    }
    for (i, from, at) in moved {
        let from = if from.0 == usize::MAX {
            match find(i, from.1, false) {
                Some(from) => from,
                None => continue,
            }
        } else {
            from
        };
        let drift = now.get(from.0).copied().unwrap_or_default();
        shift[i] = (from.2.0 + drift.0 - at.0, from.2.1 + drift.1 - at.1);
    }
    shift
}

#[cfg(test)]
mod tests {
    use whirl_core::view::{Mode, ViewItem, ViewSet, WheelModel};
    use whirl_core::wheel_state::{Event, step};

    use super::*;

    fn wheel(names: [&str; 3]) -> Wheel {
        let slots = names
            .iter()
            .map(|name| {
                Some(ViewItem {
                    label: (*name).to_owned(),
                    icon: "lib:folder".to_owned(),
                    hold: false,
                    lazy: false,
                    children: None,
                    default_child: None,
                    direct: false,
                    detail: None,
                    off: None,
                })
            })
            .collect();
        let model = WheelModel {
            session: 0,
            mode: Mode::Hotkey,
            title: String::new(),
            waiting: false,
            sets: vec![ViewSet {
                id: String::new(),
                name: String::new(),
                slots,
            }],
            active_set: 0,
            note: None,
            loading: None,
        };
        step(Wheel::default(), Event::Model(model)).0
    }

    #[test]
    fn swapped_items_come_from_each_others_places() {
        let (old, new) = (wheel(["a", "b", "c"]), wheel(["b", "a", "c"]));
        let shift = between(&old, &Shift::default(), &new);
        assert!(shift[0] != (0.0, 0.0));
        assert_eq!(shift[0], (-shift[1].0, -shift[1].1));
        assert_eq!(shift[2], (0.0, 0.0));
        // Interrupted half way: it goes on from where it is.
        let half = scaled(&shift, 0.5);
        let back = between(&new, &half, &old);
        assert!((back[0].0 - half[0].0).abs() < 0.01);
        assert!((back[0].1 - half[0].1).abs() < 0.01);
    }
}
