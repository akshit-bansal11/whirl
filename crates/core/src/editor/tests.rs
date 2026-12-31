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
        action: open(id),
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

fn set(id: &str, slots: Vec<Option<Slot>>) -> SetDef {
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
        version: 1,
        hotkey: "Ctrl+Space".to_owned(),
        sets: vec![
            set("set-a", vec![Some(ring_slot()), Some(plain_slot()), None]),
            set("set-b", vec![None]),
        ],
        text: set("text-set", vec![Some(ring_slot())]),
        apps: vec![AppWheel {
            exe: "editor.exe".to_owned(),
            set: set("app-set", vec![Some(ring_slot())]),
        }],
    }
}

fn after(change: impl FnOnce(&mut Config)) -> Config {
    let mut c = config();
    change(&mut c);
    c
}

fn slots<'a>(c: &'a Config, id: &str) -> &'a [Option<Slot>] {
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
    assert_eq!(slots(&moved, "set-a")[0], Some(plain_slot()));
    assert_eq!(slots(&moved, "set-a")[1], Some(ring_slot()));
    assert_eq!(after(|c| move_slot(c, "set-a", 0, 0)), config());
    assert_eq!(after(|c| move_slot(c, "missing", 0, 1)), config());
    assert_eq!(after(|c| move_slot(c, "set-a", 0, 9)), config());
}

#[test]
fn sets_or_clears_only_a_valid_slot() {
    let changed = after(|c| set_slot(c, "set-a", 1, Some(ring_slot())));
    assert_eq!(slots(&changed, "set-a")[1], Some(ring_slot()));
    let removed = after(|c| set_slot(c, "set-a", 0, None));
    assert_eq!(slots(&removed, "set-a")[0], None);
    assert_eq!(
        after(|c| set_slot(c, "set-a", 0, Some(ring_slot()))),
        config()
    );
    assert_eq!(after(|c| set_slot(c, "set-a", 20, None)), config());
}

#[test]
fn targets_text_and_app_sets_by_their_ids() {
    let text = after(|c| set_slot(c, "text-set", 0, None));
    assert_eq!(text.text.slots[0], None);
    let app = after(|c| set_slot(c, "app-set", 0, None));
    assert_eq!(app.apps[0].set.slots[0], None);
}

#[test]
fn adds_a_default_ring_item_up_to_eight() {
    let added = after(|c| add_child(c, "set-a", 0));
    let Some(Body::Ring(children)) = slot(&added, "set-a", 0).map(|s| &s.body) else {
        panic!("not a ring");
    };
    assert_eq!(children.len(), 3);
    assert_eq!(children[2].label, "Item");
    assert_eq!(children[2].icon, "Circle");
    assert_eq!(children[2].action, open(""));

    let mut full = config();
    for _ in 0..6 {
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
fn adds_sets_with_eight_empty_slots_and_stops_at_eight() {
    let mut c = config();
    let id = add_set(&mut c).expect("added");
    assert_eq!(c.sets.len(), 3);
    assert_eq!(c.sets[2].id, id);
    assert_eq!(c.sets[2].name, "New set");
    assert_eq!(c.sets[2].slots, vec![None; 8]);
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
    assert_eq!(icon_label("LayoutGrid"), "Layout grid");
    assert_eq!(icon_label("StickyNote"), "Sticky note");
    assert_eq!(icon_label("Trash2"), "Trash");
}

#[test]
fn gives_every_icon_its_own_name() {
    let labels: std::collections::HashSet<_> = ICON_NAMES.iter().map(|n| icon_label(n)).collect();
    assert_eq!(labels.len(), ICON_NAMES.len());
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
    assert_eq!(children[0].action, open("plain"));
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
            None => String::new(),
            Some(Slot {
                label,
                body: Body::Ring(children),
                ..
            }) => {
                let names: Vec<&str> = children.iter().map(|c| c.label.as_str()).collect();
                format!("{label}[{}]", names.join(" "))
            }
            Some(slot) => slot.label.clone(),
        })
        .collect()
}

/// A wheel with `x` in slot 0, `y` in slot 1 and a submenu `r` of `a` and `b` in slot 2.
fn arranged() -> Config {
    let mut c = crate::defaults::defaults();
    c.sets[0].id = "set-a".to_owned();
    c.sets[0].slots = vec![None; 8];
    set_slot(
        &mut c,
        "set-a",
        0,
        Some(a_slot("x", Body::Action(open("x")))),
    );
    set_slot(
        &mut c,
        "set-a",
        1,
        Some(a_slot("y", Body::Action(open("y")))),
    );
    let ring = Body::Ring(vec![child("a"), child("b")]);
    set_slot(&mut c, "set-a", 2, Some(a_slot("r", ring)));
    c
}

fn new_item() -> Slot {
    fresh("n", "Circle", open("n"))
}

