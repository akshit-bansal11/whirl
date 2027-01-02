use super::*;

pub(super) fn stay(state: State) -> (State, Intent) {
    (state, Intent::None)
}

pub(super) fn close(mut state: State) -> (State, Intent) {
    state.holding = None;
    (state, Intent::Close)
}

pub(super) fn cancel(mut state: State) -> (State, Intent) {
    state.holding = None;
    (state, Intent::CancelHold)
}

/// No ring, and so no options of one.
pub(super) fn drop_ring(state: &mut State) {
    state.ring = None;
    state.sub = None;
    state.kid = None;
}

fn close_ring(mut state: State) -> (State, Intent) {
    state.on = state.ring;
    drop_ring(&mut state);
    stay(state)
}

/// From the options of a child back to the ring it is in, with that child highlighted.
pub(super) fn back(mut state: State) -> (State, Intent) {
    state.on = None;
    state.kid = state.sub.take();
    stay(state)
}

/// Puts the options of the ring's child `index` in the ring's place.
pub(super) fn open_sub(state: &mut State, index: usize, kid: Option<usize>) {
    state.on = None;
    state.sub = Some(index);
    state.kid = kid;
}

/// The highlight is on the child whose options are showing.
fn on_anchor(state: &State) -> bool {
    state.sub.is_some() && state.kid == Some(0)
}

// A hub press on a note: show the sets behind it, or close if there are none.
fn dismiss(mut state: State) -> (State, Intent) {
    if state.model.as_ref().is_some_and(|m| !m.sets.is_empty()) {
        state.dismissed = true;
        stay(state)
    } else {
        close(state)
    }
}

/// What picking an item needs, copied out so the state can move.
struct Picked {
    item_ref: ItemRef,
    hold: bool,
    opens: bool,
    off: bool,
    lazy: bool,
    children: Option<usize>,
    default_child: Option<u8>,
    direct: bool,
}

impl From<Shown<'_>> for Picked {
    fn from(shown: Shown<'_>) -> Self {
        let item = shown.item;
        Picked {
            item_ref: shown.item_ref,
            hold: item.hold,
            opens: opens(item),
            off: item.off.is_some(),
            lazy: item.lazy,
            children: item.children.as_ref().map(Vec::len),
            default_child: item.default_child,
            direct: item.direct,
        }
    }
}

fn commit(mut state: State, hold: bool, item_ref: ItemRef) -> (State, Intent) {
    if hold {
        state.holding = Some(item_ref.clone());
        return (state, Intent::Hold(item_ref));
    }
    (state, Intent::Activate(item_ref))
}

/// Where the highlight is, as a click would name it.
fn highlighted(state: &State) -> Option<Hit> {
    match (state.kid, state.ring) {
        (Some(kid), Some(_)) => Some(Hit::Child(kid)),
        _ => state.on.map(Hit::Slot),
    }
}

/// Keyboard pick of whatever is highlighted.
fn pick(mut state: State) -> (State, Intent) {
    let Some(hit) = highlighted(&state) else {
        return stay(state);
    };
    match click_on(&state, hit) {
        Click::Nothing => stay(state),
        Click::Opens => {
            if let Hit::Child(kid) = hit {
                // The first option, after the child itself.
                open_sub(&mut state, kid, Some(1));
            } else {
                // A ring still loading has no list yet, so its first child is highlighted ahead
                // of time.
                let empty = current(&state)
                    .is_some_and(|s| s.item.children.as_ref().is_some_and(Vec::is_empty));
                state.ring = state.on;
                state.sub = None;
                state.kid = (!empty).then_some(0);
            }
            stay(state)
        }
        Click::Picks(item_ref) => commit(state, false, item_ref),
        Click::Holds(item_ref) => commit(state, true, item_ref),
    }
}

