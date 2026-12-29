//! The icons to pick from, and how new ones are made.

use whirl_core::editor;

use crate::{auto_icons, own_icons};

/// An icon of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    /// The name a slot stores.
    pub name: String,
    pub label: String,
    /// What else it is found by.
    pub words: String,
}

/// The icons that come with Whirl.
pub fn builtin() -> Vec<Icon> {
    editor::icon_choices()
        .into_iter()
        .map(|choice| Icon {
            name: choice.name,
            label: choice.label,
            words: choice.words,
        })
        .collect()
}

/// The icons the user added.
pub fn own() -> Vec<Icon> {
    own_icons::list()
        .into_iter()
        .map(|name| Icon {
            label: editor::icon_label(&name),
            words: String::new(),
            name,
        })
        .collect()
}

/// Adds an SVG file or text as an own icon, or a picture (PNG, JPG, ICO, WEBP) as one. Returns at
/// once; `done` gets the icon's name or a sentence, on any thread.
pub fn import(bytes: Vec<u8>, svg: bool, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
    std::thread::spawn(move || {
        done(if svg {
            own_icons::import(&bytes)
        } else {
            auto_icons::import_picture(&bytes)
        });
    });
}

/// The icons of a list that match what is typed.
pub fn search<'a>(icons: &'a [Icon], typed: &str) -> Vec<&'a Icon> {
    let typed = typed.trim().to_lowercase();
    icons
        .iter()
        .filter(|icon| {
            icon.label.to_lowercase().contains(&typed) || icon.words.to_lowercase().contains(&typed)
        })
        .collect()
}
