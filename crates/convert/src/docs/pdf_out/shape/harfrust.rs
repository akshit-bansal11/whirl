//! The side of `shape` for Linux, which gives no text engine of its own: `fontdb` finds the fonts,
//! `harfrust` shapes, and lines are broken here. A run whose font cannot be embedded, such as
//! colour emoji, is drawn as a picture and keeps its text.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

use fontdb::{Database, Family, ID, Query, Style as Slant, Weight};
use harfrust::{Direction, ShapeOptions, ShaperData, UnicodeBuffer};
use resvg::tiny_skia::{
    BlendMode, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Transform,
};
use skrifa::MetadataProvider;
use skrifa::bitmap::{BitmapData, BitmapGlyph, BitmapStrikes, Origin};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use unicode_bidi::{BidiInfo, Level};

use super::super::super::doc::Span;
use super::super::font::{Fonts, MAX_FONT};
use super::{Bitmap, Image, Line, Raw, Shaped, Shown, Style, right_to_left};
use crate::Error;

#[path = "../../../../../render/src/itemize.rs"]
mod itemize;
use itemize::{FALLBACKS, Faces, itemize, visual};

pub type Failure = Error;

const NO_FONTS: &str = "No fonts are installed. Install one, for example the DejaVu fonts";
/// Tried after the desktop's sans-serif.
const MAIN: &[&str] = &["DejaVu Sans", "Noto Sans", "Liberation Sans"];
const EMOJI: &[&str] = &["Noto Color Emoji", "JoyPixels", "Twemoji", "Twitter Color Emoji"];
/// The height of a line as a part of the size, at least: as much as on Windows.
const LEADING: f32 = 1.33;
/// Pixels of a run drawn as a picture, for each point.
const SHARP: f32 = 4.0;
const MAX_RUN_PIXELS: f32 = 4_000_000.0;
/// Pixels of all runs that are drawn as pictures, each distinct one counted once.
const MAX_DRAWN: u64 = 64_000_000;
/// The longest side of an emoji's stored picture.
const MAX_STRIKE: u32 = 1024;

pub fn report(error: Error) -> Error {
    error
}

fn failed() -> Error {
    Error::new("The text could not be laid out")
}

fn database() -> Database {
    let mut db = Database::new();
    db.load_system_fonts();
    db
}

/// Why no text can be written here, if it cannot.
pub fn unavailable() -> Option<&'static str> {
    static FOUND: OnceLock<bool> = OnceLock::new();
    let found = *FOUND.get_or_init(|| {
        // A look for one font file in the usual places is far quicker than reading them all,
        // which is left for a system that keeps them elsewhere.
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let mut folders = vec!["/usr/share/fonts".into(), "/usr/local/share/fonts".into()];
        if let Some(home) = home {
            folders.extend([home.join(".fonts"), home.join(".local/share/fonts")]);
        }
        folders.iter().any(|f| holds_a_font(f, 4)) || !database().is_empty()
    });
    (!found).then_some(NO_FONTS)
}

fn holds_a_font(folder: &std::path::Path, depth: u8) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            let font = path.extension().is_some_and(|e| {
                ["ttf", "otf", "ttc"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            });
            font && path.is_file() || depth > 0 && path.is_dir() && holds_a_font(&path, depth - 1)
        })
    })
}

/// The face of a run.
pub struct Face(ID);

/// One face that is used: its file and what was read from it.
struct Loaded {
    data: Rc<Vec<u8>>,
    index: u32,
    shaper: ShaperData,
    units: f32,
    /// As parts of the size; the descent is positive.
    ascent: f32,
    descent: f32,
    leading: f32,
    /// Drawn in colours, which a PDF font cannot keep.
    coloured: bool,
    bold: bool,
    slanted: bool,
}

/// What makes two drawn runs the same: the face, the size, and each glyph with its place.
type Key = (ID, u32, Vec<(u16, i32, i32)>);

struct Found {
    db: Database,
    loaded: HashMap<ID, Option<Rc<Loaded>>>,
    covers: HashMap<(ID, char), bool>,
    fallback: HashMap<char, Option<ID>>,
    /// The main face, by bold and italic.
    main: [[ID; 2]; 2],
    emoji: Option<ID>,
}

pub struct System {
    found: RefCell<Found>,
    drawn: HashMap<Key, Rc<Image>>,
    pixels: u64,
    /// The most `pixels` may reach.
    pub(super) most: u64,
}

