//! Text into lines of glyphs. The system breaks the lines, picks the fonts and shapes the
//! scripts (`shape/dwrite.rs` on Windows, `shape/coretext.rs` on macOS, and on Linux, which has
//! no such engine, `shape/harfrust.rs`); what a run of glyphs
//! means for the PDF is decided here, once.

#[cfg_attr(windows, path = "shape/dwrite.rs")]
#[cfg_attr(target_os = "macos", path = "shape/coretext.rs")]
#[cfg_attr(all(unix, not(target_os = "macos")), path = "shape/harfrust.rs")]
mod system;

#[cfg(all(unix, not(target_os = "macos")))]
pub use system::unavailable;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::super::doc::{Span, safe_link};
use super::font::Fonts;
use crate::Error;

/// Longer paragraphs are shaped in pieces, so one layout stays small.
const PIECE: usize = 8_000;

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
    /// Drawn in place of glyphs, where the font cannot be embedded.
    pub picture: Option<Bitmap>,
    start: u32,
}

#[derive(Default)]
pub struct Line {
    pub height: f32,
    pub baseline: f32,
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

/// A run as a picture: `size` in points, its lower left corner `x` from the left edge of the
/// layout and `up` from the baseline.
pub struct Bitmap {
    pub x: f32,
    pub up: f32,
    pub size: (f32, f32),
    pub image: Rc<Image>,
}

/// The pixels of a drawn run, shared by every place that shows the same.
pub struct Image {
    pub w: u32,
    pub h: u32,
    /// Straight RGBA; emptied when written.
    pub rgba: RefCell<Vec<u8>>,
    /// The object of the PDF, once written.
    pub object: Cell<Option<usize>>,
}

/// A run as the system shaped it.
struct Raw {
    face: system::Face,
    size: f32,
    /// Where the run begins (its right end when right to left) and how wide it is.
    origin: f32,
    total: f32,
    glyphs: Vec<u16>,
    xs: Vec<f32>,
    ups: Vec<f32>,
    text: String,
    /// Every UTF-16 unit of the text has the glyph of the same number.
    one_to_one: bool,
    rtl: bool,
    /// Where the text begins, in UTF-16 units.
    start: u32,
    /// To be made bold or slanted by hand.
    bold: bool,
    slant: bool,
}

/// The lines of a piece, and its runs with the line each is on.
type Shaped = (Vec<Line>, Vec<(usize, Raw)>);

/// How a run is drawn.
enum Shown {
    /// With its own glyphs, from this font of the list.
    Font(usize),
    /// With another font's glyphs, one for each character, spread over the run's width.
    #[cfg_attr(all(unix, not(target_os = "macos")), allow(dead_code))]
    Substitute(usize, Vec<u16>),
    #[cfg_attr(windows, allow(dead_code))]
    Picture(Bitmap),
    Nothing,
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
                let mut before = rest[..end].char_indices();
                match before.rfind(|(_, c)| c.is_whitespace()) {
                    Some((i, c)) => i + c.len_utf8(),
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
    system: system::System,
    pub fonts: Fonts,
}

impl Shaper {
    pub fn new() -> Result<Shaper, system::Failure> {
        Ok(Shaper {
            system: system::System::new()?,
            fonts: Fonts::default(),
        })
    }

    /// Pixels of the runs drawn as pictures.
    pub fn drawn(&self) -> u64 {
        self.system.drawn()
    }

    /// The narrowest width without a broken word, and the width without any wrapping.
    pub fn widths(&self, spans: &[Span], style: Style) -> Result<(f32, f32), system::Failure> {
        let short: Vec<Span> = pieces(spans).swap_remove(0);
        self.system.widths(&short, style)
    }

    pub fn lines(
        &mut self,
        spans: &[Span],
        style: Style,
        width: f32,
        check: &dyn Fn() -> Result<(), Error>,
    ) -> Result<Vec<Line>, Error> {
        let mut all = Vec::new();
        for piece in pieces(spans) {
            check()?;
            let (mut lines, runs) = self
                .system
                .piece(&piece, style, width, &links(&piece))
                .map_err(system::report)?;
            for (line, raw) in runs {
                check()?;
                if let Some(run) = self.run(raw).map_err(system::report)? {
                    lines[line].runs.push(run);
                }
            }
            for line in &mut lines {
                line.runs.sort_by_key(|r| r.start);
            }
            all.extend(lines);
        }
        Ok(all)
    }

