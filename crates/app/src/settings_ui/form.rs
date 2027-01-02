//! What the window shows for a state and what each edit does to it. No window code.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use whirl_core::config::{Action, Body, Child, Config, ConvertSource, Slot, SystemCommand, TextOp};
use whirl_core::convert::Setting;
use whirl_core::editor::{self, ActionAt, Dest, Editor, Refused, Spot};
use whirl_core::validate::is_editing_shortcut;

use super::wheel::keys;
use super::{builtin_icons, search, words};
use crate::settings::Icon;
mod model;

pub use model::{DELETED, ItemKey, LookPage, Model, NewWheel};

use super::pages;
use crate::settings::AppChoice;

pub const HINT_LINE: &str = "Drag to move. Click a submenu to open its ring.";
pub const EMPTY_LINE: &str = "This wheel is empty. Press Add item, or drag one here.";
pub const BAD_ADDRESS: &str = "Use a web address that starts with http:// or https://.";
pub const GETTING: &str = "Getting the icon...";

/// A control that holds a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Shortcut,
    HowToPick,
    Autostart,
    WebIcons,
    Font,
    FontSize,
    WheelSize,
    IconSize,
    IconWeight,
    WheelName,
    Name,
    /// The one line of text an action has, of the item or of a step.
    Value(Option<usize>),
    /// The keys recorder of the item or of a step.
    Keys,
    StepKeys(usize),
    /// The list of installed apps.
    App(Option<usize>),
    /// The one choice a system, text or convert action has.
    Pick(Option<usize>),
    /// The list of steps.
    Steps,
    StepKind(usize),
    Search,
    OwnGrid,
    BuiltinGrid,
    /// The program of a new wheel.
    Program,
    OutputFolder,
    PictureQuality,
    VideoSize,
    RemoveInfo,
    /// A converter option, by its place in the list.
    Convert(usize),
}

/// What a key does in a box that records a shortcut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recording {
    /// Tab and Alt+F4 do what they do everywhere.
    Pass,
    /// Escape moves the keyboard on to the next control.
    Next,
    /// Any other key is taken: see `Session::record`.
    Take,
}

/// The key numbers are those of [`keys`].
pub fn recording(key: u32, alt: bool) -> Recording {
    match key {
        keys::TAB => Recording::Pass,
        keys::F4 if alt => Recording::Pass,
        keys::ESCAPE => Recording::Next,
        _ => Recording::Take,
    }
}

impl Field {
    /// Keys are pressed into these, not typed.
    pub fn is_recorder(self) -> bool {
        matches!(self, Self::Shortcut | Self::Keys | Self::StepKeys(_))
    }
}

/// A button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Wheel(usize),
    NewWheel,
    General,
    Converter,
    Addons,
    /// The button of an add-on's row, by its place in the list: Download, Cancel or Remove.
    Addon(usize),
    AddonUpdate(usize),
    Add(Tile),
    /// A new item at the end of the chosen level.
    AddItem,
    /// Makes the selected item a submenu.
    Submenu,
    /// Makes the selected submenu a single item, asking first if that loses anything.
    Single,
    SingleYes,
    SingleNo,
    Bin,
    More,
    Duplicate,
    Delete,
    DeleteWheel,
    Icons,
    Automatic,
    ChooseIcon,
    PasteSvg,
    BrowseFile(Option<usize>),
    BrowseFolder(Option<usize>),
    AddStep,
    RemoveStep,
    NewEveryday,
    NewForApp,
    BrowseProgram,
    CreateForApp,
    Cancel,
    Reset,
    ResetYes,
    ResetNo,
    Retry,
    AllOptions,
    ResetLook,
}

