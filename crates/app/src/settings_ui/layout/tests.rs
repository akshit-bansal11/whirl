use super::*;
use crate::settings_ui::form::Field;

/// Every letter 7 wide, every line 16 high, one pixel for one unit.
struct Fixed;

impl Measure for Fixed {
    fn px(&self, v: i32) -> i32 {
        v
    }

    fn text(&self, _: Font, text: &str, width: i32) -> (i32, i32) {
        let long = 7 * i32::try_from(text.chars().count()).unwrap_or(0);
        if width <= 0 {
            (long, 16)
        } else {
            (long.min(width), 16 * ((long + width - 1) / width).max(1))
        }
    }
}

/// A panel 300 wide: 10 of padding on each side and 14 for the scroll bar, so 266 inside.
fn panel(items: &[Item]) -> Column {
    column(Kind::Panel, items, 300, 500, &Fixed)
}

fn rects(column: &Column) -> Vec<Rect> {
    column.places.iter().map(|p| p.rect).collect()
}

fn button(style: Style, cmd: Cmd) -> Item {
    Item::Button {
        cmd,
        text: "Go".to_owned(),
        enabled: true,
        checked: false,
        style,
    }
}

#[test]
fn texts_take_their_height() {
    for (item, height) in [
        (Item::Heading("Head".to_owned()), 16 + 6),
        (Item::Label("Name".into()), 20 + 2),
        (Item::Hint("Help".to_owned()), 16 + 8),
        (Item::Error("Wrong".to_owned()), 16 + 8),
        (
            Item::Status {
                text: "Done".to_owned(),
                error: false,
            },
            16 + 4,
        ),
        (
            Item::Status {
                text: String::new(),
                error: false,
            },
            0,
        ),
    ] {
        assert_eq!(panel(&[item]).height, 10 + height + 10);
    }
}

#[test]
fn a_field_sits_inside_its_frame() {
    let edit = |lines| Item::Edit {
        field: Field::Name,
        value: String::new(),
        limit: 0,
        lines,
    };
    assert_eq!(rects(&panel(&[edit(1)])), [rect(18, 16, 250, 20)]);
    assert_eq!(rects(&panel(&[edit(3)])), [rect(18, 16, 250, 64)]);
}

#[test]
fn a_choice_has_room_for_its_list() {
    let got = panel(&[Item::Choice {
        field: Field::HowToPick,
        names: Vec::new(),
        selected: None,
    }]);
    assert_eq!(rects(&got), [rect(10, 10, 266, 320)]);
    assert_eq!(got.height, 62);
}

#[test]
fn a_check_and_a_title_have_a_text_beside_them() {
    let check = panel(&[Item::Check {
        field: Field::Autostart,
        text: "On".into(),
        on: true,
    }]);
    assert_eq!(rects(&check), [rect(10, 10, 18, 22), rect(36, 11, 240, 22)]);
    let title = panel(&[Item::Title {
        name: "Ab".to_owned(),
        size: "1 MB".to_owned(),
    }]);
    assert_eq!(rects(&title), [rect(10, 23, 16, 16), rect(34, 23, 30, 16)]);
    assert!(title.places[1].beside);
}

#[test]
fn buttons_wrap_and_a_row_button_stays_right() {
    let push = || button(Style::Push, Cmd::Retry);
    let got = panel(&[push(), push(), push(), push(), push()]);
    assert_eq!(got.places[2].rect, rect(150, 10, 64, 30));
    assert_eq!(got.places[3].rect, rect(10, 46, 64, 30));
    let row = panel(&[button(Style::Row(false), Cmd::AddonUpdate(0))]);
    assert_eq!(rects(&row), [rect(98, 0, 86, 30)]);
    assert!(!row.places[0].shown);
}

#[test]
fn steps_grid_and_bar() {
    let steps = panel(&[Item::Steps {
        names: vec![String::new(); 2],
        selected: None,
    }]);
    assert_eq!(rects(&steps), [rect(10, 10, 266, 60)]);
    let grid = panel(&[Item::Grid {
        field: Field::Search,
        icons: Vec::new(),
        selected: None,
    }]);
    assert_eq!(rects(&grid), [rect(10, 10, 266, 46)]);
    for (shown, height) in [(true, 30), (false, 20)] {
        let bar = panel(&[Item::Progress {
            permille: 0,
            shown,
        }]);
        assert_eq!((bar.height, bar.places[0].shown), (height, shown));
    }
}

#[test]
fn the_tray_keeps_the_bin_right_and_drops_hidden_tiles() {
    let items = [
        button(Style::Tile(true), Cmd::More),
        button(Style::Tile(false), Cmd::Retry),
        button(Style::Tile(true), Cmd::Bin),
    ];
    let got = column(Kind::Tray, &items, 400, 400, &Fixed);
    assert_eq!(rects(&got), [rect(308, 8, 84, 52), rect(123, 8, 58, 52)]);
    assert_eq!(got.height, 70);
}

#[test]
fn the_wheel_takes_what_the_row_leaves() {
    let got = frame((960, 640), true, "", false, 100, &Fixed);
    assert_eq!(got.nav, rect(0, 46, 190, 594));
    assert_eq!(got.panel, rect(700, 46, 260, 594));
    assert_eq!(got.canvas, rect(212, 46, 466, 466));
    assert_eq!(got.tray, rect(190, 538, 510, 100));
    assert_eq!(got.banner, Rect::default());
    let other = frame((960, 640), false, "Changed", false, 0, &Fixed);
    assert_eq!(other.panel, rect(196, 82, 560, 558));
    assert_eq!(other.canvas, Rect::default());
}
