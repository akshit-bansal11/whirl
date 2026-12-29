//! The only door to the icon engines: what icons there are, and how new ones are made.
//!
//! The engine for automatic icons and for pictures is not connected yet. Those functions say so
//! until it is.

use whirl_core::editor;

use crate::own_icons;

/// What a function that waits for its engine answers.
pub const NOT_YET: &str = "This kind of icon is not available yet.";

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

/// Adds an SVG file or text, or a picture (PNG, JPG, ICO, WEBP), as an own icon. Returns at once;
/// `done` gets the icon's name or a sentence, on any thread.
pub fn import(bytes: Vec<u8>, svg: bool, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
    if !svg {
        return done(Err(NOT_YET.to_owned()));
    }
    std::thread::spawn(move || done(own_icons::import(&bytes)));
}

/// Asks for the icon of the app, file, folder or website `what`. Returns at once; `done` gets the
/// icon's name or a sentence, on any thread.
pub fn request(_what: &str, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
    done(Err(NOT_YET.to_owned()));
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
