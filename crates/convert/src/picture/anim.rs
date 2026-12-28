//! GIF and APNG with all their frames, each composed to the whole canvas.

use std::io::Cursor;
use std::num::NonZeroU64;

use super::img::Img;
use crate::Error;

pub struct Frame {
    pub img: Img,
    pub delay_ms: u32,
}

/// Bytes that all frames of one animation may take together.
const BUDGET: u64 = 1 << 30;

fn broken<E>(_: E) -> Error {
    Error::new("This picture is damaged")
}

fn check(w: u32, h: u32, frames: usize, max_pixels: u64) -> Result<(), Error> {
    let pixels = u64::from(w) * u64::from(h);
    if pixels == 0 || pixels > max_pixels || pixels * 4 * (frames as u64 + 1) > BUDGET {
        return Err(Error::new("The picture is too large"));
    }
    Ok(())
}

/// Draws `part` at (left, top), over what is there or in place of it.
fn draw(canvas: &mut Img, part: &[u8], left: u32, top: u32, w: u32, h: u32, over: bool) {
    for y in 0..h.min(canvas.h.saturating_sub(top)) {
        for x in 0..w.min(canvas.w.saturating_sub(left)) {
            let at = (y as usize * w as usize + x as usize) * 4;
            let Some(p) = part.get(at..at + 4) else {
                return;
            };
            let mut p = [p[0], p[1], p[2], p[3]];
            if over && p[3] < 255 {
                let below = canvas.get(left + x, top + y);
                let (a, b) = (
                    u32::from(p[3]),
                    u32::from(below[3]) * (255 - u32::from(p[3])) / 255,
                );
                if a + b == 0 {
                    continue;
                }
                for c in 0..3 {
                    p[c] = ((u32::from(p[c]) * a + u32::from(below[c]) * b) / (a + b)) as u8;
                }
                p[3] = (a + b) as u8;
            }
            canvas.put(left + x, top + y, p);
        }
    }
}

fn clear(canvas: &mut Img, left: u32, top: u32, w: u32, h: u32) {
    for y in top..top.saturating_add(h).min(canvas.h) {
        for x in left..left.saturating_add(w).min(canvas.w) {
            canvas.put(x, y, [0; 4]);
        }
    }
}

pub fn read_gif(file: &[u8], max_pixels: u64) -> Result<Vec<Frame>, Error> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    options.set_memory_limit(gif::MemoryLimit::Bytes(
        NonZeroU64::new(BUDGET).ok_or_else(|| Error::new("No memory"))?,
    ));
    let mut reader = options.read_info(file).map_err(broken)?;
    let (w, h) = (u32::from(reader.width()), u32::from(reader.height()));
    check(w, h, 1, max_pixels)?;
    let mut canvas = Img::new(w, h, [0; 4]);
    let mut frames = Vec::new();
    while let Some(part) = reader.read_next_frame().map_err(broken)? {
        check(w, h, frames.len() + 1, max_pixels)?;
        let before = (part.dispose == gif::DisposalMethod::Previous).then(|| canvas.clone());
        let (left, top) = (u32::from(part.left), u32::from(part.top));
        let (pw, ph) = (u32::from(part.width), u32::from(part.height));
        draw(&mut canvas, &part.buffer, left, top, pw, ph, true);
        frames.push(Frame {
            img: canvas.clone(),
            delay_ms: u32::from(part.delay) * 10,
        });
        if part.dispose == gif::DisposalMethod::Background {
            clear(&mut canvas, left, top, pw, ph);
        }
        if let Some(before) = before {
            canvas = before;
        }
    }
    if frames.is_empty() {
        return Err(Error::new("This picture is damaged"));
    }
    Ok(frames)
}

