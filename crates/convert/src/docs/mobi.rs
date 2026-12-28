//! MOBI and AZW3 without DRM: the text records of a PalmDB file (PalmDOC or HUFF/CDIC packed),
//! read as HTML. A protected book is refused; nothing tries to get around it.
//! The layout follows the public descriptions used by KindleUnpack and MobileRead.

use std::borrow::Cow;

use super::doc::Block;
use super::{base64, markup, text};

const DAMAGED: &str = "the book is damaged";
const PROTECTED: &str = "This book is protected (DRM), so Whirl cannot convert it";
/// One text record unpacks to 4 KB in every real book.
const RECORD_MAX: usize = 64 << 10;
const TEXT_MAX: usize = 64 << 20;
const PICTURES_MAX: usize = 128 << 20;
const PHRASES_MAX: usize = 1 << 20;
/// Codes decoded in one book, so phrases that give nothing cannot keep it busy.
const STEPS_MAX: usize = 1 << 24;
const TOO_LARGE: &str = "the book is too large";
const NONE: u32 = u32::MAX;

fn be16(b: &[u8], at: usize) -> Result<usize, String> {
    let s = b.get(at..at + 2).ok_or(DAMAGED)?;
    Ok(usize::from(s[0]) << 8 | usize::from(s[1]))
}

fn be32(b: &[u8], at: usize) -> Result<u32, String> {
    let s = b.get(at..at + 4).ok_or(DAMAGED)?;
    Ok(s.iter().fold(0, |n, &x| n << 8 | u32::from(x)))
}

fn records(data: &[u8]) -> Result<Vec<&[u8]>, String> {
    let kind = data.get(60..68).ok_or(DAMAGED)?;
    if kind != b"BOOKMOBI" && kind != b"TEXtREAd" {
        return Err("this is not a MOBI book".into());
    }
    let count = be16(data, 76)?;
    let mut starts = Vec::with_capacity(count.min(data.len() / 8) + 1);
    for i in 0..count {
        starts.push(be32(data, 78 + i * 8)? as usize);
    }
    starts.push(data.len());
    starts
        .windows(2)
        .map(|w| data.get(w[0]..w[1]).ok_or_else(|| DAMAGED.to_string()))
        .collect()
}

/// PalmDOC packing: literals, runs, back references and "space + letter".
fn palmdoc(data: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let start = out.len();
    let mut at = 0;
    while let Some(&c) = data.get(at) {
        at += 1;
        match c {
            1..=8 => {
                let n = usize::from(c);
                out.extend_from_slice(data.get(at..at + n).ok_or(DAMAGED)?);
                at += n;
            }
            0 | 9..=0x7f => out.push(c),
            0x80..=0xbf => {
                let pair = usize::from(c) << 8 | usize::from(*data.get(at).ok_or(DAMAGED)?);
                at += 1;
                let back = (pair & 0x3fff) >> 3;
                if back == 0 || back > out.len() - start {
                    return Err(DAMAGED.into());
                }
                for _ in 0..(pair & 7) + 3 {
                    out.push(out[out.len() - back]);
                }
            }
            _ => out.extend_from_slice(&[b' ', c ^ 0x80]),
        }
        if out.len() - start > RECORD_MAX {
            return Err(DAMAGED.into());
        }
    }
    Ok(())
}

/// The HUFF table and the CDIC phrase books.
struct Huff<'a> {
    /// By the first byte of a code: its length, whether that is certain, and its top code.
    first: Vec<(usize, bool, u64)>,
    min: [u64; 33],
    max: [u64; 33],
    /// A phrase and whether it is plain. `None` while it is being unpacked, so a phrase that
    /// holds itself is found.
    /// Borrowed from the book until one has to be unpacked: many may point at the same bytes.
    phrases: Vec<Option<(Cow<'a, [u8]>, bool)>>,
    /// Bytes of the unpacked phrases kept so far.
    kept: usize,
    steps: usize,
}

