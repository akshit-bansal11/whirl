use super::*;

impl Win {
    pub(super) fn event(&mut self, event: Event) {
        match event {
            Event::Expose(e) if e.count == 0 => self.put(0, self.size.1),
            Event::ConfigureNotify(e) => {
                let size = (i32::from(e.width), i32::from(e.height));
                if e.window == self.window && size != self.size {
                    self.size = size;
                    self.pixels = Vec::new();
                    self.stale = true;
                }
            }
            Event::SelectionNotify(e) => self.drop_data(&e),
            Event::ClientMessage(e) if e.type_ != self.atoms.WM_PROTOCOLS => self.xdnd(&e),
            Event::ClientMessage(e) if e.type_ == self.atoms.WM_PROTOCOLS => {
                let data = e.data.as_data32();
                if data[0] == self.atoms.WM_DELETE_WINDOW {
                    self.close_request();
                } else if data[0] == self.atoms._NET_WM_PING {
                    let mut pong = e;
                    pong.window = self.root;
                    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
                    let _ = self.conn.send_event(false, self.root, mask, pong);
                }
            }
            Event::FocusIn(_) => {
                self.focused = true;
                self.touched();
                self.ask_desktop();
            }
            Event::FocusOut(_) => {
                self.focused = false;
                self.editing.down = None;
                self.caret = true;
                self.blink_at = None;
                self.dirty = true;
            }
            Event::MappingNotify(_) | Event::XkbNewKeyboardNotify(_) | Event::XkbMapNotify(_) => {
                if let Ok(keymap) = Keymap::read(&self.conn) {
                    self.keymap = keymap;
                }
            }
            Event::SelectionRequest(e) => self.give_selection(&e),
            Event::SelectionClear(e) if e.selection == self.atoms.CLIPBOARD => self.copied.clear(),
            Event::SelectionClear(_) => self.primary.clear(),
            Event::KeyPress(e) if !self.modal => {
                self.touched();
                let repeated = self.editing.down.replace(e.detail) == Some(e.detail);
                self.moving(|win| win.key(e.detail, u16::from(e.state), repeated));
                self.own_primary();
            }
            Event::KeyRelease(e) => {
                if self.editing.down == Some(e.detail) {
                    self.editing.down = None;
                }
            }
            Event::ButtonPress(e) if !self.modal => {
                self.touched();
                let near = e.time.wrapping_sub(self.clicked.0) < DOUBLE_CLICK_MS
                    && (e.event_x - self.clicked.1).abs() < 5
                    && (e.event_y - self.clicked.2).abs() < 5;
                let count = if near && e.detail == 1 {
                    self.clicked.3 + 1
                } else {
                    1
                };
                self.clicked = (e.time, e.event_x, e.event_y, count);
                let at = (i32::from(e.event_x), i32::from(e.event_y));
                let shift = u16::from(e.state) & 1 != 0;
                self.moving(|win| win.button(e.detail, at, shift, count));
            }
            Event::ButtonRelease(e) if e.detail == 1 => {
                let at = (i32::from(e.event_x), i32::from(e.event_y));
                self.release(at);
            }
            Event::MotionNotify(e) => {
                self.motion((i32::from(e.event_x), i32::from(e.event_y)));
            }
            Event::LeaveNotify(_) => {
                self.dirty |= self.hover.take().is_some();
            }
            _ => {}
        }
    }