pub fn write_gif(frames: &[Frame]) -> Result<Vec<u8>, Error> {
    let first = &frames.first().ok_or_else(|| Error::new("No picture"))?.img;
    let (Ok(w), Ok(h)) = (u16::try_from(first.w), u16::try_from(first.h)) else {
        return Err(Error::new("The picture is too large for GIF"));
    };
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, &[]).map_err(broken)?;
        if frames.len() > 1 {
            encoder.set_repeat(gif::Repeat::Infinite).map_err(broken)?;
        }
        for f in frames {
            let mut px = f.img.px.clone();
            let mut frame = gif::Frame::from_rgba_speed(w, h, &mut px, 10);
            frame.delay = u16::try_from(f.delay_ms / 10).unwrap_or(u16::MAX);
            frame.dispose = gif::DisposalMethod::Background;
            encoder.write_frame(&frame).map_err(broken)?;
        }
    }
    Ok(out)
}

/// The frames of an animated PNG; `None` for a still one.
pub fn read_apng(file: &[u8], max_pixels: u64) -> Result<Option<Vec<Frame>>, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(broken)?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    let Some(count) = info.animation_control.map(|a| a.num_frames) else {
        return Ok(None);
    };
    // A default picture that is not part of the animation comes first and is skipped.
    let skip_first = info.frame_control.is_none();
    check(w, h, count as usize, max_pixels)?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or_else(|| broken(()))?];
    if skip_first {
        reader.next_frame(&mut buffer).map_err(broken)?;
    }
    let mut canvas = Img::new(w, h, [0; 4]);
    let mut frames = Vec::new();
    for _ in 0..count {
        let out = reader.next_frame(&mut buffer).map_err(broken)?;
        let control = *reader
            .info()
            .frame_control
            .as_ref()
            .ok_or_else(|| broken(()))?;
        let data = &buffer[..out.buffer_size()];
        let rgba: Vec<u8> = match out.color_type {
            png::ColorType::Rgba => data.to_vec(),
            png::ColorType::GrayscaleAlpha => data
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            _ => return Err(broken(())),
        };
        let before = (control.dispose_op == png::DisposeOp::Previous).then(|| canvas.clone());
        let (left, top) = (control.x_offset, control.y_offset);
        let over = control.blend_op == png::BlendOp::Over;
        draw(&mut canvas, &rgba, left, top, out.width, out.height, over);
        let den = if control.delay_den == 0 {
            100
        } else {
            u32::from(control.delay_den)
        };
        frames.push(Frame {
            img: canvas.clone(),
            delay_ms: u32::from(control.delay_num) * 1000 / den,
        });
        if control.dispose_op == png::DisposeOp::Background {
            clear(&mut canvas, left, top, out.width, out.height);
        }
        if let Some(before) = before {
            canvas = before;
        }
    }
    Ok(Some(frames))
}

pub fn write_apng(frames: &[Frame]) -> Result<Vec<u8>, Error> {
    let first = &frames.first().ok_or_else(|| Error::new("No picture"))?.img;
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, first.w, first.h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .set_animated(frames.len() as u32, 0)
            .map_err(broken)?;
        let mut writer = encoder.write_header().map_err(broken)?;
        for f in frames {
            let delay = u16::try_from(f.delay_ms).unwrap_or(u16::MAX);
            writer.set_frame_delay(delay, 1000).map_err(broken)?;
            writer.write_image_data(&f.img.px).map_err(broken)?;
        }
        writer.finish().map_err(broken)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two() -> Vec<Frame> {
        [[255, 0, 0, 255], [0, 0, 255, 255]]
            .map(|c| Frame {
                img: Img::new(3, 2, c),
                delay_ms: 200,
            })
            .into()
    }

    #[test]
    fn frames_survive_gif_and_apng() {
        let gif = read_gif(&write_gif(&two()).unwrap(), 100).unwrap();
        let apng = read_apng(&write_apng(&two()).unwrap(), 100)
            .unwrap()
            .unwrap();
        for frames in [gif, apng] {
            assert_eq!(frames.len(), 2);
            assert_eq!(frames[1].img, Img::new(3, 2, [0, 0, 255, 255]));
            assert_eq!(frames[0].delay_ms, 200);
        }
        assert!(read_gif(b"GIF89a\x01", 100).is_err());
        assert!(read_gif(&write_gif(&two()).unwrap(), 5).is_err());
    }
}
