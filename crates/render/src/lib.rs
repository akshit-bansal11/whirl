//! Draws Whirl's wheel into memory, for the apps of systems without Direct2D. No system is
//! called: fonts are files that are read, and the pixels are handed to the app.
//!
//! One frame is a list of items (fills, strokes, pixels). A [`Surface`] keeps the list of the
//! frame it shows, so the next one only draws the rectangle in which the two differ.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

mod editor;
mod icon;
mod itemize;
mod surface;
mod text;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tiny_skia::{Path, PathBuilder, Transform};
use whirl_app::look::{
    self, Drawn, Matrix, NOTE_BASELINE, NOTE_FONT, NOTE_LINE, NOTE_SIDE, PICTURE_GROW, Rgba, STILL,
    about_centre, chain,
};
use whirl_app::motion::{Lit, Pose};
use whirl_core::config::{IconWeight, Look, MAX_CHILDREN, SLOTS};
use whirl_core::geometry::{
    C, CHAR, HUB, R, SIZE, hub_low_text, hub_name_sized, page_mark_half, page_marks, pt, sector,
};
use whirl_core::picture_icon;
use whirl_core::view::WheelModel;
use whirl_core::wheel_state::{
    Event, State, hub_middle, hub_text, label_width, marks, note_of, shown, step,
};

pub use editor::EditorWheel;
pub use tiny_skia;
pub use whirl_app::frame::Frame;
pub use whirl_app::look::Colours;

use icon::Icons;
use surface::Item;
pub use surface::{Order, Rect, Surface};
pub use text::Line;
use text::{Fonts, Role};

/// Pieces of the hold ring and of the arcs of sectors.
const QUARTER: f64 = 90.0;
/// A place for every slot and every item of the open ring, as `shift` counts them.
const SHIFTS: usize = SLOTS + MAX_CHILDREN;

/// Fonts and what has been made of them and of icons. One is enough for an app: it can be made on
/// any thread, once, at start.
pub struct Renderer {
    fonts: Fonts,
    icons: Icons,
    /// Where the pictures of items are.
    pub pictures_dir: Option<PathBuf>,
    /// Where the person's own icons are.
    pub own_dir: Option<PathBuf>,
    /// The weight of the library icons, else the one the config says.
    pub weight: Option<IconWeight>,
    /// The look that is drawn: see [`Renderer::set_look`].
    look: Look,
    /// Where each sector's icon and label go: the search for it runs once per look.
    places: HashMap<(String, [u64; 3]), Arc<look::Place>>,
}

/// The names of the installed font families, in order: those the wheel can be drawn in.
pub fn font_families() -> Vec<String> {
    Fonts::system().families()
}

/// Adds the arc of radius `r` around the middle from angle `from` to angle `to` (0 is up,
/// clockwise), starting where the path already is.
fn arc(out: &mut PathBuilder, r: f64, from: f64, to: f64) {
    let pieces = ((to - from).abs() / QUARTER).ceil().max(1.0);
    let step = (to - from) / pieces;
    let k = 4.0 / 3.0 * (step.to_radians() / 4.0).tan() * r;
    let at = |deg: f64| {
        let (sin, cos) = (deg - 90.0).to_radians().sin_cos();
        (C + r * cos, C + r * sin, -sin, cos)
    };
    for i in 0..pieces as u32 {
        let a = from + step * f64::from(i);
        let ((x0, y0, tx0, ty0), (x1, y1, tx1, ty1)) = (at(a), at(a + step));
        out.cubic_to(
            (x0 + k * tx0) as f32,
            (y0 + k * ty0) as f32,
            (x1 - k * tx1) as f32,
            (y1 - k * ty1) as f32,
            x1 as f32,
            y1 as f32,
        );
    }
}

fn move_to(out: &mut PathBuilder, r: f64, deg: f64) {
    let (x, y) = pt(r, deg);
    out.move_to(x as f32, y as f32);
}

fn circle(r: f64) -> Option<Path> {
    PathBuilder::from_circle(C as f32, C as f32, r as f32)
}

