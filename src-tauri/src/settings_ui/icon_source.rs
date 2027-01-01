//! The user's own icons, and how new ones are made.

pub use whirl_app::settings::Icon;
use whirl_core::editor;

use crate::{auto_icons, own_icons};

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
