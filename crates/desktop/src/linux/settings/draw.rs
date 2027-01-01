//! What the settings window looks like, drawn into memory: the colours and shapes of the Windows
//! window, in the dark one and a light one.

use std::sync::Arc;

use whirl_app::look::rgb;
use whirl_app::settings_ui::form::{Cmd, Item, Style, TILES};
use whirl_app::settings_ui::layout::{CELL, Column, Font, Frame, Measure, Rect};
use whirl_app::settings_ui::session::View;
use whirl_core::geometry::HUE;
use whirl_render::tiny_skia::{
    Color, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform,
};
use whirl_render::{Line, Renderer};

use super::field::TextField;
use super::widgets::Widgets;

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: u32,
    card: u32,
    pub text: u32,
    hint: u32,
    error: u32,
    soft: u32,
    hover: u32,
    current: u32,
    accent: u32,
    edge: u32,
    off: u32,
    field: u32,
    selection: u32,
    /// How much of a tile's own colour is kept, so that it can be seen on the background.
    tint: u32,
}

pub const DARK: Palette = Palette {
    background: 0x060607,
    card: 0x1d1d1f,
    text: 0xf4f4f5,
    hint: 0xa5a5ab,
    error: 0xf4655d,
    soft: 0x26262a,
    hover: 0x303035,
    current: 0x2c2c31,
    accent: 0xf0b429,
    edge: 0x3a3a41,
    off: 0x8b8b92,
    field: 0x1d1d1f,
    selection: 0x5c4a1c,
    tint: 100,
};

pub const LIGHT: Palette = Palette {
    background: 0xf4f4f5,
    card: 0xffffff,
    text: 0x18181b,
    hint: 0x55555c,
    error: 0xb3261e,
    soft: 0xe9e9ec,
    hover: 0xdedee2,
    current: 0xd8d8dd,
    accent: 0x8f6400,
    edge: 0xb9b9c0,
    off: 0x77777e,
    field: 0xffffff,
    selection: 0xf6dc9a,
    tint: 62,
};

/// The height of a font in logical units, and whether it is the heavier one.
fn font(font: Font) -> (f32, bool) {
    match font {
        Font::Body => (15.0, false),
        Font::Heading => (17.0, true),
        Font::Small => (13.0, true),
    }
}

/// Text in the pixels of a scale.
pub struct Type<'a> {
    pub renderer: &'a mut Renderer,
    pub scale: f32,
}

impl Type<'_> {
    pub fn line_height(&self, kind: Font) -> i32 {
        (font(kind).0 * 1.34 * self.scale).round() as i32
    }

    fn line(&mut self, kind: Font, text: &str) -> Arc<Line> {
        let (size, medium) = font(kind);
        self.renderer.text(text, size * self.scale, medium)
    }

    fn width(&mut self, kind: Font, text: &str) -> i32 {
        self.line(kind, text).width.ceil() as i32
    }

    fn wrapped(&mut self, kind: Font, text: &str, width: i32) -> Vec<Arc<Line>> {
        let size = font(kind).0 * self.scale;
        text.split('\n')
            .flat_map(|part| self.renderer.text_wrapped(part, size, width as f32))
            .collect()
    }

    pub fn measure(&mut self, kind: Font, text: &str, width: i32) -> (i32, i32) {
        let high = self.line_height(kind);
        if width <= 0 {
            return (self.width(kind, text), high);
        }
        let lines = i32::try_from(self.wrapped(kind, text, width).len()).unwrap_or(1);
        (width, lines * high)
    }

    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    /// `text`, shortened with dots when it is wider than `width`.
    fn shortened(&mut self, kind: Font, text: &str, width: i32) -> String {
        let text = text.split('\n').next().unwrap_or_default();
        if self.width(kind, text) <= width {
            return text.to_owned();
        }
        let mut cut = text.to_owned();
        while cut.pop().is_some() {
            let shown = format!("{cut}\u{2026}");
            if self.width(kind, &shown) <= width {
                return shown;
            }
        }
        String::new()
    }
}

