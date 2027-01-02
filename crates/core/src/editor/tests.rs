use super::*;
use crate::picture_icon::{What, set_icon};

fn open(target: &str) -> Action {
    Action::Open {
        target: target.to_owned(),
    }
}

fn child(id: &str) -> Child {
    Child {
        id: id.to_owned(),
        label: id.to_owned(),
        icon: "Circle".to_owned(),
        action: Some(open(id)),
        items: Vec::new(),
    }
}

fn a_slot(id: &str, body: Body) -> Slot {
    Slot {
        id: id.to_owned(),
        label: id.to_owned(),
        icon: "Circle".to_owned(),
        body,
    }
}

fn ring_slot() -> Slot {
    a_slot("ring-slot", Body::Ring(vec![child("a"), child("b")]))
}

fn plain_slot() -> Slot {
    a_slot("plain-slot", Body::Action(open("plain")))
}

fn set(id: &str, slots: Vec<Slot>) -> SetDef {
    SetDef {
        id: id.to_owned(),
        name: id.to_owned(),
        slots,
    }
}

fn config() -> Config {
    Config {
        pick: Default::default(),
        convert: Default::default(),
        site_icons: true,
        font: String::new(),
        font_size: 100,
        wheel_size: 100,
        icon_size: 100,
        icon_weight: Default::default(),
        version: 1,
        hotkey: "Ctrl+Space".to_owned(),
        sets: vec![
            set("set-a", vec![ring_slot(), plain_slot()]),
            set("set-b", Vec::new()),
        ],
        text: set("text-set", vec![ring_slot()]),
        apps: vec![AppWheel {
            exe: "editor.exe".to_owned(),
            set: set("app-set", vec![ring_slot()]),
        }],
    }
}

fn after(change: impl FnOnce(&mut Config)) -> Config {
    let mut c = config();
    change(&mut c);
    c
}

fn slots<'a>(c: &'a Config, id: &str) -> &'a [Slot] {
    &find_wheel(c, id).expect("wheel").slots
}

fn ring(c: &Config) -> Vec<&str> {
    match &slot(c, "set-a", 0).expect("slot").body {
        Body::Ring(children) => children.iter().map(|child| child.id.as_str()).collect(),
        _ => panic!("not a ring"),
    }
}

#[test]
fn starts_with_the_config_as_the_draft_and_no_history() {
    let editor = Editor::new(config());
    assert_eq!(editor.draft(), &config());
    assert!(!editor.can_undo());
}

#[test]
fn undo_restores_the_exact_earlier_config_after_every_change() {
    let changes: [fn(&mut Config); 10] = [
        |c| move_slot(c, "set-a", 0, 1),
        |c| set_slot(c, "set-a", 1, Some(ring_slot())),
        |c| set_slot(c, "set-a", 0, None),
        |c| add_child(c, "set-a", 0),
        |c| remove_child(c, "set-a", 0, 0),
        |c| move_child(c, "set-a", 0, 0, 1),
        |c| {
            add_set(c);
        },
        |c| remove_set(c, "set-b"),
        |c| {
            add_app_wheel(c, "NEW.EXE");
        },
        |c| remove_app_wheel(c, "app-set"),
    ];
    for change in changes {
        let mut editor = Editor::new(config());
        assert!(editor.apply(None, change));
        assert_ne!(editor.draft(), &config());
        assert!(editor.undo());
        assert_eq!(editor.draft(), &config());
    }
}

#[test]
fn a_change_that_does_nothing_makes_no_history() {
    let mut editor = Editor::new(config());
    assert!(!editor.apply(None, |_| {}));
    assert!(!editor.can_undo());
}

fn hotkey(value: &str) -> impl FnOnce(&mut Config) {
    let value = value.to_owned();
    move |c| c.hotkey = value
}

#[test]
fn changes_in_a_row_with_the_same_tag_are_one_step() {
    let mut editor = Editor::new(config());
    editor.apply(Some("typing"), hotkey("A"));
    editor.apply(Some("typing"), hotkey("B"));
    assert!(editor.undo());
    assert_eq!(editor.draft(), &config());
    assert!(!editor.can_undo());
}

