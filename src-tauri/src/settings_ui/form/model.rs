//! Everything the window shows, and what each edit does to it.

use whirl_core::text::web_address;

use super::*;

/// What is selected, as the window shows it.
pub struct Face<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub action: Option<&'a Action>,
}

/// The making of a new wheel.
#[derive(Default)]
pub struct NewWheel {
    pub for_app: bool,
    pub program: String,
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
    pub typed: Option<(Option<usize>, String)>,
    /// The icon grid is open.
    pub icons: bool,
    pub search: String,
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
    pub shortcut_refused: bool,
    pub confirm_reset: bool,
    /// Why the last save was refused.
    pub errors: Vec<String>,
    /// Why the last thing could not be done.
    pub message: Option<String>,
    /// Items whose icon the user picked: it is not replaced.
    pub picked: HashSet<String>,
    /// Items waiting for their icon, with what it is of.
    pub wanted: HashMap<String, String>,
    /// Those asked for and not answered yet.
    pub asked: HashSet<String>,
    /// Why an item has no icon of its own.
    pub icon_errors: HashMap<String, String>,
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
            typed: None,
            icons: false,
            search: String::new(),
            new_wheel: None,
            programs: Vec::new(),
            apps: Vec::new(),
            own: Vec::new(),
            autostart: false,
            autostart_error: None,
            options: None,
            all_options: false,
            downloads: None,
            shortcut_refused: false,
            confirm_reset: false,
            errors: Vec::new(),
            message: None,
            picked: HashSet::new(),
            wanted: HashMap::new(),
            asked: HashSet::new(),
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
        self.hub = false;
        self.sel = at;
        self.step = 0;
        self.typed = None;
        self.icons = false;
        self.search.clear();
        self.message = None;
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

    /// The place of a canvas row; `None` is the middle.
    pub fn spot_of_row(&self, row: usize) -> Option<Spot> {
        match row {
            0 => None,
            1..=8 => Some(Spot::Slot(row - 1)),
            _ => self.ring.map(|slot| Spot::Child(slot, row - 9)),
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
                self.typed = None;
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
            self.want(&id);
        }
    }

    /// Puts a ready item at a place, such as a dropped file.
    pub fn add_item(&mut self, item: Slot, at: Spot) {
        let id = item.id.clone();
        self.arrange(|c, wheel| editor::insert(c, wheel, at, item));
        if self.face().is_some_and(|f| f.id == id) {
            self.want(&id);
        }
    }

    pub fn move_item(&mut self, from: Spot, to: Spot) {
        self.arrange(|c, wheel| editor::move_item(c, wheel, from, to));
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

    /// Asks for the selected item's own icon later, if it is to have one.
    fn want(&mut self, id: &str) {
        let Some(face) = self.face() else {
            return;
        };
        let Some(Action::Open { target }) = face.action else {
            return;
        };
        let tile = Tile::of(&Action::Open {
            target: target.clone(),
        });
        let automatic = face.icon.starts_with("auto:")
            || face.icon == tile.icon()
            || ["AppWindow", "Globe", "Folder"].contains(&face.icon);
        if face.id == id && automatic && !self.picked.contains(id) {
            let target = target.clone();
            self.icon_errors.remove(id);
            self.asked.remove(id);
            self.wanted.insert(id.to_owned(), target);
        }
    }

    /// "Automatic" asks again, whatever the icon is now.
    pub fn automatic(&mut self) {
        let Some((id, Some(Action::Open { target }))) =
            self.face().map(|f| (f.id.to_owned(), f.action.cloned()))
        else {
            return;
        };
        self.picked.remove(&id);
        self.icon_errors.remove(&id);
        self.asked.remove(&id);
        self.wanted.insert(id, target);
        self.icons = false;
    }

    /// An asked-for icon, or why there is none.
    pub fn arrived(&mut self, id: &str, target: &str, answer: Result<String, String>) {
        // An answer about an older target is not wanted any more.
        if self.wanted.get(id).map(String::as_str) != Some(target) || self.picked.contains(id) {
            return;
        }
        self.wanted.remove(id);
        self.asked.remove(id);
        match answer {
            Ok(icon) => {
                let action = Action::Open {
                    target: target.to_owned(),
                };
                self.editor
                    .amend(|c| editor::set_icon(c, id, &action, &icon));
            }
            Err(error) => {
                self.icon_errors.insert(id.to_owned(), error);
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
        let Some(id) = self.face().map(|f| f.id.to_owned()) else {
            return;
        };
        let (wheel, at) = (self.wheel.clone(), self.sel);
        self.editor.apply(None, |c| {
            Self::face_mut(c, &wheel, at, |_, icon| name.clone_into(icon));
        });
        self.wanted.remove(&id);
        self.icon_errors.remove(&id);
        self.picked.insert(id);
        self.icons = false;
        self.search.clear();
    }

    /// Changes the action of the selected item, or of one of its steps.
    pub(super) fn action(
        &mut self,
        step: Option<usize>,
        tag: Option<&str>,
        change: impl FnOnce(&mut Action),
    ) {
        let (wheel, at) = (self.wheel.clone(), self.sel);
        self.editor.apply(tag, |c| {
            let Some(slot) = editor::slot_mut(c, &wheel, at.slot()) else {
                return;
            };
            let child = match at {
                Spot::Slot(_) => None,
                Spot::Child(_, i) => Some(i),
            };
            if let Some(action) = editor::action_mut(slot, ActionAt { child, step }) {
                change(action);
            }
        });
        if step.is_none() {
            if let Some(id) = self.face().map(|f| f.id.to_owned()) {
                self.want(&id);
            }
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
        self.typed = None;
        if !address {
            return self.set_value(step, text, true);
        }
        match web_address(&text) {
            Some(url) => self.set_value(step, url, true),
            None => self.typed = Some((step, text)),
        }
    }

    pub fn set_value(&mut self, step: Option<usize>, text: String, typed: bool) {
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
        self.action(None, None, |a| editor::remove_step(a, step));
        self.step = step.saturating_sub(1);
    }

    /// A step dragged, or moved with the keys, to another place.
    pub fn move_step(&mut self, from: usize, to: usize) {
        self.action(None, None, |action| {
            if let Action::Combo { steps } = action
                && from < steps.len()
                && to < steps.len()
            {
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
