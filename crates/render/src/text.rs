//! Text as outlines: `fontdb` finds the font, `harfrust` shapes, `skrifa` gives the outlines.
//! Font files are mapped only while a new label is made; what is kept is its path.

use std::collections::HashMap;
use std::sync::Arc;

use fontdb::{Database, Family, ID, Query, Weight};
use harfrust::{
    Direction, ShapeOptions, ShaperData, ShaperInstance, Tag, UnicodeBuffer, Variation,
};
use skrifa::MetadataProvider;
use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use tiny_skia::{Path, PathBuilder};
use unicode_bidi::{BidiInfo, Level};

use crate::itemize::{FALLBACKS, Faces, itemize, visual};

/// What the text is for. They differ only on Windows, as in the Windows app.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Role {
    /// Labels and the hub.
    Wheel,
    /// Notes.
    Ui,
}

#[cfg(windows)]
fn families(role: Role) -> &'static [&'static str] {
    match role {
        Role::Wheel => &["Cascadia Mono", "Consolas"],
        Role::Ui => &["Segoe UI Variable Text", "Segoe UI"],
    }
}

/// The system font.
#[cfg(target_os = "macos")]
fn families(_: Role) -> &'static [&'static str] {
    &[
        ".SF NS",
        "System Font",
        "SF Pro Text",
        "Helvetica Neue",
        "Helvetica",
    ]
}

/// Tried after the desktop's sans-serif, which `fontconfig` names.
#[cfg(not(any(windows, target_os = "macos")))]
fn families(_: Role) -> &'static [&'static str] {
    &["DejaVu Sans", "Noto Sans", "Liberation Sans"]
}

/// One line of text, its baseline at 0 and starting at 0.
pub struct Line {
    /// `None` when there is nothing to fill: no font, or only blanks.
    pub path: Option<Path>,
    pub width: f32,
}

/// How one run of a line is shaped.
#[derive(Clone, Copy)]
struct Run {
    face: ID,
    rtl: bool,
    size: f32,
    medium: bool,
}

pub(crate) struct Fonts {
    db: Database,
    /// The faces the app brought itself, for the wheel and for notes: before the system's.
    own: Option<[ID; 2]>,
    /// The family the user chose for the wheel, when it is installed.
    chosen: Option<String>,
    primary: HashMap<(Role, bool), Option<ID>>,
    covers: HashMap<(ID, char), bool>,
    fallback: HashMap<char, Option<ID>>,
    lines: HashMap<(String, Role, u32, bool), Arc<Line>>,
}

/// Outlines in font units, placed at `x`, `y` and scaled, with y turned down.
struct Pen<'a> {
    out: &'a mut PathBuilder,
    x: f32,
    y: f32,
    k: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.k, self.y - y * self.k)
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.out.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.out.line_to(x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let ((cx, cy), (x, y)) = (self.at(cx, cy), self.at(x, y));
        self.out.quad_to(cx, cy, x, y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let ((ax, ay), (bx, by), (x, y)) = (self.at(ax, ay), self.at(bx, by), self.at(x, y));
        self.out.cubic_to(ax, ay, bx, by, x, y);
    }

    fn close(&mut self) {
        self.out.close();
    }
}

impl Faces for Fonts {
    fn covers(&mut self, face: ID, c: char) -> bool {
        let db = &self.db;
        *self.covers.entry((face, c)).or_insert_with(|| {
            db.with_face_data(face, |data, index| {
                let font = skrifa::FontRef::from_index(data, index).ok()?;
                let glyph = font.charmap().map(c)?;
                // A font of colour pictures has the character and nothing to fill.
                font.outline_glyphs().get(glyph).map(drop)
            })
            .flatten()
            .is_some()
        })
    }

    fn fallback(&mut self, c: char) -> Option<ID> {
        if let Some(&found) = self.fallback.get(&c) {
            return found;
        }
        let listed: Vec<ID> = FALLBACKS
            .iter()
            .filter_map(|f| self.named(f, Weight::NORMAL))
            .collect();
        let found = listed
            .into_iter()
            .find(|&face| self.covers(face, c))
            .or_else(|| {
                let all: Vec<ID> = self.db.faces().map(|face| face.id).collect();
                all.into_iter().find(|&face| self.covers(face, c))
            });
        self.fallback.insert(c, found);
        found
    }
}

