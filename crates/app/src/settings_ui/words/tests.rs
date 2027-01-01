use whirl_core::defaults::defaults;
use whirl_core::editor::{self, Dest, Spot};
use whirl_core::validate::validate;

use super::*;
use crate::settings_ui::form::{Model, TILES};

/// The new item of a kind is what it was offered as, and can be saved.
#[test]
fn every_offered_tile_makes_an_item_that_can_be_saved() {
    for (tile, _) in TILES.into_iter().filter(|(tile, _)| offered(*tile)) {
        let mut model = Model::new(defaults());
        model.select(Spot::Slot(1), false);
        model.delete(Spot::Slot(1));
        model.add(tile, Dest::Before(Spot::Slot(1)));
        assert!(validate(model.config()).is_ok(), "{tile:?}");
        let slot = editor::slot(model.config(), &model.wheel, 1).expect("item");
        if let Body::Action(action) = &slot.body {
            assert_eq!(Tile::of(action), tile, "{tile:?}");
        }
    }
}

#[cfg(windows)]
#[test]
fn the_words_of_windows_are_unchanged() {
    assert_eq!(app(), ("Notepad".to_owned(), "notepad.exe".to_owned()));
    let downloads = ("Downloads".to_owned(), "shell:Downloads".to_owned());
    assert_eq!(folder(), downloads);
    assert_eq!(
        (SYSTEM_TILE, AUTOSTART, SNIP_HINT, COMMAND, SWITCH_TO),
        (
            "Windows",
            "Start with Windows",
            "Opens the Snipping Tool.",
            "cmd",
            "explorer.exe"
        )
    );
    assert!(!is_app("x.app") && !is_app("x.desktop"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_names_its_own_things() {
    assert_eq!(app().1, "/System/Applications/TextEdit.app");
    assert_eq!(folder().1, "~/Downloads");
    assert!(is_app("/applications/safari.app/"));
    assert_eq!(editor::shortcut_label("Alt+Super+KeyQ"), "Option+Cmd+Q");
}

#[cfg(target_os = "linux")]
#[test]
fn linux_names_its_own_things() {
    assert_eq!(app().1, "xdg:browser");
    assert_eq!(folder().1, "xdg:download");
    assert!(is_app("/usr/share/applications/a.desktop"));
    assert!(!offered(Tile::Snip));
    assert_eq!(editor::shortcut_label("Alt+Super+KeyQ"), "Alt+Super+Q");
}

#[cfg(not(windows))]
#[test]
fn an_app_wheel_needs_no_exe_name_off_windows() {
    let mut config = defaults();
    assert!(editor::add_app_wheel(&mut config, "Firefox").is_some());
    assert!(validate(&config).is_ok());
}
