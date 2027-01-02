//! Where every control of the window goes. No window code: a system says how large its text is,
//! and places what it is told.

use super::form::{Cmd, Item, Style};

/// The side of a cell of an icon grid, in logical units.
pub const CELL: i32 = 42;
/// The most the side of the wheel's preview is.
pub const PREVIEW: i32 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Font {
    Body,
    Small,
    Heading,
}

pub trait Measure {
    /// Logical units in the window's pixels.
    fn px(&self, v: i32) -> i32;
    /// The size of `text` wrapped to `width`, or on one line when `width` is 0.
    fn text(&self, font: Font, text: &str, width: i32) -> (i32, i32);
    /// What a text control of `lines` takes of its box: the room left at each side, and its
    /// height. The default is for a field whose frame the panel draws.
    fn field(&self, lines: u32) -> (i32, i32) {
        (self.px(8), self.px(if lines > 1 { 64 } else { 20 }))
    }
}

/// Which column: the list on the left, the row of new items, or the panel on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Nav,
    Tray,
    Panel,
}

/// Where one item goes, before the column is scrolled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Which of the items.
    pub item: usize,
    /// The text beside a check box, or the size beside a title.
    pub beside: bool,
    pub rect: Rect,
    pub shown: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Column {
    pub places: Vec<Placed>,
    pub height: i32,
}

fn placed(item: usize, rect: Rect) -> Placed {
    Placed {
        item,
        beside: false,
        rect,
        shown: true,
    }
}

fn beside(item: usize, rect: Rect) -> Placed {
    Placed {
        beside: true,
        ..placed(item, rect)
    }
}

