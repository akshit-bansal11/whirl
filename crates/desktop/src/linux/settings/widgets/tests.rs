use whirl_app::settings::Icon;
use whirl_app::settings_ui::form::{Style, button, line};
use whirl_app::settings_ui::layout::{Font, Kind, column};

use super::*;

/// A screen of one pixel to the unit, and text of 7 by 20 to the character.
struct Plain;

impl Measure for Plain {
    fn px(&self, v: i32) -> i32 {
        v
    }

    fn text(&self, _font: Font, text: &str, _width: i32) -> (i32, i32) {
        (7 * i32::try_from(text.chars().count()).unwrap_or(0), 20)
    }
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("name {i}")).collect()
}

fn icons(count: usize) -> Vec<Icon> {
    names(count)
        .into_iter()
        .map(|name| Icon {
            label: name.clone(),
            words: String::new(),
            name,
        })
        .collect()
}

fn check(on: bool) -> Item {
    Item::Check {
        field: Field::Autostart,
        text: "Start".into(),
        on,
    }
}

fn choice(selected: usize) -> Item {
    let mut names = names(30);
    names.push("zebra".to_owned());
    Item::Choice {
        field: Field::Program,
        names,
        selected: Some(selected),
    }
}

fn page(name: &str) -> Vec<Item> {
    let mut off = button(Cmd::Delete, "Delete");
    if let Item::Button { enabled, .. } = &mut off {
        *enabled = false;
    }
    let mut hidden = button(Cmd::Addon(0), "Download");
    if let Item::Button { style, .. } = &mut hidden {
        *style = Style::Row(false);
    }
    vec![
        Item::Heading("Page".to_owned()),
        line(Field::Name, name),
        line(Field::Keys, "Ctrl+A"),
        check(false),
        off,
        hidden,
        choice(2),
        Item::Steps {
            names: names(3),
            selected: Some(0),
        },
        button(Cmd::Reset, "Reset"),
        Item::Grid {
            field: Field::OwnGrid,
            icons: icons(100),
            selected: Some(0),
        },
    ]
}

const WIDTH: i32 = 320;
const VISIBLE: i32 = 200;

fn widgets(items: &[Item]) -> (Widgets, Column) {
    let laid = column(Kind::Panel, items, WIDTH, VISIBLE, &Plain);
    let mut widgets = Widgets::default();
    widgets.sync(items, &laid, &Plain, VISIBLE);
    (widgets, laid)
}

/// The middle of an item, scrolled into view first.
fn on(widgets: &mut Widgets, laid: &Column, item: usize) -> (i32, i32) {
    let place = laid.places.iter().find(|p| p.item == item).expect("placed");
    widgets.scroll_to(place.rect.y);
    (place.rect.x + 2, place.rect.y - widgets.scroll() + 2)
}

/// Gives the focus to item `item`.
fn to(widgets: &mut Widgets, item: usize) {
    widgets.blur();
    while widgets.focused() != Some(item) {
        assert!(widgets.focus_next(false), "no stop at {item}");
    }
}

fn press(widgets: &mut Widgets, key: Key) -> Act {
    widgets.key(key, false, false)
}

#[test]
fn tab_goes_down_the_column_past_what_cannot_be_used() {
    let items = page("abc");
    let (mut w, laid) = widgets(&items);
    let mut order = Vec::new();
    while w.focus_next(false) {
        order.push(w.focused().expect("focused"));
        // The focused control is scrolled into view.
        let at = w.focused().expect("focused");
        let r = laid
            .places
            .iter()
            .find(|p| p.item == at)
            .expect("placed")
            .rect;
        assert!(r.y >= w.scroll(), "{at}");
    }
    assert_eq!(order, [1, 2, 3, 6, 7, 8, 9]);
    assert!(w.focused().is_none());
    assert!(w.focus_next(true));
    assert_eq!(w.focused(), Some(9));
    assert!(w.focus_next(true));
    assert_eq!(w.focused(), Some(8));
    w.blur();
    assert!(press(&mut w, Key::Space) == Act::None);
    assert!(w.text("x") == Act::None);
}

#[test]
fn a_field_keeps_its_caret_until_the_value_changes_and_a_recorder_is_not_typed_into() {
    let items = page("abc");
    let (mut w, laid) = widgets(&items);
    to(&mut w, 1);
    // Selected on the way in, so typing replaces it.
    assert!(w.text("שלום 👍") == Act::Text(Field::Name, Edit::Changed));
    assert!(press(&mut w, Key::Left) == Act::Text(Field::Name, Edit::None));
    let caret = w.field(1).expect("field").caret;
    w.sync(&page("שלום 👍"), &laid, &Plain, VISIBLE);
    assert_eq!(w.field(1).expect("field").caret, caret);
    // Undo, or a reload.
    w.sync(&page("ab"), &laid, &Plain, VISIBLE);
    assert_eq!(w.field(1).expect("field").text, "ab");
    assert_eq!(w.focused(), Some(1));
    to(&mut w, 2);
    assert!(w.text("x") == Act::None);
    assert!(press(&mut w, Key::Backspace) == Act::None);
    assert_eq!(w.field(2).expect("field").text, "Ctrl+A");
    assert!(w.field(3).is_none());
}

