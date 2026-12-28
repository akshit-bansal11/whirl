//! What the wheel window is told to draw. It never carries a command or a path.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::config::{Action, Body, Config, SetDef, Slot, SystemCommand};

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
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub text: String,
    pub undo: bool,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItemRef {
    pub set: String,
    pub slot: u8,
    pub child: Option<u8>,
}

/// What picking an item does. It stays on the Rust side.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionAction {
    Config(Action),
}

/// Which wheel to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Everyday,
}

/// One showing of the wheel: what is drawn, and what each item runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub model: WheelModel,
    pub actions: HashMap<ItemRef, SessionAction>,
}

/// Actions that destroy work or data are confirmed by holding.
pub fn needs_hold(action: &SessionAction) -> bool {
    let SessionAction::Config(action) = action;
    is_destructive(action)
}

fn is_destructive(action: &Action) -> bool {
    match action {
        Action::System { command } => matches!(
            command,
            SystemCommand::Restart
                | SystemCommand::ShutDown
                | SystemCommand::ClearClipboardHistory
        ),
        Action::Combo { steps } => steps.iter().any(is_destructive),
        _ => false,
    }
}

pub fn config_session(cfg: &Config, ctx: Context, session: u32, mode: Mode) -> Session {
    let defs = match ctx {
        Context::Everyday => &cfg.sets,
    };
    let mut actions = HashMap::new();
    let sets = defs
        .iter()
        .map(|set| view_set(set, &mut actions))
        .collect();
    let model = WheelModel {
        session,
        mode,
        title: "Whirl".to_owned(),
        waiting: false,
        sets,
        active_set: 0,
        note: None,
    };
    Session { model, actions }
}

fn view_set(set: &SetDef, actions: &mut HashMap<ItemRef, SessionAction>) -> ViewSet {
    let slots = (0u8..)
        .zip(&set.slots)
        .map(|(index, slot)| {
            let at = ItemRef {
                set: set.id.clone(),
                slot: index,
                child: None,
            };
            slot.as_ref().map(|slot| view_slot(slot, at, actions))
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
        icon: slot.icon.clone(),
        hold: false,
        lazy: false,
        children: None,
        default_child: None,
    };
    match &slot.body {
        Body::Action(action) => item.hold = register(action, at, actions),
        Body::Ring(children) => {
            let children = (0u8..).zip(children).map(|(index, child)| {
                let at = ItemRef {
                    child: Some(index),
                    ..at.clone()
                };
                ViewItem {
                    label: child.label.clone(),
                    icon: child.icon.clone(),
                    hold: register(&child.action, at, actions),
                    lazy: false,
                    children: None,
                    default_child: None,
                }
            });
            item.children = Some(children.collect());
        }
        Body::OpenWindows => item.lazy = true,
    }
    item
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
        }
    }

    fn everyday(cfg: &Config) -> Session {
        config_session(cfg, Context::Everyday, 7, Mode::Hotkey)
    }

    fn system(command: SystemCommand) -> Action {
        Action::System { command }
    }

    #[test]
    fn model_shows_the_everyday_sets() {
        let session = everyday(&defaults());
        assert_eq!(session.model.session, 7);
        let ids: Vec<&str> = session.model.sets.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["everyday", "more"]);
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
        assert!(session.model.sets[1].slots[6].is_none());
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