    fn run(&mut self, mut raw: Raw) -> Result<Option<Run>, system::Failure> {
        let font = match self.system.shown(&raw, &mut self.fonts)? {
            Shown::Font(font) => font,
            Shown::Substitute(font, glyphs) => {
                let step = raw.total / glyphs.len().max(1) as f32;
                raw.xs = (0..glyphs.len())
                    .map(|i| {
                        if raw.rtl {
                            raw.origin - step * (i + 1) as f32
                        } else {
                            raw.origin + step * i as f32
                        }
                    })
                    .collect();
                raw.ups = vec![0.0; glyphs.len()];
                raw.one_to_one = false;
                raw.glyphs = glyphs;
                font
            }
            Shown::Picture(picture) => {
                return Ok(Some(Run {
                    font: 0,
                    size: raw.size,
                    glyphs: Vec::new(),
                    actual: Some(raw.text),
                    bold: false,
                    slant: false,
                    picture: Some(picture),
                    start: raw.start,
                }));
            }
            Shown::Nothing => return Ok(None),
        };
        let used = &mut self.fonts.list[font];
        let glyphs: Vec<Glyph> = raw
            .glyphs
            .iter()
            .zip(raw.xs.iter().zip(&raw.ups))
            .map(|(&old, (&x, &up))| Glyph {
                id: used.glyph(old),
                x,
                up,
            })
            .collect();
        // Glyphs read back as the text only if each stands for one character, in order.
        let mut plain = !raw.rtl && raw.one_to_one && raw.text.chars().count() == glyphs.len();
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
            bold: raw.bold,
            slant: raw.slant,
            picture: None,
            start: raw.start,
        }))
    }
}

/// The link areas asked for: UTF-16 start, length and address.
fn links(spans: &[Span]) -> Vec<(u32, u32, String)> {
    let mut at = 0;
    let mut out = Vec::new();
    for span in spans {
        let length = span.text.encode_utf16().count() as u32;
        if let Some(link) = span.link.as_deref().and_then(safe_link)
            && !link.starts_with('#')
        {
            out.push((at, length, link));
        }
        at += length;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::doc::plain;

    const BODY: Style = Style {
        size: 10.5,
        bold: false,
        trailing: false,
    };

    fn go_on() -> Result<(), Error> {
        Ok(())
    }

    fn lines(shaper: &mut Shaper, text: &str) -> Result<Vec<Line>, Error> {
        shaper.lines(&plain(text), BODY, 200.0, &go_on)
    }

    /// Text whose length a decoder or a layout could count otherwise than we do.
    #[test]
    fn odd_text_is_laid_out() {
        let mut shaper = Shaper::new().expect("shaper");
        for text in [
            "\u{feff}start",
            "mid\u{feff}dle",
            "\u{feff}",
            "a\ttab\tb",
            "ends with a pair \u{1F600}",
            "\u{feff}\t\u{1F600}",
            "",
        ] {
            assert!(lines(&mut shaper, text).is_ok(), "{text:?}");
        }
    }

    #[test]
    fn a_long_text_is_cut_after_a_space_of_several_bytes() {
        for space in ['\u{a0}', '\u{3000}'] {
            let text = format!("{}{space}{}", "a".repeat(PIECE - 2), "b".repeat(9));
            let span = Span {
                text: text.clone(),
                bold: false,
                italic: false,
                link: None,
            };
            let cut = pieces(&[span]);
            assert_eq!(cut.len(), 2);
            let joined: String = cut.iter().flatten().map(|s| s.text.as_str()).collect();
            assert_eq!(joined, text);
        }
    }

    #[test]
    fn a_cancelled_job_stops_between_pieces() {
        let mut shaper = Shaper::new().expect("shaper");
        let stop = || Err(Error::new("Conversion cancelled"));
        let made = shaper.lines(&plain("words"), BODY, 200.0, &stop);
        assert!(made.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn drawn_runs_are_shared_and_stay_inside_their_budget() {
        let mut shaper = Shaper::new().expect("shaper");
        let text = "a \u{1F600} b\n".repeat(2_000);
        let made = lines(&mut shaper, &text).expect("lines");
        let images: Vec<_> = made
            .iter()
            .flat_map(|l| &l.runs)
            .filter_map(|r| r.picture.as_ref().map(|p| Rc::as_ptr(&p.image)))
            .collect();
        assert!(images.len() >= 2_000);
        assert!(images.iter().all(|&i| i == images[0]));
        let one = shaper.drawn();
        assert!(one > 0 && one < 100_000, "{one}");

        shaper.system.most = one;
        let other = lines(&mut shaper, "\u{1F680}");
        assert!(other.err().is_some_and(|e| e.0.contains("too many")));
    }
}