impl<'a> Huff<'a> {
    fn new(huff: &[u8], books: &[&'a [u8]]) -> Result<Huff<'a>, String> {
        if huff.get(..8) != Some(b"HUFF\0\0\0\x18") {
            return Err(DAMAGED.into());
        }
        let (one, two) = (be32(huff, 8)? as usize, be32(huff, 12)? as usize);
        let mut first = Vec::with_capacity(256);
        for i in 0..256 {
            let v = be32(huff, one.saturating_add(i * 4))?;
            let length = (v & 0x1f) as usize;
            if length == 0 {
                return Err(DAMAGED.into());
            }
            let top = ((u64::from(v >> 8) + 1) << (32 - length)) - 1;
            first.push((length, v & 0x80 != 0, top));
        }
        let (mut min, mut max) = ([0; 33], [0; 33]);
        for length in 1..=32 {
            let at = two.saturating_add((length - 1) * 8);
            min[length] = u64::from(be32(huff, at)?) << (32 - length);
            max[length] = ((u64::from(be32(huff, at + 4)?) + 1) << (32 - length)) - 1;
        }
        let mut phrases = Vec::new();
        for book in books {
            if book.get(..8) != Some(b"CDIC\0\0\0\x10") {
                return Err(DAMAGED.into());
            }
            let total = be32(book, 8)? as usize;
            let bits = be32(book, 12)?;
            if total > PHRASES_MAX || bits > 16 {
                return Err(DAMAGED.into());
            }
            for i in 0..total.saturating_sub(phrases.len()).min(1 << bits) {
                let off = 16 + be16(book, 16 + i * 2)?;
                let head = be16(book, off)?;
                let phrase = book
                    .get(off + 2..off + 2 + (head & 0x7fff))
                    .ok_or(DAMAGED)?;
                phrases.push(Some((Cow::Borrowed(phrase), head & 0x8000 != 0)));
            }
        }
        Ok(Huff {
            first,
            min,
            max,
            phrases,
            kept: 0,
            steps: 0,
        })
    }

    /// Adds what `data` stands for to `out`. `room` is what the kept phrases and `out` may
    /// take together.
    fn unpack(
        &mut self,
        data: &[u8],
        out: &mut Vec<u8>,
        room: usize,
        depth: u32,
    ) -> Result<(), String> {
        // Eight bytes from `at`, zeros past the end.
        let window = |at: usize| {
            (at..at + 8).fold(0_u64, |n, i| {
                n << 8 | u64::from(data.get(i).copied().unwrap_or(0))
            })
        };
        let mut left = data.len() * 8;
        let (mut at, mut x, mut n) = (0, window(0), 32_i64);
        loop {
            if n <= 0 {
                at += 4;
                x = window(at);
                n += 32;
            }
            let code = (x >> n) & 0xffff_ffff;
            let (mut length, sure, mut top) = self.first[(code >> 24) as usize];
            if !sure {
                while length < 32 && code < self.min[length] {
                    length += 1;
                }
                top = self.max[length];
            }
            // Every code takes at least one bit, so this ends.
            let Some(rest) = left.checked_sub(length) else {
                return Ok(());
            };
            left = rest;
            n -= length as i64;
            self.steps += 1;
            if self.steps > STEPS_MAX {
                return Err(TOO_LARGE.into());
            }
            let index = (top.checked_sub(code).ok_or(DAMAGED)? >> (32 - length)) as usize;
            let slot = self.phrases.get_mut(index).ok_or(DAMAGED)?;
            let (mut phrase, plain) = slot.take().ok_or(DAMAGED)?;
            if !plain {
                if depth >= 32 {
                    return Err(DAMAGED.into());
                }
                let mut whole = Vec::new();
                self.unpack(&phrase, &mut whole, room, depth + 1)?;
                if whole.len() > room.saturating_sub(self.kept) {
                    return Err(TOO_LARGE.into());
                }
                self.kept += whole.len();
                phrase = Cow::Owned(whole);
            }
            if out.len() + phrase.len() > RECORD_MAX {
                return Err(DAMAGED.into());
            }
            if out.len() + phrase.len() > room.saturating_sub(self.kept) {
                return Err(TOO_LARGE.into());
            }
            out.extend_from_slice(&phrase);
            self.phrases[index] = Some((phrase, true));
        }
    }
}

/// How many bytes at the end of a text record are not text.
fn trailing(record: &[u8], flags: usize) -> usize {
    // A size written backwards, seven bits a byte; a set top bit starts it.
    let size = |end: usize| {
        record[end.saturating_sub(4)..end].iter().fold(0, |n, &v| {
            let n = if v & 0x80 != 0 { 0 } else { n };
            n << 7 | usize::from(v & 0x7f)
        })
    };
    let mut cut = 0;
    for bit in 1..16 {
        if flags & (1 << bit) != 0 {
            cut += size(record.len().saturating_sub(cut));
        }
    }
    if flags & 1 != 0
        && let Some(&last) = record.get(record.len().wrapping_sub(cut + 1))
    {
        cut += usize::from(last & 3) + 1;
    }
    cut.min(record.len())
}

/// The first eight bytes tell the kind; anything a writer cannot hold is left out.
fn data_url(record: &[u8]) -> Option<String> {
    let mime = match record {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", base64::encode(record)))
}

/// Turns the book's own picture references into `data:` addresses.
fn pictures(html: &str, records: &[&[u8]], first: u32, room: usize) -> Result<String, String> {
    const OLD: &str = "recindex=\"";
    const NEW: &str = "kindle:embed:";
    let mut out = String::with_capacity(html.len());
    // Each kind is searched once from front to back.
    let mut old = html.match_indices(OLD).peekable();
    let mut new = html.match_indices(NEW).peekable();
    let (mut done, mut spent) = (0, 0_usize);
    loop {
        let is_old = match (old.peek(), new.peek()) {
            (Some(a), Some(b)) => a.0 < b.0,
            (a, b) if a.is_some() || b.is_some() => a.is_some(),
            _ => break,
        };
        let Some((at, mark)) = (if is_old { old.next() } else { new.next() }) else {
            break;
        };
        // One that lies inside a reference already replaced.
        if at < done {
            continue;
        }
        out.push_str(&html[done..at]);
        let after = &html[at + mark.len()..];
        let end = after.find('"').ok_or(DAMAGED)?;
        let number = after[..end].split('?').next().unwrap_or_default();
        // Both count from 1; the newer one in base 32.
        let picture = u32::from_str_radix(number, if is_old { 10 } else { 32 })
            .ok()
            .and_then(|n| first.checked_add(n.checked_sub(1)?))
            .filter(|_| first != NONE)
            .and_then(|i| records.get(i as usize))
            .copied()
            .unwrap_or_default();
        // Base64 takes four bytes for three.
        spent = spent.saturating_add(picture.len().div_ceil(3) * 4);
        if spent > room {
            return Err("the book holds too many pictures".into());
        }
        let url = data_url(picture).unwrap_or_default();
        if is_old {
            out.push_str("src=\"");
        }
        out.push_str(&url);
        done = at + mark.len() + end;
    }
    out.push_str(&html[done..]);
    Ok(out)
}

/// `unpacked` is the most the book may unpack to.
pub fn read(data: &[u8], unpacked: u64) -> Result<Vec<Block>, String> {
    let budget = usize::try_from(unpacked)
        .unwrap_or(usize::MAX)
        .min(TEXT_MAX);
    let records = records(data)?;
    let head = *records.first().ok_or(DAMAGED)?;
    let packing = be16(head, 0)?;
    let count = be16(head, 8)?;
    if be16(head, 12)? != 0 {
        return Err(PROTECTED.into());
    }
    let mobi = head.get(16..20) == Some(b"MOBI");
    let field = |at: usize| {
        if mobi { be32(head, at).ok() } else { None }
    };
    let length = field(20).unwrap_or(0);
    let version = field(36).unwrap_or(0);
    let flags = if length >= 0xe4 && version >= 5 {
        be16(head, 0xf2)?
    } else {
        0
    };
    let mut huff = match packing {
        1 | 2 => None,
        17480 => {
            let at = be32(head, 112)? as usize;
            let books = be32(head, 116)? as usize;
            let table = records.get(at).ok_or(DAMAGED)?;
            let books = records
                .get(at + 1..at.saturating_add(books))
                .ok_or(DAMAGED)?;
            Some(Huff::new(table, books)?)
        }
        _ => return Err("this book is packed in an unknown way".into()),
    };
    let mut bytes = Vec::new();
    for record in records.get(1..=count).ok_or(DAMAGED)? {
        let record = &record[..record.len() - trailing(record, flags)];
        let room = budget - bytes.len();
        let mut one = Vec::new();
        let piece = match &mut huff {
            Some(huff) => {
                huff.unpack(record, &mut one, room, 0)?;
                &one[..]
            }
            None if packing == 2 => {
                palmdoc(record, &mut one)?;
                &one[..]
            }
            None => record,
        };
        let kept = huff.as_ref().map_or(0, |h| h.kept);
        if piece.len() > room.saturating_sub(kept) {
            return Err(TOO_LARGE.into());
        }
        bytes.extend_from_slice(piece);
    }
    let kf8 = version >= 8;
    // KF8 keeps styles and drawings after the text; the FDST record says where the text ends.
    if kf8
        && let Some(flows) = field(0xc0)
            .and_then(|i| records.get(i as usize))
            .filter(|r| r.starts_with(b"FDST"))
    {
        bytes.truncate(be32(flows, 16)? as usize);
    }
    let mut source = if field(28) == Some(1252) {
        encoding_rs::WINDOWS_1252.decode(&bytes).0.into_owned()
    } else {
        text::decode(&bytes)
    };
    if !source.contains('<') {
        return Ok(markup::txt(&source));
    }
    if kf8 {
        // ponytail: a KF8 part is a shell followed by the pieces that belong inside it, in
        // reading order. Dropping the closing tags is enough for the text; reading the SKEL and
        // FRAG indexes would be needed to rebuild the exact markup.
        source = source.replace("</body>", "").replace("</html>", "");
    }
    let source = pictures(
        &source,
        &records,
        field(108).unwrap_or(NONE),
        PICTURES_MAX.min(budget * 2),
    )?;
    Ok(markup::html(&source))
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::LIMITS;
    use crate::docs::write;
    use crate::testing::Bench;

    fn open(data: &[u8]) -> Result<Vec<Block>, String> {
        read(data, LIMITS.unpacked)
    }

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn palmdb(records: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0; 60];
        out.extend_from_slice(b"BOOKMOBI");
        out.resize(76, 0);
        out.extend((records.len() as u16).to_be_bytes());
        let mut at = 78 + records.len() * 8;
        for record in records {
            out.extend((at as u32).to_be_bytes());
            out.extend([0; 4]);
            at += record.len();
        }
        records.iter().for_each(|r| out.extend_from_slice(r));
        out
    }

    fn head(packing: u16, count: u16, version: u32, image: u32, huff: (u32, u32)) -> Vec<u8> {
        let mut head = vec![0; 0xf4];
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &packing.to_be_bytes());
        put(8, &count.to_be_bytes());
        put(16, b"MOBI");
        put(20, &0xe8_u32.to_be_bytes());
        put(28, &65001_u32.to_be_bytes());
        put(36, &version.to_be_bytes());
        put(108, &image.to_be_bytes());
        put(112, &huff.0.to_be_bytes());
        put(116, &huff.1.to_be_bytes());
        put(0xc0, &NONE.to_be_bytes());
        head
    }

    /// A book with PalmDOC packing, a picture and two trailing bytes after its text.
    pub fn sample() -> Vec<u8> {
        let mut text = Vec::new();
        for chunk in
            "<html><body><h1>Title Ω</h1><p>Hello hello</p><img recindex=\"00001\"/></body></html>"
                .as_bytes()
                .chunks(8)
        {
            text.push(chunk.len() as u8);
            text.extend_from_slice(chunk);
        }
        // Trailing entry of two bytes, its size in the last one.
        text.extend([0x00, 0x82]);
        let mut first = head(2, 1, 6, 2, (0, 0));
        first[0xf3] = 2;
        palmdb(&[first, text, base64::decode(PNG.as_bytes())])
    }

    fn with_tables(text: &[u8], phrases: Vec<u8>) -> Vec<u8> {
        palmdb(&[
            head(17480, 1, 6, NONE, (2, 2)),
            text.to_vec(),
            code_table(),
            phrases,
        ])
    }

    /// Codes of eight bits: the byte `b` stands for phrase `255 - b`.
    fn code_table() -> Vec<u8> {
        let mut table = b"HUFF\0\0\0\x18".to_vec();
        table.extend(24_u32.to_be_bytes());
        table.extend((24 + 1024_u32).to_be_bytes());
        table.resize(24, 0);
        for _ in 0..256 {
            table.extend((255_u32 << 8 | 0x80 | 8).to_be_bytes());
        }
        table.resize(24 + 1024 + 256, 0);
        table
    }

    /// A phrase for each byte, and one phrase that is itself packed.
    fn huffman(text: &[u8], packed: &[u8]) -> Vec<u8> {
        let mut offsets = Vec::new();
        let mut phrases = Vec::new();
        for index in 0..256 {
            offsets.extend((512 + phrases.len() as u16).to_be_bytes());
            let byte = 255 - index as u8;
            let (phrase, plain) = if byte == 1 {
                (packed.to_vec(), 0)
            } else {
                (vec![byte], 0x8000)
            };
            phrases.extend((plain | phrase.len() as u16).to_be_bytes());
            phrases.extend(phrase);
        }
        let mut book = b"CDIC\0\0\0\x10".to_vec();
        book.extend(256_u32.to_be_bytes());
        book.extend(8_u32.to_be_bytes());
        book.extend(offsets);
        book.extend(phrases);
        with_tables(text, book)
    }

    fn words(data: &[u8]) -> String {
        write::txt(&open(data).unwrap())
    }

    #[test]
    fn palmdoc_books_give_text_and_pictures() {
        let blocks = open(&sample()).unwrap();
        assert!(write::txt(&blocks).contains("Hello hello"));
        assert!(matches!(blocks[0], Block::Heading(1, _)));
        assert!(blocks.iter().any(|b| matches!(b, Block::Picture(_))));
        let mut out = Vec::new();
        // Literals, four back and five long (overlapping), then "space A".
        palmdoc(b"abc \x80\x22\xc1", &mut out).unwrap();
        assert_eq!(out, b"abc abc a A");
    }

    #[test]
    fn huffman_books_unpack_phrases_within_phrases() {
        let book = huffman(b"<p>a \x01 b</p>", b"packed");
        assert_eq!(words(&book).trim(), "a packed b");
        // A phrase that holds itself ends in an error, not in a loop.
        assert_eq!(open(&huffman(b"\x01", b"\x01")), Err(DAMAGED.into()));
    }

    #[test]
    fn kf8_parts_are_read_in_order_without_the_styles() {
        let text = b"<html><body></body></html><p>one</p><html><body></body></html><p>two</p>";
        let mut raw = text.to_vec();
        raw.extend_from_slice(b"p { color: red }");
        let mut first = head(1, 1, 8, NONE, (0, 0));
        first[0xc0..0xc4].copy_from_slice(&2_u32.to_be_bytes());
        let mut flows = b"FDST".to_vec();
        for n in [
            12,
            2,
            0,
            text.len() as u32,
            text.len() as u32,
            raw.len() as u32,
        ] {
            flows.extend(n.to_be_bytes());
        }
        let got = words(&palmdb(&[first, raw, flows]));
        assert!(got.find("one") < got.find("two"), "{got}");
        assert!(!got.contains("color"), "{got}");
    }

    /// 65,536 offsets, all to one phrase of 32 KB: copied, they would take 2 GB.
    #[test]
    fn many_offsets_to_one_phrase_cost_nothing() {
        let mut book = b"CDIC\0\0\0\x10".to_vec();
        book.extend(65_536_u32.to_be_bytes());
        book.extend(16_u32.to_be_bytes());
        // At 0xff00 the table's own bytes read as "plain, 0x7f00 long".
        book.extend([0xff, 0x00].repeat(65_536));
        let book = with_tables(b"\0", book);
        let start = Instant::now();
        assert!(open(&book).is_ok());
        assert!(read(&book, 100).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn false_counts_and_self_reference_end_at_once_and_save_nothing() {
        let mut claims = head(2, u16::MAX, 6, NONE, (0, 0));
        claims[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        let claims = palmdb(&[claims, vec![0]]);
        let mut records = sample();
        records[76..78].copy_from_slice(&u16::MAX.to_be_bytes());
        for book in [claims, records, huffman(b"\x01", b"\x01")] {
            let start = Instant::now();
            let bench = Bench::new(&[("a.mobi", &book)]);
            assert!(bench.run("txt", None).is_err());
            assert_eq!(std::fs::read_dir(&bench.out).unwrap().count(), 0);
            assert!(start.elapsed() < Duration::from_secs(2));
        }
    }

    #[test]
    fn protected_and_broken_books_are_refused() {
        let mut first = head(2, 1, 6, NONE, (0, 0));
        first[13] = 2;
        assert_eq!(open(&palmdb(&[first, vec![0]])), Err(PROTECTED.into()));
        let good = sample();
        for cut in [0, 60, 77, 90, 120] {
            assert!(open(&good[..cut]).is_err(), "{cut}");
        }
        let many = head(2, u16::MAX, 6, NONE, (0, 0));
        assert!(open(&palmdb(&[many])).is_err());
        let tables = head(17480, 0, 6, NONE, (u32::MAX, u32::MAX));
        assert!(open(&palmdb(&[tables])).is_err());
        let mut out = Vec::new();
        assert!(palmdoc(b"\x80\x08", &mut out).is_err());
        assert!(palmdoc(b"\x08ab", &mut out).is_err());
    }
}
