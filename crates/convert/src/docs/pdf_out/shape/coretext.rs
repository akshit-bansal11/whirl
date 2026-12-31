//! The CoreText side of `shape`, on macOS: line breaks, font fallback, right-to-left and complex
//! scripts come from the system. A run whose font cannot be embedded, such as colour emoji, is
//! drawn as a picture and keeps its text.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::rc::Rc;

use super::super::super::doc::Span;
use super::super::font::{Fonts, MAX_FONT};
use super::{Bitmap, Image, Line, Raw, Shaped, Shown, Style, right_to_left};
use crate::Error;
use crate::cf::{self, Cf, Ref};

pub type Failure = Error;

const FONT: &str = "Helvetica";
/// Stands in where a font cannot be embedded and each character has a glyph of its own.
const SPARE: &str = "ArialUnicodeMS";
/// The height of a line as a part of the size, at least: as much as on Windows.
const LEADING: f64 = 1.33;
/// Pixels of a run drawn as a picture, for each point.
const SHARP: f64 = 4.0;
const MAX_RUN_PIXELS: f64 = 4_000_000.0;
const ITALIC: u32 = 1;
const BOLD: u32 = 2;
/// Premultiplied RGBA.
const DRAWN: u32 = 1 | (4 << 12);

#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    location: isize,
    length: isize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
struct ParagraphSetting {
    which: u32,
    size: usize,
    value: *const c_void,
}

const ALL: Range = Range {
    location: 0,
    length: 0,
};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCharacters(allocator: Ref, units: *const u16, count: isize) -> Ref;
    fn CFStringGetLength(text: Ref) -> isize;
    fn CFAttributedStringCreateMutable(allocator: Ref, most: isize) -> Ref;
    fn CFAttributedStringReplaceString(attributed: Ref, range: Range, text: Ref);
    fn CFAttributedStringSetAttribute(attributed: Ref, range: Range, name: Ref, value: Ref);
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontAttributeName: Ref;
    static kCTParagraphStyleAttributeName: Ref;
    fn CTFontCreateWithName(name: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateCopyWithSymbolicTraits(
        font: Ref,
        size: f64,
        matrix: Ref,
        value: u32,
        mask: u32,
    ) -> Ref;
    fn CTFontGetSymbolicTraits(font: Ref) -> u32;
    fn CTFontGetSize(font: Ref) -> f64;
    fn CTFontCopyPostScriptName(font: Ref) -> Ref;
    fn CTFontCopyAvailableTables(font: Ref, options: u32) -> Ref;
    fn CTFontCopyTable(font: Ref, tag: u32, options: u32) -> Ref;
    fn CTFontGetGlyphsForCharacters(
        font: Ref,
        units: *const u16,
        glyphs: *mut u16,
        count: isize,
    ) -> bool;
    fn CTParagraphStyleCreate(settings: *const ParagraphSetting, count: usize) -> Ref;
    fn CTTypesetterCreateWithAttributedString(attributed: Ref) -> Ref;
    fn CTTypesetterSuggestLineBreak(typesetter: Ref, start: isize, width: f64) -> isize;
    fn CTTypesetterCreateLine(typesetter: Ref, range: Range) -> Ref;
    fn CTLineGetTypographicBounds(
        line: Ref,
        ascent: *mut f64,
        descent: *mut f64,
        leading: *mut f64,
    ) -> f64;
    fn CTLineGetTrailingWhitespaceWidth(line: Ref) -> f64;
    fn CTLineGetPenOffsetForFlush(line: Ref, flush: f64, width: f64) -> f64;
    fn CTLineGetOffsetForStringIndex(line: Ref, index: isize, second: *mut f64) -> f64;
    fn CTLineGetGlyphRuns(line: Ref) -> Ref;
    fn CTRunGetGlyphCount(run: Ref) -> isize;
    fn CTRunGetGlyphs(run: Ref, range: Range, out: *mut u16);
    fn CTRunGetPositions(run: Ref, range: Range, out: *mut Point);
    fn CTRunGetStringIndices(run: Ref, range: Range, out: *mut isize);
    fn CTRunGetStringRange(run: Ref) -> Range;
    fn CTRunGetStatus(run: Ref) -> u32;
    fn CTRunGetAttributes(run: Ref) -> Ref;
    fn CTRunGetTypographicBounds(
        run: Ref,
        range: Range,
        ascent: *mut f64,
        descent: *mut f64,
        leading: *mut f64,
    ) -> f64;
    fn CTRunDraw(run: Ref, context: Ref, range: Range);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGBitmapContextCreate(
        data: *mut u8,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Ref,
        info: u32,
    ) -> Ref;
    fn CGContextScaleCTM(context: Ref, x: f64, y: f64);
    fn CGContextSetTextPosition(context: Ref, x: f64, y: f64);
}

