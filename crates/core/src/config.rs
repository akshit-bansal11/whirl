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

/// The limits of the three sizes, in per cent. A choice moves in steps of [`SIZE_STEP`].
pub const FONT_SIZE: (u16, u16) = (80, 140);
pub const WHEEL_SIZE: (u16, u16) = (80, 150);
pub const ICON_SIZE: (u16, u16) = (75, 150);
pub const SIZE_STEP: u16 = 5;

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

/// How the wheel looks, as the user set it. Read from the config when a wheel opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// A font family of this computer. Empty, or one that is gone: Whirl's own font.
    pub font: String,
    /// The three sizes in per cent.
    pub font_size: u16,
    pub wheel_size: u16,
    pub icon_size: u16,
    pub icon_weight: IconWeight,
    pub icon_motion: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font: String::new(),
            font_size: 100,
            wheel_size: 100,
            icon_size: 100,
            icon_weight: IconWeight::Normal,
            icon_motion: true,
        }
    }
}

impl Look {
    /// What the geometry needs of it.
    pub fn sizes(&self) -> crate::geometry::Sizes {
        crate::geometry::Sizes {
            text: f64::from(self.font_size) / 100.0,
            icon: f64::from(self.icon_size) / 100.0,
        }
    }
}

fn hundred() -> u16 {
    100
}

fn is_hundred(size: &u16) -> bool {
    *size == 100
}

fn is_normal(weight: &IconWeight) -> bool {
    *weight == IconWeight::Normal
}

/// A number is rounded to a step and kept inside the limits; anything else is 100.
fn percent<'de, D: serde::Deserializer<'de>, const LOW: u16, const HIGH: u16>(
    from: D,
) -> Result<u16, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(value.as_f64().map_or(100, |n| {
        let step = f64::from(SIZE_STEP);
        ((n / step).round() * step).clamp(f64::from(LOW), f64::from(HIGH)) as u16
    }))
}

fn family<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    let name = value.as_str().unwrap_or_default();
    let fine = name.chars().count() <= 100 && !name.chars().any(char::is_control);
    Ok(if fine { name.to_owned() } else { String::new() })
}

fn motion<'de, D: serde::Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(from)?.as_bool() != Some(false))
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
    // The look: see [`Look`]. What is the default is not written.
    #[serde(
        default,
        deserialize_with = "family",
        skip_serializing_if = "String::is_empty"
    )]
    pub font: String,
    #[serde(
        default = "hundred",
        deserialize_with = "percent::<_, 80, 140>",
        skip_serializing_if = "is_hundred"
    )]
    pub font_size: u16,
    #[serde(
        default = "hundred",
        deserialize_with = "percent::<_, 80, 150>",
        skip_serializing_if = "is_hundred"
    )]
    pub wheel_size: u16,
    #[serde(
        default = "hundred",
        deserialize_with = "percent::<_, 75, 150>",
        skip_serializing_if = "is_hundred"
    )]
    pub icon_size: u16,
    #[serde(default, skip_serializing_if = "is_normal")]
    pub icon_weight: IconWeight,
    #[serde(
        default = "on",
        deserialize_with = "motion",
        skip_serializing_if = "is_on"
    )]
    pub icon_motion: bool,
}

impl Config {
    pub fn look(&self) -> Look {
        Look {
            font: self.font.clone(),
            font_size: self.font_size,
            wheel_size: self.wheel_size,
            icon_size: self.icon_size,
            icon_weight: self.icon_weight,
            icon_motion: self.icon_motion,
        }
    }

    pub fn set_look(&mut self, look: Look) {
        self.font = look.font;
        self.font_size = look.font_size;
        self.wheel_size = look.wheel_size;
        self.icon_size = look.icon_size;
        self.icon_weight = look.icon_weight;
        self.icon_motion = look.icon_motion;
    }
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
    fn an_old_file_has_the_default_look_and_it_is_not_written() {
        let json = serde_json::to_value(crate::defaults::defaults()).unwrap();
        for key in [
            "font",
            "fontSize",
            "wheelSize",
            "iconSize",
            "iconWeight",
            "iconMotion",
        ] {
            assert!(json.get(key).is_none(), "{key}");
        }
        let read: Config = serde_json::from_value(json).unwrap();
        assert_eq!(read.look(), Look::default());
    }

    #[test]
    fn a_look_out_of_range_is_clamped_and_an_unknown_one_is_the_default() {
        let read = |key: &str, value: serde_json::Value| {
            let mut json = serde_json::to_value(crate::defaults::defaults()).unwrap();
            json[key] = value;
            serde_json::from_value::<Config>(json).unwrap().look()
        };
        for (value, font, wheel, icon) in [
            (serde_json::json!(0), 80, 80, 75),
            (serde_json::json!(-5), 80, 80, 75),
            (serde_json::json!(100_000), 140, 150, 150),
            (serde_json::json!(112), 110, 110, 110),
            (serde_json::json!("big"), 100, 100, 100),
            (serde_json::json!(null), 100, 100, 100),
        ] {
            assert_eq!(read("fontSize", value.clone()).font_size, font, "{value}");
            assert_eq!(
                read("wheelSize", value.clone()).wheel_size,
                wheel,
                "{value}"
            );
            assert_eq!(read("iconSize", value.clone()).icon_size, icon, "{value}");
        }
        let weight = |value: serde_json::Value| read("iconWeight", value).icon_weight;
        assert_eq!(weight("bold".into()), IconWeight::Bold);
        assert_eq!(weight("huge".into()), IconWeight::Normal);
        assert_eq!(weight(3.into()), IconWeight::Normal);
        assert!(!read("iconMotion", false.into()).icon_motion);
        assert!(read("iconMotion", "no".into()).icon_motion);
        assert_eq!(read("font", "Arial".into()).font, "Arial");
        assert_eq!(read("font", 7.into()).font, "");
        assert_eq!(read("font", "a\nb".into()).font, "");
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
