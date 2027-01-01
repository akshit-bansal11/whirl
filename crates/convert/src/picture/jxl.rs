//! JPEG XL, read with `jxl-oxide`.

use jxl_oxide::{AllocTracker, InitializeResult, JxlImage};

use super::anim::Frame;
use super::img::Img;
use crate::Error;

/// Bytes that the decoder, and then all frames together, may take.
const BUDGET: u64 = 1 << 30;

fn broken<E>(_: E) -> Error {
    Error::new("This picture is damaged or not in this format")
}

fn too_large() -> Error {
    Error::new("The picture is too large")
}

/// Reads the header, and refuses a picture that is too large before anything of it is decoded.
fn open(file: &[u8], max_pixels: u64) -> Result<JxlImage, Error> {
    let mut start = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(BUDGET as usize))
        .build_uninit();
    let mut buffer = Vec::new();
    let mut chunks = file.chunks(256);
    let mut image = loop {
        buffer.extend_from_slice(chunks.next().ok_or_else(|| broken(()))?);
        let used = start.feed_bytes(&buffer).map_err(broken)?;
        buffer.drain(..used);
        match start.try_init().map_err(broken)? {
            InitializeResult::NeedMoreData(more) => start = more,
            InitializeResult::Initialized(image) => break image,
        }
    };
    if u64::from(image.width()) * u64::from(image.height()) > max_pixels {
        return Err(too_large());
    }
    for chunk in chunks {
        buffer.extend_from_slice(chunk);
        let used = image.feed_bytes(&buffer).map_err(broken)?;
        buffer.drain(..used);
    }
    // A file that was cut off is not shown in part.
    if !image.is_loading_done() {
        return Err(broken(()));
    }
    Ok(image)
}

/// All frames (one for a still picture) with their RGB colour profile.
pub fn decode(file: &[u8], max_pixels: u64) -> Result<(Vec<Frame>, Vec<u8>), Error> {
    let image = open(file, max_pixels)?;
    let (w, h) = (image.width(), image.height());
    let count = image.num_loaded_keyframes();
    if count == 0 {
        return Err(broken(()));
    }
    if u64::from(w) * u64::from(h) * 4 * (count as u64 + 1) > BUDGET {
        return Err(too_large());
    }
    let speed = image
        .image_header()
        .metadata
        .animation
        .as_ref()
        .map(|a| (u64::from(a.tps_numerator), u64::from(a.tps_denominator)));
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut frames = Vec::new();
    for i in 0..count {
        let buffer = image.render_frame(i).map_err(broken)?.image_all_channels();
        let channels = buffer.channels().max(1);
        // 1 grey, 2 grey and alpha, 3 colour, 4 colour and alpha.
        let px = buffer
            .buf()
            .chunks_exact(channels)
            .flat_map(|p| match *p {
                [g] => [byte(g), byte(g), byte(g), 255],
                [g, a] => [byte(g), byte(g), byte(g), byte(a)],
                [r, g, b] => [byte(r), byte(g), byte(b), 255],
                [r, g, b, a, ..] => [byte(r), byte(g), byte(b), byte(a)],
                [] => [0; 4],
            })
            .collect();
        let delay_ms = speed.map_or(0, |(ticks, per)| {
            let duration = image.frame_header(i).map_or(0, |f| u64::from(f.duration));
            u32::try_from(duration * 1000 * per / ticks.max(1)).unwrap_or(u32::MAX)
        });
        frames.push(Frame {
            img: Img { w, h, px },
            delay_ms,
        });
    }
    let icc = image.rendered_icc();
    let icc = if icc.get(16..20) == Some(b"RGB ".as_slice()) {
        icc
    } else {
        Vec::new()
    };
    Ok((frames, icc))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one-pixel file that web pages use to find out whether a browser reads JXL.
    const DOT: [u8; 35] = [
        0xff, 0x0a, 0x08, 0x10, 0xb0, 0x12, 0x08, 0x08, 0x10, 0x00, 0x5c, 0x00, 0x4b, 0x12, 0xc5,
        0x82, 0x45, 0x80, 0x1c, 0xbd, 0x31, 0xaa, 0x70, 0x81, 0x09, 0x5d, 0x2a, 0x0e, 0x9f, 0x74,
        0xd5, 0x37, 0xbf, 0xe5, 0x03,
    ];
    const MOVING: &[u8] = include_bytes!("testdata/animation_spline.jxl");

    #[test]
    fn reads_still_and_moving() {
        let (frames, _) = decode(&DOT, 10_000).unwrap();
        assert_eq!(frames.len(), 1);
        let img = &frames[0].img;
        assert_eq!(img.px.len(), img.w as usize * img.h as usize * 4);

        let (frames, _) = decode(MOVING, 1 << 24).unwrap();
        assert!(frames.len() > 1);
        assert!(frames.iter().all(|f| f.delay_ms > 0));
        assert!(frames.iter().any(|f| f.img != frames[0].img));
    }

    #[test]
    fn refuses_broken_cut_and_large() {
        for bad in [&DOT[..6], &MOVING[..MOVING.len() / 2], b"not a picture"] {
            let error = decode(bad, 1 << 24).err().expect("refused");
            assert_eq!(error.0, "This picture is damaged or not in this format");
        }
        // Refused from the header: the rest of the file is not even there.
        let error = decode(&MOVING[..512], 100).err().expect("refused");
        assert_eq!(error.0, "The picture is too large");
    }
}