/// Counts what a glyph draws: some colour fonts have the glyph and nothing in its outline.
#[derive(Default)]
struct Any(bool);

impl OutlinePen for Any {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 = true;
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }
    fn close(&mut self) {}
}

fn covers(db: &Database, face: ID, c: char) -> bool {
    db.with_face_data(face, |data, index| {
        let font = skrifa::FontRef::from_index(data, index).ok()?;
        let glyph = font.charmap().map(c)?;
        if BitmapStrikes::new(&font)
            .glyph_for_size(Size::new(32.0), glyph)
            .is_some()
        {
            return Some(());
        }
        let outline = font.outline_glyphs().get(glyph)?;
        let mut any = Any::default();
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        outline.draw(settings, &mut any).ok()?;
        // A blank has nothing to draw.
        (any.0 || c.is_whitespace() || c.is_control()).then_some(())
    })
    .flatten()
    .is_some()
}

impl Faces for Found {
    fn covers(&mut self, face: ID, c: char) -> bool {
        let db = &self.db;
        *self
            .covers
            .entry((face, c))
            .or_insert_with(|| covers(db, face, c))
    }

    fn fallback(&mut self, c: char) -> Option<ID> {
        if let Some(&found) = self.fallback.get(&c) {
            return found;
        }
        let listed: Vec<ID> = FALLBACKS
            .iter()
            .filter_map(|f| named(&self.db, Family::Name(f), Weight::NORMAL, Slant::Normal))
            .collect();
        let found = listed
            .into_iter()
            .find(|&face| self.covers(face, c))
            .or_else(|| {
                let all: Vec<ID> = self.db.faces().map(|face| face.id).collect();
                all.into_iter().find(|&face| covers(&self.db, face, c))
            });
        self.fallback.insert(c, found);
        found
    }
}

fn named(db: &Database, family: Family, weight: Weight, style: Slant) -> Option<ID> {
    db.query(&Query {
        families: &[family],
        weight,
        style,
        ..Query::default()
    })
}

impl Found {
    fn load(&mut self, id: ID) -> Option<Rc<Loaded>> {
        if let Some(found) = self.loaded.get(&id) {
            return found.clone();
        }
        let found = self.read(id).map(Rc::new);
        self.loaded.insert(id, found.clone());
        found
    }

    fn read(&self, id: ID) -> Option<Loaded> {
        let info = self.db.face(id)?;
        let (bold, slanted) = (info.weight.0 >= 600, info.style != Slant::Normal);
        let index = info.index;
        let data = self.db.with_face_data(id, |data, _| {
            (data.len() as u64 <= MAX_FONT).then(|| data.to_vec())
        })??;
        // Faces of one collection share the file.
        let data = self
            .loaded
            .values()
            .flatten()
            .find(|f| *f.data == data)
            .map_or_else(|| Rc::new(data), |f| f.data.clone());
        let font = skrifa::FontRef::from_index(&data, index).ok()?;
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let units = f32::from(metrics.units_per_em.max(16));
        let coloured = font.cbdt().is_ok()
            || font.sbix().is_ok()
            || (font.colr().is_ok() && self.emoji == Some(id));
        let shaper = ShaperData::new(&harfrust::FontRef::from_index(&data, index).ok()?);
        Some(Loaded {
            shaper,
            index,
            units,
            ascent: metrics.ascent / units,
            descent: -metrics.descent / units,
            leading: metrics.leading.max(0.0) / units,
            coloured,
            bold,
            slanted,
            data,
        })
    }
}

/// One glyph as shaped, in points; `cluster` is the byte of the paragraph it begins at.
struct Placed {
    id: u16,
    cluster: usize,
    advance: f32,
    x: f32,
    up: f32,
}

/// The glyphs of a part, left to right.
fn shape(face: &Loaded, text: &str, from: usize, rtl: bool, size: f32) -> Vec<Placed> {
    let Ok(font) = harfrust::FontRef::from_index(&face.data, face.index) else {
        return Vec::new();
    };
    let shaper = face.shaper.shaper(&font).build();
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
    glyphs
        .glyph_infos()
        .iter()
        .zip(glyphs.glyph_positions())
        .map(|(info, at)| Placed {
            id: info.glyph_id as u16,
            cluster: from + info.cluster as usize,
            advance: at.x_advance as f32 * k,
            x: at.x_offset as f32 * k,
            up: at.y_offset as f32 * k,
        })
        .collect()
}

