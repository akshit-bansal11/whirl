//! Moving things about on a wheel: what a drag, the bin and Duplicate do to a config. A wheel is
//! three lists deep: its items, a submenu of one of them, and the third level behind an item of
//! that submenu. Nothing has a fixed place: what is put somewhere makes the others move along.

use crate::config::{Action, Body, Child, Config, SLOTS, Slot};

use super::{MAX_CHILDREN, MAX_OPTIONS, find_wheel, find_wheel_mut, new_id};

/// An item of a wheel, or a place in one of its lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Slot(usize),
    /// An item of the submenu in a slot.
    Child(usize, usize),
    /// An item of the third level, behind an item of a submenu.
    Sub(usize, usize, usize),
}

impl Spot {
    /// The slot it is in or on.
    pub fn slot(self) -> usize {
        match self {
            Self::Slot(slot) | Self::Child(slot, _) | Self::Sub(slot, _, _) => slot,
        }
    }

    /// Its place in its own list.
    pub fn index(self) -> usize {
        match self {
            Self::Slot(i) | Self::Child(_, i) | Self::Sub(_, _, i) => i,
        }
    }

    /// The place `i` of the same list.
    pub fn at(self, i: usize) -> Self {
        match self {
            Self::Slot(_) => Self::Slot(i),
            Self::Child(slot, _) => Self::Child(slot, i),
            Self::Sub(slot, child, _) => Self::Sub(slot, child, i),
        }
    }

    /// The item whose list it is in.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::Slot(_) => None,
            Self::Child(slot, _) => Some(Self::Slot(slot)),
            Self::Sub(slot, child, _) => Some(Self::Child(slot, child)),
        }
    }

    /// The place `i` of the list behind it. The third level has none.
    pub fn child(self, i: usize) -> Option<Self> {
        match self {
            Self::Slot(slot) => Some(Self::Child(slot, i)),
            Self::Child(slot, child) => Some(Self::Sub(slot, child, i)),
            Self::Sub(..) => None,
        }
    }

    /// The most items its list holds.
    pub fn limit(self) -> usize {
        limit(self.path().len() - 1)
    }

    /// What is said when its list takes no more.
    pub fn full(self) -> Refused {
        full(self.path().len() - 1)
    }

    fn path(self) -> Vec<usize> {
        match self {
            Self::Slot(a) => vec![a],
            Self::Child(a, b) => vec![a, b],
            Self::Sub(a, b, c) => vec![a, b, c],
        }
    }

    fn of(path: &[usize]) -> Self {
        match *path {
            [a] => Self::Slot(a),
            [a, b] => Self::Child(a, b),
            [a, b, c, ..] => Self::Sub(a, b, c),
            [] => Self::Slot(0),
        }
    }
}

/// Where something is put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// Into the list of this place, before what is there now. One past the end is the end.
    Before(Spot),
    /// Into the submenu of this item, at its end.
    Into(Spot),
}

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    WheelFull,
    RingFull,
    SubFull,
    /// It would be a level deeper than there is.
    Nested,
    /// The open windows are only ever on the wheel itself.
    OpenWindows,
    /// There is nothing there.
    Gone,
}

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Self::WheelFull => "A wheel holds up to 10 items.",
            Self::RingFull => "A submenu holds up to 10 items.",
            Self::SubFull => "The third level holds up to 5 items.",
            Self::Nested => "A submenu cannot go that deep.",
            Self::OpenWindows => "Open windows goes on the wheel itself only.",
            Self::Gone => "There is nothing there.",
        }
    }
}

fn limit(depth: usize) -> usize {
    [SLOTS, MAX_CHILDREN, MAX_OPTIONS][depth.min(2)]
}

fn full(depth: usize) -> Refused {
    [Refused::WheelFull, Refused::RingFull, Refused::SubFull][depth.min(2)]
}

/// An item of any level, so that one piece of code serves all three.
#[derive(Clone)]
struct Node {
    id: String,
    label: String,
    icon: String,
    holds: Holds,
}

#[derive(Clone)]
enum Holds {
    Action(Action),
    Ring(Vec<Node>),
    OpenWindows,
}