/// A rectangle whose two ends are half circles. As wide as high, it is a circle.
fn pill(x: f32, y: f32, half_width: f32, r: f32) -> Option<Path> {
    // How far a cubic's handle reaches for a quarter circle.
    let k = r * 0.552_285;
    let (left, right) = (x - half_width + r, x + half_width - r);
    let mut out = PathBuilder::new();
    out.move_to(left, y - r);
    out.line_to(right, y - r);
    out.cubic_to(right + k, y - r, right + r, y - k, right + r, y);
    out.cubic_to(right + r, y + k, right + k, y + r, right, y + r);
    out.line_to(left, y + r);
    out.cubic_to(left - k, y + r, left - r, y + k, left - r, y);
    out.cubic_to(left - r, y - k, left - k, y - r, left, y - r);
    out.close();
    out.finish()
}

fn transform([a, b, c, d, e, f]: Matrix) -> Transform {
    Transform::from_row(a, b, c, d, e, f)
}

/// The list of one frame as it is made.
struct Scene<'a> {
    renderer: &'a mut Renderer,
    items: Vec<Item>,
    /// Wheel units to pixels, with the opening growth.
    base: Matrix,
    /// Pixels of the surface in one wheel unit.
    scale: f32,
    /// A contrast theme: every icon takes the colour it is given.
    system: bool,
    /// How far each item is from its place: the slots, then the places of the open ring.
    shift: [(f32, f32); SHIFTS],
    /// Which of a sector is drawn: `ALL`, `BODY` or `CONTENT`.
    part: u8,
}

/// What an icon or a line of words is drawn with.
#[derive(Clone, Copy)]
struct Ink {
    colour: Rgba,
    opacity: f32,
    local: Matrix,
}

fn ink(colour: Rgba, opacity: f32, local: Matrix) -> Ink {
    Ink {
        colour,
        opacity,
        local,
    }
}

const ALL: u8 = 0;
const BODY: u8 = 1;
const CONTENT: u8 = 2;

