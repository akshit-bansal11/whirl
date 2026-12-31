//! Everything the window shows, and what each edit does to it.

use whirl_core::text::web_address;

use super::BAD_ADDRESS;
use crate::settings_ui::addons_page::Addons;

use whirl_core::picture_icon::{self, What};

use super::*;

/// What is selected, as the window shows it.
pub struct Face<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub action: Option<&'a Action>,
}

/// Which item: its wheel, the id of the slot whose submenu it is in, and its own id, which is
/// only its own within those. A submenu that moves keeps its items' keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemKey {
    wheel: String,
    ring: Option<String>,
    id: String,
}

/// The making of a new wheel.
#[derive(Default)]
pub struct NewWheel {
    pub for_app: bool,
    pub program: String,
}

/// The kind's own icon, if a picture taken from `old` would be wrong for `new`: another site, or
/// another program or file. A change of path or query leaves a site the same.
fn stale_icon(old: &Action, new: &Action) -> Option<&'static str> {
    let host = |address: &str| {
        let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
        let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
        rest[..end].trim().to_lowercase()
    };
    let tile = match (What::of(old)?, What::of(new)) {
        (What::Site(a), Some(What::Site(b))) if host(&a) == host(&b) => return None,
        (What::App(a), Some(What::App(b))) if a.eq_ignore_ascii_case(&b) => return None,
        // A path half typed looks like a folder's: the old target says what the item is.
        (What::App(_), Some(What::App(_))) => Tile::of(old),
        _ => Tile::of(new),
    };
    Some(tile.icon())
}

/// Everything the window shows.
pub struct Model {
    pub editor: Editor,
    pub page: Page,
    pub wheel: String,
    pub sel: Spot,
    /// The middle of the wheel is selected, not a slot.
    pub hub: bool,
    /// The slot whose submenu is open.
    pub ring: Option<usize>,
    pub step: usize,
    /// An address being typed that cannot be stored yet, and its step.
    pub typed: Vec<(ItemKey, Option<usize>, String)>,
    /// The icon to ask for once the field being typed in is left.
    due: Option<(What, String)>,
    /// The icon grid is open.
    pub icons: bool,
    pub search: String,
    /// The row of new items shows every kind.
    pub more: bool,
    pub new_wheel: Option<NewWheel>,
    /// The programs with a window, for a new wheel.
    pub programs: Vec<String>,
    pub apps: Vec<AppChoice>,
    pub own: Vec<Icon>,
    pub autostart: bool,
    pub autostart_error: Option<String>,
    /// What the Converter page shows. `None` until the converter has answered.
    pub options: Option<Result<Vec<Setting>, String>>,
    pub all_options: bool,
    /// The user's Downloads folder, if Windows names one.
    pub downloads: Option<String>,
    pub addons: Addons,
    pub shortcut_refused: bool,
    pub confirm_reset: bool,
    /// Why the last save was refused.
    pub errors: Vec<String>,
    /// Why the last thing could not be done.
    pub message: Option<String>,
    /// Items whose icon the user picked: it is not replaced.
    pub picked: HashSet<ItemKey>,
    /// Items waiting for their icon, with what it is of.
    pub wanted: Vec<(What, String)>,
    /// Those asked for and not answered yet.
    pub asked: Vec<(What, String)>,
    /// Why an item has no icon of its own.
    pub icon_errors: HashMap<ItemKey, String>,
}

impl Model {
    pub fn new(config: Config) -> Self {
        let wheel = config.sets.first().unwrap_or(&config.text).id.clone();
        Self {
            editor: Editor::new(config),
            page: Page::default(),
            wheel,
            sel: Spot::Slot(0),
            hub: false,
            ring: None,
            step: 0,
            typed: Vec::new(),
            due: None,
            icons: false,
            search: String::new(),
            more: false,
            new_wheel: None,
            programs: Vec::new(),
            apps: Vec::new(),
            own: Vec::new(),
            autostart: false,
            autostart_error: None,
            options: None,
            all_options: false,
            downloads: None,
            addons: Addons::default(),
            shortcut_refused: false,
            confirm_reset: false,
            errors: Vec::new(),
            message: None,
            picked: HashSet::new(),
            wanted: Vec::new(),
            asked: Vec::new(),
            icon_errors: HashMap::new(),
        }
    }

