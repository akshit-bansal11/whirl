//! Everything the window shows, and what each edit does to it.

use whirl_core::text::web_address;

use super::BAD_ADDRESS;
use crate::settings_ui::addons_page::Addons;

use whirl_core::icon_name;
use whirl_core::picture_icon::{self, What};

use super::*;

/// What is selected, as the window shows it.
pub struct Face<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub action: Option<&'a Action>,
    /// How many items its submenu holds, if it has one.
    pub count: Option<usize>,
}

/// Which item: its wheel, the id of the slot whose submenu it is in, and its own id, which is
/// only its own within those. A submenu that moves keeps its items' keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemKey {
    wheel: String,
    /// The ids of the items whose submenus it is in, the wheel's first.
    under: Vec<String>,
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

/// What the computer says about the look.
pub struct LookPage {
    pub fonts: Vec<String>,
}

/// Said after an item or a wheel is deleted.
pub const DELETED: &str = if cfg!(target_os = "macos") {
    "Deleted. Cmd+Z brings it back."
} else {
    "Deleted. Ctrl+Z brings it back."
};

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
    /// The item of the open submenu whose third level is showing.
    pub sub: Option<usize>,
    /// "Make it a single item" waits for a yes: it removes items.
    pub confirm_flat: bool,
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
    /// Why the installed apps could not be listed.
    pub apps_error: Option<String>,
    pub own: Vec<Icon>,
    pub autostart: bool,
    pub autostart_error: Option<String>,
    /// What the "Look" group needs. `None` leaves the group out.
    pub look: Option<LookPage>,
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
            sub: None,
            confirm_flat: false,
            step: 0,
            typed: Vec::new(),
            due: None,
            icons: false,
            search: String::new(),
            more: false,
            new_wheel: None,
            programs: Vec::new(),
            apps: Vec::new(),
            apps_error: None,
            own: Vec::new(),
            autostart: false,
            autostart_error: None,
            look: None,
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
        let count = |at| editor::entry(self.editor.draft(), &self.wheel, at).and_then(|e| e.count);
        self.ring = self.ring.filter(|&slot| count(Spot::Slot(slot)).is_some());
        self.sub = self.sub.filter(|&child| {
            self.ring
                .is_some_and(|slot| count(Spot::Child(slot, child)).is_some())
        });
        // Past the end is the last one; in a list that is gone, the item that had it.
        let mut sel = self.sel;
        loop {
            let len = editor::len_of(self.editor.draft(), &self.wheel, sel);
            if len > 0 {
                sel = sel.at(sel.index().min(len - 1));
                break;
            }
            match sel.parent() {
                Some(parent) => sel = parent,
                None => {
                    sel = Spot::Slot(0);
                    break;
                }
            }
        }
        // An item of a submenu that is closed is not on screen.
        self.sel = match sel {
            Spot::Child(slot, _) | Spot::Sub(slot, ..) if self.ring != Some(slot) => {
                Spot::Slot(slot)
            }
            Spot::Sub(slot, child, _) if self.sub != Some(child) => Spot::Child(slot, child),
            sel => sel,
        };
    }

    /// The selected item, if the selection is one.
    pub fn face(&self) -> Option<Face<'_>> {
        if self.hub {
            return None;
        }
        self.face_at(self.sel)
    }

    pub fn face_at(&self, at: Spot) -> Option<Face<'_>> {
        editor::entry(self.config(), &self.wheel, at).map(|e| Face {
            id: e.id,
            label: e.label,
            icon: e.icon,
            action: e.action,
            count: e.count,
        })
    }

    /// Whether the item at a place has a submenu.
    pub(crate) fn opens(&self, at: Spot) -> bool {
        self.face_at(at).is_some_and(|f| f.count.is_some())
    }

    /// Selects a place. A click on a submenu opens it, on the open one closes it.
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
        self.confirm_flat = false;
        self.search.clear();
        self.new_wheel = None;
        let closing = toggle
            && same
            && match at {
                Spot::Slot(slot) => self.ring == Some(slot),
                Spot::Child(_, child) => self.sub == Some(child),
                Spot::Sub(..) => false,
            };
        self.open(at, !closing);
    }

    /// Shows the submenus an item is in, and its own if it has one and `own` says so.
    pub(crate) fn open(&mut self, at: Spot, own: bool) {
        let own = own && self.opens(at);
        (self.ring, self.sub) = match at {
            Spot::Slot(slot) => (own.then_some(slot), None),
            Spot::Child(slot, child) => (Some(slot), own.then_some(child)),
            Spot::Sub(slot, child, _) => (Some(slot), Some(child)),
        };
    }

    pub fn show_wheel(&mut self, id: String) {
        self.page = Page::Wheels;
        self.wheel = id;
        self.ring = None;
        self.sub = None;
        self.hub = false;
        self.select(Spot::Slot(0), false);
    }

    /// The end of the list the selection is in: where "Add" puts a new item.
    pub fn level_end(&self) -> Spot {
        let at = if self.hub { Spot::Slot(0) } else { self.sel };
        at.at(editor::len_of(self.config(), &self.wheel, at))
    }

    /// Why nothing more can be added there, if so.
    pub fn level_full(&self) -> Option<Refused> {
        let end = self.level_end();
        (end.index() >= end.limit()).then(|| end.full())
    }

    /// What the line under the wheel says is full: the open submenu that is chosen, else the
    /// level where "Add" puts a new item.
    pub fn full_line(&self) -> Option<Refused> {
        let open = !self.hub
            && match self.sel {
                Spot::Slot(slot) => self.ring == Some(slot),
                Spot::Child(_, child) => self.sub == Some(child),
                Spot::Sub(..) => false,
            };
        let inside = self.sel.child(0).filter(|_| open).and_then(|first| {
            let len = editor::len_of(self.config(), &self.wheel, first);
            (len >= first.limit()).then(|| first.full())
        });
        inside.or_else(|| self.level_full())
    }

    /// Adds a new item of this kind at the end of the level that is chosen.
    pub fn add_at_end(&mut self, tile: Tile) {
        self.add(tile, Dest::Before(self.level_end()));
    }

    /// The canvas rows: the middle, the items, then those of the open submenu as it shows them.
    pub fn rows(&self) -> (Vec<String>, usize) {
        let config = self.config();
        let name = editor::wheel_display_name(config, &self.wheel);
        let row = |level: &str, at: Spot| {
            let face = self.face_at(at);
            let label = face.as_ref().map_or("", |f| f.label);
            let of = editor::len_of(config, &self.wheel, at);
            let mut row = format!("{level} {} of {of}, {label}", at.index() + 1);
            if let Some(n) = face.and_then(|f| f.count) {
                let items = if n == 1 { "item" } else { "items" };
                row = format!("{row}, submenu, {n} {items}");
            }
            row
        };
        let count = |at| editor::len_of(config, &self.wheel, at);
        let slots = count(Spot::Slot(0));
        let mut rows = vec![format!("Wheel: {name}")];
        rows.extend((0..slots).map(|i| row("Item", Spot::Slot(i))));
        match (self.ring, self.sub) {
            (Some(slot), None) => rows.extend(
                (0..count(Spot::Child(slot, 0))).map(|i| row("Submenu item", Spot::Child(slot, i))),
            ),
            (Some(slot), Some(child)) => {
                rows.push(row("Submenu item", Spot::Child(slot, child)));
                rows.extend(
                    (0..count(Spot::Sub(slot, child, 0)))
                        .map(|i| row("Third level item", Spot::Sub(slot, child, i))),
                );
            }
            (None, _) => {}
        }
        let selected = match self.sel {
            _ if self.hub || slots == 0 => 0,
            Spot::Slot(i) => 1 + i,
            Spot::Child(..) if self.sub.is_some() => 1 + slots,
            Spot::Child(_, i) => 1 + slots + i,
            Spot::Sub(_, _, i) => 2 + slots + i,
        };
        (rows, selected)
    }

    /// Selects what a row of [`Model::rows`] names, for a window that shows the rows as a list.
    pub fn select_row(&mut self, row: usize) {
        let items = editor::len_of(self.config(), &self.wheel, Spot::Slot(0));
        if row == 0 {
            self.new_wheel = None;
            self.hub = true;
        } else if row <= items {
            self.select(Spot::Slot(row - 1), true);
        } else if let Some(slot) = self.ring {
            let at = row - items - 1;
            match self.sub {
                None => self.select(Spot::Child(slot, at), true),
                // The item whose third level shows, then that level.
                Some(child) if at == 0 => self.select(Spot::Child(slot, child), true),
                Some(child) => self.select(Spot::Sub(slot, child, at - 1), false),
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
                self.confirm_flat = false;
                self.message = None;
                self.open(at, true);
            }
            Err(refused) => self.message = Some(refused.text().to_owned()),
        }
    }

    /// Puts a new item of this kind somewhere.
    pub fn add(&mut self, tile: Tile, to: Dest) {
        self.add_item(tile.slot(), to);
    }

    /// Puts a ready item somewhere, such as a dropped file.
    pub fn add_item(&mut self, item: Slot, to: Dest) {
        let id = item.id.clone();
        self.arrange(|c, wheel| editor::insert(c, wheel, to, item));
        if self.face().is_some_and(|f| f.id == id) {
            self.want(false);
        }
    }

    pub fn move_item(&mut self, from: Spot, to: Dest) {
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

    /// Deletes an item: the gap closes and its neighbour is chosen.
    pub fn delete(&mut self, at: Spot) {
        if self.face_at(at).is_none() {
            return;
        }
        let wheel = self.wheel.clone();
        let mut next = None;
        self.editor
            .apply(None, |c| next = editor::remove(c, &wheel, at).ok());
        let Some(next) = next else {
            return;
        };
        self.hub = false;
        self.sel = next;
        self.icons = false;
        self.confirm_flat = false;
        self.open(next, false);
        self.settle();
        self.message = Some(DELETED.to_owned());
    }

    /// Deletes the wheel that is shown.
    pub fn delete_wheel(&mut self) {
        let wheel = self.wheel.clone();
        self.editor.apply(None, |c| editor::remove_wheel(c, &wheel));
        self.hub = false;
        self.message = Some(DELETED.to_owned());
    }

    pub fn duplicate(&mut self) {
        let at = self.sel;
        self.arrange(|c, wheel| editor::duplicate(c, wheel, at));
    }

    /// Makes the selected item a submenu that holds what it did.
    pub fn into_submenu(&mut self) {
        let at = self.sel;
        self.arrange(|c, wheel| editor::into_submenu(c, wheel, at));
    }

    /// Makes the selected submenu a single item. `sure` once the user has said that the rest
    /// of it may go: before that, it is asked when anything would be lost.
    pub fn into_item(&mut self, sure: bool) {
        let at = self.sel;
        let loses = self.face().and_then(|f| f.count).is_some_and(|n| n > 1)
            || at.child(0).is_some_and(|first| self.opens(first));
        if loses && !sure {
            self.confirm_flat = true;
            return;
        }
        self.arrange(|c, wheel| editor::into_item(c, wheel, at));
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
        let mut under = Vec::new();
        let mut above = at.parent();
        while let Some(parent) = above {
            under.push(self.face_at(parent)?.id.to_owned());
            above = parent.parent();
        }
        under.reverse();
        Some(ItemKey {
            wheel: self.wheel.clone(),
            under,
            id,
        })
    }

    /// Where the item of a key is on its wheel now.
    fn locate(&self, key: &ItemKey) -> Option<Spot> {
        let config = self.config();
        let mut found: Option<Spot> = None;
        for id in key.under.iter().chain([&key.id]) {
            let first = match found {
                Some(parent) => parent.child(0)?,
                None => Spot::Slot(0),
            };
            let len = editor::len_of(config, &key.wheel, first);
            found =
                Some((0..len).map(|i| first.at(i)).find(|&at| {
                    editor::entry(config, &key.wheel, at).is_some_and(|e| e.id == id)
                })?);
        }
        found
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
        let config = self.config();
        let mut found = Vec::new();
        let mut lists = vec![(Spot::Slot(0), Vec::new())];
        while let Some((first, under)) = lists.pop() {
            for i in 0..editor::len_of(config, &key.wheel, first) {
                let at = first.at(i);
                let Some(entry) = editor::entry(config, &key.wheel, at) else {
                    continue;
                };
                if entry.id == key.id {
                    found.push(under.clone());
                }
                if let (Some(_), Some(inside)) = (entry.count, at.child(0)) {
                    let mut under = under.clone();
                    under.push(entry.id.to_owned());
                    lists.push((inside, under));
                }
            }
        }
        if let [under] = found.as_slice() {
            key.under.clone_from(under);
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
            || icon_name::current(face.icon) == Tile::of(action).icon()
            || ["lib:app-window", "lib:globe", "lib:folder", "lib:circle"]
                .contains(&icon_name::current(face.icon));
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
        if let Some((label, icon)) = editor::face_mut(c, wheel, at) {
            change(label, icon);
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
            let (child, option) = match at {
                Spot::Slot(_) => (None, None),
                Spot::Child(_, i) => (Some(i), None),
                Spot::Sub(_, i, k) => (Some(i), Some(k)),
            };
            let at_action = ActionAt {
                child,
                option,
                step,
            };
            let Some(action) = editor::action_mut(slot, at_action) else {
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
                let why = editor::app_wheel_refusal(self.editor.draft(), &program);
                self.message = why.map(str::to_owned);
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
            Spot::Sub(i, child, k) => format!("{wheel}.slots[{i}].ring[{child}].items[{k}]"),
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