#[test]
fn undo_clears_the_tag_and_leaves_empty_history_alone() {
    let mut editor = Editor::new(config());
    assert!(!editor.undo());
    editor.apply(Some("typing"), hotkey("A"));
    editor.undo();
    editor.apply(Some("typing"), hotkey("B"));
    assert!(editor.can_undo());
}

#[test]
fn keeps_only_the_most_recent_50_snapshots() {
    let mut editor = Editor::new(config());
    for index in 0..51 {
        editor.apply(None, hotkey(&format!("key-{index}")));
    }
    let mut steps = 0;
    while editor.undo() {
        steps += 1;
    }
    assert_eq!(steps, 50);
    assert_eq!(editor.draft().hotkey, "key-0");
}

#[test]
fn swaps_slots_and_ignores_invalid_or_unchanged_moves() {
    let moved = after(|c| move_slot(c, "set-a", 0, 1));
    assert_eq!(slots(&moved, "set-a")[0], plain_slot());
    assert_eq!(slots(&moved, "set-a")[1], ring_slot());
    assert_eq!(after(|c| move_slot(c, "set-a", 0, 0)), config());
    assert_eq!(after(|c| move_slot(c, "missing", 0, 1)), config());
    assert_eq!(after(|c| move_slot(c, "set-a", 0, 9)), config());
}

#[test]
fn sets_or_clears_only_a_valid_slot() {
    let changed = after(|c| set_slot(c, "set-a", 1, Some(ring_slot())));
    assert_eq!(slots(&changed, "set-a")[1], ring_slot());
    let removed = after(|c| set_slot(c, "set-a", 0, None));
    assert_eq!(slots(&removed, "set-a"), [plain_slot()]);
    assert_eq!(
        after(|c| set_slot(c, "set-a", 0, Some(ring_slot()))),
        config()
    );
    assert_eq!(after(|c| set_slot(c, "set-a", 20, None)), config());
}

#[test]
fn targets_text_and_app_sets_by_their_ids() {
    let text = after(|c| set_slot(c, "text-set", 0, None));
    assert_eq!(text.text.slots, []);
    let app = after(|c| set_slot(c, "app-set", 0, None));
    assert_eq!(app.apps[0].set.slots, []);
}

#[test]
fn adds_a_default_ring_item_up_to_ten() {
    let added = after(|c| add_child(c, "set-a", 0));
    let Some(Body::Ring(children)) = slot(&added, "set-a", 0).map(|s| &s.body) else {
        panic!("not a ring");
    };
    assert_eq!(children.len(), 3);
    assert_eq!(children[2].label, "Item");
    assert_eq!(children[2].icon, "lib:circle");
    assert_eq!(children[2].action, Some(open("")));

    let mut full = config();
    for _ in 0..8 {
        add_child(&mut full, "set-a", 0);
    }
    let before = full.clone();
    add_child(&mut full, "set-a", 0);
    assert_eq!(full, before);
}

#[test]
fn keeps_the_last_item_and_swaps_valid_ones() {
    assert_eq!(
        ring(&after(|c| move_child(c, "set-a", 0, 0, 1))),
        ["b", "a"]
    );
    let mut one = config();
    remove_child(&mut one, "set-a", 0, 1);
    let before = one.clone();
    remove_child(&mut one, "set-a", 0, 0);
    assert_eq!(one, before);
    assert_eq!(after(|c| move_child(c, "set-a", 0, 0, 20)), config());
}

#[test]
fn adds_empty_sets_and_stops_at_eight() {
    let mut c = config();
    let id = add_set(&mut c).expect("added");
    assert_eq!(c.sets.len(), 3);
    assert_eq!(c.sets[2].id, id);
    assert_eq!(c.sets[2].name, "New set");
    assert!(c.sets[2].slots.is_empty());
    while add_set(&mut c).is_some() {}
    assert_eq!(c.sets.len(), 8);
}