/// How a button looks and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Push,
    /// A row of the left list, with its icon.
    Nav(&'static str),
    /// A new item of the row under the wheel; not on screen until "More" when false.
    Tile(bool),
    /// The icon of the selected item, drawn by us.
    Icon,
    /// At the right of a row's name line; not on screen when false.
    Row(bool),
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
        checked: bool,
        style: Style,
    },
    /// The steps of a combo, in a list that is reordered by dragging.
    Steps {
        names: Vec<String>,
        selected: Option<usize>,
    },
    /// Icons to pick from.
    Grid {
        field: Field,
        icons: Vec<Icon>,
        selected: Option<usize>,
    },
    Hint(String),
    Error(String),
    /// The name of a row, and its size beside it.
    Title {
        name: String,
        size: String,
    },
    /// A line that changes in place; no room when empty.
    Status {
        text: String,
        error: bool,
    },
    /// A bar, with room only while it is on screen.
    Progress {
        permille: u16,
        shown: bool,
    },
    /// A picture of the wheel in the look that is set.
    Preview,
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
            Self::Steps { .. } => (8, Some(Field::Steps), None),
            Self::Grid { field, .. } => (9, Some(*field), None),
            Self::Status { .. } => (10, None, None),
            Self::Progress { .. } => (11, None, None),
            Self::Title { .. } => (12, None, None),
            Self::Preview => (13, None, None),
        }
    }
}

pub fn button(cmd: Cmd, text: impl Into<String>) -> Item {
    Item::Button {
        cmd,
        text: text.into(),
        enabled: true,
        checked: false,
        style: Style::Push,
    }
}

fn styled(cmd: Cmd, text: impl Into<String>, style: Style, checked: bool) -> Item {
    Item::Button {
        cmd,
        text: text.into(),
        enabled: true,
        checked,
        style,
    }
}

pub fn line(field: Field, value: &str) -> Item {
    Item::Edit {
        field,
        value: value.to_owned(),
        limit: 0,
        lines: 1,
    }
}

fn choice<T: PartialEq>(field: Field, options: &[(T, &str)], current: &T) -> Item {
    Item::Choice {
        field,
        names: options.iter().map(|(_, name)| (*name).to_owned()).collect(),
        selected: options.iter().position(|(value, _)| value == current),
    }
}

/// The address a new website item starts with.
const PLACEHOLDER_SITE: &str = "https://example.com";

/// The kinds of item the row under the wheel offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    App,
    Folder,
    Website,
    Command,
    Shortcut,
    Text,
    Windows,
    Convert,
    Snip,
    OpenWindows,
    Submenu,
    Steps,
    TextAction,
    Switch,
}

pub const TILES: [(Tile, &str); 14] = [
    (Tile::App, "App"),
    (Tile::Folder, "File or folder"),
    (Tile::Website, "Website"),
    (Tile::Command, "Command"),
    (Tile::Shortcut, "Shortcut"),
    (Tile::Text, "Text"),
    (Tile::Windows, words::SYSTEM_TILE),
    (Tile::Convert, "Convert"),
    (Tile::Snip, "Snip"),
    (Tile::OpenWindows, "Open windows"),
    (Tile::Submenu, "Submenu"),
    (Tile::Steps, "Several steps"),
    (Tile::TextAction, "Text action"),
    (Tile::Switch, "Switch to app"),
];