fn from_child(c: &Child) -> Node {
    Node {
        id: c.id.clone(),
        label: c.label.clone(),
        icon: c.icon.clone(),
        holds: match &c.action {
            Some(action) => Holds::Action(action.clone()),
            None => Holds::Ring(c.items.iter().map(from_child).collect()),
        },
    }
}

fn from_slot(s: &Slot) -> Node {
    Node {
        id: s.id.clone(),
        label: s.label.clone(),
        icon: s.icon.clone(),
        holds: match &s.body {
            Body::Action(action) => Holds::Action(action.clone()),
            Body::Ring(children) => Holds::Ring(children.iter().map(from_child).collect()),
            Body::OpenWindows => Holds::OpenWindows,
        },
    }
}

fn to_child(node: Node) -> Child {
    let (action, items) = match node.holds {
        Holds::Action(action) => (Some(action), Vec::new()),
        Holds::Ring(kids) => (None, kids.into_iter().map(to_child).collect()),
        // Never below the wheel: `fits` refuses it.
        Holds::OpenWindows => (None, Vec::new()),
    };
    Child {
        id: node.id,
        label: node.label,
        icon: node.icon,
        action,
        items,
    }
}

fn to_slot(node: Node) -> Slot {
    Slot {
        id: node.id,
        label: node.label,
        icon: node.icon,
        body: match node.holds {
            Holds::Action(action) => Body::Action(action),
            Holds::Ring(kids) => Body::Ring(kids.into_iter().map(to_child).collect()),
            Holds::OpenWindows => Body::OpenWindows,
        },
    }
}

/// Changes the wheel as a tree. Nothing changes when `change` refuses.
fn on_tree<T>(
    c: &mut Config,
    set: &str,
    change: impl FnOnce(&mut Vec<Node>) -> Result<T, Refused>,
) -> Result<T, Refused> {
    let set = find_wheel_mut(c, set).ok_or(Refused::Gone)?;
    let mut tree: Vec<Node> = set.slots.iter().map(from_slot).collect();
    let done = change(&mut tree)?;
    set.slots = tree.into_iter().map(to_slot).collect();
    Ok(done)
}

/// The list behind the items of `owners`.
fn list<'a>(tree: &'a mut Vec<Node>, owners: &[usize]) -> Result<&'a mut Vec<Node>, Refused> {
    owners
        .iter()
        .try_fold(tree, |list, &i| match list.get_mut(i) {
            Some(Node {
                holds: Holds::Ring(kids),
                ..
            }) => Ok(kids),
            _ => Err(Refused::Gone),
        })
}

/// Whether an item can be in a list so many levels down.
fn fits(node: &Node, depth: usize) -> Result<(), Refused> {
    match (&node.holds, depth) {
        (_, 0) | (Holds::Action(_), _) => Ok(()),
        (Holds::OpenWindows, _) => Err(Refused::OpenWindows),
        (Holds::Ring(_), 2..) => Err(Refused::Nested),
        (Holds::Ring(kids), _) => {
            if kids.len() > MAX_OPTIONS {
                Err(Refused::SubFull)
            } else if kids.iter().all(|k| matches!(k.holds, Holds::Action(_))) {
                Ok(())
            } else {
                Err(Refused::Nested)
            }
        }
    }
}

/// The list and the place in it that a destination names.
fn resolve(tree: &mut Vec<Node>, to: Dest) -> Result<(Vec<usize>, usize), Refused> {
    match to {
        Dest::Before(spot) => {
            let mut owners = spot.path();
            let at = owners.pop().unwrap_or(0);
            let len = list(tree, &owners)?.len();
            Ok((owners, at.min(len)))
        }
        Dest::Into(spot) => {
            let owners = spot.path();
            if owners.len() > 2 {
                return Err(Refused::Nested);
            }
            let len = list(tree, &owners)?.len();
            Ok((owners, len))
        }
    }
}

/// An id is only its own within a list: a newcomer with a taken one gets another.
fn place(into: &mut Vec<Node>, at: usize, mut node: Node) {
    if into.iter().any(|n| n.id == node.id) {
        node.id = new_id();
    }
    into.insert(at, node);
}

