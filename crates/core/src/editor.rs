//! What the settings window does to a config: edits with undo, wheel lookups and the words shown
//! for each value. No window code.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{
    Action, AppWheel, Body, Child, Config, ConvertSource, SLOTS, SetDef, Slot, SystemCommand,
    TextOp,
};
pub use crate::config::{MAX_CHILDREN, MAX_OPTIONS};
use crate::icon_name::{self, IconName};
use crate::library_names::LIBRARY;
use crate::validate::is_program;

mod arrange;
pub use arrange::{
    Dest, Entry, Refused, Spot, duplicate, entry, face_mut, fresh, insert, into_item, into_submenu,
    label_at, len_of, move_item, remove, ring,
};

pub const MAX_SETS: usize = 8;
pub const MAX_APPS: usize = 32;
pub const MIN_STEPS: usize = 2;
pub const MAX_STEPS: usize = 8;
const HISTORY: usize = 50;

/// A new id: `s-<time in base 36>-<counter>`.
pub fn new_id() -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    let mut millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut time = Vec::new();
    loop {
        time.push(char::from_digit((millis % 36) as u32, 36).unwrap_or('0'));
        millis /= 36;
        if millis == 0 {
            break;
        }
    }
    let time: String = time.into_iter().rev().collect();
    format!("s-{time}-{count}")
}

/// The config being edited, and the earlier ones Undo goes back to.
#[derive(Debug)]
pub struct Editor {
    draft: Config,
    past: Vec<Config>,
    tag: Option<String>,
}

impl Editor {
    pub fn new(config: Config) -> Self {
        Self {
            draft: config,
            past: Vec::new(),
            tag: None,
        }
    }

    pub fn draft(&self) -> &Config {
        &self.draft
    }

    /// Whether the config, or one Undo can bring back, is such a one.
    pub fn any(&self, is: impl Fn(&Config) -> bool) -> bool {
        is(&self.draft) || self.past.iter().any(is)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// True when the change did something. Changes in a row with the same tag (typing in one
    /// field) are one step for Undo.
    pub fn apply(&mut self, tag: Option<&str>, change: impl FnOnce(&mut Config)) -> bool {
        let mut draft = self.draft.clone();
        change(&mut draft);
        if draft == self.draft {
            return false;
        }
        let before = std::mem::replace(&mut self.draft, draft);
        if tag.is_none() || tag != self.tag.as_deref() {
            self.past.push(before);
            if self.past.len() > HISTORY {
                self.past.remove(0);
            }
        }
        self.tag = tag.map(str::to_owned);
        true
    }

    /// Changes the config as part of the step that led to it, however long ago that was: a
    /// result that arrives later, such as an icon. It is never a step of its own, and `change`
    /// is also made to the earlier configs, so it must leave one without its item alone.
    pub fn amend(&mut self, change: impl Fn(&mut Config)) -> bool {
        let before = self.draft.clone();
        change(&mut self.draft);
        for past in &mut self.past {
            change(past);
        }
        let changed = self.draft != before;
        // What is typed after it arrived is a new step: Undo brings the old text back with it.
        if changed {
            self.tag = None;
        }
        changed
    }

    /// True when there was something to go back to.
    pub fn undo(&mut self) -> bool {
        let Some(draft) = self.past.pop() else {
            return false;
        };
        self.draft = draft;
        self.tag = None;
        true
    }
}

pub fn find_wheel<'a>(c: &'a Config, id: &str) -> Option<&'a SetDef> {
    c.sets
        .iter()
        .chain([&c.text])
        .chain(c.apps.iter().map(|app| &app.set))
        .find(|set| set.id == id)
}

fn find_wheel_mut<'a>(c: &'a mut Config, id: &str) -> Option<&'a mut SetDef> {
    c.sets
        .iter_mut()
        .chain([&mut c.text])
        .chain(c.apps.iter_mut().map(|app| &mut app.set))
        .find(|set| set.id == id)
}