pub(super) fn turn(mut state: State, page: usize) -> State {
    if page < marks(&state) && page != state.set {
        state.set = page;
        state.on = None;
        state.ring = None;
        state.sub = None;
        state.kid = None;
        state.holding = None;
    }
    state
}

/// Letting go of the Quick shortcut picks the highlighted item, like a click. A submenu, an item
/// that must be held and nothing at all only close. A run, a note, a wheel still loading and the
/// wheel of a drag or a drop stay.
pub(super) fn let_go(mut state: State) -> (State, Intent) {
    let loading = state.model.as_ref().is_some_and(|m| m.loading.is_some());
    if state.progress.is_some() || loading || note_of(&state).is_some() {
        return stay(state);
    }
    if let Some(page) = state.mark.filter(|&page| page < marks(&state)) {
        return stay(turn(state, page));
    }
    if state.dropped {
        return stay(state);
    }
    state.holding = None;
    // A file the wheel took by itself: only a choice is picked, and nothing closes.
    if state.taken {
        return match highlighted(&state).map(|hit| click_on(&state, hit)) {
            Some(Click::Picks(item_ref)) => commit(state, false, item_ref),
            _ => stay(state),
        };
    }
    // A file still carried: the wheel stays, or the file would land on what is behind it.
    if state.model.as_ref().is_some_and(|m| m.mode == Mode::Drag) {
        return stay(state);
    }
    match highlighted(&state).map(|hit| click_on(&state, hit)) {
        Some(Click::Picks(item_ref)) => commit(state, false, item_ref),
        _ => (state, Intent::LetGo),
    }
}

pub(super) fn press(mut state: State, hit: Hit) -> (State, Intent) {
    if state.progress.is_some() {
        return match hit {
            Hit::Hub => (state, Intent::CancelConvert),
            Hit::Outside => close(state),
            _ => stay(state),
        };
    }
    match hit {
        Hit::Hub if note_of(&state).is_some() => return dismiss(state),
        Hit::Hub if state.ring.is_none() => return close(state),
        Hit::Hub if state.sub.is_some() => return back(state),
        Hit::Hub => return close_ring(state),
        Hit::Outside => return close(state),
        Hit::Page(page) => return stay(turn(state, page)),
        _ => {}
    }
    if target(&state, hit).is_none() {
        return stay(state);
    }
    let click = click_on(&state, hit);
    match hit {
        Hit::Slot(index) => {
            state.on = Some(index);
            state.sub = None;
            state.kid = None;
        }
        Hit::Child(index) => {
            state.on = None;
            state.kid = Some(index);
        }
        _ => {}
    }
    match click {
        Click::Nothing => stay(state),
        Click::Opens => {
            match hit {
                Hit::Slot(index) => state.ring = Some(index),
                Hit::Child(index) => open_sub(&mut state, index, Some(0)),
                _ => {}
            }
            stay(state)
        }
        Click::Picks(item_ref) => commit(state, false, item_ref),
        Click::Holds(item_ref) => commit(state, true, item_ref),
    }
}