#[test]
fn does_not_remove_the_last_set() {
    let mut c = config();
    remove_set(&mut c, "set-b");
    let before = c.clone();
    remove_set(&mut c, "set-a");
    assert_eq!(c, before);
    assert_eq!(after(|c| remove_set(c, "missing")), config());
}

#[test]
fn adds_lowercase_program_wheels_once_and_caps_them_at_32() {
    let added = after(|c| {
        add_app_wheel(c, "NEW.EXE");
    });
    assert_eq!(added.apps[1].exe, "new.exe");
    assert_eq!(new_app_exe(&config(), "EDITOR.EXE"), None);
    #[cfg(windows)]
    assert_eq!(new_app_exe(&config(), "not-an-exe"), None);
    #[cfg(windows)]
    assert_eq!(new_app_exe(&config(), ".exe"), None);
    assert_eq!(new_app_exe(&config(), "  "), None);
    let mut full = config();
    full.apps = vec![full.apps[0].clone(); 32];
    assert_eq!(add_app_wheel(&mut full, "new.exe"), None);
}

#[test]
fn removes_app_wheels_by_their_set_id() {
    assert!(after(|c| remove_app_wheel(c, "app-set")).apps.is_empty());
    assert_eq!(after(|c| remove_app_wheel(c, "missing")), config());
}

#[test]
fn creates_unique_ids_the_config_accepts() {
    let (first, second) = (new_id(), new_id());
    assert_ne!(first, second);
    assert!(first.starts_with("s-") && first.len() <= 32);
    assert!(
        first
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    );
}

#[test]
fn shows_shortcuts_as_printed_on_the_keys() {
    for (stored, shown) in [
        ("Alt+KeyQ", "Alt+Q"),
        ("Ctrl+Digit1", "Ctrl+1"),
        ("Alt+Space", "Alt+Space"),
        ("Ctrl+Shift+F2", "Ctrl+Shift+F2"),
    ] {
        // A Mac prints Option on its Alt key.
        let shown = if cfg!(target_os = "macos") {
            shown.replace("Alt", "Option")
        } else {
            shown.to_owned()
        };
        assert_eq!(shortcut_label(stored), shown);
    }
    #[cfg(windows)]
    assert_eq!(shortcut_label("Super+Backquote"), "Win+`");
}

#[test]
fn splits_icon_names_into_plain_words() {
    assert_eq!(icon_label("lib:sticky-note"), "Sticky note");
    assert_eq!(icon_label("LayoutGrid"), "Apps");
    assert_eq!(icon_label("Nothing"), "Nothing");
}

#[test]
fn changing_the_slot_type_keeps_the_face_and_the_action() {
    let ring = after(|c| set_slot_type(c, "set-a", 1, SlotType::Ring));
    let Some(Slot {
        id,
        body: Body::Ring(children),
        ..
    }) = slot(&ring, "set-a", 1)
    else {
        panic!("not a ring");
    };
    assert_eq!(id, "plain-slot");
    assert_eq!(children[0].action, Some(open("plain")));
    let new = after(|c| set_slot_type(c, "set-a", 2, SlotType::Action));
    assert_eq!(
        slot(&new, "set-a", 2).map(|s| s.label.as_str()),
        Some("New")
    );
    let cleared = after(|c| set_slot_type(c, "set-a", 1, SlotType::Empty));
    assert_eq!(slot(&cleared, "set-a", 1), None);
}

#[test]
fn combo_steps_offer_no_nested_kinds_and_stay_within_two_and_eight() {
    assert_eq!(kind_options(Kind::Open, true).len(), 7);
    assert_eq!(kind_options(Kind::Text, true).len(), 10);
    let mut action = default_action(Kind::Combo);
    remove_step(&mut action, 0);
    assert_eq!(action, default_action(Kind::Combo));
    for _ in 0..10 {
        add_step(&mut action);
    }
    assert!(matches!(&action, Action::Combo { steps } if steps.len() == 8));
}

