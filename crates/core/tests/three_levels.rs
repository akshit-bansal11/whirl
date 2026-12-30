//! The third level of the wheel, entries that cannot be used, and a wheel that is loading. The
//! menu here is a test menu: nothing in the program offers it.

use whirl_core::convert::Menu;
use whirl_core::geometry::{self, Hit};
use whirl_core::view::{ItemRef, Mode, Session, SessionAction, WheelModel, convert_session};
use whirl_core::wheel_state::{
    Click, Event, Intent, Key, State, announcement, click_on, hit_at, hub_text, ring_items, step,
};

// Slot 0: three factors, each with models but the last, which is too large. Slot 1: a plain
// format. Slot 2: an entry that cannot be used.
const MENU: &str = r#"{"pages":[{"title":"Formats","items":[
    {"id":"up","label":"Upscale","icon":"Image","choose":true,"options":[
        {"id":"2x","label":"2x","options":[{"id":"2x:a","label":"Photo"}]},
        {"id":"4x","label":"4x","note":"8000 x 6000 px","options":[
            {"id":"4x:a","label":"Photo"},
            {"id":"4x:b","label":"Anime"},
            {"id":"4x:c","label":"Sharp","off":"Needs 8 GB"}]},
        {"id":"8x","label":"8x","off":"Too large for this PC",
         "options":[{"id":"8x:a","label":"Photo"}]}]},
    {"id":"png","label":"PNG","icon":"Image"},
    {"id":"crop","label":"Crop","icon":"Image","off":"One file only",
     "options":[{"id":"square","label":"Square"}]}]}]}"#;

fn session() -> Session {
    let menu: Menu = serde_json::from_str(MENU).expect("menu");
    convert_session(&menu, "a.png".to_owned(), 1, Mode::Hotkey)
}

fn run(mut state: State, events: impl IntoIterator<Item = Event>) -> (State, Intent) {
    let mut intent = Intent::None;
    for event in events {
        (state, intent) = step(state, event);
    }
    (state, intent)
}

fn open() -> State {
    run(State::default(), [Event::Model(session().model)]).0
}

fn key(key: Key) -> Event {
    Event::Key { key, repeat: false }
}

fn labels(state: &State) -> Vec<String> {
    ring_items(state)
        .iter()
        .map(|s| s.item.label.clone())
        .collect()
}

fn at(slot: u8, child: u8, sub: Option<u8>) -> ItemRef {
    ItemRef {
        set: "convert".to_owned(),
        slot,
        child: Some(child),
        sub,
    }
}

/// A point in the middle of the ring's band that hits the child `index`.
fn point(state: &State, index: usize) -> (f32, f32) {
    (0..3600)
        .map(|tenth| geometry::pt(215.0, f64::from(tenth) / 10.0))
        .map(|(x, y)| (x as f32, y as f32))
        .filter(|&(x, y)| hit_at(state, x, y) == Hit::Child(index))
        .nth(100)
        .expect("a place")
}

/// The ring of the first slot, opened by pointing.
fn ringed() -> State {
    run(open(), [Event::Hover(Hit::Slot(0)), Event::Dwell(0)]).0
}

/// The options of "4x", opened by pointing.
fn third() -> State {
    run(
        ringed(),
        [Event::Hover(Hit::Child(1)), Event::DwellChild(1)],
    )
    .0
}

#[test]
fn resting_on_a_child_puts_its_options_after_it() {
    let before = ringed();
    assert_eq!(labels(&before), ["2x", "4x", "8x"]);
    let (x, y) = point(&before, 1);
    let state = third();
    assert_eq!(labels(&state), ["4x", "Photo", "Anime", "Sharp"]);
    assert_eq!(
        (state.ring, state.sub, state.kid),
        (Some(0), Some(1), Some(0))
    );
    // The child stays where it was, so nothing moves from under the pointer.
    assert_eq!(hit_at(&state, x, y), Hit::Child(0));
    let (state, intent) = run(state, [Event::Press(Hit::Child(0))]);
    assert_eq!((state.sub, intent), (Some(1), Intent::None));

    let (x, y) = point(&state, 2);
    let under = hit_at(&state, x, y);
    let (_, intent) = run(state, [Event::Hover(under), Event::Press(under)]);
    assert_eq!(intent, Intent::Activate(at(0, 1, Some(1))));
    assert!(matches!(
        session().actions.get(&at(0, 1, Some(1))),
        Some(SessionAction::Convert(op)) if op.option.as_deref() == Some("4x:b")
    ));
}

#[test]
fn moving_inward_and_the_right_button_go_one_level_back() {
    for inward in [Hit::Hub, Hit::Slot(0)] {
        let (state, _) = run(third(), [Event::Hover(inward)]);
        assert_eq!((state.ring, state.sub), (Some(0), None), "{inward:?}");
    }
    let (state, _) = run(third(), [Event::Back]);
    assert_eq!((state.ring, state.sub, state.kid), (Some(0), None, Some(1)));
    // The right button does nothing to an ordinary ring.
    assert_eq!(run(state.clone(), [Event::Back]).0, state);
    let (state, _) = run(third(), [Event::Press(Hit::Hub)]);
    assert_eq!((state.ring, state.sub), (Some(0), None));
    let (state, intent) = run(state, [Event::Press(Hit::Hub)]);
    assert_eq!((state.ring, intent), (None, Intent::None));
}