impl Scene<'_> {
    /// Pixels of one wheel unit of line width under `local`.
    fn width(&self, local: Matrix) -> f32 {
        let [a, b, c, d, _, _] = chain(local, self.base);
        (a * d - b * c).abs().sqrt()
    }

    fn fill(&mut self, path: Option<Path>, colour: Rgba, opacity: f32, local: Matrix) {
        let to = transform(chain(local, self.base));
        if let Some(path) = path.and_then(|p| p.transform(to)) {
            self.items.push(Item::Fill {
                path,
                colour: fade(colour, opacity),
                text: false,
            });
        }
    }

    /// `fill` for a line of words.
    fn words(&mut self, path: Option<Path>, colour: Rgba, opacity: f32, local: Matrix) {
        self.fill(path, colour, opacity, local);
        if let Some(Item::Fill { text, .. }) = self.items.last_mut() {
            *text = true;
        }
    }

    fn stroke(
        &mut self,
        path: Option<Path>,
        width: f32,
        colour: Rgba,
        opacity: f32,
        local: Matrix,
    ) {
        let to = transform(chain(local, self.base));
        let width = width * self.width(local);
        if let Some(path) = path.and_then(|p| p.transform(to)) {
            self.items.push(Item::Stroke {
                path,
                width,
                colour: fade(colour, opacity),
            });
        }
    }

    fn disc(&mut self, r: f64, colour: Rgba, local: Matrix) {
        self.fill(circle(r), colour, 1.0, local);
    }

    fn ring(&mut self, r: f64, width: f32, colour: Rgba, opacity: f32, local: Matrix) {
        self.stroke(circle(r), width, colour, opacity, local);
    }

    /// The hold and progress ring, filled clockwise from the top.
    fn hold(&mut self, fraction: f32, colour: Rgba) {
        if fraction >= 0.999 {
            self.ring(look::ARC, 5.0, colour, 1.0, STILL);
        } else if fraction > 0.0 {
            let mut path = PathBuilder::new();
            move_to(&mut path, look::ARC, 0.0);
            arc(&mut path, look::ARC, 0.0, f64::from(fraction) * 360.0);
            self.stroke(path.finish(), 5.0, colour, 1.0, STILL);
        }
    }

    /// A line of the wheel font with its baseline at `y`, centred on `x`.
    fn text(&mut self, text: &str, (x, y): (f32, f32), font: f32, medium: bool, ink: Ink) {
        if text.is_empty() {
            return;
        }
        let plain = look::plain(text);
        let line = self.renderer.fonts.line(&plain, Role::Wheel, font, medium);
        // The places were chosen for a font of one width. A wider text is made smaller.
        let room = label_width(&plain) as f32 * CHAR as f32 * font;
        // A font the user chose is drawn as wide as it is: the places were made for it.
        let k = if line.width > room + 1.0 && !self.renderer.fonts.chosen() {
            room / line.width
        } else {
            1.0
        };
        let at = [k, 0.0, 0.0, k, x - line.width * k / 2.0, y];
        let path = line.path.clone().and_then(|p| p.transform(transform(at)));
        self.words(path, ink.colour, ink.opacity, ink.local);
    }

    /// The icon `name`, `side` wide, centred on `(x, y)`.
    fn icon(&mut self, name: &str, (x, y): (f32, f32), side: f32, faded: f32, ink: Ink) {
        let Ink {
            colour,
            opacity,
            local,
        } = ink;
        // A picture comes with the icon that stands in for it: "auto:0123456789abcdef|Globe".
        let (name, stand_in) = name.split_once('|').unwrap_or((name, "lib:app-window"));
        let name = match picture_icon::id(name) {
            Some(id) => {
                // A picture keeps its own colours, so it is faded instead.
                if self.picture(id, (x, y), side, faded, local) {
                    return;
                }
                stand_in
            }
            None => name,
        };
        let full = chain(local, self.base);
        let [a, b, c, d, e, f] = full;
        // Upright and at rest the bitmap is made for its very place, so that it stays sharp.
        let flat = b == 0.0 && c == 0.0 && a == d;
        let k = if flat { a } else { self.width(local) };
        let pixels = side * k;
        let (left, top) = (x - side / 2.0, y - side / 2.0);
        let (px, py) = (a * left + c * top + e, b * left + d * top + f);
        let quarter = |v: f32| (v * 4.0).round() / 4.0;
        let (px, py) = if flat {
            (quarter(px), quarter(py))
        } else {
            (px, py)
        };
        let phase = if flat {
            (px - px.floor(), py - py.floor())
        } else {
            (0.0, 0.0)
        };
        let Some(glyph) = self.renderer.icons.glyph(
            name,
            pixels,
            phase,
            self.renderer.own_dir.as_deref(),
            self.system,
            self.renderer.weight.unwrap_or_else(look::weight),
        ) else {
            return;
        };
        // The bitmap has a margin of one pixel.
        let at = if flat {
            [1.0, 0.0, 0.0, 1.0, px.floor() - 1.0, py.floor() - 1.0]
        } else {
            let unit = 1.0 / k;
            chain([unit, 0.0, 0.0, unit, left - unit, top - unit], full)
        };
        self.items.push(Item::Image {
            pixels: glyph.pixels,
            tint: (!glyph.own).then_some(colour),
            opacity,
            at: transform(at),
        });
    }

    /// Draws the picture `id` as it is, centred on `(x, y)`. False when it cannot be read.
    fn picture(
        &mut self,
        id: &str,
        (x, y): (f32, f32),
        side: f32,
        opacity: f32,
        local: Matrix,
    ) -> bool {
        let k = self.scale;
        let pixels = (side * PICTURE_GROW * k).round().max(1.0);
        let dir = self.renderer.pictures_dir.as_deref();
        let Some(bitmap) = self.renderer.icons.picture(dir, id, pixels as u32) else {
            return false;
        };
        // On whole pixels, so that it stays sharp.
        let snap = |v: f32| (v * k - pixels / 2.0).round() / k;
        let unit = 1.0 / k;
        let at = chain(
            [unit, 0.0, 0.0, unit, snap(x), snap(y)],
            chain(local, self.base),
        );
        self.items.push(Item::Image {
            pixels: bitmap,
            tint: None,
            opacity,
            at: transform(at),
        });
        true
    }

    fn sector(
        &mut self,
        drawn: &Drawn<'_>,
        colours: &Colours,
        opacity: f32,
        lit: f32,
        (local, upright): (Matrix, Matrix),
    ) {
        let shape = sector(drawn.r.0, drawn.r.1, drawn.a.0, drawn.a.1, drawn.gap);
        let body = {
            let mut path = PathBuilder::new();
            move_to(&mut path, shape.outer.r, shape.outer.from);
            arc(&mut path, shape.outer.r, shape.outer.from, shape.outer.to);
            let (x, y) = shape.inner.start;
            path.line_to(x as f32, y as f32);
            arc(&mut path, shape.inner.r, shape.inner.from, shape.inner.to);
            path.close();
            path.finish()
        };
        let Some(item) = drawn.item else {
            if self.part != CONTENT {
                self.fill(body.clone(), colours.disc, opacity, local);
                self.stroke(body, 1.0, look::empty_edge(colours), opacity, local);
            }
            return;
        };
        let style = look::style(drawn, item, colours, lit);
        if self.part != CONTENT {
            self.fill(body.clone(), style.fill, opacity, local);
            if let Some(outline) = style.outline {
                self.stroke(body, 1.0, outline, opacity, local);
            }
            let mut rim = PathBuilder::new();
            move_to(&mut rim, shape.rim.r, shape.rim.from);
            arc(&mut rim, shape.rim.r, shape.rim.from, shape.rim.to);
            self.stroke(rim.finish(), style.width, style.edge, opacity, local);
        }
        if self.part == BODY {
            return;
        }
        // An empty place of the settings' picture: a plus, and no words.
        if item.icon == "+" {
            let (x, y) = pt((drawn.r.0 + drawn.r.1) / 2.0, (drawn.a.0 + drawn.a.1) / 2.0);
            let at = (x as f32, y as f32);
            self.text("+", at, 22.0, false, ink(style.ink, opacity, local));
            return;
        }
        let faded = if item.off.is_some() {
            opacity * 0.5
        } else {
            opacity
        };
        let turned = [drawn.a.0, drawn.a.1, drawn.r.1].map(f64::to_bits);
        let key = (item.label.clone(), turned);
        let place = match self.renderer.places.get(&key) {
            Some(place) => place.clone(),
            None => {
                let sizes = self.renderer.look.sizes();
                let fonts = &mut self.renderer.fonts;
                let place = Arc::new(look::place_sized(drawn, item, sizes, &mut |text, font| {
                    fonts.width(text, font, false)
                }));
                self.renderer.places.insert(key, place.clone());
                place
            }
        };
        let with = ink(style.ink, opacity, upright);
        self.icon(&item.icon, (place.x, place.icon_y), place.icon, faded, with);
        let words = ink(style.name, opacity, upright);
        let at = (place.text_x, place.text_y);
        self.text(&place.label, at, place.font, false, words);
        let below = (place.text_x, place.text_y + place.line);
        self.text(&place.more, below, place.font, false, words);
    }

    /// The pages and rings, from the oldest to the newest.
    fn menu(&mut self, state: &State, pose: &Pose, colours: &Colours) {
        for old in pose.old.iter().flatten() {
            let Some(set) = state.model.as_ref().and_then(|m| m.sets.get(old.set)) else {
                continue;
            };
            let items: Vec<_> = set.slots.iter().map(Option::as_ref).collect();
            let local = about_centre(1.0, old.angle);
            for drawn in look::slot_sectors(&items, old.ring, None) {
                let lit = if drawn.selected { 1.0 } else { 0.0 };
                self.sector(&drawn, colours, old.opacity, lit, (local, local));
            }
            if let Some(ring) = old.ring {
                for drawn in look::ring_sectors(&items, ring, None, None) {
                    self.sector(&drawn, colours, old.opacity, 0.0, (local, local));
                }
            }
        }
        let (angle, opacity) = pose.page;
        let local = about_centre(1.0, angle);
        let (slots, kids) = look::sectors(state);
        // While items slide, every body is drawn before any content, so that none hides
        // another's.
        let sliding = self.shift.iter().any(|&s| s != (0.0, 0.0));
        let parts: &[u8] = if sliding { &[BODY, CONTENT] } else { &[ALL] };
        for &part in parts {
            self.part = part;
            for (i, drawn) in slots.iter().enumerate() {
                // The slot of an open ring stays lit whatever the highlight does.
                let lit = if state.ring == Some(i) {
                    1.0
                } else {
                    look::lit(drawn, Lit::Slot(i), pose)
                };
                let (dx, dy) = self.shift.get(i).copied().unwrap_or_default();
                let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], local);
                self.sector(drawn, colours, opacity, lit, (local, upright));
            }
        }
        self.part = ALL;
        if colours.contrast.is_none() {
            for i in 1..=8 {
                let r = HUB + ((R - HUB) * f64::from(i)) / 9.0;
                self.ring(r, 1.0, colours.groove, opacity, local);
            }
        }
        let items: Vec<_> = shown(state)
            .iter()
            .map(|s| s.as_ref().map(|s| s.item))
            .collect();
        if let Some((slot, out)) = pose.closing {
            let going = look::ring_sectors(&items, slot, None, None);
            let from = look::slot_angle(slot, items.len());
            self.fan(&going, from, (out, out), None, colours);
        }
        if let Some(ring) = state.ring {
            // The options of a child come out of it, a ring out of its slot.
            let from = match (state.sub, kids.first()) {
                (Some(_), Some(anchor)) => (anchor.a.0 + anchor.a.1) / 2.0,
                _ => look::slot_angle(ring, items.len()),
            };
            let seen = opacity * (0.35 + 0.65 * pose.ring);
            for &part in parts {
                self.part = part;
                self.fan(&kids, from, (pose.ring, seen), Some(pose), colours);
            }
            self.part = ALL;
        }
    }

    /// A ring that is `out` of the way out of its slot.
    fn fan(
        &mut self,
        kids: &[Drawn<'_>],
        from: f64,
        (out, opacity): (f32, f32),
        pose: Option<&Pose>,
        colours: &Colours,
    ) {
        for (i, drawn) in kids.iter().enumerate() {
            let (local, upright) = look::fan_turn(drawn, from, out);
            // A ring on its way back has nothing that slides.
            let (dx, dy) = pose
                .and_then(|_| self.shift.get(SLOTS + i).copied())
                .unwrap_or_default();
            let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], upright);
            // The child whose options are showing stays lit, as the slot of a ring does.
            let lit = pose.map_or(0.0, |pose| {
                if drawn.anchor {
                    1.0
                } else {
                    look::lit(drawn, Lit::Child(i), pose)
                }
            });
            self.sector(drawn, colours, opacity, lit, (local, upright));
        }
    }

    fn paint(&mut self, state: &State, frame: Frame, colours: &Colours) {
        let Some(model) = state.model.as_ref() else {
            return;
        };
        // Barely there, but a system may give the mouse only to pixels that are not clear.
        let reach = look::reach(state.ring.is_some() || frame.pose.closing.is_some());
        let barely = Rgba {
            a: 1.0 / 255.0,
            ..Rgba::default()
        };
        self.disc(reach, barely, STILL);
        self.disc(R, colours.disc, STILL);
        let note = note_of(state);
        if !model.waiting && note.is_none() {
            self.menu(state, &frame.pose, colours);
        }
        match colours.contrast {
            Some((highlight, _)) if frame.focused => self.ring(R, 3.0, highlight, 1.0, STILL),
            _ => self.ring(R, 1.0, colours.rim, 1.0, STILL),
        }
        if let Some(note) = note {
            let boxed = self.renderer.note_box(&note.text);
            for (line, baseline) in &boxed.lines {
                let at = [1.0, 0.0, 0.0, 1.0, C as f32 - line.width / 2.0, *baseline];
                let path = line.path.clone().and_then(|p| p.transform(transform(at)));
                self.words(path, colours.text, 1.0, STILL);
            }
            return;
        }
        self.disc(HUB, colours.hub, STILL);
        self.ring(HUB, 1.0, colours.rim, 1.0, STILL);
        if state.holding.is_some() {
            self.hold(frame.hold, colours.text);
        }
        if let Some(progress) = state.progress {
            self.hold(progress, colours.text);
        }
        let [top, _, low] = hub_text(state);
        let middle = hub_middle(state);
        let text_size = self.renderer.look.sizes().text;
        let fonts = &mut self.renderer.fonts;
        let mut width = |text: &str, font: f64, medium: bool| fonts.width(text, font, medium);
        let name = hub_name_sized(&middle, text_size, &mut |text, font| {
            width(text, font, true)
        });
        let low = hub_low_text(&low, name.low_y, &mut |text, font| width(text, font, false));
        let c = C as f32;
        self.text(
            &top,
            (c, c - 16.0),
            13.0,
            false,
            ink(colours.sub, 1.0, STILL),
        );
        for (line, y) in [(&name.text, name.text_y), (&name.more, name.more_y)] {
            let with = ink(colours.text, 1.0, STILL);
            self.text(line, (c, y as f32), name.font as f32, true, with);
        }
        let low_y = name.low_y as f32;
        self.text(&low, (c, low_y), 13.0, false, ink(colours.sub, 1.0, STILL));
        for (i, (x, y)) in page_marks(marks(state)).enumerate() {
            let (x, y) = (x as f32, y as f32);
            let colour = if i == state.set {
                colours.text
            } else {
                colours.dim
            };
            let (w, h) = page_mark_half(i == state.set);
            let (w, h) = (w as f32, h as f32);
            self.fill(pill(x, y, w, h), colour, 1.0, STILL);
            if state.mark == Some(i) {
                let ring = pill(x, y, w + 3.5, h + 3.5);
                self.stroke(ring, 1.0, colour, 1.0, STILL);
            }
        }
    }
}

