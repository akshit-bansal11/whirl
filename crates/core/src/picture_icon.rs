//! Items that show a picture instead of a built-in icon: an app's own icon, a website's, or a
//! file the user picked. The item's `icon` field holds `auto:` or `pic:` and 16 hex digits.

use crate::config::{Action, Body, Config, SetDef};
use crate::defaults::defaults;
use crate::icon_name::{self, IconName};

/// The switch in the general settings, stored as `siteIcons`.
pub const SITE_ICONS_LABEL: &str = "Get website icons from the site";

/// The 16 hex digits of a picture name.
pub fn id(icon: &str) -> Option<&str> {
    match icon_name::parse(icon) {
        Some(IconName::Picture(id)) => Some(id),
        _ => None,
    }
}

/// What an item's picture is taken from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// The target of an Open action or the exe of a Switch action.
    App(String),
    Site(String),
}

impl What {
    pub fn of(action: &Action) -> Option<What> {
        match action {
            Action::Open { target } => {
                let start = target.trim().to_ascii_lowercase();
                let web = ["http://", "https://", "www."];
                Some(if web.iter().any(|w| start.starts_with(w)) {
                    What::Site(target.clone())
                } else {
                    What::App(target.clone())
                })
            }
            Action::Switch { exe } => Some(What::App(exe.clone())),
            _ => None,
        }
    }

    /// The line `whirl-convert item-icon` reads.
    pub fn request(&self) -> String {
        let (key, value) = match self {
            What::App(target) => ("app", target),
            What::Site(address) => ("site", address),
        };
        // A string always becomes JSON.
        let value = serde_json::to_string(value).unwrap_or_default();
        format!("{{\"{key}\":{value}}}\n")
    }
}

/// The icon the wheel is told to draw. A picture carries the built-in icon that stands in when its
/// file is missing or damaged.
pub(crate) fn shown(icon: &str, action: Option<&Action>) -> String {
    if id(icon).is_none() {
        return icon.to_owned();
    }
    match action.and_then(What::of) {
        Some(What::Site(_)) => format!("{icon}|lib:globe"),
        _ => format!("{icon}|lib:app-window"),
    }
}

fn sets(config: &Config) -> Vec<&SetDef> {
    let mut sets: Vec<&SetDef> = config.sets.iter().collect();
    sets.push(&config.text);
    for app in &config.apps {
        sets.push(&app.set);
    }
    sets
}

/// Every item that runs an action, with its icon.
fn items(config: &Config) -> Vec<(&str, &Action)> {
    let mut items = Vec::new();
    for set in sets(config) {
        for slot in &set.slots {
            match &slot.body {
                Body::Action(action) => items.push((slot.icon.as_str(), action)),
                Body::Ring(children) => {
                    for child in children
                        .iter()
                        .flat_map(|c| [c].into_iter().chain(&c.items))
                    {
                        if let Some(action) = &child.action {
                            items.push((child.icon.as_str(), action));
                        }
                    }
                }
                Body::OpenWindows => {}
            }
        }
    }
    items
}

/// The ids of all pictures the config uses, on items and on rings.
pub fn used(config: &Config) -> Vec<&str> {
    let mut used = Vec::new();
    // Every icon on every level, whether the item runs, opens more, or both.
    for slot in sets(config).into_iter().flat_map(|set| &set.slots) {
        used.extend(id(&slot.icon));
        if let Body::Ring(children) = &slot.body {
            for child in children
                .iter()
                .flat_map(|c| [c].into_iter().chain(&c.items))
            {
                used.extend(id(&child.icon));
            }
        }
    }
    used
}

/// Apps that still have exactly the icon Whirl shipped for that item, or only the plain circle,
/// each with that icon.
pub fn shipped_apps(config: &Config) -> Vec<(What, String)> {
    let shipped = defaults();
    let shipped = items(&shipped);
    let mut found = Vec::new();
    for (icon, action) in items(config) {
        let Some(What::App(name)) = What::of(action) else {
            continue;
        };
        let target = name.to_ascii_lowercase();
        // A program, not a folder, a document or a settings page.
        let program = matches!(action, Action::Switch { .. })
            || target.starts_with("shell:appsfolder\\")
            || [".exe", ".lnk"].iter().any(|end| target.ends_with(end));
        let stored = icon_name::current(icon);
        let untouched = stored == "lib:circle"
            || shipped
                .iter()
                .any(|(their, a)| *a == action && icon_name::current(their) == stored);
        let entry = (What::App(name), icon.to_owned());
        if program && untouched && !found.contains(&entry) {
            found.push(entry);
        }
    }
    found
}

/// Website items that have no icon of their own yet. The settings window asks for these when it
/// is opened.
pub fn websites_without_icon(config: &Config) -> Vec<(What, String)> {
    let mut found = Vec::new();
    for (icon, action) in items(config) {
        if matches!(icon_name::current(icon), "lib:circle" | "lib:globe")
            && let Some(what @ What::Site(_)) = What::of(action)
            && !found.contains(&(what.clone(), icon.to_owned()))
        {
            found.push((what, icon.to_owned()));
        }
    }
    found
}

