//! The fonts of one PDF: which glyphs are used, what they read as, and the embedded subsets.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use subsetter::GlyphRemapper;

use super::object::{Pdf, utf16_hex};

/// The largest font file that is read.
pub const MAX_FONT: u64 = 256 << 20;

fn be16(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2)
        .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

fn be32(data: &[u8], at: usize) -> usize {
    data.get(at..at + 4)
        .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Where a table of face `index` starts in a font file or collection.
pub fn table(data: &[u8], index: u32, tag: &[u8; 4]) -> Option<usize> {
    let base = if data.starts_with(b"ttcf") {
        be32(data, 12 + 4 * index as usize)
    } else {
        0
    };
    (0..usize::from(be16(data, base + 4)))
        .map(|i| base + 12 + 16 * i)
        .find(|&at| data.get(at..at + 4) == Some(tag.as_slice()))
        .map(|at| be32(data, at + 8))
}

/// The `fsType` of the OS/2 table allows a subset of the outlines to be embedded: not
/// restricted (2), not "no subsetting" (0x100), not "bitmaps only" (0x200).
pub fn may_embed(data: &[u8], index: u32) -> bool {
    let Some(os2) = table(data, index, b"OS/2") else {
        return true;
    };
    let flags = be16(data, os2 + 8);
    flags & 0x000F != 0x0002 && flags & 0x0300 == 0
}

pub struct Font {
    data: Rc<Vec<u8>>,
    index: u32,
    remapper: GlyphRemapper,
    /// New glyph id to the text it first stood for.
    unicode: BTreeMap<u16, String>,
    /// New glyph id to the glyph id in the file.
    old: Vec<u16>,
}

impl Font {
    fn units(&self) -> f32 {
        let head = table(&self.data, self.index, b"head").unwrap_or(0);
        f32::from(be16(&self.data, head + 18).max(16))
    }

    /// The width the font itself gives a glyph, in thousandths of the size.
    fn width_of_old(&self, glyph: u16) -> f32 {
        let d = &self.data;
        let (Some(hhea), Some(hmtx)) =
            (table(d, self.index, b"hhea"), table(d, self.index, b"hmtx"))
        else {
            return 0.0;
        };
        let last = be16(d, hhea + 34).saturating_sub(1);
        let units = f32::from(be16(d, hmtx + 4 * usize::from(glyph.min(last))));
        (units * 1000.0 / self.units()).round()
    }

    /// The id of a glyph in the subset.
    pub fn glyph(&mut self, old: u16) -> u16 {
        let new = self.remapper.remap(old);
        if usize::from(new) >= self.old.len() {
            self.old.resize(usize::from(new) + 1, 0);
            self.old[usize::from(new)] = old;
        }
        new
    }

    pub fn width(&self, new: u16) -> f32 {
        self.width_of_old(self.old.get(usize::from(new)).copied().unwrap_or(0))
    }

    /// Notes that `new` reads as `text`. False if it already reads as something else.
    pub fn reads_as(&mut self, new: u16, text: &str) -> bool {
        new != 0 && self.unicode.entry(new).or_insert_with(|| text.to_string()) == text
    }
}

#[derive(Default)]
pub struct Fonts {
    pub list: Vec<Font>,
    /// The system's own name of a face to the font of the list; none if it may not be embedded.
    known: HashMap<(Vec<u8>, u32), Option<usize>>,
}

impl Fonts {
    /// The font of the list for a face, whose file `load` reads; none if the face may not or
    /// cannot be embedded.
    pub fn add(
        &mut self,
        key: Vec<u8>,
        index: u32,
        load: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Option<usize> {
        let name = (key, index);
        if let Some(&found) = self.known.get(&name) {
            return found;
        }
        let data = load(&name.0).filter(|data| {
            may_embed(data, index) && subsetter::subset(data, index, &GlyphRemapper::new()).is_ok()
        });
        let found = data.map(|data| {
            // Another face of the same collection may have read the file already.
            let data = self
                .list
                .iter()
                .find(|f| *f.data == data)
                .map_or_else(|| Rc::new(data), |f| f.data.clone());
            self.list.push(Font {
                data,
                index,
                remapper: GlyphRemapper::new(),
                unicode: BTreeMap::new(),
                old: vec![0],
            });
            self.list.len() - 1
        });
        self.known.insert(name, found);
        found
    }

    /// Writes every font; `ids[i]` is the object of font `i`.
    pub fn write(&self, pdf: &mut Pdf, ids: &[usize]) -> Result<(), String> {
        for (i, font) in self.list.iter().enumerate() {
            let subset = subsetter::subset(&font.data, font.index, &font.remapper)
                .map_err(|_| "A font could not be embedded")?;
            let cff = subset.starts_with(b"OTTO");
            let tag: String = (0..6)
                .map(|n| char::from(b'A' + (i / 26_usize.pow(n) % 26) as u8))
                .collect();
            let name = format!("{tag}+Font{i}");
            let (file, descendant, descriptor, map) = (pdf.id(), pdf.id(), pdf.id(), pdf.id());
            if cff {
                pdf.stream(file, "/Subtype /OpenType", &subset)?;
            } else {
                pdf.stream(file, &format!("/Length1 {}", subset.len()), &subset)?;
            }
            let units = font.units();
            let head = table(&font.data, font.index, b"head").unwrap_or(0);
            let hhea = table(&font.data, font.index, b"hhea").unwrap_or(0);
            let metric =
                |at: usize| (f32::from(be16(&font.data, at) as i16) * 1000.0 / units).round();
            let (ascent, descent) = (metric(hhea + 4), metric(hhea + 6));
            pdf.object(
                descriptor,
                &format!(
                    "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {ascent} /Descent {descent} /CapHeight {ascent} /StemV 80 /{} {file} 0 R >>",
                    metric(head + 36),
                    metric(head + 38),
                    metric(head + 40),
                    metric(head + 42),
                    if cff { "FontFile3" } else { "FontFile2" },
                ),
            )?;
            let widths: Vec<String> = (0..font.remapper.num_gids())
                .map(|g| font.width(g).to_string())
                .collect();
            let kind = if cff {
                "/CIDFontType0"
            } else {
                "/CIDFontType2 /CIDToGIDMap /Identity"
            };
            pdf.object(
                descendant,
                &format!(
                    "<< /Type /Font /Subtype {kind} /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} 0 R /W [0 [{}]] >>",
                    widths.join(" ")
                ),
            )?;
            pdf.stream(map, "", to_unicode(&font.unicode).as_bytes())?;
            pdf.object(
                ids[i],
                &format!(
                    "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{descendant} 0 R] /ToUnicode {map} 0 R >>"
                ),
            )?;
        }
        Ok(())
    }
}

fn to_unicode(unicode: &BTreeMap<u16, String>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let all: Vec<_> = unicode.iter().collect();
    for chunk in all.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (glyph, text) in chunk {
            out.push_str(&format!("<{glyph:04X}> <{}>\n", utf16_hex(text)));
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}
