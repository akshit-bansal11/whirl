//! Rules a config must pass before anything in it is shown or run.

use std::collections::HashSet;

use crate::config::{
    Action, Body, CONFIG_VERSION, Child, Config, MAX_CHILDREN, MAX_OPTIONS, SLOTS, SetDef, Slot,
};
use crate::icon_name;
use crate::keys;

const MODIFIERS: [&str; 6] = ["ctrl", "control", "alt", "shift", "super", "win"];

/// Checks every rule and returns all failures, each prefixed with its path.
pub fn validate(c: &Config) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let e = &mut errors;

    if c.version != CONFIG_VERSION {
        e.push(format!("version: must be {CONFIG_VERSION}"));
    }
    if !is_hotkey(&c.hotkey) {
        e.push("hotkey: must be Ctrl, Alt, Shift or Super plus a key".to_string());
    } else if is_editing_shortcut(&c.hotkey) {
        e.push(format!("hotkey: {EDITING}"));
    }
    if !(1..=8).contains(&c.sets.len()) {
        e.push("sets: must have 1 to 8 entries".to_string());
    }
    if c.apps.len() > 32 {
        e.push("apps: must have at most 32 entries".to_string());
    }

    let mut set_ids = HashSet::new();
    for (i, set) in c.sets.iter().enumerate() {
        check_set(e, &format!("sets[{i}]"), set, &mut set_ids);
    }
    check_set(e, "text", &c.text, &mut set_ids);

    let mut exes = HashSet::new();
    for (i, app) in c.apps.iter().enumerate() {
        let path = format!("apps[{i}]");
        if !is_program(&app.exe) || app.exe != app.exe.to_lowercase() {
            let ending = if cfg!(windows) { " ending in .exe" } else { "" };
            e.push(format!("{path}.exe: must be a lowercase name{ending}"));
        }
        if !exes.insert(app.exe.as_str()) {
            e.push(format!("{path}.exe: is used twice"));
        }
        check_set(e, &format!("{path}.set"), &app.set, &mut set_ids);
    }

    // Which keys exist is the converter's business; it reads a value that does not fit as its default.
    let scalar = |v: &serde_json::Value| {
        v.is_boolean() || v.is_number() || v.as_str().is_some_and(|s| s.chars().count() <= 500)
    };
    if c.convert.len() > 500 || !c.convert.iter().all(|(k, v)| k.len() <= 64 && scalar(v)) {
        e.push("convert: must hold at most 500 short yes-or-no, number or text values".to_string());
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn is_hotkey(hotkey: &str) -> bool {
    let is_modifier = |p: &str| MODIFIERS.iter().any(|m| p.eq_ignore_ascii_case(m));
    let parts: Vec<&str> = hotkey.split('+').collect();
    match parts.split_last() {
        Some((key, modifiers)) => {
            !key.is_empty()
                && !is_modifier(key)
                && !modifiers.is_empty()
                && modifiers.iter().all(|p| is_modifier(p))
        }
        None => false,
    }
}

pub const EDITING: &str = "That shortcut is used everywhere for editing. Pick another.";

/// Shift alone types capitals, and Ctrl with these letters edits text in every program.
pub fn is_editing_shortcut(hotkey: &str) -> bool {
    let parts: Vec<&str> = hotkey.split('+').collect();
    let Some((key, modifiers)) = parts.split_last() else {
        return false;
    };
    let only = |names: &[&str]| {
        modifiers
            .iter()
            .all(|m| names.iter().any(|name| m.eq_ignore_ascii_case(name)))
    };
    let key = key.to_ascii_lowercase();
    let letter = key.strip_prefix("key").unwrap_or(&key);
    only(&["shift"])
        || (only(&["ctrl", "control"]) && ["a", "c", "s", "v", "x", "y", "z"].contains(&letter))
}

/// Whether a program can be told by this name. Windows names programs by their .exe files; the
/// other systems have no such rule.
pub(crate) fn is_program(name: &str) -> bool {
    if cfg!(windows) {
        name.len() > ".exe".len() && name.ends_with(".exe")
    } else {
        !name.is_empty()
    }
}

fn check_set<'a>(e: &mut Vec<String>, path: &str, set: &'a SetDef, set_ids: &mut HashSet<&'a str>) {
    check_id(e, path, &set.id, set_ids);
    check_length(e, &format!("{path}.name"), &set.name, 24);
    if set.slots.len() > SLOTS {
        e.push(format!("{path}.slots: must have at most {SLOTS} entries"));
    }
    let mut ids = HashSet::new();
    for (i, slot) in set.slots.iter().enumerate() {
        check_slot(e, &format!("{path}.slots[{i}]"), slot, &mut ids);
    }
}

