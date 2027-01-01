//! The cases of `src/wheel/wheel-state.test.ts` and `src/wheel/wheel.test.tsx`, under the same
//! names, and a random walk over the state machine.

use whirl_core::defaults::defaults;
use whirl_core::geometry::Hit;
use whirl_core::view::{
    Context, ItemRef, Mode, Note, ViewItem, ViewSet, WheelModel, config_session,
};
use whirl_core::wheel_state::{
    Event, Intent, Key, State, announcement, clip, current, hit_at, hub_text, item_name,
    label_width, opens, shown, step,
};

fn item(label: &str) -> ViewItem {
    ViewItem {
        label: label.to_owned(),
        icon: "Circle".to_owned(),
        hold: false,
        lazy: false,
        children: None,
        default_child: None,
        direct: false,
        detail: None,
        off: None,
    }
}

fn held(label: &str) -> ViewItem {
    ViewItem {
        hold: true,
        ..item(label)
    }
}

fn parent(label: &str, children: Vec<ViewItem>) -> ViewItem {
    ViewItem {
        children: Some(children),
        ..item(label)
    }
}

fn set(id: &str, name: &str, mut slots: Vec<Option<ViewItem>>) -> ViewSet {
    slots.resize(8, None);
    ViewSet {
        id: id.to_owned(),
        name: name.to_owned(),
        slots,
    }
}

fn with_sets(sets: Vec<ViewSet>) -> WheelModel {
    WheelModel {
        session: 1,
        mode: Mode::Hotkey,
        title: "Everything".to_owned(),
        waiting: false,
        sets,
        active_set: 0,
        note: None,
        loading: None,
    }
}

// Slots: 0 ring, 1 leaf, 2 empty, 3 hold, 4 ring with a default child.
fn model() -> WheelModel {
    let apps = parent("Apps", vec![item("Notepad"), item("Calc"), held("Off")]);
    let format = ViewItem {
        default_child: Some(1),
        direct: false,
        ..parent("Format", vec![item("JPG"), item("PNG")])
    };
    let first = vec![
        Some(apps),
        Some(item("Snip")),
        None,
        Some(held("Restart")),
        Some(format),
    ];
    with_sets(vec![
        set("a", "Everything", first),
        set("b", "More", vec![Some(item("Next"))]),
    ])
}

fn start(model: WheelModel) -> State {
    step(State::default(), Event::Model(model)).0
}

fn open() -> State {
    start(model())
}

fn run(state: State, events: impl IntoIterator<Item = Event>) -> (State, Intent) {
    events
        .into_iter()
        .fold((state, Intent::None), |(state, _), event| {
            step(state, event)
        })
}

fn key(key: Key) -> Event {
    Event::Key { key, repeat: false }
}

fn keys<const N: usize>(names: [Key; N]) -> [Event; N] {
    names.map(key)
}

fn typed(c: char) -> Event {
    key(Key::Char(c))
}

fn at(set: &str, slot: u8, child: Option<u8>) -> ItemRef {
    ItemRef {
        set: set.to_owned(),
        slot,
        child,
        sub: None,
    }
}

fn activate(set: &str, slot: u8, child: Option<u8>) -> Intent {
    Intent::Activate(at(set, slot, child))
}

/// `on`, `ring` and `kid`.
fn marks(state: &State) -> (Option<usize>, Option<usize>, Option<usize>) {
    (state.on, state.ring, state.kid)
}

fn refs(state: &State) -> Vec<Option<ItemRef>> {
    shown(state)
        .into_iter()
        .map(|s| s.map(|s| s.item_ref))
        .collect()
}

#[test]
fn refs_name_the_owning_set_and_the_index_in_it() {
    assert_eq!(refs(&open())[1], Some(at("a", 1, None)));
    let (_, intent) = run(open(), keys([Key::PageDown, Key::Enter]));
    assert_eq!(intent, activate("b", 0, None));
}

#[test]
fn one_escape_closes_the_wheel_from_every_state() {
    let (ringed, _) = run(open(), [typed('1')]);
    assert!(ringed.ring.is_some());
    let (searching, _) = run(open(), [typed('s')]);
    let (working, _) = run(open(), [Event::Progress(0.5)]);
    let (waiting, _) = drop_on(open(), Hit::Slot(0));
    let mut held = open();
    held.holding = Some(at("a", 1, None));
    for state in [
        open(),
        ringed,
        searching,
        working,
        waiting,
        held,
        note(model().sets),
        note(Vec::new()),
    ] {
        let (after, intent) = run(state, [key(Key::Escape)]);
        assert_eq!(intent, Intent::Close);
        assert_eq!(after.holding, None);
    }
}