    pub fn config(&self) -> &Config {
        self.editor.draft()
    }

    /// The wheels in the order the left column lists them.
    pub fn wheel_ids(&self) -> Vec<String> {
        let c = self.config();
        c.sets
            .iter()
            .chain([&c.text])
            .chain(c.apps.iter().map(|app| &app.set))
            .map(|set| set.id.clone())
            .collect()
    }

    /// Keeps the selection on things that exist.
    pub fn settle(&mut self) {
        let config = self.editor.draft();
        if editor::find_wheel(config, &self.wheel).is_none() {
            self.wheel
                .clone_from(&config.sets.first().unwrap_or(&config.text).id);
            self.sel = Spot::Slot(0);
            self.ring = None;
        }
        let ring = |slot| editor::ring(self.editor.draft(), &self.wheel, slot).map(<[_]>::len);
        self.ring = self.ring.filter(|&slot| ring(slot).is_some());
        if let Spot::Child(slot, at) = self.sel {
            match ring(slot) {
                // One past the end is the plus, while the submenu has room.
                Some(count) if self.ring == Some(slot) => {
                    self.sel = Spot::Child(slot, at.min(count.min(editor::MAX_CHILDREN - 1)));
                }
                _ => self.sel = Spot::Slot(slot),
            }
        }
    }

