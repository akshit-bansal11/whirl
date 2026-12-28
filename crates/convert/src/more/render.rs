//! A tiny software renderer for the PNG preview: one view from above and the side, flat light.

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

use super::mesh::{Mesh, Up, WHITE, normal_of};
use crate::{Ctx, Error};

const SIZE: usize = 800;
/// Pixels looked at in all, so that many large triangles cannot take for ever.
const WORK: u64 = 2_000_000_000;

fn view(p: [f32; 3], up: Option<Up>) -> [f32; 3] {
    let [x, y, z] = match up {
        Some(Up::Y) => [p[0], -p[2], p[1]],
        _ => p,
    };
    // Turned by 45 degrees, then seen from 30 degrees above. Right, up, towards the eye.
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let (x, y) = (x * c - y * s, x * s + y * c);
    let (s, c) = std::f32::consts::FRAC_PI_6.sin_cos();
    [x, z * c + y * s, z * s - y * c]
}

pub(super) fn png(mesh: &Mesh, ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let points: Vec<[f32; 3]> = mesh.positions.iter().map(|&p| view(p, mesh.up)).collect();
    let mut low = [f32::MAX; 2];
    let mut high = [f32::MIN; 2];
    for p in &points {
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let span = (high[0] - low[0]).max(high[1] - low[1]);
    if !(span > 0.0 && span.is_finite()) {
        return Err(Error::new(
            "This model is too flat or too large for a picture",
        ));
    }
    let scale = (SIZE - 40) as f32 / span;
    let half = SIZE as f32 / 2.0;
    let screen = |p: [f32; 3]| {
        [
            half + (p[0] - (low[0] + high[0]) / 2.0) * scale,
            half - (p[1] - (low[1] + high[1]) / 2.0) * scale,
            p[2],
        ]
    };
    // Rows of RGB with the filter byte of PNG in front, white to start with.
    let stride = SIZE * 3 + 1;
    let mut image = vec![255u8; stride * SIZE];
    for row in image.chunks_mut(stride) {
        row[0] = 0;
    }
    let mut depth = vec![f32::MIN; SIZE * SIZE];
    let mut work = 0u64;
    for (done, t) in mesh.triangles.iter().enumerate() {
        if done % 4096 == 0 && ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        let [a, b, c] = t.map(|i| points[i as usize]);
        let light = 0.35 + 0.65 * normal_of(a, b, c)[2].abs();
        let color = t.map(|i| *mesh.colors.get(i as usize).unwrap_or(&[120, 150, 190, 255]));
        let flat = color.iter().all(|c| *c == WHITE);
        let [a, b, c] = [screen(a), screen(b), screen(c)];
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        let bound = |v: f32| (v.max(0.0) as usize).min(SIZE - 1);
        let xs = bound(a[0].min(b[0]).min(c[0]))..=bound(a[0].max(b[0]).max(c[0]).ceil());
        let ys = bound(a[1].min(b[1]).min(c[1]))..=bound(a[1].max(b[1]).max(c[1]).ceil());
        work += (xs.clone().count() * ys.clone().count()) as u64;
        if work > WORK {
            return Err(Error::new("This model is too heavy for a picture"));
        }
        for y in ys {
            for x in xs.clone() {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let edge = |m: [f32; 3], n: [f32; 3]| {
                    ((n[0] - m[0]) * (p[1] - m[1]) - (n[1] - m[1]) * (p[0] - m[0])) / area
                };
                let w = [edge(b, c), edge(c, a), edge(a, b)];
                if w.iter().any(|&v| v < -1e-4) {
                    continue;
                }
                let z = w[0] * a[2] + w[1] * b[2] + w[2] * c[2];
                if z <= depth[y * SIZE + x] {
                    continue;
                }
                depth[y * SIZE + x] = z;
                for k in 0..3 {
                    let mixed: f32 = (0..3).map(|i| w[i] * f32::from(color[i][k])).sum();
                    let shade = if flat { 200.0 } else { mixed };
                    image[y * stride + 1 + x * 3 + k] = (shade * light).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    encode(&image)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend(kind);
    out.extend(data);
    out.extend(crc.sum().to_be_bytes());
}

fn encode(rows: &[u8]) -> Result<Vec<u8>, Error> {
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(rows)?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::new();
    head.extend((SIZE as u32).to_be_bytes());
    head.extend((SIZE as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed.finish()?);
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