#[test]
fn enter_highlights_the_first_item_and_picks_it_and_ignores_repeats() {
    let (state, _) = run(open(), [key(Key::Enter)]);
    assert_eq!(marks(&state), (Some(0), Some(0), Some(0)));
    let repeat = Event::Key {
        key: Key::Enter,
        repeat: true,
    };
    assert_eq!(run(open(), [repeat]).0, open());
}

#[test]
fn keyboard_pick_opens_a_ring_holds_a_hold_item_else_activates() {
    let (state, _) = run(open(), keys([Key::Right, Key::Enter]));
    assert_eq!((state.ring, state.kid), (Some(0), Some(0)));
    let (_, intent) = run(open(), keys([Key::Right, Key::Right, Key::Enter]));
    assert_eq!(intent, activate("a", 1, None));
    let third = keys([Key::Right, Key::Right, Key::Right, Key::Enter]);
    assert_eq!(run(open(), third).1, Intent::Hold(at("a", 3, None)));
}

#[test]
fn left_and_right_cycle_children_else_filled_slots() {
    let (state, _) = run(open(), keys([Key::Enter, Key::Left]));
    assert_eq!(state.kid, Some(2));
    let (state, _) = run(open(), keys([Key::Right, Key::Right, Key::Right]));
    assert_eq!((state.on, state.ring), (Some(3), None));
}

#[test]
fn up_opens_a_ring_and_down_closes_it() {
    let (state, _) = run(open(), keys([Key::Right, Key::Up]));
    assert_eq!((state.ring, state.kid), (Some(0), Some(0)));
    let (state, _) = run(state, [key(Key::Down)]);
    assert_eq!((state.ring, state.on), (None, Some(0)));
}

#[test]
fn digits_pick_a_child_or_a_slot_and_only_highlight_a_hold_item() {
    assert_eq!(run(open(), [typed('2')]).1, activate("a", 1, None));
    let child = run(open(), [typed('1'), typed('2')]).1;
    assert_eq!(child, activate("a", 0, Some(1)));
    let (state, intent) = run(open(), [typed('4')]);
    assert_eq!((state.on, intent), (Some(3), Intent::None));
    assert_eq!(run(open(), [typed('1'), typed('3')]).1, Intent::None);
}

#[test]
fn paging_and_the_mouse_wheel_spin_sets_and_reset_the_highlight() {
    let (state, _) = run(open(), [typed('1'), key(Key::PageDown)]);
    assert_eq!((state.set, marks(&state)), (1, (None, None, None)));
    assert_eq!(run(open(), [Event::Spin(-100.0)]).0.set, 1);
    assert_eq!(run(open(), [typed('s'), Event::Spin(100.0)]).0.set, 0);
}

#[test]
fn typing_builds_a_query_and_backspace_shortens_it() {
    let events = [typed('n'), typed('o'), key(Key::Backspace)];
    assert_eq!(run(open(), events).0.query, "n");
    assert_eq!(run(open(), [typed('n'), typed('1')]).0.query, "n1");
}

#[test]
fn a_query_shows_matching_leaves_from_all_sets_with_their_own_refs() {
    let (state, _) = run(open(), [typed('N')]);
    let expected = [
        at("a", 0, Some(0)),
        at("a", 1, None),
        at("a", 4, Some(1)),
        at("b", 0, None),
    ];
    assert_eq!(refs(&state), expected.map(Some));
}

#[test]
fn a_press_holds_and_release_or_leaving_cancels() {
    let (state, intent) = run(open(), [Event::Press(Hit::Slot(3))]);
    assert_eq!(intent, Intent::Hold(at("a", 3, None)));
    let release = run(state.clone(), [Event::Release]);
    assert_eq!(release.1, Intent::CancelHold);
    let left = run(state.clone(), [Event::Hover(Hit::Slot(1))]);
    assert_eq!(left.1, Intent::CancelHold);
    let (state, _) = run(state, [Event::Hover(Hit::Slot(3))]);
    assert_eq!(state.holding, Some(at("a", 3, None)));
}