#[test]
fn names_keys_by_their_place() {
    for (scan, extended, name) in [
        (0x10, false, "KeyQ"),
        (0x2c, false, "KeyZ"),
        (0x02, false, "Digit1"),
        (0x0b, false, "Digit0"),
        (0x3c, false, "F2"),
        (0x58, false, "F12"),
        (0x39, false, "Space"),
        (0x48, true, "ArrowUp"),
        (0x48, false, "Numpad8"),
        (0x29, false, "Backquote"),
    ] {
        assert_eq!(key_code(scan, extended).as_deref(), Some(name));
    }
    assert_eq!(key_code(0x1d, false), None);
    assert_eq!(key_code(0x38, true), None);
}

/// The labels of "set-a", slot by slot, a submenu with its items in brackets.
fn shape(c: &Config) -> Vec<String> {
    find_wheel(c, "set-a")
        .expect("set")
        .slots
        .iter()
        .map(|slot| match slot {
            Slot {
                label,
                body: Body::Ring(children),
                ..
            } => {
                let names: Vec<&str> = children.iter().map(|c| c.label.as_str()).collect();
                format!("{label}[{}]", names.join(" "))
            }
            slot => slot.label.clone(),
        })
        .collect()
}

/// A wheel with `x`, `y` and a submenu `r` of `a` and `b`.
fn arranged() -> Config {
    let mut c = crate::defaults::defaults();
    c.sets[0].id = "set-a".to_owned();
    c.sets[0].slots = vec![
        a_slot("x", Body::Action(open("x"))),
        a_slot("y", Body::Action(open("y"))),
        a_slot("r", Body::Ring(vec![child("a"), child("b")])),
    ];
    c
}

fn new_item() -> Slot {
    fresh("n", "Circle", open("n"))
}

#[test]
fn a_new_item_is_put_where_it_is_meant_and_the_others_move_along() {
    let mut c = arranged();
    let before = Dest::Before;
    assert_eq!(
        insert(&mut c, "set-a", before(Spot::Slot(1)), new_item()),
        Ok(Spot::Slot(1))
    );
    assert_eq!(shape(&c), ["x", "n", "y", "r[a b]"]);
    assert_eq!(
        insert(&mut c, "set-a", before(Spot::Slot(99)), new_item()),
        Ok(Spot::Slot(4))
    );
    assert_eq!(
        insert(&mut c, "set-a", Dest::Into(Spot::Slot(3)), new_item()),
        Ok(Spot::Child(3, 2))
    );
    assert!(crate::validate::validate(&c).is_ok());
}

/// Adds at the end of a list until it is refused.
fn fill(c: &mut Config, end: Dest) -> (usize, Refused) {
    let mut added = 0;
    loop {
        match insert(c, "set-a", end, new_item()) {
            Ok(_) => added += 1,
            Err(refused) => return (added, refused),
        }
    }
}

#[test]
fn every_level_has_its_limit_and_says_which_is_full() {
    let mut c = arranged();
    let mut level = c.clone();
    let end = Dest::Before(Spot::Slot(99));
    assert_eq!(fill(&mut level, end), (7, Refused::WheelFull));
    assert_eq!(Refused::WheelFull.text(), "A wheel holds up to 10 items.");
    assert_eq!(
        duplicate(&mut level, "set-a", Spot::Slot(0)),
        Err(Refused::WheelFull)
    );
    let into = Dest::Into(Spot::Slot(2));
    assert_eq!(fill(&mut c, into), (8, Refused::RingFull));
    assert_eq!(Refused::RingFull.text(), "A submenu holds up to 10 items.");
    into_submenu(&mut c, "set-a", Spot::Child(2, 0)).expect("third level");
    assert_eq!(
        fill(&mut c, Dest::Into(Spot::Child(2, 0))),
        (4, Refused::SubFull)
    );
    assert_eq!(
        Refused::SubFull.text(),
        "The third level holds up to 5 items."
    );
    assert_eq!(
        into_submenu(&mut c, "set-a", Spot::Sub(2, 0, 0)),
        Err(Refused::Nested)
    );
    assert!(crate::validate::validate(&c).is_ok());
}