fn failed() -> Error {
    Error::new("The text could not be laid out")
}

/// A run of a line, kept until it is embedded or drawn.
pub struct Face {
    run: Cf,
    font: Cf,
    /// What the line is moved by to the right.
    shift: f64,
}

/// Pixels of all runs that are drawn as pictures, each distinct one counted once.
const MAX_DRAWN: u64 = 64_000_000;

/// What makes two drawn runs the same: the font, the size, and each glyph with its place.
type Key = (String, u32, Vec<(u16, i32)>);

pub struct System {
    drawn: HashMap<Key, Rc<Image>>,
    pixels: u64,
    /// The most `pixels` may reach.
    pub(super) most: u64,
}

pub fn report(error: Error) -> Error {
    error
}

/// One text with its fonts, and the typesetter that breaks it.
struct Set {
    typesetter: Cf,
    units: Vec<u16>,
    /// For each span: where it ends in UTF-16 units, bold, italic.
    spans: Vec<(usize, bool, bool)>,
}

fn font(size: f32, bold: bool, italic: bool) -> Result<Cf, Error> {
    let name = cf::string(FONT).ok_or_else(failed)?;
    // SAFETY: a name and a size; no matrix.
    let plain = Cf::owned(unsafe { CTFontCreateWithName(name.get(), f64::from(size), null()) })
        .ok_or_else(failed)?;
    let wanted = u32::from(bold) * BOLD + u32::from(italic) * ITALIC;
    if wanted == 0 {
        return Ok(plain);
    }
    // SAFETY: a font; a family without such a face gives null.
    let other = Cf::owned(unsafe {
        CTFontCreateCopyWithSymbolicTraits(plain.get(), 0.0, null(), wanted, wanted)
    });
    Ok(other.unwrap_or(plain))
}

fn set(spans: &[Span], style: Style) -> Result<Set, Error> {
    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
    let units: Vec<u16> = text.encode_utf16().collect();
    // A tab has no glyph of its own in a PDF: it is set as a space. The string is made of these
    // very units, so that every range counted in them lies inside it: a decoder could drop a
    // byte order mark.
    let spaced: Vec<u16> = units.iter().map(|&u| if u == 9 { 32 } else { u }).collect();
    // SAFETY: the units and their count, which are copied.
    let shown = Cf::owned(unsafe {
        CFStringCreateWithCharacters(null(), spaced.as_ptr(), spaced.len() as isize)
    })
    .ok_or_else(failed)?;
    // SAFETY: a string.
    if unsafe { CFStringGetLength(shown.get()) } != units.len() as isize {
        return Err(failed());
    }
    // SAFETY: the default allocator and no limit.
    let attributed =
        Cf::owned(unsafe { CFAttributedStringCreateMutable(null(), 0) }).ok_or_else(failed)?;
    // SAFETY: the string is copied into the empty text.
    unsafe { CFAttributedStringReplaceString(attributed.get(), ALL, shown.get()) };
    let mut at = 0;
    let mut ends = Vec::with_capacity(spans.len());
    for span in spans {
        let length = span.text.encode_utf16().count();
        let (bold, italic) = (style.bold || span.bold, span.italic);
        let font = font(style.size, bold, italic)?;
        let range = Range {
            location: at as isize,
            length: length as isize,
        };
        // SAFETY: a range inside the text; the text keeps its own reference to the font.
        unsafe {
            CFAttributedStringSetAttribute(
                attributed.get(),
                range,
                kCTFontAttributeName,
                font.get(),
            );
        }
        at += length;
        ends.push((at, bold, italic));
    }
    // CTWritingDirection: 0 left to right, 1 right to left.
    let direction = i8::from(right_to_left(&text));
    let setting = ParagraphSetting {
        // kCTParagraphStyleSpecifierBaseWritingDirection
        which: 13,
        size: 1,
        value: (&raw const direction).cast(),
    };
    // SAFETY: one setting whose value lives through the call, which copies it.
    let paragraph = Cf::owned(unsafe { CTParagraphStyleCreate(&setting, 1) }).ok_or_else(failed)?;
    let all = Range {
        location: 0,
        length: units.len() as isize,
    };
    // SAFETY: the whole text.
    unsafe {
        CFAttributedStringSetAttribute(
            attributed.get(),
            all,
            kCTParagraphStyleAttributeName,
            paragraph.get(),
        );
    }
    // SAFETY: the typesetter keeps what it needs of the text.
    let typesetter = Cf::owned(unsafe { CTTypesetterCreateWithAttributedString(attributed.get()) })
        .ok_or_else(failed)?;
    Ok(Set {
        typesetter,
        units,
        spans: ends,
    })
}