fn check_slot<'a>(e: &mut Vec<String>, path: &str, slot: &'a Slot, ids: &mut HashSet<&'a str>) {
    check_id(e, path, &slot.id, ids);
    check_face(e, path, &slot.label, &slot.icon);
    match &slot.body {
        Body::Action(action) => check_action(e, &format!("{path}.action"), action),
        Body::Ring(children) => {
            check_ring(e, &format!("{path}.ring"), children, MAX_CHILDREN);
        }
        Body::OpenWindows => {}
    }
}

/// A submenu, or with `most` at [`MAX_OPTIONS`] the third level behind one of its items.
fn check_ring(e: &mut Vec<String>, path: &str, children: &[Child], most: usize) {
    if !(1..=most).contains(&children.len()) {
        e.push(format!("{path}: must have 1 to {most} entries"));
    }
    let mut ids = HashSet::new();
    for (i, child) in children.iter().enumerate() {
        let path = format!("{path}[{i}]");
        check_id(e, &path, &child.id, &mut ids);
        check_face(e, &path, &child.label, &child.icon);
        match (&child.action, child.items.is_empty()) {
            (Some(action), true) => check_action(e, &format!("{path}.action"), action),
            (None, false) if most == MAX_CHILDREN => {
                check_ring(e, &format!("{path}.items"), &child.items, MAX_OPTIONS);
            }
            (_, false) if most == MAX_OPTIONS => e.push(format!(
                "{path}.items: an item on the third level cannot hold items of its own"
            )),
            _ => e.push(format!(
                "{path}: must have an action or 1 to {MAX_OPTIONS} items, and not both"
            )),
        }
    }
}

fn check_id<'a>(e: &mut Vec<String>, path: &str, id: &'a str, seen: &mut HashSet<&'a str>) {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if !(1..=32).contains(&id.len()) || !id.bytes().all(allowed) {
        e.push(format!("{path}.id: must be 1 to 32 of a-z, 0-9 or -"));
    }
    if !seen.insert(id) {
        e.push(format!("{path}.id: is used twice"));
    }
}

fn check_face(e: &mut Vec<String>, path: &str, label: &str, icon: &str) {
    check_length(e, &format!("{path}.label"), label, 10);
    if icon_name::parse(icon).is_none() {
        e.push(format!("{path}.icon: must be 1 to 40 letters or digits"));
    }
}

fn check_length(e: &mut Vec<String>, path: &str, value: &str, max: usize) {
    if !(1..=max).contains(&value.chars().count()) {
        e.push(format!("{path}: must be 1 to {max} characters"));
    }
}

/// A string that is handed to the shell.
fn check_command(e: &mut Vec<String>, path: &str, value: &str) {
    check_length(e, path, value, 2048);
    if value.chars().any(char::is_control) {
        e.push(format!("{path}: must not contain control characters"));
    }
}

