//! The DirectWrite side of `shape`: line breaks, font fallback, right-to-left and complex
//! scripts come from Windows.

use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::DirectWrite::*;
use windows_core::{BOOL, IUnknown, Ref, Result, implement, w};

use super::super::super::doc::Span;
use super::super::font::{Fonts, MAX_FONT};
use super::{Line, Raw, Shown, Style, right_to_left};
use crate::Error;

pub type Failure = windows_core::Error;
pub type Face = IDWriteFontFace;

/// Wider than any line: the width of a layout that must not wrap.
const UNBOUNDED: f32 = 1_000_000.0;

/// What `DrawGlyphRun` gets, copied.
struct Drawn {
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
struct Sink(Arc<Mutex<Vec<Drawn>>>);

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
            self.0.lock().expect("one thread").push(Drawn {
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

pub fn report(_: Failure) -> Error {
    Error::new("Windows could not lay out the text")
}

pub struct System {
    factory: IDWriteFactory,
    /// Used where a face may not be embedded.
    spare: Option<(IDWriteFontFace, usize)>,
}

impl System {
    pub fn new() -> Result<System> {
        // SAFETY: a plain creation call.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(System {
            factory,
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

    /// Nothing is drawn as a picture here.
    pub fn drawn(&self) -> u64 {
        0
    }

    /// The narrowest width without a broken word, and the width without any wrapping.
    pub fn widths(&self, spans: &[Span], style: Style) -> Result<(f32, f32)> {
        let layout = self.layout(spans, style, UNBOUNDED)?;
        // SAFETY: plain getters into a local structure.
        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout.DetermineMinWidth()?, metrics.width))
        }
    }

    /// The lines of one piece, and their glyph runs with the line each is on. `links` are UTF-16
    /// start, length and address.
    pub fn piece(
        &mut self,
        spans: &[Span],
        style: Style,
        width: f32,
        links: &[(u32, u32, String)],
    ) -> Result<(Vec<Line>, Vec<(usize, Raw)>)> {
        let layout = self.layout(spans, style, width)?;
        let drawn = Arc::new(Mutex::new(Vec::new()));
        let sink: IDWriteTextRenderer = Sink(drawn.clone()).into();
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
                ..Line::default()
            });
        }
        if lines.is_empty() {
            return Ok((lines, Vec::new()));
        }
        let last = lines.len() - 1;
        let drawn = std::mem::take(&mut *drawn.lock().expect("one thread"));
        let runs = drawn
            .into_iter()
            .map(|run| {
                let line = ends.partition_point(|&e| e <= run.start).min(last);
                (line, raw(run))
            })
            .collect();
        for (start, length, link) in links {
            let mut areas = [DWRITE_HIT_TEST_METRICS::default(); 64];
            let mut count = 0;
            // SAFETY: the buffer's length goes with it. A link over more areas than it holds
            // gets none.
            let found = unsafe {
                layout.HitTestTextRange(*start, *length, 0.0, 0.0, Some(&mut areas), &mut count)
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
        Ok((lines, runs))
    }

    fn spare(&mut self, fonts: &mut Fonts) -> Result<Option<(IDWriteFontFace, usize)>> {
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
                self.spare = add(fonts, &face).map(|font| (face, font));
            }
        }
        Ok(self.spare.clone())
    }

    /// The font of the list that draws this run.
    pub fn shown(&mut self, run: &Raw, fonts: &mut Fonts) -> Result<Shown> {
        if let Some(font) = add(fonts, &run.face) {
            return Ok(Shown::Font(font));
        }
        // The spare font's glyphs, one for each character.
        let Some((face, font)) = self.spare(fonts)? else {
            return Ok(Shown::Nothing);
        };
        let points: Vec<u32> = run.text.chars().map(u32::from).collect();
        let mut glyphs = vec![0u16; points.len()];
        // SAFETY: both arrays have the given length.
        unsafe {
            face.GetGlyphIndices(points.as_ptr(), points.len() as u32, glyphs.as_mut_ptr())?;
        }
        Ok(Shown::Substitute(font, glyphs))
    }
}

fn raw(run: Drawn) -> Raw {
    // SAFETY: a plain getter.
    let simulations = unsafe { run.face.GetSimulations() };
    let mut pen = 0.0;
    let (xs, ups) = (0..run.glyphs.len())
        .map(|i| {
            let advance = run.advances.get(i).copied().unwrap_or(0.0);
            let (along, up) = run.offsets.get(i).copied().unwrap_or((0.0, 0.0));
            let x = if run.rtl {
                run.x - pen - advance - along
            } else {
                run.x + pen + along
            };
            pen += advance;
            (x, up)
        })
        .unzip();
    let one_to_one = run.clusters.len() == run.glyphs.len()
        && run
            .clusters
            .iter()
            .enumerate()
            .all(|(i, &c)| usize::from(c) == i);
    Raw {
        size: run.size,
        origin: run.x,
        total: run.advances.iter().sum(),
        glyphs: run.glyphs,
        xs,
        ups,
        text: run.text,
        one_to_one,
        rtl: run.rtl,
        start: run.start,
        bold: simulations.0 & DWRITE_FONT_SIMULATIONS_BOLD.0 != 0,
        slant: simulations.0 & DWRITE_FONT_SIMULATIONS_OBLIQUE.0 != 0,
        face: run.face,
    }
}

/// The reference key of a face's file, and the file itself.
fn file_of(face: &IDWriteFontFace) -> windows_core::Result<(Vec<u8>, IDWriteFontFile)> {
    let mut count = 0;
    // SAFETY: the first call only counts; the second gets an array of that length, and the key
    // points into the file object, which lives past the copy.
    unsafe {
        face.GetFiles(&mut count, None)?;
        let mut files: Vec<Option<IDWriteFontFile>> = vec![None; count.max(1) as usize];
        face.GetFiles(&mut count, Some(files.as_mut_ptr()))?;
        let file = files
            .swap_remove(0)
            .ok_or_else(windows_core::Error::empty)?;
        let mut key = std::ptr::null_mut();
        let mut size = 0;
        file.GetReferenceKey(&mut key, &mut size)?;
        let key = std::slice::from_raw_parts(key.cast::<u8>(), size as usize).to_vec();
        Ok((key, file))
    }
}

fn bytes_of(key: &[u8], file: &IDWriteFontFile) -> windows_core::Result<Vec<u8>> {
    // SAFETY: the fragment is as long as asked for and is released after it was copied.
    unsafe {
        let stream = file
            .GetLoader()?
            .CreateStreamFromKey(key.as_ptr().cast(), key.len() as u32)?;
        let size = stream.GetFileSize()?;
        if size > MAX_FONT {
            return Err(windows_core::Error::empty());
        }
        let mut start = std::ptr::null_mut();
        let mut context = std::ptr::null_mut();
        stream.ReadFileFragment(&mut start, 0, size, &mut context)?;
        let bytes = std::slice::from_raw_parts(start.cast::<u8>(), size as usize).to_vec();
        stream.ReleaseFileFragment(context);
        Ok(bytes)
    }
}

/// The font of the list for a face; none if the face may not or cannot be embedded.
fn add(fonts: &mut Fonts, face: &IDWriteFontFace) -> Option<usize> {
    let (key, file) = file_of(face).ok()?;
    // SAFETY: a plain getter.
    let index = unsafe { face.GetIndex() };
    fonts.add(key, index, |key| bytes_of(key, &file).ok())
}