fn fade(colour: Rgba, opacity: f32) -> Rgba {
    Rgba {
        a: colour.a * opacity,
        ..colour
    }
}

/// The note's lines with their baselines, in wheel units.
struct NoteBox {
    lines: Vec<(std::sync::Arc<text::Line>, f32)>,
}

impl Renderer {
    /// Reads the names of the system's fonts. With no font at all the wheel is drawn without
    /// text.
    pub fn new() -> Self {
        Self::with(Fonts::system())
    }

    /// A renderer that knows no font.
    pub fn without_fonts() -> Self {
        Self::with(Fonts::none())
    }

    /// A renderer that draws the wheel's words and its notes with these two font files, and
    /// reads none of the system's.
    pub fn with_font_data(wheel: Vec<u8>, ui: Vec<u8>) -> Self {
        Self::with(Fonts::bytes(wheel, ui))
    }

    fn with(fonts: Fonts) -> Self {
        Self {
            fonts,
            icons: Icons::default(),
            pictures_dir: None,
            own_dir: None,
            weight: None,
            look: Look::default(),
            places: HashMap::new(),
        }
    }

    /// Draws in `look` from now on. A font that is not installed draws as Whirl's own. The wheel
    /// size is the app's to apply, to its window.
    pub fn set_look(&mut self, look: &Look) {
        if *look == self.look {
            return;
        }
        self.look = look.clone();
        self.weight = Some(look.icon_weight);
        self.fonts.choose(&look.font);
        self.places.clear();
    }

