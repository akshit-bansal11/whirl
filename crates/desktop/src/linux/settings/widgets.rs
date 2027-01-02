//! What the controls of one column hold beside what the settings say: the focus, the text fields,
//! the open list of a combo box, the place in a list or a grid, and how far all is scrolled. No
//! drawing: the window of L3 reads this state and draws it.
//!
//! The order of the items is the Tab order, as in the shared layout. A window has a `Widgets` for
//! each column and goes on to the next when [`Widgets::focus_next`] says there is no more.

use whirl_app::settings_ui::form::{Cmd, Field, Item};
use whirl_app::settings_ui::layout::{CELL, Column, Measure, Rect};

use super::field::{Edit, Key, TextField};

/// Logical units: the closed height of a combo box, and a row of its list and of the steps.
const BOX: i32 = 32;
const ROW: i32 = 28;

/// What is to be told or done after a key or a click. No `Debug`, as it can hold typed text.
#[derive(PartialEq)]
pub enum Act {
    None,
    Press(Cmd),
    Check(Field, bool),
    Choose(Field, usize),
    Text(Field, Edit),
    /// An icon of a grid.
    Pick(Field, usize),
    /// A step of the list.
    Select(usize),
    MoveStep {
        from: usize,
        to: usize,
    },
    /// Delete on one of the person's own icons.
    Forget(usize),
}

enum Control {
    /// The keys recorders are not typed into: the window records before it asks here.
    Edit {
        field: Field,
        typed: bool,
        one_line: bool,
    },
    Choice {
        field: Field,
        names: Vec<String>,
        selected: Option<usize>,
    },
    Check {
        field: Field,
        on: bool,
    },
    Button(Cmd),
    Steps {
        count: usize,
        selected: usize,
    },
    Grid {
        field: Field,
        count: usize,
        columns: usize,
        rows: usize,
    },
}

/// One control that can be focused and clicked.
struct Stop {
    item: usize,
    key: (u8, Option<Field>, Option<Cmd>),
    /// Where it is, a check box with its text beside it.
    rects: Vec<Rect>,
    control: Control,
}

/// The place in a grid.
struct Grid {
    field: Field,
    /// What the settings had chosen when last told.
    selected: Option<usize>,
    at: usize,
    top: usize,
}

struct Popup {
    field: Field,
    at: usize,
    top: usize,
}

/// The open list of a combo box.
pub struct Shown {
    pub item: usize,
    pub rect: Rect,
    /// The first name in it, and the one the keys are on.
    pub first: usize,
    pub at: usize,
}

