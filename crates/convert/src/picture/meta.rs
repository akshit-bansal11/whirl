//! JPEG and PNG headers and metadata, read and removed without recompressing.

/// What a JPEG says about itself.
#[derive(Debug, Default)]
pub struct Jpeg {
    pub w: u32,
    pub h: u32,
    pub components: u8,
    /// EXIF orientation, 1 to 8.
    pub orientation: u8,
    pub icc: Vec<u8>,
}

/// The marker segments before the picture data as (marker, whole segment), and the rest.
type Segments<'a> = (Vec<(u8, &'a [u8])>, &'a [u8]);

fn segments(file: &[u8]) -> Option<Segments<'_>> {
    let mut rest = file.strip_prefix(b"\xff\xd8")?;
    let mut out = Vec::new();
    loop {
        if *rest.first()? != 0xff {
            return None;
        }
        let marker = *rest.get(1)?;
        if marker == 0xff {
            rest = &rest[1..];
            continue;
        }
        // Start of scan or end: the rest is copied as it is.
        if marker == 0xda || marker == 0xd9 {
            return Some((out, rest));
        }
        let len = if (0xd0..=0xd8).contains(&marker) || marker == 0x01 {
            2
        } else {
            2 + usize::from(u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?])).max(2)
        };
        out.push((marker, rest.get(..len)?));
        rest = &rest[len..];
    }
}