    /// The picture of the "Look" group: the first set of `model` in `look`, as large in a square
    /// of `side` pixels as the wheel size makes it (100 % fills it).
    pub fn look_preview(
        &mut self,
        model: WheelModel,
        look: &Look,
        side: u32,
        colours: &Colours,
    ) -> Option<Surface> {
        self.set_look(look);
        let size = side * u32::from(look.wheel_size) / 100;
        self.preview(model, 0, None, size, colours)
    }

    /// Draws the wheel of `state` over the whole of `surface`, and returns the rectangle whose
    /// pixels are not what they were. `None`: nothing changed.
    pub fn draw(
        &mut self,
        surface: &mut Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
    ) -> Option<Rect> {
        self.draw_shifted(surface, state, frame, colours, [(0.0, 0.0); SHIFTS])
    }

    /// `draw` with items away from their places, for the settings, where they slide.
    pub fn draw_shifted(
        &mut self,
        surface: &mut Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
        shift: [(f32, f32); SHIFTS],
    ) -> Option<Rect> {
        let k = surface.size() as f32 / SIZE as f32;
        let grow = 0.96 + 0.04 * frame.enter;
        let mut scene = Scene {
            renderer: self,
            items: Vec::new(),
            base: chain(about_centre(grow, 0.0), [k, 0.0, 0.0, k, 0.0, 0.0]),
            scale: k,
            system: colours.contrast.is_some(),
            shift,
            part: ALL,
        };
        scene.paint(state, frame, colours);
        surface.show(scene.items)
    }

