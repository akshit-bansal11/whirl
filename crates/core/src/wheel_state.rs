//! Pure wheel behaviour: `step(state, event)` returns the next state and what to do.
//! It matches `src/wheel/wheel-state.ts` and the pure parts of `src/wheel/wheel.tsx`.

use crate::config::SLOTS;
use crate::geometry::{self, ChildArc, Hit, LABEL_MAX, child_arc};
use crate::view::{ItemRef, Mode, Note, ViewItem, WheelModel, is_converter};

const MATCHES: usize = SLOTS;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub model: Option<WheelModel>,
    pub set: usize,
    pub on: Option<usize>,
    pub ring: Option<usize>,
    pub kid: Option<usize>,
    /// The child of the open ring whose options have taken the ring's place. The ring then
    /// holds that child, which stays where it was, and its options after it.
    pub sub: Option<usize>,
    /// The page mark under the pointer.
    pub mark: Option<usize>,
    pub query: String,
    pub holding: Option<ItemRef>,
    /// The note was closed and the sets behind it are showing.
    pub dismissed: bool,
    /// 0..1 while a conversion runs.
    pub progress: Option<f32>,
    /// How much of a download is there, shown while it runs.
    pub amount: String,
    /// Files were dropped and the wheel waits for the pick.
    pub dropped: bool,
    /// The wheel took a drag for itself: letting go of the Quick shortcut never closes it.
    pub taken: bool,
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
    /// The pointer rested on a child that has options.
    DwellChild(usize),
    /// The pointer rested on a page mark.
    Turn(usize),
    Press(Hit),
    Release,
    /// Quick mode: the shortcut is no longer held.
    LetGo,
    /// One level back: the right mouse button.
    Back,
    Drop(Hit),
    /// The wheel ended the drag itself: nothing is picked by that.
    Took,
    Key {
        key: Key,
        repeat: bool,
    },
    Keyup(Key),
    Spin(f32),
    Progress(f32),
    Amount(String),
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
    item.off.is_none() && (item.lazy || item.children.is_some())
}