/// A file drop never guesses: a ring with no default child opens and waits.
pub(super) fn drop_on(mut state: State, hit: Hit) -> (State, Intent) {
    if state.progress.is_some() {
        return stay(state);
    }
    // The entries are still coming: the wheel waits for them.
    if state.model.as_ref().is_some_and(|m| m.loading.is_some()) {
        state.dropped = true;
        return stay(state);
    }
    // Dropped on a mark: that page, and the wheel waits for the pick.
    if let Hit::Page(page) = hit {
        let mut state = turn(state, page);
        state.dropped = true;
        return stay(state);
    }
    let Some(picked) = target(&state, hit).map(Picked::from).filter(|p| !p.lazy) else {
        // In the middle, or on no entry, of a wheel with more pages: it waits for the pick.
        if hit != Hit::Outside && state.model.as_ref().is_some_and(paged) {
            state.dropped = true;
            return stay(state);
        }
        return close(state);
    };
    // Nothing is run and nothing closes: what cannot be used, and the child that is open.
    if picked.off || (state.sub.is_some() && hit == Hit::Child(0)) {
        match hit {
            Hit::Slot(index) => state.on = Some(index),
            Hit::Child(index) => state.kid = Some(index),
            _ => {}
        }
        state.dropped = true;
        return stay(state);
    }
    if let Hit::Child(index) = hit
        && picked.opens
    {
        open_sub(&mut state, index, None);
        state.dropped = true;
        return stay(state);
    }
    if picked.children.is_some() && !(picked.direct && matches!(hit, Hit::Slot(_))) {
        let Hit::Slot(index) = hit else {
            return close(state);
        };
        state.sub = None;
        let child = picked.default_child.and_then(|fallback| {
            let item = at(&shown(&state), index)?.item;
            let child = item.children.as_ref()?.get(usize::from(fallback))?;
            let item_ref = ItemRef {
                child: Some(fallback),
                ..picked.item_ref.clone()
            };
            Some(Picked::from(Shown {
                item: child,
                item_ref,
            }))
        });
        return match child {
            Some(child) if !child.off && !child.opens => {
                if child.hold {
                    close(state)
                } else {
                    commit(state, false, child.item_ref)
                }
            }
            // A default that is not there.
            None if picked.default_child.is_some() => close(state),
            // No default, or one that cannot run by itself: the ring opens and waits.
            _ => {
                state.on = Some(index);
                state.ring = Some(index);
                state.kid = None;
                state.dropped = true;
                stay(state)
            }
        };
    }
    // Letting go of a file is not a hold, so a hold item is never run by a drop.
    if picked.hold {
        close(state)
    } else {
        commit(state, false, picked.item_ref)
    }
}

pub(super) fn hover(mut state: State, hit: Hit) -> (State, Intent) {
    if state.progress.is_some() {
        return stay(state);
    }
    if let Some(holding) = &state.holding {
        let same = target(&state, hit).is_some_and(|under| under.item_ref == *holding);
        return if same { stay(state) } else { cancel(state) };
    }
    // Moving inward is the way back from the options of a child.
    if matches!(hit, Hit::Hub | Hit::Slot(_) | Hit::Page(_)) {
        state.sub = None;
    }
    state.on = match hit {
        Hit::Slot(index) => Some(index),
        _ => None,
    };
    state.kid = match hit {
        Hit::Child(index) => Some(index),
        _ => None,
    };
    state.mark = match hit {
        Hit::Page(page) => Some(page),
        _ => None,
    };
    stay(state)
}

pub(super) fn spin(mut state: State, delta: f32) -> (State, Intent) {
    let count = state.model.as_ref().map_or(0, |m| m.sets.len());
    let blocked = !state.query.is_empty()
        || state.holding.is_some()
        || state.progress.is_some()
        || note_of(&state).is_some();
    if count < 2 || blocked || delta == 0.0 || delta.is_nan() {
        return stay(state);
    }
    let forward = if delta > 0.0 { 1 } else { count - 1 };
    state.set = (state.set + forward) % count;
    state.on = None;
    state.mark = None;
    drop_ring(&mut state);
    stay(state)
}

fn search(mut state: State, query: String) -> (State, Intent) {
    state.query = query;
    state.on = None;
    state.mark = None;
    drop_ring(&mut state);
    stay(state)
}

fn arrow(mut state: State, forward: bool) -> (State, Intent) {
    let items = shown(&state);
    // One step either way round a circle of `n`.
    let turn = |from: usize, n: usize| (from + if forward { 1 } else { n - 1 }) % n;
    if let (Some(kid), Some(_)) = (state.kid, state.ring) {
        let n = ring_items(&state).len();
        if n > 0 {
            state.kid = Some(turn(kid, n));
        }
        return stay(state);
    }
    let filled: Vec<usize> = (0..items.len()).filter(|&i| items[i].is_some()).collect();
    if filled.is_empty() {
        return stay(state);
    }
    let here = state.on.and_then(|on| filled.iter().position(|&i| i == on));
    let next = here.map_or(0, |here| turn(here, filled.len()));
    state.on = filled.get(next).copied();
    drop_ring(&mut state);
    stay(state)
}