impl Tile {
    pub fn name(self) -> &'static str {
        TILES
            .iter()
            .find(|(tile, _)| *tile == self)
            .map_or("", |(_, name)| name)
    }

    /// The icon a new item of this kind has until another is picked or arrives.
    pub fn icon(self) -> &'static str {
        match self {
            Self::App => "lib:app-window",
            Self::OpenWindows => "lib:displays",
            Self::Switch => "lib:layers",
            Self::Folder => "lib:folder",
            Self::Website => "lib:globe",
            Self::Command => "lib:terminal",
            Self::Shortcut => "lib:keyboard",
            Self::Text => "lib:clipboard",
            Self::Windows => "lib:lock",
            Self::Convert => "lib:swap",
            Self::Snip => "lib:crop",
            Self::Submenu => "lib:dial",
            Self::Steps => "lib:list-ordered",
            Self::TextAction => "lib:search",
        }
    }

    /// Whether its icon can be the thing's own.
    pub fn has_own_icon(self) -> bool {
        matches!(self, Self::App | Self::Folder | Self::Website)
    }

    /// A new item of this kind, filled in so that it can be saved at once.
    pub fn slot(self) -> Slot {
        let open = |target: &str| Action::Open {
            target: target.to_owned(),
        };
        let (app, folder) = (words::app(), words::folder());
        let (label, action) = match self {
            Self::App => (app.0.as_str(), open(&app.1)),
            Self::Folder => (folder.0.as_str(), open(&folder.1)),
            Self::Website => ("Website", open(PLACEHOLDER_SITE)),
            Self::Command => (
                "Command",
                Action::Run {
                    command: words::COMMAND.to_owned(),
                },
            ),
            Self::Shortcut => (
                "Shortcut",
                Action::Keys {
                    keys: "Ctrl+Shift+S".to_owned(),
                },
            ),
            Self::Text => (
                "Text",
                Action::Paste {
                    text: "Best regards".to_owned(),
                },
            ),
            Self::Windows => (
                "Lock",
                Action::System {
                    command: SystemCommand::Lock,
                },
            ),
            Self::Convert => (
                "Convert",
                Action::Convert {
                    source: ConvertSource::Pick,
                },
            ),
            Self::Snip => ("Snip", Action::Snip),
            Self::TextAction => ("Search", Action::Text { op: TextOp::Search }),
            Self::Switch => (
                "Switch",
                Action::Switch {
                    exe: words::SWITCH_TO.to_owned(),
                },
            ),
            Self::Steps => (
                "Steps",
                Action::Combo {
                    steps: vec![open(&app.1), open(&folder.1)],
                },
            ),
            Self::OpenWindows | Self::Submenu => ("Windows", Action::Snip),
        };
        let mut slot = editor::fresh(label, self.icon(), action);
        match self {
            Self::OpenWindows => slot.body = Body::OpenWindows,
            Self::Submenu => {
                "Submenu".clone_into(&mut slot.label);
                let first = Self::App.slot();
                slot.body = Body::Ring(vec![Child {
                    items: Vec::new(),
                    id: first.id,
                    label: first.label,
                    icon: first.icon,
                    action: Some(open(&app.1)),
                }]);
            }
            _ => {}
        }
        slot
    }

    /// Which kind an item is.
    pub fn of(action: &Action) -> Self {
        match action {
            Action::Open { target } => {
                let lower = target.to_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    Self::Website
                } else if words::is_app(&lower) {
                    Self::App
                } else {
                    Self::Folder
                }
            }
            Action::Run { .. } => Self::Command,
            Action::Keys { .. } => Self::Shortcut,
            Action::Paste { .. } => Self::Text,
            Action::System { .. } => Self::Windows,
            Action::Convert { .. } => Self::Convert,
            Action::Snip => Self::Snip,
            Action::Text { .. } => Self::TextAction,
            Action::Switch { .. } => Self::Switch,
            Action::Combo { .. } => Self::Steps,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Wheels,
    General,
    Converter,
    Addons,
}

/// No `Debug`, for the same reason as [`Item`].
pub enum Value {
    Text(String),
    Index(usize),
}

pub fn push_error(out: &mut Vec<Item>, error: Option<String>) {
    if let Some(error) = error {
        out.push(Item::Error(error));
    }
}

/// The left column.
pub fn nav(model: &Model) -> Vec<Item> {
    let c = model.config();
    let here =
        |id: &str| model.page == Page::Wheels && model.new_wheel.is_none() && model.wheel == id;
    let mut at = 0;
    let mut row = |out: &mut Vec<Item>, name: String, id: &str, icon: &'static str| {
        out.push(styled(Cmd::Wheel(at), name, Style::Nav(icon), here(id)));
        at += 1;
    };
    let mut out = vec![Item::Label("Everyday".into())];
    for set in &c.sets {
        let name = if set.name.is_empty() {
            "Untitled wheel"
        } else {
            &set.name
        };
        row(&mut out, name.to_owned(), &set.id, "lib:dial");
    }
    out.push(Item::Label("With selected text".into()));
    row(&mut out, "Selected text".to_owned(), &c.text.id, "lib:text");
    if !c.apps.is_empty() {
        out.push(Item::Label("Only in one app".into()));
        for app in &c.apps {
            let name = if app.set.name.is_empty() {
                &app.exe
            } else {
                &app.set.name
            };
            row(&mut out, name.clone(), &app.set.id, "lib:app-window");
        }
    }
    let new = model.page == Page::Wheels && model.new_wheel.is_some();
    out.push(styled(Cmd::NewWheel, "+ New wheel", Style::Nav(""), new));
    out.push(Item::Label("Whirl".into()));
    let general = model.page == Page::General;
    out.push(styled(
        Cmd::General,
        "General",
        Style::Nav("lib:settings"),
        general,
    ));
    let converter = model.page == Page::Converter;
    out.push(styled(
        Cmd::Converter,
        "Converter",
        Style::Nav("lib:swap"),
        converter,
    ));
    if model.addons.shown {
        out.push(styled(
            Cmd::Addons,
            "Add-ons",
            Style::Nav("lib:plug"),
            model.page == Page::Addons,
        ));
    }
    out
}

