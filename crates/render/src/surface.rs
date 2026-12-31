//! The pixels of one wheel, and drawing only what differs from the frame before.

use std::sync::Arc;

use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, Pixmap, PixmapMut, PixmapPaint,
    Stroke, Transform,
};
use whirl_app::look::Rgba;

/// Larger sides are refused: 4096 is 64 MB.
const LARGEST: u32 = 4096;

/// A rectangle of pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The order of the bytes of a pixel. Both are premultiplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Rgba,
    Bgra,
}

/// One thing to draw, in pixels.
#[derive(PartialEq)]
pub(crate) enum Item {
    Fill {
        path: Path,
        colour: Rgba,
        /// It is a line of words.
        text: bool,
    },
    /// With round ends and joins.
    Stroke {
        path: Path,
        width: f32,
        colour: Rgba,
    },
    /// An icon or a picture. With a `tint` only its alpha counts.
    Image {
        pixels: Arc<Pixmap>,
        tint: Option<Rgba>,
        opacity: f32,
        at: Transform,
    },
}

/// The corners `[left, top, right, bottom]` of the pixels an item can touch.
fn corners(item: &Item) -> [f32; 4] {
    match item {
        Item::Fill { path, .. } => {
            let b = path.bounds();
            [
                b.left() - 1.0,
                b.top() - 1.0,
                b.right() + 1.0,
                b.bottom() + 1.0,
            ]
        }
        Item::Stroke { path, width, .. } => {
            let (b, m) = (path.bounds(), width / 2.0 + 1.0);
            [b.left() - m, b.top() - m, b.right() + m, b.bottom() + m]
        }
        Item::Image { pixels, at, .. } => {
            let (w, h) = (pixels.width() as f32, pixels.height() as f32);
            let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for (x, y) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
                let px = at.sx * x + at.kx * y + at.tx;
                let py = at.ky * x + at.sy * y + at.ty;
                out = [
                    out[0].min(px - 1.0),
                    out[1].min(py - 1.0),
                    out[2].max(px + 1.0),
                    out[3].max(py + 1.0),
                ];
            }
            out
        }
    }
}

fn paint(colour: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    let channel = |v: f32| v.clamp(0.0, 1.0);
    let colour = Color::from_rgba(
        channel(colour.r),
        channel(colour.g),
        channel(colour.b),
        channel(colour.a),
    );
    paint.set_color(colour.unwrap_or(Color::TRANSPARENT));
    paint.anti_alias = true;
    paint
}

/// `pixels` in the colour `tint`, its alpha kept.
fn tinted(pixels: &Pixmap, tint: Rgba) -> Pixmap {
    let mut out = pixels.clone();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    let (r, g, b, a) = (byte(tint.r), byte(tint.g), byte(tint.b), byte(tint.a));
    for pixel in out.data_mut().as_chunks_mut::<4>().0.iter_mut() {
        let alpha = (u32::from(pixel[3]) * a + 127) / 255;
        for (value, channel) in pixel.iter_mut().zip([r, g, b]) {
            *value = ((channel * alpha + 127) / 255) as u8;
        }
        pixel[3] = alpha as u8;
    }
    out
}

