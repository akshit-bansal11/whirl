//! Pure wheel behaviour: `step(state, event)` returns the next state and what to do.
//! It matches `src/wheel/wheel-state.ts` and the pure parts of `src/wheel/wheel.tsx`.

use crate::config::SLOTS;
use crate::geometry::{self, ChildArc, Hit, LABEL_MAX, child_arc};
use crate::view::{ItemRef, Mode, Note, ViewItem, WheelModel, is_converter};

mod transitions;
use transitions::{
    back, cancel, close, drop_on, drop_ring, hover, let_go, load, open_sub, press, press_key, spin,
    stay, turn,
};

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
