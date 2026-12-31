//! The General and Converter pages: what they show and what a change on them does.

use serde_json::Value as Json;
use whirl_core::config::PickMode;
use whirl_core::convert::{Setting, SettingInput};
use whirl_core::validate::EDITING;

use whirl_core::picture_icon::SITE_ICONS_LABEL;

use super::form::{Cmd, Field, Item, Model, Value, button, line, push_error};

const FOLDER: &str = "output.folder";
const METADATA: &str = "picture.metadata";
const HEIGHT: &str = "media.max_height";

/// The picture qualities offered, with the JPG and WEBP numbers of each.
const QUALITIES: [(&str, i64, i64); 3] =
    [("High", 90, 80), ("Medium", 75, 65), ("Small file", 55, 50)];

pub fn general(model: &Model) -> Vec<Item> {
    let mut out = vec![
        Item::Label("Open Whirl with".into()),
        line(
            Field::Shortcut,
            &whirl_core::editor::shortcut_label(&model.config().hotkey),
        ),
        Item::Hint(
            "Press the new shortcut, for example Alt+Q. Escape leaves this field.".to_owned(),
        ),
    ];
    if model.shortcut_refused {
        out.push(Item::Error(EDITING.to_owned()));
    }
    push_error(&mut out, model.error_at("hotkey"));
    let (selected, help) = match model.config().pick {
        PickMode::Quick => (0, "Hold the shortcut, point at an item and let go."),
        PickMode::Manual => (1, "Press the shortcut, then click an item. Escape closes."),
    };
    out.push(Item::Label("How to pick".into()));
    out.push(Item::Choice {
        field: Field::HowToPick,
        names: vec![
            "Quick: hold, point, let go".to_owned(),
            "Manual: press, then click".to_owned(),
        ],
        selected: Some(selected),
    });
    out.push(Item::Hint(help.to_owned()));
    out.push(Item::Check {
        field: Field::Autostart,
        text: "Start with Windows".into(),
        on: model.autostart,
    });
    push_error(&mut out, model.autostart_error.clone());
    out.push(Item::Check {
        field: Field::WebIcons,
        text: SITE_ICONS_LABEL.into(),
        on: model.config().site_icons,
    });
    let online = if model.addons.shown {
        "Besides this, Whirl goes online only when you download an add-on."
    } else {
        "Whirl goes online only for this."
    };
    out.push(Item::Hint(online.to_owned()));
    if model.confirm_reset {
        out.push(Item::Hint(
            "Put the first wheels back? You can undo this change.".to_owned(),
        ));
        out.push(button(Cmd::ResetYes, "Reset"));
        out.push(button(Cmd::ResetNo, "Cancel"));
    } else {
        out.push(button(Cmd::Reset, "Reset wheels..."));
    }
    out
}

fn has(options: &[Setting], key: &str) -> bool {
    options.iter().any(|o| o.key == key)
}

fn stored<'a>(model: &'a Model, key: &str) -> Option<&'a Json> {
    model.config().convert.get(key)
}

fn number(model: &Model, options: &[Setting], key: &str) -> Option<i64> {
    let default = options.iter().find_map(|o| match &o.input {
        SettingInput::Number { default, .. } if o.key == key => Some(*default),
        _ => None,
    })?;
    Some(stored(model, key).and_then(Json::as_i64).unwrap_or(default))
}

/// The four options most people look for.
fn usual(out: &mut Vec<Item>, model: &Model, options: &[Setting]) {
    if has(options, FOLDER) {
        let folder = stored(model, FOLDER).and_then(Json::as_str).unwrap_or("");
        let mut names = vec![
            "Next to the original".to_owned(),
            "In Downloads".to_owned(),
            "Choose a folder...".to_owned(),
        ];
        let selected = if folder.is_empty() {
            0
        } else if model.downloads.as_deref() == Some(folder) {
            1
        } else {
            names.push(folder.to_owned());
            3
        };
        out.push(Item::Label("Save new files".into()));
        out.push(Item::Choice {
            field: Field::OutputFolder,
            names,
            selected: Some(selected),
        });
    }
    if let Some(jpg) = number(model, options, "jpg.quality") {
        let webp = number(model, options, "webp.quality");
        let found = QUALITIES
            .iter()
            .position(|(_, j, w)| *j == jpg && webp.is_none_or(|webp| *w == webp));
        let mut names: Vec<String> = QUALITIES.iter().map(|(n, ..)| (*n).to_owned()).collect();
        if found.is_none() {
            names.push("Your own numbers".to_owned());
        }
        out.push(Item::Label("Picture quality".into()));
        out.push(Item::Choice {
            field: Field::PictureQuality,
            names,
            selected: Some(found.unwrap_or(QUALITIES.len())),
        });
    }
    if let Some(Setting {
        input: SettingInput::Choice { choices, default },
        ..
    }) = options.iter().find(|o| o.key == HEIGHT)
    {
        let value = stored(model, HEIGHT)
            .and_then(Json::as_str)
            .unwrap_or(default);
        out.push(Item::Label("Video size".into()));
        out.push(Item::Choice {
            field: Field::VideoSize,
            names: choices.iter().map(|(_, name)| name.clone()).collect(),
            selected: choices.iter().position(|(v, _)| v == value),
        });
    }
    if has(options, METADATA) {
        let keep = stored(model, METADATA)
            .and_then(Json::as_bool)
            .unwrap_or(true);
        out.push(Item::Check {
            field: Field::RemoveInfo,
            text: "Remove photo location and camera info".into(),
            on: !keep,
        });
    }
}