/// Whether the text reads from right to left: its first letter says.
pub fn right_to_left(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(u32::from(c), 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff))
}

/// Where a place in the line that holds it is, from the line's left.
fn across(t: &mut Type<'_>, line: &str, at: usize) -> i32 {
    let before = t.width(Font::Body, &line[..at]);
    if right_to_left(line) {
        t.width(Font::Body, line) - before
    } else {
        before
    }
}

/// The lines of a field with where each starts, the one with the caret, and how far the text is
/// moved so that the caret is in the box.
fn shown<'f>(
    t: &mut Type<'_>,
    field: &'f TextField,
    room: Rect,
    focused: bool,
) -> (Vec<(usize, &'f str)>, usize, i32, usize) {
    let mut start = 0;
    let lines: Vec<(usize, &str)> = field
        .text
        .split('\n')
        .map(|line| {
            let at = start;
            start += line.len() + 1;
            (at, line)
        })
        .collect();
    if !focused {
        return (lines, 0, 0, 0);
    }
    let caret = lines.iter().rposition(|l| l.0 <= field.caret).unwrap_or(0);
    let x = across(t, lines[caret].1, field.caret - lines[caret].0);
    let rows = usize::try_from(room.h / t.line_height(Font::Body).max(1)).unwrap_or(1);
    let first = (caret + 1).saturating_sub(rows.max(1));
    (lines, caret, (x - room.w + t.px(2)).max(0), first)
}

/// The place in the text of a field at a point of its box.
pub fn caret_at(
    t: &mut Type<'_>,
    field: &TextField,
    room: Rect,
    focused: bool,
    at: (i32, i32),
) -> usize {
    let (lines, _, moved, first) = shown(t, field, room, focused);
    let row = usize::try_from((at.1 - room.y) / t.line_height(Font::Body).max(1)).unwrap_or(0);
    let (start, line) = lines[(first + row).min(lines.len() - 1)];
    let x = at.0 - room.x + moved;
    let places = line.char_indices().map(|(i, _)| i).chain([line.len()]);
    let near = places.min_by_key(|&i| (across(t, line, i) - x).abs());
    start + near.unwrap_or(0)
}

/// One column of the window as it is now.
pub struct Part<'a> {
    pub items: &'a [Item],
    pub column: &'a Column,
    pub widgets: &'a Widgets,
    pub area: Rect,
    /// The item with the keyboard, when it is in this column.
    pub focused: Option<usize>,
    pub hover: Option<usize>,
    /// The panel stands on a card.
    pub card: bool,
}

pub struct Scene<'a> {
    pub view: &'a View,
    pub frame: &'a Frame,
    pub parts: [Part<'a>; 3],
    /// The button of the top that has the keyboard: undo, reload, keep, discard.
    pub top: Option<usize>,
    pub wheel_focused: bool,
    /// Rings show once the keyboard is in use.
    pub rings: bool,
    pub caret: bool,
    /// The icon of the selected item.
    pub icon: Option<&'a str>,
    /// The edited wheel, as large as the canvas.
    pub wheel: Option<&'a Pixmap>,
    /// The wheel in the look that is chosen, for the General page.
    pub preview: Option<&'a Pixmap>,
    /// What is dragged, and where the pointer is.
    pub ghost: Option<(&'a str, (i32, i32))>,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Centre,
    Right,
}

pub struct Painter<'a> {
    pub pix: Pixmap,
    pub text: Type<'a>,
    pub pal: Palette,
}

fn paint_of(colour: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    let [_, r, g, b] = colour.to_be_bytes();
    paint.set_color(Color::from_rgba8(r, g, b, 255));
    paint.anti_alias = true;
    paint
}