/// One paragraph: its text, what each character is drawn with, and each span's end and style.
struct Set<'a> {
    text: &'a str,
    chars: Vec<(usize, ID, unicode_script::Script)>,
    /// For each span: the byte it ends at, bold, italic.
    spans: &'a [(usize, bool, bool)],
    /// Where the paragraph starts in the piece, in bytes.
    start: usize,
}

impl Set<'_> {
    fn style(&self, at: usize) -> (bool, bool) {
        let at = self.start + at;
        let i = self.spans.partition_point(|s| s.0 <= at);
        self.spans
            .get(i)
            .or(self.spans.last())
            .map_or((false, false), |s| (s.1, s.2))
    }
}

/// What a line is set in.
struct Frame {
    /// UTF-16 units of the piece before the paragraph.
    units: u32,
    /// Flush to the right.
    right: bool,
    width: f32,
    size: f32,
}

/// Whether a line may end before byte `at`: after white space or a hyphen, and on both sides of
/// a Chinese or Japanese character.
// ponytail: no dictionary, so Thai and the like break only at spaces or where the line is full.
fn breaks(text: &str, at: usize) -> bool {
    let alone = |c: char| matches!(u32::from(c), 0x2E80..=0x9FFF | 0xF900..=0xFAFF);
    let (Some(before), Some(after)) = (text[..at].chars().next_back(), text[at..].chars().next())
    else {
        return true;
    };
    !after.is_whitespace()
        && (before.is_whitespace() || before == '-' || alone(before) || alone(after))
}

/// Cuts a paragraph into lines no wider than `width`; `advance[i]` is what the cluster at byte
/// `i` takes.
fn wrap(text: &str, advance: &[f32], width: f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let (mut start, mut used, mut fit) = (0, 0.0, None);
    let mut chars = text.char_indices().peekable();
    while let Some(&(at, c)) = chars.peek() {
        if at > start && breaks(text, at) {
            fit = Some(at);
        }
        let wide = advance[at];
        // A space at the end of a line takes no room.
        if at > start && wide > 0.0 && !c.is_whitespace() && used + wide > width {
            let end = fit.take().unwrap_or(at);
            lines.push((start, end));
            start = end;
            used = advance[end..at].iter().sum();
            continue;
        }
        used += wide;
        chars.next();
    }
    lines.push((start, text.len()));
    lines
}

impl System {
    pub fn new() -> Result<System, Error> {
        let db = database();
        let main = |bold: bool, italic: bool| {
            let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
            let slant = if italic { Slant::Italic } else { Slant::Normal };
            named(&db, Family::SansSerif, weight, slant)
                .or_else(|| {
                    MAIN.iter()
                        .find_map(|f| named(&db, Family::Name(f), weight, slant))
                })
                .or_else(|| db.faces().next().map(|face| face.id))
                .ok_or_else(|| Error::new(NO_FONTS))
        };
        let main = [
            [main(false, false)?, main(false, true)?],
            [main(true, false)?, main(true, true)?],
        ];
        let emoji = EMOJI
            .iter()
            .find_map(|f| named(&db, Family::Name(f), Weight::NORMAL, Slant::Normal));
        Ok(System {
            found: RefCell::new(Found {
                db,
                loaded: HashMap::new(),
                covers: HashMap::new(),
                fallback: HashMap::new(),
                main,
                emoji,
            }),
            drawn: HashMap::new(),
            pixels: 0,
            most: MAX_DRAWN,
        })
    }

    /// Pixels drawn so far, which count with those of the document's pictures.
    pub fn drawn(&self) -> u64 {
        self.pixels
    }

