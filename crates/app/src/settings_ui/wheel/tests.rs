//! The keys and the drops, on the page model.

use super::*;
use crate::settings_ui::drop::item_for;
use crate::settings_ui::form::Tile;
use whirl_core::defaults::defaults;
use whirl_core::editor::Spot;

/// The everyday wheel cut to its first item, with the empty place after it selected.
fn model() -> Model {
    let mut config = defaults();
    config.sets[0].slots.truncate(1);
    let mut model = Model::new(config);
    model.select(Spot::Slot(1), false);
    model
}

#[test]
fn a_site_is_asked_for_a_drop_but_not_for_a_new_item() {
    let mut model = model();
    model.add(Tile::Website, Spot::Slot(1));
    model.automatic();
    assert!(model.wanted.is_empty());
    model.delete(Spot::Slot(2));
    let dropped = item_for("https://example.org").expect("item");
    model.add_item(dropped, Spot::Slot(2));
    assert_eq!(model.wanted.len(), 1);
}

#[test]
fn ctrl_up_takes_an_item_out_and_ctrl_down_puts_it_back() {
    let mut model = model();
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    key(&mut model, 0x26, true);
    assert_eq!(model.sel, Spot::Slot(1));
    key(&mut model, 0x28, true);
    assert!(matches!(model.sel, Spot::Child(0, _)));
}

/// A website item inside the submenu of the first slot, with a refused address typed in it.
fn refused_in_a_submenu() -> Model {
    let mut model = model();
    model.add(Tile::Website, Spot::Child(0, 5));
    model.type_value(None, "https:/".to_owned());
    model
}

#[test]
fn a_refused_address_goes_with_its_item_out_of_a_submenu() {
    let mut model = refused_in_a_submenu();
    key(&mut model, 0x26, true);
    assert!(matches!(model.sel, Spot::Slot(_)));
    assert_eq!(model.typed_at(None), Some("https:/"));
}

#[test]
fn a_late_picture_follows_its_item_out_of_a_submenu() {
    let mut model = model();
    model.add(Tile::App, Spot::Child(0, 5));
    let item = model.key().expect("item");
    key(&mut model, 0x26, true);
    assert!(matches!(model.sel, Spot::Slot(_)));
    let at = model.sel;
    model.select(Spot::Slot(2), false);
    assert!(model.give_icon(&item, "pic:0123456789abcdef"));
    let icon = model.face_at(at).map(|f| f.icon.to_owned());
    assert_eq!(icon.as_deref(), Some("pic:0123456789abcdef"));
}

#[test]
fn a_point_of_the_picture_is_the_hub_a_slot_or_nothing() {
    let model = model();
    let side = SIZE as i32;
    let middle = side / 2;
    assert_eq!(hit(&model, middle, middle, side), Some(Target::Hub));
    assert_eq!(hit(&model, 0, 0, side), None);
    let top = (0..middle).find_map(|y| match hit(&model, middle, y, side) {
        Some(Target::Spot(spot)) => Some(spot),
        _ => None,
    });
    assert_eq!(top, Some(Spot::Slot(0)));
}
