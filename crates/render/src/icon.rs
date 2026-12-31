//! Icons through `resvg`, kept as pixels per name, size and place inside a pixel; pictures from
//! PNG files.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use resvg::usvg;
use tiny_skia::{Pixmap, Transform};
use whirl_app::icons::{ICONS, Shape};
use whirl_app::library_icons::DRAWINGS;
use whirl_app::look::PICTURE_SIDE;
use whirl_app::own_icons;
use whirl_app::svg::Segment;
use whirl_core::icon_name::{self, IconName};
use whirl_core::library_names::LIBRARY;

/// Icons drawn during a movement are of many sizes: past this count all are dropped.
const MOST: usize = 256;

#[derive(Clone)]
pub(crate) struct Glyph {
    pub pixels: Arc<Pixmap>,
    /// It keeps its own colours; else only its alpha counts and it takes the slot's colour.
    pub own: bool,
}

#[derive(Default)]
pub(crate) struct Icons {
    drawn: HashMap<(String, u32, u32, u32, bool), Option<Glyph>>,
    pictures: HashMap<(String, u32), Option<Arc<Pixmap>>>,
}

fn path_data(segments: &[Segment]) -> String {
    let mut d = String::new();
    for segment in segments {
        // Writing to a String does not fail.
        let _ = match *segment {
            Segment::Move(x, y) => write!(d, "M{x} {y}"),
            Segment::Line(x, y) => write!(d, "L{x} {y}"),
            Segment::Cubic([a, b, c, e, f, g]) => write!(d, "C{a} {b} {c} {e} {f} {g}"),
            Segment::Arc {
                r,
                rotation,
                large,
                sweep,
                to,
            } => write!(
                d,
                "A{} {} {rotation} {} {} {} {}",
                r.0,
                r.1,
                u8::from(large),
                u8::from(sweep),
                to.0,
                to.1
            ),
            Segment::Close => write!(d, "Z"),
        };
    }
    d
}

const STROKE: &str =
    r##"fill="none" stroke="#fff" stroke-linecap="round" stroke-linejoin="round""##;