    /// Which face draws each character of a paragraph.
    fn set<'a>(&self, text: &'a str, start: usize, spans: &'a [(usize, bool, bool)]) -> Set<'a> {
        let mut set = Set {
            text,
            chars: Vec::new(),
            spans,
            start,
        };
        if text.is_empty() {
            return set;
        }
        let found = &mut *self.found.borrow_mut();
        let (main, emoji) = (found.main, found.emoji);
        let plain = |at: usize| {
            let (bold, italic) = set.style(at);
            main[usize::from(bold)][usize::from(italic)]
        };
        // Emoji look for the colour font first, though a text font may have them too.
        let pictured: HashMap<usize, ID> = emoji
            .into_iter()
            .flat_map(|face| {
                text.char_indices()
                    .filter(|&(at, c)| {
                        u32::from(c) >= 0x1F000
                            || text[at + c.len_utf8()..].starts_with('\u{FE0F}')
                    })
                    .map(move |(at, _)| (at, face))
            })
            .collect();
        let mut chars = itemize(text, found, |at| {
            pictured.get(&at).copied().unwrap_or_else(|| plain(at))
        });
        // A space takes the main face's width, not that of the font of its neighbour.
        for (at, face, _) in &mut chars {
            if text[*at..].starts_with(' ') {
                *face = plain(*at);
            }
        }
        set.chars = chars;
        set
    }

    /// The advance of each byte of the paragraph, in logical order.
    fn advances(&self, set: &Set, size: f32) -> Vec<f32> {
        let mut out = vec![0.0; set.text.len()];
        let mut found = self.found.borrow_mut();
        let mut i = 0;
        while i < set.chars.len() {
            let (from, face, script) = set.chars[i];
            let style = set.style(from);
            let mut j = i + 1;
            while j < set.chars.len()
                && (set.chars[j].1, set.chars[j].2) == (face, script)
                && set.style(set.chars[j].0) == style
            {
                j += 1;
            }
            let to = set.chars.get(j).map_or(set.text.len(), |c| c.0);
            if let Some(face) = found.load(face) {
                let rtl = right_to_left(&set.text[from..to]);
                for glyph in shape(&face, &set.text[from..to], from, rtl, size) {
                    out[glyph.cluster] += glyph.advance;
                }
            }
            i = j;
        }
        out
    }

    /// The narrowest width without a broken word, and the width without any wrapping.
    pub fn widths(&self, spans: &[Span], style: Style) -> Result<(f32, f32), Error> {
        let (text, spans) = joined(spans, style);
        let (mut narrow, mut wide) = (0.0f32, 0.0f32);
        let mut start = 0;
        for part in text.split('\n') {
            let set = self.set(part, start, &spans);
            let advance = self.advances(&set, style.size);
            wide = wide.max(advance[..part.trim_end().len()].iter().sum());
            let mut word = 0.0;
            for (at, c) in part.char_indices() {
                if at > 0 && breaks(part, at) {
                    word = 0.0;
                }
                if !c.is_whitespace() {
                    word += advance[at];
                    narrow = narrow.max(word);
                }
            }
            start += part.len() + 1;
        }
        Ok((narrow, wide))
    }

    /// The lines of one piece, and their glyph runs with the line each is on. `links` are UTF-16
    /// start, length and address.
    pub fn piece(
        &mut self,
        spans: &[Span],
        style: Style,
        width: f32,
        links: &[(u32, u32, String)],
    ) -> Result<Shaped, Error> {
        let (text, spans) = joined(spans, style);
        let size = style.size;
        let rtl = right_to_left(&text);
        // Trailing is the far side of the reading direction.
        let right = rtl != style.trailing;
        let level = if rtl { Level::rtl() } else { Level::ltr() };
        let empty = || Line {
            height: size * LEADING,
            baseline: size * 1.05,
            ..Line::default()
        };
        let mut lines = Vec::new();
        let mut runs = Vec::new();
        let (mut start, mut units) = (0, 0);
        for part in text.split('\n') {
            let set = self.set(part, start, &spans);
            start += part.len() + 1;
            if part.is_empty() {
                lines.push(empty());
                units += 1;
                continue;
            }
            let bidi = BidiInfo::new(part, Some(level));
            let advance = self.advances(&set, size);
            let paragraph = bidi.paragraphs.first().ok_or_else(failed)?;
            for (from, to) in wrap(part, &advance, width) {
                let frame = Frame {
                    units,
                    right,
                    width,
                    size,
                };
                let (line, raws) =
                    self.line(&set, &bidi, paragraph, from..to, frame, links)?;
                runs.extend(raws.into_iter().map(|raw| (lines.len(), raw)));
                lines.push(line);
            }
            units += part.encode_utf16().count() as u32 + 1;
        }
        Ok((lines, runs))
    }