    fn key(&mut self, code: u8, state: u16, repeated: bool) {
        let sym = self.keymap.sym(code, state);
        // Shift and its like, and the keys that change the layout.
        if matches!(sym, 0 | 0xffe1..=0xffee | 0xfe01..=0xfe0f | 0xff7e | 0xff7f) {
            return;
        }
        let [shift, ctrl, alt, windows] = [1, 4, 8, 0x40].map(|bit| state & bit != 0);
        self.rings = true;
        let (tab, back_tab, escape) = (sym == 0xff09, sym == 0xfe20, sym == 0xff1b);
        // A recorder takes every key but the ones that leave it.
        if let Some(field @ (Field::Shortcut | Field::Keys | Field::StepKeys(_))) = self.edit() {
            if tab || back_tab {
                self.tab(back_tab || shift);
            } else if escape {
                self.tab(false);
            } else {
                let (scan, extended) = keys::scan(code);
                if let Some(name) = editor::key_code(scan, extended) {
                    let mods = [ctrl, alt, shift, windows];
                    let effects = self.session.record(field, mods, &name);
                    self.perform(effects);
                }
            }
            return;
        }
        if tab || back_tab {
            self.dead = None;
            return self.tab(back_tab || shift);
        }
        if keys::is_dead(sym) {
            self.dead = Some(sym);
            return;
        }
        let open = self
            .item()
            .is_some_and(|(column, _)| self.widgets[column].popup().is_some());
        if escape && !open {
            if self.cancel_drag() {
                return;
            }
            if self.dead.take().is_none() {
                self.hold = None;
                let effects = self.session.escape();
                self.perform(effects);
            }
            return;
        }
        let letter = self.keymap.letter(code);
        if ctrl && !alt && !windows && !shift && letter == Some('z') {
            let effects = self.session.undo();
            return self.perform(effects);
        }
        // The other keys for the clipboard.
        let insert = sym == 0xff63 || sym == 0xff9e;
        let delete = sym == 0xffff || sym == 0xff9f;
        let key = if insert && ctrl {
            Some((Key::Letter('c'), true))
        } else if insert && shift {
            Some((Key::Letter('v'), true))
        } else if delete && shift {
            Some((Key::Letter('x'), true))
        } else if ctrl {
            letter
                .map(|c| (Key::Letter(c), true))
                .or_else(|| keys::named(sym).map(|k| (k, true)))
        } else {
            keys::named(sym).map(|k| (k, false))
        };
        let typed = (!ctrl && !alt && !windows)
            .then(|| keys::char_of(sym))
            .flatten();
        match self.zone {
            Zone::Top(i) => {
                if matches!(key, Some((Key::Enter | Key::Space, _))) {
                    self.press_top(i);
                }
            }
            Zone::Wheel => {
                let number = match key {
                    Some((Key::Enter, _)) => wheel_keys::ENTER,
                    Some((Key::Left, _)) => wheel_keys::LEFT,
                    Some((Key::Up, _)) => wheel_keys::UP,
                    Some((Key::Right, _)) => wheel_keys::RIGHT,
                    Some((Key::Down, _)) => wheel_keys::DOWN,
                    Some((Key::Home, _)) => wheel_keys::HOME,
                    // A key held down deletes one item, not the wheel.
                    Some((Key::Delete, _)) if !repeated => wheel_keys::DELETE,
                    Some((Key::PageUp, _)) => wheel_keys::PAGE_UP,
                    Some((Key::PageDown, _)) => wheel_keys::PAGE_DOWN,
                    Some((Key::Letter('d'), _)) => wheel_keys::D,
                    _ => return,
                };
                let effects = self.session.key(number, ctrl);
                self.perform(effects);
            }
            Zone::Column(column) => {
                let edit = self.edit().is_some();
                // In a field, Space is text like any other.
                if let Some(c) = typed
                    && (edit || key.is_none())
                {
                    let text = match self.dead.take() {
                        Some(dead) => keys::compose(dead, c),
                        None => c.to_string(),
                    };
                    let act = self.widgets[column].text(&text);
                    return self.act(column, act);
                }
                let Some((mut key, ctrl_key)) = key else {
                    return;
                };
                let turned = self.value().is_some_and(|text| draw::right_to_left(&text));
                key = match key {
                    Key::Left if turned => Key::Right,
                    Key::Right if turned => Key::Left,
                    other => other,
                };
                let act = self.widgets[column].key(key, shift, ctrl_key);
                let entered = key == Key::Enter
                    && edit
                    && matches!(act, Act::None | Act::Text(_, Edit::None));
                self.act(column, act);
                if entered {
                    let effects = self.session.enter_field();
                    self.perform(effects);
                }
            }
        }
    }

    /// The column at a point of the window, and the point in it.
    fn column_at(&self, (x, y): (i32, i32)) -> Option<(usize, i32, i32)> {
        (0..3)
            .filter(|&i| i != 1 || self.view.wheels)
            .find(|&i| inside(self.area(i), x, y))
            .map(|i| (i, x - self.area(i).x, y - self.area(i).y))
    }

    /// The column with an open list, where that list is, and how a point of the window is one of
    /// the column's for it.
    fn popup(&self) -> Option<(usize, Rect, i32, i32)> {
        (0..3).find_map(|i| {
            let open = self.widgets[i].popup()?;
            let area = self.area(i);
            let at = draw::popup_rect(open.rect, area, self.size.1);
            Some((i, at, area.x, at.y - open.rect.y))
        })
    }

    /// The place in a field's text that a point of the window is at.
    fn caret_at(&mut self, column: usize, item: usize, (x, y): (i32, i32)) -> Option<usize> {
        let area = self.area(column);
        let place = self.columns[column]
            .places
            .iter()
            .find(|p| p.item == item && !p.beside)?;
        let widgets = &self.widgets[column];
        let room = Rect {
            y: place.rect.y - widgets.scroll(),
            ..place.rect
        };
        let focused = widgets.focused() == Some(item);
        let mut text = Type {
            renderer: &mut self.renderer,
            scale: self.scale,
        };
        let field = widgets.field(item)?;
        let at = (x - area.x, y - area.y);
        Some(draw::caret_at(&mut text, field, room, focused, at))
    }

