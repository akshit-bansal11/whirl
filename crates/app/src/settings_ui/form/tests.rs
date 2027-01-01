use whirl_core::defaults::defaults;
use whirl_core::picture_icon::What;

use super::*;

fn labels(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Label(name) => Some(name.as_ref()),
            _ => None,
        })
        .collect()
}

/// The everyday wheel cut to its first item, with the empty place after it selected.
fn model() -> Model {
    let mut config = defaults();
    config.sets[0].slots.truncate(1);
    let mut model = Model::new(config);
    model.select(Spot::Slot(1), false);
    model
}

#[test]
fn every_kind_is_added_valid_and_shows_only_its_field() {
    let expected: [(Tile, &[&str]); 14] = [
        (Tile::App, &["Name", "Which app?", "Program or shortcut"]),
        (Tile::Folder, &["Name", "Which file or folder?"]),
        (Tile::Website, &["Name", "Address"]),
        (Tile::Command, &["Name", "Command line"]),
        (
            Tile::Shortcut,
            &[
                "Name",
                "Keys to press",
                "Or type them. Several in a row work too.",
            ],
        ),
        (Tile::Text, &["Name", "Text to paste"]),
        (Tile::Windows, &["Name", "Does what?"]),
        (Tile::Convert, &["Name", "Which file?"]),
        (Tile::Snip, &["Name"]),
        (Tile::OpenWindows, &["Name"]),
        (Tile::Submenu, &["Name"]),
        (
            Tile::Steps,
            &[
                "Name",
                "Steps, drag to reorder",
                "Step 1 does",
                "Which app?",
                "Program or shortcut",
            ],
        ),
        (Tile::TextAction, &["Name", "Does what with the text?"]),
        (Tile::Switch, &["Name", "Program"]),
    ];
    for (tile, fields) in expected {
        let mut model = model();
        model.add(tile, Dest::Before(Spot::Slot(1)));
        assert!(
            whirl_core::validate::validate(model.config()).is_ok(),
            "{tile:?}"
        );
        assert_eq!(labels(&items(&model)), fields, "{tile:?}");
    }
}

#[test]
fn typing_in_one_field_is_one_step_to_undo() {
    let mut model = model();
    model.add(Tile::Command, Dest::Before(Spot::Slot(1)));
    let before = model.config().clone();
    change(&mut model, Field::Name, Value::Text("ab".to_owned()));
    change(&mut model, Field::Name, Value::Text("abc".to_owned()));
    assert!(model.editor.undo());
    assert_eq!(model.config(), &before);
}

#[test]
fn refuses_editing_shortcuts() {
    let mut model = model();
    let before = model.config().hotkey.clone();
    record(
        &mut model,
        Field::Shortcut,
        [true, false, false, false],
        "KeyC",
    );
    assert!(model.shortcut_refused);
    assert_eq!(model.config().hotkey, before);
    record(
        &mut model,
        Field::Shortcut,
        [true, false, true, false],
        "KeyK",
    );
    assert!(!model.shortcut_refused);
    assert_eq!(model.config().hotkey, "Ctrl+Shift+KeyK");
}

#[test]
fn records_the_keys_an_item_presses() {
    let mut model = model();
    model.add(Tile::Shortcut, Dest::Before(Spot::Slot(1)));
    record(&mut model, Field::Keys, [true, false, true, true], "KeyP");
    let keys = match model.face().and_then(|f| f.action) {
        Some(Action::Keys { keys }) => keys.clone(),
        _ => String::new(),
    };
    let super_key = if cfg!(windows) {
        "Win"
    } else if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Super"
    };
    assert_eq!(keys, format!("Ctrl+Shift+{super_key}+P"));
    assert!(whirl_core::validate::validate(model.config()).is_ok());
}

#[test]
fn puts_an_error_under_its_field() {
    let mut model = model();
    model.add(Tile::Command, Dest::Before(Spot::Slot(1)));
    model.errors = vec!["sets[0].slots[1].label: must be 1 to 10 characters".to_owned()];
    let items = items(&model);
    let at = items
        .iter()
        .position(|item| {
            matches!(
                item,
                Item::Edit {
                    field: Field::Name,
                    ..
                }
            )
        })
        .expect("label");
    let expected = Item::Error("must be 1 to 10 characters".to_owned());
    assert!(items[at + 1] == expected);
}