#[test]
fn a_press_on_the_hub_closes_the_ring_else_the_wheel() {
    let (ringed, _) = run(open(), [Event::Press(Hit::Slot(0))]);
    assert_eq!(run(ringed, [Event::Press(Hit::Hub)]).0.ring, None);
    assert_eq!(run(open(), [Event::Press(Hit::Hub)]).1, Intent::Close);
}

#[test]
fn a_press_outside_closes_and_on_nothing_does_nothing() {
    assert_eq!(run(open(), [Event::Press(Hit::Outside)]).1, Intent::Close);
    assert_eq!(run(open(), [Event::Press(Hit::None)]).0, open());
}

#[test]
fn a_press_on_a_ring_parent_opens_its_ring() {
    let (state, _) = run(open(), [Event::Press(Hit::Slot(0))]);
    assert_eq!((state.ring, state.kid), (Some(0), None));
}

#[test]
fn releasing_enter_cancels_a_hold() {
    let events = keys([Key::Right, Key::Right, Key::Right, Key::Enter]);
    let (state, _) = run(open(), events);
    let released = run(state, [Event::Keyup(Key::Enter)]);
    assert_eq!(released.1, Intent::CancelHold);
}

#[test]
fn dwell_switches_the_ring() {
    let (state, _) = run(open(), [Event::Dwell(0)]);
    assert_eq!(state.ring, Some(0));
    assert_eq!(run(state, [Event::Dwell(1)]).0.ring, None);
}

#[test]
fn a_note_or_a_waiting_wheel_has_no_items() {
    let note = note(model().sets);
    assert!(shown(&note).is_empty());
    assert!(current(&note).is_none());
    let waiting = State {
        model: Some(WheelModel {
            waiting: true,
            ..model()
        }),
        ..open()
    };
    assert!(shown(&waiting).is_empty());
}

#[test]
fn closed_resets() {
    assert_eq!(run(open(), [Event::Closed]).0, State::default());
}

// Lazy ring.

fn lazy_model() -> WheelModel {
    let windows = ViewItem {
        lazy: true,
        ..item("Windows")
    };
    with_sets(vec![ViewSet {
        id: "a".to_owned(),
        name: "Everything".to_owned(),
        slots: vec![Some(windows)],
    }])
}

fn load(items: Vec<ViewItem>, session: u32) -> Event {
    Event::Children {
        session,
        item_ref: at("a", 0, None),
        items,
    }
}

#[test]
fn opens_by_key_digit_press_or_dwell() {
    let lazy = start(lazy_model());
    for event in [typed('1'), Event::Press(Hit::Slot(0)), Event::Dwell(0)] {
        assert_eq!(run(lazy.clone(), [event]).0.ring, Some(0));
    }
    let (state, _) = run(lazy, keys([Key::Right, Key::Up]));
    assert_eq!((state.ring, state.kid), (Some(0), Some(0)));
}

#[test]
fn enter_does_nothing_while_loading_then_picks_a_loaded_child() {
    let (state, intent) = run(start(lazy_model()), [typed('1'), key(Key::Enter)]);
    assert_eq!(intent, Intent::None);
    let (_, intent) = run(state, [load(vec![item("Notes")], 1), key(Key::Enter)]);
    assert_eq!(intent, activate("a", 0, Some(0)));
}

#[test]
fn an_empty_list_highlights_no_child_and_another_session_is_ignored() {
    let (state, _) = run(start(lazy_model()), [typed('1'), load(Vec::new(), 1)]);
    assert_eq!((state.ring, state.kid), (Some(0), None));
    let other = load(vec![item("Notes")], 2);
    let (state, _) = run(start(lazy_model()), [typed('1'), other]);
    assert_eq!(state.model, Some(lazy_model()));
}

// File drop.

fn drop_on(state: State, hit: Hit) -> (State, Intent) {
    step(state, Event::Drop(hit))
}

#[test]
fn activates_a_leaf_or_the_default_child() {
    assert_eq!(drop_on(open(), Hit::Slot(1)).1, activate("a", 1, None));
    assert_eq!(drop_on(open(), Hit::Slot(4)).1, activate("a", 4, Some(1)));
}