/// The elements of the icon `name` on the 24 x 24 grid, and whether it keeps its colours.
fn body(name: &str, own_dir: Option<&Path>, system: bool) -> Option<(String, bool)> {
    let mut out = String::new();
    match icon_name::parse(name) {
        Some(IconName::Library(plain)) => {
            let at = LIBRARY.iter().position(|(known, _)| *known == plain)?;
            let (strokes, fills) = DRAWINGS[at];
            for d in fills {
                let _ = write!(out, r##"<path fill="#fff" fill-rule="evenodd" d="{d}"/>"##);
            }
            if !strokes.is_empty() {
                let _ = write!(out, r#"<path {STROKE} stroke-width="1.5" d="{strokes}"/>"#);
            }
            return Some((out, false));
        }
        Some(IconName::Own(_)) => {
            if let Some(icon) = own_dir.and_then(|dir| own_icons::load(dir, name)) {
                let own = icon.own && !system;
                for part in icon.parts {
                    let rule = if part.even_odd { "evenodd" } else { "nonzero" };
                    let color = if own { part.color } else { 0xff_ffff };
                    let alpha = if system { 1.0 } else { part.alpha };
                    let _ = write!(
                        out,
                        r##"<path fill="#{color:06x}" fill-opacity="{alpha}" fill-rule="{rule}" d="{}"/>"##,
                        path_data(&part.segments)
                    );
                }
                return Some((out, own));
            }
        }
        _ => {}
    }
    let find = |wanted: &str| ICONS.iter().find(|(name, _)| *name == wanted);
    let (_, shapes) = find(name).or_else(|| find("Circle"))?;
    let _ = write!(out, r#"<g {STROKE} stroke-width="2">"#);
    for shape in *shapes {
        let _ = match *shape {
            Shape::Path(d) => write!(out, r#"<path d="{d}"/>"#),
            Shape::Circle(cx, cy, r) => write!(out, r#"<circle cx="{cx}" cy="{cy}" r="{r}"/>"#),
            Shape::Rect(x, y, w, h, r) => write!(
                out,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/>"#
            ),
        };
    }
    out.push_str("</g>");
    Some((out, false))
}

impl Icons {
    pub fn trim(&mut self) {
        self.drawn = HashMap::new();
        self.pictures = HashMap::new();
    }

    pub fn held_bytes(&self) -> usize {
        let drawn = self.drawn.values().flatten().map(|g| g.pixels.data().len());
        let pictures = self.pictures.values().flatten().map(|p| p.data().len());
        drawn.chain(pictures).sum()
    }

    /// The icon `name`, `side` pixels wide, its left top corner `(fx, fy)` of a pixel into the
    /// bitmap. A missing name is drawn as `Circle`.
    pub fn glyph(
        &mut self,
        name: &str,
        side: f32,
        (fx, fy): (f32, f32),
        own_dir: Option<&Path>,
        system: bool,
    ) -> Option<Glyph> {
        let key = (
            name.to_owned(),
            side.to_bits(),
            fx.to_bits(),
            fy.to_bits(),
            system,
        );
        if let Some(glyph) = self.drawn.get(&key) {
            return glyph.clone();
        }
        let draw = || {
            let (body, own) = body(name, own_dir, system)?;
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{body}</svg>"#
            );
            let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
            // Room for the fraction and for strokes that reach the edge of the grid.
            let pixels = side.ceil() as u32 + 2;
            let mut pixmap = Pixmap::new(pixels, pixels)?;
            let k = side / 24.0;
            let at = Transform::from_row(k, 0.0, 0.0, k, fx + 1.0, fy + 1.0);
            resvg::render(&tree, at, &mut pixmap.as_mut());
            Some(Glyph {
                pixels: Arc::new(pixmap),
                own,
            })
        };
        let glyph = draw();
        if self.drawn.len() >= MOST {
            self.drawn.clear();
        }
        self.drawn.insert(key, glyph.clone());
        glyph
    }

    /// The picture `id` in a square of `side` pixels, `None` when it cannot be read.
    pub fn picture(&mut self, dir: Option<&Path>, id: &str, side: u32) -> Option<Arc<Pixmap>> {
        let pictures = &mut self.pictures;
        let found = pictures.entry((id.to_owned(), side)).or_insert_with(|| {
            let read = || {
                let png = std::fs::read(dir?.join(format!("{id}.png"))).ok()?;
                let full = Pixmap::decode_png(&png).ok()?;
                if (full.width(), full.height()) != (PICTURE_SIDE, PICTURE_SIDE) {
                    return None;
                }
                scaled(&full, side).map(Arc::new)
            };
            let picture = read();
            if picture.is_none() {
                tracing::warn!("icon picture missing");
            }
            picture
        });
        found.clone()
    }
}

/// Each pixel the average of the area of `from` it covers. The pixels are premultiplied.
fn scaled(from: &Pixmap, side: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(side, side)?;
    let step = from.width() as f32 / side as f32;
    let width = from.width() as usize;
    let source = from.data();
    for (at, pixel) in out.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (at % side as usize, at / side as usize);
        let (left, top) = (x as f32 * step, y as f32 * step);
        let (right, bottom) = (left + step, top + step);
        let mut sum = [0.0f32; 4];
        for sy in top as usize..(bottom.ceil() as usize).min(width) {
            let high = (bottom.min(sy as f32 + 1.0) - top.max(sy as f32)).max(0.0);
            for sx in left as usize..(right.ceil() as usize).min(width) {
                let wide = (right.min(sx as f32 + 1.0) - left.max(sx as f32)).max(0.0);
                let from = &source[(sy * width + sx) * 4..][..4];
                for (sum, &value) in sum.iter_mut().zip(from) {
                    *sum += f32::from(value) * high * wide;
                }
            }
        }
        for (value, sum) in pixel.iter_mut().zip(sum) {
            *value = (sum / (step * step)).round().min(255.0) as u8;
        }
    }
    Some(out)
}
