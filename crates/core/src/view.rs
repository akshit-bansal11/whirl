//! What the wheel window is told to draw. It never carries a command or a path.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{
    Action, Body, Child, Config, MAX_CHILDREN, MAX_OPTIONS, SLOTS, SetDef, Slot, SystemCommand,
};
use crate::convert::{ConvertOp, Menu, MenuChoice};
use crate::picture_icon;

/// How long a hold must have lasted. The wheel fills its ring in 1600 ms.
const HOLD_CONFIRM_MS: u64 = 1550;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Hotkey,
    Drag,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelModel {
    pub session: u32,
    pub mode: Mode,
    pub title: String,
    pub waiting: bool,
    pub sets: Vec<ViewSet>,
    pub active_set: u8,
    pub note: Option<Note>,
    /// The entries are not there yet: this is said in the middle meanwhile.
    pub loading: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewSet {
    pub id: String,
    pub name: String,
    pub slots: Vec<Option<ViewItem>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewItem {
    pub label: String,
    pub icon: String,
    pub hold: bool,
    pub lazy: bool,
    pub children: Option<Vec<ViewItem>>,
    pub default_child: Option<u8>,
    /// A file dropped on the item itself runs it, though it also has a ring.
    pub direct: bool,
    /// A longer line shown for the highlighted item, such as a window title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Why it cannot be used, in a few words. It is drawn dimmed and picking it does nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItemRef {
    pub set: String,
    pub slot: u8,
    pub child: Option<u8>,
    /// The place among the options of the child.
    #[serde(default)]
    pub sub: Option<u8>,
}

/// What picking an item does. It stays on the Rust side.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionAction {
    Config(Action),
    /// Brings a window from the open-windows ring to the front.
    Focus(isize),
    /// Converts the files of the session.
    Convert(ConvertOp),
}

/// Which wheel to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context<'a> {
    Everyday,
    /// Text is selected.
    Text,
    /// A listed app is in front: its exe name, lowercased.
    App(&'a str),
}

/// One showing of the wheel: what is drawn, and what each item runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub model: WheelModel,
    pub actions: HashMap<ItemRef, SessionAction>,
    /// The files to convert. They never reach the wheel page or the log.
    pub files: Vec<PathBuf>,
    /// The selected text the text actions work on. It is gone when the session is.
    pub selection: Option<String>,
}

/// Actions that destroy work or data are confirmed by holding.
pub fn needs_hold(action: &SessionAction) -> bool {
    matches!(action, SessionAction::Config(action) if is_destructive(action))
}

fn is_destructive(action: &Action) -> bool {
    match action {
        Action::System { command } => matches!(
            command,
            SystemCommand::Restart | SystemCommand::ShutDown | SystemCommand::ClearClipboardHistory
        ),
        Action::Combo { steps } => steps.iter().any(is_destructive),
        _ => false,
    }
}

/// The action behind `item` in the open session, if both are real.
pub fn lookup<'a>(
    open: Option<&'a Session>,
    session: u32,
    item: &ItemRef,
) -> Result<&'a SessionAction, String> {
    let open = open
        .filter(|s| s.model.session == session)
        .ok_or("Stale session")?;
    Ok(open.actions.get(item).ok_or("Unknown item")?)
}

/// Ends the session and hands out what `item` runs. An action that needs a hold is refused, and the
/// session kept, unless `hold` confirms it.
pub fn take_action(
    open: &mut Option<Session>,
    hold: &mut Hold,
    session: u32,
    item: &ItemRef,
    now_ms: u64,
) -> Result<(SessionAction, Session), String> {
    let action = lookup(open.as_ref(), session, item)?.clone();
    if needs_hold(&action) && !hold.confirm(item, now_ms) {
        return Err("Hold to confirm".to_owned());
    }
    Ok((action, open.take().ok_or("Stale session")?))
}

/// The most windows the ring shows, and the longest label of one.
const MAX_WINDOWS: usize = MAX_CHILDREN;
const LABEL_CHARS: usize = 10;