/// The kinds the row shows before "More" is pressed.
const COMMON: [Tile; 7] = [
    Tile::App,
    Tile::Folder,
    Tile::Website,
    Tile::Command,
    Tile::Shortcut,
    Tile::Text,
    Tile::Submenu,
];

/// The row of new items under the wheel, and the bin. The less common kinds are there all the
/// time, and on screen once "More" is pressed.
pub fn tray(more: bool) -> Vec<Item> {
    let tile =
        |tile: Tile, shown: bool| styled(Cmd::Add(tile), tile.name(), Style::Tile(shown), false);
    let others = TILES
        .iter()
        .filter(|(t, _)| !COMMON.contains(t) && words::offered(*t));
    COMMON
        .iter()
        .map(|&t| tile(t, true))
        .chain([styled(Cmd::More, "More", Style::Tile(true), more)])
        .chain(others.map(|&(t, _)| tile(t, more)))
        .chain([styled(Cmd::Bin, "Bin", Style::Tile(true), false)])
        .chain([styled(Cmd::AddItem, "Add item", Style::Tile(true), false)])
        .collect()
}

/// The one field an action needs.
fn action_items(out: &mut Vec<Item>, model: &Model, action: &Action, step: Option<usize>) {
    // What was typed and is not stored stays in the box.
    let typed = model.typed_at(step);
    let text = |out: &mut Vec<Item>, label: &'static str, value: &str| {
        out.push(Item::Label(label.into()));
        out.push(line(Field::Value(step), typed.unwrap_or(value)));
    };
    match action {
        Action::Open { target } => match Tile::of(action) {
            Tile::Website => text(out, "Address", target),
            Tile::App => {
                let mut names = vec!["Choose an app".to_owned()];
                names.extend(model.apps.iter().map(|app| app.name.clone()));
                let found = model.apps.iter().position(|app| app.target == *target);
                out.push(Item::Label("Which app?".into()));
                out.push(Item::Choice {
                    field: Field::App(step),
                    names,
                    selected: Some(found.map_or(0, |i| i + 1)),
                });
                out.push(button(Cmd::BrowseFile(step), "Browse..."));
                let why = model.apps_error.as_ref().map(|e| {
                    format!("The installed apps could not be listed: {e}. Use Browse instead.")
                });
                push_error(out, why);
                out.push(Item::Label("Program or shortcut".into()));
                out.push(line(Field::Value(step), typed.unwrap_or(target)));
            }
            _ => {
                text(out, "Which file or folder?", target);
                out.push(button(Cmd::BrowseFile(step), "Browse file..."));
                out.push(button(Cmd::BrowseFolder(step), "Browse folder..."));
            }
        },
        Action::Run { command } => text(out, "Command line", command),
        Action::Switch { exe } => text(out, "Program", exe),
        Action::Keys { keys } => {
            out.push(Item::Label("Keys to press".into()));
            out.push(line(step.map_or(Field::Keys, Field::StepKeys), keys));
            out.push(Item::Hint(
                "Click the box above and press the keys.".to_owned(),
            ));
            text(out, "Or type them. Several in a row work too.", keys);
        }
        Action::Paste { text } => {
            out.push(Item::Label("Text to paste".into()));
            out.push(Item::Edit {
                field: Field::Value(step),
                value: text.clone(),
                limit: 0,
                lines: 3,
            });
        }
        Action::System { command } => {
            out.push(Item::Label("Does what?".into()));
            out.push(choice(Field::Pick(step), &editor::SYSTEM_COMMANDS, command));
        }
        Action::Text { op } => {
            out.push(Item::Label("Does what with the text?".into()));
            out.push(choice(Field::Pick(step), &editor::TEXT_OPS, op));
        }
        Action::Convert { source } => {
            out.push(Item::Label("Which file?".into()));
            out.push(choice(Field::Pick(step), &editor::CONVERT_SOURCES, source));
        }
        Action::Snip => out.push(Item::Hint(words::SNIP_HINT.to_owned())),
        Action::Combo { .. } => {}
    }
    if typed.is_some() {
        out.push(Item::Error(BAD_ADDRESS.to_owned()));
    }
    push_error(out, model.action_error(step));
}