fn rounded(r: Rect, radius: f32) -> Option<Path> {
    let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = radius * 0.448;
    let mut p = PathBuilder::new();
    p.move_to(x + radius, y);
    p.line_to(x + w - radius, y);
    p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + radius);
    p.line_to(x + w, y + h - radius);
    p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - radius, y + h);
    p.line_to(x + radius, y + h);
    p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - radius);
    p.line_to(x, y + radius);
    p.cubic_to(x, y + k, x + k, y, x + radius, y);
    p.close();
    p.finish()
}

impl Painter<'_> {
    fn px(&self, v: i32) -> i32 {
        self.text.px(v)
    }

    fn fill(&mut self, r: Rect, radius: i32, colour: u32) {
        if let Some(path) = rounded(r, self.px(radius) as f32) {
            self.pix.fill_path(
                &path,
                &paint_of(colour),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// An outline inside `r`, `width` pixels wide.
    fn edge(&mut self, r: Rect, radius: i32, colour: u32, width: i32) {
        let half = width as f32 / 2.0;
        let inner = Rect {
            x: r.x + width / 2,
            y: r.y + width / 2,
            w: r.w - width,
            h: r.h - width,
        };
        if let Some(path) = rounded(inner, self.px(radius) as f32 - half) {
            let stroke = Stroke {
                width: width as f32,
                ..Stroke::default()
            };
            self.pix.stroke_path(
                &path,
                &paint_of(colour),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    fn lines(&mut self, path: &[(i32, i32)], colour: u32, width: i32) {
        let mut p = PathBuilder::new();
        for (i, &(x, y)) in path.iter().enumerate() {
            if i == 0 {
                p.move_to(x as f32, y as f32);
            } else {
                p.line_to(x as f32, y as f32);
            }
        }
        if let Some(path) = p.finish() {
            let stroke = Stroke {
                width: width as f32,
                ..Stroke::default()
            };
            self.pix.stroke_path(
                &path,
                &paint_of(colour),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    /// One line whose top is `top`.
    fn glyphs(&mut self, kind: Font, line: &Line, x: i32, top: i32, colour: u32) {
        let baseline = top as f32 + (font(kind).0 * 1.02 * self.text.scale).round();
        if let Some(path) = &line.path {
            self.pix.fill_path(
                path,
                &paint_of(colour),
                FillRule::Winding,
                Transform::from_translate(x as f32, baseline),
                None,
            );
        }
    }

    /// One line in the middle of the height of `r`.
    fn label(&mut self, kind: Font, text: &str, r: Rect, colour: u32, align: Align) {
        let text = self.text.shortened(kind, text, r.w);
        let line = self.text.line(kind, &text);
        let spare = r.w - line.width.ceil() as i32;
        let x = r.x
            + match align {
                Align::Left => 0,
                Align::Centre => spare / 2,
                Align::Right => spare,
            };
        let top = r.y + (r.h - self.text.line_height(kind)) / 2;
        self.glyphs(kind, &line, x, top, colour);
    }

    /// Wrapped, from the top of `r`.
    fn paragraph(&mut self, kind: Font, text: &str, r: Rect, colour: u32, align: Align) {
        let high = self.text.line_height(kind);
        for (i, line) in (0..).zip(self.text.wrapped(kind, text, r.w)) {
            let spare = r.w - line.width.ceil() as i32;
            let x = r.x + if align == Align::Centre { spare / 2 } else { 0 };
            self.glyphs(kind, &line, x, r.y + i * high, colour);
        }
    }

    fn icon(&mut self, name: &str, (cx, cy): (i32, i32), side: i32, colour: u32) {
        let side = u32::try_from(side).unwrap_or(0);
        let glyph = self.text.renderer.glyph(name, side, rgb(colour), false);
        if let Some(pixels) = glyph.as_ref().and_then(|g| g.pixmap()) {
            let half = side as i32 / 2;
            self.pix.draw_pixmap(
                cx - half,
                cy - half,
                pixels.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }

    /// A picture of its own, `area` large, which clips what is drawn on it, put at its place.
    fn clipped(&mut self, area: Rect, behind: u32, draw: impl FnOnce(&mut Self)) {
        let (Ok(w), Ok(h)) = (u32::try_from(area.w), u32::try_from(area.h)) else {
            return;
        };
        let Some(mut own) = Pixmap::new(w, h) else {
            return;
        };
        let [_, r, g, b] = behind.to_be_bytes();
        own.fill(Color::from_rgba8(r, g, b, 255));
        std::mem::swap(&mut self.pix, &mut own);
        draw(self);
        std::mem::swap(&mut self.pix, &mut own);
        self.pix.draw_pixmap(
            area.x,
            area.y,
            own.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    fn thumb(&mut self, track: Rect, all: i32, visible: i32, at: i32) {
        if all <= visible || all <= 0 {
            return;
        }
        let h = (track.h * visible / all).max(self.px(24));
        let y = track.y + (track.h - h) * at / (all - visible);
        self.fill(track, 3, self.pal.edge);
        self.fill(Rect { y, h, ..track }, 3, self.pal.accent);
    }

    fn button(&mut self, r: Rect, text: &str, colour: u32, back: u32) {
        self.fill(r, 8, back);
        self.label(Font::Body, text, r, colour, Align::Centre);
    }

    pub fn scene(&mut self, s: &Scene<'_>) {
        let pal = self.pal;
        let [_, r, g, b] = pal.background.to_be_bytes();
        self.pix.fill(Color::from_rgba8(r, g, b, 255));
        let (view, frame) = (s.view, s.frame);
        self.label(
            Font::Heading,
            &view.title,
            frame.title,
            pal.text,
            Align::Left,
        );
        self.label(
            Font::Body,
            view.status,
            frame.status,
            pal.hint,
            Align::Right,
        );
        let top = [
            view.undo.map(|on| (frame.undo, "Undo", on)),
            view.reload.then_some((frame.reload, "Reload", true)),
            view.asking.then_some((frame.keep, "Keep editing", true)),
            view.asking
                .then_some((frame.discard, "Close without saving", true)),
        ];
        for (i, button) in top.into_iter().enumerate() {
            let Some((r, text, on)) = button else {
                continue;
            };
            self.button(r, text, if on { pal.text } else { pal.off }, pal.soft);
            if s.top == Some(i) && s.rings {
                self.edge(r, 8, pal.text, self.px(2));
            }
        }
        if !view.banner.is_empty() {
            let mut r = frame.banner;
            r.h += self.px(4);
            self.clipped(r, pal.background, |p| {
                let all = Rect { x: 0, y: 0, ..r };
                p.paragraph(Font::Body, &view.banner, all, pal.error, Align::Left);
            });
        }
        if view.wheels {
            self.wheel(s);
        }
        for (at, part) in s.parts.iter().enumerate() {
            if at != 1 || view.wheels {
                self.column(s, part);
            }
        }
        // The open list is over everything.
        for part in &s.parts {
            self.popup(part);
        }
        if let Some((text, (x, y))) = s.ghost {
            let (w, _) = self.text.measure(Font::Body, text, 0);
            let r = Rect {
                x: x + self.px(12),
                y: y + self.px(12),
                w: w + self.px(24),
                h: self.px(28),
            };
            self.fill(r, 8, pal.card);
            self.edge(r, 8, pal.edge, self.px(1));
            self.label(Font::Body, text, r, pal.text, Align::Centre);
        }
    }

    /// The wheel and the line under it.
    fn wheel(&mut self, s: &Scene<'_>) {
        let pal = self.pal;
        let canvas = s.frame.canvas;
        if let Some(wheel) = s.wheel {
            self.pix.draw_pixmap(
                canvas.x,
                canvas.y,
                wheel.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        if s.wheel_focused && s.rings {
            self.edge(canvas, 8, pal.text, self.px(2));
        }
        self.label(
            Font::Body,
            &s.view.hint,
            s.frame.hint,
            pal.hint,
            Align::Centre,
        );
    }

    fn column(&mut self, s: &Scene<'_>, part: &Part<'_>) {
        let pal = self.pal;
        let area = part.area;
        let behind = if part.card { pal.card } else { pal.background };
        let scroll = part.widgets.scroll();
        self.clipped(area, behind, |p| {
            for place in part.column.places.iter().filter(|p| p.shown) {
                let Some(item) = part.items.get(place.item) else {
                    continue;
                };
                let r = Rect {
                    y: place.rect.y - scroll,
                    ..place.rect
                };
                // What is far off the column is not drawn.
                if r.y > area.h || r.y + r.h < -p.px(40) {
                    continue;
                }
                p.item(s, part, place.item, place.beside, item, r);
            }
            let track = Rect {
                x: area.w - p.px(8),
                y: p.px(4),
                w: p.px(5),
                h: area.h - p.px(8),
            };
            p.thumb(track, part.column.height, area.h, scroll);
        });
    }

    fn item(
        &mut self,
        s: &Scene<'_>,
        part: &Part<'_>,
        at: usize,
        beside: bool,
        item: &Item,
        r: Rect,
    ) {
        let pal = self.pal;
        let focused = part.focused == Some(at);
        let hot = part.hover == Some(at);
        let ring = focused && s.rings;
        let two = self.px(2);
        match item {
            Item::Heading(text) => self.paragraph(Font::Heading, text, r, pal.text, Align::Left),
            Item::Label(text) if r.w > 0 => {
                let colour = if part.card { pal.text } else { pal.hint };
                self.paragraph(Font::Body, text, r, colour, Align::Left);
            }
            Item::Label(_) => {}
            // The picture of the wheel comes with the shared renderer of it.
            Item::Preview => {
                self.fill(r, 7, pal.soft);
                // Drawn into a picture of its own, which cuts a large wheel at the frame.
                let cut = Pixmap::new(r.w.max(0) as u32, r.h.max(0) as u32);
                if let (Some(picture), Some(mut cut)) = (s.preview, cut) {
                    let side = picture.width() as i32;
                    let paint = PixmapPaint::default();
                    let whole = Transform::identity();
                    let (x, y) = ((r.w - side) / 2, (r.h - side) / 2);
                    cut.draw_pixmap(x, y, picture.as_ref(), &paint, whole, None);
                    self.pix
                        .draw_pixmap(r.x, r.y, cut.as_ref(), &paint, whole, None);
                }
            }
            Item::Hint(text) => self.paragraph(Font::Body, text, r, pal.hint, Align::Left),
            Item::Error(text) => self.paragraph(Font::Body, text, r, pal.error, Align::Left),
            Item::Status { text, error } => {
                let colour = if *error { pal.error } else { pal.hint };
                self.paragraph(Font::Body, text, r, colour, Align::Left);
            }
            Item::Title { name, size } => {
                if beside {
                    self.label(Font::Body, size, r, pal.hint, Align::Left);
                } else {
                    self.label(Font::Body, name, r, pal.text, Align::Left);
                }
            }
            Item::Progress { permille, .. } => {
                self.fill(r, 2, pal.edge);
                let w = r.w * i32::from(*permille) / 1000;
                self.fill(Rect { w, ..r }, 2, pal.accent);
            }
            Item::Edit { value, lines, .. } => self.field(s, part, at, value, *lines, r),
            Item::Choice {
                names, selected, ..
            } => {
                let r = Rect {
                    h: self.px(32),
                    ..r
                };
                self.fill(r, 7, if hot { pal.hover } else { pal.soft });
                let text = selected
                    .and_then(|i| names.get(i))
                    .map_or("", String::as_str);
                let inner = Rect {
                    x: r.x + self.px(10),
                    w: r.w - self.px(34),
                    ..r
                };
                self.label(Font::Body, text, inner, pal.text, Align::Left);
                let (x, y) = (r.x + r.w - self.px(16), r.y + r.h / 2);
                let d = self.px(4);
                self.lines(
                    &[(x - d, y - two), (x, y + two), (x + d, y - two)],
                    pal.hint,
                    two,
                );
                if ring {
                    self.edge(r, 7, pal.text, two);
                }
            }
            Item::Check { text, on, .. } => {
                if beside {
                    self.paragraph(Font::Body, text, r, pal.text, Align::Left);
                    return;
                }
                let side = self.px(16);
                let square = Rect {
                    x: r.x + self.px(1),
                    y: r.y + (r.h - side) / 2,
                    w: side,
                    h: side,
                };
                if *on {
                    self.fill(square, 3, pal.accent);
                    let (x, y) = (square.x, square.y);
                    let at = |a: i32, b: i32| (x + side * a / 16, y + side * b / 16);
                    self.lines(&[at(3, 8), at(7, 12), at(13, 4)], pal.background, two);
                } else {
                    self.fill(square, 3, pal.field);
                    self.edge(square, 3, pal.hint, self.px(1).max(1));
                }
                if ring {
                    self.edge(r, 4, pal.text, two);
                }
            }
            Item::Button {
                cmd,
                text,
                enabled,
                checked,
                style,
            } => {
                let ink = if !enabled {
                    pal.off
                } else if matches!(cmd, Cmd::Delete | Cmd::DeleteWheel) {
                    pal.error
                } else {
                    pal.text
                };
                let back = if *checked {
                    pal.current
                } else if hot {
                    pal.hover
                } else {
                    pal.soft
                };
                match style {
                    Style::Nav(icon) => {
                        if *checked {
                            self.fill(r, 8, pal.current);
                            let bar = Rect {
                                x: r.x,
                                y: r.y + self.px(7),
                                w: self.px(3),
                                h: r.h - self.px(14),
                            };
                            self.fill(bar, 0, pal.accent);
                        } else if hot {
                            self.fill(r, 8, pal.soft);
                        }
                        let mut inner = Rect {
                            x: r.x + self.px(12),
                            w: r.w - self.px(24),
                            ..r
                        };
                        if !icon.is_empty() {
                            let side = self.px(16);
                            self.icon(icon, (inner.x + side / 2, r.y + r.h / 2), side, pal.hint);
                            inner.x += side + self.px(8);
                            inner.w -= side + self.px(8);
                        }
                        self.label(Font::Body, text, inner, ink, Align::Left);
                    }
                    Style::Tile(_) => {
                        // While something is dragged the bin says what a drop on it does.
                        let removing = *cmd == Cmd::Bin && s.ghost.is_some();
                        let (name, tint) = match cmd {
                            Cmd::Add(tile) => {
                                let at = TILES.iter().position(|(t, _)| t == tile).unwrap_or(0);
                                (tile.icon(), shade(HUE[at % HUE.len()], pal.tint))
                            }
                            Cmd::Bin => ("Trash2", if removing { pal.error } else { pal.hint }),
                            _ => ("lib:dial", pal.hint),
                        };
                        if *cmd != Cmd::Bin || hot {
                            let body = Rect {
                                y: r.y + two,
                                h: r.h - two,
                                ..r
                            };
                            self.fill(body, 8, back);
                        }
                        if removing {
                            self.edge(r, 8, pal.error, two);
                        }
                        let middle = (r.x + r.w / 2, r.y + self.px(18));
                        self.icon(name, middle, self.px(20), tint);
                        let words = Rect {
                            y: r.y + self.px(30),
                            h: r.h - self.px(30),
                            ..r
                        };
                        let text = if removing { "Remove" } else { text };
                        self.label(Font::Small, text, words, ink, Align::Centre);
                    }
                    Style::Icon => {
                        self.fill(r, 4, back);
                        self.edge(r, 4, pal.hint, self.px(1).max(1));
                        if let Some(name) = s.icon {
                            let middle = (r.x + r.w / 2, r.y + r.h / 2);
                            self.icon(name, middle, self.px(28), pal.text);
                        }
                    }
                    Style::Row(_) => {
                        let word = text.split(' ').next().unwrap_or_default();
                        self.button(r, word, ink, back);
                    }
                    Style::Push => self.button(r, text, ink, back),
                }
                if ring {
                    self.edge(r, 8, pal.text, two);
                }
            }
            Item::Steps { names, selected } => {
                let high = self.px(28);
                self.fill(r, 7, pal.field);
                self.edge(r, 7, if ring { pal.accent } else { pal.edge }, two);
                for (i, name) in (0..).zip(names) {
                    let row = Rect {
                        x: r.x + two,
                        y: r.y + two + i * high,
                        w: r.w - 2 * two,
                        h: high,
                    };
                    if *selected == usize::try_from(i).ok() {
                        self.fill(row, 5, pal.current);
                    }
                    let inner = Rect {
                        x: row.x + self.px(8),
                        w: row.w - self.px(16),
                        ..row
                    };
                    self.label(Font::Body, name, inner, pal.text, Align::Left);
                }
            }
            Item::Grid {
                icons, selected, ..
            } => {
                let cell = self.px(CELL);
                let columns = usize::try_from(r.w / cell.max(1)).unwrap_or(1).max(1);
                let (first, cursor) = part.widgets.place_in_grid(at).unwrap_or((0, 0));
                self.clipped(r, if part.card { pal.card } else { pal.background }, |p| {
                    let rows = usize::try_from(r.h / cell.max(1)).unwrap_or(0) + 1;
                    for (i, icon) in icons
                        .iter()
                        .enumerate()
                        .skip(first * columns)
                        .take(rows * columns)
                    {
                        let body = Rect {
                            x: i32::try_from(i % columns).unwrap_or(0) * cell + two,
                            y: i32::try_from(i / columns - first).unwrap_or(0) * cell + two,
                            w: cell - two,
                            h: cell - two,
                        };
                        if *selected == Some(i) {
                            p.fill(body, 8, pal.current);
                            p.edge(body, 8, pal.accent, two);
                        }
                        if ring && i == cursor {
                            p.edge(body, 8, pal.text, two);
                        }
                        let middle = (body.x + body.w / 2, body.y + body.h / 2);
                        p.icon(&icon.name, middle, p.px(22), pal.text);
                    }
                });
                let all = i32::try_from(icons.len().div_ceil(columns)).unwrap_or(0) * cell;
                let track = Rect {
                    x: r.x + r.w - self.px(5),
                    w: self.px(4),
                    ..r
                };
                let top = i32::try_from(first).unwrap_or(0) * cell;
                self.thumb(track, all, r.h / cell.max(1) * cell, top);
            }
        }
    }

    fn field(
        &mut self,
        s: &Scene<'_>,
        part: &Part<'_>,
        at: usize,
        value: &str,
        lines: u32,
        r: Rect,
    ) {
        let pal = self.pal;
        let focused = part.focused == Some(at);
        let frame = field_frame(r, lines, self.text.scale);
        self.fill(frame, 7, pal.field);
        if focused {
            self.edge(frame, 7, pal.accent, self.px(2));
        } else {
            self.edge(frame, 7, pal.edge, self.px(1).max(1));
        }
        let own;
        let field = match part.widgets.field(at) {
            Some(field) => field,
            None => {
                own = TextField::new(value, 0, lines);
                &own
            }
        };
        let (all, caret, moved, first) = shown(&mut self.text, field, r, focused);
        let high = self.text.line_height(Font::Body);
        self.clipped(r, pal.field, |p| {
            // A field of one line is in the middle of its box.
            let top = if lines > 1 { 0 } else { (r.h - high) / 2 };
            for (row, &(start, text)) in (0..).zip(all.iter().skip(first)) {
                let y = top + row * high;
                if focused {
                    let chosen = field.selection();
                    let from = chosen.start.saturating_sub(start).min(text.len());
                    let to = chosen.end.saturating_sub(start).min(text.len());
                    if from < to {
                        let a = across(&mut p.text, text, from) - moved;
                        let b = across(&mut p.text, text, to) - moved;
                        let mark = Rect {
                            x: a.min(b),
                            y,
                            w: (a - b).abs(),
                            h: high,
                        };
                        p.fill(mark, 0, pal.selection);
                    }
                }
                let line = p.text.line(Font::Body, text);
                p.glyphs(Font::Body, &line, -moved, y, pal.text);
                if focused && s.caret && row == i32::try_from(caret - first).unwrap_or(0) {
                    let x = across(&mut p.text, text, field.caret - start) - moved;
                    let w = p.px(1).max(1);
                    p.fill(Rect { x, y, w, h: high }, 0, pal.text);
                }
            }
        });
    }

    fn popup(&mut self, part: &Part<'_>) {
        let pal = self.pal;
        let Some(open) = part.widgets.popup() else {
            return;
        };
        let Some(Item::Choice {
            names, selected, ..
        }) = part.items.get(open.item)
        else {
            return;
        };
        let height = i32::try_from(self.pix.height()).unwrap_or(0);
        let r = popup_rect(open.rect, part.area, height);
        self.fill(r, 7, pal.field);
        self.edge(r, 7, pal.hint, self.px(1).max(1));
        let high = self.px(28);
        let rows = usize::try_from(r.h / high.max(1)).unwrap_or(0);
        for (i, name) in (0..).zip(names.iter().skip(open.first).take(rows)) {
            let at = open.first + usize::try_from(i).unwrap_or(0);
            let row = Rect {
                y: r.y + i * high,
                h: high,
                ..r
            };
            if at == open.at {
                self.fill(row, 5, pal.current);
            }
            let inner = Rect {
                x: row.x + self.px(10),
                w: row.w - self.px(20),
                ..row
            };
            let colour = if *selected == Some(at) {
                pal.accent
            } else {
                pal.text
            };
            self.label(Font::Body, name, inner, colour, Align::Left);
        }
    }
}

/// Where an open list is in the window: moved up when it would leave it at the bottom.
pub fn popup_rect(list: Rect, column: Rect, window: i32) -> Rect {
    let y = (column.y + list.y).min(window - list.h).max(0);
    Rect {
        x: column.x + list.x,
        y,
        ..list
    }
}

/// The soft frame around the box of a field.
pub fn field_frame(r: Rect, lines: u32, scale: f32) -> Rect {
    let px = |v: i32| (v as f32 * scale).round() as i32;
    let down = if lines > 1 { px(6) } else { (px(32) - r.h) / 2 };
    Rect {
        x: r.x - px(8),
        y: r.y - down,
        w: r.w + px(16),
        h: r.h + 2 * down,
    }
}

fn shade(colour: u32, percent: u32) -> u32 {
    let [_, r, g, b] = colour.to_be_bytes();
    let part = |c: u8| u32::from(c) * percent / 100;
    part(r) << 16 | part(g) << 8 | part(b)
}

/// The text's sizes, for the shared layout.
pub struct Ruler<'a> {
    pub text: std::cell::RefCell<Type<'a>>,
}

impl Measure for Ruler<'_> {
    fn px(&self, v: i32) -> i32 {
        self.text.borrow().px(v)
    }

    fn text(&self, font: Font, text: &str, width: i32) -> (i32, i32) {
        self.text.borrow_mut().measure(font, text, width)
    }
}