#[test]
fn opens_a_ring_with_no_default_child_and_waits() {
    let (waiting, intent) = drop_on(open(), Hit::Slot(0));
    assert_eq!(intent, Intent::None);
    assert_eq!((waiting.ring, waiting.dropped), (Some(0), true));
    let escaped = step(waiting.clone(), key(Key::Escape));
    assert_eq!(escaped.1, Intent::Close);
    let press = step(waiting.clone(), Event::Press(Hit::Child(0)));
    assert_eq!(press.1, activate("a", 0, Some(0)));
    let outside = step(waiting.clone(), Event::Press(Hit::Outside));
    assert_eq!(outside.1, Intent::Close);
    assert_eq!(drop_on(waiting, Hit::Child(1)).1, activate("a", 0, Some(1)));
}

#[test]
fn closes_on_the_hub_outside_nothing_an_empty_slot_or_a_hold_item() {
    for hit in [
        Hit::Hub,
        Hit::Outside,
        Hit::None,
        Hit::Slot(2),
        Hit::Slot(3),
    ] {
        assert_eq!(drop_on(open(), hit).1, Intent::Close, "{hit:?}");
    }
}

#[test]
fn closes_on_a_child_hit_that_is_not_a_ring_item_and_while_the_files_are_unknown() {
    assert_eq!(drop_on(open(), Hit::Child(0)).1, Intent::Close);
    let unknown = WheelModel {
        waiting: true,
        sets: Vec::new(),
        ..model()
    };
    assert_eq!(drop_on(start(unknown), Hit::Slot(0)).1, Intent::Close);
}

// Corrections.

fn note(sets: Vec<ViewSet>) -> State {
    let note = Some(Note {
        text: "No".to_owned(),
    });
    start(WheelModel {
        sets,
        note,
        ..model()
    })
}

#[test]
fn a_press_on_an_ordinary_item_activates_it() {
    let (_, intent) = run(open(), [Event::Press(Hit::Slot(1))]);
    assert_eq!(intent, activate("a", 1, None));
}

#[test]
fn drag_movement_highlights_slots_and_opens_rings() {
    let dragging = start(WheelModel {
        mode: Mode::Drag,
        ..model()
    });
    let (over, _) = run(dragging, [Event::Hover(Hit::Slot(0)), Event::Dwell(0)]);
    assert_eq!((over.on, over.ring), (Some(0), Some(0)));
    let (left, _) = run(over, [Event::Hover(Hit::None)]);
    assert_eq!((left.on, left.kid), (None, None));
}

#[test]
fn a_new_model_or_a_close_never_carries_a_hold_over() {
    let (holding, _) = run(open(), [Event::Press(Hit::Slot(3))]);
    assert_eq!(run(holding.clone(), [Event::Model(model())]).0, open());
    assert_eq!(run(holding, [Event::Closed]).0, State::default());
}

#[test]
fn a_note_over_sets_is_dismissed_by_the_hub() {
    let (after, intent) = run(note(model().sets), [Event::Press(Hit::Hub)]);
    assert_eq!(intent, Intent::None);
    assert_eq!(shown(&after).len(), 8);
}

#[test]
fn a_note_with_no_sets_is_closed_by_escape_or_the_hub() {
    let escaped = run(note(Vec::new()), [key(Key::Escape)]);
    assert_eq!(escaped.1, Intent::Close);
    let pressed = run(note(Vec::new()), [Event::Press(Hit::Hub)]);
    assert_eq!(pressed.1, Intent::Close);
}

#[test]
fn only_a_note_with_no_sets_expires() {
    let expired = run(note(Vec::new()), [Event::Expire]);
    assert_eq!(expired.1, Intent::Close);
    let kept = run(note(model().sets), [Event::Expire]);
    assert_eq!(kept.1, Intent::None);
}

#[test]
fn while_working_the_hub_cancels_the_conversion_until_the_next_model() {
    let (working, _) = run(open(), [Event::Progress(0.0)]);
    let hub = run(working.clone(), [Event::Press(Hit::Hub)]);
    assert_eq!(hub.1, Intent::CancelConvert);
    let slot = run(working.clone(), [Event::Press(Hit::Slot(1))]);
    assert_eq!(slot.1, Intent::None);
    let (next, _) = run(working, [Event::Model(model())]);
    assert_eq!(next.progress, None);
}

// What a screen reader gets, from wheel.test.tsx.