/// A step in a few words.
fn step_name(i: usize, step: &Action) -> String {
    let what = match step {
        Action::Open { target: value }
        | Action::Run { command: value }
        | Action::Keys { keys: value }
        | Action::Switch { exe: value }
        | Action::Paste { text: value } => value.lines().next().unwrap_or(""),
        _ => "",
    };
    format!("{}. {} {what}", i + 1, Tile::of(step).name())
}

fn steps_items(out: &mut Vec<Item>, model: &Model, steps: &[Action]) {
    let at = model.step.min(steps.len().saturating_sub(1));
    out.push(Item::Label("Steps, drag to reorder".into()));
    out.push(Item::Steps {
        names: steps
            .iter()
            .enumerate()
            .map(|(i, step)| step_name(i, step))
            .collect(),
        selected: Some(at),
    });
    let mut add = button(Cmd::AddStep, "Add step");
    let mut remove = button(Cmd::RemoveStep, format!("Delete step {}", at + 1));
    if let Item::Button { enabled, .. } = &mut add {
        *enabled = steps.len() < editor::MAX_STEPS;
    }
    if let Item::Button { enabled, .. } = &mut remove {
        *enabled = steps.len() > editor::MIN_STEPS;
    }
    out.push(add);
    out.push(remove);
    // A step is never a combo itself, even if a hand-edited file says so.
    let Some(step) = steps.get(at).filter(|s| !matches!(s, Action::Combo { .. })) else {
        return;
    };
    let kind = editor::kind_of(step);
    out.push(Item::Label(format!("Step {} does", at + 1).into()));
    out.push(choice(
        Field::StepKind(at),
        &editor::kind_options(kind, true),
        &kind,
    ));
    action_items(out, model, step, Some(at));
}

/// The icon grid: Automatic, the user's own, then all that come with Whirl.
fn icon_items(out: &mut Vec<Item>, model: &Model, tile: Option<Tile>, current: &str) {
    if tile.is_some_and(Tile::has_own_icon) {
        out.push(button(Cmd::Automatic, "Automatic"));
    }
    out.push(Item::Heading("Your own".to_owned()));
    if !model.own.is_empty() {
        out.push(Item::Label("Your own icons".into()));
        out.push(Item::Grid {
            field: Field::OwnGrid,
            selected: model.own.iter().position(|i| i.name == current),
            icons: model.own.clone(),
        });
        out.push(Item::Hint(
            "Delete or a right click deletes one of yours.".to_owned(),
        ));
    }
    out.push(button(Cmd::ChooseIcon, "Choose file..."));
    out.push(button(Cmd::PasteSvg, "Paste SVG"));
    out.push(Item::Heading("All icons".to_owned()));
    out.push(Item::Label("Search icons".into()));
    out.push(line(Field::Search, &model.search));
    let builtin = builtin_icons();
    let icons: Vec<Icon> = search(&builtin, &model.search)
        .into_iter()
        .cloned()
        .collect();
    if icons.is_empty() {
        out.push(Item::Hint("No icon matches.".to_owned()));
    } else {
        out.push(Item::Label("Icons".into()));
        out.push(Item::Grid {
            field: Field::BuiltinGrid,
            selected: icons.iter().position(|i| i.name == current),
            icons,
        });
    }
}

