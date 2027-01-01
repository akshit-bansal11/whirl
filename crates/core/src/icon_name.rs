//! What an item's `icon` field names. Every reader of the field asks here.

use crate::library_names::LIBRARY;
use crate::old_names::OLD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName<'a> {
    /// 1 to 40 letters or digits that no icon has: drawn as the circle.
    Unknown(&'a str),
    /// `lib:<name>`, one of the library's.
    Library(&'a str),
    /// `own:<16 hex>`, an SVG the person added.
    Own(&'a str),
    /// `auto:<16 hex>` or `pic:<16 hex>`: an app's or a site's icon, or a picked picture.
    Picture(&'a str),
}

/// The name as it is stored now: an old name ("LayoutGrid") as its `lib:` name, anything else
/// as it is.
pub fn current(icon: &str) -> &str {
    OLD.iter()
        .find(|(old, _)| *old == icon)
        .map_or(icon, |(_, now)| now)
}

/// `None` for anything else. Only such a name is ever opened as a file.
pub fn parse(icon: &str) -> Option<IconName<'_>> {
    let hex = |id: &str| {
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let icon = current(icon);
    match icon.split_once(':') {
        None => ((1..=40).contains(&icon.len()) && icon.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then_some(IconName::Unknown(icon)),
        Some(("lib", name)) => LIBRARY
            .iter()
            .any(|(known, _)| *known == name)
            .then_some(IconName::Library(name)),
        Some(("own", id)) => hex(id).then_some(IconName::Own(id)),
        Some(("auto" | "pic", id)) => hex(id).then_some(IconName::Picture(id)),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_old_name_is_a_library_icon() {
        assert_eq!(OLD.len(), 164);
        for &(old, now) in OLD {
            assert!(
                matches!(parse(old), Some(IconName::Library(_))),
                "{old} -> {now}"
            );
            assert_eq!(current(now), now);
        }
    }

    /// The names of the library icons that settings could hold before.
    #[test]
    fn every_old_library_name_is_still_one() {
        for name in include_str!("../tests/fixtures/old_library_names.txt").split_whitespace() {
            let stored = format!("lib:{name}");
            assert!(
                matches!(parse(&stored), Some(IconName::Library(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn an_unknown_name_stays_itself() {
        assert_eq!(parse("Nothing"), Some(IconName::Unknown("Nothing")));
        assert_eq!(parse("lib:nothing"), None);
    }
}