/// Places `items`, `width` wide with `visible` of them showing.
pub fn column(kind: Kind, items: &[Item], width: i32, visible: i32, m: &dyn Measure) -> Column {
    let px = |v| m.px(v);
    let (nav, tray) = (kind == Kind::Nav, kind == Kind::Tray);
    let pad = px(if nav { 8 } else { 10 });
    // The scroll bar's room is kept in the panel, so that nothing jumps when it appears.
    let inner = width - 2 * pad - if nav { 0 } else { px(14) };
    let mut places = Vec::new();
    // Where the status line of the current row is, and the width of its buttons.
    let (mut line, row_button) = (0, px(86));
    let (mut x, mut y, mut row) = (pad, pad, 0);
    if tray {
        (places, y) = tray_places(items, width, m);
    }
    let items = if tray { &[][..] } else { items };
    for (at, item) in items.iter().enumerate() {
        let hint_next = matches!(items.get(at + 1), Some(Item::Hint(_)));
        if let Item::Button {
            style: Style::Row(shown),
            cmd,
            ..
        } = item
        {
            // Update is left of Download, Cancel and Remove, which keep their place.
            let slot = if matches!(cmd, Cmd::AddonUpdate(_)) {
                2
            } else {
                1
            };
            let left = pad + inner - slot * row_button - (slot - 1) * px(6);
            places.push(Placed {
                shown: *shown,
                ..placed(at, rect(left, line, row_button, px(30)))
            });
            continue;
        }
        if let Item::Button { text, style, .. } = item {
            let (w, h) = match style {
                Style::Push => (
                    (m.text(Font::Body, text, 0).0 + px(24))
                        .max(px(64))
                        .min(inner),
                    px(30),
                ),
                Style::Nav(_) => (inner, px(32)),
                Style::Tile(_) => (px(70), px(52)),
                Style::Icon => (px(48), px(48)),
                // Placed above.
                Style::Row(_) => continue,
            };
            if x > pad && x + w > pad + inner {
                x = pad;
                y += std::mem::take(&mut row);
            }
            places.push(placed(at, rect(x, y, w, h)));
            if matches!(style, Style::Nav(_)) {
                y += h + px(2);
                row = 0;
            } else {
                x += w + px(6);
                // A row is as high as its highest button.
                row = row.max(h + px(6));
            }
            continue;
        }
        x = pad;
        y += std::mem::take(&mut row);
        match item {
            Item::Heading(value) => {
                let h = m.text(Font::Heading, value, inner).1;
                y += if y > pad { px(8) } else { 0 };
                places.push(placed(at, rect(pad, y, inner, h)));
                y += h + px(6);
            }
            // It only names the bar after it.
            Item::Label(_) if matches!(items.get(at + 1), Some(Item::Progress { .. })) => {
                places.push(placed(at, rect(pad, y, 0, 0)));
            }
            // The grid below is named by it for screen readers; the heading says it to the eye.
            Item::Label(value)
                if value == "Icons" && matches!(items.get(at + 1), Some(Item::Grid { .. })) =>
            {
                places.push(placed(at, rect(pad, y, 0, 0)));
            }
            Item::Label(value) => {
                let h = m.text(Font::Body, value, inner).1.max(px(20));
                if nav {
                    y += if y > pad { px(14) } else { 0 };
                    places.push(placed(at, rect(pad + px(12), y, inner - px(12), h)));
                } else {
                    places.push(placed(at, rect(pad, y, inner, h)));
                }
                y += h + px(2);
            }
            Item::Hint(value) | Item::Error(value) => {
                let h = m.text(Font::Body, value, inner).1;
                // What is said of a whole group stands apart from its last row.
                if at > 0 && matches!(items[at - 1], Item::Progress { .. }) {
                    y += px(10);
                }
                places.push(placed(at, rect(pad, y, inner, h)));
                // A row's state is close under its help.
                let close = matches!(items.get(at + 1), Some(Item::Status { .. }));
                y += h + px(if close { 3 } else { 8 });
            }
            Item::Edit { lines, .. } => {
                // The frame around it is drawn by the panel; the field sits inside.
                let h = px(if *lines > 1 { 76 } else { 32 });
                let (inset, line) = m.field(*lines);
                places.push(placed(
                    at,
                    rect(pad + inset, y + (h - line) / 2, inner - 2 * inset, line),
                ));
                y += h + if hint_next { px(4) } else { px(10) };
            }
            Item::Choice { .. } => {
                // The height is that of the open list.
                places.push(placed(at, rect(pad, y, inner, px(320))));
                y += px(42);
            }
            Item::Check { text, .. } => {
                // Only as wide as the box and its focus frame: the text is beside it.
                places.push(placed(at, rect(pad, y, px(24), px(24))));
                let h = m.text(Font::Body, text, inner - px(32)).1.max(px(22));
                // The text's first line is level with the middle of the box.
                places.push(beside(at, rect(pad + px(32), y + px(2), inner - px(32), h)));
                y += h.max(px(24)) + if hint_next { px(2) } else { px(10) };
            }
            Item::Steps { names, .. } => {
                let h = px(28) * i32::try_from(names.len()).unwrap_or(0) + px(4);
                places.push(placed(at, rect(pad, y, inner, h)));
                y += h + px(8);
            }
            Item::Grid { icons, .. } => {
                let cell = px(CELL);
                let columns = (inner / cell).max(1);
                let rows = (i32::try_from(icons.len()).unwrap_or(0) + columns - 1) / columns;
                // A long one scrolls by itself, and shows half a row more, so that this is
                // seen. The last one takes the height that is left.
                let half = cell / 2;
                let room = if at + 1 == items.len() {
                    (visible - y - pad).max(3 * cell + half)
                } else {
                    4 * cell + half
                };
                let all = cell * rows.max(1) + px(4);
                let h = if all <= room {
                    all
                } else {
                    (room - half) / cell * cell + half
                };
                places.push(placed(at, rect(pad, y, inner, h)));
                y += h + px(10);
            }
            Item::Button { .. } => {}
            Item::Preview => {
                let side = inner.min(px(PREVIEW));
                places.push(placed(at, rect(pad + (inner - side) / 2, y, side, side)));
                y += side + px(10);
            }
            Item::Title { name, size } => {
                y += px(6);
                line = y;
                let (w, h) = m.text(Font::Body, name, 0);
                let top = y + (px(30) - h) / 2;
                places.push(placed(at, rect(pad, top, w + px(2), h)));
                let w_size = m.text(Font::Body, size, 0).0 + px(2);
                places.push(beside(at, rect(pad + w + px(10), top, w_size, h)));
                y += px(32);
            }
            Item::Status { text, .. } => {
                let h = if text.is_empty() {
                    0
                } else {
                    m.text(Font::Body, text, inner).1
                };
                places.push(placed(at, rect(pad, y, inner, h)));
                y += if h == 0 { 0 } else { h + px(4) };
            }
            Item::Progress { shown, .. } => {
                places.push(Placed {
                    shown: *shown,
                    ..placed(at, rect(pad, y + px(2), inner, px(4)))
                });
                y += if *shown { px(10) } else { 0 };
            }
        }
    }
    Column {
        places,
        height: y + row + pad,
    }
}