fn digit(mut state: State, index: usize) -> (State, Intent) {
    let items = shown(&state);
    // Among the options of a child, 1 is the first option, not the child.
    let in_ring = index + usize::from(state.sub.is_some());
    let child = ring_items(&state).into_iter().nth(in_ring);
    let is_child = child.is_some();
    let Some(hold) = child
        .or_else(|| at(&items, index).cloned())
        .map(|s| s.item.hold)
    else {
        return stay(state);
    };
    if is_child {
        state.kid = Some(in_ring);
    } else {
        state.on = Some(index);
        drop_ring(&mut state);
    }
    // A number key never starts a hold.
    if hold { stay(state) } else { pick(state) }
}

pub(super) fn press_key(mut state: State, key: Key, repeat: bool) -> (State, Intent) {
    // Otherwise a hold, a conversion and a note take no key but Escape.
    if key != Key::Escape
        && (state.holding.is_some() || state.progress.is_some() || note_of(&state).is_some())
    {
        return stay(state);
    }
    match key {
        // One press closes the wheel, whatever it shows. A conversion goes on.
        Key::Escape => close(state),
        Key::Enter => {
            if repeat {
                return stay(state);
            }
            let highlighted = current(&state).is_some();
            // A ring that is still loading has no child yet, and nothing else is meant.
            if state.kid.is_some() && !highlighted {
                return stay(state);
            }
            if highlighted {
                return pick(state);
            }
            let Some(first) = shown(&state).iter().position(Option::is_some) else {
                return stay(state);
            };
            state.on = Some(first);
            state.kid = None;
            pick(state)
        }
        Key::Left => arrow(state, false),
        Key::Right => arrow(state, true),
        Key::Up => {
            // A held key never opens a ring.
            if repeat || on_anchor(&state) {
                return stay(state);
            }
            let ringed = current(&state).is_some_and(|s| opens(s.item));
            if ringed { pick(state) } else { stay(state) }
        }
        Key::Down if state.ring.is_none() => stay(state),
        Key::Down if state.sub.is_some() => back(state),
        Key::Down => close_ring(state),
        Key::PageUp => spin(state, -1.0),
        Key::PageDown => spin(state, 1.0),
        Key::Backspace => {
            if state.query.is_empty() {
                return stay(state);
            }
            let mut query = state.query.clone();
            query.pop();
            search(state, query)
        }
        Key::Char(c) => {
            if state.query.is_empty() && c == ' ' {
                return stay(state);
            }
            // Once a search has started, digits are part of it.
            if state.query.is_empty()
                && let Some(number) = c.to_digit(10)
            {
                if repeat {
                    return stay(state);
                }
                // 1 to 9, and 0 for the tenth.
                return digit(state, (number as usize + 9) % 10);
            }
            let mut query = state.query.clone();
            query.push(c);
            search(state, query)
        }
    }
}

pub(super) fn load(mut state: State, item_ref: &ItemRef, items: Vec<ViewItem>) -> (State, Intent) {
    if items.is_empty() {
        state.kid = None;
    }
    if let Some(model) = state.model.as_mut() {
        for set in model.sets.iter_mut().filter(|s| s.id == item_ref.set) {
            if let Some(Some(item)) = set.slots.get_mut(usize::from(item_ref.slot)) {
                item.children = Some(items.clone());
            }
        }
    }
    // A list shorter than the highlight leaves nothing highlighted.
    if let (Some(kid), Some(_)) = (state.kid, state.ring)
        && kid >= ring_items(&state).len()
    {
        state.kid = None;
    }
    stay(state)
}