fn full() -> State {
    let mut slots = vec![Some(parent("Apps", vec![item("Notepad")]))];
    slots.extend("BCDEFGH".chars().map(|c| Some(item(&c.to_string()))));
    start(with_sets(vec![set("everyday", "Everyday", slots)]))
}

#[test]
fn a_full_set_is_one_menu_of_eight_items_and_only_ring_parents_have_a_popup() {
    let state = full();
    let popups: Vec<bool> = shown(&state)
        .iter()
        .flatten()
        .map(|s| opens(s.item))
        .collect();
    assert_eq!(
        popups,
        [true, false, false, false, false, false, false, false]
    );
}

#[test]
fn arrows_move_the_active_item_and_the_live_region_follows() {
    let name = |state: &State| current(state).map(|s| item_name(s.item));
    let (first, _) = run(full(), [key(Key::Right)]);
    assert_eq!(name(&first), announcement(&first));
    let (second, _) = run(first.clone(), [key(Key::Right)]);
    assert_ne!(second.on, first.on);
    assert_eq!(name(&second), announcement(&second));
}

#[test]
fn an_empty_slot_has_no_role() {
    let slots = vec![Some(item("Apps")), None, Some(item("Run")), None];
    let state = start(with_sets(vec![ViewSet {
        id: "everyday".to_owned(),
        name: "Everyday".to_owned(),
        slots,
    }]));
    let filled: Vec<bool> = shown(&state).iter().map(Option::is_some).collect();
    assert_eq!(filled, [true, false, true, false]);
}

// The random walk.

/// Xorshift, so a failure repeats.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize].clone()
    }
}

fn random_event(random: &mut Random, state: &State) -> Event {
    let x = random.below(520) as f32;
    let y = random.below(520) as f32;
    let hit = hit_at(state, x, y);
    let key = random.pick(&[
        Key::Escape,
        Key::Enter,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::PageUp,
        Key::PageDown,
        Key::Backspace,
        Key::Char(' '),
        Key::Char('1'),
        Key::Char('4'),
        Key::Char('8'),
        Key::Char('n'),
        Key::Char('é'),
    ]);
    match random.below(16) {
        0 => {
            let mut lazy = model();
            lazy.sets[0].slots[5] = lazy_model().sets[0].slots[0].clone();
            let noted = WheelModel {
                note: Some(Note {
                    text: "No".to_owned(),
                }),
                ..model()
            };
            let waiting = WheelModel {
                waiting: true,
                sets: Vec::new(),
                ..model()
            };
            match random.below(20) {
                0 => Event::Closed,
                1 => Event::Model(noted),
                2 => Event::Model(waiting),
                3 => Event::Progress(0.5),
                4..12 => Event::Model(lazy),
                _ => Event::Model(model()),
            }
        }
        1 | 2 => Event::Hover(hit),
        3 | 4 => Event::Press(hit),
        5 => Event::Drop(hit),
        6 => Event::Dwell(random.below(9) as usize),
        7 => Event::Release,
        8 => Event::Keyup(key),
        9 => Event::Spin(random.pick(&[-1.0, 0.0, 1.0])),
        10 => Event::Expire,
        11 => Event::Children {
            session: 1,
            item_ref: at("a", 5, None),
            items: random.pick(&[
                Vec::new(),
                vec![item("Notes")],
                vec![item("Notes"), held("Gone")],
            ]),
        },
        _ => Event::Key {
            key,
            repeat: random.below(8) == 0,
        },
    }
}

fn item_at<'a>(state: &'a State, item_ref: &ItemRef) -> Option<&'a ViewItem> {
    let sets = &state.model.as_ref()?.sets;
    let set = sets.iter().find(|set| set.id == item_ref.set)?;
    let item = set.slots.get(usize::from(item_ref.slot))?.as_ref()?;
    let Some(child) = item_ref.child else {
        return Some(item);
    };
    let child = item.children.as_ref()?.get(usize::from(child))?;
    match item_ref.sub {
        Some(sub) => child.children.as_ref()?.get(usize::from(sub)),
        None => Some(child),
    }
}

