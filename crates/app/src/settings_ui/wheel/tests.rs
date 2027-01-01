//! The keys and the drops, on the page model.

use super::*;
use crate::settings_ui::drop::{drop_items, item_for};
use crate::settings_ui::form::Tile;
use whirl_core::defaults::defaults;
use whirl_core::editor::{Dest, Spot};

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
    model.add(Tile::Website, Dest::Before(Spot::Slot(1)));
    model.automatic();
    assert!(model.wanted.is_empty());
    model.delete(Spot::Slot(2));
    let dropped = item_for("https://example.org").expect("item");
    model.add_item(dropped, Dest::Before(Spot::Slot(2)));
    assert_eq!(model.wanted.len(), 1);
}

#[test]
fn ctrl_page_up_takes_an_item_out_and_ctrl_page_down_puts_it_back() {
    let mut model = model();
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    key(&mut model, keys::PAGE_UP, true);
    assert_eq!(model.sel, Spot::Slot(1));
    key(&mut model, keys::PAGE_DOWN, true);
    assert!(matches!(model.sel, Spot::Child(0, _)));
}

/// A website item inside the submenu of the first slot, with a refused address typed in it.
fn refused_in_a_submenu() -> Model {
    let mut model = model();
    model.add(Tile::Website, Dest::Before(Spot::Child(0, 5)));
    model.type_value(None, "https:/".to_owned());
    model
}

#[test]
fn a_refused_address_goes_with_its_item_out_of_a_submenu() {
    let mut model = refused_in_a_submenu();
    key(&mut model, keys::PAGE_UP, true);
    assert!(matches!(model.sel, Spot::Slot(_)));
    assert_eq!(model.typed_at(None), Some("https:/"));
}