pub fn slot<'a>(c: &'a Config, set: &str, index: usize) -> Option<&'a Slot> {
    find_wheel(c, set)?.slots.get(index)
}

pub fn slot_mut<'a>(c: &'a mut Config, set: &str, index: usize) -> Option<&'a mut Slot> {
    find_wheel_mut(c, set)?.slots.get_mut(index)
}

/// Swaps two slots.
pub fn move_slot(c: &mut Config, set: &str, from: usize, to: usize) {
    if let Some(set) = find_wheel_mut(c, set)
        && from < set.slots.len()
        && to < set.slots.len()
    {
        set.slots.swap(from, to);
    }
}

pub fn set_slot(c: &mut Config, set: &str, index: usize, slot: Option<Slot>) {
    let Some(set) = find_wheel_mut(c, set) else {
        return;
    };
    match slot {
        Some(slot) if index < set.slots.len() => set.slots[index] = slot,
        Some(slot) if set.slots.len() < SLOTS => set.slots.push(slot),
        None if index < set.slots.len() => drop(set.slots.remove(index)),
        _ => {}
    }
}

fn ring_mut<'a>(c: &'a mut Config, set: &str, index: usize) -> Option<&'a mut Vec<Child>> {
    match &mut slot_mut(c, set, index)?.body {
        Body::Ring(children) => Some(children),
        _ => None,
    }
}

fn empty_open() -> Action {
    Action::Open {
        target: String::new(),
    }
}

fn new_child(action: Action) -> Child {
    Child {
        id: new_id(),
        label: "Item".to_owned(),
        icon: "Circle".to_owned(),
        action: Some(action),
        items: Vec::new(),
    }
}

pub fn add_child(c: &mut Config, set: &str, index: usize) {
    if let Some(ring) = ring_mut(c, set, index)
        && ring.len() < MAX_CHILDREN
    {
        ring.push(new_child(empty_open()));
    }
}

/// The last item stays: an empty ring is not valid.
pub fn remove_child(c: &mut Config, set: &str, index: usize, child: usize) {
    if let Some(ring) = ring_mut(c, set, index)
        && ring.len() > 1
        && child < ring.len()
    {
        ring.remove(child);
    }
}

pub fn move_child(c: &mut Config, set: &str, index: usize, from: usize, to: usize) {
    if let Some(ring) = ring_mut(c, set, index)
        && from < ring.len()
        && to < ring.len()
    {
        ring.swap(from, to);
    }
}

fn empty_set(name: String) -> SetDef {
    SetDef {
        id: new_id(),
        name,
        slots: Vec::new(),
    }
}

/// The new set's id, unless there are eight already.
pub fn add_set(c: &mut Config) -> Option<String> {
    if c.sets.len() >= MAX_SETS {
        return None;
    }
    let set = empty_set("New set".to_owned());
    let id = set.id.clone();
    c.sets.push(set);
    Some(id)
}

/// The last set stays.
pub fn remove_set(c: &mut Config, id: &str) {
    if c.sets.len() > 1 {
        c.sets.retain(|set| set.id != id);
    }
}

/// The program name an app wheel can be added for, if it can.
pub fn new_app_exe(c: &Config, typed: &str) -> Option<String> {
    let exe = typed.trim().to_lowercase();
    let free = c.apps.len() < MAX_APPS && !c.apps.iter().any(|a| a.exe.to_lowercase() == exe);
    (is_program(&exe) && free).then_some(exe)
}

/// The new wheel's id.
pub fn add_app_wheel(c: &mut Config, exe: &str) -> Option<String> {
    let exe = new_app_exe(c, exe)?;
    // A wheel's name is shorter than a program's may be. The program is matched by the full one.
    let name: String = exe.chars().take(24).collect();
    let set = empty_set(name.trim_end().to_owned());
    let id = set.id.clone();
    c.apps.push(AppWheel { exe, set });
    Some(id)
}