#[derive(Default)]
pub struct Widgets {
    stops: Vec<Stop>,
    /// A place in `stops`.
    focus: Option<usize>,
    fields: Vec<(Field, TextField)>,
    grids: Vec<Grid>,
    popup: Option<Popup>,
    scroll: i32,
    height: i32,
    visible: i32,
    /// The sizes in the window's pixels.
    cell: i32,
    row: i32,
    closed: i32,
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// `top` moved as little as it takes to show `at` among `rows`.
fn show(top: usize, at: usize, rows: usize) -> usize {
    top.clamp((at + 1).saturating_sub(rows), at)
}

/// The place a key leads to in a list of `count`, `step` to the line and `page` to the screen.
fn go(key: Key, at: usize, count: usize, step: usize, page: usize) -> Option<usize> {
    let next = match key {
        Key::Left => at.saturating_sub(1),
        Key::Right => at + 1,
        Key::Up => at.saturating_sub(step),
        Key::Down => at + step,
        Key::PageUp => at.saturating_sub(page),
        Key::PageDown => at + page,
        Key::Home => 0,
        Key::End => count,
        _ => return None,
    };
    Some(next.min(count.saturating_sub(1)))
}

/// The next name from `from` that starts with the letter typed.
fn starting(names: &[String], from: usize, typed: &str) -> Option<usize> {
    let letter = typed.chars().next()?.to_lowercase().next()?;
    (1..=names.len())
        .map(|i| (from + i) % names.len())
        .find(|&i| names[i].to_lowercase().starts_with(letter))
}

impl Widgets {
    /// Takes over what the column now shows, `visible` of it at a time. Focus, caret and places
    /// stay with their controls.
    pub fn sync(&mut self, items: &[Item], column: &Column, m: &dyn Measure, visible: i32) {
        let had = self.focus.map(|i| (self.stops[i].key, i));
        (self.cell, self.row, self.closed) = (m.px(CELL), m.px(ROW), m.px(BOX));
        (self.height, self.visible) = (column.height, visible);
        self.stops = Vec::new();
        for place in column.places.iter().filter(|p| p.shown) {
            // The second place of a check box is its text.
            if place.beside {
                if let Some(stop) = self.stops.last_mut().filter(|s| s.item == place.item) {
                    stop.rects.push(place.rect);
                }
                continue;
            }
            let Some(item) = items.get(place.item) else {
                continue;
            };
            let mut rect = place.rect;
            let control = match item {
                Item::Edit {
                    field,
                    value,
                    limit,
                    lines,
                } => {
                    let found = self.fields.iter_mut().find(|(f, _)| f == field);
                    match found {
                        Some((_, state)) => state.set(value),
                        None => {
                            let state = TextField::new(value, *limit, *lines);
                            self.fields.push((*field, state));
                        }
                    }
                    Control::Edit {
                        field: *field,
                        typed: !matches!(field, Field::Shortcut | Field::Keys | Field::StepKeys(_)),
                        one_line: *lines <= 1,
                    }
                }
                Item::Choice {
                    field,
                    names,
                    selected,
                } => {
                    // Its place has the height of the open list.
                    rect.h = self.closed;
                    Control::Choice {
                        field: *field,
                        names: names.clone(),
                        selected: *selected,
                    }
                }
                Item::Check { field, on, .. } => Control::Check {
                    field: *field,
                    on: *on,
                },
                Item::Button {
                    cmd, enabled: true, ..
                } => Control::Button(*cmd),
                Item::Steps { names, selected } => Control::Steps {
                    count: names.len(),
                    selected: selected.unwrap_or(0),
                },
                Item::Grid {
                    field,
                    icons,
                    selected,
                } => {
                    let columns = usize::try_from(rect.w / self.cell.max(1))
                        .unwrap_or(0)
                        .max(1);
                    let rows = usize::try_from(rect.h / self.cell.max(1))
                        .unwrap_or(0)
                        .max(1);
                    let last = icons.len().saturating_sub(1);
                    let at = match self.grids.iter().position(|g| g.field == *field) {
                        Some(i) => i,
                        None => {
                            self.grids.push(Grid {
                                field: *field,
                                selected: None,
                                at: 0,
                                top: 0,
                            });
                            self.grids.len() - 1
                        }
                    };
                    let grid = &mut self.grids[at];
                    if grid.selected != *selected {
                        grid.selected = *selected;
                        grid.at = selected.unwrap_or(0);
                    }
                    grid.at = grid.at.min(last);
                    grid.top = show(grid.top, grid.at / columns, rows);
                    Control::Grid {
                        field: *field,
                        count: icons.len(),
                        columns,
                        rows,
                    }
                }
                _ => continue,
            };
            self.stops.push(Stop {
                item: place.item,
                key: item.key(),
                rects: vec![rect],
                control,
            });
        }
        let stops = &self.stops;
        self.fields
            .retain(|(field, _)| stops.iter().any(|s| s.key.1 == Some(*field)));
        self.grids
            .retain(|grid| stops.iter().any(|s| s.key.1 == Some(grid.field)));
        // A control that went leaves the focus to the one now in its place.
        self.focus = had.and_then(|(key, at)| {
            let same = stops.iter().position(|s| s.key == key);
            same.or_else(|| stops.len().checked_sub(1).map(|last| at.min(last)))
        });
        if self
            .popup
            .as_ref()
            .is_some_and(|p| !stops.iter().any(|s| s.key.1 == Some(p.field)))
        {
            self.popup = None;
        }
        self.scroll_to(self.scroll);
    }

    /// The item with the keyboard.
    pub fn focused(&self) -> Option<usize> {
        self.focus.map(|i| self.stops[i].item)
    }

