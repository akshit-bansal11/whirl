use whirl_core::picture_icon::What;
use whirl_core::defaults::defaults;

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
    let id = model.face().map(|f| f.id.to_owned()).unwrap_or_default();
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
        model.icon_errors.get(&id).map(String::as_str),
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
