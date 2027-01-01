//! ICO and ICNS containers. Every size is stored as PNG, which Windows and macOS both read.

/// Sizes written to an ICO when none are chosen.
pub const ICO_SIZES: [u32; 6] = [16, 32, 48, 64, 128, 256];
/// ICNS entry types and the pixel size each holds.
pub const ICNS_TYPES: [(&[u8; 4], u32); 7] = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
];

/// `entries` are (size, PNG bytes) with sizes from 1 to 256.
pub fn ico(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend((entries.len() as u16).to_le_bytes());
    let mut at = 6 + 16 * entries.len() as u32;
    for (size, png) in entries {
        // A size of 256 is stored as 0.
        let side = (*size % 256) as u8;
        out.extend([side, side, 0, 0, 1, 0, 32, 0]);
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        at += png.len() as u32;
    }
    for (_, png) in entries {
        out.extend_from_slice(png);
    }
    out
}

/// Windows reads a cursor when it is told that it is an icon: the two differ only in the type and
/// in the hotspot, which lies where an icon has its planes and bits.
pub fn cursor_as_icon(file: &mut [u8]) {
    if file.len() < 6 || file[..4] != [0, 0, 2, 0] {
        return;
    }
    file[2] = 1;
    let count = usize::from(u16::from_le_bytes([file[4], file[5]]));
    for entry in file[6..].as_chunks_mut::<16>().0.iter_mut().take(count) {
        entry[4..8].copy_from_slice(&[1, 0, 32, 0]);
    }
}

/// `entries` are (type, PNG bytes).
pub fn icns(entries: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let total = 8 + entries.iter().map(|(_, p)| 8 + p.len()).sum::<usize>();
    let mut out = b"icns".to_vec();
    out.extend((total as u32).to_be_bytes());
    for (kind, png) in entries {
        out.extend_from_slice(*kind);
        out.extend((8 + png.len() as u32).to_be_bytes());
        out.extend_from_slice(png);
    }
    out
}

/// The largest PNG inside an ICNS file. `None` for a broken file or one with only the old raw
/// or JPEG 2000 entries.
pub fn icns_largest_png(file: &[u8]) -> Option<&[u8]> {
    let mut rest = file.strip_prefix(b"icns")?.get(4..)?;
    let mut best: Option<(u64, &[u8])> = None;
    while rest.len() >= 8 {
        let len = u32::from_be_bytes(rest[4..8].try_into().ok()?) as usize;
        let data = rest.get(8..len)?;
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let side = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
            let area = u64::from(side(16)?) * u64::from(side(20)?);
            if best.is_none_or(|(a, _)| area > a) {
                best = Some((area, data));
            }
        }
        rest = &rest[len..];
    }
    best.map(|(_, d)| d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(side: u32) -> Vec<u8> {
        let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        p.extend(side.to_be_bytes());
        p.extend(side.to_be_bytes());
        p
    }

    #[test]
    fn containers() {
        let i = ico(&[(16, png(16)), (256, png(256))]);
        assert_eq!(&i[..8], &[0, 0, 1, 0, 2, 0, 16, 16]);
        assert_eq!(i[22], 0);
        let at = u32::from_le_bytes(i[18..22].try_into().unwrap()) as usize;
        assert!(i[at..].starts_with(&png(16)));
        let n = icns(&[(b"ic07", png(128)), (b"icp4", png(16))]);
        assert_eq!(icns_largest_png(&n), Some(&png(128)[..]));
        assert_eq!(icns_largest_png(&n[..n.len() - 1]), None);
        assert_eq!(
            icns_largest_png(b"icns\0\0\0\x10abcd\xff\xff\xff\xff"),
            None
        );
    }
}