    fn button(&mut self, button: u8, at: (i32, i32), shift: bool, count: u32) {
        let (x, y) = at;
        self.rings = false;
        self.dead = None;
        if matches!(button, 4 | 5) {
            let rows = if button == 4 { -NOTCH } else { NOTCH };
            if let Some((i, list, left, moved)) = self.popup()
                && inside(list, x, y)
            {
                let area = self.area(i);
                self.widgets[i].wheel(x - left, y - area.y - (moved - area.y), rows);
            } else if let Some((i, lx, ly)) = self.column_at(at) {
                self.widgets[i].wheel(lx, ly, rows);
            }
            return;
        }
        if let Some((i, list, left, moved)) = self.popup() {
            // A click beside the open list only closes it.
            let act = if inside(list, x, y) && button == 1 {
                self.widgets[i].click(x - left, y - moved)
            } else {
                self.widgets[i].click(-1, -1)
            };
            return self.act(i, act);
        }
        if button == 1 {
            self.cancel_drag();
            if let Some(i) = (0..4).find(|&i| self.top(i) && inside(self.top_rect(i), x, y)) {
                self.blur();
                self.zone = Zone::Top(i);
                return self.press_top(i);
            }
            if self.press_canvas(at) {
                return;
            }
        }
        let Some((column, lx, ly)) = self.column_at(at) else {
            return;
        };
        let area = self.area(column);
        let bar = (10.0 * self.scale) as i32;
        if button == 1 && lx >= area.w - bar && self.columns[column].height > area.h {
            self.hold = Some(Hold::Scroll(column));
            return self.motion(at);
        }
        if button == 3 {
            if let Some((item, cell)) = self.widgets[column].cell_at(lx, ly)
                && matches!(
                    self.items(column).get(item),
                    Some(Item::Grid {
                        field: Field::OwnGrid,
                        ..
                    })
                )
            {
                self.act(column, Act::Forget(cell));
            }
            return;
        }
        let Some(item) = self.widgets[column].hit(lx, ly) else {
            return;
        };
        for (i, widgets) in self.widgets.iter_mut().enumerate() {
            if i != column {
                widgets.blur();
            }
        }
        self.zone = Zone::Column(column);
        let act = self.widgets[column].click(lx, ly);
        if button == 1
            && column == 1
            && let Some(Item::Button {
                cmd: Cmd::Add(tile),
                ..
            }) = self.items(column).get(item)
        {
            let tile = *tile;
            return self.press_tile(tile, at);
        }
        match self.items(column).get(item) {
            Some(Item::Edit { .. }) => {
                if let Some(caret) = self.caret_at(column, item, at) {
                    let widgets = &mut self.widgets[column];
                    match count {
                        2 => widgets.select(item, caret, false),
                        3.. => widgets.select(item, caret, true),
                        _ => widgets.pointer(item, caret, shift),
                    }
                }
                if button == 2 {
                    self.paste(true);
                } else if button == 1 && count == 1 {
                    self.hold = Some(Hold::Text(column, item));
                }
            }
            Some(Item::Steps { .. }) if button == 1 => {
                if let Act::Select(from) = act {
                    self.hold = Some(Hold::Step(column, item, from));
                }
                self.act(column, act);
            }
            _ if button == 1 => self.act(column, act),
            _ => {}
        }
    }

    fn motion(&mut self, at: (i32, i32)) {
        if self.drag_to(at) {
            return;
        }
        match self.hold {
            Some(Hold::Text(column, item)) => {
                if let Some(caret) = self.caret_at(column, item, at) {
                    self.widgets[column].pointer(item, caret, true);
                    self.dirty = true;
                }
            }
            Some(Hold::Scroll(column)) => {
                let area = self.area(column);
                let all = self.columns[column].height;
                let to = (at.1 - area.y) * all / area.h.max(1) - area.h / 2;
                self.widgets[column].scroll_to(to);
                self.dirty = true;
            }
            _ => {
                let hover = self
                    .column_at(at)
                    .and_then(|(i, x, y)| self.widgets[i].hit(x, y).map(|item| (i, item)));
                if hover != self.hover {
                    self.hover = hover;
                    self.dirty = true;
                    let text = hover.is_some_and(|(i, item)| {
                        matches!(self.items(i).get(item), Some(Item::Edit { .. }))
                    });
                    let cursor = if text { self.ibeam } else { NONE };
                    let _ = self.conn.change_window_attributes(
                        self.window,
                        &ChangeWindowAttributesAux::new().cursor(cursor),
                    );
                }
            }
        }
    }

    fn release(&mut self, at: (i32, i32)) {
        if self.drop_drag(at) {
            return;
        }
        match self.hold.take() {
            Some(Hold::Step(column, item, from)) => {
                let y = at.1 - self.area(column).y + self.widgets[column].scroll();
                let top = self.columns[column]
                    .places
                    .iter()
                    .find(|p| p.item == item)
                    .map_or(0, |p| p.rect.y);
                let row = (y - top) / ((28.0 * self.scale) as i32).max(1);
                let count = match self.items(column).get(item) {
                    Some(Item::Steps { names, .. }) => names.len(),
                    _ => 0,
                };
                if let Ok(to) = usize::try_from(row)
                    && to < count
                    && to != from
                {
                    self.model(|m| m.move_step(from, to));
                }
            }
            Some(Hold::Text(..)) => self.own_primary(),
            _ => {}
        }
    }
}