/// Draws `item` with everything moved by `(x, y)`.
fn draw(out: &mut PixmapMut<'_>, item: &Item, (x, y): (f32, f32)) {
    let by = Transform::from_translate(x, y);
    match item {
        Item::Fill { path, colour, .. } => {
            out.fill_path(path, &paint(*colour), FillRule::Winding, by, None);
        }
        Item::Stroke {
            path,
            width,
            colour,
        } => {
            let stroke = Stroke {
                width: *width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            out.stroke_path(path, &paint(*colour), &stroke, by, None);
        }
        Item::Image {
            pixels,
            tint,
            opacity,
            at,
        } => {
            let coloured = tint.map(|tint| tinted(pixels, tint));
            let pixels: &Pixmap = coloured.as_ref().unwrap_or(pixels);
            let at = at.post_translate(x, y);
            let whole = at.kx == 0.0
                && at.ky == 0.0
                && at.sx == 1.0
                && at.sy == 1.0
                && at.tx.fract() == 0.0
                && at.ty.fract() == 0.0;
            let how = PixmapPaint {
                opacity: opacity.clamp(0.0, 1.0),
                quality: if whole {
                    FilterQuality::Nearest
                } else {
                    FilterQuality::Bilinear
                },
                ..PixmapPaint::default()
            };
            out.draw_pixmap(0, 0, pixels.as_ref(), &how, at, None);
        }
    }
}

/// The smallest rectangle of a `side` square that holds every item of one list that is not in
/// the other.
fn changed(old: &[Item], new: &[Item], side: u32) -> Option<Rect> {
    let mut kept = vec![false; old.len()];
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let add = |out: &mut [f32; 4], item: &Item| {
        let c = corners(item);
        *out = [
            out[0].min(c[0]),
            out[1].min(c[1]),
            out[2].max(c[2]),
            out[3].max(c[3]),
        ];
    };
    // Items keep their order, so the match of the next one is looked for after the last.
    let mut from = 0;
    for item in new {
        match (from..old.len()).find(|&i| old[i] == *item) {
            Some(i) => {
                kept[i] = true;
                from = i + 1;
            }
            None => add(&mut out, item),
        }
    }
    for (item, kept) in old.iter().zip(kept) {
        if !kept {
            add(&mut out, item);
        }
    }
    let clamp = |v: f32| v.clamp(0.0, side as f32);
    let (left, top) = (clamp(out[0].floor()) as u32, clamp(out[1].floor()) as u32);
    let (right, bottom) = (clamp(out[2].ceil()) as u32, clamp(out[3].ceil()) as u32);
    (right > left && bottom > top).then(|| Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// A square of premultiplied RGBA pixels, with what it shows.
pub struct Surface {
    size: u32,
    /// `None` after `trim`.
    pixels: Option<Pixmap>,
    items: Vec<Item>,
}

impl Surface {
    /// A transparent square of `size` pixels, 1 to 4096.
    pub fn new(size: u32) -> Option<Self> {
        let pixels = (size <= LARGEST).then(|| Pixmap::new(size, size))??;
        Some(Self {
            size,
            pixels: Some(pixels),
            items: Vec::new(),
        })
    }

    /// Its side in pixels.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The pixels, `size` rows of `size * 4` bytes, premultiplied RGBA. `None` after `trim`
    /// until the next drawing.
    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.pixels.as_ref()
    }

    /// Gives the pixels back. The next drawing draws everything.
    pub fn trim(&mut self) {
        self.pixels = None;
        self.items = Vec::new();
    }

    /// Bytes of pixels held.
    pub fn held_bytes(&self) -> usize {
        self.pixels.as_ref().map_or(0, |p| p.data().len())
    }

    /// Writes the pixels of `rect` to their places in `out`, a picture of the whole surface with
    /// rows of `row` bytes. False, and nothing written, when `out`, `row` or `rect` do not fit.
    pub fn copy_to(&self, out: &mut [u8], row: usize, order: Order, rect: Rect) -> bool {
        let size = self.size as usize;
        let (x, y) = (rect.x as usize, rect.y as usize);
        let (width, height) = (rect.width as usize, rect.height as usize);
        let Some(pixels) = self.pixels.as_ref() else {
            return false;
        };
        if x + width > size || y + height > size || row < size * 4 || height == 0 {
            return false;
        }
        if out.len() < (y + height - 1) * row + (x + width) * 4 {
            return false;
        }
        for line in y..y + height {
            let from = &pixels.data()[(line * size + x) * 4..][..width * 4];
            let to = &mut out[line * row + x * 4..][..width * 4];
            to.copy_from_slice(from);
            if order == Order::Bgra {
                for pixel in to.as_chunks_mut::<4>().0.iter_mut() {
                    pixel.swap(0, 2);
                }
            }
        }
        true
    }

    /// Draws `items` where they differ from what is shown.
    pub(crate) fn show(&mut self, items: Vec<Item>) -> Option<Rect> {
        let size = self.size;
        let whole = Rect {
            x: 0,
            y: 0,
            width: size,
            height: size,
        };
        let fresh = self.pixels.is_none();
        let pixels = match &mut self.pixels {
            Some(pixels) => pixels,
            none => none.insert(Pixmap::new(size, size)?),
        };
        let rect = if fresh {
            Some(whole)
        } else {
            changed(&self.items, &items, size)
        };
        let old = std::mem::replace(&mut self.items, items);
        drop(old);
        let rect = rect?;
        let (x, y) = (rect.x as f32, rect.y as f32);
        let (right, bottom) = (x + rect.width as f32, y + rect.height as f32);
        let inside = self.items.iter().filter(|item| {
            let c = corners(item);
            c[0] < right && c[2] > x && c[1] < bottom && c[3] > y
        });
        if rect == whole {
            pixels.fill(Color::TRANSPARENT);
            let mut out = pixels.as_mut();
            for item in inside {
                draw(&mut out, item, (0.0, 0.0));
            }
        } else {
            let mut tile = Pixmap::new(rect.width, rect.height)?;
            let mut out = tile.as_mut();
            for item in inside {
                draw(&mut out, item, (-x, -y));
            }
            let width = rect.width as usize * 4;
            for (line, from) in tile.data().chunks_exact(width).enumerate() {
                let at = ((rect.y as usize + line) * size as usize + rect.x as usize) * 4;
                pixels.data_mut()[at..at + width].copy_from_slice(from);
            }
        }
        Some(rect)
    }
}

impl Surface {
    /// Where the words of the picture on it are, one rectangle per line of text.
    pub fn text_areas(&self) -> Vec<Rect> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Fill {
                    path, text: true, ..
                } => {
                    let b = path.bounds();
                    let x = b.left().floor().max(0.0) as u32;
                    let y = b.top().floor().max(0.0) as u32;
                    Some(Rect {
                        x,
                        y,
                        width: (b.right().ceil() as u32).min(self.size).saturating_sub(x),
                        height: (b.bottom().ceil() as u32).min(self.size).saturating_sub(y),
                    })
                }
                _ => None,
            })
            .collect()
    }
}
