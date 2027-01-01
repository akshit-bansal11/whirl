//! The same states drawn by this painter and by the one of the other systems, side by side. Run
//! here, both use the same fonts.

use std::path::{Path, PathBuf};

use whirl_render::tiny_skia::{Color, IntSize, Pixmap, PixmapPaint, Transform};
use whirl_render::{Frame as Drawing, Renderer, Surface as Portable};

use super::{Colours, Frame, Painter, rgb, shared};

#[path = "../../crates/render/tests/states.rs"]
mod states;

/// The pixels of Direct2D, BGRA, as a picture of the same kind as the other painter's.
fn picture(bgra: &[u8], size: u32) -> Pixmap {
    let mut rgba = bgra.to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0.iter_mut() {
        pixel.swap(0, 2);
    }
    let size = IntSize::from_wh(size, size).expect("size");
    Pixmap::from_vec(rgba, size).expect("picture")
}

fn side_by_side(path: &Path, a: &Pixmap, b: &Pixmap) {
    let (w, h) = (a.width(), a.height());
    let mut out = Pixmap::new(w * 2 + 8, h).expect("picture");
    out.fill(Color::from_rgba8(128, 128, 128, 255));
    for (x, picture) in [(0, a), (w as i32 + 8, b)] {
        let how = PixmapPaint::default();
        out.draw_pixmap(x, 0, picture.as_ref(), &how, Transform::identity(), None);
    }
    out.save_png(path).expect("png");
}

#[test]
fn the_two_painters_draw_the_same_wheel() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pictures/compare");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    let mut renderer = Renderer::new();
    let mut bad = Vec::new();
    // A light contrast theme, on the states with shades and the third level.
    let contrast = Colours {
        disc: rgb(0xffffff),
        hub: rgb(0xffffff),
        text: rgb(0x000000),
        sub: rgb(0x000000),
        groove: Default::default(),
        rim: rgb(0x000000),
        dim: rgb(0x600000),
        contrast: Some((rgb(0x37006e), rgb(0xffffff))),
    };
    let mut cases = Vec::new();
    for (name, state, sizes) in states::pictured() {
        cases.push((name.to_owned(), state, sizes, Colours::slate()));
    }
    for (name, state) in states::ringed_states() {
        let sizes: &[u32] = &[780];
        cases.push((format!("{name}-contrast"), state, sizes, contrast));
    }
    for (name, state, sizes, colours) in cases {
        for &size in sizes {
            let surface = painter.surface(size).expect("surface");
            painter
                .draw(&surface, &state, Frame::default(), &colours)
                .expect("draw");
            let ours = picture(surface.pixels(), size);
            let mut other = Portable::new(size).expect("surface");
            let same = shared(&colours);
            renderer.draw(&mut other, &state, Drawing::default(), &same);
            let theirs = other.pixmap().expect("pixels");
            side_by_side(&out.join(format!("{name}-{size}.png")), &ours, theirs);

            // Text is smoothed by two different hands: its places are left out of the pixel
            // test and compared by where their ink is.
            let texts = other.text_areas();
            let side = size as usize;
            let in_text = |x: usize, y: usize| {
                texts.iter().any(|r| {
                    x + 3 >= r.x as usize
                        && x < (r.x + r.width + 3) as usize
                        && y + 3 >= r.y as usize
                        && y < (r.y + r.height + 3) as usize
                })
            };
            let (mut sum, mut far, mut counted) = (0u64, 0u32, 0u32);
            let pairs = ours
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(theirs.data().as_chunks::<4>().0.iter());
            for (i, (a, b)) in pairs.enumerate() {
                if in_text(i % side, i / side) {
                    continue;
                }
                let worst = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
                let worst = worst.unwrap_or(0);
                sum += u64::from(worst);
                far += u32::from(worst > 48);
                counted += 1;
            }
            let mean = sum as f64 / f64::from(counted.max(1));
            let share = f64::from(far) / f64::from(counted.max(1));
            println!(
                "{name}-{size}: mean difference {mean:.2}, far pixels {:.2} %",
                share * 100.0
            );
            if mean > 3.0 || share > 0.015 {
                bad.push(format!("{name}-{size}: {mean:.2} {share:.4}"));
            }

            for area in &texts {
                let ink = |picture: &Pixmap| ink(picture, *area);
                let (Some(a), Some(b)) = (ink(&ours), ink(theirs)) else {
                    bad.push(format!("{name}-{size}: no ink in {area:?}"));
                    continue;
                };
                let k = size as f32 / 520.0;
                let moved = ((a[0] + a[2]) - (b[0] + b[2])).abs() / 2.0;
                let down = ((a[1] + a[3]) - (b[1] + b[3])).abs() / 2.0;
                let (tall, other_tall) = (a[3] - a[1], b[3] - b[1]);
                let (wide, other_wide) = (a[2] - a[0], b[2] - b[0]);
                if moved > 4.0 * k
                    || down > 3.0 * k
                    || (tall - other_tall).abs() > 4.0 * k
                    || (wide - other_wide).abs() > wide * 0.15 + 4.0 * k
                {
                    bad.push(format!("{name}-{size}: text {area:?}: {a:?} against {b:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The box `[left, top, right, bottom]` of the pixels of `area` that stand out from what is at
/// its corners.
fn ink(picture: &Pixmap, area: whirl_render::Rect) -> Option<[f32; 4]> {
    let data = picture.data();
    let side = picture.width();
    let pixel = |x: u32, y: u32| &data[((y * side + x) * 4) as usize..][..4];
    let ground = pixel(area.x, area.y);
    let mut out: Option<[f32; 4]> = None;
    for y in area.y..(area.y + area.height).min(side) {
        for x in area.x..(area.x + area.width).min(side) {
            let far = pixel(x, y)
                .iter()
                .zip(ground)
                .any(|(a, b)| a.abs_diff(*b) > 60);
            if far {
                let (x, y) = (x as f32, y as f32);
                let b = out.unwrap_or([x, y, x, y]);
                out = Some([b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]);
            }
        }
    }
    out
}