impl Set {
    fn line(&self, start: usize, end: usize) -> Result<Cf, Error> {
        // A length of zero would mean all the rest: callers never ask for an empty line.
        let range = Range {
            location: start as isize,
            length: (end - start) as isize,
        };
        // SAFETY: a range inside the text.
        Cf::owned(unsafe { CTTypesetterCreateLine(self.typesetter.get(), range) })
            .ok_or_else(failed)
    }

    /// The width of a part without the white space at its end.
    fn width(&self, start: usize, end: usize) -> Result<f64, Error> {
        let line = self.line(start, end)?;
        // SAFETY: a line, and no interest in the other measures.
        Ok(unsafe {
            CTLineGetTypographicBounds(line.get(), null_mut(), null_mut(), null_mut())
                - CTLineGetTrailingWhitespaceWidth(line.get())
        })
    }
}

/// Where a line may break without cutting a word: at white space, and on both sides of a
/// Chinese or Japanese character.
fn words(units: &[u16]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &unit) in units.iter().enumerate() {
        let alone = (0x2E80..=0x9FFF).contains(&unit);
        let space = char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace);
        if (space || alone)
            && let Some(from) = start.take()
        {
            out.push((from, i));
        }
        if alone {
            out.push((i, i + 1));
        } else if !space && start.is_none() {
            start = Some(i);
        }
    }
    if let Some(from) = start {
        out.push((from, units.len()));
    }
    out
}

impl System {
    pub fn new() -> Result<System, Error> {
        Ok(System {
            drawn: HashMap::new(),
            pixels: 0,
            most: MAX_DRAWN,
        })
    }

    /// Pixels drawn so far, which count with those of the document's pictures.
    pub fn drawn(&self) -> u64 {
        self.pixels
    }

    /// The narrowest width without a broken word, and the width without any wrapping.
    pub fn widths(&self, spans: &[Span], style: Style) -> Result<(f32, f32), Error> {
        let set = set(spans, style)?;
        let mut narrow = 0.0f64;
        for (start, end) in words(&set.units) {
            narrow = narrow.max(set.width(start, end)?);
        }
        let mut wide = 0.0f64;
        let mut start = 0;
        for part in set.units.split(|&u| u == u16::from(b'\n')) {
            if !part.is_empty() {
                wide = wide.max(set.width(start, start + part.len())?);
            }
            start += part.len() + 1;
        }
        Ok((narrow as f32, wide as f32))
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
        let set = set(spans, style)?;
        let size = f64::from(style.size);
        let width = f64::from(width);
        let rtl = right_to_left(&String::from_utf16_lossy(&set.units));
        // Trailing is the far side of the reading direction.
        let flush = if rtl == style.trailing { 0.0 } else { 1.0 };
        let empty = || Line {
            height: (size * LEADING) as f32,
            baseline: (size * 1.05) as f32,
            ..Line::default()
        };
        let newline = |u: u16| u == u16::from(b'\n') || u == u16::from(b'\r');
        let mut lines = Vec::new();
        let mut runs = Vec::new();
        let mut start = 0;
        while start < set.units.len() {
            // SAFETY: a start inside the text.
            let count = unsafe {
                CTTypesetterSuggestLineBreak(set.typesetter.get(), start as isize, width)
            };
            let next = (start + count.max(1) as usize).min(set.units.len());
            let mut end = next;
            while end > start && newline(set.units[end - 1]) {
                end -= 1;
            }
            let mut line = empty();
            if end > start {
                let set_line = set.line(start, end)?;
                let (mut ascent, mut descent, mut leading) = (0.0, 0.0, 0.0);
                // SAFETY: a line and three places for its measures.
                let shift = unsafe {
                    CTLineGetTypographicBounds(
                        set_line.get(),
                        &mut ascent,
                        &mut descent,
                        &mut leading,
                    );
                    CTLineGetPenOffsetForFlush(set_line.get(), flush, width)
                };
                let natural = ascent + descent + leading;
                let height = natural.max(size * LEADING);
                line.height = height as f32;
                line.baseline = (ascent + (height - natural) / 2.0) as f32;
                for &(from, length, ref link) in links {
                    let low = (from as usize).max(start);
                    let high = (from as usize + length as usize).min(end);
                    if low >= high {
                        continue;
                    }
                    // SAFETY: indices inside the line.
                    let (a, b) = unsafe {
                        (
                            CTLineGetOffsetForStringIndex(set_line.get(), low as isize, null_mut()),
                            CTLineGetOffsetForStringIndex(
                                set_line.get(),
                                high as isize,
                                null_mut(),
                            ),
                        )
                    };
                    line.links.push((
                        (a.min(b) + shift) as f32,
                        (a - b).abs() as f32,
                        link.clone(),
                    ));
                }
                for raw in set.runs(&set_line, shift, style)? {
                    runs.push((lines.len(), raw));
                }
            }
            lines.push(line);
            start = next;
        }
        // As on Windows, a text that ends with a break has an empty line after it.
        if set.units.last().is_none_or(|&u| newline(u)) {
            lines.push(empty());
        }
        Ok((lines, runs))
    }