/// The program's name: its exe without ".exe", capitalised and cut to a label.
fn program_name(exe: &str) -> String {
    let stem = exe
        .rsplit_once('.')
        .filter(|(_, end)| end.eq_ignore_ascii_case("exe"))
        .map_or(exe, |(stem, _)| stem);
    let mut chars = stem.chars();
    chars.next().map_or_else(
        || "Window".to_owned(),
        |first| {
            first
                .to_uppercase()
                .chain(chars)
                .take(LABEL_CHARS)
                .collect()
        },
    )
}

/// Fills the open-windows ring at `item` with `windows` (handle, exe and title), replacing what an
/// earlier call put there. Windows without a title are left out.
pub fn add_windows(
    open: &mut Session,
    item: &ItemRef,
    windows: &[(isize, String, String)],
) -> Result<Vec<ViewItem>, String> {
    let lazy = item.child.is_none()
        && open
            .model
            .sets
            .iter()
            .find(|set| set.id == item.set)
            .and_then(|set| set.slots.get(usize::from(item.slot))?.as_ref())
            .is_some_and(|slot| slot.lazy);
    if !lazy {
        return Err("Unknown item".to_owned());
    }
    open.actions
        .retain(|at, _| at.set != item.set || at.slot != item.slot);
    let titled = windows
        .iter()
        .filter(|(_, _, title)| !title.trim().is_empty());
    Ok((0u8..)
        .zip(titled.take(MAX_WINDOWS))
        .map(|(index, (hwnd, exe, title))| {
            let at = ItemRef {
                child: Some(index),
                ..item.clone()
            };
            open.actions.insert(at, SessionAction::Focus(*hwnd));
            ViewItem {
                label: program_name(exe),
                icon: "AppWindow".to_owned(),
                hold: false,
                lazy: false,
                children: None,
                default_child: None,
                direct: false,
                detail: Some(title.trim().to_owned()),
                off: None,
            }
        })
        .collect())
}

pub fn config_session(cfg: &Config, ctx: Context<'_>, session: u32, mode: Mode) -> Session {
    // The wheel for the moment comes first, with the everyday sets behind it.
    let first = match ctx {
        Context::Everyday => None,
        Context::Text => Some(&cfg.text),
        Context::App(exe) => cfg.apps.iter().find(|a| a.exe == exe).map(|a| &a.set),
    };
    let mut actions = HashMap::new();
    let sets = first
        .into_iter()
        .chain(&cfg.sets)
        .map(|set| view_set(set, &mut actions))
        .collect();
    let model = WheelModel {
        session,
        mode,
        title: first.map_or_else(|| "Whirl".to_owned(), |set| set.name.clone()),
        waiting: false,
        sets,
        active_set: 0,
        note: None,
        loading: None,
    };
    Session {
        model,
        actions,
        files: Vec::new(),
        selection: None,
    }
}

fn plain(label: &str, icon: &str) -> ViewItem {
    ViewItem {
        label: label.to_owned(),
        icon: icon.to_owned(),
        hold: false,
        lazy: false,
        children: None,
        default_child: None,
        direct: false,
        detail: None,
        off: None,
    }
}

/// The ids of the converter's pages, by their title.
fn page_id(title: &str) -> &'static str {
    match title {
        "Edit" => "tools",
        "Edit 2" => "tools2",
        "Convert 2" => "more",
        _ => "convert",
    }
}

/// Whether `set` is a page of the converter.
pub fn is_converter(set: &str) -> bool {
    matches!(set, "convert" | "more" | "tools" | "tools2")
}