fn new_wheel_items(model: &Model, new: &NewWheel) -> Vec<Item> {
    let mut out = vec![Item::Heading("New wheel".to_owned())];
    if new.for_app {
        let mut names = vec!["Choose an open app".to_owned()];
        names.extend(model.programs.iter().cloned());
        let found = model.programs.iter().position(|p| *p == new.program);
        out.push(Item::Label("Which app?".into()));
        out.push(Item::Choice {
            field: Field::Program,
            names,
            selected: Some(found.map_or(0, |i| i + 1)),
        });
        out.push(button(Cmd::BrowseProgram, "Browse..."));
        if !new.program.is_empty() {
            out.push(Item::Hint(format!("For {}", new.program)));
        }
        let mut create = button(Cmd::CreateForApp, "Create wheel");
        if let Item::Button { enabled, .. } = &mut create {
            *enabled = editor::new_app_exe(model.config(), &new.program).is_some();
        }
        out.push(create);
    } else {
        out.push(Item::Hint(
            "An everyday wheel, or one that shows only in one app?".to_owned(),
        ));
        out.push(button(Cmd::NewEveryday, "Everyday"));
        out.push(button(Cmd::NewForApp, "For one app"));
    }
    out.push(button(Cmd::Cancel, "Cancel"));
    out
}

fn wheel_items(model: &Model) -> Vec<Item> {
    let c = model.config();
    let name = editor::find_wheel(c, &model.wheel).map_or("", |w| &w.name);
    let mut out = vec![
        Item::Heading("This wheel".to_owned()),
        Item::Label("Wheel name".into()),
        line(Field::WheelName, name),
    ];
    push_error(
        &mut out,
        model.error_at(&format!("{}.name", model.wheel_path())),
    );
    if let Some(app) = c.apps.iter().find(|a| a.set.id == model.wheel) {
        out.push(Item::Hint(format!("Shows only in {}", app.exe)));
    }
    if editor::can_remove_wheel(c, &model.wheel) {
        out.push(button(Cmd::DeleteWheel, "Delete wheel"));
    }
    out
}

/// The panel on the right of the wheel.
fn panel_items(model: &Model) -> Vec<Item> {
    if let Some(new) = &model.new_wheel {
        return new_wheel_items(model, new);
    }
    if model.hub {
        return wheel_items(model);
    }
    let Some(face) = model.face() else {
        let mut out = vec![
            Item::Heading("Empty wheel".to_owned()),
            Item::Hint(
                "Press Add item, or drag something from the row below the wheel here.".to_owned(),
            ),
        ];
        push_error(&mut out, model.message.clone());
        return out;
    };
    let tile = face.action.map(Tile::of);
    let heading = match (tile, face.count) {
        (Some(tile), _) => tile.name(),
        (None, Some(_)) => "Submenu",
        _ => "Open windows",
    };
    let path = model.item_path();
    let mut out = vec![
        Item::Heading(heading.to_owned()),
        styled(Cmd::Icons, "Change icon", Style::Icon, model.icons),
    ];
    if model.getting() {
        out.push(Item::Hint(GETTING.to_owned()));
    } else if let Some(error) = model.key().and_then(|k| model.icon_errors.get(&k)) {
        out.push(Item::Hint(error.clone()));
    }
    push_error(&mut out, model.error_at(&format!("{path}.icon")));
    if model.icons {
        icon_items(&mut out, model, tile, face.icon);
        return out;
    }
    out.push(Item::Label("Name".into()));
    out.push(Item::Edit {
        field: Field::Name,
        value: face.label.to_owned(),
        limit: 10,
        lines: 1,
    });
    push_error(&mut out, model.error_at(&format!("{path}.label")));
    match (face.action, face.count) {
        (Some(Action::Combo { steps }), _) => {
            steps_items(&mut out, model, steps);
            push_error(&mut out, model.action_error(None));
        }
        (Some(action), _) => action_items(&mut out, model, action, None),
        (None, Some(n)) => {
            let items = if n == 1 { "item" } else { "items" };
            out.push(Item::Hint(match model.sel {
                Spot::Slot(_) => format!(
                    "{n} {items}. They are on the outer ring: click one to change it, or drop \
                     new ones there."
                ),
                _ => format!("{n} {items}, on the third level: click one to change it."),
            }));
        }
        (None, None) => out.push(Item::Hint(
            "Lists open application windows when activated.".to_owned(),
        )),
    }
    // The third level holds no submenu.
    if face.action.is_some() && !matches!(model.sel, Spot::Sub(..)) {
        out.push(button(Cmd::Submenu, "Make it a submenu"));
    }
    if face.count.is_some() {
        if model.confirm_flat {
            out.push(Item::Hint(
                "Only its first action stays. The rest of this submenu is deleted.".to_owned(),
            ));
            out.push(button(Cmd::SingleYes, "Delete the rest"));
            out.push(button(Cmd::SingleNo, "Keep the submenu"));
        } else {
            out.push(button(Cmd::Single, "Make it a single item"));
        }
    }
    out.push(button(Cmd::Duplicate, "Duplicate"));
    out.push(button(Cmd::Delete, "Delete"));
    out
}