    /// The font of the list that draws this run, or its picture.
    pub fn shown(&mut self, raw: &Raw, fonts: &mut Fonts) -> Result<Shown, Error> {
        if let Some(font) = embed(&raw.face.font, fonts) {
            return Ok(Shown::Font(font));
        }
        if let Some(substitute) = substitute(raw, fonts)? {
            return Ok(substitute);
        }
        Ok(self
            .picture(&raw.face)?
            .map_or(Shown::Nothing, Shown::Picture))
    }
}

impl Set {
    fn runs(&self, line: &Cf, shift: f64, style: Style) -> Result<Vec<Raw>, Error> {
        // SAFETY: a line; the array and its runs belong to it.
        let (array, count) = unsafe {
            let array = CTLineGetGlyphRuns(line.get());
            (array, CFArrayGetCount(array))
        };
        let mut out = Vec::new();
        for i in 0..count {
            // SAFETY: an index below the count; the run is kept by a reference of its own.
            let run =
                unsafe { cf::retained(CFArrayGetValueAtIndex(array, i)) }.ok_or_else(failed)?;
            // SAFETY: a run.
            let (glyph_count, range, status, font) = unsafe {
                (
                    CTRunGetGlyphCount(run.get()).max(0) as usize,
                    CTRunGetStringRange(run.get()),
                    CTRunGetStatus(run.get()),
                    cf::retained(CFDictionaryGetValue(
                        CTRunGetAttributes(run.get()),
                        kCTFontAttributeName,
                    )),
                )
            };
            let font = font.ok_or_else(failed)?;
            let mut glyphs = vec![0u16; glyph_count];
            let mut positions = vec![Point::default(); glyph_count];
            let mut indices = vec![0isize; glyph_count];
            // SAFETY: each buffer holds one value for each glyph, which the range of all asks for.
            unsafe {
                CTRunGetGlyphs(run.get(), ALL, glyphs.as_mut_ptr());
                CTRunGetPositions(run.get(), ALL, positions.as_mut_ptr());
                CTRunGetStringIndices(run.get(), ALL, indices.as_mut_ptr());
            }
            let start = (range.location.max(0) as usize).min(self.units.len());
            let end = (start + range.length.max(0) as usize).min(self.units.len());
            let text = String::from_utf16_lossy(&self.units[start..end]);
            let mut at = start;
            let one_to_one = indices.len() == text.chars().count()
                && text.chars().zip(&indices).all(|(c, &index)| {
                    let same = index as usize == at;
                    at += c.len_utf16();
                    same
                });
            // SAFETY: a run, and no interest in the other measures.
            let total = unsafe {
                CTRunGetTypographicBounds(run.get(), ALL, null_mut(), null_mut(), null_mut())
            };
            let left = positions.iter().map(|p| p.x).fold(f64::MAX, f64::min);
            let left = if glyphs.is_empty() { 0.0 } else { left } + shift;
            let rtl = status & 1 != 0;
            // What the span asks for and the font found does not have is made by hand.
            let &(_, bold, italic) = self
                .spans
                .iter()
                .find(|s| start < s.0)
                .unwrap_or(&(0, style.bold, false));
            // SAFETY: a font.
            let traits = unsafe { CTFontGetSymbolicTraits(font.get()) };
            // 0xFFFF is no glyph at all.
            let kept: Vec<(u16, f32, f32)> = glyphs
                .iter()
                .zip(&positions)
                .filter(|&(&g, _)| g != 0xFFFF)
                .map(|(&g, p)| (g, (p.x + shift) as f32, p.y as f32))
                .collect();
            out.push(Raw {
                size: style.size,
                origin: if rtl { left + total } else { left } as f32,
                total: total as f32,
                one_to_one: one_to_one && kept.len() == glyphs.len(),
                glyphs: kept.iter().map(|k| k.0).collect(),
                xs: kept.iter().map(|k| k.1).collect(),
                ups: kept.iter().map(|k| k.2).collect(),
                text,
                rtl,
                start: start as u32,
                bold: bold && traits & BOLD == 0,
                slant: italic && traits & ITALIC == 0,
                face: Face { run, font, shift },
            });
        }
        Ok(out)
    }
}