/// The pages of the converter wheel, as `whirl-convert menu` listed them.
pub fn convert_session(menu: &Menu, title: String, session: u32, mode: Mode) -> Session {
    let mut actions = HashMap::new();
    let sets =
        menu.pages
            .iter()
            .take(4)
            .map(|page| {
                let set = page_id(&page.title);
                let slots = (0u8..)
                    .zip(page.items.iter().take(SLOTS))
                    .map(|(slot, item)| {
                        let at = ItemRef {
                            set: set.to_owned(),
                            slot,
                            child: None,
                            sub: None,
                        };
                        let mut view = plain(&item.label, &item.icon);
                        view.off.clone_from(&item.off);
                        // Nothing under an entry that cannot be used can be reached.
                        if view.off.is_some() {
                            return Some(view);
                        }
                        if !item.choose {
                            let op = ConvertOp {
                                to: item.id.clone(),
                                option: None,
                                join: item.join,
                            };
                            actions.insert(at.clone(), SessionAction::Convert(op));
                        }
                        if !item.options.is_empty() {
                            view.direct = !item.choose;
                            let children = (0u8..).zip(item.options.iter().take(MAX_CHILDREN)).map(
                                |(child, option)| {
                                    let at = ItemRef {
                                        child: Some(child),
                                        ..at.clone()
                                    };
                                    view_choice(&item.id, &item.icon, option, at, &mut actions)
                                },
                            );
                            view.children = Some(children.collect());
                        }
                        Some(view)
                    });
                ViewSet {
                    id: set.to_owned(),
                    name: page.title.clone(),
                    slots: slots.collect(),
                }
            })
            .collect();
    Session {
        model: WheelModel {
            session,
            mode,
            title,
            waiting: false,
            sets,
            active_set: 0,
            note: None,
            loading: None,
        },
        actions,
        files: Vec::new(),
        selection: None,
    }
}

/// An option of a converter entry, with its own options behind it.
fn view_choice(
    id: &str,
    parent: &str,
    choice: &MenuChoice,
    at: ItemRef,
    actions: &mut HashMap<ItemRef, SessionAction>,
) -> ViewItem {
    let icon = choice.icon.as_deref().unwrap_or(parent);
    let mut view = plain(&choice.label, icon);
    view.detail.clone_from(&choice.note);
    view.off.clone_from(&choice.off);
    if view.off.is_some() {
        return view;
    }
    // The wheel is three levels deep at most: an option of an option is a leaf.
    if choice.options.is_empty() || at.sub.is_some() {
        let op = ConvertOp {
            to: id.to_owned(),
            option: Some(choice.id.clone()),
            join: choice.join,
        };
        actions.insert(at, SessionAction::Convert(op));
    } else {
        let options = (0u8..).zip(choice.options.iter().take(MAX_OPTIONS));
        let children = options.map(|(index, option)| {
            let at = ItemRef {
                sub: Some(index),
                ..at.clone()
            };
            view_choice(id, icon, option, at, actions)
        });
        view.children = Some(children.collect());
    }
    view
}

fn view_set(set: &SetDef, actions: &mut HashMap<ItemRef, SessionAction>) -> ViewSet {
    let slots = (0u8..)
        .zip(&set.slots)
        .map(|(index, slot)| {
            let at = ItemRef {
                set: set.id.clone(),
                slot: index,
                child: None,
                sub: None,
            };
            Some(view_slot(slot, at, actions))
        })
        .collect();
    ViewSet {
        id: set.id.clone(),
        name: set.name.clone(),
        slots,
    }
}

fn view_slot(slot: &Slot, at: ItemRef, actions: &mut HashMap<ItemRef, SessionAction>) -> ViewItem {
    let mut item = ViewItem {
        label: slot.label.clone(),
        icon: picture_icon::shown(
            &slot.icon,
            match &slot.body {
                Body::Action(action) => Some(action),
                _ => None,
            },
        ),
        hold: false,
        lazy: false,
        children: None,
        default_child: None,
        direct: false,
        detail: None,
        off: None,
    };
    match &slot.body {
        Body::Action(action) => item.hold = register(action, at, actions),
        Body::Ring(children) => {
            let children = (0u8..).zip(children).map(|(index, child)| {
                let at = ItemRef {
                    child: Some(index),
                    ..at.clone()
                };
                view_child(child, at, actions)
            });
            item.children = Some(children.collect());
        }
        Body::OpenWindows => item.lazy = true,
    }
    item
}