/// The row of new items: as many to a line as fit, each line in the middle, and the bin alone at
/// the right end. Returns the places and where the last line ends. A hidden tile has no place.
fn tray_places(items: &[Item], width: i32, m: &dyn Measure) -> (Vec<Placed>, i32) {
    let px = |v| m.px(v);
    let (pad, gap, h, bin) = (px(8), px(6), px(52), px(84));
    let room = width - 2 * pad - bin - px(12);
    let mut lines: Vec<(i32, Vec<(usize, i32)>)> = vec![(0, Vec::new())];
    let mut places = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let Item::Button {
            text,
            style: Style::Tile(shown),
            cmd,
            ..
        } = item
        else {
            continue;
        };
        // "Add item" is under the bin.
        if *cmd == Cmd::AddItem {
            places.push(placed(at, rect(width - pad - bin, pad + h + gap, bin, h)));
            continue;
        }
        if *cmd == Cmd::Bin {
            places.push(Placed {
                shown: *shown,
                ..placed(at, rect(width - pad - bin, pad, bin, h))
            });
            continue;
        }
        if !shown {
            continue;
        }
        let w = (m.text(Font::Small, text, 0).0 + px(14)).max(px(58));
        let Some(line) = lines.last_mut() else {
            continue;
        };
        if !line.1.is_empty() && line.0 + gap + w > room {
            lines.push((w, vec![(at, w)]));
        } else {
            line.0 += w + if line.1.is_empty() { 0 } else { gap };
            line.1.push((at, w));
        }
    }
    let mut y = pad;
    for (length, line) in lines {
        let mut x = pad + ((room - length) / 2).max(0);
        for (at, w) in line {
            places.push(placed(at, rect(x, y, w, h)));
            x += w + gap;
        }
        y += h + gap;
    }
    let add = items.iter().any(|item| {
        matches!(
            item,
            Item::Button {
                cmd: Cmd::AddItem,
                ..
            }
        )
    });
    let under_bin = if add { pad + 2 * h + gap } else { 0 };
    (places, (y - gap).max(under_bin))
}

/// Where the parts of the window are. What is not on screen is all zeros.
#[derive(Debug, Default, PartialEq)]
pub struct Frame {
    pub title: Rect,
    pub undo: Rect,
    pub status: Rect,
    pub banner: Rect,
    pub reload: Rect,
    pub keep: Rect,
    pub discard: Rect,
    pub nav: Rect,
    pub panel: Rect,
    pub canvas: Rect,
    pub hint: Rect,
    pub tray: Rect,
}

/// The parts of a window of `size`. `wheels` is the page with the wheel; `tray_height` is what
/// the row of new items takes, at the width of `tray`.
pub fn frame(
    (width, height): (i32, i32),
    wheels: bool,
    banner: &str,
    asking: bool,
    tray_height: i32,
    m: &dyn Measure,
) -> Frame {
    let px = |v| m.px(v);
    let margin = px(12);
    let mut out = Frame {
        title: rect(px(20), px(12), px(420), px(26)),
        undo: rect(width - margin - px(72), px(8), px(72), px(30)),
        status: rect(width - margin - px(72 + 12 + 160), px(14), px(160), px(22)),
        ..Frame::default()
    };

    let mut y = px(46);
    if !banner.is_empty() {
        let room = width - 2 * margin - px(if asking { 300 } else { 100 });
        let (_, h) = m.text(Font::Body, banner, room);
        let h = h.min(px(64));
        out.banner = rect(margin, y + px(4), room, h);
        out.reload = rect(width - margin - px(88), y, px(88), px(28));
        out.keep = rect(width - margin - px(288), y, px(108), px(28));
        out.discard = rect(width - margin - px(172), y, px(172), px(28));
        y += h.max(px(28)) + px(8);
    }

    let body = height - y;
    let nav = px(if width >= px(960) { 190 } else { 170 });
    out.nav = rect(0, y, nav, body);

    if !wheels {
        let w = (width - nav - margin).min(px(560));
        out.panel = rect(nav + margin / 2, y, w, body);
        return out;
    }
    let side = (px(260) + (width - px(960)) / 6).clamp(px(240), px(320));
    out.panel = rect(width - side, y, side, body);

    let middle = width - nav - side;
    // The row is laid out first: the wheel takes what it leaves.
    let tray = tray_height.min(body / 2);
    let hint = px(22);
    let wheel = middle.min(body - tray - hint - px(6)).max(px(200));
    let left = nav + (middle - wheel) / 2;
    out.canvas = rect(left, y, wheel, wheel);
    out.hint = rect(nav, y + wheel + px(2), middle, hint);
    out.tray = rect(nav, y + wheel + hint + px(4), middle, tray);
    out
}

#[cfg(test)]
mod tests;