#[test]
fn an_app_asks_for_its_icon_and_keeps_one_that_was_picked() {
    let mut model = model();
    model.add(Tile::App, Dest::Before(Spot::Slot(1)));
    let app = What::App(crate::settings_ui::words::app().1);
    let plain = Tile::App.icon().to_owned();
    assert_eq!(model.wanted, [(app.clone(), plain.clone())]);
    model.arrived(&app, &plain, Ok("Smile".to_owned()));
    assert_eq!(model.face().map(|f| f.icon), Some("Smile"));
    model.pick_icon("Moon");
    model.set_value(None, "calc.exe".to_owned(), false);
    assert!(model.wanted.is_empty());
    model.automatic();
    let calc = What::App("calc.exe".to_owned());
    model.arrived(&calc, &plain, Err("No icon.".to_owned()));
    assert_eq!(
        model
            .key()
            .and_then(|k| model.icon_errors.get(&k))
            .map(String::as_str),
        Some("No icon.")
    );
    // A late answer does not replace an icon picked meanwhile.
    model.automatic();
    model.pick_icon("Moon");
    model.arrived(&calc, &plain, Ok("Smile".to_owned()));
    assert_eq!(model.face().map(|f| f.icon), Some("Moon"));
}

#[test]
fn a_typed_address_is_stored_only_once_it_is_one() {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    let target = |model: &Model| match model.face().and_then(|f| f.action) {
        Some(Action::Open { target }) => target.clone(),
        _ => String::new(),
    };
    for bad in [
        "file:///C:/x.exe",
        "calc.exe",
        "https://a:b@example.com",
        "https:/",
    ] {
        change(&mut model, Field::Value(None), Value::Text(bad.to_owned()));
        assert_eq!(target(&model), "https://example.com", "{bad}");
        assert!(
            items(&model)
                .iter()
                .any(|i| *i == Item::Error(BAD_ADDRESS.to_owned()))
        );
    }
    change(
        &mut model,
        Field::Value(None),
        Value::Text(" https://example.org ".to_owned()),
    );
    assert_eq!(target(&model), "https://example.org");
}

#[test]
fn nothing_is_asked_while_an_address_is_typed() {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.wanted.clear();
    for typed in ["https://e", "https://ex", "https://example.org"] {
        model.type_value(None, typed.to_owned());
        assert!(model.wanted.is_empty(), "{typed}");
    }
    model.field_left();
    assert_eq!(model.wanted.len(), 1);
    assert_eq!(
        model.wanted[0].0.request(),
        model.what().expect("site").request()
    );
}

#[test]
fn a_want_goes_with_its_item_or_the_switch() {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.type_value(None, "https://example.org".to_owned());
    model.field_left();
    assert_eq!(model.wanted.len(), 1);
    model.editor.apply(None, |c| c.site_icons = false);
    model.drop_stale_wants();
    assert!(model.wanted.is_empty());
    model.editor.apply(None, |c| c.site_icons = true);
    model.automatic();
    model.delete(Spot::Slot(1));
    model.drop_stale_wants();
    assert!(model.wanted.is_empty());
}

#[test]
fn a_half_typed_value_stays_with_its_item() {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.type_value(None, "https:/".to_owned());
    model.select(Spot::Slot(2), false);
    assert!(model.has_typed());
    assert_eq!(model.message.as_deref(), Some(BAD_ADDRESS));
    assert_eq!(model.typed_at(None), None);
    model.select(Spot::Slot(1), false);
    assert_eq!(model.typed_at(None), Some("https:/"));
    model.delete(Spot::Slot(1));
    assert!(!model.has_typed());
}

#[test]
fn the_same_id_on_another_wheel_is_another_item() {
    let mut config = defaults();
    let id = config.sets[0].slots.get(1).map(|s| s.id.clone());
    if let Some(slot) = config.text.slots.first_mut() {
        slot.id = id.unwrap_or_default();
    }
    let text = config.text.id.clone();
    let mut model = Model::new(config);
    model.select(Spot::Slot(1), false);
    let first = model.key();
    model.show_wheel(text);
    assert!(first.is_some() && model.key().is_some());
    assert!(model.key() != first);
}

#[test]
fn each_icon_grid_has_a_name() {
    let mut model = model();
    model.add(Tile::App, Dest::Before(Spot::Slot(1)));
    model.icons = true;
    assert!(labels(&items(&model)).contains(&"Icons"));
}