#[test]
fn a_new_item_moves_the_others_along_to_the_next_empty_slot() {
    let mut c = arranged();
    assert_eq!(
        insert(&mut c, "set-a", Spot::Slot(0), new_item()),
        Ok(Spot::Slot(0))
    );
    assert_eq!(shape(&c), ["n", "x", "y", "r[a b]", "", "", "", ""]);
    // Past the last slot it goes on at the first.
    set_slot(
        &mut c,
        "set-a",
        7,
        Some(a_slot("z", Body::Action(open("z")))),
    );
    insert(&mut c, "set-a", Spot::Slot(7), new_item()).expect("room");
    assert_eq!(shape(&c), ["z", "n", "x", "y", "r[a b]", "", "", "n"]);
}

#[test]
fn a_new_item_on_a_submenu_goes_inside_and_full_places_refuse() {
    let mut c = arranged();
    assert_eq!(
        insert(&mut c, "set-a", Spot::Slot(2), new_item()),
        Ok(Spot::Child(2, 2))
    );
    for _ in 0..5 {
        insert(&mut c, "set-a", Spot::Child(2, 0), new_item()).expect("room");
    }
    let full = c.clone();
    assert_eq!(
        insert(&mut c, "set-a", Spot::Slot(2), new_item()),
        Err(Refused::RingFull)
    );
    assert_eq!(c, full);
    for i in 3..8 {
        set_slot(&mut c, "set-a", i, Some(new_item()));
    }
    let full = c.clone();
    assert_eq!(
        insert(&mut c, "set-a", Spot::Slot(0), new_item()),
        Err(Refused::WheelFull)
    );
    assert_eq!(
        duplicate(&mut c, "set-a", Spot::Slot(0)),
        Err(Refused::WheelFull)
    );
    assert_eq!(c, full);
}

#[test]
fn dragging_swaps_puts_inside_takes_out_and_reorders() {
    let mut c = arranged();
    move_item(&mut c, "set-a", Spot::Slot(0), Spot::Slot(1)).expect("swap");
    assert_eq!(shape(&c)[..2], ["y", "x"]);
    assert_eq!(
        move_item(&mut c, "set-a", Spot::Slot(0), Spot::Slot(2)),
        Ok(Spot::Child(2, 2))
    );
    assert_eq!(shape(&c)[..3], ["", "x", "r[a b y]"]);
    move_item(&mut c, "set-a", Spot::Child(2, 2), Spot::Child(2, 0)).expect("reorder");
    assert_eq!(shape(&c)[2], "r[y a b]");
    assert_eq!(
        move_item(&mut c, "set-a", Spot::Child(2, 0), Spot::Slot(1)),
        Err(Refused::Taken)
    );
    move_item(&mut c, "set-a", Spot::Child(2, 0), Spot::Slot(4)).expect("out");
    assert_eq!(shape(&c)[4], "y");
    assert_eq!(
        move_item(&mut c, "set-a", Spot::Slot(2), Spot::Child(2, 0)),
        Err(Refused::Nested)
    );
    // A submenu dragged onto a filled slot changes places with it.
    move_item(&mut c, "set-a", Spot::Slot(2), Spot::Slot(4)).expect("swap");
    assert_eq!(shape(&c)[4], "r[a b]");
    assert_eq!(shape(&c)[2], "y");
}

#[test]
fn removing_and_duplicating_keep_ids_apart_and_submenus_valid() {
    let mut c = arranged();
    assert_eq!(duplicate(&mut c, "set-a", Spot::Slot(2)), Ok(Spot::Slot(3)));
    assert_eq!(
        duplicate(&mut c, "set-a", Spot::Child(2, 0)),
        Ok(Spot::Child(2, 1))
    );
    assert_eq!(shape(&c)[2], "r[a a b]");
    assert!(crate::validate::validate(&c).is_ok());
    for _ in 0..3 {
        remove(&mut c, "set-a", Spot::Child(2, 0)).expect("remove");
    }
    // The last item takes its submenu with it.
    assert_eq!(shape(&c)[2], "");
    remove(&mut c, "set-a", Spot::Slot(0)).expect("remove");
    assert_eq!(remove(&mut c, "set-a", Spot::Slot(0)), Err(Refused::Gone));
}

#[test]
fn each_arrangement_is_one_step_to_undo() {
    let mut editor = Editor::new(arranged());
    let before = editor.draft().clone();
    assert!(editor.apply(None, |c| {
        let _ = move_item(c, "set-a", Spot::Slot(0), Spot::Slot(2));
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
        let _ = insert(c, "set-a", Spot::Slot(5), item);
    });
    editor.apply(None, |c| rename_wheel(c, "set-a", "later"));
    assert!(editor.amend(|c| {
        set_icon(c, &what, "Circle", "auto:1");
    }));
    assert!(editor.undo());
    assert_eq!(
        slot(editor.draft(), "set-a", 5).map(|s| s.icon.as_str()),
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
    assert_eq!(choices.len(), 143 + ICON_NAMES.len() - 24);
    assert_eq!(choices[0].name, "lib:add-app");
    let named = |name: &str| choices.iter().find(|c| c.name == name);
    let battery = named("lib:battery-charging").expect("battery");
    assert_eq!(battery.label, "Battery charging");
    let trash = named("lib:trash").expect("trash");
    assert!(trash.words.contains("delete"));
    assert!(named("Trash2").is_none() && named("Calculator").is_some());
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
