//! Pure wheel behaviour: `step(state, event)` returns the next state and what to do.
//! It matches `src/wheel/wheel-state.ts` and the pure parts of `src/wheel/wheel.tsx`.

use crate::geometry::{self, Hit, LABEL_MAX, Ring};
use crate::view::{ItemRef, Mode, Note, ViewItem, WheelModel, is_converter};

const MATCHES: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub model: Option<WheelModel>,
    pub set: usize,
    pub on: Option<usize>,
    pub ring: Option<usize>,
    pub kid: Option<usize>,
    /// The page mark under the pointer.
    pub mark: Option<usize>,
    pub query: String,
    pub holding: Option<ItemRef>,
    /// The note was closed and the sets behind it are showing.
    pub dismissed: bool,
    /// 0..1 while a conversion runs.
    pub progress: Option<f32>,
    /// A file was dropped on a ring that needs a choice, and the wheel waits for it.
    pub dropped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    None,
    Activate(ItemRef),
    /// The shortcut was let go with nothing to pick.
    LetGo,
    Hold(ItemRef),
    CancelHold,
    CancelConvert,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Backspace,
    Char(char),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Model(WheelModel),
    Closed,
    Hover(Hit),
    Dwell(usize),
    /// A drag rested on a page mark.
    Turn(usize),
    Press(Hit),
    Release,
    /// Quick mode: the shortcut is no longer held.
    LetGo,
    Drop(Hit),
    Key {
        key: Key,
        repeat: bool,
    },
    Keyup(Key),
    Spin(f32),
    Progress(f32),
    /// What a lazy ring holds, fetched after it opened.
    Children {
        session: u32,
        item_ref: ItemRef,
        items: Vec<ViewItem>,
    },
    /// The note timer ran out.
    Expire,
}

/// One item on screen and what names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown<'a> {
    pub item: &'a ViewItem,
    pub item_ref: ItemRef,
}

/// Picking it opens a ring. A lazy ring gets its children after it opens.
pub fn opens(item: &ViewItem) -> bool {
    item.lazy || item.children.is_some()
}

/// Cuts `text` to `max` places of [`label_width`], the last one an ellipsis, and never inside a
/// character.
pub fn clip(text: &str, max: usize) -> String {
    if label_width(text) <= max {
        return text.to_owned();
    }
    // One place is the ellipsis.
    let mut left = max.saturating_sub(1);
    let mut cut: String = text
        .chars()
        .take_while(|&c| {
            let fits = char_width(c) <= left;
            if fits {
                left -= char_width(c);
            }
            fits
        })
        .collect();
    cut.push('…');
    cut
}