    /// A new picture of one set of `model`, `size` pixels square, for a preview elsewhere.
    /// `None` when `size` is 0 or too large.
    pub fn preview(
        &mut self,
        model: WheelModel,
        set: usize,
        on: Option<usize>,
        size: u32,
        colours: &Colours,
    ) -> Option<Surface> {
        let mut state = step(State::default(), Event::Model(model)).0;
        let last = state.model.as_ref().map_or(0, |m| m.sets.len());
        state.set = set.min(last.saturating_sub(1));
        state.on = on;
        let mut surface = Surface::new(size)?;
        self.draw(&mut surface, &state, Frame::default(), colours);
        Some(surface)
    }

    /// One icon alone on a transparent square of `size` pixels, for a list elsewhere.
    pub fn glyph(
        &mut self,
        name: &str,
        size: u32,
        colour: Rgba,
        contrast: bool,
    ) -> Option<Surface> {
        let mut surface = Surface::new(size)?;
        let mut scene = Scene {
            renderer: self,
            items: Vec::new(),
            base: STILL,
            scale: 1.0,
            system: contrast,
            shift: [(0.0, 0.0); SHIFTS],
            part: ALL,
        };
        let middle = size as f32 / 2.0;
        let with = ink(colour, 1.0, STILL);
        scene.icon(name, (middle, middle), size as f32, 1.0, with);
        surface.show(scene.items);
        Some(surface)
    }