#[test]
fn a_refused_address_stays_when_its_submenu_moves() {
    let mut model = model();
    model.add(Tile::Snip, Dest::Before(Spot::Slot(1)));
    model.add(Tile::Website, Dest::Before(Spot::Child(0, 5)));
    model.type_value(None, "https:/".to_owned());
    let at = model.sel;
    model.move_item(Spot::Slot(0), Dest::Before(Spot::Slot(2)));
    assert!(model.has_typed());
    model.select(Spot::Slot(1), false);
    model.select(Spot::Child(1, at_child(at)), false);
    assert_eq!(model.typed_at(None), Some("https:/"));
}

fn at_child(at: Spot) -> usize {
    match at {
        Spot::Child(_, i) => i,
        Spot::Slot(_) | Spot::Sub(..) => 0,
    }
}

#[test]
fn undo_on_another_item_keeps_a_refused_address() {
    let mut model = model();
    model.add(Tile::Snip, Dest::Before(Spot::Slot(1)));
    model.add(Tile::Website, Dest::Before(Spot::Slot(2)));
    model.type_value(None, "https:/".to_owned());
    model.select(Spot::Slot(1), false);
    change(&mut model, Field::Name, Value::Text("Other".to_owned()));
    model.undo();
    assert!(model.has_typed());
}

#[test]
fn a_stored_value_replaces_the_refused_one() {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.type_value(None, "https:/".to_owned());
    model.set_value(None, r"C:\Menu".to_owned(), false);
    assert!(!model.has_typed());
}

#[test]
fn a_removed_step_takes_its_refused_text_with_it() {
    let mut model = model();
    model.add(Tile::Steps, Dest::Before(Spot::Slot(1)));
    model.add_step();
    model.type_value(Some(0), "http:/".to_owned());
    assert!(model.has_typed());
    model.step = 0;
    model.remove_step();
    assert!(!model.has_typed());
}

/// A combo with two steps and a refused address typed in the first.
fn refused_in_a_step() -> Model {
    let mut model = model();
    model.add(Tile::Steps, Dest::Before(Spot::Slot(1)));
    model.add_step();
    model.type_value(Some(0), "http:/".to_owned());
    assert!(model.has_typed());
    model
}

#[test]
fn an_added_step_keeps_the_refused_text_of_another() {
    let mut model = refused_in_a_step();
    model.add_step();
    assert_eq!(model.typed_at(Some(0)), Some("http:/"));
}

#[test]
fn a_move_that_moves_nothing_keeps_the_refused_text() {
    let mut model = refused_in_a_step();
    let count = match model.face().and_then(|f| f.action) {
        Some(Action::Combo { steps }) => steps.len(),
        _ => 0,
    };
    model.move_step(count - 1, count);
    assert_eq!(model.typed_at(Some(0)), Some("http:/"));
    model.move_step(1, 0);
    assert!(!model.has_typed());
}

#[test]
fn a_late_picture_goes_to_the_item_it_was_made_for() {
    let mut model = model();
    model.add(Tile::App, Dest::Before(Spot::Slot(1)));
    let key = model.key().expect("item");
    model.select(Spot::Slot(2), false);
    let icon = |model: &Model| model.face_at(Spot::Slot(1)).map(|f| f.icon.to_owned());
    let before = icon(&model);
    assert!(model.give_icon(&key, "pic:0123456789abcdef"));
    assert_eq!(icon(&model).as_deref(), Some("pic:0123456789abcdef"));
    assert_eq!(model.sel, Spot::Slot(2));
    assert!(model.editor.undo());
    assert_eq!(icon(&model), before);
    model.delete(Spot::Slot(1));
    assert!(!model.give_icon(&key, "pic:0123456789abcdef"));
    assert!(model.message.is_some());
}

const PICTURE: &str = "auto:0123456789abcdef";

/// A website item that already has its site's icon.
fn with_site_icon() -> Model {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.type_value(None, "https://one.example/a".to_owned());
    let what = What::Site("https://one.example/a".to_owned());
    model.editor.amend(|c| {
        whirl_core::picture_icon::set_icon(c, &what, "lib:globe", PICTURE);
    });
    assert_eq!(icon_of(&model), PICTURE);
    model.select(Spot::Slot(2), false);
    model.select(Spot::Slot(1), false);
    model
}

fn icon_of(model: &Model) -> String {
    model.face().map(|f| f.icon.to_owned()).unwrap_or_default()
}