    /// The text of the field that is item `item`.
    pub fn field(&self, item: usize) -> Option<&TextField> {
        let stop = self.stops.iter().find(|s| s.item == item)?;
        let Control::Edit { field, .. } = stop.control else {
            return None;
        };
        self.fields.iter().find(|(f, _)| *f == field).map(|f| &f.1)
    }

    fn field_mut(&mut self, field: Field) -> Option<&mut TextField> {
        self.fields
            .iter_mut()
            .find(|(f, _)| *f == field)
            .map(|f| &mut f.1)
    }

    /// Puts the caret of the field that is item `item` at `at`, as a click does.
    pub fn pointer(&mut self, item: usize, at: usize, extend: bool) {
        if let Some(field) = self.field_of(item) {
            field.place(at, extend);
        }
    }

    /// The word around `at`, or all of the text.
    pub fn select(&mut self, item: usize, at: usize, all: bool) {
        if let Some(field) = self.field_of(item) {
            if all {
                field.select_all();
            } else {
                field.select_word(at);
            }
        }
    }

    fn field_of(&mut self, item: usize) -> Option<&mut TextField> {
        let stop = self.stops.iter().find(|s| s.item == item)?;
        let Control::Edit {
            field, typed: true, ..
        } = stop.control
        else {
            return None;
        };
        self.field_mut(field)
    }

    /// The first row and the place of the grid that is item `item`.
    pub fn place_in_grid(&self, item: usize) -> Option<(usize, usize)> {
        let stop = self.stops.iter().find(|s| s.item == item)?;
        let grid = self.grids.iter().find(|g| stop.key.1 == Some(g.field))?;
        Some((grid.top, grid.at))
    }

    /// How far the column is scrolled.
    pub fn scroll(&self) -> i32 {
        self.scroll
    }

    /// For other items than those there: the next [`Widgets::sync`] holds `to` to their length.
    pub fn set_scroll(&mut self, to: i32) {
        self.scroll = to;
    }

    pub fn scroll_to(&mut self, to: i32) {
        self.scroll = to.clamp(0, (self.height - self.visible).max(0));
    }

    fn set_focus(&mut self, at: usize) {
        self.focus = Some(at);
        self.popup = None;
        let Some(r) = self.stops[at].rects.first().copied() else {
            return;
        };
        // The top wins when a control is higher than what shows.
        self.scroll_to(self.scroll.max(r.y + r.h - self.visible).min(r.y));
    }

    /// Takes the keyboard from the column.
    pub fn blur(&mut self) {
        self.focus = None;
        self.popup = None;
    }

    /// Tab, or Shift+Tab when `back`. False when the column has no more that way: the focus has
    /// left it.
    pub fn focus_next(&mut self, back: bool) -> bool {
        let next = match (self.focus, back) {
            (None, false) => Some(0),
            (None, true) => self.stops.len().checked_sub(1),
            (Some(at), false) => Some(at + 1),
            (Some(at), true) => at.checked_sub(1),
        };
        let Some(next) = next.filter(|&i| i < self.stops.len()) else {
            self.blur();
            return false;
        };
        self.set_focus(next);
        // As a dialog does: what is typed next replaces the line.
        if let Control::Edit {
            field,
            one_line: true,
            ..
        } = self.stops[next].control
            && let Some(state) = self.field_mut(field)
        {
            state.select_all();
        }
        true
    }

    /// The item at a point of the column as it shows now.
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.stop_at(x, y).map(|i| self.stops[i].item)
    }

    fn stop_at(&self, x: i32, y: i32) -> Option<usize> {
        let y = y + self.scroll;
        self.stops
            .iter()
            .position(|s| s.rects.iter().any(|&r| inside(r, x, y)))
    }

    /// The open list, where the column shows now.
    pub fn popup(&self) -> Option<Shown> {
        let popup = self.popup.as_ref()?;
        let stop = self.stops.iter().find(|s| s.key.1 == Some(popup.field))?;
        let Control::Choice { names, .. } = &stop.control else {
            return None;
        };
        let r = *stop.rects.first()?;
        let rows = i32::try_from(names.len().min(self.popup_rows())).unwrap_or(0);
        Some(Shown {
            item: stop.item,
            rect: Rect {
                y: r.y + r.h - self.scroll,
                h: rows * self.row,
                ..r
            },
            first: popup.top,
            at: popup.at,
        })
    }

