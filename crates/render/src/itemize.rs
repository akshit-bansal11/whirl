//! Which face draws each character, and the order the parts of a line are seen in. The wheel's
//! labels use it here; `whirl-convert` includes this file for the PDFs it writes on Linux.

use std::ops::Range;

use fontdb::ID;
use unicode_bidi::{BidiInfo, ParagraphInfo};
use unicode_script::{Script, UnicodeScript};

/// Where a character the main font lacks is looked for first, before every font there is.
pub(crate) const FALLBACKS: &[&str] = &[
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

/// Characters that are never looked for in another font: they go with their neighbour.
pub(crate) fn joins(c: char) -> bool {
    c.is_whitespace()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
        || c.script() == Script::Inherited
}

pub(crate) trait Faces {
    /// Whether `face` can draw `c`.
    fn covers(&mut self, face: ID, c: char) -> bool;
    /// Any face that can.
    fn fallback(&mut self, c: char) -> Option<ID>;
}

/// Each character's byte place, face and script. `primary` is the face asked for at a place.
pub(crate) fn itemize(
    text: &str,
    faces: &mut impl Faces,
    primary: impl Fn(usize) -> ID,
) -> Vec<(usize, ID, Script)> {
    let mut face = primary(0);
    let mut script = Script::Common;
    let mut chars = Vec::new();
    for (at, c) in text.char_indices() {
        if !joins(c) {
            let main = primary(at);
            face = if faces.covers(main, c) {
                main
            } else if faces.covers(face, c) {
                face
            } else {
                faces.fallback(c).unwrap_or(main)
            };
        }
        if !matches!(c.script(), Script::Common | Script::Inherited) {
            script = c.script();
        }
        chars.push((at, face, script));
    }
    chars
}

/// The parts of one line, each of one face and script, in the order they are seen: where it
/// begins and ends, its face, and whether it runs right to left. `cut` asks for a further break
/// between the characters at two places.
pub(crate) fn visual(
    text: &str,
    chars: &[(usize, ID, Script)],
    bidi: &BidiInfo,
    paragraph: &ParagraphInfo,
    line: Range<usize>,
    cut: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize, ID, bool)> {
    let mut out = Vec::new();
    let (levels, runs) = bidi.visual_runs(paragraph, line);
    for run in runs {
        let rtl = levels[run.start].is_rtl();
        let mut parts: Vec<(usize, usize, ID, Script, usize)> = Vec::new();
        let first = chars.partition_point(|c| c.0 < run.start);
        for &(at, face, script) in chars[first..].iter().take_while(|c| c.0 < run.end) {
            let end = at + text[at..].chars().next().map_or(0, char::len_utf8);
            match parts.last_mut() {
                Some(part) if part.2 == face && part.3 == script && !cut(part.4, at) => {
                    part.1 = end;
                    part.4 = at;
                }
                _ => parts.push((at, end, face, script, at)),
            }
        }
        if rtl {
            parts.reverse();
        }
        out.extend(parts.into_iter().map(|p| (p.0, p.1, p.2, rtl)));
    }
    out
}