/// Two for a wide character, such as CJK or emoji, else one.
// ponytail: the common wide blocks, and a joined emoji counts each part. A Unicode width table is
// the upgrade if a label is ever placed wrong.
fn char_width(c: char) -> usize {
    match u32::from(c) {
        0x1100..=0x115f
        | 0x2e80..=0x303e
        | 0x3041..=0x33ff
        | 0x3400..=0x4dbf
        | 0x4e00..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe4f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// How many places of the monospaced wheel font `text` takes. This is the `chars` that
/// [`geometry::outer_label`] takes.
pub fn label_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// The label drawn on an outer sector. An inner one shows its whole label.
/// Place it with `outer_label(a0, a1, label_width(&outer_text(item)))`.
pub fn outer_text(item: &ViewItem) -> String {
    clip(&item.label, LABEL_MAX)
}

/// What a screen reader calls the item.
pub fn item_name(item: &ViewItem) -> String {
    match item.detail.as_deref() {
        Some(detail) if !detail.is_empty() => format!("{}, {detail}", item.label),
        _ => item.label.clone(),
    }
}

/// The note on screen, if any.
pub fn note_of(state: &State) -> Option<&Note> {
    if state.dismissed {
        return None;
    }
    state.model.as_ref()?.note.as_ref()
}

/// A note with nothing behind it closes by itself. One with Undo stays longer.
pub fn expires(state: &State) -> bool {
    note_of(state).is_some() && state.model.as_ref().is_some_and(|m| m.sets.is_empty())
}

/// The sectors on screen: the active set's slots, or the matches while typing.
pub fn shown(state: &State) -> Vec<Option<Shown<'_>>> {
    let Some(model) = state.model.as_ref() else {
        return Vec::new();
    };
    if model.waiting || note_of(state).is_some() {
        return Vec::new();
    }
    if state.query.is_empty() {
        let Some(set) = model.sets.get(state.set) else {
            return Vec::new();
        };
        return (0u8..)
            .zip(&set.slots)
            .map(|(slot, item)| {
                item.as_ref().map(|item| Shown {
                    item,
                    item_ref: ItemRef {
                        set: set.id.clone(),
                        slot,
                        child: None,
                    },
                })
            })
            .collect();
    }
    let needle = state.query.to_lowercase();
    let mut found = Vec::new();
    let mut add = |item, set: &String, slot, child| {
        let item: &ViewItem = item;
        if found.len() < MATCHES && item.label.to_lowercase().contains(&needle) {
            let item_ref = ItemRef {
                set: set.clone(),
                slot,
                child,
            };
            found.push(Some(Shown { item, item_ref }));
        }
    };
    for set in &model.sets {
        for (slot, item) in (0u8..).zip(&set.slots) {
            let Some(item) = item.as_ref().filter(|item| !item.lazy) else {
                continue;
            };
            match &item.children {
                None => add(item, &set.id, slot, None),
                Some(children) => {
                    for (child, item) in (0u8..).zip(children) {
                        add(item, &set.id, slot, Some(child));
                    }
                }
            }
        }
    }
    found
}

fn child_of<'a>(parent: Option<&Shown<'a>>, child: usize) -> Option<Shown<'a>> {
    let parent = parent?;
    let item = parent.item.children.as_ref()?.get(child)?;
    Some(Shown {
        item,
        item_ref: ItemRef {
            child: u8::try_from(child).ok(),
            ..parent.item_ref.clone()
        },
    })
}

fn at<'a, 'b>(items: &'b [Option<Shown<'a>>], index: usize) -> Option<&'b Shown<'a>> {
    items.get(index)?.as_ref()
}

/// The highlighted item: the ring child if one is, else the slot.
pub fn current(state: &State) -> Option<Shown<'_>> {
    let items = shown(state);
    if let (Some(kid), Some(ring)) = (state.kid, state.ring) {
        return child_of(at(&items, ring), kid);
    }
    at(&items, state.on?).cloned()
}

fn target(state: &State, hit: Hit) -> Option<Shown<'_>> {
    let items = shown(state);
    match hit {
        Hit::Slot(index) => at(&items, index).cloned(),
        Hit::Child(index) => child_of(at(&items, state.ring?), index),
        _ => None,
    }
}

