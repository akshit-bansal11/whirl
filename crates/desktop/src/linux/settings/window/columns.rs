use super::*;

impl Win {
    pub(super) fn area(&self, i: usize) -> Rect {
        [self.frame.nav, self.frame.tray, self.frame.panel][i]
    }

    pub(super) fn items(&self, i: usize) -> &[Item] {
        [&self.view.nav, &self.view.tray, &self.view.panel][i]
    }

    /// The column and item with the keyboard.
    pub(super) fn item(&self) -> Option<(usize, usize)> {
        match self.zone {
            Zone::Column(i) => self.widgets[i].focused().map(|item| (i, item)),
            _ => None,
        }
    }

    /// The field that has the keyboard.
    pub(super) fn edit(&self) -> Option<Field> {
        let (column, item) = self.item()?;
        match self.items(column).get(item) {
            Some(Item::Edit { field, .. }) => Some(*field),
            _ => None,
        }
    }

    /// Does what moves the keyboard, and tells the session of a field that was left.
    pub(super) fn moving(&mut self, f: impl FnOnce(&mut Self)) {
        let before = self.edit();
        f(self);
        #[cfg(feature = "e2e")]
        tracing::info!("settings focus {:?} {:?}", self.zone, self.item());
        if before.is_some() && before != self.edit() && !self.done {
            let effects = self.session.field_left(Keyboard::Ours(self.edit()));
            self.perform(effects);
        }
        self.dirty = true;
    }

    pub(super) fn tab(&mut self, back: bool) {
        if let Zone::Column(i) = self.zone
            && self.widgets[i].focus_next(back)
        {
            return;
        }
        let mut at = ZONES.iter().position(|&z| z == self.zone).unwrap_or(0);
        for _ in 0..ZONES.len() {
            at = (at + if back { ZONES.len() - 1 } else { 1 }) % ZONES.len();
            let there = match ZONES[at] {
                Zone::Top(i) => self.top(i),
                Zone::Wheel => self.view.wheels,
                Zone::Column(i) => {
                    self.blur();
                    (i != 1 || self.view.wheels) && self.widgets[i].focus_next(back)
                }
            };
            if there {
                self.zone = ZONES[at];
                if !matches!(self.zone, Zone::Column(_)) {
                    self.blur();
                }
                return;
            }
        }
    }

    fn change(&mut self, field: Field, value: Value) {
        let effects = self.session.change(field, value);
        self.perform(effects);
    }

    pub(super) fn model(&mut self, change: impl FnOnce(&mut Model)) {
        let effects = self.session.edit(change);
        self.perform(effects);
    }

    /// The text of the field with the keyboard.
    pub(super) fn value(&self) -> Option<String> {
        let (column, item) = self.item()?;
        self.widgets[column].field(item).map(|f| f.text.clone())
    }

    /// Does what a control of column `column` says.
    pub(super) fn act(&mut self, column: usize, act: Act) {
        self.dirty = true;
        match act {
            Act::None => {}
            Act::Press(cmd) => {
                let effects = self.session.press(cmd);
                self.perform(effects);
            }
            Act::Check(field, on) => self.change(field, Value::Index(usize::from(on))),
            Act::Choose(field, mut at) => {
                // Without a chooser its line is not in the list.
                if field == Field::OutputFolder && !self.chooser && at >= 2 {
                    at += 1;
                }
                self.change(field, Value::Index(at));
                self.stale = true;
            }
            Act::Text(field, edit) => match edit {
                Edit::None => {}
                Edit::Changed => {
                    if let Some(text) = self.value() {
                        self.change(field, Value::Text(text));
                    }
                }
                Edit::Copy(text) => self.copy(text),
                Edit::Cut(cut) => {
                    self.copy(cut.clone());
                    if let Some(text) = self.value() {
                        self.change(field, Value::Text(text));
                    }
                }
                Edit::Paste => self.paste(false),
            },
            Act::Pick(grid, at) => {
                if let Some(name) = self.icon_of(column, grid, at) {
                    self.model(|m| m.pick_icon(&name));
                }
            }
            Act::Select(step) => self.change(Field::Steps, Value::Index(step)),
            Act::MoveStep { from, to } => self.model(|m| m.move_step(from, to)),
            Act::Forget(at) => {
                if let Some(name) = self.icon_of(column, Field::OwnGrid, at) {
                    let effects = self.session.forget_icon(&name);
                    self.perform(effects);
                }
            }
        }
    }

    /// The icon in place `at` of the grid `grid`.
    fn icon_of(&self, column: usize, grid: Field, at: usize) -> Option<String> {
        self.items(column).iter().find_map(|item| match item {
            Item::Grid { field, icons, .. } if *field == grid => {
                icons.get(at).map(|icon| icon.name.clone())
            }
            _ => None,
        })
    }
}