/// Gives `new` to every item that still targets `what` and still has the icon `old`, so a result
/// for a target or an icon that changed meanwhile is dropped. True when something changed.
pub fn set_icon(config: &mut Config, what: &What, old: &str, new: &str) -> bool {
    let mut changed = false;
    let mut swap = |icon: &mut String, action: &Action| {
        if icon == old && What::of(action).as_ref() == Some(what) {
            new.clone_into(icon);
            changed = true;
        }
    };
    let mut sets: Vec<&mut SetDef> = config.sets.iter_mut().collect();
    sets.push(&mut config.text);
    for app in &mut config.apps {
        sets.push(&mut app.set);
    }
    for set in sets {
        for slot in &mut set.slots {
            match &mut slot.body {
                Body::Action(action) => swap(&mut slot.icon, action),
                Body::Ring(children) => {
                    for child in children {
                        if let Some(action) = &child.action {
                            swap(&mut child.icon, action);
                        }
                        for child in &mut child.items {
                            if let Some(action) = &child.action {
                                swap(&mut child.icon, action);
                            }
                        }
                    }
                }
                Body::OpenWindows => {}
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Child;
    use crate::validate::validate;

    const NAME: &str = "auto:0123456789abcdef";

    #[test]
    fn only_exact_picture_names_are_accepted() {
        assert_eq!(id(NAME), Some("0123456789abcdef"));
        assert_eq!(id("pic:0123456789abcdef"), Some("0123456789abcdef"));
        for bad in [
            "auto:0123456789abcde",
            "auto:0123456789abcdef0",
            "auto:0123456789ABCDEF",
            "auto:../../../windows",
            "web:0123456789abcdef",
            "auto:",
        ] {
            assert_eq!(id(bad), None, "{bad}");
            let mut config = defaults();
            config.sets[0].slots[0].icon = bad.to_owned();
            assert!(validate(&config).is_err(), "{bad}");
        }
        let mut config = defaults();
        config.sets[0].slots[0].icon = NAME.to_owned();
        assert_eq!(validate(&config), Ok(()));
        assert_eq!(used(&config), ["0123456789abcdef"]);
    }

    #[test]
    fn pictures_on_a_third_level_and_on_its_parent_are_used() {
        let item = |icon: &str, items| Child {
            id: "c".to_owned(),
            label: "c".to_owned(),
            icon: icon.to_owned(),
            action: None,
            items,
        };
        let third = item("pic:00000000000000bb", Vec::new());
        let parent = item("pic:00000000000000aa", vec![third]);
        let mut config = defaults();
        config.sets[0].slots[0].body = Body::Ring(vec![parent]);
        assert_eq!(used(&config), ["00000000000000aa", "00000000000000bb"]);
    }

    #[test]
    fn a_website_is_told_from_an_app() {
        let open = |target: &str| {
            What::of(&Action::Open {
                target: target.into(),
            })
        };
        for site in ["https://a.example", "HTTP://a.example", "www.a.example"] {
            assert_eq!(open(site), Some(What::Site(site.into())));
        }
        for app in ["notepad.exe", "shell:Downloads", "ms-settings:"] {
            assert_eq!(open(app), Some(What::App(app.into())));
        }
        assert_eq!(What::of(&Action::Snip), None);
    }

    #[test]
    fn the_upgrade_takes_shipped_apps_and_leaves_chosen_icons() {
        let mut config = defaults();
        let apps: Vec<_> = shipped_apps(&config);
        let names: Vec<_> = apps.iter().map(|(w, _)| w.request()).collect();
        assert_eq!(
            names,
            [
                "notepad.exe",
                "calc.exe",
                "powershell.exe",
                "taskmgr.exe",
                "explorer.exe"
            ]
            .map(|app| format!("{{\"app\":\"{app}\"}}\n"))
        );
        // The user picked another icon for Notepad.
        let Body::Ring(children) = &mut config.sets[0].slots[0].body else {
            panic!("a ring")
        };
        children[0].icon = "Star".into();
        assert_eq!(shipped_apps(&config).len(), 4);
        let notepad = What::App("notepad.exe".into());
        assert!(!set_icon(&mut config, &notepad, "lib:sticky-note", NAME));
        let calc = What::App("calc.exe".into());
        assert!(set_icon(&mut config, &calc, "lib:calculator", NAME));
        assert_eq!(shipped_apps(&config).len(), 3);
        // The plain circle is no choice: such an app is upgraded too, a folder is not.
        for (at, target) in [(1, "C:\\x\\a.exe"), (2, "shell:Downloads")] {
            let slot = &mut config.sets[1].slots[at];
            slot.icon = "Circle".into();
            slot.body = Body::Action(Action::Open {
                target: target.into(),
            });
        }
        let circles = shipped_apps(&config);
        assert_eq!(circles.len(), 4);
        assert!(circles.contains(&(What::App("C:\\x\\a.exe".into()), "Circle".into())));
        // A result for a target nothing has any more is dropped.
        let gone = What::App("gone.exe".into());
        assert!(!set_icon(&mut config, &gone, "Circle", NAME));
    }

    #[test]
    fn the_shipped_menu_has_no_website() {
        let config = defaults();
        assert!(websites_without_icon(&config).is_empty());
        assert!(
            items(&config)
                .iter()
                .all(|(_, a)| !matches!(What::of(a), Some(What::Site(_))))
        );
    }

    #[test]
    fn a_picture_carries_its_stand_in() {
        let site = Action::Open {
            target: "https://a.example".into(),
        };
        assert_eq!(shown(NAME, Some(&site)), format!("{NAME}|lib:globe"));
        assert_eq!(shown(NAME, None), format!("{NAME}|lib:app-window"));
        assert_eq!(shown("Globe", Some(&site)), "Globe");
    }

    #[test]
    fn the_website_switch_is_on_and_only_written_when_off() {
        let mut config = defaults();
        assert!(config.site_icons);
        assert!(
            !serde_json::to_string(&config)
                .unwrap()
                .contains("siteIcons")
        );
        config.site_icons = false;
        let written = serde_json::to_string(&config).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&written).unwrap(), config);
    }
}