/// The open ring's children, if it has any.
fn ring_count(items: &[Option<Shown<'_>>], ring: usize) -> usize {
    at(items, ring)
        .and_then(|s| s.item.children.as_ref())
        .map_or(0, Vec::len)
}

/// Whether the wheel shows the converter's pages, when there is more than one.
fn paged(model: &WheelModel) -> bool {
    model.sets.len() > 1 && model.sets.iter().all(|s| is_converter(&s.id))
}

/// How many page marks are on screen. Only a file drag has them: the drag keeps the mouse wheel
/// and the keys to itself, so resting on a mark is its one way to another page.
pub fn marks(state: &State) -> usize {
    let Some(model) = state.model.as_ref() else {
        return 0;
    };
    let shown = state.query.is_empty()
        && state.progress.is_none()
        && !model.waiting
        && note_of(state).is_none()
        && model.mode == Mode::Drag
        && !state.dropped
        && paged(model);
    if shown { model.sets.len() } else { 0 }
}

/// What is under the point, in wheel units.
pub fn hit_at(state: &State, x: f32, y: f32) -> Hit {
    let marked = geometry::page_marks(marks(state))
        .position(|(mx, my)| (f64::from(x) - mx).hypot(f64::from(y) - my) <= geometry::MARK);
    if let Some(page) = marked {
        return Hit::Page(page);
    }
    let items = shown(state);
    let ring = state.ring.and_then(|slot| {
        let count = ring_count(&items, slot);
        (count > 0).then_some(Ring { slot, count })
    });
    geometry::hit(x, y, items.len(), ring)
}

struct Hub {
    top: String,
    middle: String,
    low: String,
    detail: Option<String>,
}

fn hub(state: &State) -> Hub {
    let plain = |top: &str, middle: &str, low: &str| Hub {
        top: top.to_owned(),
        middle: middle.to_owned(),
        low: low.to_owned(),
        detail: None,
    };
    let Some(model) = state.model.as_ref() else {
        return plain("", "", "");
    };
    if state.progress.is_some() {
        return plain(&model.title, "Working", "");
    }
    if model.waiting {
        return plain("", "Waiting", "for a file");
    }
    let set = model.sets.get(state.set);
    let picked = current(state).map(|s| s.item);
    let items = shown(state);
    let query = state.query.as_str();
    let converting = set.is_some_and(|s| is_converter(&s.id));
    let titled = model.mode == Mode::Drag || converting;
    let top = if !query.is_empty() {
        "Find"
    } else if titled {
        &model.title
    } else {
        set.map_or("", |s| &s.name)
    };
    let found = if items.is_empty() { "No match" } else { query };
    let open = state.ring.and_then(|ring| at(&items, ring)).map(|s| s.item);
    let empty = open.is_some_and(|o| o.lazy && o.children.as_ref().is_some_and(|c| c.is_empty()));
    let page = set.filter(|_| paged(model)).map_or("Whirl", |s| &s.name);
    let idle = if query.is_empty() { page } else { found };
    let middle = if empty {
        "No windows"
    } else {
        picked.map_or(idle, |p| &p.label)
    };
    let pages = query.is_empty() && model.sets.len() > 1 && marks(state) == 0;
    let hint = if picked.is_some_and(|p| p.hold) {
        "hold".to_owned()
    } else if picked.is_none() && pages {
        let word = if paged(model) { "" } else { "set " };
        format!("{word}{} of {}", state.set + 1, model.sets.len())
    } else {
        String::new()
    };
    let detail = picked
        .and_then(|p| p.detail.clone())
        .filter(|d| !d.is_empty());
    Hub {
        top: top.to_owned(),
        middle: middle.to_owned(),
        low: detail.as_deref().map_or(hint, |d| clip(d, 15)),
        detail,
    }
}

/// The three lines in the hub, top to bottom, cut to what fits.
pub fn hub_text(state: &State) -> [String; 3] {
    let Hub {
        top, middle, low, ..
    } = hub(state);
    [clip(&top, 14), clip(&middle, 11), low]
}

/// What a screen reader is told. `None` while there is no wheel or a note says it instead.
pub fn announcement(state: &State) -> Option<String> {
    if state.model.is_none() || note_of(state).is_some() {
        return None;
    }
    let Hub { middle, detail, .. } = hub(state);
    Some(match detail {
        Some(detail) => format!("{middle}, {detail}"),
        None => middle,
    })
}

fn stay(state: State) -> (State, Intent) {
    (state, Intent::None)
}

fn close(mut state: State) -> (State, Intent) {
    state.holding = None;
    (state, Intent::Close)
}

fn cancel(mut state: State) -> (State, Intent) {
    state.holding = None;
    (state, Intent::CancelHold)
}

fn close_ring(mut state: State) -> (State, Intent) {
    state.on = state.ring;
    state.ring = None;
    state.kid = None;
    stay(state)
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

/// Keyboard pick of whatever is highlighted.
fn pick(mut state: State) -> (State, Intent) {
    let Some(picked) = current(&state).map(Picked::from) else {
        return stay(state);
    };
    if picked.opens {
        // A ring still loading has no list yet, so its first child is highlighted ahead of time.
        state.ring = state.on;
        state.kid = (picked.children != Some(0)).then_some(0);
        return stay(state);
    }
    commit(state, picked.hold, picked.item_ref)
}

/// Letting go of the Quick shortcut picks the highlighted item, like a click. A submenu, an item
/// that must be held and nothing at all only close. A run, a note and a dropped file stay.
fn let_go(mut state: State) -> (State, Intent) {
    if state.progress.is_some() || state.dropped || note_of(&state).is_some() {
        return stay(state);
    }
    state.holding = None;
    // Before the drop a file has not been let go, so nothing is picked.
    if state.model.as_ref().is_some_and(|m| m.mode == Mode::Drag) {
        return (state, Intent::LetGo);
    }
    match current(&state).map(Picked::from) {
        Some(picked) if !picked.opens && !picked.hold => commit(state, false, picked.item_ref),
        _ => (state, Intent::LetGo),
    }
}

fn turn(mut state: State, page: usize) -> State {
    if page < marks(&state) && page != state.set {
        state.set = page;
        state.on = None;
        state.ring = None;
        state.kid = None;
    }
    state
}

fn press(mut state: State, hit: Hit) -> (State, Intent) {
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
        Hit::Hub => return close_ring(state),
        Hit::Outside => return close(state),
        Hit::Page(page) => return stay(turn(state, page)),
        _ => {}
    }
    let Some(picked) = target(&state, hit).map(Picked::from) else {
        return stay(state);
    };
    if let Hit::Slot(index) = hit {
        state.on = Some(index);
        state.kid = None;
        if picked.opens {
            state.ring = Some(index);
            return stay(state);
        }
    } else {
        state.on = None;
        state.kid = picked.item_ref.child.map(usize::from);
    }
    commit(state, picked.hold, picked.item_ref)
}

/// A file drop never guesses: a ring with no default child opens and waits.
fn drop_on(mut state: State, hit: Hit) -> (State, Intent) {
    if state.progress.is_some() {
        return stay(state);
    }
    // Dropped on a mark: that page, and the wheel waits for the pick.
    if let Hit::Page(page) = hit {
        // Turned first: after a drop there are no marks left to turn by.
        let mut state = turn(state, page);
        state.dropped = true;
        return stay(state);
    }
    let Some(picked) = target(&state, hit).map(Picked::from).filter(|p| !p.lazy) else {
        return close(state);
    };
    if picked.children.is_some() && !(picked.direct && matches!(hit, Hit::Slot(_))) {
        let Hit::Slot(index) = hit else {
            return close(state);
        };
        let Some(fallback) = picked.default_child else {
            state.on = Some(index);
            state.ring = Some(index);
            state.kid = None;
            state.dropped = true;
            return stay(state);
        };
        let child = target(&state, hit)
            .and_then(|parent| child_of(Some(&parent), usize::from(fallback)))
            .map(Picked::from);
        return match child {
            Some(child) if !child.hold => commit(state, false, child.item_ref),
            _ => close(state),
        };
    }
    // Letting go of a file is not a hold, so a hold item is never run by a drop.
    if picked.hold {
        close(state)
    } else {
        commit(state, false, picked.item_ref)
    }
}

fn hover(mut state: State, hit: Hit) -> (State, Intent) {
    if state.progress.is_some() {
        return stay(state);
    }
    if let Some(holding) = &state.holding {
        let same = target(&state, hit).is_some_and(|under| under.item_ref == *holding);
        return if same { stay(state) } else { cancel(state) };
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

fn spin(mut state: State, delta: f32) -> (State, Intent) {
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
    state.ring = None;
    state.kid = None;
    stay(state)
}

fn search(mut state: State, query: String) -> (State, Intent) {
    state.query = query;
    state.on = None;
    state.ring = None;
    state.kid = None;
    stay(state)
}

fn arrow(mut state: State, forward: bool) -> (State, Intent) {
    let items = shown(&state);
    // One step either way round a circle of `n`.
    let turn = |from: usize, n: usize| (from + if forward { 1 } else { n - 1 }) % n;
    if let (Some(kid), Some(ring)) = (state.kid, state.ring) {
        let n = ring_count(&items, ring);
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
    state.ring = None;
    state.kid = None;
    stay(state)
}

fn digit(mut state: State, index: usize) -> (State, Intent) {
    let items = shown(&state);
    let child = state
        .ring
        .and_then(|ring| child_of(at(&items, ring), index));
    let is_child = child.is_some();
    let Some(hold) = child
        .or_else(|| at(&items, index).cloned())
        .map(|s| s.item.hold)
    else {
        return stay(state);
    };
    if is_child {
        state.kid = Some(index);
    } else {
        state.on = Some(index);
        state.ring = None;
        state.kid = None;
    }
    // A number key never starts a hold.
    if hold { stay(state) } else { pick(state) }
}

fn press_key(mut state: State, key: Key, repeat: bool) -> (State, Intent) {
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
            if repeat || state.kid.is_some() {
                return stay(state);
            }
            let items = shown(&state);
            let ringed = state
                .on
                .and_then(|on| at(&items, on))
                .is_some_and(|s| opens(s.item));
            if ringed { pick(state) } else { stay(state) }
        }
        Key::Down if state.ring.is_none() => stay(state),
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
                && let '1'..='8' = c
            {
                if repeat {
                    return stay(state);
                }
                return digit(state, usize::from(c as u8 - b'1'));
            }
            let mut query = state.query.clone();
            query.push(c);
            search(state, query)
        }
    }
}

fn load(mut state: State, item_ref: &ItemRef, items: Vec<ViewItem>) -> (State, Intent) {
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
    if let (Some(kid), Some(ring)) = (state.kid, state.ring) {
        let past = at(&shown(&state), ring)
            .and_then(|s| s.item.children.as_ref())
            .is_some_and(|c| kid >= c.len());
        if past {
            state.kid = None;
        }
    }
    stay(state)
}

pub fn step(mut state: State, event: Event) -> (State, Intent) {
    let event = match event {
        Event::Model(model) => {
            let set = usize::from(model.active_set);
            return stay(State {
                model: Some(model),
                set,
                ..State::default()
            });
        }
        Event::Closed => return stay(State::default()),
        event => event,
    };
    let Some(session) = state.model.as_ref().map(|m| m.session) else {
        return stay(state);
    };
    match event {
        // Both returned above.
        Event::Model(_) | Event::Closed => stay(state),
        Event::Hover(hit) => hover(state, hit),
        Event::Dwell(slot) => {
            if state.holding.is_some() || state.progress.is_some() {
                return stay(state);
            }
            let items = shown(&state);
            let ring = at(&items, slot).filter(|s| opens(s.item)).map(|_| slot);
            if ring != state.ring {
                state.ring = ring;
                state.kid = None;
            }
            stay(state)
        }
        Event::Press(hit) => {
            if state.holding.is_some() {
                stay(state)
            } else {
                press(state, hit)
            }
        }
        Event::Release => {
            if state.holding.is_some() {
                cancel(state)
            } else {
                stay(state)
            }
        }
        Event::LetGo => let_go(state),
        Event::Drop(hit) => drop_on(state, hit),
        Event::Turn(page) => stay(turn(state, page)),
        Event::Key { key, repeat } => press_key(state, key, repeat),
        Event::Keyup(key) => {
            if key == Key::Enter && state.holding.is_some() {
                cancel(state)
            } else {
                stay(state)
            }
        }
        Event::Spin(delta) => spin(state, delta),
        // The rings close: nothing else can be picked while it runs.
        Event::Progress(fraction) => stay(State {
            holding: None,
            on: None,
            ring: None,
            kid: None,
            dropped: false,
            progress: Some(fraction),
            ..state
        }),
        Event::Children {
            session: of,
            item_ref,
            items,
        } => {
            if of == session {
                load(state, &item_ref, items)
            } else {
                stay(state)
            }
        }
        Event::Expire => {
            if expires(&state) {
                close(state)
            } else {
                stay(state)
            }
        }
    }
}