#[test]
fn another_host_takes_the_sites_icon_away_and_undo_brings_both_back() {
    let mut model = with_site_icon();
    let before = model.config().clone();
    // Typed letter by letter, and one step all the same. The switch being off changes nothing.
    model.editor.amend(|c| c.site_icons = false);
    for typed in ["https://two.exampl/a", "https://two.example/a"] {
        model.type_value(None, typed.to_owned());
        assert_eq!(icon_of(&model), "lib:globe");
    }
    model.undo();
    assert_eq!(icon_of(&model), PICTURE);
    let mut before = before;
    before.site_icons = false;
    assert_eq!(model.config(), &before);
}

#[test]
fn a_site_icon_that_cannot_be_fetched_leaves_the_plain_one() {
    let mut model = with_site_icon();
    model.type_value(None, "https://two.example".to_owned());
    model.field_left();
    let what = What::Site("https://two.example".to_owned());
    assert!(
        model
            .wanted
            .contains(&(what.clone(), "lib:globe".to_owned()))
    );
    model.arrived(&what, "lib:globe", Err("No icon.".to_owned()));
    assert_eq!(icon_of(&model), "lib:globe");
}

#[test]
fn another_path_or_query_keeps_the_sites_icon() {
    let mut model = with_site_icon();
    model.type_value(None, "https://ONE.example/b?q=1".to_owned());
    assert_eq!(icon_of(&model), PICTURE);
}

#[test]
fn a_picked_icon_stays_with_another_host() {
    let mut model = with_site_icon();
    model.pick_icon("pic:fedcba9876543210");
    model.type_value(None, "https://two.example".to_owned());
    assert_eq!(icon_of(&model), "pic:fedcba9876543210");
}

#[test]
fn another_program_takes_the_apps_icon_away() {
    let mut model = model();
    model.add(Tile::App, Dest::Before(Spot::Slot(1)));
    model.set_value(None, r"C:\Menu\one.exe".to_owned(), false);
    model.editor.amend(|c| {
        let what = What::App(r"C:\Menu\one.exe".to_owned());
        for old in ["lib:app-window", "Circle"] {
            whirl_core::picture_icon::set_icon(c, &what, old, PICTURE);
        }
    });
    assert_eq!(icon_of(&model), PICTURE);
    model.set_value(None, r"C:\Menu\two".to_owned(), true);
    assert_eq!(icon_of(&model), "lib:app-window");
}

#[test]
fn the_page_name_is_not_said_twice() {
    let mut model = model();
    for (page, name) in [(Page::General, "General"), (Page::Converter, "Converter")] {
        model.page = page;
        assert!(!items(&model).contains(&Item::Heading(name.to_owned())));
    }
}

#[test]
fn how_to_pick_is_a_choice_under_the_shortcut() {
    let mut model = model();
    change(&mut model, Field::HowToPick, Value::Index(1));
    assert_eq!(model.config().pick, whirl_core::config::PickMode::Manual);
    change(&mut model, Field::HowToPick, Value::Index(0));
    assert_eq!(model.config().pick, whirl_core::config::PickMode::Quick);
}

#[test]
fn a_recorder_takes_every_key_but_the_ones_that_leave_it() {
    use super::super::wheel::keys;
    assert_eq!(recording(keys::TAB, false), Recording::Pass);
    assert_eq!(recording(keys::F4, true), Recording::Pass);
    assert_eq!(recording(keys::F4, false), Recording::Take);
    assert_eq!(recording(keys::ESCAPE, false), Recording::Next);
    assert_eq!(recording(keys::ENTER, false), Recording::Take);
}

#[test]
fn a_row_of_the_list_selects_what_it_names_down_to_the_third_level() {
    let mut model = model();
    // Opens the first submenu, selects its first item and makes that a submenu of its own.
    model.select_row(1);
    let items = editor::len_of(model.config(), &model.wheel, Spot::Slot(0));
    model.select_row(items + 1);
    assert_eq!(model.sel, Spot::Child(0, 0));
    model.into_submenu();
    model.select_row(items + 2);
    assert_eq!(model.sel, Spot::Sub(0, 0, 0));
    assert_eq!(model.rows().1, items + 2);
    model.select_row(items + 1);
    assert_eq!(model.sel, Spot::Child(0, 0));
    model.select_row(0);
    assert!(model.hub);
}
