//! TTF, OTF, WOFF and WOFF2. Only the wrapping changes: outlines are never converted, so a font
//! leaves as TTF or OTF according to what it holds.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::{Ctx, Error, Job, Kind, Offer};

const SIZE_MAX: usize = 64 << 20;
const TABLES_MAX: usize = 512;
const TTF: u32 = 0x0001_0000;
const OTTO: u32 = u32::from_be_bytes(*b"OTTO");
const TRUE: u32 = u32::from_be_bytes(*b"true");
const DAMAGED: &str = "The font is damaged or of a kind that cannot be converted";

struct Font {
    flavor: u32,
    /// Sorted by tag.
    tables: Vec<([u8; 4], Vec<u8>)>,
}

pub fn is_font(kind: &Kind) -> bool {
    kind.is_any(&["ttf", "otf", "woff", "woff2"])
}

pub fn offers(inputs: &[Kind]) -> Vec<Offer> {
    let sfnt = |k: &Kind| k.is_any(&["ttf", "otf"]);
    let mut offers = Vec::new();
    // From a web font the flavour inside decides between TTF and OTF.
    if !inputs.iter().any(sfnt) {
        offers.push(Offer::format("ttf", "TTF / OTF", "FileText"));
    }
    if !inputs.iter().all(|k| k.ext() == "woff") {
        offers.push(Offer::format("woff", "WOFF", "FileText"));
    }
    if cfg!(feature = "woff2-write") && !inputs.iter().all(|k| k.ext() == "woff2") {
        offers.push(Offer::format("woff2", "WOFF2", "FileText"));
    }
    offers
}

fn bad() -> Error {
    Error::new(DAMAGED)
}

fn be16(b: &[u8], at: usize) -> Result<usize, Error> {
    let s = b.get(at..at + 2).ok_or_else(bad)?;
    Ok(usize::from(s[0]) << 8 | usize::from(s[1]))
}

fn be32(b: &[u8], at: usize) -> Result<u32, Error> {
    let s = b.get(at..at + 4).ok_or_else(bad)?;
    Ok(s.iter().fold(0, |n, &x| n << 8 | u32::from(x)))
}

fn slice(b: &[u8], at: u32, length: u32) -> Result<&[u8], Error> {
    b.get(at as usize..)
        .and_then(|b| b.get(..length as usize))
        .ok_or_else(bad)
}

fn count(flavor: u32, tables: usize) -> Result<(), Error> {
    let known = [TTF, OTTO, TRUE].contains(&flavor);
    (known && (1..=TABLES_MAX).contains(&tables))
        .then_some(())
        .ok_or_else(bad)
}

fn sfnt(b: &[u8]) -> Result<Font, Error> {
    let flavor = be32(b, 0)?;
    let tables = be16(b, 4)?;
    count(flavor, tables)?;
    let mut font = Font {
        flavor,
        tables: Vec::new(),
    };
    let mut total = 0;
    for i in 0..tables {
        let at = 12 + i * 16;
        let tag = be32(b, at)?.to_be_bytes();
        let data = slice(b, be32(b, at + 8)?, be32(b, at + 12)?)?;
        total += data.len();
        if total > SIZE_MAX {
            return Err(bad());
        }
        font.tables.push((tag, data.to_vec()));
    }
    font.tables.sort_by_key(|t| t.0);
    Ok(font)
}

fn woff(b: &[u8]) -> Result<Font, Error> {
    let flavor = be32(b, 4)?;
    let tables = be16(b, 12)?;
    count(flavor, tables)?;
    let mut font = Font {
        flavor,
        tables: Vec::new(),
    };
    let mut total = 0;
    for i in 0..tables {
        let at = 44 + i * 20;
        let tag = be32(b, at)?.to_be_bytes();
        let data = slice(b, be32(b, at + 4)?, be32(b, at + 8)?)?;
        let whole = be32(b, at + 12)? as usize;
        total += whole.min(SIZE_MAX + 1);
        if total > SIZE_MAX || data.len() > whole {
            return Err(bad());
        }
        let data = if data.len() == whole {
            data.to_vec()
        } else {
            let mut out = Vec::new();
            ZlibDecoder::new(data)
                .take(whole as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|_| bad())?;
            if out.len() != whole {
                return Err(bad());
            }
            out
        };
        font.tables.push((tag, data));
    }
    font.tables.sort_by_key(|t| t.0);
    Ok(font)
}

fn woff2(b: &[u8]) -> Result<Font, Error> {
    // The decoder keeps its own limits on the unpacked size; these are checked before it starts.
    count(be32(b, 4)?, be16(b, 12)?)?;
    if be32(b, 16)? as usize > SIZE_MAX {
        return Err(bad());
    }
    let whole = std::panic::catch_unwind(|| wuff::decompress_woff2(b))
        .map_err(|_| bad())?
        .map_err(|_| bad())?;
    sfnt(&whole)
}