/// An item of a submenu, with the third level behind it.
fn view_child(
    child: &Child,
    at: ItemRef,
    actions: &mut HashMap<ItemRef, SessionAction>,
) -> ViewItem {
    let mut view = plain(
        &child.label,
        &picture_icon::shown(&child.icon, child.action.as_ref()),
    );
    if let Some(action) = &child.action {
        view.hold = register(action, at, actions);
    } else {
        let items = (0u8..).zip(&child.items).map(|(index, item)| {
            let at = ItemRef {
                sub: Some(index),
                ..at.clone()
            };
            view_child(item, at, actions)
        });
        view.children = Some(items.collect());
    }
    view
}

/// Records what `at` runs and returns whether it needs a hold.
fn register(action: &Action, at: ItemRef, actions: &mut HashMap<ItemRef, SessionAction>) -> bool {
    let action = SessionAction::Config(action.clone());
    let hold = needs_hold(&action);
    actions.insert(at, action);
    hold
}

/// The hold in progress, timed here so the wheel page cannot skip it.
#[derive(Debug, Default)]
pub struct Hold {
    armed: Option<(ItemRef, u64)>,
}

impl Hold {
    pub fn begin(&mut self, item: ItemRef, now_ms: u64) {
        self.armed = Some((item, now_ms));
    }

    pub fn cancel(&mut self) {
        self.armed = None;
    }

