//! JPEG XL, read with `jxl-oxide`.

use jxl_oxide::{AllocTracker, JxlImage};

use super::img::Img;
use crate::Error;

/// The first frame, with its RGB colour profile.
pub fn decode(file: &[u8], max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    let broken = |_| Error::new("This JXL picture cannot be read");
    let image = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(1 << 30))
        .read(file)
        .map_err(broken)?;
    let (w, h) = (image.width(), image.height());
    if u64::from(w) * u64::from(h) > max_pixels {
        return Err(Error::new("The picture is too large"));
    }
    let buffer = image.render_frame(0).map_err(broken)?.image_all_channels();
    let channels = buffer.channels();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    // 1 grey, 2 grey and alpha, 3 colour, 4 colour and alpha.
    let px = buffer
        .buf()
        .chunks_exact(channels.max(1))
        .flat_map(|p| match *p {
            [g] => [byte(g), byte(g), byte(g), 255],
            [g, a] => [byte(g), byte(g), byte(g), byte(a)],
            [r, g, b] => [byte(r), byte(g), byte(b), 255],
            [r, g, b, a, ..] => [byte(r), byte(g), byte(b), byte(a)],
            [] => [0; 4],
        })
        .collect();
    let icc = image.rendered_icc();
    let icc = if icc.get(16..20) == Some(b"RGB ".as_slice()) {
        icc
    } else {
        Vec::new()
    };
    Ok((Img { w, h, px }, icc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_tiny_file_and_refuses_a_broken_one() {
        // The one-pixel file that web pages use to find out whether a browser reads JXL.
        let file = [
            0xff, 0x0a, 0x08, 0x10, 0xb0, 0x12, 0x08, 0x08, 0x10, 0x00, 0x5c, 0x00, 0x4b, 0x12,
            0xc5, 0x82, 0x45, 0x80, 0x1c, 0xbd, 0x31, 0xaa, 0x70, 0x81, 0x09, 0x5d, 0x2a, 0x0e,
            0x9f, 0x74, 0xd5, 0x37, 0xbf, 0xe5, 0x03,
        ];
        let (img, _) = decode(&file, 10_000).unwrap();
        assert_eq!(img.px.len(), img.w as usize * img.h as usize * 4);
        assert!(decode(&file[..6], 100).is_err());
        assert!(decode(b"\xff\x0a", 100).is_err());
    }
}
