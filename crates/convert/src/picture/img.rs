//! Pixel operations on straight-alpha RGBA.

/// A picture: `px` holds `w * h` RGBA pixels, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Img {
    pub fn new(w: u32, h: u32, fill: [u8; 4]) -> Self {
        Self {
            w,
            h,
            px: fill.repeat(w as usize * h as usize),
        }
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.w as usize + x as usize) * 4;
        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }

    pub fn put(&mut self, x: u32, y: u32, p: [u8; 4]) {
        let i = (y as usize * self.w as usize + x as usize) * 4;
        self.px[i..i + 4].copy_from_slice(&p);
    }

    pub fn opaque(&self) -> bool {
        self.px.as_chunks::<4>().0.iter().all(|p| p[3] == 255)
    }

    fn map(&self, w: u32, h: u32, from: impl Fn(u32, u32) -> (u32, u32)) -> Self {
        let mut out = Self::new(w, h, [0; 4]);
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = from(x, y);
                out.put(x, y, self.get(sx, sy));
            }
        }
        out
    }

    /// `quarters` turns clockwise.
    pub fn rotate(&self, quarters: u32) -> Self {
        let (w, h) = (self.w, self.h);
        match quarters % 4 {
            1 => self.map(h, w, |x, y| (y, h - 1 - x)),
            2 => self.map(w, h, |x, y| (w - 1 - x, h - 1 - y)),
            3 => self.map(h, w, |x, y| (w - 1 - y, x)),
            _ => self.clone(),
        }
    }

    pub fn flip_horizontal(&self) -> Self {
        self.map(self.w, self.h, |x, y| (self.w - 1 - x, y))
    }

    /// Turned as the orientation number of EXIF says.
    #[cfg(not(windows))]
    pub fn upright(self, orientation: i64) -> Self {
        match orientation {
            2 => self.flip_horizontal(),
            3 => self.rotate(2),
            4 => self.flip_vertical(),
            5 => self.rotate(1).flip_horizontal(),
            6 => self.rotate(1),
            7 => self.rotate(3).flip_horizontal(),
            8 => self.rotate(3),
            _ => self,
        }
    }

    pub fn flip_vertical(&self) -> Self {
        self.map(self.w, self.h, |x, y| (x, self.h - 1 - y))
    }

    pub fn greyscale(&mut self) {
        for p in self.px.as_chunks_mut::<4>().0 {
            let l =
                (u32::from(p[0]) * 2126 + u32::from(p[1]) * 7152 + u32::from(p[2]) * 722) / 10000;
            p[..3].fill(l as u8);
        }
    }

    /// Puts the picture on an opaque background.
    pub fn flatten(&mut self, bg: [u8; 3]) {
        for p in self.px.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            for (c, b) in p[..3].iter_mut().zip(bg) {
                *c = ((u32::from(*c) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
            }
            p[3] = 255;
        }
    }

    /// Cuts off the edges that have the colour of the top left pixel.
    pub fn trim(&self) -> Self {
        let edge = self.get(0, 0);
        let near = |p: [u8; 4]| {
            (p[3] == 0 && edge[3] == 0) || p.iter().zip(edge).all(|(a, b)| a.abs_diff(b) <= 8)
        };
        let (mut left, mut top, mut right, mut bottom) = (self.w, self.h, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if !near(self.get(x, y)) {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if right <= left {
            return self.clone();
        }
        self.map(right - left, bottom - top, |x, y| (x + left, y + top))
    }

    /// Area average when shrinking, bilinear when growing. Colours are weighted by alpha.
    pub fn resize(&self, w: u32, h: u32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let xs = spans(self.w, w);
        let ys = spans(self.h, h);
        let mut out = Self::new(w, h, [0; 4]);
        for (y, row) in ys.iter().enumerate() {
            for (x, col) in xs.iter().enumerate() {
                let mut sum = [0f32; 4];
                let mut total = 0f32;
                for &(sy, wy) in row {
                    for &(sx, wx) in col {
                        let p = self.get(sx, sy);
                        let weight = wx * wy;
                        let alpha = weight * f32::from(p[3]);
                        for c in 0..3 {
                            sum[c] += alpha * f32::from(p[c]);
                        }
                        sum[3] += alpha;
                        total += weight;
                    }
                }
                let mut p = [0u8; 4];
                if sum[3] > 0.0 {
                    for c in 0..3 {
                        p[c] = (sum[c] / sum[3]).round() as u8;
                    }
                    p[3] = (sum[3] / total).round() as u8;
                }
                out.put(x as u32, y as u32, p);
            }
        }
        out
    }
}

/// For each output position, the input positions that make it and their weights.
fn spans(from: u32, to: u32) -> Vec<Vec<(u32, f32)>> {
    let scale = from as f32 / to as f32;
    (0..to)
        .map(|i| {
            if scale <= 1.0 {
                let c = ((i as f32 + 0.5) * scale - 0.5).clamp(0.0, (from - 1) as f32);
                let a = c.floor() as u32;
                let t = c - a as f32;
                vec![(a, 1.0 - t), ((a + 1).min(from - 1), t)]
            } else {
                let start = i as f32 * scale;
                let end = start + scale;
                (start.floor() as u32..(end.ceil() as u32).min(from))
                    .map(|s| (s, end.min((s + 1) as f32) - start.max(s as f32)))
                    .collect()
            }
        })
        .collect()
}

/// Puts pictures below each other (`down`) or side by side, centred on a background.
/// `None` when the result would have more than `max_pixels`.
pub fn join(parts: &[Img], down: bool, bg: [u8; 4], max_pixels: u64) -> Option<Img> {
    let along = |i: &Img| u64::from(if down { i.h } else { i.w });
    let across = |i: &Img| if down { i.w } else { i.h };
    let length: u64 = parts.iter().map(along).sum();
    let breadth = parts.iter().map(across).max()?;
    if length.checked_mul(u64::from(breadth))? > max_pixels {
        return None;
    }
    let length = u32::try_from(length).ok()?;
    let (w, h) = if down {
        (breadth, length)
    } else {
        (length, breadth)
    };
    let mut out = Img::new(w, h, bg);
    let mut at = 0;
    for part in parts {
        let off = (breadth - across(part)) / 2;
        for y in 0..part.h {
            for x in 0..part.w {
                let (ox, oy) = if down {
                    (off + x, at + y)
                } else {
                    (at + x, off + y)
                };
                out.put(ox, oy, part.get(x, y));
            }
        }
        at += along(part) as u32;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    fn two() -> Img {
        let mut i = Img::new(2, 1, RED);
        i.put(1, 0, BLUE);
        i
    }

    #[test]
    fn turns_and_flips() {
        let r = two().rotate(1);
        assert_eq!((r.w, r.h, r.get(0, 0), r.get(0, 1)), (1, 2, RED, BLUE));
        assert_eq!(two().rotate(3).get(0, 0), BLUE);
        assert_eq!(two().flip_horizontal().get(0, 0), BLUE);
        assert_eq!(two().rotate(2).rotate(2), two());
    }

    #[test]
    fn resize_averages_and_ignores_clear_colour() {
        assert_eq!(two().resize(1, 1).get(0, 0), [128, 0, 128, 255]);
        let mut i = two();
        i.put(1, 0, [0, 0, 255, 0]);
        assert_eq!(i.resize(1, 1).get(0, 0), [255, 0, 0, 128]);
        assert_eq!(two().resize(4, 2).get(3, 1), BLUE);
    }

    #[test]
    fn trim_flatten_join() {
        let mut i = Img::new(5, 5, RED);
        i.put(2, 3, BLUE);
        assert_eq!(i.trim(), Img::new(1, 1, BLUE));
        let mut c = Img::new(1, 1, [0, 0, 0, 0]);
        c.flatten([9, 8, 7]);
        assert_eq!(c.get(0, 0), [9, 8, 7, 255]);
        let j = join(&[two(), Img::new(4, 1, RED)], true, BLUE, 100).unwrap();
        assert_eq!((j.w, j.h, j.get(0, 0), j.get(1, 0)), (4, 2, BLUE, RED));
        assert!(join(&[two(), two()], false, BLUE, 3).is_none());
    }
}