/// The orientation entry of an EXIF block that starts with the TIFF header.
fn exif_orientation(tiff: &[u8]) -> Option<u8> {
    let little = tiff.starts_with(b"II");
    let n16 = |at: usize| {
        let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let n32 = |at: usize| {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let ifd = n32(4)? as usize;
    for i in 0..usize::from(n16(ifd)?) {
        let at = ifd.checked_add(2 + 12 * i)?;
        if n16(at)? == 0x0112 {
            return u8::try_from(n16(at + 8)?)
                .ok()
                .filter(|o| (1..=8).contains(o));
        }
    }
    None
}

pub fn jpeg(file: &[u8]) -> Option<Jpeg> {
    let (segments, _) = segments(file)?;
    let mut out = Jpeg {
        orientation: 1,
        ..Jpeg::default()
    };
    let mut icc: Vec<(u8, &[u8])> = Vec::new();
    for (marker, seg) in segments {
        let body = seg.get(4..).unwrap_or_default();
        match marker {
            0xe1 => {
                if let Some(o) = body.strip_prefix(b"Exif\0\0").and_then(exif_orientation) {
                    out.orientation = o;
                }
            }
            0xe2 => {
                if let Some(chunk) = body.strip_prefix(b"ICC_PROFILE\0")
                    && chunk.len() > 2
                {
                    icc.push((chunk[0], &chunk[2..]));
                }
            }
            // Start of frame: every C0 to CF that is not a table.
            0xc0..=0xcf if ![0xc4, 0xc8, 0xcc].contains(&marker) => {
                out.h = u32::from(u16::from_be_bytes([*body.get(1)?, *body.get(2)?]));
                out.w = u32::from(u16::from_be_bytes([*body.get(3)?, *body.get(4)?]));
                out.components = *body.get(5)?;
            }
            _ => {}
        }
    }
    icc.sort_by_key(|c| c.0);
    out.icc = icc.iter().flat_map(|c| c.1).copied().collect();
    (out.w > 0 && out.h > 0).then_some(out)
}

/// What of a segment stays, if anything: JFIF without its thumbnail, the colour profile, how
/// Adobe stored the colours, and what is needed to decode.
fn kept(marker: u8, segment: &[u8]) -> Option<Vec<u8>> {
    let body = segment.get(4..).unwrap_or_default();
    match marker {
        0xe0 => {
            let head = body.strip_prefix(b"JFIF\0")?.get(..7)?;
            let mut out = b"\xff\xe0\0\x10JFIF\0".to_vec();
            out.extend_from_slice(head);
            out.extend([0, 0]);
            Some(out)
        }
        0xee => body.starts_with(b"Adobe").then(|| segment.to_vec()),
        0xe2 => body
            .starts_with(b"ICC_PROFILE\0")
            .then(|| segment.to_vec()),
        0xe1..=0xef | 0xfe => None,
        _ => Some(segment.to_vec()),
    }
}

/// The same picture without EXIF, XMP, IPTC, comments, thumbnails and whatever follows its end,
/// such as the video of a motion photo. The colour profile stays, and so does the rotation, as an
/// EXIF block that holds nothing else.
pub fn strip_jpeg(file: &[u8]) -> Option<Vec<u8>> {
    let orientation = jpeg(file)?.orientation;
    let (header, mut rest) = segments(file)?;
    let mut out = vec![0xff, 0xd8];
    if orientation != 1 {
        out.extend(*b"\xff\xe1\0\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
        out.extend([orientation, 0, 0, 0, 0, 0, 0]);
    }
    for (marker, segment) in header {
        out.extend(kept(marker, segment).unwrap_or_default());
    }
    // `rest` begins at a marker. Scans and the tables between them follow up to the end marker.
    loop {
        let [0xff, marker, ..] = *rest else {
            break;
        };
        if marker == 0xd9 {
            break;
        }
        if marker == 0xff {
            rest = &rest[1..];
            continue;
        }
        let len = 2 + usize::from(u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?])).max(2);
        let segment = rest.get(..len)?;
        out.extend(kept(marker, segment).unwrap_or_default());
        rest = &rest[len..];
        if marker == 0xda {
            // Coded data: up to a marker that is neither a stuffed zero nor a restart.
            let end = rest
                .windows(2)
                .position(|w| w[0] == 0xff && !matches!(w[1], 0 | 0xd0..=0xd7 | 0xff))
                .unwrap_or(rest.len());
            out.extend_from_slice(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out.extend([0xff, 0xd9]);
    Some(out)
}

/// The same PNG (or APNG) with only the chunks that are needed to draw it.
pub fn strip_png(file: &[u8]) -> Option<Vec<u8>> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const KEEP: &[&[u8; 4]] = &[
        b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"cICP",
        b"sBIT", b"bKGD", b"pHYs", b"acTL", b"fcTL", b"fdAT",
    ];
    let mut rest = file.strip_prefix(SIGNATURE)?;
    let mut out = SIGNATURE.to_vec();
    while !rest.is_empty() {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let chunk = rest.get(..len.checked_add(12)?)?;
        let kind = &chunk[4..8];
        if KEEP.iter().any(|k| kind == *k) {
            out.extend_from_slice(chunk);
        }
        rest = &rest[chunk.len()..];
        if kind == b"IEND" {
            return Some(out);
        }
    }
    None
}

/// The same WEBP with only the chunks that are needed to draw it.
pub fn strip_webp(file: &[u8]) -> Option<Vec<u8>> {
    const KEEP: &[&[u8; 4]] = &[b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANIM", b"ANMF", b"ICCP"];
    if !file.starts_with(b"RIFF") || file.get(8..12)? != b"WEBP" {
        return None;
    }
    let end = 8 + u32::from_le_bytes(file.get(4..8)?.try_into().ok()?) as usize;
    let mut rest = file.get(12..end.min(file.len()))?;
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    while rest.len() >= 8 {
        let len = u32::from_le_bytes(rest[4..8].try_into().ok()?) as usize;
        let whole = len.checked_add(8 + (len & 1))?.min(rest.len());
        if len.checked_add(8)? > rest.len() {
            return None;
        }
        if KEEP.iter().any(|k| rest[..4] == k[..]) {
            let at = out.len();
            out.extend_from_slice(&rest[..whole]);
            if &rest[..4] == b"VP8X" {
                // The flags that say there is EXIF and XMP.
                *out.get_mut(at + 8)? &= !0x0c;
            }
        }
        rest = &rest[whole..];
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(marker: u8, body: &[u8]) -> Vec<u8> {
        let mut s = vec![0xff, marker];
        s.extend((body.len() as u16 + 2).to_be_bytes());
        s.extend_from_slice(body);
        s
    }

    #[test]
    fn jpeg_is_read_and_stripped() {
        let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0secret";
        let mut f = vec![0xff, 0xd8];
        f.extend(seg(0xe1, exif));
        f.extend(seg(0xfe, b"secret"));
        f.extend(seg(0xc0, &[8, 0, 2, 0, 3, 3]));
        f.extend(*b"\xff\xda\0\x02pixels\xff\xd9");
        let j = jpeg(&f).unwrap();
        assert_eq!((j.w, j.h, j.components, j.orientation), (3, 2, 3, 6));
        let s = strip_jpeg(&f).unwrap();
        assert!(!s.windows(6).any(|w| w == b"secret"));
        assert_eq!(jpeg(&s).unwrap().orientation, 6);
        assert!(s.ends_with(b"pixels\xff\xd9"));
        for cut in 0..20 {
            let _ = jpeg(&f[..cut]);
            assert!(strip_jpeg(&f[..cut]).is_none());
        }
    }

    #[test]
    fn nothing_survives_between_scans_or_after_the_end() {
        let mut f = vec![0xff, 0xd8];
        f.extend(seg(0xe0, b"JFIF\0\x01\x02\0\0\x01\0\x01\x01\x01SECRET-thumb"));
        f.extend(seg(0xe0, b"JFXX\0SECRET"));
        f.extend(seg(0xc2, &[8, 0, 2, 0, 3, 3]));
        f.extend(seg(0xda, &[1, 2, 3]));
        f.extend(*b"ab\xff\0cd\xff\xd0ef");
        f.extend(seg(0xfe, b"SECRET"));
        f.extend(seg(0xda, &[1, 2, 3]));
        f.extend(*b"gh\xff\xd9");
        f.extend(*b"\xff\xd8SECRET second picture and a video");
        let s = strip_jpeg(&f).unwrap();
        assert!(!s.windows(6).any(|w| w == b"SECRET"));
        assert!(s.windows(10).any(|w| w == b"ab\xff\0cd\xff\xd0ef"));
        assert!(s.ends_with(b"gh\xff\xd9"));
    }

    #[test]
    fn webp_keeps_only_what_is_drawn() {
        let chunk = |k: &[u8], d: &[u8]| {
            let mut c = k.to_vec();
            c.extend((d.len() as u32).to_le_bytes());
            c.extend_from_slice(d);
            c.extend(vec![0; d.len() % 2]);
            c
        };
        let body = [
            chunk(b"VP8X", &[0x0c, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            chunk(b"VP8 ", b"pix"),
            chunk(b"EXIF", b"SECRET"),
            chunk(b"XMP ", b"SECRET"),
            chunk(b"junk", b"SECRET"),
        ]
        .concat();
        let mut f = b"RIFF".to_vec();
        f.extend((body.len() as u32 + 4).to_le_bytes());
        f.extend(*b"WEBP");
        f.extend(body);
        f.extend(*b"SECRET after the end");
        let s = strip_webp(&f).unwrap();
        assert!(!s.windows(6).any(|w| w == b"SECRET"));
        assert_eq!(s[20], 0);
        assert!(s.windows(3).any(|w| w == b"pix"));
    }

    #[test]
    fn png_is_stripped() {
        let chunk = |k: &[u8], d: &[u8]| {
            let mut c = (d.len() as u32).to_be_bytes().to_vec();
            c.extend_from_slice(k);
            c.extend_from_slice(d);
            c.extend([0; 4]);
            c
        };
        let mut f = b"\x89PNG\r\n\x1a\n".to_vec();
        f.extend(chunk(b"IHDR", &[1; 13]));
        let clean_start = f.clone();
        f.extend(chunk(b"tEXt", b"secret"));
        f.extend(chunk(b"prVt", b"secret"));
        f.extend(chunk(b"IEND", b""));
        let s = strip_png(&f).unwrap();
        assert_eq!(s, [clean_start, chunk(b"IEND", b"")].concat());
        assert!(strip_png(&f[..f.len() - 1]).is_none());
    }
}
