//! DXF in its text form, drawn as SVG: lines, polylines, circles, arcs, ellipses, splines,
//! texts and blocks, in the colours of their layers. Everything becomes lines and text, so the
//! SVG holds no reference to anything.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::docs::{text, xml};
use crate::{Ctx, Error, Job, Kind, Offer};

const MAX_INPUT: u64 = 64 << 20;
const MAX_POINTS: usize = 2_000_000;
/// Entities drawn, counting each time a block is placed.
const MAX_DRAWN: usize = 200_000;
/// A block with text is written again for every place it is put.
const MAX_SVG: usize = 32 << 20;
const MAX_NESTING: usize = 16;
const BLACK: u32 = 0;

pub(super) fn offers(inputs: &[Kind]) -> Vec<Offer> {
    if inputs.iter().all(|k| k.ext() == "dxf") {
        vec![Offer::format("svg", "SVG", "lib:shapes")]
    } else {
        Vec::new()
    }
}

pub(super) fn convert(_job: &Job, ctx: &Ctx, source: &Path) -> Result<Vec<PathBuf>, Error> {
    let bytes = super::read(ctx, source, MAX_INPUT)?;
    let svg = draw(&bytes, ctx)?;
    // Done only if it opens again.
    xml::parse(&svg).map_err(Error)?;
    Ok(vec![super::save(ctx, source, "svg", svg.as_bytes())?])
}

fn too_big() -> Error {
    Error::new("The drawing holds too much")
}

/// One group of a DXF file.
type Pair<'a> = (i32, &'a str);

struct Entity<'a> {
    kind: &'a str,
    pairs: &'a [Pair<'a>],
}

impl<'a> Entity<'a> {
    fn text(&self, code: i32) -> Option<&'a str> {
        self.pairs.iter().find(|p| p.0 == code).map(|p| p.1)
    }

    fn number(&self, code: i32) -> Option<f64> {
        self.text(code)
            .and_then(|v| v.trim().parse().ok())
            .filter(|v: &f64| v.is_finite())
    }

    fn or(&self, code: i32, default: f64) -> f64 {
        self.number(code).unwrap_or(default)
    }

    fn all(&self, code: i32) -> impl Iterator<Item = f64> {
        self.pairs
            .iter()
            .filter(move |p| p.0 == code)
            .filter_map(|p| p.1.trim().parse().ok())
            .filter(|v: &f64| v.is_finite())
    }

    /// The colour it names itself: true colour first, then the palette. `None` is "by layer".
    fn color(&self) -> Option<u32> {
        if let Some(rgb) = self.text(420).and_then(|v| v.trim().parse::<u32>().ok()) {
            return Some(rgb & 0xff_ffff);
        }
        let index = self.number(62)?.abs() as u32;
        (1..256).contains(&index).then(|| palette(index))
    }
}

/// The colours of the standard palette: the first nine, the greys, and the hue circle.
fn palette(index: u32) -> u32 {
    const FIRST: [u32; 10] = [
        BLACK, 0xff0000, 0xd0b000, 0x00b000, 0x00b0b0, 0x0000ff, 0xc000c0, BLACK, 0x808080,
        0xa0a0a0,
    ];
    match index {
        0..10 => FIRST[index as usize],
        250..256 => (0x33 + (index - 250) * 0x22) * 0x01_0101,
        _ => {
            let hue = f64::from((index - 10) / 10) * 15.0;
            let value = [1.0, 0.8, 0.6, 0.5, 0.3][((index % 10) / 2) as usize];
            let saturation = if index % 2 == 0 { 1.0 } else { 0.5 };
            let channel = |n: f64| {
                let k = (n + hue / 60.0) % 6.0;
                let c = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
                (c * 255.0) as u32
            };
            channel(5.0) << 16 | channel(3.0) << 8 | channel(1.0)
        }
    }
}

/// x' = a x + c y + e, y' = b x + d y + f
#[derive(Clone, Copy)]
struct Affine([f64; 6]);

impl Affine {
    fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        let m = self.0;
        [
            m[0] * p[0] + m[2] * p[1] + m[4],
            m[1] * p[0] + m[3] * p[1] + m[5],
        ]
    }

    /// First `inner`, then `self`.
    fn then(&self, inner: Affine) -> Affine {
        let [a, b] = self.apply([inner.0[0], inner.0[1]]);
        let [c, d] = self.apply([inner.0[2], inner.0[3]]);
        let [e, f] = self.apply([inner.0[4], inner.0[5]]);
        let (x, y) = (self.0[4], self.0[5]);
        Affine([a - x, b - y, c - x, d - y, e, f])
    }
}