    fn popup_rows(&self) -> usize {
        // The layout gives an open list ten rows of room.
        usize::try_from(10 * self.closed / self.row.max(1)).unwrap_or(1)
    }

    fn open(&mut self, field: Field, at: usize) {
        let top = show(0, at, self.popup_rows());
        self.popup = Some(Popup { field, at, top });
    }

    /// The grid and which of its icons is at a point, for a click of either button.
    pub fn cell_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let stop = &self.stops[self.stop_at(x, y)?];
        let Control::Grid {
            field,
            count,
            columns,
            ..
        } = stop.control
        else {
            return None;
        };
        let r = stop.rects.first()?;
        let column = usize::try_from((x - r.x) / self.cell.max(1)).ok()?;
        let row = usize::try_from((y + self.scroll - r.y) / self.cell.max(1)).ok()?;
        let top = self.grids.iter().find(|g| g.field == field)?.top;
        let at = (top + row) * columns + column;
        (column < columns && at < count).then_some((stop.item, at))
    }

    /// The main button went down.
    pub fn click(&mut self, x: i32, y: i32) -> Act {
        if let Some(shown) = self.popup() {
            let Some(popup) = self.popup.take() else {
                return Act::None;
            };
            // A click beside the open list only closes it.
            if !inside(shown.rect, x, y) {
                return Act::None;
            }
            let row = usize::try_from((y - shown.rect.y) / self.row.max(1)).unwrap_or(0);
            return Act::Choose(popup.field, popup.top + row);
        }
        let Some(at) = self.stop_at(x, y) else {
            return Act::None;
        };
        let cell = self.cell_at(x, y);
        let in_list = y + self.scroll - self.stops[at].rects.first().map_or(0, |r| r.y);
        self.set_focus(at);
        match &self.stops[at].control {
            Control::Edit { .. } => Act::None,
            Control::Choice {
                field, selected, ..
            } => {
                let (field, selected) = (*field, selected.unwrap_or(0));
                self.open(field, selected);
                Act::None
            }
            Control::Check { field, on } => Act::Check(*field, !on),
            Control::Button(cmd) => Act::Press(*cmd),
            Control::Steps { count, .. } => {
                let last = count.saturating_sub(1);
                let row = usize::try_from(in_list / self.row.max(1)).unwrap_or(0);
                self.select_step(at, row.min(last))
            }
            Control::Grid { field, .. } => {
                let field = *field;
                let Some((_, index)) = cell else {
                    return Act::None;
                };
                if let Some(grid) = self.grids.iter_mut().find(|g| g.field == field) {
                    grid.at = index;
                }
                Act::Pick(field, index)
            }
        }
    }

    fn select_step(&mut self, stop: usize, to: usize) -> Act {
        let Control::Steps { selected, .. } = &mut self.stops[stop].control else {
            return Act::None;
        };
        *selected = to;
        Act::Select(to)
    }

    /// The wheel of the mouse, `rows` down or, below zero, up. What is under the pointer and can
    /// scroll does; else the column.
    pub fn wheel(&mut self, x: i32, y: i32, rows: i32) {
        let by = usize::try_from(rows.unsigned_abs()).unwrap_or(0);
        let moved = |top: usize, last: usize| {
            if rows < 0 {
                top.saturating_sub(by)
            } else {
                (top + by).min(last)
            }
        };
        if let Some(shown) = self.popup()
            && inside(shown.rect, x, y)
        {
            let shows = self.popup_rows();
            let count = self.stops.iter().find(|s| s.item == shown.item);
            if let Some(Control::Choice { names, .. }) = count.map(|s| &s.control) {
                let last = names.len().saturating_sub(shows);
                if let Some(popup) = &mut self.popup {
                    popup.top = moved(popup.top, last);
                }
            }
            return;
        }
        if let Some(Control::Grid {
            field,
            count,
            columns,
            rows: shows,
        }) = self.stop_at(x, y).map(|i| &self.stops[i].control)
            && let Some(grid) = self.grids.iter_mut().find(|g| g.field == *field)
        {
            let last = count.div_ceil(*columns).saturating_sub(*shows);
            if last > 0 {
                grid.top = moved(grid.top, last);
                return;
            }
        }
        self.popup = None;
        self.scroll_to(self.scroll.saturating_add(rows.saturating_mul(self.row)));
    }

    /// Text that a key or an input method has composed.
    pub fn text(&mut self, typed: &str) -> Act {
        let Some(at) = self.focus else {
            return Act::None;
        };
        match &self.stops[at].control {
            Control::Edit {
                field, typed: true, ..
            } => {
                let field = *field;
                let edit = self
                    .field_mut(field)
                    .map_or(Edit::None, |f| f.insert(typed));
                Act::Text(field, edit)
            }
            // A letter goes to the next name that starts with it.
            Control::Choice {
                field,
                names,
                selected,
            } => {
                let open = self.popup.as_ref().map(|p| p.at);
                let from = open.or(*selected).unwrap_or(0);
                let Some(next) = starting(names, from, typed) else {
                    return Act::None;
                };
                let field = *field;
                if open.is_some() {
                    self.open(field, next);
                    Act::None
                } else {
                    Act::Choose(field, next)
                }
            }
            _ => Act::None,
        }
    }

    /// A key for the control with the focus. Tab is [`Widgets::focus_next`].
    pub fn key(&mut self, key: Key, shift: bool, ctrl: bool) -> Act {
        let Some(at) = self.focus else {
            return Act::None;
        };
        let page = self.popup_rows();
        match &self.stops[at].control {
            Control::Edit {
                field, typed: true, ..
            } => {
                let field = *field;
                let edit = self
                    .field_mut(field)
                    .map_or(Edit::None, |f| f.key(key, shift, ctrl));
                Act::Text(field, edit)
            }
            Control::Edit { .. } => Act::None,
            Control::Choice {
                field,
                names,
                selected,
            } => {
                let (field, count) = (*field, names.len());
                let selected = *selected;
                let Some(popup) = &mut self.popup else {
                    if matches!(key, Key::Enter | Key::Space) {
                        self.open(field, selected.unwrap_or(0));
                        return Act::None;
                    }
                    // Closed, the arrows change the choice at once.
                    let next = match selected {
                        Some(at) => go(key, at, count, 1, page).filter(|&next| next != at),
                        None => go(key, 0, count, 1, page).map(|_| 0),
                    };
                    return next.map_or(Act::None, |next| Act::Choose(field, next));
                };
                if let Some(next) = go(key, popup.at, count, 1, page) {
                    popup.at = next;
                    popup.top = show(popup.top, next, page);
                    return Act::None;
                }
                let chosen = popup.at;
                match key {
                    Key::Enter | Key::Space => {
                        self.popup = None;
                        Act::Choose(field, chosen)
                    }
                    Key::Escape => {
                        self.popup = None;
                        Act::None
                    }
                    _ => Act::None,
                }
            }
            Control::Check { field, on } if key == Key::Space => Act::Check(*field, !on),
            Control::Button(cmd) if matches!(key, Key::Enter | Key::Space) => Act::Press(*cmd),
            Control::Steps { count, selected } => {
                let (count, from) = (*count, *selected);
                let Some(to) = go(key, from, count, 1, count).filter(|&to| to != from) else {
                    return Act::None;
                };
                if ctrl && matches!(key, Key::Up | Key::Down) {
                    self.select_step(at, to);
                    return Act::MoveStep { from, to };
                }
                self.select_step(at, to)
            }
            Control::Grid {
                field,
                count,
                columns,
                rows,
            } => {
                let (field, count, columns, rows) = (*field, *count, *columns, *rows);
                let Some(grid) = self.grids.iter_mut().find(|g| g.field == field) else {
                    return Act::None;
                };
                if let Some(next) = go(key, grid.at, count, columns, rows * columns) {
                    grid.at = next;
                    grid.top = show(grid.top, next / columns, rows);
                    return Act::None;
                }
                match key {
                    Key::Enter | Key::Space if count > 0 => Act::Pick(field, grid.at),
                    Key::Delete if field == Field::OwnGrid && count > 0 => Act::Forget(grid.at),
                    _ => Act::None,
                }
            }
            Control::Check { .. } | Control::Button(_) => Act::None,
        }
    }
}

#[cfg(test)]
mod tests;
