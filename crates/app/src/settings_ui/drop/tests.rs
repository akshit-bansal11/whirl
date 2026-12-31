use std::path::PathBuf;

use whirl_core::config::Body;
use whirl_core::defaults::defaults;
use whirl_core::editor::Spot;
use whirl_core::validate::validate;

use super::*;

/// The top of the file system, so that one path works on every system.
const ROOT: &str = if cfg!(windows) { r"C:\" } else { "/" };

fn at(name: &str) -> String {
    Path::new(ROOT)
        .join("Dropped")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// A file of this test run, in the temporary folder.
fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("whirl-{}-{name}", std::process::id()))
}

fn made(dropped: &str) -> Option<(Tile, String, String)> {
    let slot = item_for(dropped)?;
    let Body::Action(action) = &slot.body else {
        return None;
    };
    let Action::Open { target } = action else {
        return None;
    };
    Some((Tile::of(action), slot.label, target.clone()))
}

#[test]
fn dropped_things_make_the_fitting_item_with_their_name() {
    let cases = [
        (at("Paint Studio Pro.lnk"), Tile::App, "Paint Stud"),
        (at("calc.exe"), Tile::App, "calc"),
        (at("notes.txt"), Tile::Folder, "notes.txt"),
        (
            "https://www.example.org/a?b".to_owned(),
            Tile::Website,
            "example",
        ),
    ];
    for (dropped, tile, label) in cases {
        let expected = Some((tile, label.to_owned(), dropped.clone()));
        assert_eq!(made(&dropped), expected, "{dropped}");
    }
    let link = temp("Home page.url");
    std::fs::write(&link, "[InternetShortcut]\r\nURL=https://example.net/\r\n").expect("write");
    let found = made(link.to_str().expect("path")).expect("item");
    assert_eq!(
        (found.0, found.2.as_str()),
        (Tile::Website, "https://example.net/")
    );
}

#[test]
fn what_is_neither_an_address_nor_a_whole_path_makes_nothing() {
    for dropped in [
        "",
        "some words",
        "calc.exe",
        "../calc.exe",
        "file:///C:/x.exe",
        "file:///bin/sh",
        "javascript:alert(1)",
        "ms-settings:display",
        "ftp://example.net/",
        "https://",
        "https://two words/",
        "https://user:password@example.net/",
        &format!("https://example.net/{}", "a".repeat(3000)),
    ] {
        assert!(item_for(dropped).is_none(), "{dropped:.80}");
    }
    // A path of the other kind of system is no path here.
    #[cfg(unix)]
    assert!(item_for(r"C:\Tools\calc.exe").is_none());
    #[cfg(windows)]
    assert!(item_for("/usr/bin/sh").is_none());
}

#[test]
fn a_shortcut_file_cannot_smuggle_anything_in() {
    let file = temp("smuggle.url");
    let path = file.to_str().expect("path");
    let shortcut = |url: &str| format!("[InternetShortcut]\r\nURL={url}\r\n");
    let long = format!(
        "[InternetShortcut]\r\n{}URL=https://example.net/\r\n",
        ";\r\n".repeat(30_000)
    );
    for text in [
        shortcut("file:///C:/x.exe"),
        shortcut("file:///bin/sh"),
        shortcut(r"\\server\share"),
        shortcut(r"C:\x.exe"),
        shortcut("/bin/sh"),
        shortcut("calc.exe"),
        shortcut("javascript:alert(1)"),
        shortcut("ms-settings:display"),
        "[Other]\r\nURL=https://example.net/\r\n".to_owned(),
        "URL=https://example.net/\r\n".to_owned(),
        long,
    ] {
        std::fs::write(&file, &text).expect("write");
        assert!(item_for(path).is_none(), "{:.80}", text);
    }
    for good in ["http://example.net/", "https://example.net/a"] {
        std::fs::write(&file, shortcut(good)).expect("write");
        assert!(item_for(path).is_some(), "{good}");
    }
}

#[test]
fn odd_names_make_labels_that_can_be_saved() {
    for (name, label) in [
        ("éééééééééééé.txt", "éééééééééé"),
        ("     ", "File or fo"),
        ("a\u{202e}b", "a\u{202e}b"),
    ] {
        let found = made(&at(name)).expect("item");
        assert_eq!(found.1, label, "{name:?}");
    }
}

#[test]
fn a_shortcut_or_icon_that_is_not_there_is_refused() {
    let gone = temp("gone.url");
    assert!(item_for(gone.to_str().expect("path")).is_none());
    assert!(read_icon(&gone).is_err());
    #[cfg(unix)]
    {
        let dangling = temp("dangling.url");
        std::os::unix::fs::symlink(&gone, &dangling).expect("link");
        assert!(item_for(dangling.to_str().expect("path")).is_none());
        assert!(read_icon(&dangling).is_err());
        // Nor is a device read as a file.
        assert!(read_icon(Path::new("/dev/zero")).is_err());
    }
}

#[test]
fn a_folder_is_not_taken_for_an_icon() {
    let unread = Err("The file could not be read.".to_owned());
    assert_eq!(read_icon(&std::env::temp_dir()), unread);
}

#[test]
fn a_file_over_the_limit_is_not_taken_for_an_icon() {
    let path = temp("big-icon");
    let file = File::create(&path).expect("file");
    file.set_len(ICON_BYTES).expect("size");
    assert!(read_icon(&path).is_ok());
    file.set_len(ICON_BYTES + 1).expect("size");
    assert_eq!(read_icon(&path), Err("The file is over 8 MB.".to_owned()));
}

#[test]
fn only_an_svg_name_is_read_as_svg() {
    assert!(is_svg(Path::new("Icon.SVG")));
    for name in ["icon.png", "svg", "icon.svg.exe"] {
        assert!(!is_svg(Path::new(name)), "{name}");
    }
}

#[test]
fn dropping_more_than_the_wheel_holds_leaves_it_sound() {
    let mut model = Model::new(defaults());
    let many: Vec<String> = (0..100).map(|i| at(&format!("file{i}.txt"))).collect();
    drop_items(&mut model, &many, Dest::Before(Spot::Slot(0)));
    assert!(validate(model.config()).is_ok());
}

#[test]
fn one_refused_thing_is_said_and_the_others_are_kept() {
    let mut model = Model::new(defaults());
    model.delete(Spot::Slot(1));
    let both = ["some words".to_owned(), "https://example.org".to_owned()];
    drop_items(&mut model, &both, Dest::Before(Spot::Slot(1)));
    assert_eq!(model.message.as_deref(), Some(BAD_ADDRESS));
    assert_eq!(model.face().map(|f| f.label), Some("example"));
}

#[test]
fn dragged_text_is_taken_only_if_it_starts_like_an_address() {
    assert!(is_link_text("HTTPS://example.org"));
    assert!(!is_link_text("some words"));
}

#[cfg(not(windows))]
#[test]
fn a_program_of_this_system_makes_an_app_item() {
    let name = if cfg!(target_os = "macos") {
        "Safari.app"
    } else {
        "firefox.desktop"
    };
    assert_eq!(made(&at(name)).map(|found| found.0), Some(Tile::App));
}
