//! What the window shows for a state and what each edit does to it. No window code.

use std::borrow::Cow;

use serde_json::Value as Json;
use whirl_core::config::{Action, Body, Config, Slot};
use whirl_core::convert::{Setting, SettingInput};
use whirl_core::editor::{self, ActionAt, Editor};
use whirl_core::validate::{EDITING, is_editing_shortcut};

use crate::settings::AppChoice;

/// A control that holds a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Shortcut,
    Autostart,
    SlotType,
    SlotLabel,
    SlotIcon,
    ChildLabel(usize),
    ChildIcon(usize),
    Kind(ActionAt),
    /// The one line of text an action has.
    Value(ActionAt),
    /// The list of installed apps under an `open` target.
    App(ActionAt),
    /// The one choice a system, text or convert action has.
    Pick(ActionAt),
    /// A converter option, by its place in the list.
    Convert(usize),
}

/// A button of the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    ChildUp(usize),
    ChildDown(usize),
    ChildRemove(usize),
    AddChild,
    StepUp(ActionAt),
    StepDown(ActionAt),
    StepRemove(ActionAt),
    AddStep(ActionAt),
    Reset,
    ResetYes,
    ResetNo,
    Retry,
}

/// One control, top to bottom. This order is also the Tab order.
/// No `Debug`: the values are what the user typed, which is never printed or logged.
#[derive(PartialEq)]
pub enum Item {
    Heading(String),
    /// Names the control after it, also for screen readers.
    Label(Cow<'static, str>),
    Edit {
        field: Field,
        value: String,
        /// The most characters that can be typed. 0 is no limit.
        limit: usize,
        lines: u32,
    },
    Choice {
        field: Field,
        names: Vec<String>,
        selected: Option<usize>,
    },
    Check {
        field: Field,
        text: Cow<'static, str>,
        on: bool,
    },
    Button {
        cmd: Cmd,
        text: String,
        enabled: bool,
    },
    Hint(String),
    Error(String),
}

impl Item {
    /// Two lists with the same keys differ only in values, so their controls can stay.
    pub fn key(&self) -> (u8, Option<Field>, Option<Cmd>) {
        match self {
            Self::Heading(_) => (0, None, None),
            Self::Label(_) => (1, None, None),
            Self::Edit { field, .. } => (2, Some(*field), None),
            Self::Choice { field, .. } => (3, Some(*field), None),
            Self::Check { field, .. } => (4, Some(*field), None),
            Self::Button { cmd, .. } => (5, None, Some(*cmd)),
            Self::Hint(_) => (6, None, None),
            Self::Error(_) => (7, None, None),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab {
    #[default]
    Wheels,
    General,
    Converter,
}

/// No `Debug`, for the same reason as [`Item`].
pub enum Value {
    Text(String),
    Index(usize),
}

/// Everything the window shows.
pub struct Model {
    pub editor: Editor,
    pub tab: Tab,
    pub wheel: String,
    pub slot: usize,
    pub apps: Vec<AppChoice>,
    pub autostart: bool,
    pub autostart_error: Option<String>,
    /// What the Converter tab shows. `None` until the converter has answered.
    pub options: Option<Result<Vec<Setting>, String>>,
    pub shortcut_refused: bool,
    pub confirm_reset: bool,
    /// Why the last save was refused.
    pub errors: Vec<String>,
}

impl Model {
    pub fn new(config: Config) -> Self {
        let wheel = config.sets.first().unwrap_or(&config.text).id.clone();
        Self {
            editor: Editor::new(config),
            tab: Tab::default(),
            wheel,
            slot: 0,
            apps: Vec::new(),
            autostart: false,
            autostart_error: None,
            options: None,
            shortcut_refused: false,
            confirm_reset: false,
            errors: Vec::new(),
        }
    }

    pub fn config(&self) -> &Config {
        self.editor.draft()
    }

    /// Selects the first set again when the selected wheel is gone.
    pub fn settle(&mut self) {
        let config = self.editor.draft();
        if editor::find_wheel(config, &self.wheel).is_none() {
            self.wheel
                .clone_from(&config.sets.first().unwrap_or(&config.text).id);
        }
    }

    /// Where the validation reports the selected wheel.
    fn wheel_path(&self) -> String {
        let c = self.config();
        if let Some(i) = c.sets.iter().position(|set| set.id == self.wheel) {
            format!("sets[{i}]")
        } else if let Some(i) = c.apps.iter().position(|app| app.set.id == self.wheel) {
            format!("apps[{i}].set")
        } else {
            "text".to_owned()
        }
    }

    /// The first error of the field the validation calls `path`, without the path.
    pub fn error_at(&self, path: &str) -> Option<String> {
        self.errors.iter().find_map(|error| {
            let (at, text) = error.split_once(": ")?;
            (at == path).then(|| text.to_owned())
        })
    }

    /// Errors of one action: its own and its parts, not those of its steps.
    fn action_error(&self, path: &str) -> Option<String> {
        self.errors.iter().find_map(|error| {
            let (at, text) = error.split_once(": ")?;
            let rest = at.strip_prefix(path)?;
            let own = rest.is_empty() || (rest.starts_with('.') && !rest.starts_with(".steps["));
            own.then(|| text.to_owned())
        })
    }

    pub fn name_error(&self) -> Option<String> {
        self.error_at(&format!("{}.name", self.wheel_path()))
    }
}

fn push_error(out: &mut Vec<Item>, error: Option<String>) {
    if let Some(error) = error {
        out.push(Item::Error(error));
    }
}

fn button(cmd: Cmd, text: impl Into<String>, enabled: bool) -> Item {
    Item::Button {
        cmd,
        text: text.into(),
        enabled,
    }
}

fn choice<T: PartialEq>(field: Field, options: &[(T, &str)], current: &T) -> Item {
    Item::Choice {
        field,
        names: options.iter().map(|(_, name)| (*name).to_owned()).collect(),
        selected: options.iter().position(|(value, _)| value == current),
    }
}

fn line(field: Field, value: &str) -> Item {
    Item::Edit {
        field,
        value: value.to_owned(),
        limit: 0,
        lines: 1,
    }
}

/// The names of the icons, with the current one first when it is not one of them.
fn icons(current: &str) -> Vec<&str> {
    let known = editor::ICON_NAMES.contains(&current);
    (!known)
        .then_some(current)
        .into_iter()
        .chain(editor::ICON_NAMES)
        .collect()
}

fn face(
    out: &mut Vec<Item>,
    model: &Model,
    path: &str,
    (label, icon): (&str, &str),
    (label_field, icon_field): (Field, Field),
) {
    out.push(Item::Label("Label".into()));
    out.push(Item::Edit {
        field: label_field,
        value: label.to_owned(),
        limit: 10,
        lines: 1,
    });
    push_error(out, model.error_at(&format!("{path}.label")));
    let names = icons(icon);
    out.push(Item::Label("Icon".into()));
    out.push(Item::Choice {
        field: icon_field,
        selected: names.iter().position(|name| *name == icon),
        names: names.into_iter().map(editor::icon_label).collect(),
    });
    push_error(out, model.error_at(&format!("{path}.icon")));
}

fn action_items(out: &mut Vec<Item>, model: &Model, action: &Action, at: ActionAt, path: &str) {
    let kind = editor::kind_of(action);
    out.push(Item::Label("Action".into()));
    out.push(choice(
        Field::Kind(at),
        &editor::kind_options(kind, at.step.is_some()),
        &kind,
    ));
    let mut text = |label: &'static str, value: &str| {
        out.push(Item::Label(label.into()));
        out.push(line(Field::Value(at), value));
    };
    match action {
        Action::Open { target } => {
            text("Target", target);
            let mut names = vec!["Choose an app".to_owned()];
            names.extend(model.apps.iter().map(|app| app.name.clone()));
            let found = model.apps.iter().position(|app| app.target == *target);
            out.push(Item::Label("App".into()));
            out.push(Item::Choice {
                field: Field::App(at),
                names,
                selected: Some(found.map_or(0, |i| i + 1)),
            });
        }
        Action::Run { command } => text("Command", command),
        Action::Keys { keys } => text("Keys", keys),
        Action::Switch { exe } => text("Program", exe),
        Action::Paste { text } => {
            out.push(Item::Label("Text".into()));
            out.push(Item::Edit {
                field: Field::Value(at),
                value: text.clone(),
                limit: 0,
                lines: 3,
            });
        }
        Action::System { command } => {
            out.push(Item::Label("System command".into()));
            out.push(choice(Field::Pick(at), &editor::SYSTEM_COMMANDS, command));
        }
        Action::Text { op } => {
            out.push(Item::Label("Operation".into()));
            out.push(choice(Field::Pick(at), &editor::TEXT_OPS, op));
        }
        Action::Convert { source } => {
            out.push(Item::Label("Source".into()));
            out.push(choice(Field::Pick(at), &editor::CONVERT_SOURCES, source));
        }
        Action::Snip | Action::Combo { .. } => {}
    }
    push_error(out, model.action_error(path));
    let Action::Combo { steps } = action else {
        return;
    };
    for (i, step) in steps.iter().enumerate() {
        let number = i + 1;
        let here = ActionAt {
            step: Some(i),
            ..at
        };
        out.push(Item::Heading(format!("Step {number}")));
        out.push(button(
            Cmd::StepUp(here),
            format!("Move step {number} up"),
            i > 0,
        ));
        out.push(button(
            Cmd::StepDown(here),
            format!("Move step {number} down"),
            i + 1 < steps.len(),
        ));
        out.push(button(
            Cmd::StepRemove(here),
            format!("Remove step {number}"),
            steps.len() > editor::MIN_STEPS,
        ));
        // A step is never a combo itself, even if a hand-edited file says so.
        if here.step.is_some() && !matches!(step, Action::Combo { .. }) {
            action_items(out, model, step, here, &format!("{path}.steps[{i}]"));
        }
    }
    out.push(button(
        Cmd::AddStep(at),
        "Add step",
        steps.len() < editor::MAX_STEPS,
    ));
}

fn slot_items(model: &Model) -> Vec<Item> {
    let slot = editor::slot(model.config(), &model.wheel, model.slot);
    let path = format!("{}.slots[{}]", model.wheel_path(), model.slot);
    let mut out = vec![
        Item::Heading(format!("Slot {}", model.slot + 1)),
        Item::Label("Type".into()),
        choice(
            Field::SlotType,
            &editor::SLOT_TYPES,
            &editor::slot_type(slot),
        ),
    ];
    let Some(Slot {
        label, icon, body, ..
    }) = slot
    else {
        return out;
    };
    let fields = (Field::SlotLabel, Field::SlotIcon);
    face(&mut out, model, &path, (label, icon), fields);
    match body {
        Body::Action(action) => {
            let at = ActionAt::default();
            action_items(&mut out, model, action, at, &format!("{path}.action"));
        }
        Body::Ring(children) => {
            for (i, child) in children.iter().enumerate() {
                let trimmed = child.label.trim();
                let name = if trimmed.is_empty() {
                    format!("item {}", i + 1)
                } else {
                    trimmed.to_owned()
                };
                let path = format!("{path}.ring[{i}]");
                out.push(Item::Heading(name.clone()));
                out.push(button(Cmd::ChildUp(i), format!("Move {name} up"), i > 0));
                out.push(button(
                    Cmd::ChildDown(i),
                    format!("Move {name} down"),
                    i + 1 < children.len(),
                ));
                out.push(button(
                    Cmd::ChildRemove(i),
                    format!("Remove {name}"),
                    children.len() > 1,
                ));
                let fields = (Field::ChildLabel(i), Field::ChildIcon(i));
                face(&mut out, model, &path, (&child.label, &child.icon), fields);
                let at = ActionAt {
                    child: Some(i),
                    step: None,
                };
                action_items(
                    &mut out,
                    model,
                    &child.action,
                    at,
                    &format!("{path}.action"),
                );
            }
            out.push(button(
                Cmd::AddChild,
                "Add item",
                children.len() < editor::MAX_CHILDREN,
            ));
        }
        Body::OpenWindows => out.push(Item::Hint(
            "Lists open application windows when activated.".to_owned(),
        )),
    }
    out
}

fn general_items(model: &Model) -> Vec<Item> {
    let mut out = vec![
        Item::Label("Shortcut".into()),
        line(
            Field::Shortcut,
            &editor::shortcut_label(&model.config().hotkey),
        ),
        Item::Hint("Press a modifier with a key to set it, or Escape to leave.".to_owned()),
    ];
    if model.shortcut_refused {
        out.push(Item::Error(EDITING.to_owned()));
    }
    push_error(&mut out, model.error_at("hotkey"));
    out.push(Item::Check {
        field: Field::Autostart,
        text: "Start with Windows".into(),
        on: model.autostart,
    });
    push_error(&mut out, model.autostart_error.clone());
    if model.confirm_reset {
        out.push(Item::Hint(
            "Reset all wheels and shortcuts to their default settings? You can undo this change."
                .to_owned(),
        ));
        out.push(button(Cmd::ResetYes, "Reset", true));
        out.push(button(Cmd::ResetNo, "Cancel", true));
    } else {
        out.push(button(Cmd::Reset, "Reset to defaults", true));
    }
    out
}

/// One control for each option the converter lists, under its group's heading.
fn converter_items(model: &Model) -> Vec<Item> {
    let options = match &model.options {
        None => return vec![Item::Hint("Reading the options".to_owned())],
        Some(Err(error)) => return vec![Item::Error(error.clone())],
        Some(Ok(options)) => options,
    };
    let mut out = Vec::new();
    let mut group = "";
    for (i, option) in options.iter().enumerate() {
        if option.group != group {
            group = &option.group;
            out.push(Item::Heading(group.to_owned()));
        }
        let field = Field::Convert(i);
        let stored = model.config().convert.get(&option.key);
        // Two groups may have options of one name: a screen reader is told the group too.
        let label = format!("{group}: {}", option.label);
        match &option.input {
            SettingInput::Choice { choices, default } => {
                let value = stored.and_then(Json::as_str).unwrap_or(default);
                out.push(Item::Label(label.into()));
                out.push(Item::Choice {
                    field,
                    names: choices.iter().map(|(_, name)| name.clone()).collect(),
                    selected: choices
                        .iter()
                        .position(|(v, _)| v == value)
                        .or_else(|| choices.iter().position(|(v, _)| v == default)),
                });
            }
            SettingInput::Number { min, max, default } => {
                let value = stored.map_or_else(
                    || default.to_string(),
                    |v| v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                );
                let fits = value.is_empty()
                    || value.parse().is_ok_and(|n: i64| (*min..=*max).contains(&n));
                out.push(Item::Label(format!("{label} ({min} to {max})").into()));
                out.push(Item::Edit {
                    field,
                    value,
                    limit: 12,
                    lines: 1,
                });
                if !fits {
                    out.push(Item::Error(format!("Use a number from {min} to {max}")));
                }
            }
            SettingInput::Toggle { default } => out.push(Item::Check {
                field,
                text: label.into(),
                on: stored.and_then(Json::as_bool).unwrap_or(*default),
            }),
            SettingInput::Text { max, default } => {
                out.push(Item::Label(label.into()));
                out.push(Item::Edit {
                    field,
                    value: stored.and_then(Json::as_str).unwrap_or(default).to_owned(),
                    limit: *max,
                    lines: 1,
                });
            }
        }
    }
    out
}

/// Stores a converter option. The default is not stored, so a later default still applies.
fn change_option(model: &mut Model, at: usize, value: Value, tag: Option<&str>) {
    let Some(Ok(options)) = &model.options else {
        return;
    };
    let Some(option) = options.get(at) else {
        return;
    };
    let new = match (&option.input, value) {
        (SettingInput::Choice { choices, default }, Value::Index(i)) => match choices.get(i) {
            Some((v, _)) => (v != default).then(|| Json::from(v.as_str())),
            None => return,
        },
        (SettingInput::Toggle { default }, Value::Index(i)) => {
            ((i == 1) != *default).then(|| Json::from(i == 1))
        }
        (SettingInput::Number { default, .. }, Value::Text(text)) => match text.parse::<i64>() {
            Ok(n) => (n != *default).then(|| Json::from(n)),
            // Kept as typed, so that the box is not rewritten under the person's hands.
            Err(_) => Some(Json::from(text)),
        },
        (SettingInput::Text { default, .. }, Value::Text(text)) => {
            (text != *default).then(|| Json::from(text))
        }
        _ => return,
    };
    let key = option.key.clone();
    model.editor.apply(tag, |c| match new {
        Some(new) => {
            c.convert.insert(key, new);
        }
        None => {
            c.convert.remove(&key);
        }
    });
}

/// The scrolling part of the window for the open tab.
pub fn items(model: &Model) -> Vec<Item> {
    match model.tab {
        Tab::Wheels => slot_items(model),
        Tab::General => general_items(model),
        Tab::Converter => converter_items(model),
    }
}

/// Applies a typed or picked value. `Autostart` is the app's, not the config's.
pub fn change(model: &mut Model, field: Field, value: Value) {
    let (wheel, index) = (model.wheel.clone(), model.slot);
    let tag = match (&field, &value) {
        (_, Value::Index(_)) => None,
        _ => Some(format!("{wheel}:{index}:{field:?}")),
    };
    if let Field::Convert(at) = field {
        change_option(model, at, value, tag.as_deref());
        return;
    }
    let apps = &model.apps;
    model.editor.apply(tag.as_deref(), |c| {
        if let (Field::SlotType, Value::Index(i)) = (field, &value) {
            if let Some((wanted, _)) = editor::SLOT_TYPES.get(*i) {
                editor::set_slot_type(c, &wheel, index, *wanted);
            }
            return;
        }
        let Some(slot) = editor::slot_mut(c, &wheel, index) else {
            return;
        };
        match (field, value) {
            (Field::SlotLabel, Value::Text(text)) => slot.label = text,
            (Field::SlotIcon, Value::Index(i)) => {
                let name = icons(&slot.icon).get(i).map(|s| (*s).to_owned());
                if let Some(name) = name {
                    slot.icon = name;
                }
            }
            (Field::ChildLabel(child), Value::Text(text)) => {
                if let Body::Ring(children) = &mut slot.body
                    && let Some(child) = children.get_mut(child)
                {
                    child.label = text;
                }
            }
            (Field::ChildIcon(child), Value::Index(i)) => {
                if let Body::Ring(children) = &mut slot.body
                    && let Some(child) = children.get_mut(child)
                {
                    let name = icons(&child.icon).get(i).map(|s| (*s).to_owned());
                    if let Some(name) = name {
                        child.icon = name;
                    }
                }
            }
            (Field::Kind(at), Value::Index(i)) => {
                if let Some(action) = editor::action_mut(slot, at) {
                    let current = editor::kind_of(action);
                    let options = editor::kind_options(current, at.step.is_some());
                    if let Some(&(kind, _)) = options.get(i)
                        && kind != current
                    {
                        *action = editor::default_action(kind);
                    }
                }
            }
            (Field::Value(at), Value::Text(text)) => {
                if let Some(
                    Action::Open { target: value }
                    | Action::Run { command: value }
                    | Action::Keys { keys: value }
                    | Action::Switch { exe: value }
                    | Action::Paste { text: value },
                ) = editor::action_mut(slot, at)
                {
                    *value = text;
                }
            }
            (Field::App(at), Value::Index(i)) => {
                if let Some(app) = i.checked_sub(1).and_then(|i| apps.get(i))
                    && let Some(Action::Open { target }) = editor::action_mut(slot, at)
                {
                    target.clone_from(&app.target);
                }
            }
            (Field::Pick(at), Value::Index(i)) => match editor::action_mut(slot, at) {
                Some(Action::System { command }) => {
                    if let Some((picked, _)) = editor::SYSTEM_COMMANDS.get(i) {
                        *command = *picked;
                    }
                }
                Some(Action::Text { op }) => {
                    if let Some((picked, _)) = editor::TEXT_OPS.get(i) {
                        *op = *picked;
                    }
                }
                Some(Action::Convert { source }) => {
                    if let Some((picked, _)) = editor::CONVERT_SOURCES.get(i) {
                        *source = *picked;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    });
}

/// The buttons that only change the config.
pub fn command(model: &mut Model, cmd: Cmd) {
    let (wheel, index) = (model.wheel.clone(), model.slot);
    model.editor.apply(None, |c| {
        let mut on_action = |at: ActionAt, change: &dyn Fn(&mut Action, usize)| {
            let combo = ActionAt { step: None, ..at };
            if let Some(action) =
                editor::slot_mut(c, &wheel, index).and_then(|slot| editor::action_mut(slot, combo))
            {
                change(action, at.step.unwrap_or(0));
            }
        };
        match cmd {
            Cmd::ChildUp(i) if i > 0 => editor::move_child(c, &wheel, index, i, i - 1),
            Cmd::ChildDown(i) => editor::move_child(c, &wheel, index, i, i + 1),
            Cmd::ChildRemove(i) => editor::remove_child(c, &wheel, index, i),
            Cmd::AddChild => editor::add_child(c, &wheel, index),
            Cmd::StepUp(at) => on_action(at, &|action, step| {
                if step > 0 {
                    editor::move_step(action, step, step - 1);
                }
            }),
            Cmd::StepDown(at) => on_action(at, &|action, step| {
                editor::move_step(action, step, step + 1);
            }),
            Cmd::StepRemove(at) => on_action(at, &editor::remove_step),
            Cmd::AddStep(at) => on_action(at, &|action, _| editor::add_step(action)),
            _ => {}
        }
    });
}

/// A shortcut pressed in its field: modifiers in the order they are stored, and the key.
pub fn record_shortcut(model: &mut Model, [ctrl, alt, shift, win]: [bool; 4], code: &str) {
    let mods: Vec<&str> = [
        (ctrl, "Ctrl"),
        (alt, "Alt"),
        (shift, "Shift"),
        (win, "Super"),
    ]
    .into_iter()
    .filter_map(|(held, name)| held.then_some(name))
    .collect();
    if mods.is_empty() {
        return;
    }
    let hotkey = format!("{}+{code}", mods.join("+"));
    model.shortcut_refused = is_editing_shortcut(&hotkey);
    if !model.shortcut_refused {
        model.editor.apply(None, |c| c.hotkey = hotkey);
    }
}

#[cfg(test)]
mod tests {
    use whirl_core::defaults::defaults;
    use whirl_core::editor::Kind;

    use super::*;

    fn values(items: &[Item]) -> Vec<&str> {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Label(name) => Some(name.as_ref()),
                _ => None,
            })
            .collect()
    }

    fn model() -> Model {
        let mut model = Model::new(defaults());
        model.slot = 1;
        change(&mut model, Field::SlotType, Value::Index(1));
        model
    }

    #[test]
    fn shows_the_fields_of_the_slot_type_and_action_kind() {
        let mut model = model();
        let expected: [(Kind, &[&str]); 10] = [
            (Kind::Open, &["Target", "App"]),
            (Kind::Run, &["Command"]),
            (Kind::System, &["System command"]),
            (Kind::Switch, &["Program"]),
            (Kind::Paste, &["Text"]),
            (Kind::Snip, &[]),
            (Kind::Keys, &["Keys"]),
            (Kind::Text, &["Operation"]),
            (Kind::Convert, &["Source"]),
            (
                Kind::Combo,
                &["Action", "Target", "App", "Action", "Target", "App"],
            ),
        ];
        for (i, (kind, fields)) in expected.into_iter().enumerate() {
            change(
                &mut model,
                Field::Kind(ActionAt::default()),
                Value::Index(i),
            );
            let shown = items(&model);
            let labels = values(&shown);
            assert_eq!(labels[..4], ["Type", "Label", "Icon", "Action"], "{kind:?}");
            assert_eq!(labels[4..], *fields, "{kind:?}");
        }
    }

    #[test]
    fn typing_in_one_field_is_one_step_to_undo() {
        let mut model = model();
        let before = model.config().clone();
        change(&mut model, Field::SlotLabel, Value::Text("ab".to_owned()));
        change(&mut model, Field::SlotLabel, Value::Text("abc".to_owned()));
        assert!(model.editor.undo());
        assert_eq!(model.config(), &before);
    }

    #[test]
    fn refuses_editing_shortcuts() {
        let mut model = model();
        let before = model.config().hotkey.clone();
        record_shortcut(&mut model, [true, false, false, false], "KeyC");
        assert!(model.shortcut_refused);
        assert_eq!(model.config().hotkey, before);
        record_shortcut(&mut model, [true, false, true, false], "KeyK");
        assert!(!model.shortcut_refused);
        assert_eq!(model.config().hotkey, "Ctrl+Shift+KeyK");
    }

    #[test]
    fn puts_an_error_under_its_field() {
        let mut model = model();
        model.errors = vec!["sets[0].slots[1].label: must be 1 to 10 characters".to_owned()];
        let items = items(&model);
        let at = items
            .iter()
            .position(|item| {
                matches!(
                    item,
                    Item::Edit {
                        field: Field::SlotLabel,
                        ..
                    }
                )
            })
            .expect("label");
        let expected = Item::Error("must be 1 to 10 characters".to_owned());
        assert!(items[at + 1] == expected);
    }
}
