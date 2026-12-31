//! The user's configuration, as stored in `config.json`.

use serde::{Deserialize, Serialize};

pub const CONFIG_VERSION: u32 = 1;
/// The most items on a wheel, in the ring of one of them, and behind an item of that ring.
pub const SLOTS: usize = 10;
pub const MAX_CHILDREN: usize = 10;
pub const MAX_OPTIONS: usize = 5;

fn on() -> bool {
    true
}

fn is_on(on: &bool) -> bool {
    *on
}

/// How an item is picked on a wheel the shortcut opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum PickMode {
    /// Hold the shortcut, point, let go.
    #[default]
    Quick,
    /// Press the shortcut, then click.
    Manual,
}

/// A word this build does not know reads as the default, so the rest of the file is kept.
impl From<String> for PickMode {
    fn from(word: String) -> Self {
        match word.as_str() {
            "manual" => Self::Manual,
            _ => Self::Quick,
        }
    }
}

fn is_quick(pick: &PickMode) -> bool {
    *pick == PickMode::Quick
}

/// How heavy the lines of the icons are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "serde_json::Value")]
pub enum IconWeight {
    Thin,
    #[default]
    Normal,
    Bold,
}

impl From<serde_json::Value> for IconWeight {
    fn from(value: serde_json::Value) -> Self {
        match value.as_str() {
            Some("thin") => Self::Thin,
            Some("bold") => Self::Bold,
            _ => Self::Normal,
        }
    }
}

fn is_normal(weight: &IconWeight) -> bool {
    *weight == IconWeight::Normal
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub hotkey: String,      // tauri accelerator, default "Alt+KeyQ"
    pub sets: Vec<SetDef>,   // everyday wheel, 1..=8
    pub text: SetDef,        // text-selection wheel
    pub apps: Vec<AppWheel>, // per-app wheels, 0..=32
    #[serde(default, skip_serializing_if = "is_quick")]
    pub pick: PickMode,
    /// Whether a website item gets its icon from that website. Off means no network at all.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub site_icons: bool,
    /// The converter's options, as `whirl-convert` names them. Keys nothing reads are kept.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub convert: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "is_normal")]
    pub icon_weight: IconWeight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDef {
    pub id: String,
    pub name: String,
    /// 0 to [`SLOTS`] items, which share the whole circle.
    #[serde(deserialize_with = "filled")]
    pub slots: Vec<Slot>,
}

/// Older files have eight places, some of them `null`: those fall away, and the order stays.
fn filled<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Slot>, D::Error> {
    Ok(Vec::<Option<Slot>>::deserialize(from)?
        .into_iter()
        .flatten()
        .collect())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppWheel {
    pub exe: String, // lowercase, "code.exe"
    pub set: SetDef,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Body {
    Action(Action),
    Ring(Vec<Child>),
    OpenWindows,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Child {
    pub id: String,
    pub label: String,
    pub icon: String,
    /// What picking it runs. An item of a submenu has this or `items`, never both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// The third level: 1 to [`MAX_OPTIONS`] items, which hold no items of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Child>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// Unknown keys in an action are ignored, and dropped on the next save.
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Open { target: String }, // app, file, folder, url, ms-settings:, shell:
    Run { command: String }, // like Win+R
    System { command: SystemCommand },
    Switch { exe: String }, // focus the first window of this exe
    Paste { text: String }, // clipboard item / snippet
    Snip,                   // Windows Snipping Tool
    Keys { keys: String },  // "Ctrl+Shift+P", chords separated by spaces: "Ctrl+; A"
    Text { op: TextOp },    // acts on the selected text
    Convert { source: ConvertSource },
    Combo { steps: Vec<Action> }, // 2..=8 steps; never Combo, Convert or Text
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemCommand {
    Lock,
    Sleep,
    Restart,
    ShutDown,
    DarkMode,
    Mute,
    PlayPause,
    NextTrack,
    PreviousTrack,
    Wifi,
    ClearClipboardHistory,
    WhirlSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextOp {
    Search,
    Copy,
    Upper,
    Lower,
    Title,
    Kebab,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConvertSource {
    Pick,
    LastDownload,
    ClipboardFiles,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weight_is_read_and_an_unknown_one_is_normal() {
        let mut json = serde_json::to_value(crate::defaults::defaults()).unwrap();
        assert!(json.get("iconWeight").is_none());
        for (word, weight) in [
            ("thin", IconWeight::Thin),
            ("bold", IconWeight::Bold),
            ("huge", IconWeight::Normal),
        ] {
            json["iconWeight"] = word.into();
            let read: Config = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(read.icon_weight, weight, "{word}");
        }
    }

    #[test]
    fn a_missing_or_unknown_way_to_pick_is_quick() {
        let mut json = serde_json::to_value(crate::defaults::defaults()).unwrap();
        let read =
            |json: &serde_json::Value| serde_json::from_value::<Config>(json.clone()).unwrap().pick;
        assert!(json.get("pick").is_none());
        assert_eq!(read(&json), PickMode::Quick);
        for (word, pick) in [
            ("manual", PickMode::Manual),
            ("quick", PickMode::Quick),
            ("later", PickMode::Quick),
        ] {
            json["pick"] = word.into();
            assert_eq!(read(&json), pick, "{word}");
        }
    }

    #[test]
    fn slot_json_matches_the_documented_shape() {
        let json =
            r#"{"id":"snip","label":"Snip","icon":"Scan","body":{"action":{"kind":"snip"}}}"#;
        let slot: Slot = serde_json::from_str(json).unwrap();
        assert_eq!(slot.body, Body::Action(Action::Snip));
        assert_eq!(serde_json::to_string(&slot).unwrap(), json);
    }

    #[test]
    fn dynamic_ring_is_a_string() {
        let body: Body = serde_json::from_str(r#""openWindows""#).unwrap();
        assert_eq!(body, Body::OpenWindows);
    }

    #[test]
    fn unknown_field_is_rejected() {
        let json = r#"{"id":"a","label":"A","icon":"Scan","body":"openWindows","extra":1}"#;
        assert!(serde_json::from_str::<Slot>(json).is_err());
    }
}