pub fn remove_app_wheel(c: &mut Config, id: &str) {
    c.apps.retain(|app| app.set.id != id);
}

pub fn is_app_wheel(c: &Config, id: &str) -> bool {
    c.apps.iter().any(|app| app.set.id == id)
}

pub fn can_remove_wheel(c: &Config, id: &str) -> bool {
    is_app_wheel(c, id) || (c.sets.len() > 1 && c.sets.iter().any(|set| set.id == id))
}

pub fn remove_wheel(c: &mut Config, id: &str) {
    if is_app_wheel(c, id) {
        remove_app_wheel(c, id);
    } else {
        remove_set(c, id);
    }
}

pub fn wheel_display_name(c: &Config, id: &str) -> String {
    if c.text.id == id {
        return "Selected text".to_owned();
    }
    if let Some(app) = c.apps.iter().find(|app| app.set.id == id) {
        return app.exe.clone();
    }
    c.sets
        .iter()
        .find(|set| set.id == id)
        .map_or_else(String::new, |set| set.name.clone())
}

pub fn rename_wheel(c: &mut Config, id: &str, name: &str) {
    if let Some(set) = find_wheel_mut(c, id) {
        name.clone_into(&mut set.name);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotType {
    Empty,
    Action,
    Ring,
    OpenWindows,
}

pub const SLOT_TYPES: [(SlotType, &str); 4] = [
    (SlotType::Empty, "Empty"),
    (SlotType::Action, "Action"),
    (SlotType::Ring, "Ring"),
    (SlotType::OpenWindows, "Open windows"),
];

pub fn slot_type(slot: Option<&Slot>) -> SlotType {
    match slot.map(|slot| &slot.body) {
        None => SlotType::Empty,
        Some(Body::Action(_)) => SlotType::Action,
        Some(Body::Ring(_)) => SlotType::Ring,
        Some(Body::OpenWindows) => SlotType::OpenWindows,
    }
}

/// Changes what a slot is, keeping its id, label and icon. A ring keeps the slot's action as its
/// first item.
pub fn set_slot_type(c: &mut Config, set: &str, index: usize, wanted: SlotType) {
    let current = slot(c, set, index).cloned();
    if slot_type(current.as_ref()) == wanted {
        return;
    }
    let body = match wanted {
        SlotType::Empty => return set_slot(c, set, index, None),
        SlotType::Action => Body::Action(empty_open()),
        SlotType::Ring => {
            let inherited = match current.as_ref().map(|slot| &slot.body) {
                Some(Body::Action(action)) => action.clone(),
                _ => empty_open(),
            };
            Body::Ring(vec![new_child(inherited)])
        }
        SlotType::OpenWindows => Body::OpenWindows,
    };
    let slot = match current {
        Some(slot) => Slot { body, ..slot },
        None => Slot {
            id: new_id(),
            label: "New".to_owned(),
            icon: "Circle".to_owned(),
            body,
        },
    };
    set_slot(c, set, index, Some(slot));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Open,
    Run,
    System,
    Switch,
    Paste,
    Snip,
    Keys,
    Text,
    Convert,
    Combo,
}

pub const ACTION_KINDS: [(Kind, &str); 10] = [
    (Kind::Open, "Open"),
    (Kind::Run, "Run"),
    (Kind::System, "System"),
    (Kind::Switch, "Switch"),
    (Kind::Paste, "Paste"),
    (Kind::Snip, "Snip"),
    (Kind::Keys, "Keys"),
    (Kind::Text, "Text"),
    (Kind::Convert, "Convert"),
    (Kind::Combo, "Combo"),
];

/// What the list of kinds offers. A combo step cannot be a combo, convert or text action, unless
/// a hand-edited file already made it one.
pub fn kind_options(current: Kind, in_combo: bool) -> Vec<(Kind, &'static str)> {
    let banned = |kind| matches!(kind, Kind::Combo | Kind::Convert | Kind::Text);
    ACTION_KINDS
        .into_iter()
        .filter(|(kind, _)| !in_combo || banned(current) || !banned(*kind))
        .collect()
}

pub fn kind_of(action: &Action) -> Kind {
    match action {
        Action::Open { .. } => Kind::Open,
        Action::Run { .. } => Kind::Run,
        Action::System { .. } => Kind::System,
        Action::Switch { .. } => Kind::Switch,
        Action::Paste { .. } => Kind::Paste,
        Action::Snip => Kind::Snip,
        Action::Keys { .. } => Kind::Keys,
        Action::Text { .. } => Kind::Text,
        Action::Convert { .. } => Kind::Convert,
        Action::Combo { .. } => Kind::Combo,
    }
}

pub fn default_action(kind: Kind) -> Action {
    match kind {
        Kind::Open => empty_open(),
        Kind::Run => Action::Run {
            command: String::new(),
        },
        Kind::System => Action::System {
            command: SystemCommand::Lock,
        },
        Kind::Switch => Action::Switch { exe: String::new() },
        Kind::Paste => Action::Paste {
            text: String::new(),
        },
        Kind::Snip => Action::Snip,
        Kind::Keys => Action::Keys {
            keys: String::new(),
        },
        Kind::Text => Action::Text { op: TextOp::Search },
        Kind::Convert => Action::Convert {
            source: ConvertSource::Pick,
        },
        Kind::Combo => Action::Combo {
            steps: vec![empty_open(), empty_open()],
        },
    }
}

/// Where one action sits in a slot: the slot's own or a ring item's, and maybe a combo step in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionAt {
    /// The item of the third level behind `child`.
    pub option: Option<usize>,
    pub child: Option<usize>,
    pub step: Option<usize>,
}

pub fn action_mut(slot: &mut Slot, at: ActionAt) -> Option<&mut Action> {
    let action = match (&mut slot.body, at.child) {
        (Body::Action(action), None) => action,
        (Body::Ring(children), Some(child)) => {
            let child = children.get_mut(child)?;
            match at.option {
                Some(option) => child.items.get_mut(option)?.action.as_mut()?,
                None => child.action.as_mut()?,
            }
        }
        _ => return None,
    };
    match (at.step, action) {
        (None, action) => Some(action),
        (Some(step), Action::Combo { steps }) => steps.get_mut(step),
        _ => None,
    }
}

pub fn add_step(action: &mut Action) {
    if let Action::Combo { steps } = action
        && steps.len() < MAX_STEPS
    {
        steps.push(empty_open());
    }
}

pub fn remove_step(action: &mut Action, step: usize) {
    if let Action::Combo { steps } = action
        && steps.len() > MIN_STEPS
        && step < steps.len()
    {
        steps.remove(step);
    }
}

pub fn move_step(action: &mut Action, from: usize, to: usize) {
    if let Action::Combo { steps } = action
        && from < steps.len()
        && to < steps.len()
    {
        steps.swap(from, to);
    }
}

pub const SYSTEM_COMMANDS: [(SystemCommand, &str); 12] = [
    (SystemCommand::Lock, "Lock"),
    (SystemCommand::Sleep, "Sleep"),
    (SystemCommand::Restart, "Restart"),
    (SystemCommand::ShutDown, "Shut down"),
    (SystemCommand::DarkMode, "Dark mode"),
    (SystemCommand::Mute, "Mute"),
    (SystemCommand::PlayPause, "Play / Pause"),
    (SystemCommand::NextTrack, "Next track"),
    (SystemCommand::PreviousTrack, "Previous track"),
    (SystemCommand::Wifi, "Wi-Fi"),
    (
        SystemCommand::ClearClipboardHistory,
        "Clear clipboard history",
    ),
    (SystemCommand::WhirlSettings, "Whirl settings"),
];

pub const TEXT_OPS: [(TextOp, &str); 7] = [
    (TextOp::Search, "Search"),
    (TextOp::Copy, "Copy"),
    (TextOp::Upper, "Uppercase"),
    (TextOp::Lower, "Lowercase"),
    (TextOp::Title, "Title case"),
    (TextOp::Kebab, "Kebab case"),
    (TextOp::Count, "Count"),
];

pub const CONVERT_SOURCES: [(ConvertSource, &str); 3] = [
    (ConvertSource::Pick, "Pick file"),
    (ConvertSource::LastDownload, "Last download"),
    (ConvertSource::ClipboardFiles, "Clipboard files"),
];

/// The icons a slot can have.
pub const ICON_NAMES: [&str; 58] = [
    "LayoutGrid",
    "Folder",
    "Terminal",
    "Repeat",
    "Scan",
    "AppWindow",
    "Clipboard",
    "Settings",
    "StickyNote",
    "Calculator",
    "Activity",
    "Download",
    "FileText",
    "Image",
    "Clock",
    "Monitor",
    "RefreshCw",
    "Network",
    "Play",
    "Sparkles",
    "FileDown",
    "Files",
    "FolderOpen",
    "History",
    "Trash2",
    "Moon",
    "VolumeX",
    "Wifi",
    "Lock",
    "Power",
    "PowerOff",
    "Smile",
    "SkipForward",
    "SkipBack",
    "Wrench",
    "Search",
    "Copy",
    "CaseSensitive",
    "CaseUpper",
    "CaseLower",
    "Minus",
    "Hash",
    "FlaskConical",
    "GitBranch",
    "AlignLeft",
    "Bug",
    "PenLine",
    "Video",
    "Music",
    "Minimize2",
    "MapPinOff",
    "Equal",
    "Sparkle",
    "Circle",
    "Undo2",
    "Globe",
    "Mail",
    "Code",
];

/// The stored shortcut ("Alt+KeyQ") as printed on the keys ("Alt+Q"). Display only.
pub fn shortcut_label(stored: &str) -> String {
    let cap = |part: &str| -> String {
        let named = match part {
            "Super" if cfg!(windows) => "Win",
            "Super" if cfg!(target_os = "macos") => "Cmd",
            "Alt" if cfg!(target_os = "macos") => "Option",
            "Backquote" => "`",
            "Minus" => "-",
            "Equal" => "=",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            _ => part
                .strip_prefix("Key")
                .or_else(|| part.strip_prefix("Digit"))
                .filter(|rest| !rest.is_empty())
                .unwrap_or(part),
        };
        named.to_owned()
    };
    stored.split('+').map(cap).collect::<Vec<_>>().join("+")
}

/// Built-in icons that the library draws as well. They are still drawn, but not offered again.
const IN_LIBRARY: [&str; 24] = [
    "LayoutGrid",
    "Folder",
    "Terminal",
    "Settings",
    "Download",
    "FileText",
    "Clock",
    "Monitor",
    "RefreshCw",
    "Play",
    "Moon",
    "VolumeX",
    "Wifi",
    "Lock",
    "Power",
    "SkipForward",
    "SkipBack",
    "Search",
    "Hash",
    "Trash2",
    "Undo2",
    "Globe",
    "Mail",
    "Code",
];

/// One icon a person can pick.
pub struct IconChoice {
    /// As stored in the settings.
    pub name: String,
    pub label: String,
    /// Lower case words to search.
    pub words: String,
}

/// Every built-in icon on offer: the library first, then those it has nothing for.
pub fn icon_choices() -> Vec<IconChoice> {
    let choice = |name: String, extra: &str| {
        let label = icon_label(&name);
        let words = format!("{} {extra}", label.to_lowercase())
            .trim_end()
            .to_owned();
        IconChoice { name, label, words }
    };
    let library = LIBRARY
        .iter()
        .map(|(name, words)| choice(format!("lib:{name}"), words));
    let others = ICON_NAMES
        .iter()
        .filter(|name| !IN_LIBRARY.contains(name))
        .map(|name| choice((*name).to_owned(), ""));
    library.chain(others).collect()
}

/// An icon's stored name ("LayoutGrid") in plain words ("Layout grid"). Display only.
pub fn icon_label(name: &str) -> String {
    let kind = icon_name::parse(name);
    if let Some(IconName::Own(_)) = kind {
        return "Own icon".to_owned();
    }
    if let Some(IconName::Picture(_)) = kind {
        return "Picture".to_owned();
    }
    if let Some(IconName::Library(plain)) = kind {
        let words = plain.replace('-', " ");
        return match words.as_str() {
            "usb" => "USB".to_owned(),
            "cpu" => "CPU".to_owned(),
            "qr code" => "QR code".to_owned(),
            _ => {
                let mut chars = words.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            }
        };
    }
    let mut label = String::new();
    let mut lower_before = false;
    for c in name.trim_end_matches(|c: char| c.is_ascii_digit()).chars() {
        if lower_before && c.is_ascii_uppercase() {
            label.push(' ');
        }
        lower_before = c.is_ascii_lowercase();
        if label.is_empty() {
            label.extend(c.to_uppercase());
        } else {
            label.extend(c.to_lowercase());
        }
    }
    label
}

/// The name a shortcut stores for the key at this place on the keyboard (its scan code, and
/// whether it is one of the extended keys). `None` for modifiers and keys Whirl cannot register.
pub fn key_code(scan: u8, extended: bool) -> Option<String> {
    let row = |first: u8, keys: &str| {
        let at = usize::from(scan.checked_sub(first)?);
        keys.chars().nth(at)
    };
    let name = |name: &str| Some(name.to_owned());
    if extended {
        return match scan {
            0x1c => name("NumpadEnter"),
            0x35 => name("NumpadDivide"),
            0x47 => name("Home"),
            0x48 => name("ArrowUp"),
            0x49 => name("PageUp"),
            0x4b => name("ArrowLeft"),
            0x4d => name("ArrowRight"),
            0x4f => name("End"),
            0x50 => name("ArrowDown"),
            0x51 => name("PageDown"),
            0x52 => name("Insert"),
            0x53 => name("Delete"),
            _ => None,
        };
    }
    if let Some(letter) = row(0x10, "QWERTYUIOP")
        .or_else(|| row(0x1e, "ASDFGHJKL"))
        .or_else(|| row(0x2c, "ZXCVBNM"))
    {
        return Some(format!("Key{letter}"));
    }
    if let Some(digit) = row(0x02, "1234567890") {
        return Some(format!("Digit{digit}"));
    }
    match scan {
        0x0c => name("Minus"),
        0x0d => name("Equal"),
        0x0e => name("Backspace"),
        0x1a => name("BracketLeft"),
        0x1b => name("BracketRight"),
        0x1c => name("Enter"),
        0x27 => name("Semicolon"),
        0x28 => name("Quote"),
        0x29 => name("Backquote"),
        0x2b => name("Backslash"),
        0x33 => name("Comma"),
        0x34 => name("Period"),
        0x35 => name("Slash"),
        0x37 => name("NumpadMultiply"),
        0x39 => name("Space"),
        0x3b..=0x44 => Some(format!("F{}", scan - 0x3a)),
        0x47..=0x49 => Some(format!("Numpad{}", scan - 0x47 + 7)),
        0x4a => name("NumpadSubtract"),
        0x4b..=0x4d => Some(format!("Numpad{}", scan - 0x4b + 4)),
        0x4e => name("NumpadAdd"),
        0x4f..=0x51 => Some(format!("Numpad{}", scan - 0x4f + 1)),
        0x52 => name("Numpad0"),
        0x53 => name("NumpadDecimal"),
        0x57 => name("F11"),
        0x58 => name("F12"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