#[test]
fn random_events_keep_the_state_sound() {
    let mut random = Random(0x5eed);
    let mut state = open();
    let mut activated = 0;
    for turn in 0..20_000 {
        let event = random_event(&mut random, &state);
        let (next, intent) = step(state, event);
        state = next;
        let items = shown(&state);
        assert!(state.on.is_none_or(|on| on < items.len()), "on, {turn}");
        assert!(
            state.ring.is_none_or(|ring| ring < items.len()),
            "ring, {turn}"
        );
        if let Some(kid) = state.kid {
            let ring = state.ring.expect("a child needs a ring");
            let children = items[ring].as_ref().and_then(|s| s.item.children.as_ref());
            // A ring still loading highlights its first child ahead of time.
            assert!(children.map_or(kid == 0, |c| kid < c.len()), "kid, {turn}");
        }
        if let Intent::Activate(item_ref) = intent {
            let item = item_at(&state, &item_ref).expect("a real item");
            assert!(!item.hold, "activated a hold item, {turn}");
            activated += 1;
        }
        // Draws every text too: none of it may panic.
        let _ = (
            announcement(&state),
            whirl_core::wheel_state::hub_text(&state),
        );
    }
    assert!(
        activated > 100,
        "the walk hardly picks anything: {activated}"
    );
}

#[test]
fn an_emoji_is_typed_and_erased_whole() {
    let (state, _) = run(open(), [typed('🎉'), typed('a'), key(Key::Backspace)]);
    assert_eq!(state.query, "🎉");
    assert_eq!(run(state, [key(Key::Backspace)]).0.query, "");
}

#[test]
fn a_shorter_lazy_list_highlights_nothing_past_its_end() {
    let three = vec![item("a"), item("b"), item("c")];
    let events = [typed('1'), load(three, 1), key(Key::Right), key(Key::Right)];
    let (state, _) = run(start(lazy_model()), events);
    assert_eq!(state.kid, Some(2));
    let (state, _) = run(state, [load(vec![item("a")], 1)]);
    assert_eq!(state.kid, None);
    assert_eq!(run(state, [key(Key::Enter)]).1, Intent::None);
}

#[test]
fn clip_keeps_characters_whole_and_wide_ones_count_twice() {
    assert_eq!(clip("abcdefghi🎉jk", 11), "abcdefghi…");
    assert_eq!(clip("🎉🎉🎉", 6), "🎉🎉🎉");
    assert_eq!(clip("日本語のとても長いラベル", 10), "日本語の…");
    assert_eq!(label_width("a日🎉"), 5);
}

#[test]
fn a_held_key_never_picks_or_opens() {
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let (open, _) = step(State::default(), Event::Model(model));
    let held = |state: State, key| step(state, Event::Key { key, repeat: true });
    for key in [Key::Char('1'), Key::Char('5'), Key::Enter] {
        assert_eq!(held(open.clone(), key), (open.clone(), Intent::None));
    }
    let (on, _) = step(
        open,
        Event::Key {
            key: Key::Right,
            repeat: false,
        },
    );
    assert_eq!(held(on.clone(), Key::Up), (on, Intent::None));
}

fn pages() -> State {
    let mut model = open().model.expect("model");
    for (set, id) in model.sets.iter_mut().zip(["convert", "tools"]) {
        set.id = id.to_owned();
    }
    model.sets.truncate(2);
    model.mode = Mode::Drag;
    start(model)
}

#[test]
fn a_drop_in_the_middle_keeps_the_converter_wheel_on_its_page_and_picks_nothing() {
    let dragging = pages();
    assert_eq!(hub_text(&dragging)[1..], ["1 of 2", ""]);
    for hit in [Hit::Hub, Hit::None, Hit::Slot(99)] {
        let (state, intent) = drop_on(pages(), hit);
        assert_eq!((state.set, state.dropped, intent), (0, true, Intent::None));
        assert_eq!(hub_text(&state)[1..], ["1 of 2", ""]);
    }
    assert_eq!(drop_on(pages(), Hit::Outside).1, Intent::Close);
}