/// The usual options, then, if asked for, one control for every other option the converter
/// lists, under its group's heading.
pub fn converter(model: &Model) -> Vec<Item> {
    let mut out = Vec::new();
    let options = match &model.options {
        None => {
            out.push(Item::Hint("Reading the options".to_owned()));
            return out;
        }
        Some(Err(error)) => {
            out.push(Item::Error(error.clone()));
            return out;
        }
        Some(Ok(options)) => options,
    };
    usual(&mut out, model, options);
    out.push(button(
        Cmd::AllOptions,
        if model.all_options {
            "Fewer options"
        } else {
            "All options"
        },
    ));
    if !model.all_options {
        return out;
    }
    let mut group = "";
    for (i, option) in options.iter().enumerate() {
        // These two are above, in full.
        if option.key == HEIGHT || option.key == METADATA {
            continue;
        }
        if option.group != group {
            group = &option.group;
            out.push(Item::Heading(group.to_owned()));
        }
        let field = Field::Convert(i);
        let stored = stored(model, &option.key);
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

/// Stores converter options in one step. The default is not stored, so a later default still
/// applies.
fn set(model: &mut Model, values: Vec<(String, Option<Json>)>, tag: Option<&str>) {
    model.editor.apply(tag, |c| {
        for (key, value) in values {
            match value {
                Some(value) => {
                    c.convert.insert(key, value);
                }
                None => {
                    c.convert.remove(&key);
                }
            }
        }
    });
}

/// What to store for `value` typed or picked in the option `key`. `None` changes nothing.
fn option_value(model: &Model, key: &str, value: Value) -> Option<(String, Option<Json>)> {
    let Some(Ok(options)) = &model.options else {
        return None;
    };
    let option = options.iter().find(|o| o.key == key)?;
    let new = match (&option.input, value) {
        (SettingInput::Choice { choices, default }, Value::Index(i)) => {
            let (v, _) = choices.get(i)?;
            (v != default).then(|| Json::from(v.as_str()))
        }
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
        _ => return None,
    };
    Some((key.to_owned(), new))
}

/// Where new files go.
pub fn set_folder(model: &mut Model, folder: String) {
    if let Some(change) = option_value(model, FOLDER, Value::Text(folder)) {
        set(model, vec![change], None);
    }
}

pub fn change(model: &mut Model, field: Field, value: Value) {
    match (field, value) {
        (Field::HowToPick, Value::Index(i)) => {
            let pick = if i == 1 {
                PickMode::Manual
            } else {
                PickMode::Quick
            };
            model.editor.apply(None, |c| c.pick = pick);
        }
        (Field::WebIcons, Value::Index(on)) => {
            model.editor.apply(None, |c| c.site_icons = on == 1);
        }
        (Field::OutputFolder, Value::Index(0)) => set_folder(model, String::new()),
        (Field::OutputFolder, Value::Index(1)) => {
            if let Some(downloads) = model.downloads.clone() {
                set_folder(model, downloads);
            }
        }
        (Field::PictureQuality, Value::Index(i)) => {
            let Some(&(_, jpg, webp)) = QUALITIES.get(i) else {
                return;
            };
            let values = [("jpg.quality", jpg), ("webp.quality", webp)]
                .into_iter()
                .filter_map(|(key, n)| option_value(model, key, Value::Text(n.to_string())))
                .collect();
            set(model, values, None);
        }
        (Field::VideoSize, value) => {
            if let Some(change) = option_value(model, HEIGHT, value) {
                set(model, vec![change], None);
            }
        }
        (Field::RemoveInfo, Value::Index(on)) => {
            if let Some(change) = option_value(model, METADATA, Value::Index(1 - on.min(1))) {
                set(model, vec![change], None);
            }
        }
        (Field::Convert(at), value) => {
            let Some(Ok(options)) = &model.options else {
                return;
            };
            let Some(key) = options.get(at).map(|o| o.key.clone()) else {
                return;
            };
            let tag = matches!(value, Value::Text(_)).then(|| format!("convert:{key}"));
            if let Some(change) = option_value(model, &key, value) {
                set(model, vec![change], tag.as_deref());
            }
        }
        _ => {}
    }
}