#[test]
fn a_check_box_and_a_button_answer_to_keys_and_clicks() {
    let items = page("");
    let (mut w, laid) = widgets(&items);
    to(&mut w, 3);
    assert!(press(&mut w, Key::Space) == Act::Check(Field::Autostart, true));
    assert!(press(&mut w, Key::Enter) == Act::None);
    let (x, y) = on(&mut w, &laid, 3);
    // Its text beside it too.
    assert_eq!(w.hit(x + 60, y), Some(3));
    assert!(w.click(x + 60, y) == Act::Check(Field::Autostart, true));
    let (x, y) = on(&mut w, &laid, 8);
    assert!(w.click(x, y) == Act::Press(Cmd::Reset));
    assert!(press(&mut w, Key::Enter) == Act::Press(Cmd::Reset));
    assert!(press(&mut w, Key::Down) == Act::None);
    let (x, y) = on(&mut w, &laid, 4);
    assert_eq!(w.hit(x, y), None);
    assert!(w.click(x, y) == Act::None);
}

#[test]
fn a_combo_box_opens_chooses_and_closes() {
    let items = page("");
    let (mut w, laid) = widgets(&items);
    to(&mut w, 6);
    assert!(press(&mut w, Key::Down) == Act::Choose(Field::Program, 3));
    assert!(press(&mut w, Key::Home) == Act::Choose(Field::Program, 0));
    assert!(w.text("Z") == Act::Choose(Field::Program, 30));
    assert!(press(&mut w, Key::Enter) == Act::None);
    let shown = w.popup().expect("open");
    assert_eq!((shown.item, shown.at), (6, 2));
    assert!(press(&mut w, Key::PageDown) == Act::None);
    let shown = w.popup().expect("open");
    assert_eq!((shown.at, shown.first), (13, 3));
    assert!(press(&mut w, Key::Escape) == Act::None);
    assert!(w.popup().is_none());
    assert!(press(&mut w, Key::Space) == Act::None);
    assert!(w.text("z") == Act::None);
    assert!(press(&mut w, Key::Enter) == Act::Choose(Field::Program, 30));
    // By the mouse: open, wheel, pick the second row shown.
    let (x, y) = on(&mut w, &laid, 6);
    assert!(w.click(x, y) == Act::None);
    let r = w.popup().expect("open").rect;
    w.wheel(r.x + 1, r.y + 1, 4);
    assert!(w.click(r.x + 1, r.y + ROW + 1) == Act::Choose(Field::Program, 5));
    assert!(w.popup().is_none());
    // A click beside it only closes it.
    assert!(w.click(x, y) == Act::None);
    assert!(w.click(0, 0) == Act::None);
    assert!(w.popup().is_none());
}

#[test]
fn the_steps_are_selected_and_moved() {
    let items = page("");
    let (mut w, laid) = widgets(&items);
    to(&mut w, 7);
    assert!(press(&mut w, Key::Up) == Act::None);
    assert!(press(&mut w, Key::Down) == Act::Select(1));
    assert!(w.key(Key::Down, false, true) == Act::MoveStep { from: 1, to: 2 });
    assert!(press(&mut w, Key::Home) == Act::Select(0));
    let (x, y) = on(&mut w, &laid, 7);
    assert!(w.click(x, y + ROW) == Act::Select(1));
}

#[test]
fn a_grid_moves_by_cells_scrolls_and_picks() {
    let items = page("");
    let (mut w, laid) = widgets(&items);
    to(&mut w, 9);
    let columns = usize::try_from((WIDTH - 2 * 10 - 14) / CELL).expect("some");
    assert!(press(&mut w, Key::Down) == Act::None);
    assert_eq!(w.place_in_grid(9), Some((0, columns)));
    assert!(press(&mut w, Key::Enter) == Act::Pick(Field::OwnGrid, columns));
    assert!(press(&mut w, Key::Delete) == Act::Forget(columns));
    assert!(press(&mut w, Key::End) == Act::None);
    let (top, at) = w.place_in_grid(9).expect("grid");
    assert_eq!(at, 99);
    assert!(top > 0);
    let (x, y) = on(&mut w, &laid, 9);
    w.wheel(x, y, -100);
    assert_eq!(w.place_in_grid(9), Some((0, 99)));
    let index = columns + 1;
    assert_eq!(w.cell_at(x + CELL, y + CELL), Some((9, index)));
    assert!(w.click(x + CELL, y + CELL) == Act::Pick(Field::OwnGrid, index));
    assert_eq!(w.cell_at(0, y), None);
}

#[test]
fn the_column_scrolls_within_its_height_and_a_gone_control_hands_on_the_focus() {
    let items = page("");
    let (mut w, laid) = widgets(&items);
    w.wheel(0, 0, -5);
    assert_eq!(w.scroll(), 0);
    w.wheel(0, 0, 1000);
    assert_eq!(w.scroll(), laid.height - VISIBLE);
    w.scroll_to(0);
    to(&mut w, 6);
    assert!(press(&mut w, Key::Enter) == Act::None);
    let fewer = vec![items.into_iter().nth(1).expect("the line")];
    let short = column(Kind::Panel, &fewer, WIDTH, VISIBLE, &Plain);
    w.sync(&fewer, &short, &Plain, VISIBLE);
    assert_eq!((w.focused(), w.scroll()), (Some(0), 0));
    assert!(w.popup().is_none());
    w.sync(&[], &Column::default(), &Plain, VISIBLE);
    assert!(w.focused().is_none());
}