    /// True when `item` has been held long enough. Disarms either way.
    pub fn confirm(&mut self, item: &ItemRef, now_ms: u64) -> bool {
        self.armed.take().is_some_and(|(held, since)| {
            held == *item && now_ms.saturating_sub(since) >= HOLD_CONFIRM_MS
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::defaults;

    fn at(set: &str, slot: u8, child: Option<u8>) -> ItemRef {
        ItemRef {
            set: set.to_owned(),
            slot,
            child,
            sub: None,
        }
    }

    fn everyday(cfg: &Config) -> Session {
        config_session(cfg, Context::Everyday, 7, Mode::Hotkey)
    }

    fn system(command: SystemCommand) -> Action {
        Action::System { command }
    }

    #[test]
    fn every_converter_ref_resolves_to_its_op() {
        let menu: Menu = serde_json::from_str(
            r#"{"pages":[{"title":"Convert","items":[
                {"id":"png","label":"PNG","icon":"Image"},
                {"id":"jpg","label":"JPG","icon":"Image","options":[{"id":"small","label":"Small","icon":"Film"}]},
                {"id":"pdf","label":"PDF","icon":"FileText","choose":true,
                 "options":[{"id":"one","label":"One PDF","join":true}]}]},
                {"title":"Edit","items":[{"id":"half","label":"Half","icon":"Minimize2"}]}]}"#,
        )
        .expect("menu");
        let session = convert_session(&menu, "2 files".to_owned(), 3, Mode::Drag);
        let sets = &session.model.sets;
        assert_eq!(
            [sets[0].id.as_str(), sets[1].id.as_str()],
            ["convert", "tools"]
        );
        assert_eq!(sets[0].slots.len(), 3);
        let open = Some(&session);
        let op = |to: &str, option: Option<&str>, join| {
            SessionAction::Convert(ConvertOp {
                to: to.to_owned(),
                option: option.map(str::to_owned),
                join,
            })
        };
        let found = |slot, child| lookup(open, 3, &at("convert", slot, child)).cloned();
        assert_eq!(found(0, None), Ok(op("png", None, false)));
        assert_eq!(found(1, None), Ok(op("jpg", None, false)));
        assert_eq!(found(1, Some(0)), Ok(op("jpg", Some("small"), false)));
        assert!(found(2, None).is_err());
        assert_eq!(found(2, Some(0)), Ok(op("pdf", Some("one"), true)));
        let direct: Vec<bool> = sets[0].slots.iter().flatten().map(|s| s.direct).collect();
        assert_eq!(direct, [false, true, false]);
        let child = |slot: usize| {
            let slot = sets[0].slots[slot].as_ref().expect("slot");
            slot.children.as_ref().expect("ring")[0].icon.clone()
        };
        assert_eq!(
            [child(1), child(2)],
            ["Film", "FileText"],
            "its own, else the parent's"
        );
        assert!(session.files.is_empty());
    }

    #[test]
    fn model_shows_the_everyday_sets() {
        let session = everyday(&defaults());
        assert_eq!(session.model.session, 7);
        let ids: Vec<&str> = session.model.sets.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["everyday", "more"]);
    }

    #[test]
    fn selected_text_and_listed_apps_get_their_own_first_set() {
        let cfg = defaults();
        for (context, id, title) in [
            (Context::Text, "text", "Selected text"),
            (Context::App("code.exe"), "vscode", "VS Code"),
            (Context::App("other.exe"), "everyday", "Whirl"),
        ] {
            let model = config_session(&cfg, context, 7, Mode::Hotkey).model;
            let mut ids: Vec<&str> = model.sets.iter().map(|s| s.id.as_str()).collect();
            assert_eq!((model.active_set, model.title.as_str()), (0, title));
            assert_eq!(ids.remove(0), id);
            let behind: &[&str] = if id == "everyday" {
                &["more"]
            } else {
                &["everyday", "more"]
            };
            assert_eq!(ids, behind);
        }
    }

    #[test]
    fn refs_resolve_to_their_action() {
        let session = everyday(&defaults());
        let notepad = SessionAction::Config(Action::Open {
            target: "notepad.exe".to_owned(),
        });
        assert_eq!(
            session.actions.get(&at("everyday", 0, Some(0))),
            Some(&notepad)
        );
        assert_eq!(
            session.actions.get(&at("everyday", 4, None)),
            Some(&SessionAction::Config(Action::Snip))
        );
    }

    #[test]
    fn empty_slot_ring_parent_and_dynamic_ring_have_no_action() {
        let session = everyday(&defaults());
        for item in [
            at("more", 6, None),
            at("everyday", 0, None),
            at("everyday", 5, None),
        ] {
            assert_eq!(session.actions.get(&item), None, "{item:?}");
        }
        assert!(session.model.sets[1].slots.len() < 8);
        let windows = session.model.sets[0].slots[5].as_ref().unwrap();
        assert!(windows.lazy && windows.children.is_none());
    }

    #[test]
    fn restart_child_needs_a_hold() {
        let session = everyday(&defaults());
        let system = session.model.sets[0].slots[7].as_ref().unwrap();
        let children = system.children.as_ref().unwrap();
        assert_eq!(children[5].label, "Restart");
        assert!(children[5].hold);
        assert!(!children[0].hold);
    }

    #[test]
    fn combo_with_a_destructive_step_needs_a_hold() {
        let combo = |last| {
            SessionAction::Config(Action::Combo {
                steps: vec![Action::Snip, system(last)],
            })
        };
        assert!(needs_hold(&combo(SystemCommand::ShutDown)));
        assert!(!needs_hold(&combo(SystemCommand::Lock)));
    }

    /// A session whose only item runs `action`.
    fn holding(action: Action) -> (Option<Session>, ItemRef) {
        let item = at("everyday", 0, None);
        let mut session = everyday(&defaults());
        session.actions = HashMap::from([(item.clone(), SessionAction::Config(action))]);
        (Some(session), item)
    }

    /// The command alone and inside a combo: nothing comes out without a full hold.
    fn assert_only_a_full_hold_runs(command: SystemCommand) {
        let combo = Action::Combo {
            steps: vec![Action::Snip, system(command)],
        };
        for action in [system(command), combo] {
            let (mut open, item) = holding(action.clone());
            let mut hold = Hold::default();
            let refused = Err("Hold to confirm".to_owned());
            assert_eq!(take_action(&mut open, &mut hold, 7, &item, 9_000), refused);

            hold.begin(item.clone(), 0);
            let early = HOLD_CONFIRM_MS - 1;
            assert_eq!(take_action(&mut open, &mut hold, 7, &item, early), refused);
            assert!(open.is_some());

            hold.begin(item.clone(), 0);
            let (taken, _) = take_action(&mut open, &mut hold, 7, &item, HOLD_CONFIRM_MS).unwrap();
            assert_eq!(taken, SessionAction::Config(action));
            assert!(open.is_none());
        }
    }

    #[test]
    fn restart_needs_a_confirmed_hold() {
        assert_only_a_full_hold_runs(SystemCommand::Restart);
    }

    #[test]
    fn shut_down_needs_a_confirmed_hold() {
        assert_only_a_full_hold_runs(SystemCommand::ShutDown);
    }

    #[test]
    fn clearing_clipboard_history_needs_a_confirmed_hold() {
        assert_only_a_full_hold_runs(SystemCommand::ClearClipboardHistory);
    }

    #[test]
    fn a_stale_or_unknown_ref_runs_nothing() {
        let (mut open, item) = holding(Action::Snip);
        let mut hold = Hold::default();
        assert!(take_action(&mut open, &mut hold, 6, &item, 0).is_err());
        assert!(take_action(&mut open, &mut hold, 7, &at("everyday", 1, None), 0).is_err());
        assert!(open.is_some());
    }

    #[test]
    fn open_windows_fill_the_lazy_ring() {
        let mut session = everyday(&defaults());
        let ring = at("everyday", 5, None);
        let window = |n, exe: &str, title: &str| (n, exe.to_owned(), title.to_owned());
        let mut windows = vec![
            window(1, "a.exe", " "),
            window(2, "windowsterminal.EXE", " C:\\Program Files "),
        ];
        windows.extend((3..20).map(|n| window(n, "code.exe", "w")));

        let items = add_windows(&mut session, &ring, &windows).unwrap();
        assert_eq!(items.len(), MAX_WINDOWS);
        assert_eq!(items[0].label, "Windowster");
        assert_eq!(items[0].detail.as_deref(), Some("C:\\Program Files"));
        assert_eq!(items[1].label, "Code");
        assert_eq!(program_name("éclair"), "Éclair");
        assert_eq!(program_name(""), "Window");
        assert_eq!(
            session.actions.get(&at("everyday", 5, Some(0))),
            Some(&SessionAction::Focus(2))
        );

        assert!(add_windows(&mut session, &ring, &[]).unwrap().is_empty());
        assert_eq!(session.actions.get(&at("everyday", 5, Some(0))), None);
    }

    #[test]
    fn only_the_open_windows_ring_takes_windows() {
        let mut session = everyday(&defaults());
        let windows = [(1, "a.exe".to_owned(), "a".to_owned())];
        for item in [
            at("everyday", 0, None),
            at("everyday", 4, None),
            at("everyday", 5, Some(0)),
            at("more", 6, None),
            at("nope", 5, None),
        ] {
            assert!(
                add_windows(&mut session, &item, &windows).is_err(),
                "{item:?}"
            );
        }
    }

    #[test]
    fn hold_confirms_once_after_the_full_time() {
        let item = at("everyday", 7, Some(5));
        let mut hold = Hold::default();
        hold.begin(item.clone(), 100);
        assert!(hold.confirm(&item, 100 + HOLD_CONFIRM_MS));
        assert!(!hold.confirm(&item, 100 + HOLD_CONFIRM_MS));
    }

    #[test]
    fn hold_rejects_early_wrong_item_and_cancelled() {
        let item = at("everyday", 7, Some(5));
        let other = at("everyday", 7, Some(6));
        let mut hold = Hold::default();

        hold.begin(item.clone(), 0);
        assert!(!hold.confirm(&item, HOLD_CONFIRM_MS - 1));
        assert!(!hold.confirm(&item, HOLD_CONFIRM_MS));

        hold.begin(item.clone(), 0);
        assert!(!hold.confirm(&other, HOLD_CONFIRM_MS));

        hold.begin(item.clone(), 0);
        hold.cancel();
        assert!(!hold.confirm(&item, HOLD_CONFIRM_MS));
    }
}