/// Where the path `of` points once the item at `gone` was taken out.
fn after_removing(of: &mut [usize], gone: &[usize]) {
    let level = gone.len() - 1;
    if of.len() >= gone.len() && of[..level] == gone[..level] && of[level] > gone[level] {
        of[level] -= 1;
    }
}

/// Takes out the submenus that have nothing left, from the list behind `owners` upward: an empty
/// one is not valid. `keep` follows its item.
fn prune(tree: &mut Vec<Node>, mut owners: Vec<usize>, keep: &mut [usize]) {
    while !owners.is_empty() && list(tree, &owners).is_ok_and(|l| l.is_empty()) {
        let gone = owners.clone();
        let Some(at) = owners.pop() else {
            return;
        };
        let Ok(above) = list(tree, &owners) else {
            return;
        };
        above.remove(at);
        after_removing(keep, &gone);
    }
}

/// Puts a new item on a wheel.
pub fn insert(c: &mut Config, set: &str, to: Dest, item: Slot) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        let node = from_slot(&item);
        let (mut owners, at) = resolve(tree, to)?;
        fits(&node, owners.len())?;
        let depth = owners.len();
        let into = list(tree, &owners)?;
        if into.len() >= limit(depth) {
            return Err(full(depth));
        }
        place(into, at, node);
        owners.push(at);
        Ok(Spot::of(&owners))
    })
}

/// What a drag, or a move with the keys, does. Returns where the item ends up. Nothing changes
/// when it is refused.
pub fn move_item(c: &mut Config, set: &str, from: Spot, to: Dest) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        let source = from.path();
        let (mut owners, mut at) = resolve(tree, to)?;
        let mut from_owners = source.clone();
        let index = from_owners.pop().ok_or(Refused::Gone)?;
        let node = list(tree, &from_owners)?
            .get(index)
            .ok_or(Refused::Gone)?
            .clone();
        // Not into itself.
        if owners.starts_with(&source) {
            return Err(Refused::Nested);
        }
        let same = owners == from_owners;
        if same && matches!(to, Dest::Before(_)) && (at == index || at == index + 1) {
            return Ok(from);
        }
        let depth = owners.len();
        fits(&node, depth)?;
        if !same && list(tree, &owners)?.len() >= limit(depth) {
            return Err(full(depth));
        }
        list(tree, &from_owners)?.remove(index);
        if same && at > index {
            at -= 1;
        } else if !same {
            after_removing(&mut owners, &source);
        }
        place(list(tree, &owners)?, at, node);
        owners.push(at);
        prune(tree, from_owners, &mut owners);
        Ok(Spot::of(&owners))
    })
}

/// What the bin and Delete do. Returns the neighbour, which is chosen next.
pub fn remove(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        let mut owners = at.path();
        let index = owners.pop().ok_or(Refused::Gone)?;
        let from = list(tree, &owners)?;
        if index >= from.len() {
            return Err(Refused::Gone);
        }
        from.remove(index);
        // A submenu with nothing left goes too, and then its neighbour is chosen.
        let mut chosen = index;
        while from_len(tree, &owners) == 0 && !owners.is_empty() {
            chosen = owners.pop().unwrap_or(0);
            let above = list(tree, &owners)?;
            above.remove(chosen);
        }
        let len = from_len(tree, &owners);
        owners.push(chosen.min(len.saturating_sub(1)));
        Ok(Spot::of(&owners))
    })
}

fn from_len(tree: &mut Vec<Node>, owners: &[usize]) -> usize {
    list(tree, owners).map_or(0, |l| l.len())
}

/// A copy with ids of its own, right after the item.
pub fn duplicate(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        let mut owners = at.path();
        let index = owners.pop().ok_or(Refused::Gone)?;
        let depth = owners.len();
        let into = list(tree, &owners)?;
        let mut copy = into.get(index).ok_or(Refused::Gone)?.clone();
        if into.len() >= limit(depth) {
            return Err(full(depth));
        }
        renew(&mut copy);
        into.insert(index + 1, copy);
        owners.push(index + 1);
        Ok(Spot::of(&owners))
    })
}

