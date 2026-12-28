//! Text into lines of glyphs by DirectWrite: line breaks, font fallback, right-to-left and
//! complex scripts come from Windows.

use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::DirectWrite::*;
use windows_core::{BOOL, IUnknown, Ref, Result, implement, w};

use super::super::doc::{Span, safe_link};
use super::font::Fonts;

/// Longer paragraphs are shaped in pieces, so one layout stays small.
const PIECE: usize = 8_000;
/// Wider than any line: the width of a layout that must not wrap.
const UNBOUNDED: f32 = 1_000_000.0;

pub struct Glyph {
    pub id: u16,
    /// From the left edge of the layout.
    pub x: f32,
    /// Above the baseline.
    pub up: f32,
}

pub struct Run {
    pub font: usize,
    pub size: f32,
    pub glyphs: Vec<Glyph>,
    /// The text, where the glyphs alone would not read back as it.
    pub actual: Option<String>,
    pub bold: bool,
    pub slant: bool,
    start: u32,
}

#[derive(Default)]
pub struct Line {
    pub height: f32,
    pub baseline: f32,
    pub width: f32,
    /// In logical order.
    pub runs: Vec<Run>,
    /// Link areas: x, width, address. Each covers the line's height.
    pub links: Vec<(f32, f32, String)>,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub bold: bool,
    /// To the end of the line, for numbers of a sheet.
    pub trailing: bool,
}

/// What `DrawGlyphRun` gets, copied.
struct Raw {
    face: IDWriteFontFace,
    size: f32,
    x: f32,
    glyphs: Vec<u16>,
    advances: Vec<f32>,
    offsets: Vec<(f32, f32)>,
    text: String,
    /// For each UTF-16 unit of the text, its first glyph.
    clusters: Vec<u16>,
    start: u32,
    rtl: bool,
}

#[implement(IDWriteTextRenderer)]
struct Sink(Arc<Mutex<Vec<Raw>>>);

impl IDWritePixelSnapping_Impl for Sink_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(
        &self,
        _: *const core::ffi::c_void,
        transform: *mut DWRITE_MATRIX,
    ) -> Result<()> {
        // SAFETY: DirectWrite gives a matrix to fill.
        unsafe {
            transform.write(DWRITE_MATRIX {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: 1.0,
                dx: 0.0,
                dy: 0.0,
            });
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}

/// `count` values at `from`, which may be null.
///
/// # Safety
/// `from` is null or points at `count` values.
unsafe fn copy<T: Copy>(from: *const T, count: usize) -> Vec<T> {
    if from.is_null() {
        Vec::new()
    } else {
        // SAFETY: as the caller promises.
        unsafe { std::slice::from_raw_parts(from, count) }.to_vec()
    }
}

impl IDWriteTextRenderer_Impl for Sink_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const core::ffi::c_void,
        x: f32,
        _: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        description: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: both structures and their arrays are valid during this call, with the lengths
        // they state.
        unsafe {
            let (Some(run), Some(text)) = (run.as_ref(), description.as_ref()) else {
                return Ok(());
            };
            let Some(face) = (*run.fontFace).clone() else {
                return Ok(());
            };
            let count = run.glyphCount as usize;
            let units = copy(text.string.0, text.stringLength as usize);
            self.0.lock().expect("one thread").push(Raw {
                face,
                size: run.fontEmSize,
                x,
                glyphs: copy(run.glyphIndices, count),
                advances: copy(run.glyphAdvances, count),
                offsets: copy(run.glyphOffsets, count)
                    .iter()
                    .map(|o| (o.advanceOffset, o.ascenderOffset))
                    .collect(),
                text: String::from_utf16_lossy(&units),
                clusters: copy(text.clusterMap, text.stringLength as usize),
                start: text.textPosition,
                rtl: run.bidiLevel % 2 == 1,
            });
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const core::ffi::c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

/// True if the first letter with a direction is Hebrew, Arabic or another right-to-left one.
pub fn right_to_left(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF))
}