#[test]
fn the_keys_walk_three_levels() {
    let (state, _) = run(open(), [key(Key::Right), key(Key::Up), key(Key::Right)]);
    assert_eq!((state.ring, state.sub, state.kid), (Some(0), None, Some(1)));
    let (state, _) = run(state, [key(Key::Up)]);
    assert_eq!((state.sub, state.kid), (Some(1), Some(1)));
    // Round the options and the child they belong to.
    let (state, _) = run(state, [key(Key::Left), key(Key::Left)]);
    assert_eq!(state.kid, Some(3));
    let (_, intent) = run(state.clone(), [key(Key::Right), key(Key::Enter)]);
    assert_eq!(intent, Intent::None, "the child itself runs nothing");
    let (back, _) = run(state, [key(Key::Down)]);
    assert_eq!((back.sub, back.kid), (None, Some(1)));
    assert_eq!(run(back, [key(Key::Down)]).0.ring, None);
    // A number picks an option, not the child in front of them.
    let (_, intent) = run(ringed(), [key(Key::Char('2')), key(Key::Char('1'))]);
    assert_eq!(intent, Intent::Activate(at(0, 1, Some(0))));
}

#[test]
fn what_cannot_be_used_says_why_and_does_nothing() {
    // An option: reached by keys, read out, never run, and the wheel stays.
    let (state, _) = run(third(), [Event::Hover(Hit::Child(3))]);
    assert_eq!(
        announcement(&state).as_deref(),
        Some("Sharp, unavailable, Needs 8 GB")
    );
    assert_eq!(hub_text(&state), ["Sharp", "Needs 8 GB", ""]);
    for event in [
        Event::Press(Hit::Child(3)),
        Event::Drop(Hit::Child(3)),
        key(Key::Enter),
        key(Key::Up),
        key(Key::Char('3')),
    ] {
        let (after, intent) = run(state.clone(), [event.clone()]);
        assert_eq!((intent, after.sub), (Intent::None, Some(1)), "{event:?}");
    }
    // A child: its options cannot be reached.
    let (state, intent) = run(
        ringed(),
        [
            Event::Hover(Hit::Child(2)),
            Event::DwellChild(2),
            Event::Press(Hit::Child(2)),
        ],
    );
    assert_eq!((state.sub, intent), (None, Intent::None));
    assert_eq!(hub_text(&state), ["8x", "Too large", "for this PC"]);
    // An entry of the page.
    let (state, intent) = run(
        open(),
        [
            Event::Hover(Hit::Slot(2)),
            Event::Dwell(2),
            Event::Press(Hit::Slot(2)),
        ],
    );
    assert_eq!((state.ring, intent), (None, Intent::None));
    assert_eq!(hub_text(&state), ["Crop", "One file", "only"]);
    let actions = session().actions;
    assert!(!actions.keys().any(|at| at.slot == 2));
    assert!(!actions.contains_key(&at(0, 1, Some(2))));
}

#[test]
fn an_option_may_carry_a_note() {
    let (state, _) = run(ringed(), [Event::Hover(Hit::Child(1))]);
    assert_eq!(hub_text(&state), ["a.png", "4x", "8000 x 6000 px"]);
}

#[test]
fn a_drop_on_a_child_with_options_waits_in_them() {
    let (state, intent) = run(ringed(), [Event::Drop(Hit::Child(1))]);
    assert_eq!(
        (state.sub, state.dropped, intent),
        (Some(1), true, Intent::None)
    );
    let (_, intent) = run(state, [Event::Press(Hit::Child(1))]);
    assert_eq!(intent, Intent::Activate(at(0, 1, Some(0))));
}

#[test]
fn typing_finds_the_options() {
    let (_, intent) = run(
        open(),
        "anime"
            .chars()
            .map(|c| key(Key::Char(c)))
            .chain([key(Key::Enter)]),
    );
    assert_eq!(intent, Intent::Activate(at(0, 1, Some(1))));
}

#[test]
fn a_loading_wheel_waits_is_filled_and_can_be_cancelled() {
    let loading = WheelModel {
        loading: Some("Asking the site...".to_owned()),
        sets: Vec::new(),
        ..session().model
    };
    let state = run(State::default(), [Event::Model(loading)]).0;
    assert_eq!(hub_text(&state), ["a.png", "Asking the", "site..."]);
    assert_eq!(announcement(&state).as_deref(), Some("Asking the site..."));
    for cancel in [
        key(Key::Escape),
        Event::Press(Hit::Hub),
        Event::Press(Hit::Outside),
    ] {
        assert_eq!(run(state.clone(), [cancel]).1, Intent::Close);
    }
    let (state, intent) = run(state, [Event::Drop(Hit::Hub)]);
    assert_eq!((state.dropped, intent), (true, Intent::None));
    let (state, _) = run(state, [Event::Model(session().model)]);
    assert!(state.dropped, "the drop still waits for its pick");
    assert_eq!(hub_text(&state)[1], "Whirl");
}

#[test]
fn a_click_is_told_apart_without_changing_anything() {
    let state = third();
    assert_eq!(
        click_on(&state, Hit::Child(1)),
        Click::Picks(at(0, 1, Some(0)))
    );
    // The child that is open, what cannot be used, and no item at all.
    for hit in [Hit::Child(0), Hit::Child(3), Hit::Outside, Hit::Slot(5)] {
        assert_eq!(click_on(&state, hit), Click::Nothing, "{hit:?}");
    }
    assert_eq!(click_on(&ringed(), Hit::Child(1)), Click::Opens);
    assert_eq!(click_on(&open(), Hit::Slot(0)), Click::Opens);
    assert_eq!(state, third());
}