#[test]
fn a_converter_wheel_shows_page_dots_and_turns_by_wheel_and_page_keys() {
    let mut model = pages().model.expect("model");
    model.mode = Mode::Hotkey;
    let clicked = start(model);
    let (dropped, _) = drop_on(pages(), Hit::Hub);
    for state in [&clicked, &dropped] {
        assert_eq!(whirl_core::wheel_state::marks(state), 2);
        for (i, (x, y)) in whirl_core::geometry::page_marks(2).enumerate() {
            assert_eq!(hit_at(state, x as f32, y as f32), Hit::Page(i));
        }
        assert_eq!(hub_text(state)[1..], ["1 of 2", ""]);
    }
    assert_eq!(hub_text(&open())[2], "");
    for event in [
        Event::Spin(1.0),
        Event::Spin(-1.0),
        Event::Key {
            key: Key::PageDown,
            repeat: false,
        },
        Event::Key {
            key: Key::PageUp,
            repeat: false,
        },
    ] {
        for state in [&clicked, &dropped] {
            let (turned, intent) = step(state.clone(), event.clone());
            assert_eq!((turned.set, intent), (1, Intent::None));
            assert_eq!(hub_text(&turned)[1], "2 of 2");
        }
    }
}

#[test]
fn a_page_mark_turns_by_click_rest_release_and_drop() {
    let (x, y) = whirl_core::geometry::page_marks(2).nth(1).expect("mark");
    for state in [open(), pages()] {
        assert_eq!(hit_at(&state, x as f32, y as f32), Hit::Page(1));
        for event in [Event::Press(Hit::Page(1)), Event::Turn(1)] {
            let (turned, intent) = step(state.clone(), event);
            assert_eq!((turned.set, intent), (1, Intent::None));
        }
    }
    // A turn clears an open ring and any highlight or hold. A press does nothing during a hold.
    let (mut ringed, _) = run(open(), [Event::Hover(Hit::Slot(0)), Event::Dwell(0)]);
    ringed.on = None;
    ringed.kid = None;
    ringed.sub = Some(0);
    ringed.holding = Some(at("a", 3, None));
    let (turned, intent) = step(ringed, Event::Turn(1));
    assert_eq!(
        (
            turned.set,
            turned.on,
            turned.ring,
            turned.sub,
            turned.kid,
            turned.holding,
            intent
        ),
        (1, None, None, None, None, None, Intent::None)
    );
    // Quick-mode release on a dot turns and keeps the wheel open.
    let (hovered, _) = step(open(), Event::Hover(Hit::Page(1)));
    assert_eq!(hovered.mark, Some(1));
    let (released, intent) = step(hovered, Event::LetGo);
    assert_eq!((released.set, intent), (1, Intent::None));
    // Drop on a dot turns and waits for a pick.
    let (dropped, intent) = drop_on(pages(), Hit::Page(1));
    assert_eq!(
        (dropped.set, dropped.dropped, intent),
        (1, true, Intent::None)
    );
}

#[test]
fn no_page_marks_with_one_set_or_while_typing() {
    let mut one = model();
    one.sets.truncate(1);
    assert_eq!(whirl_core::wheel_state::marks(&start(one)), 0);
    let (typing, _) = run(open(), [typed('s')]);
    assert_eq!(whirl_core::wheel_state::marks(&typing), 0);
    let (hovered, _) = step(open(), Event::Hover(Hit::Slot(1)));
    assert_eq!(whirl_core::wheel_state::marks(&hovered), 2);
    let (working, _) = step(open(), Event::Progress(0.5));
    assert_eq!(whirl_core::wheel_state::marks(&working), 0);
    assert_eq!(whirl_core::wheel_state::marks(&note(model().sets)), 0);
    // After hovering a dot and then typing or spinning, quick-mode release no longer turns.
    let (typed_after, _) = run(open(), [Event::Hover(Hit::Page(1)), typed('z')]);
    assert_eq!(typed_after.mark, None);
    assert_eq!(step(typed_after, Event::LetGo).1, Intent::LetGo);
    let (spun, _) = run(open(), [Event::Hover(Hit::Page(1)), Event::Spin(1.0)]);
    assert_eq!(spun.mark, None);
}

// Quick mode: the shortcut is let go.

fn let_go(state: State, before: impl IntoIterator<Item = Event>) -> Intent {
    let (state, _) = run(state, before);
    step(state, Event::LetGo).1
}