    fn line(
        &self,
        set: &Set,
        bidi: &BidiInfo,
        paragraph: &unicode_bidi::ParagraphInfo,
        of_line: std::ops::Range<usize>,
        frame: Frame,
        links: &[(u32, u32, String)],
    ) -> Result<(Line, Vec<Raw>), Error> {
        let text = set.text;
        let (from, to) = (of_line.start, of_line.end);
        let Frame {
            units,
            right,
            width,
            size,
        } = frame;
        let utf16 = |at: usize| units + text[..at].encode_utf16().count() as u32;
        let parts = visual(text, &set.chars, bidi, paragraph, from..to, |a, b| {
            set.style(a) != set.style(b)
        });
        let mut found = self.found.borrow_mut();
        let mut raws = Vec::new();
        let mut areas: Vec<Option<(f32, f32)>> = vec![None; links.len()];
        let (mut x, mut ascent, mut descent, mut leading) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut space = 0.0;
        for (start, end, id, rtl) in parts {
            let Some(face) = found.load(id) else { continue };
            ascent = ascent.max(face.ascent * size);
            descent = descent.max(face.descent * size);
            leading = leading.max(face.leading * size);
            let slice = &text[start..end];
            let placed = shape(&face, slice, start, rtl, size);
            let (bold, italic) = set.style(start);
            let left = x;
            let mut xs = Vec::with_capacity(placed.len());
            for glyph in &placed {
                xs.push(x + glyph.x);
                // White space at the end of the line.
                if glyph.cluster >= from + text[from..to].trim_end().len() {
                    space += glyph.advance;
                }
                let at = utf16(glyph.cluster);
                for (area, &(first, length, _)) in areas.iter_mut().zip(links) {
                    if at >= first && at < first + length {
                        let (a, b) = area.get_or_insert((x, x));
                        (*a, *b) = (a.min(x), b.max(x + glyph.advance));
                    }
                }
                x += glyph.advance;
            }
            let one_to_one = placed.len() == slice.chars().count()
                && placed
                    .iter()
                    .zip(slice.char_indices())
                    .all(|(g, (at, _))| g.cluster == start + at);
            raws.push(Raw {
                face: Face(id),
                size,
                origin: if rtl { x } else { left },
                total: x - left,
                glyphs: placed.iter().map(|g| g.id).collect(),
                ups: placed.iter().map(|g| g.up).collect(),
                xs,
                text: slice.to_string(),
                one_to_one,
                rtl,
                start: utf16(start),
                bold: bold && !face.bold,
                slant: italic && !face.slanted,
            });
        }
        // Read right to left, the white space at the end lies on the left.
        let rtl = paragraph.level.is_rtl();
        let shift = match (right, rtl) {
            (true, true) => width - x,
            (true, false) => width - (x - space),
            (false, true) => -space,
            (false, false) => 0.0,
        };
        for raw in &mut raws {
            raw.origin += shift;
            raw.xs.iter_mut().for_each(|at| *at += shift);
        }
        let natural = ascent + descent + leading;
        let height = natural.max(size * LEADING);
        let line = Line {
            height,
            baseline: if natural > 0.0 {
                ascent + (height - natural) / 2.0
            } else {
                size * 1.05
            },
            runs: Vec::new(),
            links: areas
                .into_iter()
                .zip(links)
                .filter_map(|(area, link)| {
                    area.map(|(a, b)| (a + shift, b - a, link.2.clone()))
                })
                .collect(),
        };
        Ok((line, raws))
    }

    /// The font of the list that draws this run, or its picture.
    pub fn shown(&mut self, raw: &Raw, fonts: &mut Fonts) -> Result<Shown, Error> {
        let Some(face) = self.found.borrow_mut().load(raw.face.0) else {
            return Ok(Shown::Nothing);
        };
        if !face.coloured {
            let key = format!("{:?}", raw.face.0).into_bytes();
            let data = face.data.clone();
            if let Some(font) = fonts.add(key, face.index, |_| Some((*data).clone())) {
                return Ok(Shown::Font(font));
            }
        }
        Ok(self
            .picture(raw, &face)?
            .map_or(Shown::Nothing, Shown::Picture))
    }