#[test]
fn a_late_picture_follows_its_item_out_of_a_submenu() {
    let mut model = model();
    model.add(Tile::App, Dest::Before(Spot::Child(0, 5)));
    let item = model.key().expect("item");
    key(&mut model, keys::PAGE_UP, true);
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

fn labels(model: &Model) -> Vec<String> {
    model.config().sets[0]
        .slots
        .iter()
        .map(|slot| slot.label.clone())
        .collect()
}

#[test]
fn ctrl_and_an_arrow_moves_one_place_round_the_end() {
    let mut model = Model::new(defaults());
    let first = labels(&model);
    let n = first.len();
    model.select(Spot::Slot(0), false);
    key(&mut model, keys::UP, true);
    assert_eq!(model.sel, Spot::Slot(n - 1));
    key(&mut model, keys::DOWN, true);
    assert_eq!(model.sel, Spot::Slot(0));
    assert_eq!(labels(&model), first);
}

#[test]
fn a_wheel_of_one_can_be_emptied_and_filled_again() {
    let mut model = Model::new(defaults());
    while model.face().is_some() {
        model.delete(model.sel);
    }
    assert!(labels(&model).is_empty());
    assert_eq!(model.rows().0.len(), 1);
    assert!(picture_of(&model, None).on.is_none());
    model.add_at_end(Tile::App);
    assert_eq!((model.sel, labels(&model).len()), (Spot::Slot(0), 1));
    assert_eq!(
        model.rows().0[1],
        format!("Item 1 of 1, {}", labels(&model)[0])
    );
}

#[test]
fn a_full_level_says_which() {
    let mut model = Model::new(defaults());
    for _ in 0..12 {
        model.add_at_end(Tile::Text);
    }
    assert_eq!(labels(&model).len(), 10);
    assert_eq!(
        model.message.as_deref(),
        Some("A wheel holds up to 10 items.")
    );
    assert!(model.level_full().is_some());
}

#[test]
fn the_third_level_is_made_filled_and_asked_about_before_it_goes() {
    let mut model = Model::new(defaults());
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    model.into_submenu();
    assert_eq!((model.ring, model.sub), (Some(0), Some(0)));
    key(&mut model, keys::ENTER, false);
    assert_eq!(model.sel, Spot::Sub(0, 0, 0));
    for _ in 0..6 {
        model.add_at_end(Tile::Text);
    }
    assert_eq!(
        model.message.as_deref(),
        Some("The third level holds up to 5 items.")
    );
    assert!(whirl_core::validate::validate(model.config()).is_ok());
    key(&mut model, keys::DOWN, false);
    assert_eq!(model.sel, Spot::Child(0, 0));
    let before = model.config().clone();
    model.into_item(false);
    assert!(model.confirm_flat);
    assert_eq!(model.config(), &before);
    model.into_item(true);
    assert!(model.face().is_some_and(|f| f.count.is_none()));
}

#[test]
fn an_old_file_with_gaps_is_edited_and_saved_without_losing_an_item() {
    let mut json = serde_json::to_value(defaults()).expect("json");
    let slots = json["sets"][0]["slots"].as_array_mut().expect("slots");
    slots.truncate(4);
    slots.insert(1, serde_json::Value::Null);
    slots.insert(3, serde_json::Value::Null);
    slots.push(serde_json::Value::Null);
    let old: whirl_core::config::Config = serde_json::from_value(json).expect("old file");
    let mut model = Model::new(old);
    let before = labels(&model);
    assert_eq!(before.len(), 4);
    model.select(Spot::Slot(0), false);
    key(&mut model, keys::RIGHT, true);
    let saved = serde_json::to_string(model.config()).expect("saved");
    assert!(!saved.contains("null"));
    let back: whirl_core::config::Config = serde_json::from_str(&saved).expect("again");
    assert!(whirl_core::validate::validate(&back).is_ok());
    let mut now = labels(&Model::new(back));
    now.swap(0, 1);
    assert_eq!(now, before);
}

#[test]
fn a_drop_between_two_and_into_a_submenu() {
    let model = Model::new(defaults());
    let n = model.config().sets[0].slots.len();
    let side = SIZE as i32;
    let at = |degrees: f64| {
        let (x, y) = whirl_core::geometry::pt(120.0, degrees);
        aim(&model, x as i32, y as i32, side, None)
    };
    let step = 360.0 / n as f64;
    // The first item holds a submenu: its middle goes in, its edges go beside it.
    assert_eq!(at(0.0), Some(Target::Spot(Spot::Slot(0))));
    assert_eq!(at(step * 0.4), Some(Target::Gap(Spot::Slot(1))));
    assert_eq!(at(-step * 0.4), Some(Target::Gap(Spot::Slot(0))));
    assert!(mark(&model, Target::Gap(Spot::Slot(1))).is_some());
}

/// Every way of putting one more thing into the full list `first` is in is refused by the name
/// of that level. `mover` is an item beside it and whether it goes out to get there.
fn refuses_every_way(model: &mut Model, first: Spot, mover: (Spot, bool), text: &str) {
    let full = model.config().clone();
    let check = |model: &mut Model, way: &str| {
        assert_eq!(model.message.as_deref(), Some(text), "{way}");
        assert_eq!(model.config(), &full, "{way}");
        model.message = None;
    };
    model.select(first, false);
    // The button and a click on a tile.
    model.add_at_end(Tile::Text);
    check(model, "button");
    model.add(Tile::Text, Dest::Before(first));
    check(model, "tile dragged in");
    drop_items(
        model,
        &["https://example.org".to_owned()],
        Dest::Before(first),
    );
    check(model, "from outside");
    model.duplicate();
    check(model, "duplicate");
    model.select(mover.0, false);
    let out = if mover.1 {
        keys::PAGE_UP
    } else {
        keys::PAGE_DOWN
    };
    key(model, out, true);
    check(model, "keys");
}

fn fill(model: &mut Model, first: Spot) {
    model.select(first, false);
    while model.level_full().is_none() {
        model.add_at_end(Tile::Text);
    }
}

#[test]
fn a_full_wheel_refuses_every_way_in() {
    let mut model = Model::new(defaults());
    fill(&mut model, Spot::Slot(0));
    let text = "A wheel holds up to 10 items.";
    refuses_every_way(&mut model, Spot::Slot(0), (Spot::Child(0, 0), true), text);
}

#[test]
fn a_full_submenu_refuses_every_way_in() {
    let mut model = Model::new(defaults());
    model.add(Tile::Text, Dest::Before(Spot::Slot(1)));
    fill(&mut model, Spot::Child(0, 0));
    let text = "A submenu holds up to 10 items.";
    refuses_every_way(&mut model, Spot::Child(0, 0), (Spot::Slot(1), false), text);
    model.select(Spot::Slot(0), false);
    assert_eq!(model.full_line().map(|f| f.text()), Some(text));
}

#[test]
fn a_full_third_level_refuses_every_way_in() {
    let mut model = Model::new(defaults());
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    model.into_submenu();
    fill(&mut model, Spot::Sub(0, 0, 0));
    let text = "The third level holds up to 5 items.";
    let first = Spot::Sub(0, 0, 0);
    refuses_every_way(&mut model, first, (Spot::Child(0, 1), false), text);
    // The submenu itself chosen: the line names what is full inside it.
    model.select(Spot::Child(0, 0), false);
    assert_eq!(model.full_line().map(|f| f.text()), Some(text));
}

#[test]
fn a_pointer_is_over_the_wheel_the_bin_or_nothing() {
    use crate::settings_ui::layout::Rect;
    let mut model = model();
    let canvas = Rect {
        x: 100,
        y: 50,
        w: SIZE as i32,
        h: SIZE as i32,
    };
    let bin = Some(Rect {
        x: 0,
        y: 0,
        w: 20,
        h: 20,
    });
    let middle = (100 + canvas.w / 2, 50 + canvas.h / 2);
    assert_eq!(under(&model, middle, canvas, bin, None), Some(Target::Hub));
    assert_eq!(under(&model, (5, 5), canvas, bin, None), Some(Target::Bin));
    assert_eq!(under(&model, (50, 50), canvas, bin, None), None);
    assert_eq!(Target::Hub.dest(), None);
    let spot = Spot::Slot(0);
    assert_eq!(Target::Gap(spot).dest(), Some(Dest::Before(spot)));
    model.page = Page::General;
    assert_eq!(under(&model, middle, canvas, bin, None), None);
}

#[test]
fn every_row_has_its_own_place_on_the_picture() {
    let mut model = model();
    model.select(Spot::Slot(0), false);
    model.select(Spot::Child(0, 0), false);
    let (rows, _) = model.rows();
    let spots = spots(&model);
    assert_eq!(rows.len(), spots.len());
    let side = SIZE as i32;
    let at = |(x, y): (f64, f64)| hit(&model, x as i32, y as i32, side);
    assert_eq!(at(spots[0]), Some(Target::Hub));
    assert_eq!(at(spots[1]), Some(Target::Spot(Spot::Slot(0))));
    let last = at(spots[spots.len() - 1]);
    assert!(matches!(last, Some(Target::Spot(Spot::Child(0, _)))));
}
