use super::*;

impl Model {
    /// Forgets what was typed for one step, or for all of them: their places or kinds changed.
    pub(in super::super) fn drop_typed_steps(&mut self, only: Option<usize>) {
        let key = self.key();
        self.typed.retain(|(k, at, _)| {
            Some(k) != key.as_ref() || at.is_none() || (only.is_some() && *at != only)
        });
    }

    /// Changes the action of the selected item, or of one of its steps.
    pub(in super::super) fn action(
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

    pub(in super::super) fn pick_of(&mut self, step: Option<usize>, i: usize) {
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
    pub(in super::super) fn wheel_path(&self) -> String {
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
    pub(in super::super) fn item_path(&self) -> String {
        let wheel = self.wheel_path();
        match self.sel {
            Spot::Slot(i) => format!("{wheel}.slots[{i}]"),
            Spot::Child(i, child) => format!("{wheel}.slots[{i}].ring[{child}]"),
            Spot::Sub(i, child, k) => format!("{wheel}.slots[{i}].ring[{child}].items[{k}]"),
        }
    }

    /// Errors of the selected item's action or one of its steps.
    pub(in super::super) fn action_error(&self, step: Option<usize>) -> Option<String> {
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