impl Fonts {
    /// The fonts of the system. Reads the name of every face, so it is done once, at start.
    pub fn system() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        Self::of(db)
    }

    /// These two font files and no other, one for each [`Role`]. A variable one takes the weight.
    pub fn bytes(wheel: Vec<u8>, ui: Vec<u8>) -> Self {
        let mut db = Database::new();
        let mut load = |data: Vec<u8>| {
            let source = fontdb::Source::Binary(Arc::new(data));
            db.load_font_source(source).first().copied()
        };
        let own = load(wheel).zip(load(ui)).map(|(wheel, ui)| [wheel, ui]);
        Self {
            own,
            ..Self::of(db)
        }
    }

    pub fn none() -> Self {
        Self::of(Database::new())
    }

    fn of(db: Database) -> Self {
        Self {
            db,
            own: None,
            chosen: None,
            primary: HashMap::new(),
            covers: HashMap::new(),
            fallback: HashMap::new(),
            lines: HashMap::new(),
        }
    }

    /// The installed families by name. Those a system hides start with a dot.
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .db
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort_by_key(|name| (name.to_lowercase(), name.clone()));
        names.dedup();
        names
    }

    /// The wheel's words in the family `name` from now on. Empty, or not installed: as ever.
    pub fn choose(&mut self, name: &str) {
        let found = !name.is_empty() && self.named(name, Weight::NORMAL).is_some();
        self.chosen = found.then(|| name.to_owned());
        self.primary.clear();
        self.lines.clear();
    }

    pub fn chosen(&self) -> bool {
        self.chosen.is_some()
    }

    /// How wide the wheel draws `text`. Without a chosen family a wider text is made smaller, to
    /// the wheel font's width.
    pub fn width(&mut self, text: &str, size: f64, medium: bool) -> f64 {
        let line = self.line(
            &whirl_app::look::plain(text),
            Role::Wheel,
            size as f32,
            medium,
        );
        let width = f64::from(line.width);
        if self.chosen() {
            width
        } else {
            width.min(whirl_core::geometry::text_width(text, size))
        }
    }

    pub fn trim(&mut self) {
        self.lines = HashMap::new();
        self.covers = HashMap::new();
        self.fallback = HashMap::new();
    }

    /// Roughly the bytes of what `trim` frees.
    pub fn held_bytes(&self) -> usize {
        self.lines
            .values()
            .map(|line| line.path.as_ref().map_or(0, |p| p.len() * 9) + 64)
            .sum::<usize>()
            + (self.covers.len() + self.fallback.len()) * 24
    }

    fn named(&self, name: &str, weight: Weight) -> Option<ID> {
        self.db.query(&Query {
            families: &[Family::Name(name)],
            weight,
            ..Query::default()
        })
    }

    fn primary(&mut self, role: Role, medium: bool) -> Option<ID> {
        if let Some(&found) = self.primary.get(&(role, medium)) {
            return found;
        }
        let weight = if medium {
            Weight::MEDIUM
        } else {
            Weight::NORMAL
        };
        // Linux: what the desktop calls sans-serif comes first.
        let generic = cfg!(not(any(windows, target_os = "macos"))).then(|| {
            self.db.query(&Query {
                families: &[Family::SansSerif],
                weight,
                ..Query::default()
            })
        });
        let chosen = self.chosen.as_deref().filter(|_| role == Role::Wheel);
        let found = chosen
            .and_then(|name| self.named(name, weight))
            .or_else(|| self.own.map(|faces| faces[usize::from(role == Role::Ui)]))
            .or_else(|| generic.flatten())
            .or_else(|| families(role).iter().find_map(|f| self.named(f, weight)))
            .or_else(|| FALLBACKS.iter().find_map(|f| self.named(f, weight)))
            .or_else(|| self.db.faces().next().map(|face| face.id));
        self.primary.insert((role, medium), found);
        found
    }

    /// `text` on one line at `size`, shaped, right-to-left parts turned.
    pub fn line(&mut self, text: &str, role: Role, size: f32, medium: bool) -> Arc<Line> {
        let key = (text.to_owned(), role, size.to_bits(), medium);
        if let Some(line) = self.lines.get(&key) {
            return line.clone();
        }
        let line = Arc::new(self.shape(text, role, size, medium));
        self.lines.insert(key, line.clone());
        line
    }

    fn shape(&mut self, text: &str, role: Role, size: f32, medium: bool) -> Line {
        let none = Line {
            path: None,
            width: 0.0,
        };
        let Some(primary) = self.primary(role, medium) else {
            return none;
        };
        if text.is_empty() {
            return none;
        }
        let chars = itemize(text, self, |_| primary);
        let bidi = BidiInfo::new(text, Some(Level::ltr()));
        let mut out = PathBuilder::new();
        let mut x = 0.0;
        for paragraph in &bidi.paragraphs {
            let line = paragraph.range.clone();
            let parts = visual(text, &chars, &bidi, paragraph, line, |_, _| false);
            for (from, to, face, rtl) in parts {
                let how = Run {
                    face,
                    rtl,
                    size,
                    medium,
                };
                x += self.run(&text[from..to], how, x, &mut out);
            }
        }
        Line {
            path: out.finish(),
            width: x,
        }
    }

    /// One run of one face and direction, added to `out` from `x`. Returns its width.
    fn run(&self, text: &str, how: Run, x: f32, out: &mut PathBuilder) -> f32 {
        let Run {
            face,
            rtl,
            size,
            medium,
        } = how;
        let weight = if medium { 500.0 } else { 400.0 };
        let shaped = self.db.with_face_data(face, |data, index| {
            let font = harfrust::FontRef::from_index(data, index).ok()?;
            let outlines = skrifa::FontRef::from_index(data, index).ok()?;
            // A variable font, as the system font of macOS, takes the weight and the size.
            let axes = [(*b"wght", weight), (*b"opsz", size)];
            let instance = ShaperInstance::from_variations(
                &font,
                axes.map(|(tag, value)| Variation {
                    tag: Tag::new(&tag),
                    value,
                }),
            );
            let location = outlines.axes().location([("wght", weight), ("opsz", size)]);
            let data = ShaperData::new(&font);
            let shaper = data.shaper(&font).instance(Some(&instance)).build();
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(text);
            buffer.set_direction(if rtl {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            buffer.guess_segment_properties();
            let glyphs = shaper.shape(buffer, ShapeOptions::new());
            let k = size / shaper.units_per_em() as f32;
            let mut at = 0.0;
            for (info, position) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
                let glyph = skrifa::GlyphId::new(info.glyph_id);
                if let Some(outline) = outlines.outline_glyphs().get(glyph) {
                    let mut pen = Pen {
                        out: &mut *out,
                        x: x + at + position.x_offset as f32 * k,
                        y: -(position.y_offset as f32) * k,
                        k,
                    };
                    let settings = DrawSettings::unhinted(Size::unscaled(), &location);
                    if outline.draw(settings, &mut pen).is_err() {
                        tracing::warn!("a glyph could not be drawn");
                    }
                }
                at += position.x_advance as f32 * k;
            }
            Some(at)
        });
        shaped.flatten().unwrap_or(0.0)
    }

    /// `text` broken into lines of at most `width`, between words where it can, between CJK
    /// characters, and inside a word that is wider than a line.
    pub fn wrap(&mut self, text: &str, role: Role, size: f32, width: f32) -> Vec<Arc<Line>> {
        let mut pieces: Vec<String> = Vec::new();
        let mut open = false;
        for c in text.chars() {
            let cjk = matches!(u32::from(c), 0x2e80..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3fffd);
            match pieces.last_mut() {
                Some(piece) if open && !cjk => piece.push(c),
                _ => pieces.push(c.to_string()),
            }
            open = !cjk && c != ' ';
        }
        let mut lines = Vec::new();
        let mut line = String::new();
        for piece in pieces {
            let joined = format!("{line}{piece}");
            if self.line(joined.trim_end(), role, size, false).width <= width {
                line = joined;
                continue;
            }
            if !line.trim().is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            line.clear();
            for c in piece.chars() {
                let joined = format!("{line}{c}");
                if !line.is_empty() && self.line(joined.trim_end(), role, size, false).width > width
                {
                    lines.push(std::mem::take(&mut line));
                    line.push(c);
                } else {
                    line = joined;
                }
            }
        }
        if !line.trim().is_empty() || lines.is_empty() {
            lines.push(line);
        }
        lines
            .iter()
            .map(|line| self.line(line.trim(), role, size, false))
            .collect()
    }
}