fn read(b: &[u8]) -> Result<Font, Error> {
    if b.len() > SIZE_MAX {
        return Err(Error::new("The font is too large"));
    }
    match b.get(..4) {
        Some(b"wOFF") => woff(b),
        Some(b"wOF2") => woff2(b),
        _ => sfnt(b),
    }
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0_u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

/// The checksum of a table. That of `head` is taken without its adjustment field.
fn table_sum(tag: &[u8; 4], data: &[u8]) -> u32 {
    let mut sum = checksum(data);
    if tag == b"head" && data.len() >= 12 {
        sum = sum.wrapping_sub(checksum(&data[8..12]));
    }
    sum
}

fn sfnt_size(font: &Font) -> usize {
    let data: usize = font.tables.iter().map(|t| t.1.len().next_multiple_of(4)).sum();
    12 + font.tables.len() * 16 + data
}

fn to_sfnt(font: &Font) -> Vec<u8> {
    let n = font.tables.len() as u16;
    let power = n.ilog2() as u16;
    let range = 16 << power;
    let mut out = font.flavor.to_be_bytes().to_vec();
    for value in [n, range, power, (n * 16).wrapping_sub(range)] {
        out.extend(value.to_be_bytes());
    }
    let mut at = 12 + font.tables.len() * 16;
    let mut head = None;
    for (tag, data) in &font.tables {
        out.extend(tag);
        out.extend(table_sum(tag, data).to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        if tag == b"head" && data.len() >= 12 {
            head = Some(at);
        }
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &font.tables {
        out.extend_from_slice(data);
        pad(&mut out);
    }
    if let Some(head) = head {
        out[head + 8..head + 12].fill(0);
        let adjust = 0xb1b0_afba_u32.wrapping_sub(checksum(&out));
        out[head + 8..head + 12].copy_from_slice(&adjust.to_be_bytes());
    }
    out
}

fn to_woff(font: &Font) -> Result<Vec<u8>, Error> {
    let tables = font.tables.len();
    let mut directory = Vec::new();
    let mut body = Vec::new();
    for (tag, data) in &font.tables {
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
        zlib.write_all(data)?;
        let packed = zlib.finish()?;
        let kept = if packed.len() < data.len() {
            &packed
        } else {
            data
        };
        directory.extend(tag);
        for value in [
            44 + tables * 20 + body.len(),
            kept.len(),
            data.len(),
            table_sum(tag, data) as usize,
        ] {
            directory.extend((value as u32).to_be_bytes());
        }
        body.extend_from_slice(kept);
        pad(&mut body);
    }
    let mut out = b"wOFF".to_vec();
    out.extend(font.flavor.to_be_bytes());
    out.extend(((44 + directory.len() + body.len()) as u32).to_be_bytes());
    out.extend((tables as u16).to_be_bytes());
    out.extend([0; 2]);
    out.extend((sfnt_size(font) as u32).to_be_bytes());
    // Version 1.0, no metadata and no private data.
    out.extend([0, 1, 0, 0]);
    out.resize(44, 0);
    out.extend(directory);
    out.extend(body);
    Ok(out)
}

/// Without the optional rearranging of glyphs: the tables go in as they are, under brotli.
#[cfg(feature = "woff2-write")]
fn to_woff2(font: &Font) -> Result<Vec<u8>, Error> {
    // `loca` has to follow `glyf`.
    let mut order: Vec<&([u8; 4], Vec<u8>)> = font.tables.iter().collect();
    order.sort_by_key(|t| if &t.0 == b"loca" { *b"glyg" } else { t.0 });
    let mut directory = Vec::new();
    let mut packer = brotli::CompressorWriter::new(Vec::new(), 4096, 9, 22);
    for (tag, data) in order {
        // 63: the tag is written out. Version 3 is "not rearranged" for glyf and loca.
        let version = if tag == b"glyf" || tag == b"loca" {
            3
        } else {
            0
        };
        directory.push(version << 6 | 63);
        directory.extend(tag);
        let length = data.len() as u32;
        // Seven bits a byte, the top bit set on all but the last.
        let groups = (1..5).take_while(|i| length >> (7 * i) != 0).count();
        for i in (0..=groups).rev() {
            let bits = (length >> (7 * i)) as u8 & 0x7f;
            directory.push(if i == 0 { bits } else { bits | 0x80 });
        }
        packer.write_all(data)?;
    }
    let packed = packer.into_inner();
    let length = (48 + directory.len() + packed.len()).next_multiple_of(4);
    let mut out = b"wOF2".to_vec();
    out.extend(font.flavor.to_be_bytes());
    out.extend((length as u32).to_be_bytes());
    out.extend((font.tables.len() as u16).to_be_bytes());
    out.extend([0; 2]);
    out.extend((sfnt_size(font) as u32).to_be_bytes());
    out.extend((packed.len() as u32).to_be_bytes());
    out.extend([0, 1, 0, 0]);
    out.resize(48, 0);
    out.extend(directory);
    out.extend(packed);
    pad(&mut out);
    Ok(out)
}

#[cfg(not(feature = "woff2-write"))]
fn to_woff2(_: &Font) -> Result<Vec<u8>, Error> {
    Err(Error::new("Writing WOFF2 is not part of this build"))
}

pub fn convert(job: &Job, ctx: &Ctx, source: &Path, bytes: &[u8]) -> Result<PathBuf, Error> {
    let font = read(bytes)?;
    ctx.progress(0.5);
    let (ext, out) = match job.to {
        "woff" => ("woff", to_woff(&font)?),
        "woff2" => ("woff2", to_woff2(&font)?),
        _ => {
            let ext = if font.flavor == OTTO { "otf" } else { "ttf" };
            (ext, to_sfnt(&font))
        }
    };
    // Done only if it opens again.
    read(&out)?;
    if ctx.cancelled() {
        return Err(Error::new("Conversion cancelled"));
    }
    let path = ctx.output(source, ext);
    std::fs::write(&path, out)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    // KaTeX_Size3-Regular, see testdata/NOTICE.txt.
    const TTF_SAMPLE: &[u8] = include_bytes!("../../testdata/KaTeX_Size3-Regular.ttf");
    const WOFF2_SAMPLE: &[u8] = include_bytes!("../../testdata/KaTeX_Size3-Regular.woff2");

    /// The tables without `head`, whose date and checksum a packer may rewrite.
    fn tables(bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        let font = read(bytes).unwrap_or_else(|e| panic!("{}", e.0));
        font.tables.into_iter().filter(|t| &t.0 != b"head").collect()
    }

    fn turn(name: &str, bytes: &[u8], to: &str) -> (String, Vec<u8>) {
        let bench = Bench::new(&[(name, bytes)]);
        let out = bench.run(to, None).unwrap_or_else(|e| panic!("{name} {to}: {}", e.0));
        let ext = Kind::of(&out[0]).ext().to_string();
        (ext, std::fs::read(&out[0]).unwrap())
    }

    #[test]
    fn every_wrapping_keeps_the_tables() {
        let wanted = tables(TTF_SAMPLE);
        for to in ["woff", "woff2"] {
            let (ext, packed) = turn("a.ttf", TTF_SAMPLE, to);
            assert_eq!(ext, to);
            assert!(packed.len() < TTF_SAMPLE.len());
            assert_eq!(tables(&packed), wanted, "{to}");
            let other = if to == "woff" { "woff2" } else { "woff" };
            let (_, again) = turn(&format!("a.{to}"), &packed, other);
            assert_eq!(tables(&again), wanted, "{to} to {other}");
            let (ext, back) = turn(&format!("a.{to}"), &packed, "ttf");
            assert_eq!(ext, "ttf");
            assert_eq!(tables(&back), wanted);
        }
    }

    /// A WOFF2 made by another program, with the rearranged glyphs.
    #[test]
    fn a_foreign_woff2_gives_every_glyph_back() {
        let (ext, back) = turn("k.woff2", WOFF2_SAMPLE, "ttf");
        assert_eq!(ext, "ttf");
        let names = |b: &[u8]| tables(b).into_iter().map(|t| t.0).collect::<Vec<_>>();
        let glyphs = |b: &[u8]| {
            let all = tables(b);
            let maxp = all.iter().find(|t| &t.0 == b"maxp").expect("maxp");
            be16(&maxp.1, 4).map_err(|_| ()).unwrap()
        };
        assert!(names(&back).contains(b"glyf"));
        assert_eq!(glyphs(&back), glyphs(TTF_SAMPLE));
    }

    #[test]
    fn postscript_outlines_leave_as_otf() {
        let font = Font {
            flavor: OTTO,
            tables: vec![(*b"CFF ", vec![7; 100]), (*b"name", vec![1; 9])],
        };
        let (_, woff) = turn("a.otf", &to_sfnt(&font), "woff");
        let (ext, back) = turn("a.woff", &woff, "ttf");
        assert_eq!(ext, "otf");
        assert_eq!(tables(&back), font.tables);
    }

    #[test]
    fn hostile_and_broken_fonts_are_refused() {
        let mut huge = b"wOFF\0\x01\0\0\0\0\0\0\0\x01".to_vec();
        huge.resize(44, 0);
        huge.extend(b"glyf");
        for value in [0_u32, 0, u32::MAX, 0] {
            huge.extend(value.to_be_bytes());
        }
        assert!(read(&huge).is_err());
        for bytes in [&b"wOFF"[..], b"wOF2", b"ttcf\0\x01\0\0", b"\0\x01\0\0\xff\xff"] {
            assert!(read(bytes).is_err());
        }
        for cut in [10, 100, TTF_SAMPLE.len() / 2] {
            assert!(read(&TTF_SAMPLE[..cut]).is_err(), "{cut}");
            assert!(read(&WOFF2_SAMPLE[..cut.min(WOFF2_SAMPLE.len() / 2)]).is_err());
        }
    }
}