/// The scrolling column on the right: the panel, or the whole of another page.
pub fn items(model: &Model) -> Vec<Item> {
    match model.page {
        Page::Wheels => panel_items(model),
        Page::General => pages::general(model),
        Page::Converter => pages::converter(model),
        Page::Addons => model.addons.items(),
    }
}

/// Applies a typed or picked value. `Autostart` is the app's, not the config's.
pub fn change(model: &mut Model, field: Field, value: Value) {
    match (field, value) {
        (Field::WheelName, Value::Text(name)) => {
            let wheel = model.wheel.clone();
            let tag = format!("wheel-name:{wheel}");
            model
                .editor
                .apply(Some(&tag), |c| editor::rename_wheel(c, &wheel, &name));
        }
        (Field::Name, Value::Text(text)) => {
            let (wheel, at) = (model.wheel.clone(), model.sel);
            let tag = format!("{wheel}:{at:?}:name");
            model.editor.apply(Some(&tag), |c| {
                Model::face_mut(c, &wheel, at, |label, _| *label = text);
            });
        }
        (Field::Value(step), Value::Text(text)) => model.type_value(step, text),
        (Field::App(step), Value::Index(i)) => {
            if let Some(app) = i.checked_sub(1).and_then(|i| model.apps.get(i)) {
                let target = app.target.clone();
                model.set_value(step, target, false);
            }
        }
        (Field::Pick(step), Value::Index(i)) => model.pick_of(step, i),
        (Field::Steps, Value::Index(i)) => model.step = i,
        (Field::StepKind(step), Value::Index(i)) => {
            let mut changed = false;
            model.action(Some(step), None, |action| {
                let current = editor::kind_of(action);
                if let Some(&(kind, _)) = editor::kind_options(current, true).get(i)
                    && kind != current
                {
                    *action = editor::default_action(kind);
                    changed = true;
                }
            });
            if changed {
                model.drop_typed_steps(Some(step));
            }
        }
        (Field::Search, Value::Text(text)) => model.search = text,
        (Field::Program, Value::Index(i)) => {
            let program = i
                .checked_sub(1)
                .and_then(|i| model.programs.get(i))
                .cloned();
            if let Some(new) = &mut model.new_wheel {
                new.program = program.unwrap_or_default();
            }
        }
        (field, value) => pages::change(model, field, value),
    }
}

/// A chord pressed in the shortcut or keys field: modifiers in the order they are stored, and
/// the key.
pub fn record(model: &mut Model, field: Field, [ctrl, alt, shift, win]: [bool; 4], code: &str) {
    let mods: Vec<&str> = [
        (ctrl, "Ctrl"),
        (alt, "Alt"),
        (shift, "Shift"),
        (win, "Super"),
    ]
    .into_iter()
    .filter_map(|(held, name)| held.then_some(name))
    .collect();
    let chord = mods
        .iter()
        .copied()
        .chain([code])
        .collect::<Vec<_>>()
        .join("+");
    let step = match field {
        Field::Keys => None,
        Field::StepKeys(step) => Some(step),
        _ => {
            if mods.is_empty() {
                return;
            }
            model.shortcut_refused = is_editing_shortcut(&chord);
            if !model.shortcut_refused {
                model.editor.apply(None, |c| c.hotkey = chord);
            }
            return;
        }
    };
    // Keys to press may be any key, with or without modifiers.
    model.set_value(step, editor::shortcut_label(&chord), false);
}

#[cfg(test)]
mod tests;