#[test]
fn moving_reorders_and_goes_between_the_levels() {
    let mut c = arranged();
    let mut go = |from, to| {
        let done = move_item(&mut c, "set-a", from, to);
        assert!(crate::validate::validate(&c).is_ok());
        (done, shape(&c))
    };
    let before = Dest::Before;
    // Between two others, to the end, and onto where it is.
    let (done, now) = go(Spot::Slot(0), before(Spot::Slot(2)));
    assert_eq!((done, now[1].as_str()), (Ok(Spot::Slot(1)), "x"));
    let (done, now) = go(Spot::Slot(1), before(Spot::Slot(3)));
    assert_eq!((done, now[2].as_str()), (Ok(Spot::Slot(2)), "x"));
    let (done, _) = go(Spot::Slot(2), before(Spot::Slot(3)));
    assert_eq!(done, Ok(Spot::Slot(2)));
    // Onto the submenu: inside, and the gap closes.
    let (done, now) = go(Spot::Slot(0), Dest::Into(Spot::Slot(1)));
    assert_eq!(done, Ok(Spot::Child(0, 2)));
    assert_eq!(now, ["r[a b y]", "x"]);
    // And out again, between two on the wheel.
    let (done, now) = go(Spot::Child(0, 2), before(Spot::Slot(1)));
    assert_eq!(done, Ok(Spot::Slot(1)));
    assert_eq!(now, ["r[a b]", "y", "x"]);
    // The submenu goes with its last item, and the place follows.
    go(Spot::Child(0, 0), before(Spot::Slot(3))).0.expect("out");
    let (done, now) = go(Spot::Child(0, 0), before(Spot::Slot(4)));
    assert_eq!(done, Ok(Spot::Slot(3)));
    assert_eq!(now, ["y", "x", "a", "b"]);
}

#[test]
fn a_submenu_moves_a_level_down_only_if_it_fits() {
    let mut c = arranged();
    insert(&mut c, "set-a", Dest::Before(Spot::Slot(3)), new_item()).expect("room");
    into_submenu(&mut c, "set-a", Spot::Slot(3)).expect("second submenu");
    // A submenu into a submenu: its items are the third level.
    assert_eq!(
        move_item(&mut c, "set-a", Spot::Slot(3), Dest::Into(Spot::Slot(2))),
        Ok(Spot::Child(2, 2))
    );
    assert_eq!(
        entry(&c, "set-a", Spot::Child(2, 2)).and_then(|e| e.count),
        Some(1)
    );
    // Not into itself, and no deeper.
    assert_eq!(
        move_item(
            &mut c,
            "set-a",
            Spot::Slot(2),
            Dest::Into(Spot::Child(2, 2))
        ),
        Err(Refused::Nested)
    );
    insert(&mut c, "set-a", Dest::Before(Spot::Slot(0)), new_item()).expect("room");
    assert_eq!(
        move_item(&mut c, "set-a", Spot::Slot(3), Dest::Into(Spot::Slot(3))),
        Err(Refused::Nested)
    );
    assert!(crate::validate::validate(&c).is_ok());
}

#[test]
fn removing_chooses_the_neighbour_and_duplicating_keeps_ids_apart() {
    let mut c = arranged();
    assert_eq!(remove(&mut c, "set-a", Spot::Slot(1)), Ok(Spot::Slot(1)));
    assert_eq!(
        remove(&mut c, "set-a", Spot::Child(1, 1)),
        Ok(Spot::Child(1, 0))
    );
    assert_eq!(
        duplicate(&mut c, "set-a", Spot::Child(1, 0)),
        Ok(Spot::Child(1, 1))
    );
    remove(&mut c, "set-a", Spot::Child(1, 0)).expect("one");
    // The last item of a submenu takes the submenu with it.
    assert_eq!(
        remove(&mut c, "set-a", Spot::Child(1, 0)),
        Ok(Spot::Slot(0))
    );
    // The last item of the wheel.
    assert_eq!(remove(&mut c, "set-a", Spot::Slot(0)), Ok(Spot::Slot(0)));
    assert!(shape(&c).is_empty());
    assert_eq!(remove(&mut c, "set-a", Spot::Slot(0)), Err(Refused::Gone));
    assert!(crate::validate::validate(&c).is_ok());
}