fn check_action(e: &mut Vec<String>, path: &str, action: &Action) {
    match action {
        Action::Open { target } => check_command(e, &format!("{path}.target"), target),
        Action::Run { command } => check_command(e, &format!("{path}.command"), command),
        Action::Switch { exe } => {
            if !is_program(exe) || exe.contains(['\\', '/']) {
                let ending = if cfg!(windows) { " ending in .exe" } else { "" };
                e.push(format!("{path}.exe: must be a file name{ending}"));
            }
        }
        Action::Paste { text } => check_length(e, &format!("{path}.text"), text, 10_000),
        Action::Combo { steps } => {
            if !(2..=8).contains(&steps.len()) {
                e.push(format!("{path}.steps: must have 2 to 8 entries"));
            }
            for (i, step) in steps.iter().enumerate() {
                let path = format!("{path}.steps[{i}]");
                match step {
                    Action::Combo { .. } | Action::Convert { .. } | Action::Text { .. } => {
                        e.push(format!(
                            "{path}: must not be a combo, convert or text action"
                        ));
                    }
                    _ => check_action(e, &path, step),
                }
            }
        }
        Action::Keys { keys } => {
            if let Err(error) = keys::parse(keys) {
                e.push(format!("{path}.keys: {error}"));
            }
        }
        Action::System { .. } | Action::Snip | Action::Text { .. } | Action::Convert { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppWheel, ConvertSource, TextOp};
    use crate::defaults::defaults;

    fn errors(change: impl FnOnce(&mut Config)) -> Vec<String> {
        let mut config = defaults();
        change(&mut config);
        validate(&config).err().unwrap_or_default()
    }

    /// Slot 4 of the first default set holds a single action.
    fn action_errors(action: Action) -> Vec<String> {
        errors(|c| c.sets[0].slots[4].body = Body::Action(action))
    }

    fn slot(c: &mut Config, i: usize) -> &mut Slot {
        &mut c.sets[0].slots[i]
    }

    fn ring(c: &mut Config) -> &mut Vec<Child> {
        match &mut slot(c, 0).body {
            Body::Ring(children) => children,
            _ => panic!("default slot 0 is a ring"),
        }
    }

    #[test]
    fn the_third_level_holds_five_items_and_no_further_level() {
        let item = |id: usize| Child {
            id: format!("i{id}"),
            label: "Item".to_owned(),
            icon: "Circle".to_owned(),
            action: Some(open("x")),
            items: Vec::new(),
        };
        let under = |n: usize| {
            move |c: &mut Config| {
                let child = &mut ring(c)[0];
                child.action = None;
                child.items = (0..n).map(item).collect();
            }
        };
        assert!(errors(under(1)).is_empty());
        assert!(errors(under(5)).is_empty());
        assert_eq!(
            errors(under(6)),
            ["sets[0].slots[0].ring[0].items: must have 1 to 5 entries"]
        );
        assert_eq!(
            errors(under(0)),
            ["sets[0].slots[0].ring[0]: must have an action or 1 to 5 items, and not both"]
        );
        assert_eq!(
            errors(|c| ring(c)[0].items = vec![item(0)]),
            ["sets[0].slots[0].ring[0]: must have an action or 1 to 5 items, and not both"]
        );
        let deeper = errors(|c| {
            under(1)(c);
            let third = &mut ring(c)[0].items[0];
            third.action = None;
            third.items = vec![item(1)];
        });
        assert_eq!(
            deeper,
            ["sets[0].slots[0].ring[0].items[0].items: \
              an item on the third level cannot hold items of its own"]
        );
    }

    fn open(target: &str) -> Action {
        Action::Open {
            target: target.to_string(),
        }
    }

    #[test]
    fn convert_holds_only_short_single_values() {
        let with = |value: serde_json::Value| {
            errors(|c| {
                c.convert.insert("jpg.quality".to_string(), value);
            })
        };
        assert!(with(80.into()).is_empty());
        assert!(with("kept, though unknown".into()).is_empty());
        assert_eq!(with(serde_json::json!([1])).len(), 1);
        assert_eq!(with("x".repeat(501).into()).len(), 1);
    }

    #[test]
    fn version_must_be_current() {
        assert_eq!(errors(|c| c.version = 0), ["version: must be 1"]);
        assert_eq!(errors(|c| c.version = 2), ["version: must be 1"]);
    }

    #[test]
    fn hotkey_needs_a_modifier_and_a_key() {
        let bad = [
            "",
            "KeyQ",
            "Alt",
            "Alt+",
            "+KeyQ",
            "Alt++KeyQ",
            "Ctrl+Alt",
            "KeyQ+Alt",
            "Meta+KeyQ",
        ];
        for hotkey in bad {
            let found = errors(|c| c.hotkey = hotkey.to_string());
            assert_eq!(found.len(), 1, "{hotkey:?}");
        }
        for hotkey in ["ctrl+shift+Space", "SUPER+KeyA", "Win+Period", "Control+F5"] {
            assert!(
                errors(|c| c.hotkey = hotkey.to_string()).is_empty(),
                "{hotkey:?}"
            );
        }
    }

    #[test]
    fn editing_shortcuts_are_refused() {
        for hotkey in [
            "Shift+KeyQ",
            "shift+F1",
            "Ctrl+KeyC",
            "control+z",
            "CTRL+KeyY",
        ] {
            assert_eq!(
                errors(|c| c.hotkey = hotkey.to_string()),
                [format!("hotkey: {EDITING}")],
                "{hotkey:?}"
            );
        }
        for hotkey in ["Ctrl+Shift+KeyC", "Ctrl+Alt+KeyV", "Ctrl+KeyQ", "Alt+KeyZ"] {
            assert!(
                errors(|c| c.hotkey = hotkey.to_string()).is_empty(),
                "{hotkey:?}"
            );
        }
    }

    #[test]
    fn set_count_is_bounded() {
        assert_eq!(
            errors(|c| c.sets.clear()),
            ["sets: must have 1 to 8 entries"]
        );
        let found = errors(|c| {
            for i in 0..7 {
                let mut set = c.sets[0].clone();
                set.id = format!("extra{i}");
                c.sets.push(set);
            }
        });
        assert_eq!(found, ["sets: must have 1 to 8 entries"]);
    }

    #[test]
    fn set_ids_are_unique_across_sets_text_and_apps() {
        assert_eq!(
            errors(|c| c.sets[1].id = "everyday".to_string()),
            ["sets[1].id: is used twice"]
        );
        assert_eq!(
            errors(|c| c.text.id = "more".to_string()),
            ["text.id: is used twice"]
        );
        assert_eq!(
            errors(|c| c.apps[0].set.id = "text".to_string()),
            ["apps[0].set.id: is used twice"]
        );
    }

    #[test]
    fn set_id_has_a_limited_alphabet() {
        for id in ["", "A", "a b", "a_b", &"a".repeat(33)] {
            assert_eq!(
                errors(|c| c.sets[0].id = id.to_string()),
                ["sets[0].id: must be 1 to 32 of a-z, 0-9 or -"],
                "{id:?}"
            );
        }
    }

    #[test]
    fn set_name_length() {
        for name in ["", &"a".repeat(25)] {
            assert_eq!(
                errors(|c| c.text.name = name.to_string()),
                ["text.name: must be 1 to 24 characters"]
            );
        }
    }

    #[test]
    fn set_has_exactly_eight_slots() {
        assert!(errors(|c| c.sets[1].slots.clear()).is_empty());
        let ten = |c: &mut Config, n: usize| {
            let first = c.sets[1].slots[0].clone();
            c.sets[1].slots = (0..n)
                .map(|i| Slot {
                    id: format!("s{i}"),
                    ..first.clone()
                })
                .collect();
        };
        assert!(errors(|c| ten(c, 10)).is_empty());
        assert_eq!(
            errors(|c| ten(c, 11)),
            ["sets[1].slots: must have at most 10 entries"]
        );
    }

    #[test]
    fn slot_and_child_ids() {
        assert_eq!(
            errors(|c| slot(c, 1).id = "No".to_string()),
            ["sets[0].slots[1].id: must be 1 to 32 of a-z, 0-9 or -"]
        );
        assert_eq!(
            errors(|c| slot(c, 1).id = "apps".to_string()),
            ["sets[0].slots[1].id: is used twice"]
        );
        assert_eq!(
            errors(|c| ring(c)[0].id = "No".to_string()),
            ["sets[0].slots[0].ring[0].id: must be 1 to 32 of a-z, 0-9 or -"]
        );
        assert_eq!(
            errors(|c| ring(c)[1].id = "notepad".to_string()),
            ["sets[0].slots[0].ring[1].id: is used twice"]
        );
    }

    #[test]
    fn label_length() {
        for label in ["", "elevenchars"] {
            assert_eq!(
                errors(|c| slot(c, 2).label = label.to_string()),
                ["sets[0].slots[2].label: must be 1 to 10 characters"]
            );
            assert_eq!(
                errors(|c| ring(c)[0].label = label.to_string()),
                ["sets[0].slots[0].ring[0].label: must be 1 to 10 characters"]
            );
        }
        // Characters, not bytes.
        assert!(errors(|c| slot(c, 2).label = "é".repeat(10)).is_empty());
    }

    #[test]
    fn icon_is_a_name() {
        for icon in ["", "a-b", "../x", &"a".repeat(41)] {
            assert_eq!(
                errors(|c| slot(c, 2).icon = icon.to_string()),
                ["sets[0].slots[2].icon: must be 1 to 40 letters or digits"],
                "{icon:?}"
            );
        }
    }

    #[test]
    fn stored_icons_are_exact() {
        for icon in ["own:0123456789abcdef", "lib:bell", "lib:battery-charging"] {
            assert!(
                errors(|c| slot(c, 2).icon = icon.to_string()).is_empty(),
                "{icon}"
            );
        }
        for icon in [
            "own:0123456789abcde",
            "own:0123456789ABCDEF",
            "own:../../../../../ab",
            "lib:nothing",
            "lib:",
            "web:bell",
        ] {
            assert_eq!(
                errors(|c| slot(c, 2).icon = icon.to_string()).len(),
                1,
                "{icon}"
            );
        }
    }

    #[test]
    fn ring_size() {
        let expected = ["sets[0].slots[0].ring: must have 1 to 10 entries"];
        assert_eq!(errors(|c| ring(c).clear()), expected);
        let found = errors(|c| {
            for i in 0..10 {
                let mut child = ring(c)[0].clone();
                child.id = format!("extra{i}");
                ring(c).push(child);
            }
        });
        assert_eq!(found, expected);
    }

    #[test]
    fn child_actions_are_checked() {
        assert_eq!(
            errors(|c| ring(c)[0].action = Some(open(""))),
            ["sets[0].slots[0].ring[0].action.target: must be 1 to 2048 characters"]
        );
    }

    #[test]
    fn open_target_and_run_command() {
        for bad in ["", &"a".repeat(2049)] {
            assert_eq!(
                action_errors(open(bad)),
                ["sets[0].slots[4].action.target: must be 1 to 2048 characters"]
            );
            assert_eq!(
                action_errors(Action::Run {
                    command: bad.to_string()
                }),
                ["sets[0].slots[4].action.command: must be 1 to 2048 characters"]
            );
        }
        for bad in ["a\nb", "a\0", "a\tb", "a\u{7f}"] {
            assert_eq!(
                action_errors(open(bad)),
                ["sets[0].slots[4].action.target: must not contain control characters"]
            );
            assert_eq!(
                action_errors(Action::Run {
                    command: bad.to_string()
                }),
                ["sets[0].slots[4].action.command: must not contain control characters"]
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn switch_exe_is_a_file_name() {
        for exe in ["", ".exe", "code", "code.bat", r"c:\code.exe", "a/code.exe"] {
            assert_eq!(
                action_errors(Action::Switch {
                    exe: exe.to_string()
                }),
                ["sets[0].slots[4].action.exe: must be a file name ending in .exe"],
                "{exe:?}"
            );
        }
    }

    #[test]
    fn paste_text_length() {
        for text in [String::new(), "a".repeat(10_001)] {
            assert_eq!(
                action_errors(Action::Paste { text }),
                ["sets[0].slots[4].action.text: must be 1 to 10000 characters"]
            );
        }
    }

    #[test]
    fn keys_must_parse() {
        let keys = "Foo+A".to_string();
        assert_eq!(
            action_errors(Action::Keys { keys }),
            ["sets[0].slots[4].action.keys: unknown modifier \"Foo\""]
        );
    }

    #[test]
    fn combo_step_count() {
        for n in [0, 1, 9] {
            assert_eq!(
                action_errors(Action::Combo {
                    steps: vec![Action::Snip; n]
                }),
                ["sets[0].slots[4].action.steps: must have 2 to 8 entries"],
                "{n}"
            );
        }
    }

    #[test]
    fn combo_rejects_combo_convert_and_text() {
        let banned = [
            Action::Combo {
                steps: vec![Action::Snip, Action::Snip],
            },
            Action::Convert {
                source: ConvertSource::Pick,
            },
            Action::Text { op: TextOp::Copy },
        ];
        for step in banned {
            assert_eq!(
                action_errors(Action::Combo {
                    steps: vec![Action::Snip, step]
                }),
                ["sets[0].slots[4].action.steps[1]: must not be a combo, convert or text action"]
            );
        }
    }

    #[test]
    fn combo_steps_are_checked() {
        assert_eq!(
            action_errors(Action::Combo {
                steps: vec![Action::Snip, open("")]
            }),
            ["sets[0].slots[4].action.steps[1].target: must be 1 to 2048 characters"]
        );
    }

    #[test]
    fn app_count_is_bounded() {
        let found = errors(|c| {
            for i in 0..32 {
                let mut set = c.apps[0].set.clone();
                set.id = format!("app{i}");
                c.apps.push(AppWheel {
                    exe: format!("app{i}.exe"),
                    set,
                });
            }
        });
        assert_eq!(found, ["apps: must have at most 32 entries"]);
    }

    #[test]
    #[cfg(windows)]
    fn app_exe_is_lowercase_and_ends_in_exe() {
        for exe in ["", ".exe", "Code.exe", "code.EXE", "code"] {
            assert_eq!(
                errors(|c| c.apps[0].exe = exe.to_string()),
                ["apps[0].exe: must be a lowercase name ending in .exe"],
                "{exe:?}"
            );
        }
    }

    #[test]
    fn app_exe_is_unique() {
        let found = errors(|c| {
            let mut app = c.apps[0].clone();
            app.set.id = "again".to_string();
            c.apps.push(app);
        });
        assert_eq!(found, ["apps[1].exe: is used twice"]);
    }
}