struct Block<'a> {
    base: [f64; 2],
    entities: Vec<Entity<'a>>,
}

#[derive(Default)]
struct Drawing<'a> {
    layers: HashMap<&'a str, u32>,
    blocks: HashMap<&'a str, Block<'a>>,
    entities: Vec<Entity<'a>>,
}

fn pairs(source: &str) -> Result<Vec<Pair<'_>>, Error> {
    let mut lines = source.lines();
    let mut out = Vec::new();
    while let Some(code) = lines.next() {
        if code.trim().is_empty() {
            continue;
        }
        let code = code
            .trim()
            .parse()
            .map_err(|_| Error::new("This is not a DXF drawing in text form"))?;
        out.push((code, lines.next().unwrap_or("").trim()));
    }
    Ok(out)
}

fn parse<'a>(all: &'a [Pair<'a>]) -> Drawing<'a> {
    let mut drawing = Drawing::default();
    let mut section = "";
    let mut block: Option<(&str, Block)> = None;
    let mut at = 0;
    while at < all.len() {
        let (code, kind) = all[at];
        at += 1;
        if code != 0 {
            continue;
        }
        let start = at;
        while at < all.len() && all[at].0 != 0 {
            at += 1;
        }
        let entity = Entity {
            kind,
            pairs: &all[start..at],
        };
        match kind {
            "SECTION" => section = entity.text(2).unwrap_or(""),
            "ENDSEC" => section = "",
            "LAYER" if section == "TABLES" => {
                if let Some(name) = entity.text(2) {
                    let color = entity.color().unwrap_or(BLACK);
                    drawing.layers.insert(name, color);
                }
            }
            "BLOCK" if section == "BLOCKS" => {
                let name = entity.text(2).unwrap_or("");
                let base = [entity.or(10, 0.0), entity.or(20, 0.0)];
                block = Some((
                    name,
                    Block {
                        base,
                        entities: Vec::new(),
                    },
                ));
            }
            "ENDBLK" => {
                if let Some((name, done)) = block.take() {
                    drawing.blocks.insert(name, done);
                }
            }
            _ => match section {
                "ENTITIES" => drawing.entities.push(entity),
                "BLOCKS" => {
                    if let Some((_, b)) = block.as_mut() {
                        b.entities.push(entity);
                    }
                }
                _ => {}
            },
        }
    }
    drawing
}

struct Pen<'a, 'c> {
    drawing: &'a Drawing<'a>,
    ctx: &'c Ctx<'c>,
    out: String,
    low: [f64; 2],
    high: [f64; 2],
    points: usize,
    drawn: usize,
    open: HashSet<&'a str>,
}

impl<'a> Pen<'a, '_> {
    fn see(&mut self, p: [f64; 2]) -> Result<(), Error> {
        self.points += 1;
        if self.points > MAX_POINTS || !p.iter().all(|v| v.is_finite() && v.abs() < 1e12) {
            return Err(too_big());
        }
        for i in 0..2 {
            self.low[i] = self.low[i].min(p[i]);
            self.high[i] = self.high[i].max(p[i]);
        }
        Ok(())
    }

    fn line(&mut self, points: &[[f64; 2]], m: &Affine, color: u32) -> Result<(), Error> {
        if points.len() < 2 {
            return Ok(());
        }
        let _ = write!(self.out, "<polyline stroke=\"#{color:06x}\" points=\"");
        for &p in points {
            let [x, y] = m.apply(p);
            // SVG counts downwards.
            self.see([x, -y])?;
            let _ = write!(self.out, "{x},{} ", -y);
        }
        self.out.push_str("\"/>");
        Ok(())
    }

    /// Part of an ellipse with these two half axes, from `start` to `end` in radians.
    fn curve(
        &mut self,
        center: [f64; 2],
        major: [f64; 2],
        minor: [f64; 2],
        (start, end): (f64, f64),
        m: &Affine,
        color: u32,
    ) -> Result<(), Error> {
        let mut sweep = (end - start).rem_euclid(TAU);
        if sweep < 1e-9 {
            sweep = TAU;
        }
        let steps = (sweep / TAU * 96.0).ceil().max(2.0) as usize;
        let points: Vec<[f64; 2]> = (0..=steps)
            .map(|i| {
                let (s, c) = (start + sweep * i as f64 / steps as f64).sin_cos();
                std::array::from_fn(|k| center[k] + major[k] * c + minor[k] * s)
            })
            .collect();
        self.line(&points, m, color)
    }

    /// Points with bulges: a bulge is the tangent of a quarter of the arc's angle.
    fn polyline(
        &mut self,
        vertices: &[([f64; 2], f64)],
        closed: bool,
        m: &Affine,
        color: u32,
    ) -> Result<(), Error> {
        let Some(&(first, _)) = vertices.first() else {
            return Ok(());
        };
        let mut points = vec![first];
        let ends = vertices.len() - usize::from(!closed);
        for i in 0..ends {
            let (a, bulge) = vertices[i];
            let b = vertices[(i + 1) % vertices.len()].0;
            if bulge.abs() > 1e-9 && a != b {
                let k = (1.0 / bulge - bulge) / 4.0;
                let center = [
                    (a[0] + b[0]) / 2.0 - (b[1] - a[1]) * k,
                    (a[1] + b[1]) / 2.0 + (b[0] - a[0]) * k,
                ];
                let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
                let from = (a[1] - center[1]).atan2(a[0] - center[0]);
                let sweep = 4.0 * bulge.atan();
                let steps = (sweep.abs() / TAU * 96.0).ceil().max(1.0) as usize;
                for step in 1..steps {
                    let angle = from + sweep * step as f64 / steps as f64;
                    let (s, c) = angle.sin_cos();
                    points.push([center[0] + radius * c, center[1] + radius * s]);
                }
            }
            points.push(b);
            if points.len() > MAX_POINTS {
                return Err(too_big());
            }
        }
        self.line(&points, m, color)
    }

    fn spline(&mut self, e: &Entity, m: &Affine, color: u32) -> Result<(), Error> {
        let degree = e.or(71, 3.0) as usize;
        let knots: Vec<f64> = e.all(40).collect();
        let weights: Vec<f64> = e.all(41).collect();
        let control: Vec<[f64; 2]> = e.all(10).zip(e.all(20)).map(|(x, y)| [x, y]).collect();
        let n = control.len();
        if n > 10_000 || degree > 10 {
            return Err(too_big());
        }
        if degree == 0 || n <= degree || knots.len() != n + degree + 1 {
            // No curve can be made of it: go through the fit points, or the control points.
            let fit: Vec<[f64; 2]> = e.all(11).zip(e.all(21)).map(|(x, y)| [x, y]).collect();
            return self.line(if fit.len() > 1 { &fit } else { &control }, m, color);
        }
        let (start, end) = (knots[degree], knots[n]);
        let samples = n * 8;
        let mut points = Vec::with_capacity(samples + 1);
        let mut span = degree;
        for i in 0..=samples {
            let t = start + (end - start) * i as f64 / samples as f64;
            while span < n - 1 && t >= knots[span + 1] {
                span += 1;
            }
            // De Boor, on points made homogeneous by their weights.
            let mut d: Vec<[f64; 3]> = (0..=degree)
                .map(|j| {
                    let at = span - degree + j;
                    let w = weights.get(at).copied().unwrap_or(1.0);
                    [control[at][0] * w, control[at][1] * w, w]
                })
                .collect();
            for r in 1..=degree {
                for j in (r..=degree).rev() {
                    let left = knots[span - degree + j];
                    let width = knots[span + 1 + j - r] - left;
                    let a = if width > 0.0 { (t - left) / width } else { 0.0 };
                    d[j] = std::array::from_fn(|k| (1.0 - a) * d[j - 1][k] + a * d[j][k]);
                }
            }
            let [x, y, w] = d[degree];
            if w != 0.0 {
                points.push([x / w, y / w]);
            }
        }
        self.line(&points, m, color)
    }

    fn label(&mut self, e: &Entity, m: &Affine, color: u32, words: &[String]) -> Result<(), Error> {
        let at = [e.or(10, 0.0), e.or(20, 0.0)];
        let height = e.or(40, 1.0).abs();
        let (s, c) = e.or(50, 0.0).to_radians().sin_cos();
        let [x, y] = m.apply(at);
        let [ux, uy] = m.apply([at[0] + c * height, at[1] + s * height]);
        let size = (ux - x).hypot(uy - y);
        let angle = -(uy - y).atan2(ux - x).to_degrees();
        // MTEXT hangs below its point, TEXT stands on it.
        let drop = if e.kind == "MTEXT" { size } else { 0.0 };
        let longest = words.iter().map(|w| w.chars().count()).max().unwrap_or(0);
        self.see([x, -y - size])?;
        self.see([
            x + size * 0.6 * longest as f64,
            -y + drop * words.len() as f64,
        ])?;
        let _ = write!(
            self.out,
            "<text transform=\"translate({x},{}) rotate({angle})\" font-size=\"{size}\" fill=\"#{color:06x}\">",
            -y
        );
        for (i, line) in words.iter().enumerate() {
            let dy = drop + size * 1.3 * i as f64;
            let _ = write!(
                self.out,
                "<tspan x=\"0\" y=\"{dy}\">{}</tspan>",
                xml::escape(line)
            );
        }
        self.out.push_str("</text>");
        if self.out.len() > MAX_SVG {
            return Err(too_big());
        }
        Ok(())
    }

    /// `owner` is the layer and colour of the INSERT the entities are placed by.
    fn draw(
        &mut self,
        entities: &'a [Entity<'a>],
        m: Affine,
        owner: Option<(&'a str, u32)>,
        depth: usize,
    ) -> Result<(), Error> {
        let mut at = 0;
        while at < entities.len() {
            let e = &entities[at];
            at += 1;
            self.drawn += 1;
            if self.drawn > MAX_DRAWN {
                return Err(too_big());
            }
            if self.drawn % 1024 == 0 && self.ctx.cancelled() {
                return Err(Error::new("Conversion cancelled"));
            }
            // Layer 0 inside a block is the layer of its INSERT.
            let layer = match (e.text(8).unwrap_or("0"), owner) {
                ("0", Some((outer, _))) => outer,
                (layer, _) => layer,
            };
            let by_block = e.number(62) == Some(0.0);
            let color = match (e.color(), owner) {
                _ if by_block => owner.map_or(BLACK, |o| o.1),
                (Some(color), _) => color,
                _ => self.drawing.layers.get(layer).copied().unwrap_or(BLACK),
            };
            // An extrusion downwards mirrors the object's own coordinates.
            let flat = matches!(
                e.kind,
                "CIRCLE" | "ARC" | "LWPOLYLINE" | "POLYLINE" | "INSERT"
            );
            let m = if flat && e.or(230, 1.0) < 0.0 {
                m.then(Affine([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
            } else {
                m
            };
            let point = [e.or(10, 0.0), e.or(20, 0.0)];
            match e.kind {
                "LINE" => self.line(&[point, [e.or(11, 0.0), e.or(21, 0.0)]], &m, color)?,
                "CIRCLE" | "ARC" => {
                    let r = e.or(40, 0.0);
                    let angles = match e.kind {
                        "ARC" => (e.or(50, 0.0).to_radians(), e.or(51, 360.0).to_radians()),
                        _ => (0.0, TAU),
                    };
                    self.curve(point, [r, 0.0], [0.0, r], angles, &m, color)?;
                }
                "ELLIPSE" => {
                    let major = [e.or(11, 0.0), e.or(21, 0.0)];
                    let ratio = e.or(40, 1.0) * if e.or(230, 1.0) < 0.0 { -1.0 } else { 1.0 };
                    let minor = [-major[1] * ratio, major[0] * ratio];
                    let angles = (e.or(41, 0.0), e.or(42, 2.0 * PI));
                    self.curve(point, major, minor, angles, &m, color)?;
                }
                "LWPOLYLINE" => {
                    let mut vertices: Vec<([f64; 2], f64)> = Vec::new();
                    for &(code, value) in e.pairs {
                        let Ok(v) = value.parse::<f64>() else {
                            continue;
                        };
                        match (code, vertices.last_mut()) {
                            (10, _) => vertices.push(([v, 0.0], 0.0)),
                            (20, Some(last)) => last.0[1] = v,
                            (42, Some(last)) => last.1 = v,
                            _ => {}
                        }
                    }
                    let closed = e.or(70, 0.0) as i64 & 1 == 1;
                    self.polyline(&vertices, closed, &m, color)?;
                }
                "POLYLINE" => {
                    let mut vertices = Vec::new();
                    while let Some(v) = entities.get(at).filter(|v| v.kind == "VERTEX") {
                        vertices.push(([v.or(10, 0.0), v.or(20, 0.0)], v.or(42, 0.0)));
                        at += 1;
                    }
                    let flags = e.or(70, 0.0) as i64;
                    // Meshes of faces are not outlines.
                    if flags & (16 | 64) == 0 {
                        self.polyline(&vertices, flags & 1 == 1, &m, color)?;
                    }
                }
                "SPLINE" => self.spline(e, &m, color)?,
                "TEXT" => {
                    let words = [clean(e.text(1).unwrap_or(""), false).join(" ")];
                    self.label(e, &m, color, &words)?;
                }
                "MTEXT" => {
                    // Long texts come in pieces: all of group 3, then group 1.
                    let pieces = e.pairs.iter().filter(|p| p.0 == 3 || p.0 == 1);
                    let whole: String = pieces.map(|p| p.1).collect();
                    self.label(e, &m, color, &clean(&whole, true))?;
                }
                "INSERT" => self.insert(e, m, (layer, color), depth)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn insert(
        &mut self,
        e: &Entity<'a>,
        m: Affine,
        owner: (&'a str, u32),
        depth: usize,
    ) -> Result<(), Error> {
        let drawing = self.drawing;
        let name = e.text(2).unwrap_or("");
        let Some(block) = drawing.blocks.get(name) else {
            return Ok(());
        };
        // A block that places itself, directly or round about, is drawn only once.
        if depth >= MAX_NESTING || !self.open.insert(name) {
            return Ok(());
        }
        let columns = e.or(70, 1.0).max(1.0) as usize;
        let rows = e.or(71, 1.0).max(1.0) as usize;
        if columns.saturating_mul(rows) > MAX_DRAWN {
            return Err(too_big());
        }
        let (s, c) = e.or(50, 0.0).to_radians().sin_cos();
        let (sx, sy) = (e.or(41, 1.0), e.or(42, 1.0));
        for row in 0..rows {
            for column in 0..columns {
                self.drawn += 1;
                if self.drawn > MAX_DRAWN {
                    return Err(too_big());
                }
                let (dx, dy) = (column as f64 * e.or(44, 0.0), row as f64 * e.or(45, 0.0));
                let place = Affine([
                    c,
                    s,
                    -s,
                    c,
                    e.or(10, 0.0) + c * dx - s * dy,
                    e.or(20, 0.0) + s * dx + c * dy,
                ])
                .then(Affine([
                    sx,
                    0.0,
                    0.0,
                    sy,
                    -block.base[0] * sx,
                    -block.base[1] * sy,
                ]));
                self.draw(&block.entities, m.then(place), Some(owner), depth + 1)?;
            }
        }
        self.open.remove(name);
        Ok(())
    }
}

/// Takes the codes of DXF text off and cuts it into lines.
fn clean(value: &str, rich: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.len() - 1;
        match c {
            '\\' => match chars.next() {
                Some('P') => out.push(String::new()),
                Some('U') if chars.peek() == Some(&'+') => {
                    chars.next();
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok();
                    out[last].extend(code.and_then(char::from_u32));
                }
                Some(c @ ('\\' | '{' | '}')) => out[last].push(c),
                Some('~') => out[last].push(' '),
                // Underline and the like have no argument.
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') if rich => {}
                // Font, height, colour and so on end at a semicolon.
                Some(_) if rich => while chars.next().is_some_and(|c| c != ';') {},
                Some(other) => out[last].extend(['\\', other]),
                None => {}
            },
            '{' | '}' if rich => {}
            '%' if chars.peek() == Some(&'%') => {
                chars.next();
                match chars.next() {
                    Some('d' | 'D') => out[last].push('°'),
                    Some('p' | 'P') => out[last].push('±'),
                    Some('c' | 'C') => out[last].push('⌀'),
                    _ => {}
                }
            }
            c => out[last].push(c),
        }
    }
    out
}

fn draw(bytes: &[u8], ctx: &Ctx) -> Result<String, Error> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(Error::new("Binary DXF is not read. Save it as text DXF"));
    }
    let source = text::decode(bytes);
    let all = pairs(&source)?;
    let drawing = parse(&all);
    let mut pen = Pen {
        drawing: &drawing,
        ctx,
        out: String::new(),
        low: [f64::MAX; 2],
        high: [f64::MIN; 2],
        points: 0,
        drawn: 0,
        open: HashSet::new(),
    };
    let same = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pen.draw(&drawing.entities, same, None, 0)?;
    if pen.points == 0 {
        return Err(Error::new("There is nothing to draw inside"));
    }
    let width = pen.high[0] - pen.low[0];
    let height = pen.high[1] - pen.low[1];
    let edge = (width.max(height) * 0.02).max(1e-6);
    let (w, h) = (width + 2.0 * edge, height + 2.0 * edge);
    let scale = 1200.0 / w.max(h);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {w} {h}\"><style>polyline{{fill:none;stroke-width:1;vector-effect:non-scaling-stroke}}text{{font-family:sans-serif}}</style>{}</svg>\n",
        (w * scale).ceil(),
        (h * scale).ceil(),
        pen.low[0] - edge,
        pen.low[1] - edge,
        pen.out
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    /// "code value" one to a line.
    fn dxf(body: &str) -> Vec<u8> {
        body.lines()
            .filter_map(|l| l.trim().split_once(' '))
            .flat_map(|(c, v)| format!("{c}\r\n{v}\r\n").into_bytes())
            .collect()
    }

    fn svg(bytes: &[u8]) -> Result<String, Error> {
        let bench = Bench::new(&[("a.dxf", bytes)]);
        let out = bench.run("svg", None)?;
        Ok(std::fs::read_to_string(&out[0]).expect("output"))
    }

    #[test]
    fn draws_each_entity_in_its_colour() {
        let body = "0 SECTION\n2 TABLES\n0 LAYER\n2 red\n62 1\n0 ENDSEC\n0 SECTION\n2 BLOCKS\n0 BLOCK\n2 b\n0 LINE\n8 0\n10 0\n20 0\n11 1\n21 1\n0 ENDBLK\n0 ENDSEC\n0 SECTION\n2 ENTITIES\n0 INSERT\n8 red\n2 b\n10 5\n20 5\n0 LWPOLYLINE\n70 1\n10 0\n20 0\n42 1\n10 2\n20 0\n0 POLYLINE\n0 VERTEX\n10 0\n20 0\n0 VERTEX\n10 3\n20 3\n0 SEQEND\n0 CIRCLE\n10 1\n20 1\n40 1\n0 ARC\n10 1\n20 1\n40 2\n50 0\n51 90\n0 ELLIPSE\n10 0\n20 0\n11 2\n21 0\n40 0.5\n0 SPLINE\n71 1\n40 0\n40 0\n40 1\n40 1\n10 0\n20 0\n10 4\n20 4\n0 TEXT\n10 0\n20 0\n40 1\n1 45%%d <x>\n0 MTEXT\n10 0\n20 9\n40 1\n1 {\\fArial;one}\\Ptwo\n0 ENDSEC\n0 EOF";
        let out = svg(&dxf(body)).expect("svg");
        assert_eq!(out.matches("<polyline").count(), 7, "{out}");
        assert!(
            out.contains("stroke=\"#ff0000\" points=\"5,-5 6,-6 \""),
            "{out}"
        );
        assert!(
            out.contains("45° &lt;x&gt;") && out.contains(">one</tspan>"),
            "{out}"
        );
    }

    #[test]
    fn loops_and_hostile_drawings_end() {
        let loops = "0 SECTION\n2 BLOCKS\n0 BLOCK\n2 a\n0 LINE\n11 1\n0 INSERT\n2 b\n0 ENDBLK\n0 BLOCK\n2 b\n0 INSERT\n2 a\n70 2\n0 ENDBLK\n0 ENDSEC\n0 SECTION\n2 ENTITIES\n0 INSERT\n2 a\n0 ENDSEC";
        assert!(svg(&dxf(loops)).is_ok());
        for body in [
            "0 SECTION\n2 BLOCKS\n0 BLOCK\n2 a\n0 ENDBLK\n0 ENDSEC\n0 SECTION\n2 ENTITIES\n0 INSERT\n2 a\n70 1000000\n71 1000000",
            "0 SECTION\n2 ENTITIES\n0 LINE\n10 1e308\n11 -1e308",
            "0 SECTION\n2 ENTITIES\n0 LINE\n10 nan\n11 inf",
        ] {
            // Nothing that is not a number gets into the picture.
            if let Ok(out) = svg(&dxf(body)) {
                assert!(!out.contains("NaN") && !out.contains("inf"), "{out}");
            }
        }
        assert!(svg(b"AutoCAD Binary DXF\r\n\x1a\0").is_err());
        assert!(svg(b"hello\nworld\n").is_err());
    }

    #[test]
    fn text_in_a_block_placed_many_times_is_bounded() {
        let body = format!(
            "0 SECTION\n2 BLOCKS\n0 BLOCK\n2 b\n0 TEXT\n40 1\n1 {}\n0 ENDBLK\n0 ENDSEC\n0 SECTION\n2 ENTITIES\n0 INSERT\n2 b\n70 400\n44 1\n0 ENDSEC\n0 EOF",
            "x".repeat(100_000)
        );
        assert!(svg(&dxf(&body)).is_err());
    }
}