#[test]
fn a_submenu_made_a_single_item_keeps_the_first_action() {
    let mut c = arranged();
    into_item(&mut c, "set-a", Spot::Slot(2)).expect("single");
    assert_eq!(
        entry(&c, "set-a", Spot::Slot(2)).and_then(|e| e.action.cloned()),
        Some(open("a"))
    );
}

#[test]
fn each_arrangement_is_one_step_to_undo() {
    let mut editor = Editor::new(arranged());
    let before = editor.draft().clone();
    assert!(editor.apply(None, |c| {
        let _ = move_item(c, "set-a", Spot::Slot(0), Dest::Before(Spot::Slot(2)));
    }));
    assert!(editor.undo());
    assert_eq!(editor.draft(), &before);
    assert!(!editor.undo());
}

#[test]
fn an_icon_that_arrives_later_is_part_of_the_step_that_added_the_item() {
    let mut editor = Editor::new(arranged());
    let before = editor.draft().clone();
    let item = fresh("n", "Circle", open("n"));
    let what = What::of(&open("n")).expect("what");
    editor.apply(None, |c| {
        let _ = insert(c, "set-a", Dest::Before(Spot::Slot(3)), item);
    });
    editor.apply(None, |c| rename_wheel(c, "set-a", "later"));
    assert!(editor.amend(|c| {
        set_icon(c, &what, "Circle", "auto:1");
    }));
    assert!(editor.undo());
    assert_eq!(
        slot(editor.draft(), "set-a", 3).map(|s| s.icon.as_str()),
        Some("auto:1")
    );
    assert!(editor.undo());
    assert_eq!(editor.draft(), &before);
    assert!(!editor.amend(|c| {
        set_icon(c, &what, "Circle", "auto:2");
    }));
}

#[test]
fn every_choice_is_valid_and_readable() {
    let choices = icon_choices();
    assert_eq!(choices.len(), 329);
    assert_eq!(choices[0].name, "lib:activity");
    let named = |name: &str| choices.iter().find(|c| c.name == name);
    let battery = named("lib:battery-charging").expect("battery");
    assert_eq!(battery.label, "Battery charging");
    let trash = named("lib:trash").expect("trash");
    assert!(trash.words.contains("delete"));
    assert_eq!(choices[0].label, "Activity");
    assert!(named("Trash2").is_none() && named("lib:calculator").is_some());
    assert_eq!(icon_label("own:0123456789abcdef"), "Own icon");
    let mut names: Vec<&str> = choices.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), choices.len());
}

#[test]
fn a_long_program_name_is_shortened_for_the_wheel_only() {
    let mut config = crate::defaults::defaults();
    let program = format!("{}é long program.exe", "x".repeat(23));
    add_app_wheel(&mut config, &program).expect("added");
    let added = config.apps.last().expect("a wheel");
    assert_eq!(added.exe, program);
    assert_eq!(added.set.name, format!("{}é", "x".repeat(23)));
    assert_eq!(crate::validate::validate(&config), Ok(()));
}

#[test]
fn a_refused_app_wheel_says_which_of_its_reasons() {
    let mut config = crate::defaults::defaults();
    config.apps.clear();
    assert_eq!(app_wheel_refusal(&config, "a.exe"), None);
    add_app_wheel(&mut config, "a.exe").expect("added");
    let taken = Some("That app has a wheel already.");
    assert_eq!(app_wheel_refusal(&config, " A.EXE "), taken);
    for i in 1..MAX_APPS {
        add_app_wheel(&mut config, &format!("{i}.exe")).expect("added");
    }
    let full = app_wheel_refusal(&config, "b.exe").expect("full");
    assert!(full.starts_with("There are 32 app wheels"), "{full}");
    assert_eq!(app_wheel_refusal(&config, "a.exe"), taken);
    let no = app_wheel_refusal(&config, "  ").expect("no program");
    assert!(no.starts_with("That is not a program"), "{no}");
}
