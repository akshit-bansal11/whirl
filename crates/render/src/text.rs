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
use unicode_script::{Script, UnicodeScript};

/// What the text is for. They differ only on Windows, as in the Windows app.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Role {
    /// Labels and the hub.
    Wheel,
    /// Notes and the Undo button.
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

/// Where a character the main font lacks is looked for first, before every font there is.
const FALLBACKS: &[&str] = &[
    // Arabic
    "Geeza Pro",
    "Noto Sans Arabic",
    "Noto Naskh Arabic",
    // Hindi
    "Kohinoor Devanagari",
    "Devanagari Sangam MN",
    "Noto Sans Devanagari",
    "Nirmala UI",
    // Chinese, Japanese, Korean
    "PingFang SC",
    "Hiragino Sans GB",
    "Noto Sans CJK SC",
    "Microsoft YaHei",
    "Hiragino Sans",
    "Noto Sans CJK JP",
    "Yu Gothic",
    "Apple SD Gothic Neo",
    "Noto Sans CJK KR",
    "Malgun Gothic",
    // Symbols and emoji with outlines
    "Segoe UI Emoji",
    "Segoe UI Symbol",
    "Apple Symbols",
    "Noto Emoji",
    "DejaVu Sans",
    "Noto Sans",
    "Segoe UI",
];

/// One line of text, its baseline at 0 and starting at 0.
pub(crate) struct Line {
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

/// Characters that are never looked for in another font: they go with their neighbour.
fn joins(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
        || c.script() == Script::Inherited
}

impl Fonts {
    /// The fonts of the system. Reads the name of every face, so it is done once, at start.
    pub fn system() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        Self::of(db)
    }

    pub fn none() -> Self {
        Self::of(Database::new())
    }

    fn of(db: Database) -> Self {
        Self {
            db,
            primary: HashMap::new(),
            covers: HashMap::new(),
            fallback: HashMap::new(),
            lines: HashMap::new(),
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
        let found = generic
            .flatten()
            .or_else(|| families(role).iter().find_map(|f| self.named(f, weight)))
            .or_else(|| FALLBACKS.iter().find_map(|f| self.named(f, weight)))
            .or_else(|| self.db.faces().next().map(|face| face.id));
        self.primary.insert((role, medium), found);
        found
    }

    /// Whether `face` has an outline for `c`.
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
        // Each character's face and script, then runs of the same two.
        let mut face = primary;
        let mut script = Script::Common;
        let mut chars = Vec::new();
        for (at, c) in text.char_indices() {
            if !joins(c) {
                face = if self.covers(primary, c) {
                    primary
                } else if self.covers(face, c) {
                    face
                } else {
                    self.fallback(c).unwrap_or(primary)
                };
            }
            if !matches!(c.script(), Script::Common | Script::Inherited) {
                script = c.script();
            }
            chars.push((at, face, script));
        }
        let bidi = BidiInfo::new(text, Some(Level::ltr()));
        let mut out = PathBuilder::new();
        let mut x = 0.0;
        for paragraph in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let mut parts: Vec<(usize, usize, ID, Script)> = Vec::new();
                for &(at, face, script) in chars.iter().filter(|c| run.contains(&c.0)) {
                    let end = at + text[at..].chars().next().map_or(0, char::len_utf8);
                    match parts.last_mut() {
                        Some(part) if part.2 == face && part.3 == script => part.1 = end,
                        _ => parts.push((at, end, face, script)),
                    }
                }
                if rtl {
                    parts.reverse();
                }
                for (from, to, face, _) in parts {
                    let how = Run {
                        face,
                        rtl,
                        size,
                        medium,
                    };
                    x += self.run(&text[from..to], how, x, &mut out);
                }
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
