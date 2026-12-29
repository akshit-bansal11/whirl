//! The only door to the icon engines: what icons there are, and how new ones are made.
//!
//! The engines for own and automatic icons are not connected yet. Each function here says so
//! until it is.

use whirl_core::editor;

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
    editor::ICON_NAMES
        .iter()
        .map(|name| Icon {
            name: (*name).to_owned(),
            label: editor::icon_label(name),
            words: String::new(),
        })
        .collect()
}

/// The icons the user added.
pub fn own() -> Vec<Icon> {
    Vec::new()
}

/// Adds an SVG file or text as an own icon, and gives its name.
pub fn import_svg(_bytes: &[u8]) -> Result<String, String> {
    Err(NOT_YET.to_owned())
}

/// Adds a picture (PNG, JPG, ICO, WEBP) as an icon, and gives its name.
pub fn import_picture(_bytes: &[u8]) -> Result<String, String> {
    Err(NOT_YET.to_owned())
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
