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

/// The everyday wheel with the second slot selected and emptied.
fn model() -> Model {
    let mut model = Model::new(defaults());
    model.select(Spot::Slot(1), false);
    model.delete(Spot::Slot(1));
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
                "Or type them, several in a row too",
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
        model.add(tile, Spot::Slot(1));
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
    model.add(Tile::Command, Spot::Slot(1));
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
    model.add(Tile::Shortcut, Spot::Slot(1));
    record(&mut model, Field::Keys, [true, false, true, true], "KeyP");
    let keys = match model.face().and_then(|f| f.action) {
        Some(Action::Keys { keys }) => keys.clone(),
        _ => String::new(),
    };
    assert_eq!(keys, "Ctrl+Shift+Win+P");
    assert!(whirl_core::validate::validate(model.config()).is_ok());
}

#[test]
fn puts_an_error_under_its_field() {
    let mut model = model();
    model.add(Tile::Command, Spot::Slot(1));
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
    model.add(Tile::App, Spot::Slot(1));
    let app = What::App("notepad.exe".to_owned());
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
    model.add(Tile::Website, Spot::Slot(1));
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
    model.add(Tile::Website, Spot::Slot(1));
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
fn a_site_is_asked_for_a_drop_but_not_for_a_new_item() {
    let mut model = model();
    model.add(Tile::Website, Spot::Slot(1));
    model.automatic();
    assert!(model.wanted.is_empty());
    model.delete(Spot::Slot(2));
    let dropped = crate::settings_ui::system::item_for("https://example.org").expect("item");
    model.add_item(dropped, Spot::Slot(2));
    assert_eq!(model.wanted.len(), 1);
}

#[test]
fn a_want_goes_with_its_item_or_the_switch() {
    let mut model = model();
    model.add(Tile::Website, Spot::Slot(1));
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
    model.add(Tile::Website, Spot::Slot(1));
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
    let id = config.sets[0].slots[1].as_ref().map(|s| s.id.clone());
    if let Some(slot) = &mut config.text.slots[0] {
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
fn ctrl_up_takes_an_item_out_and_ctrl_down_puts_it_back() {
    use crate::settings_ui::canvas::key;
    let mut model = model();
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    key(&mut model, 0x26, true);
    assert_eq!(model.sel, Spot::Slot(1));
    key(&mut model, 0x28, true);
    assert!(matches!(model.sel, Spot::Child(0, _)));
}

#[test]
fn each_icon_grid_has_a_name() {
    let mut model = model();
    model.add(Tile::App, Spot::Slot(1));
    model.icons = true;
    assert!(labels(&items(&model)).contains(&"Icons"));
}