/// What the open ring of the slot `ring` holds, and where. With `sub`, that is the child and
/// its options, from the place the child had, so that nothing moves from under the pointer.
pub fn fan_of<'a>(
    items: &[Option<&'a ViewItem>],
    ring: usize,
    sub: Option<usize>,
) -> Option<(Vec<&'a ViewItem>, ChildArc)> {
    let children = items.get(ring).copied().flatten()?.children.as_ref()?;
    if children.is_empty() {
        return None;
    }
    let mut arc = child_arc(ring, items.len(), children.len());
    let held = match sub {
        None => children.iter().collect(),
        Some(child) => {
            let anchor = children.get(child)?;
            arc.start += child as f64 * arc.width;
            std::iter::once(anchor)
                .chain(anchor.children.iter().flatten())
                .collect()
        }
    };
    Some((held, arc))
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
    if let Some(reason) = &item.off {
        return format!("{}, unavailable, {reason}", item.label);
    }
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

/// A note with nothing behind it closes by itself.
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
                        sub: None,
                    },
                })
            })
            .collect();
    }
    let needle = state.query.to_lowercase();
    let mut found = Vec::new();
    let mut add = |item, set: &String, slot, child, sub| {
        let item: &ViewItem = item;
        if found.len() < MATCHES && item.label.to_lowercase().contains(&needle) {
            let item_ref = ItemRef {
                set: set.clone(),
                slot,
                child,
                sub,
            };
            found.push(Some(Shown { item, item_ref }));
        }
    };
    for set in &model.sets {
        for (slot, item) in (0u8..).zip(&set.slots) {
            let Some(item) = item.as_ref().filter(|item| !item.lazy) else {
                continue;
            };
            match item.children.as_ref().filter(|_| item.off.is_none()) {
                None => add(item, &set.id, slot, None, None),
                Some(children) => {
                    for (child, item) in (0u8..).zip(children) {
                        match item.children.as_ref().filter(|_| item.off.is_none()) {
                            None => add(item, &set.id, slot, Some(child), None),
                            Some(options) => {
                                for (sub, item) in (0u8..).zip(options) {
                                    add(item, &set.id, slot, Some(child), Some(sub));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    found
}

/// The sectors of the open ring, in the order they are drawn.
pub fn ring_items(state: &State) -> Vec<Shown<'_>> {
    let items = shown(state);
    let Some(parent) = state.ring.and_then(|ring| at(&items, ring)) else {
        return Vec::new();
    };
    let plain: Vec<_> = items.iter().map(|s| s.as_ref().map(|s| s.item)).collect();
    let Some((held, _)) = state.ring.and_then(|ring| fan_of(&plain, ring, state.sub)) else {
        return Vec::new();
    };
    let child = state.sub.and_then(|c| u8::try_from(c).ok());
    (0u8..)
        .zip(held)
        .map(|(i, item)| {
            let mut item_ref = parent.item_ref.clone();
            if child.is_none() {
                item_ref.child = Some(i);
            } else {
                item_ref.child = child;
                item_ref.sub = i.checked_sub(1);
            }
            Shown { item, item_ref }
        })
        .collect()
}

fn at<'a, 'b>(items: &'b [Option<Shown<'a>>], index: usize) -> Option<&'b Shown<'a>> {
    items.get(index)?.as_ref()
}

/// The highlighted item: the ring child if one is, else the slot.
pub fn current(state: &State) -> Option<Shown<'_>> {
    if let (Some(kid), Some(_)) = (state.kid, state.ring) {
        return ring_items(state).into_iter().nth(kid);
    }
    at(&shown(state), state.on?).cloned()
}

fn target(state: &State, hit: Hit) -> Option<Shown<'_>> {
    match hit {
        Hit::Slot(index) => at(&shown(state), index).cloned(),
        Hit::Child(index) => ring_items(state).into_iter().nth(index),
        _ => None,
    }
}

/// Whether the wheel shows the converter's pages, when there is more than one.
fn paged(model: &WheelModel) -> bool {
    model.sets.len() > 1 && model.sets.iter().all(|s| is_converter(&s.id))
}

/// How many page marks are on screen.
pub fn marks(state: &State) -> usize {
    let Some(model) = state.model.as_ref() else {
        return 0;
    };
    let shown = model.sets.len() > 1
        && state.query.is_empty()
        && state.progress.is_none()
        && !model.waiting
        && model.loading.is_none()
        && note_of(state).is_none();
    if shown { model.sets.len() } else { 0 }
}

/// What is under the point, in wheel units.
pub fn hit_at(state: &State, x: f32, y: f32) -> Hit {
    if let Some(page) = geometry::page_at(marks(state), x, y) {
        return Hit::Page(page);
    }
    let items: Vec<_> = shown(state)
        .iter()
        .map(|s| s.as_ref().map(|s| s.item))
        .collect();
    let fan = state
        .ring
        .and_then(|ring| fan_of(&items, ring, state.sub))
        .map(|(held, arc)| (arc, held.len()));
    geometry::hit_fan(x, y, items.len(), fan)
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
        return plain(&model.title, "Working", &state.amount);
    }
    if let Some(text) = &model.loading {
        let (middle, low) = wrap(text);
        return plain(&model.title, &middle, &low);
    }
    if model.waiting {
        // No words while the wheel is still trying to take the drag by itself.
        return if model.title.is_empty() || state.taken {
            plain("", "", "")
        } else {
            plain("", "Waiting", "for a file")
        };
    }
    let set = model.sets.get(state.set);
    let picked = current(state).map(|s| s.item);
    if let Some(item) = picked
        && let Some(reason) = &item.off
    {
        let (middle, low) = wrap(reason);
        return plain(&item.label, &middle, &low);
    }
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
    if query.is_empty() && set.is_some_and(|s| s.slots.is_empty()) {
        let hint = if model.sets.len() > 1 {
            ""
        } else {
            "Add in settings"
        };
        return plain(top, "Empty wheel", hint);
    }
    let open = state.ring.and_then(|ring| at(&items, ring)).map(|s| s.item);
    let empty = open.is_some_and(|o| o.lazy && o.children.as_ref().is_some_and(|c| c.is_empty()));
    let count = format!("{} of {}", state.set + 1, model.sets.len());
    let idle = if !query.is_empty() {
        found
    } else if paged(model) {
        &count
    } else {
        "Whirl"
    };
    let middle = if empty {
        "No windows"
    } else {
        picked.map_or(idle, |p| &p.label)
    };
    let hint = if picked.is_some_and(|p| p.hold) {
        "hold"
    } else {
        ""
    };
    let detail = picked
        .and_then(|p| p.detail.clone())
        .filter(|d| !d.is_empty());
    Hub {
        top: top.to_owned(),
        middle: middle.to_owned(),
        low: detail
            .as_deref()
            .map_or_else(|| hint.to_owned(), |d| clip(d, 15)),
        detail,
    }
}

/// `text` over the middle line and the low one, broken between words.
fn wrap(text: &str) -> (String, String) {
    let mut first = String::new();
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.peek() {
        let space = usize::from(!first.is_empty());
        if label_width(&first) + space + label_width(word) > 11 {
            break;
        }
        if space == 1 {
            first.push(' ');
        }
        first.push_str(word);
        words.next();
    }
    let rest = words.collect::<Vec<_>>().join(" ");
    if first.is_empty() {
        return (clip(&rest, 11), String::new());
    }
    (first, clip(&rest, 15))
}

/// The whole of the middle line, for [`geometry::hub_name`] to place.
pub fn hub_middle(state: &State) -> String {
    hub(state).middle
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
    if let Some(text) = state.model.as_ref().and_then(|m| m.loading.as_ref()) {
        return Some(text.clone());
    }
    if let Some(item) = current(state).map(|s| s.item).filter(|i| i.off.is_some()) {
        return Some(item_name(item));
    }
    let Hub { middle, detail, .. } = hub(state);
    // The middle counts the converter's pages; a screen reader hears the name as well.
    let page = state
        .model
        .as_ref()
        .filter(|m| paged(m) && state.query.is_empty() && current(state).is_none())
        .and_then(|m| m.sets.get(state.set));
    Some(match (page, detail) {
        (Some(page), _) => format!("{}, {middle}", page.name),
        (None, Some(detail)) => format!("{middle}, {detail}"),
        (None, None) => middle,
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

/// No ring, and so no options of one.
fn drop_ring(state: &mut State) {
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
fn back(mut state: State) -> (State, Intent) {
    state.on = None;
    state.kid = state.sub.take();
    stay(state)
}

/// Puts the options of the ring's child `index` in the ring's place.
fn open_sub(state: &mut State, index: usize, kid: Option<usize>) {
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

/// What a click on an item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    /// No item, one that cannot be used, or the child whose options are showing.
    Nothing,
    /// Opens a further ring.
    Opens,
    /// Runs the item.
    Picks(ItemRef),
    /// Runs the item once it has been held.
    Holds(ItemRef),
}

/// What a click on `hit` would do to the item there. It changes nothing.
pub fn click_on(state: &State, hit: Hit) -> Click {
    let anchor = state.sub.is_some() && hit == Hit::Child(0);
    match target(state, hit) {
        Some(under) if !anchor && under.item.off.is_none() => {
            if opens(under.item) {
                Click::Opens
            } else if under.item.hold {
                Click::Holds(under.item_ref)
            } else {
                Click::Picks(under.item_ref)
            }
        }
        _ => Click::Nothing,
    }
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

fn turn(mut state: State, page: usize) -> State {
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
fn let_go(mut state: State) -> (State, Intent) {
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
fn drop_on(mut state: State, hit: Hit) -> (State, Intent) {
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

fn hover(mut state: State, hit: Hit) -> (State, Intent) {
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
    if let (Some(kid), Some(_)) = (state.kid, state.ring)
        && kid >= ring_items(&state).len()
    {
        state.kid = None;
    }
    stay(state)
}

pub fn step(mut state: State, event: Event) -> (State, Intent) {
    let event = match event {
        Event::Model(model) => {
            let set = usize::from(model.active_set);
            // Entries that fill a loading wheel do not undo the drop that waits for them.
            let dropped = state.dropped
                && state
                    .model
                    .as_ref()
                    .is_some_and(|m| m.loading.is_some() && m.session == model.session);
            let taken = state.taken
                && state
                    .model
                    .as_ref()
                    .is_some_and(|m| m.session == model.session);
            return stay(State {
                model: Some(model),
                set,
                dropped,
                taken,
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
                drop_ring(&mut state);
                state.ring = ring;
            }
            stay(state)
        }
        Event::DwellChild(index) => {
            if state.holding.is_none()
                && state.progress.is_none()
                && state.sub.is_none()
                && ring_items(&state).get(index).is_some_and(|s| opens(s.item))
            {
                open_sub(&mut state, index, Some(0));
            }
            stay(state)
        }
        Event::Back => {
            if state.holding.is_none() && state.sub.is_some() {
                back(state)
            } else {
                stay(state)
            }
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
        Event::Took => stay(State {
            taken: true,
            ..state
        }),
        Event::Key { key, repeat } => press_key(state, key, repeat),
        Event::Keyup(key) => {
            if key == Key::Enter && state.holding.is_some() {
                cancel(state)
            } else {
                stay(state)
            }
        }
        Event::Spin(delta) => spin(state, delta),
        Event::Amount(amount) => stay(State { amount, ..state }),
        // The rings close: nothing else can be picked while it runs.
        Event::Progress(fraction) => stay(State {
            holding: None,
            on: None,
            ring: None,
            sub: None,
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