    /// The run drawn from the font's own pictures or outlines. The same run is drawn once, and
    /// the pixels are counted before they are made.
    fn picture(&mut self, raw: &Raw, face: &Loaded) -> Result<Option<Bitmap>, Error> {
        let Some(left) = raw.xs.iter().copied().reduce(f32::min) else {
            return Ok(None);
        };
        let size = raw.size;
        let (ascent, descent) = (face.ascent * size, face.descent * size);
        // A point of room on each side for what reaches past its box.
        let (wide, tall) = (raw.total + 2.0, ascent + descent + 2.0);
        if !(wide > 0.0 && tall > 0.0) {
            return Ok(None);
        }
        let scale = SHARP.min((MAX_RUN_PIXELS / (wide * tall)).sqrt());
        let (w, h) = ((wide * scale).ceil(), (tall * scale).ceil());
        if !(w >= 1.0 && h >= 1.0 && w * h <= 2.0 * MAX_RUN_PIXELS) {
            return Ok(None);
        }
        let (w, h) = (w as u32, h as u32);
        let key: Key = (
            raw.face.0,
            size.to_bits(),
            raw.glyphs
                .iter()
                .zip(raw.xs.iter().zip(&raw.ups))
                .map(|(&g, (&x, &up))| (g, ((x - left) * 100.0) as i32, (up * 100.0) as i32))
                .collect(),
        );
        let place = |image: Rc<Image>| Bitmap {
            x: left - 1.0,
            up: -descent - 1.0,
            size: (w as f32 / scale, h as f32 / scale),
            image,
        };
        if let Some(image) = self.drawn.get(&key) {
            return Ok(Some(place(image.clone())));
        }
        self.pixels += u64::from(w) * u64::from(h);
        if self.pixels > self.most {
            return Err(Error::new("The document has too many pictures for a PDF"));
        }
        let mut pixmap = Pixmap::new(w, h).ok_or_else(failed)?;
        let font = skrifa::FontRef::from_index(&face.data, face.index).map_err(|_| failed())?;
        let strikes = BitmapStrikes::new(&font);
        // The baseline, in points from the top of the picture.
        let base = ascent + 1.0;
        for (&id, (&x, &up)) in raw.glyphs.iter().zip(raw.xs.iter().zip(&raw.ups)) {
            let glyph = skrifa::GlyphId::new(id.into());
            let at = (x - left + 1.0, base - up);
            if let Some(bitmap) = strikes.glyph_for_size(Size::new(size * scale), glyph) {
                stamp(&mut pixmap, &bitmap, at, size, face.units, scale);
            } else if let Some(outline) = font.outline_glyphs().get(glyph) {
                let mut pen = Path {
                    out: PathBuilder::new(),
                    at,
                    k: size / face.units,
                };
                let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
                if outline.draw(settings, &mut pen).is_ok()
                    && let Some(path) = pen.out.finish()
                {
                    let mut paint = Paint::default();
                    paint.set_color_rgba8(0, 0, 0, 255);
                    paint.blend_mode = BlendMode::SourceOver;
                    let turn = Transform::from_scale(scale, scale);
                    pixmap.fill_path(&path, &paint, FillRule::Winding, turn, None);
                }
            }
        }
        // The PDF takes straight colours.
        let rgba = pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        let image = Rc::new(Image {
            w,
            h,
            rgba: RefCell::new(rgba),
            object: Cell::new(None),
        });
        self.drawn.insert(key, image.clone());
        Ok(Some(place(image)))
    }
}

/// An outline as a path, in points with y turned down.
struct Path {
    out: PathBuilder,
    at: (f32, f32),
    k: f32,
}

impl Path {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.at.0 + x * self.k, self.at.1 - y * self.k)
    }
}

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.out.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.out.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let ((cx, cy), (x, y)) = (self.point(cx, cy), self.point(x, y));
        self.out.quad_to(cx, cy, x, y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let ((ax, ay), (bx, by), (x, y)) =
            (self.point(ax, ay), self.point(bx, by), self.point(x, y));
        self.out.cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        self.out.close();
    }
}