#[test]
fn letting_go_picks_the_item_pointed_at_or_chosen_by_keys() {
    let hover = [Event::Hover(Hit::Slot(1))];
    assert_eq!(let_go(open(), hover), activate("a", 1, None));
    assert_eq!(
        let_go(open(), keys([Key::Right, Key::Right])),
        activate("a", 1, None)
    );
    // A child of an open ring, by key.
    assert_eq!(let_go(open(), [key(Key::Enter)]), activate("a", 0, Some(0)));
    let child = [
        Event::Hover(Hit::Slot(0)),
        Event::Dwell(0),
        Event::Hover(Hit::Child(1)),
    ];
    assert_eq!(let_go(open(), child), activate("a", 0, Some(1)));
}

#[test]
fn letting_go_of_nothing_a_submenu_or_a_hold_item_only_closes() {
    for before in [
        // A quick tap: nothing moved.
        vec![],
        vec![Event::Hover(Hit::Hub)],
        vec![Event::Hover(Hit::Outside)],
        vec![Event::Hover(Hit::Slot(1)), Event::Hover(Hit::Outside)],
        vec![Event::Hover(Hit::Slot(2))],
        // A submenu, and one whose ring has opened.
        vec![Event::Hover(Hit::Slot(0))],
        vec![Event::Hover(Hit::Slot(4)), Event::Dwell(4)],
        // An item that must be held, pointed at, typed and being held.
        vec![Event::Hover(Hit::Slot(3))],
        vec![typed('4')],
        vec![Event::Press(Hit::Slot(3))],
    ] {
        assert_eq!(let_go(open(), before.clone()), Intent::LetGo, "{before:?}");
    }
}

#[test]
fn a_click_picks_at_once_and_letting_go_after_a_close_does_nothing() {
    let (state, intent) = run(open(), [Event::Press(Hit::Slot(1))]);
    assert_eq!(intent, activate("a", 1, None));
    // The wheel is then closed by the program that ran it.
    assert_eq!(let_go(state, [Event::Closed]), Intent::None);
}

#[test]
fn letting_go_leaves_a_drag_wheel_before_and_after_the_drop() {
    let drag = || {
        start(WheelModel {
            mode: Mode::Drag,
            ..model()
        })
    };
    let over = [Event::Hover(Hit::Slot(1))];
    assert_eq!(let_go(drag(), over), Intent::None);
    // Also between the opening and the drag coming over it.
    let waiting = start(WheelModel {
        mode: Mode::Drag,
        waiting: true,
        sets: Vec::new(),
        ..model()
    });
    assert_eq!(let_go(waiting, []), Intent::None);
    let dropped = [Event::Drop(Hit::Slot(0))];
    assert_eq!(let_go(drag(), dropped), Intent::None);
}

#[test]
fn letting_go_leaves_a_run_and_a_note() {
    assert_eq!(let_go(open(), [Event::Progress(0.5)]), Intent::None);
    assert_eq!(let_go(note(model().sets), []), Intent::None);
}

#[test]
fn letting_go_after_a_drop_in_the_middle_keeps_the_wheel_to_scroll_and_pick() {
    let (state, _) = drop_on(pages(), Hit::Hub);
    let (state, intent) = step(state, Event::LetGo);
    assert_eq!(intent, Intent::None);
    let (state, _) = run(state, [Event::Spin(1.0)]);
    assert_eq!(state.set, 1);
    assert_eq!(run(state, [key(Key::Enter)]).1, activate("tools", 0, None));
}

#[test]
fn letting_go_picks_on_the_third_level_and_not_on_the_child_that_is_open() {
    let format = parent("MP4", vec![item("Small"), item("Big")]);
    let model = with_sets(vec![set(
        "convert",
        "Convert",
        vec![Some(parent("Video", vec![format]))],
    )]);
    let open = [Event::Press(Hit::Slot(0)), Event::Press(Hit::Child(0))];
    let (deep, _) = run(start(model), open);
    assert!(deep.sub.is_some());
    let (_, intent) = run(deep.clone(), [Event::Hover(Hit::Child(1)), Event::LetGo]);
    assert!(
        matches!(&intent, Intent::Activate(r) if r.child == Some(0) && r.sub == Some(0)),
        "{intent:?}"
    );
    let anchor = [Event::Hover(Hit::Child(0))];
    assert_eq!(let_go(deep, anchor), Intent::LetGo);
}

#[test]
fn letting_go_leaves_a_wheel_that_is_loading() {
    let loading = WheelModel {
        loading: Some("Asking".to_owned()),
        ..model()
    };
    assert_eq!(let_go(start(loading), []), Intent::None);
}