/// Cuts very long text at white space into pieces of at most `PIECE` characters.
fn pieces(spans: &[Span]) -> Vec<Vec<Span>> {
    let mut out = vec![Vec::new()];
    let mut used = 0;
    for span in spans {
        let text: String = span
            .text
            .chars()
            .map(|c| {
                if c < ' ' && c != '\n' && c != '\t' {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let room = PIECE - used;
            let end = rest.char_indices().nth(room).map_or(rest.len(), |(i, _)| i);
            let cut = if end == rest.len() {
                end
            } else {
                match rest[..end].rfind(char::is_whitespace) {
                    Some(i) => i + 1,
                    None => end,
                }
            };
            if cut > 0 {
                out.last_mut().expect("one piece").push(Span {
                    text: rest[..cut].to_string(),
                    ..span.clone()
                });
                used += rest[..cut].chars().count();
            }
            rest = &rest[cut..];
            if !rest.is_empty() {
                out.push(Vec::new());
                used = 0;
            }
        }
    }
    out
}

pub struct Shaper {
    factory: IDWriteFactory,
    pub fonts: Fonts,
    /// Used where a face may not be embedded.
    spare: Option<(IDWriteFontFace, usize)>,
}

impl Shaper {
    pub fn new() -> Result<Shaper> {
        // SAFETY: a plain creation call.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Shaper {
            factory,
            fonts: Fonts::default(),
            spare: None,
        })
    }

    fn layout(&self, spans: &[Span], style: Style, width: f32) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = spans.iter().flat_map(|s| s.text.encode_utf16()).collect();
        let weight = if style.bold {
            DWRITE_FONT_WEIGHT_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        // SAFETY: plain DirectWrite calls with a slice and ranges inside it.
        unsafe {
            let format = self.factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                w!(""),
            )?;
            let layout = self
                .factory
                .CreateTextLayout(&text, &format, width, UNBOUNDED)?;
            if width < UNBOUNDED {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            }
            if right_to_left(&String::from_utf16_lossy(&text)) {
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            if style.trailing {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            let mut at = 0;
            for span in spans {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: at,
                    length: span.text.encode_utf16().count() as u32,
                };
                if span.bold {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
                }
                if span.italic {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
                at += range.length;
            }
            Ok(layout)
        }
    }

    /// The narrowest width without a broken word, and the width without any wrapping.
    pub fn widths(&self, spans: &[Span], style: Style) -> Result<(f32, f32)> {
        let short: Vec<Span> = pieces(spans).swap_remove(0);
        let layout = self.layout(&short, style, UNBOUNDED)?;
        // SAFETY: plain getters into a local structure.
        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout.DetermineMinWidth()?, metrics.width))
        }
    }

    pub fn lines(&mut self, spans: &[Span], style: Style, width: f32) -> Result<Vec<Line>> {
        let mut all = Vec::new();
        for piece in pieces(spans) {
            all.extend(self.piece(&piece, style, width)?);
        }
        Ok(all)
    }

    fn piece(&mut self, spans: &[Span], style: Style, width: f32) -> Result<Vec<Line>> {
        let layout = self.layout(spans, style, width)?;
        let raw = Arc::new(Mutex::new(Vec::new()));
        let sink: IDWriteTextRenderer = Sink(raw.clone()).into();
        let mut metrics;
        // SAFETY: the first call only counts; the second has room for that many.
        unsafe {
            layout.Draw(None, &sink, 0.0, 0.0)?;
            let mut count = 0;
            let _ = layout.GetLineMetrics(None, &mut count);
            metrics = vec![DWRITE_LINE_METRICS::default(); count as usize];
            layout.GetLineMetrics(Some(&mut metrics), &mut count)?;
        }
        let mut lines = Vec::with_capacity(metrics.len());
        let mut ends = Vec::with_capacity(metrics.len());
        let mut end = 0;
        for m in &metrics {
            end += m.length;
            ends.push(end);
            lines.push(Line {
                height: m.height,
                baseline: m.baseline,
                width,
                ..Line::default()
            });
        }
        if lines.is_empty() {
            return Ok(lines);
        }
        let last = lines.len() - 1;
        let raw = std::mem::take(&mut *raw.lock().expect("one thread"));
        for run in raw {
            let line = ends.partition_point(|&e| e <= run.start).min(last);
            if let Some(run) = self.run(run)? {
                lines[line].runs.push(run);
            }
        }
        for line in &mut lines {
            line.runs.sort_by_key(|r| r.start);
        }
        self.links(&layout, spans, &mut lines)?;
        Ok(lines)
    }

    fn links(&self, layout: &IDWriteTextLayout, spans: &[Span], lines: &mut [Line]) -> Result<()> {
        let mut at = 0;
        for span in spans {
            let length = span.text.encode_utf16().count() as u32;
            let start = at;
            at += length;
            let Some(link) = span.link.as_deref().and_then(safe_link) else {
                continue;
            };
            if link.starts_with('#') {
                continue;
            }
            let mut areas = [DWRITE_HIT_TEST_METRICS::default(); 64];
            let mut count = 0;
            // SAFETY: the buffer's length goes with it. A link over more areas than it holds
            // gets none.
            let found = unsafe {
                layout.HitTestTextRange(start, length, 0.0, 0.0, Some(&mut areas), &mut count)
            };
            if found.is_err() {
                continue;
            }
            for area in areas.iter().take(count as usize) {
                let middle = area.top + area.height / 2.0;
                let mut top = 0.0;
                for line in lines.iter_mut() {
                    top += line.height;
                    if middle < top {
                        line.links.push((area.left, area.width, link.clone()));
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    fn spare(&mut self) -> Result<Option<(IDWriteFontFace, usize)>> {
        if self.spare.is_none() {
            // SAFETY: plain lookups with out values that live here.
            unsafe {
                let mut collection = None;
                self.factory
                    .GetSystemFontCollection(&mut collection, false)?;
                let Some(collection) = collection else {
                    return Ok(None);
                };
                let (mut index, mut found) = (0, BOOL::default());
                collection.FindFamilyName(w!("Arial"), &mut index, &mut found)?;
                if !found.as_bool() {
                    return Ok(None);
                }
                let face = collection
                    .GetFontFamily(index)?
                    .GetFirstMatchingFont(
                        DWRITE_FONT_WEIGHT_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                    )?
                    .CreateFontFace()?;
                self.spare = self.fonts.of(&face).map(|font| (face, font));
            }
        }
        Ok(self.spare.clone())
    }

    fn run(&mut self, mut raw: Raw) -> Result<Option<Run>> {
        // SAFETY: a plain getter.
        let simulations = unsafe { raw.face.GetSimulations() };
        let font = match self.fonts.of(&raw.face) {
            Some(font) => font,
            None => {
                // The spare font's glyphs, one for each character, from where the run begins.
                let Some((face, font)) = self.spare()? else {
                    return Ok(None);
                };
                let points: Vec<u32> = raw.text.chars().map(u32::from).collect();
                let mut glyphs = vec![0u16; points.len()];
                // SAFETY: both arrays have the given length.
                unsafe {
                    face.GetGlyphIndices(
                        points.as_ptr(),
                        points.len() as u32,
                        glyphs.as_mut_ptr(),
                    )?;
                }
                let total: f32 = raw.advances.iter().sum();
                raw.advances = vec![total / points.len().max(1) as f32; points.len()];
                raw.offsets = Vec::new();
                raw.clusters = Vec::new();
                raw.glyphs = glyphs;
                font
            }
        };
        let used = &mut self.fonts.list[font];
        let mut pen = 0.0;
        let glyphs: Vec<Glyph> = raw
            .glyphs
            .iter()
            .enumerate()
            .map(|(i, &old)| {
                let advance = raw.advances.get(i).copied().unwrap_or(0.0);
                let (along, up) = raw.offsets.get(i).copied().unwrap_or((0.0, 0.0));
                let x = if raw.rtl {
                    raw.x - pen - advance - along
                } else {
                    raw.x + pen + along
                };
                pen += advance;
                Glyph {
                    id: used.glyph(old),
                    x,
                    up,
                }
            })
            .collect();
        // Glyphs read back as the text only if each stands for one character, in order.
        let mut plain = !raw.rtl
            && raw.clusters.len() == glyphs.len()
            && raw
                .clusters
                .iter()
                .enumerate()
                .all(|(i, &c)| usize::from(c) == i)
            && raw.text.chars().count() == glyphs.len();
        for (glyph, c) in glyphs.iter().zip(raw.text.chars()) {
            let mut bytes = [0; 4];
            let read = used.reads_as(glyph.id, c.encode_utf8(&mut bytes));
            plain &= read;
        }
        Ok(Some(Run {
            font,
            size: raw.size,
            glyphs,
            actual: (!plain).then_some(raw.text),
            bold: simulations.0 & DWRITE_FONT_SIMULATIONS_BOLD.0 != 0,
            slant: simulations.0 & DWRITE_FONT_SIMULATIONS_OBLIQUE.0 != 0,
            start: raw.start,
        }))
    }
}