/// The premultiplied pixels of a stored glyph picture.
fn pixels(bitmap: &BitmapGlyph) -> Option<Pixmap> {
    let (w, h) = (bitmap.width, bitmap.height);
    let fits = |w: u32, h: u32| (1..=MAX_STRIKE).contains(&w) && (1..=MAX_STRIKE).contains(&h);
    let (w, h, rgba): (u32, u32, Vec<[u8; 4]>) = match bitmap.data {
        BitmapData::Png(bytes) => {
            let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
            decoder.set_transformations(png::Transformations::normalize_to_color8());
            let mut reader = decoder.read_info().ok()?;
            let (w, h) = (reader.info().width, reader.info().height);
            if !fits(w, h) {
                return None;
            }
            let mut data = vec![0; reader.output_buffer_size()?];
            let info = reader.next_frame(&mut data).ok()?;
            data.truncate(info.buffer_size());
            let each = match info.color_type {
                png::ColorType::Rgba => 4,
                png::ColorType::Rgb => 3,
                png::ColorType::GrayscaleAlpha => 2,
                _ => 1,
            };
            let rgba = data
                .chunks_exact(each)
                .map(|p| match each {
                    4 => [p[0], p[1], p[2], p[3]],
                    3 => [p[0], p[1], p[2], 255],
                    2 => [p[0], p[0], p[0], p[1]],
                    _ => [p[0], p[0], p[0], 255],
                })
                .map(|[r, g, b, a]| {
                    let by = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                    [by(r), by(g), by(b), a]
                })
                .collect();
            (w, h, rgba)
        }
        // Premultiplied already, as blue, green, red, alpha.
        BitmapData::Bgra(data) if fits(w, h) => {
            let rgba = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&[b, g, r, a]| [r.min(a), g.min(a), b.min(a), a])
                .collect();
            (w, h, rgba)
        }
        _ => return None,
    };
    let mut out = Pixmap::new(w, h)?;
    for (to, [r, g, b, a]) in out.pixels_mut().iter_mut().zip(rgba) {
        *to = PremultipliedColorU8::from_rgba(r, g, b, a)?;
    }
    Some(out)
}

/// Draws a stored glyph picture with its pen point at `at`, in points.
fn stamp(
    onto: &mut Pixmap,
    bitmap: &BitmapGlyph,
    at: (f32, f32),
    size: f32,
    units: f32,
    scale: f32,
) {
    let Some(picture) = pixels(bitmap) else {
        return;
    };
    if bitmap.ppem_x <= 0.0 || bitmap.ppem_y <= 0.0 {
        return;
    }
    // Points for each pixel of the stored picture.
    let (kx, ky) = (size / bitmap.ppem_x, size / bitmap.ppem_y);
    let left = at.0 + bitmap.bearing_x * size / units + bitmap.inner_bearing_x * kx;
    let above = bitmap.bearing_y * size / units + bitmap.inner_bearing_y * ky;
    let top = match bitmap.placement_origin {
        Origin::TopLeft => at.1 - above,
        Origin::BottomLeft => at.1 - above - picture.height() as f32 * ky,
    };
    let turn = Transform::from_row(kx * scale, 0.0, 0.0, ky * scale, left * scale, top * scale);
    let paint = PixmapPaint {
        quality: resvg::tiny_skia::FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    onto.draw_pixmap(0, 0, picture.as_ref(), &paint, turn, None);
}

/// A tab has no glyph of its own in a PDF, and the other two would end a paragraph for the
/// ordering of the text: each is set as a space.
fn plain(c: char) -> char {
    if matches!(c, '\t' | '\u{85}' | '\u{2029}') {
        ' '
    } else {
        c
    }
}

/// The text of the spans, tabs as spaces, and where each ends with its style.
fn joined(spans: &[Span], style: Style) -> (String, Vec<(usize, bool, bool)>) {
    let mut text = String::new();
    let ends = spans
        .iter()
        .map(|span| {
            text.extend(span.text.chars().map(plain));
            (text.len(), style.bold || span.bold, span.italic)
        })
        .collect();
    (text, ends)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_between_words_and_inside_a_word_only_where_it_must() {
        let cut = |text: &str, width: f32| {
            let advance: Vec<f32> = text.bytes().map(|_| 1.0).collect();
            wrap(text, &advance, width)
                .into_iter()
                .map(|(a, b)| text[a..b].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(cut("one two three", 8.0), ["one two ", "three"]);
        assert_eq!(cut("abcdefgh ij", 3.0), ["abc", "def", "gh ", "ij"]);
        assert_eq!(cut("a-long-one", 7.0), ["a-long-", "one"]);
        assert_eq!(cut("x", 0.0), ["x"]);
    }

    #[test]
    fn a_system_with_fonts_has_a_shaper() {
        assert_eq!(unavailable(), None);
        assert!(System::new().is_ok());
    }
}