    fn note_box(&mut self, text: &str) -> NoteBox {
        let lines = self
            .fonts
            .wrap(&look::plain(text), Role::Ui, NOTE_FONT, NOTE_SIDE);
        let height = lines.len() as f32 * NOTE_LINE;
        let top = C as f32 - height.min(NOTE_SIDE) / 2.0;
        NoteBox {
            lines: lines
                .into_iter()
                .zip(0u16..)
                .map(|(line, i)| (line, top + f32::from(i) * NOTE_LINE + NOTE_BASELINE))
                .collect(),
        }
    }

    /// `text` on one line, `size` pixels high, for a window drawn elsewhere.
    pub fn text(&mut self, text: &str, size: f32, medium: bool) -> std::sync::Arc<Line> {
        self.fonts.line(text, Role::Ui, size, medium)
    }

    /// `text`, without line breaks of its own, in lines at most `width` wide.
    pub fn text_wrapped(&mut self, text: &str, size: f32, width: f32) -> Vec<std::sync::Arc<Line>> {
        self.fonts.wrap(text, Role::Ui, size, width)
    }

    /// Frees what only an open wheel needs. The pixels of a surface are freed by dropping it or
    /// by [`Surface::trim`].
    pub fn trim(&mut self) {
        self.fonts.trim();
        self.places = HashMap::new();
        self.icons.trim();
    }

    /// Roughly the bytes `trim` would free.
    pub fn held_bytes(&self) -> usize {
        self.fonts.held_bytes() + self.icons.held_bytes()
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod icon_sheet {
    use super::*;
    use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

    /// Every shipped icon with its name, in each weight, at 24 and 12 pixels on the dark ground, for a
    /// person to look at.
    #[test]
    fn a_sheet_of_every_icon() {
        sheet(IconWeight::Normal, "icon-sheet.png");
        sheet(IconWeight::Thin, "icon-sheet-thin.png");
        sheet(IconWeight::Bold, "icon-sheet-bold.png");
    }

    fn sheet(weight: IconWeight, file: &str) {
        const COLUMNS: usize = 14;
        const CELL: (f32, f32) = (150.0, 62.0);
        let names = whirl_core::library_names::LIBRARY;
        let rows = names.len().div_ceil(COLUMNS);
        let side = (COLUMNS as f32 * CELL.0).max(rows as f32 * CELL.1) as u32;
        let colours = Colours::slate();
        let mut renderer = Renderer::new();
        renderer.weight = Some(weight);
        let mut surface = Surface::new(side).expect("surface");
        let mut scene = Scene {
            renderer: &mut renderer,
            items: Vec::new(),
            base: STILL,
            scale: 1.0,
            system: false,
            shift: [(0.0, 0.0); SHIFTS],
            part: ALL,
        };
        let with = ink(colours.text, 1.0, STILL);
        for (at, (name, _)) in names.iter().enumerate() {
            let x = (at % COLUMNS) as f32 * CELL.0 + CELL.0 / 2.0;
            let y = (at / COLUMNS) as f32 * CELL.1;
            let stored = format!("lib:{name}");
            scene.icon(&stored, (x - 14.0, y + 20.0), 24.0, 1.0, with);
            scene.icon(&stored, (x + 18.0, y + 20.0), 12.0, 1.0, with);
            scene.text(name, (x, y + 50.0), 11.0, false, with);
        }
        surface.show(scene.items);
        let mut under = Pixmap::new(side, side).expect("picture");
        let disc = colours.disc;
        under.fill(Color::from_rgba(disc.r, disc.g, disc.b, 1.0).expect("colour"));
        let over = surface.pixmap().expect("pixels").as_ref();
        let how = PixmapPaint::default();
        under.draw_pixmap(0, 0, over, &how, Transform::identity(), None);
        let out =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures-portable");
        std::fs::create_dir_all(&out).expect("folder");
        under.save_png(out.join(file)).expect("png");
    }
}
