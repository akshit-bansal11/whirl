//! What an item's `icon` field names. Every reader of the field asks here.

use crate::library_names::LIBRARY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName<'a> {
    /// A built-in icon: 1 to 40 letters or digits.
    BuiltIn(&'a str),
    /// `lib:<name>`, one of the library's.
    Library(&'a str),
    /// `own:<16 hex>`, an SVG the person added.
    Own(&'a str),
    /// `auto:<16 hex>` or `pic:<16 hex>`: an app's or a site's icon, or a picked picture.
    Picture(&'a str),
}

/// `None` for anything else. Only such a name is ever opened as a file.
pub fn parse(icon: &str) -> Option<IconName<'_>> {
    let hex = |id: &str| {
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    match icon.split_once(':') {
        None => ((1..=40).contains(&icon.len())
            && icon.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(IconName::BuiltIn(icon)),
        Some(("lib", name)) => LIBRARY
            .iter()
            .any(|(known, _)| *known == name)
            .then_some(IconName::Library(name)),
        Some(("own", id)) => hex(id).then_some(IconName::Own(id)),
        Some(("auto" | "pic", id)) => hex(id).then_some(IconName::Picture(id)),
        Some(_) => None,
    }
}
