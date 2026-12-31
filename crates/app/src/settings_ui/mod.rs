//! What each page of the settings window shows, and what an edit does. No window code: the window
//! of each system draws it.

pub mod addons_page;
pub mod drag;
pub mod drop;
pub mod form;
pub mod layout;
pub mod pages;
pub mod session;
pub mod slide;
pub mod wheel;
pub mod words;

use whirl_core::editor;

use crate::settings::Icon;

/// The label of an empty place of the wheel's picture.
pub const PLUS: &str = "+";

/// The icons that come with Whirl.
pub fn builtin_icons() -> Vec<Icon> {
    editor::icon_choices()
        .into_iter()
        .map(|choice| Icon {
            name: choice.name,
            label: choice.label,
            words: choice.words,
        })
        .collect()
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