fn renew(node: &mut Node) {
    node.id = new_id();
    if let Holds::Ring(kids) = &mut node.holds {
        kids.iter_mut().for_each(renew);
    }
}

fn node_at(tree: &mut Vec<Node>, at: Spot) -> Result<&mut Node, Refused> {
    let mut owners = at.path();
    let index = owners.pop().ok_or(Refused::Gone)?;
    list(tree, &owners)?.get_mut(index).ok_or(Refused::Gone)
}

/// Makes an item with an action a submenu that holds it, so that nothing is lost.
pub fn into_submenu(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        if matches!(at, Spot::Sub(..)) {
            return Err(Refused::Nested);
        }
        let node = node_at(tree, at)?;
        let Holds::Action(action) = &node.holds else {
            return Err(Refused::Gone);
        };
        let first = Node {
            id: new_id(),
            label: node.label.clone(),
            icon: node.icon.clone(),
            holds: Holds::Action(action.clone()),
        };
        node.holds = Holds::Ring(vec![first]);
        Ok(at)
    })
}

fn first_action(node: &Node) -> Option<&Action> {
    match &node.holds {
        Holds::Action(action) => Some(action),
        Holds::Ring(kids) => kids.iter().find_map(first_action),
        Holds::OpenWindows => None,
    }
}

/// Makes a submenu a single item again, with the first action it held. Everything else in it is
/// gone: the caller asks first.
pub fn into_item(c: &mut Config, set: &str, at: Spot) -> Result<Spot, Refused> {
    on_tree(c, set, |tree| {
        let node = node_at(tree, at)?;
        if !matches!(node.holds, Holds::Ring(_)) {
            return Err(Refused::Gone);
        }
        let action = first_action(node).ok_or(Refused::Gone)?.clone();
        node.holds = Holds::Action(action);
        Ok(at)
    })
}

/// An item of any level, to be read.
pub struct Entry<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub action: Option<&'a Action>,
    /// How many items its submenu holds, if it has one.
    pub count: Option<usize>,
}

fn entry_of(c: &Child) -> Entry<'_> {
    Entry {
        id: &c.id,
        label: &c.label,
        icon: &c.icon,
        action: c.action.as_ref(),
        count: c.action.is_none().then_some(c.items.len()),
    }
}

pub fn entry<'a>(c: &'a Config, set: &str, at: Spot) -> Option<Entry<'a>> {
    match at {
        Spot::Slot(i) => find_wheel(c, set)?.slots.get(i).map(|s| Entry {
            id: &s.id,
            label: &s.label,
            icon: &s.icon,
            action: match &s.body {
                Body::Action(action) => Some(action),
                _ => None,
            },
            count: match &s.body {
                Body::Ring(children) => Some(children.len()),
                _ => None,
            },
        }),
        Spot::Child(i, a) => ring(c, set, i)?.get(a).map(entry_of),
        Spot::Sub(i, a, b) => ring(c, set, i)?.get(a)?.items.get(b).map(entry_of),
    }
}

/// How many items the list of `at` has.
pub fn len_of(c: &Config, set: &str, at: Spot) -> usize {
    match at.parent() {
        None => find_wheel(c, set).map_or(0, |w| w.slots.len()),
        Some(parent) => entry(c, set, parent).and_then(|e| e.count).unwrap_or(0),
    }
}

/// The label and icon of the item at a place, to be changed.
pub fn face_mut<'a>(
    c: &'a mut Config,
    set: &str,
    at: Spot,
) -> Option<(&'a mut String, &'a mut String)> {
    let slot = find_wheel_mut(c, set)?.slots.get_mut(at.slot())?;
    if let Spot::Slot(_) = at {
        return Some((&mut slot.label, &mut slot.icon));
    }
    let Body::Ring(children) = &mut slot.body else {
        return None;
    };
    let item = match at {
        Spot::Child(_, a) => children.get_mut(a)?,
        Spot::Sub(_, a, b) => children.get_mut(a)?.items.get_mut(b)?,
        Spot::Slot(_) => return None,
    };
    Some((&mut item.label, &mut item.icon))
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
    entry(c, set, at).map(|e| e.label)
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