    /// The selected item, if the selection is one.
    pub fn face(&self) -> Option<Face<'_>> {
        if self.hub {
            return None;
        }
        self.face_at(self.sel)
    }

    pub fn face_at(&self, at: Spot) -> Option<Face<'_>> {
        match at {
            Spot::Slot(i) => editor::slot(self.config(), &self.wheel, i).map(|s| Face {
                id: &s.id,
                label: &s.label,
                icon: &s.icon,
                action: match &s.body {
                    Body::Action(action) => Some(action),
                    _ => None,
                },
            }),
            Spot::Child(i, child) => {
                editor::ring(self.config(), &self.wheel, i)?
                    .get(child)
                    .map(|c| Face {
                        id: &c.id,
                        label: &c.label,
                        icon: &c.icon,
                        action: Some(&c.action),
                    })
            }
        }
    }

    /// Selects a place. A click on a submenu opens its ring, on the open one closes it.
    pub fn select(&mut self, at: Spot, toggle: bool) {
        let same = !self.hub && self.sel == at;
        self.message = None;
        if !same {
            self.warn_typed();
        }
        self.hub = false;
        self.sel = at;
        self.step = 0;
        self.icons = false;
        self.search.clear();
        self.new_wheel = None;
        if let Spot::Slot(slot) = at {
            let sub = editor::ring(self.config(), &self.wheel, slot).is_some();
            self.ring = match (sub, toggle && same && self.ring == Some(slot)) {
                (true, false) => Some(slot),
                _ => None,
            };
        }
    }

    pub fn show_wheel(&mut self, id: String) {
        self.page = Page::Wheels;
        self.wheel = id;
        self.ring = None;
        self.hub = false;
        self.select(Spot::Slot(0), false);
    }

    /// The canvas rows: the middle, the slots, then the open submenu's items and its plus.
    pub fn rows(&self) -> (Vec<String>, usize) {
        let name = editor::wheel_display_name(self.config(), &self.wheel);
        let mut rows = vec![format!("Wheel: {name}")];
        for i in 0..8 {
            let label = editor::label_at(self.config(), &self.wheel, Spot::Slot(i));
            let sub = editor::ring(self.config(), &self.wheel, i).is_some();
            rows.push(match label {
                None => format!("Slot {}, empty", i + 1),
                Some(label) if sub => format!("Slot {}, {label}, submenu", i + 1),
                Some(label) => format!("Slot {}, {label}", i + 1),
            });
        }
        if let Some(slot) = self.ring
            && let Some(children) = editor::ring(self.config(), &self.wheel, slot)
        {
            for (i, child) in children.iter().enumerate() {
                rows.push(format!("Submenu item {}, {}", i + 1, child.label));
            }
            if children.len() < editor::MAX_CHILDREN {
                rows.push("Submenu, empty place".to_owned());
            }
        }
        let selected = match self.sel {
            _ if self.hub => 0,
            Spot::Slot(i) => 1 + i,
            Spot::Child(_, i) => 9 + i,
        };
        (rows, selected)
    }

    /// Selects what a row of [`Model::rows`] names, for a window that shows the rows as a list.
    pub fn select_row(&mut self, row: usize) {
        let slots = 8;
        match row {
            0 => {
                self.new_wheel = None;
                self.hub = true;
            }
            _ if row <= slots => self.select(Spot::Slot(row - 1), true),
            _ => {
                if let Some(slot) = self.ring {
                    self.select(Spot::Child(slot, row - slots - 1), false);
                }
            }
        }
    }

    /// Changes the wheel and follows the item, or says why not.
    pub(super) fn arrange(
        &mut self,
        change: impl FnOnce(&mut Config, &str) -> Result<Spot, Refused>,
    ) {
        let wheel = self.wheel.clone();
        let mut done = Err(Refused::Gone);
        self.editor.apply(None, |c| done = change(c, &wheel));
        match done {
            Ok(at) => {
                self.hub = false;
                self.sel = at;
                self.step = 0;
                self.icons = false;
                self.message = None;
                self.ring = match at {
                    Spot::Child(slot, _) => Some(slot),
                    Spot::Slot(slot) => {
                        editor::ring(self.config(), &self.wheel, slot).map(|_| slot)
                    }
                };
            }
            Err(refused) => self.message = Some(refused.text().to_owned()),
        }
    }

    /// Puts a new item of this kind at a place.
    pub fn add(&mut self, tile: Tile, at: Spot) {
        let item = tile.slot();
        let id = item.id.clone();
        self.arrange(|c, wheel| editor::insert(c, wheel, at, item));
        if self.face().is_some_and(|f| f.id == id) {
            self.want(false);
        }
    }

    /// Puts a ready item at a place, such as a dropped file.
    pub fn add_item(&mut self, item: Slot, at: Spot) {
        let id = item.id.clone();
        self.arrange(|c, wheel| editor::insert(c, wheel, at, item));
        if self.face().is_some_and(|f| f.id == id) {
            self.want(false);
        }
    }

    pub fn move_item(&mut self, from: Spot, to: Spot) {
        let old = self.key_at(from);
        let mut moved = None;
        self.arrange(|c, wheel| {
            let done = editor::move_item(c, wheel, from, to);
            moved = done.as_ref().ok().copied();
            done
        });
        // What was typed and picked for it goes with it into another ring.
        if let (Some(old), Some(new)) = (old, moved.and_then(|at| self.key_at(at))) {
            for (key, _, _) in &mut self.typed {
                if *key == old {
                    key.clone_from(&new);
                }
            }
            if self.picked.remove(&old) {
                self.picked.insert(new);
            }
        }
    }

    pub fn delete(&mut self, at: Spot) {
        if self.face_at(at).is_none() {
            return;
        }
        let wheel = self.wheel.clone();
        self.editor.apply(None, |c| {
            let _ = editor::remove(c, &wheel, at);
        });
        self.hub = false;
        self.sel = at;
        self.icons = false;
        self.message = None;
        self.settle();
    }

    pub fn duplicate(&mut self) {
        let at = self.sel;
        self.arrange(|c, wheel| editor::duplicate(c, wheel, at));
    }

    /// What the selected item's picture would be taken from.
    pub fn what(&self) -> Option<What> {
        self.face().and_then(|f| f.action).and_then(What::of)
    }

    /// Whether the selected item's own icon is on its way.
    pub fn getting(&self) -> bool {
        let icon = self.face().map(|f| f.icon.to_owned());
        let entry = self.what().zip(icon);
        entry.is_some_and(|e| self.wanted.contains(&e))
    }

    /// Asks for an icon later, once.
    fn ask(&mut self, entry: (What, String)) {
        // The address a new item starts with is nobody's choice: its site is not asked.
        if matches!(&entry.0, What::Site(address) if address == PLACEHOLDER_SITE) {
            return;
        }
        self.asked.retain(|e| *e != entry);
        if !self.wanted.contains(&entry) {
            self.wanted.push(entry);
        }
    }

    /// The selected item, if the selection is one.
    pub fn key(&self) -> Option<ItemKey> {
        if self.hub {
            return None;
        }
        self.key_at(self.sel)
    }

    fn key_at(&self, at: Spot) -> Option<ItemKey> {
        let id = self.face_at(at)?.id.to_owned();
        let ring = match at {
            Spot::Child(slot, _) => {
                Some(editor::slot(self.config(), &self.wheel, slot)?.id.clone())
            }
            Spot::Slot(_) => None,
        };
        Some(ItemKey {
            wheel: self.wheel.clone(),
            ring,
            id,
        })
    }

    /// Where the item of a key is on its wheel now.
    fn locate(&self, key: &ItemKey) -> Option<Spot> {
        let slots = &editor::find_wheel(self.config(), &key.wheel)?.slots;
        let outer = key.ring.as_ref().unwrap_or(&key.id);
        let slot = slots
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.id == *outer))?;
        if key.ring.is_none() {
            return Some(Spot::Slot(slot));
        }
        let child = editor::ring(self.config(), &key.wheel, slot)?
            .iter()
            .position(|c| c.id == key.id)?;
        Some(Spot::Child(slot, child))
    }

    /// Runs `change` with the item of `key` selected, then selects what was. Nothing when the
    /// item is gone.
    pub(crate) fn on_item(&mut self, key: &ItemKey, change: impl FnOnce(&mut Self)) {
        let key = self.followed(key.clone());
        let Some(at) = self.locate(&key) else {
            return;
        };
        let wheel = std::mem::replace(&mut self.wheel, key.wheel);
        let (sel, hub) = (self.sel, self.hub);
        (self.sel, self.hub) = (at, false);
        change(self);
        (self.wheel, self.sel, self.hub) = (wheel, sel, hub);
    }

    /// An item may be in another ring than its key says: the key follows it, if only one item
    /// of the wheel has its id.
    fn followed(&self, mut key: ItemKey) -> ItemKey {
        if self.locate(&key).is_some() {
            return key;
        }
        let Some(wheel) = editor::find_wheel(self.config(), &key.wheel) else {
            return key;
        };
        let mut found = Vec::new();
        for slot in wheel.slots.iter().flatten() {
            if slot.id == key.id {
                found.push(None);
            }
            if let Body::Ring(children) = &slot.body
                && children.iter().any(|c| c.id == key.id)
            {
                found.push(Some(slot.id.clone()));
            }
        }
        if let [ring] = found.as_slice() {
            key.ring.clone_from(ring);
        }
        key
    }

    /// After Undo an item may be back in another ring: what was typed for it goes along.
    fn follow_typed(&mut self) {
        for i in 0..self.typed.len() {
            self.typed[i].0 = self.followed(self.typed[i].0.clone());
        }
    }

    /// Undo. What was typed for the selected item is given up, and no other.
    pub fn undo(&mut self) {
        let selected = self.key();
        if !self.editor.undo() {
            return;
        }
        self.message = None;
        self.typed
            .retain(|(key, _, _)| Some(key) != selected.as_ref());
        self.follow_typed();
        // What was waited for may not be there any more.
        self.wanted.clear();
        self.asked.clear();
        self.settle();
    }

    /// The field was left, or Enter pressed in it: what it names may be asked for.
    pub fn field_left(&mut self) {
        if let Some(entry) = self.due.take() {
            self.ask(entry);
        }
    }

    /// Forgets the icons no item waits for any more.
    pub fn drop_stale_wants(&mut self) {
        let config = self.config().clone();
        self.wanted.retain(|(what, old)| {
            let off = matches!(what, What::Site(_)) && !config.site_icons;
            !off && picture_icon::set_icon(&mut config.clone(), what, old, "pic:probe")
        });
    }

    /// What was typed for the selected item and cannot be stored.
    pub fn typed_at(&self, step: Option<usize>) -> Option<&str> {
        let key = self.key()?;
        self.typed
            .iter()
            .find(|(k, at, _)| *k == key && *at == step)
            .map(|(_, _, text)| text.as_str())
    }

    /// Whether something half typed still waits for an item that is there.
    pub fn has_typed(&self) -> bool {
        self.typed
            .iter()
            .any(|(key, _, _)| self.locate(key).is_some())
    }

    /// Leaving an item whose field holds a refused value says why.
    fn warn_typed(&mut self) {
        let key = self.key();
        if self.typed.iter().any(|(k, _, _)| Some(k) == key.as_ref()) {
            self.message = Some(BAD_ADDRESS.to_owned());
        }
    }

    /// Asks for the selected item's own icon, if it is to have one: now, or once the field
    /// is left.
    fn want(&mut self, typed: bool) {
        let Some(face) = self.face() else {
            return;
        };
        let Some(action) = face.action else {
            return;
        };
        let Some(what) = What::of(action) else {
            return;
        };
        let automatic = face.icon.starts_with("auto:")
            || face.icon == Tile::of(action).icon()
            || ["AppWindow", "Globe", "Folder", "Circle"].contains(&face.icon);
        let icon = face.icon.to_owned();
        let Some(key) = self.key() else {
            return;
        };
        if automatic && !self.picked.contains(&key) {
            self.icon_errors.remove(&key);
            if typed {
                self.due = Some((what, icon));
            } else {
                self.ask((what, icon));
            }
        }
    }

    /// "Automatic" asks again, whatever the icon is now. The kind's own icon comes back first,
    /// as a step, so that Undo still finds the one that was picked.
    pub fn automatic(&mut self) {
        let Some((Some(key), Some(action))) = self.face().map(|f| (self.key(), f.action.cloned()))
        else {
            return;
        };
        let Some(what) = What::of(&action) else {
            return;
        };
        let plain = Tile::of(&action).icon();
        let (wheel, at) = (self.wheel.clone(), self.sel);
        self.editor.apply(None, |c| {
            Self::face_mut(c, &wheel, at, |_, icon| plain.clone_into(icon));
        });
        self.picked.remove(&key);
        self.icon_errors.remove(&key);
        self.icons = false;
        self.ask((what, plain.to_owned()));
    }

    /// Asks for the websites that have no icon yet, unless website icons are off.
    pub fn want_websites(&mut self) {
        if !self.config().site_icons {
            return;
        }
        for entry in picture_icon::websites_without_icon(self.config()) {
            self.ask(entry);
        }
    }

    /// An asked-for icon, or why there is none. An item whose icon or target changed meanwhile
    /// is left alone.
    pub fn arrived(&mut self, what: &What, old: &str, answer: Result<String, String>) {
        let entry = (what.clone(), old.to_owned());
        let here = self.what().as_ref() == Some(what);
        self.wanted.retain(|e| *e != entry);
        self.asked.retain(|e| *e != entry);
        match answer {
            Ok(icon) => {
                self.editor.amend(|c| {
                    picture_icon::set_icon(c, what, old, &icon);
                });
            }
            Err(error) => {
                if here && let Some(key) = self.key() {
                    self.icon_errors.insert(key, error);
                }
            }
        }
    }

    pub(super) fn face_mut(
        c: &mut Config,
        wheel: &str,
        at: Spot,
        change: impl FnOnce(&mut String, &mut String),
    ) {
        let Some(slot) = editor::slot_mut(c, wheel, at.slot()) else {
            return;
        };
        match (at, &mut slot.body) {
            (Spot::Slot(_), _) => change(&mut slot.label, &mut slot.icon),
            (Spot::Child(_, i), Body::Ring(children)) => {
                if let Some(child) = children.get_mut(i) {
                    change(&mut child.label, &mut child.icon);
                }
            }
            _ => {}
        }
    }

    /// Gives the selected item an icon the user chose.
    pub fn pick_icon(&mut self, name: &str) {
        let Some(key) = self.key() else {
            return;
        };
        let (wheel, at) = (self.wheel.clone(), self.sel);
        self.editor.apply(None, |c| {
            Self::face_mut(c, &wheel, at, |_, icon| name.clone_into(icon));
        });
        self.icon_errors.remove(&key);
        self.picked.insert(key);
        self.icons = false;
        self.search.clear();
    }

    /// Gives an imported picture to the item it was made for, wherever the selection is now.
    pub fn give_icon(&mut self, key: &ItemKey, name: &str) -> bool {
        let key = &self.followed(key.clone());
        if self.key().as_ref() == Some(key) {
            self.pick_icon(name);
            return true;
        }
        let Some(at) = self.locate(key) else {
            self.message = Some("The item the picture was for is not there any more.".to_owned());
            return false;
        };
        self.editor.apply(None, |c| {
            Self::face_mut(c, &key.wheel, at, |_, icon| name.clone_into(icon));
        });
        self.icon_errors.remove(key);
        self.picked.insert(key.clone());
        true
    }

    /// Forgets what was typed for one step, or for all of them: their places or kinds changed.
    pub(super) fn drop_typed_steps(&mut self, only: Option<usize>) {
        let key = self.key();
        self.typed.retain(|(k, at, _)| {
            Some(k) != key.as_ref() || at.is_none() || (only.is_some() && *at != only)
        });
    }

    /// Changes the action of the selected item, or of one of its steps.
    pub(super) fn action(
        &mut self,
        step: Option<usize>,
        tag: Option<&str>,
        change: impl FnOnce(&mut Action),
    ) {
        let (wheel, at) = (self.wheel.clone(), self.sel);
        // A step of a combo has no icon of its own.
        let old = self.face().and_then(|f| f.action.cloned());
        let old = old.filter(|_| step.is_none());
        self.editor.apply(tag, |c| {
            let Some(slot) = editor::slot_mut(c, &wheel, at.slot()) else {
                return;
            };
            let child = match at {
                Spot::Slot(_) => None,
                Spot::Child(_, i) => Some(i),
            };
            let Some(action) = editor::action_mut(slot, ActionAt { child, step }) else {
                return;
            };
            change(action);
            // The picture of the old target goes in the same step: the new one may never come.
            if let Some(plain) = old.as_ref().and_then(|old| stale_icon(old, action)) {
                Self::face_mut(c, &wheel, at, |_, icon| {
                    if icon.starts_with("auto:") {
                        plain.clone_into(icon);
                    }
                });
            }
        });
        if step.is_none() {
            self.want(tag.is_some());
        }
    }

    /// A keystroke in the field of an action. An address is stored only once it is one.
    pub fn type_value(&mut self, step: Option<usize>, text: String) {
        let action = self.face().and_then(|f| f.action);
        let action = match (action, step) {
            (Some(Action::Combo { steps }), Some(step)) => steps.get(step),
            (action, _) => action,
        };
        let lower = text.trim_start().to_lowercase();
        let address = matches!(action, Some(a @ Action::Open { .. }) if Tile::of(a) == Tile::Website)
            || (matches!(action, Some(Action::Open { .. }))
                && (lower.starts_with("http:") || lower.starts_with("https:")));
        let key = self.key();
        self.typed
            .retain(|(k, at, _)| Some(k) != key.as_ref() || *at != step);
        if !address {
            return self.set_value(step, text, true);
        }
        match web_address(&text) {
            Some(url) => self.set_value(step, url, true),
            None => {
                self.due = None;
                if let Some(key) = key {
                    self.typed.push((key, step, text));
                }
            }
        }
    }

    pub fn set_value(&mut self, step: Option<usize>, text: String, typed: bool) {
        // A value that is stored replaces what was refused in its field.
        let key = self.key();
        self.typed
            .retain(|(k, at, _)| Some(k) != key.as_ref() || *at != step);
        let tag = typed.then(|| format!("{}:{:?}:{step:?}:value", self.wheel, self.sel));
        self.action(step, tag.as_deref(), |action| {
            if let Action::Open { target: value }
            | Action::Run { command: value }
            | Action::Keys { keys: value }
            | Action::Switch { exe: value }
            | Action::Paste { text: value } = action
            {
                *value = text;
            }
        });
    }

    pub(super) fn pick_of(&mut self, step: Option<usize>, i: usize) {
        self.action(step, None, |action| match action {
            Action::System { command } => {
                if let Some((picked, _)) = editor::SYSTEM_COMMANDS.get(i) {
                    *command = *picked;
                }
            }
            Action::Text { op } => {
                if let Some((picked, _)) = editor::TEXT_OPS.get(i) {
                    *op = *picked;
                }
            }
            Action::Convert { source } => {
                if let Some((picked, _)) = editor::CONVERT_SOURCES.get(i) {
                    *source = *picked;
                }
            }
            _ => {}
        });
    }

    pub fn add_step(&mut self) {
        self.action(None, None, editor::add_step);
        if let Some(Action::Combo { steps }) = self.face().and_then(|f| f.action) {
            self.step = steps.len() - 1;
        }
    }

    pub fn remove_step(&mut self) {
        let step = self.step;
        self.drop_typed_steps(None);
        self.action(None, None, |a| editor::remove_step(a, step));
        self.step = step.saturating_sub(1);
    }

    /// A step dragged, or moved with the keys, to another place.
    pub fn move_step(&mut self, from: usize, to: usize) {
        let count = match self.face().and_then(|f| f.action) {
            Some(Action::Combo { steps }) => steps.len(),
            _ => 0,
        };
        // Ctrl+Down on the last step, say: nothing moves, so nothing is forgotten.
        if from >= count || to >= count {
            return;
        }
        self.drop_typed_steps(None);
        self.action(None, None, |action| {
            if let Action::Combo { steps } = action {
                let step = steps.remove(from);
                steps.insert(to, step);
            }
        });
        self.step = to;
    }

    pub fn new_app_wheel(&mut self) {
        let Some(program) = self.new_wheel.as_ref().map(|n| n.program.clone()) else {
            return;
        };
        let mut id = None;
        self.editor
            .apply(None, |c| id = editor::add_app_wheel(c, &program));
        match id {
            Some(id) => self.show_wheel(id),
            None => {
                self.message = Some("That app has a wheel already, or there are 32.".to_owned());
            }
        }
    }

    pub fn new_everyday_wheel(&mut self) {
        let mut id = None;
        self.editor.apply(None, |c| id = editor::add_set(c));
        match id {
            Some(id) => self.show_wheel(id),
            None => self.message = Some("There are eight everyday wheels already.".to_owned()),
        }
    }

    /// Where the validation reports the selected wheel.
    pub(super) fn wheel_path(&self) -> String {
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

    /// Where the validation reports the selected item.
    pub(super) fn item_path(&self) -> String {
        let wheel = self.wheel_path();
        match self.sel {
            Spot::Slot(i) => format!("{wheel}.slots[{i}]"),
            Spot::Child(i, child) => format!("{wheel}.slots[{i}].ring[{child}]"),
        }
    }

    /// Errors of the selected item's action or one of its steps.
    pub(super) fn action_error(&self, step: Option<usize>) -> Option<String> {
        let mut path = format!("{}.action", self.item_path());
        if let Some(step) = step {
            path = format!("{path}.steps[{step}]");
        }
        self.errors.iter().find_map(|error| {
            let (at, text) = error.split_once(": ")?;
            let rest = at.strip_prefix(&path)?;
            let own = rest.is_empty() || (rest.starts_with('.') && !rest.starts_with(".steps["));
            own.then(|| text.to_owned())
        })
    }
}