/// The names of the tables of a font.
fn tables(font: &Cf) -> Vec<u32> {
    // SAFETY: a font; the array holds the four-letter names as plain numbers.
    unsafe {
        let Some(array) = Cf::owned(CTFontCopyAvailableTables(font.get(), 0)) else {
            return Vec::new();
        };
        (0..CFArrayGetCount(array.get()).min(1000))
            .map(|i| CFArrayGetValueAtIndex(array.get(), i) as usize as u32)
            .collect()
    }
}

/// A font file of one face, put together from its tables: macOS gives those, and most of its
/// fonts lie in collections.
fn file(font: &Cf, mut tags: Vec<u32>) -> Option<Vec<u8>> {
    tags.sort_unstable();
    let count = u16::try_from(tags.len()).ok()?;
    let cff = tags.contains(&u32::from_be_bytes(*b"CFF "));
    let version = if cff { *b"OTTO" } else { [0, 1, 0, 0] };
    let mut head = version.to_vec();
    head.extend(count.to_be_bytes());
    head.extend([0; 6]);
    let mut body = Vec::new();
    let start = 12 + 16 * tags.len();
    for tag in tags {
        // SAFETY: a font and the name of one of its tables; the data is a copy owned here.
        let data = Cf::owned(unsafe { CTFontCopyTable(font.get(), tag, 0) })?;
        let data = cf::bytes(&data);
        if (start + body.len() + data.len()) as u64 > MAX_FONT {
            return None;
        }
        head.extend(tag.to_be_bytes());
        head.extend([0; 4]);
        head.extend(((start + body.len()) as u32).to_be_bytes());
        head.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    head.extend(body);
    Some(head)
}

fn name_of(font: &Cf) -> String {
    // SAFETY: a font; the name is a copy owned here.
    let name = Cf::owned(unsafe { CTFontCopyPostScriptName(font.get()) });
    name.map_or_else(String::new, |n| cf::text(n.get()))
}

/// The font of the list, if this face has outlines that may be embedded.
fn embed(font: &Cf, fonts: &mut Fonts) -> Option<usize> {
    let tags = tables(font);
    let has = |tag: &[u8; 4]| tags.contains(&u32::from_be_bytes(*tag));
    // A font of coloured pictures has empty outlines, which would embed and show nothing.
    if has(b"sbix") || has(b"CBDT") || !(has(b"glyf") || has(b"CFF ")) {
        return None;
    }
    fonts.add(name_of(font).into_bytes(), 0, |_| file(font, tags))
}

/// The spare font's glyphs, where one for each character shows the same: Chinese, Japanese and
/// Korean, whose own system fonts have outlines that cannot be embedded.
fn substitute(raw: &Raw, fonts: &mut Fonts) -> Result<Option<Shown>, Error> {
    let simple = |c: char| matches!(u32::from(c), 0x20 | 0x2E80..=0x9FFF | 0xAC00..=0xD7A3 | 0xFF00..=0xFFEF);
    if !raw.text.chars().all(simple) {
        return Ok(None);
    }
    let name = cf::string(SPARE).ok_or_else(failed)?;
    // SAFETY: a name and a size; no matrix.
    let spare = Cf::owned(unsafe { CTFontCreateWithName(name.get(), f64::from(raw.size), null()) })
        .ok_or_else(failed)?;
    if name_of(&spare) != SPARE {
        return Ok(None);
    }
    let units: Vec<u16> = raw.text.encode_utf16().collect();
    let mut glyphs = vec![0u16; units.len()];
    // SAFETY: both arrays have the given length.
    let all = unsafe {
        CTFontGetGlyphsForCharacters(
            spare.get(),
            units.as_ptr(),
            glyphs.as_mut_ptr(),
            units.len() as isize,
        )
    };
    Ok(all
        .then(|| embed(&spare, fonts))
        .flatten()
        .map(|font| Shown::Substitute(font, glyphs)))
}

impl System {
    /// The run as the system draws it. The same run is drawn once, and the pixels are counted
    /// before they are made.
    fn picture(&mut self, face: &Face) -> Result<Option<Bitmap>, Error> {
        let run = face.run.get();
        let (mut ascent, mut descent) = (0.0, 0.0);
        // SAFETY: a run and places for its measures.
        let (width, count) = unsafe {
            (
                CTRunGetTypographicBounds(run, ALL, &mut ascent, &mut descent, null_mut()),
                CTRunGetGlyphCount(run).max(0) as usize,
            )
        };
        let mut positions = vec![Point::default(); count];
        // SAFETY: one place for each glyph.
        unsafe { CTRunGetPositions(run, ALL, positions.as_mut_ptr()) };
        let Some(first) = positions.first().copied() else {
            return Ok(None);
        };
        let left = positions.iter().map(|p| p.x).fold(first.x, f64::min);
        // A point of room on each side for what reaches past its box.
        let (wide, tall) = (width + 2.0, ascent + descent + 2.0);
        if !(wide > 0.0 && tall > 0.0) {
            return Ok(None);
        }
        let scale = SHARP.min((MAX_RUN_PIXELS / (wide * tall)).sqrt());
        let (w, h) = (
            (wide * scale).ceil() as usize,
            (tall * scale).ceil() as usize,
        );
        if w == 0 || h == 0 || w.saturating_mul(h) > 2 * MAX_RUN_PIXELS as usize {
            return Ok(None);
        }
        let mut glyphs = vec![0u16; count];
        // SAFETY: one place for each glyph, and the run's font, which `face` holds.
        let size = unsafe {
            CTRunGetGlyphs(run, ALL, glyphs.as_mut_ptr());
            CTFontGetSize(face.font.get())
        };
        let key: Key = (
            name_of(&face.font),
            (size as f32).to_bits(),
            glyphs
                .iter()
                .zip(&positions)
                .map(|(&g, p)| (g, ((p.x - left) * 100.0) as i32))
                .collect(),
        );
        let place = |image: Rc<Image>| Bitmap {
            x: (left + face.shift - 1.0) as f32,
            up: (first.y - descent - 1.0) as f32,
            size: ((w as f64 / scale) as f32, (h as f64 / scale) as f32),
            image,
        };
        if let Some(image) = self.drawn.get(&key) {
            return Ok(Some(place(image.clone())));
        }
        self.pixels += (w * h) as u64;
        if self.pixels > self.most {
            return Err(Error::new("The document has too many pictures for a PDF"));
        }
        let mut rgba = vec![0u8; w * h * 4];
        {
            // SAFETY: a named colour space of the system.
            let space = Cf::owned(unsafe { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) })
                .ok_or_else(failed)?;
            // SAFETY: the buffer holds `h` rows of `w * 4` bytes and outlives the context.
            let context = Cf::owned(unsafe {
                CGBitmapContextCreate(rgba.as_mut_ptr(), w, h, 8, w * 4, space.get(), DRAWN)
            })
            .ok_or_else(failed)?;
            // SAFETY: a context and a run that are both alive.
            unsafe {
                CGContextScaleCTM(context.get(), scale, scale);
                CGContextSetTextPosition(context.get(), 1.0 - left, descent + 1.0);
                CTRunDraw(run, context.get(), ALL);
            }
        }
        for p in rgba.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        let image = Rc::new(Image {
            w: w as u32,
            h: h as u32,
            rgba: RefCell::new(rgba),
            object: Cell::new(None),
        });
        self.drawn.insert(key, image.clone());
        Ok(Some(place(image)))
    }
}
