//! `whirl-convert icon`: a person's own SVG, in whatever form they have it, turned into filled
//! paths on a 24 x 24 grid. Nothing outside the input is read.

#[cfg(windows)]
use std::collections::BTreeSet;

use resvg::{tiny_skia, usvg};
use serde_json::json;
#[cfg(windows)]
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory,
};
#[cfg(windows)]
use windows::core::{PCWSTR, w};

use crate::Error;
use crate::picture::svg::{letters_within_limit, unpack};

use tiny_skia::{PathSegment, Transform};

/// The most bytes read, packed or not.
pub const MAX_IN: usize = 1 << 20;
const MAX_OUT: usize = 64 << 10;
const MAX_PATHS: usize = 400;
/// Path segments kept, before the text of the result is even written.
const MAX_SEGMENTS: usize = 10_000;
const MAX_NODES: u32 = 50_000;
const MAX_DEPTH: usize = 64;

fn not_svg() -> Error {
    Error::new("This is not an SVG")
}

fn nothing() -> Error {
    Error::new("This SVG has nothing to draw")
}

fn photo() -> Error {
    Error::new("This SVG only holds a photo, which cannot be an icon")
}

fn too_large() -> Error {
    Error::new("This SVG is too large or complicated for an icon")
}

fn link() -> Error {
    Error::new("Paste the SVG itself or choose the file")
}

/// UTF-8 with or without a mark, or UTF-16 of either order.
fn decode(bytes: &[u8]) -> Result<String, Error> {
    let wide = |rest: &[u8], big: bool| {
        let units = rest.as_chunks::<2>().0.iter().map(|&pair| {
            if big {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        });
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|_| not_svg())
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, false),
        [0xfe, 0xff, rest @ ..] => wide(rest, true),
        [_, 0, ..] => wide(bytes, false),
        [0, _, ..] => wide(bytes, true),
        _ => {
            let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
            String::from_utf8(bytes.to_vec()).map_err(|_| not_svg())
        }
    }
}

/// Standard and URL-safe base64, white space and missing padding allowed.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut have) = (0u32, 0u32);
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}

fn percent(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |i: usize| bytes.get(i).and_then(|&b| char::from(b).to_digit(16));
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// Bytes to text: gzip and the text encodings.
fn text_of(bytes: &[u8]) -> Result<String, Error> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let data = unpack(bytes, MAX_IN).map_err(|e| {
            if e.0 == "The picture is too large" {
                too_large()
            } else {
                not_svg()
            }
        })?;
        decode(&data)
    } else {
        decode(bytes)
    }
}

/// The SVG inside a data: URI, bare base64 or bare percent text; other text as it is.
fn unwrap(text: String) -> Result<String, Error> {
    let trimmed = text.trim();
    let svg_at = trimmed.find("<svg");
    if let Some(at) = trimmed.find("data:image/svg+xml")
        && svg_at.is_none_or(|svg| at < svg)
    {
        let quote = trimmed[..at]
            .chars()
            .next_back()
            .filter(|c| matches!(c, '"' | '\''));
        let (head, body) = trimmed[at..].split_once(',').ok_or_else(not_svg)?;
        let body = quote.and_then(|q| body.split_once(q)).map_or(body, |p| p.0);
        return if head.ends_with(";base64") {
            let end = body.find(['"', '\'', ')', '<']).unwrap_or(body.len());
            text_of(&base64(&body[..end]).ok_or_else(not_svg)?)
        } else {
            text_of(&percent(body))
        };
    }
    if ["PHN2", "PD94", "H4sI"]
        .iter()
        .any(|s| trimmed.starts_with(s))
    {
        return text_of(&base64(trimmed).ok_or_else(not_svg)?);
    }
    if trimmed.starts_with("%3C") || trimmed.starts_with("%3c") {
        return text_of(&percent(trimmed));
    }
    Ok(text)
}

/// A bare "d" string, also as `d="..."` or in quotes.
fn bare_path(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches([';', ',']);
    let text = text.strip_prefix("d=").unwrap_or(text);
    let d = text.trim_matches(['"', '\'', '`', '{', '}']).trim();
    let path = d.starts_with(['M', 'm'])
        && d.bytes().all(|b| {
            b.is_ascii_whitespace() || b"MmLlHhVvCcSsQqTtAaZz0123456789.,+-eE".contains(&b)
        });
    path.then(|| format!(r#"<svg><path d="{d}"/></svg>"#))
}

/// The length of the comment, CDATA, instruction or declaration that `rest` starts with.
fn skipped(rest: &str) -> Option<usize> {
    let until = |end: &str| rest.find(end).map_or(rest.len(), |at| at + end.len());
    if rest.starts_with("<!--") {
        Some(until("-->"))
    } else if rest.starts_with("<![CDATA[") {
        Some(until("]]>"))
    } else if rest.starts_with("<?") {
        Some(until("?>"))
    } else if rest.starts_with("<!") {
        Some(until(">"))
    } else {
        None
    }
}

/// The DOCTYPE with its own entities. A value with markup in it could nest without end.
fn doctype(text: &str) -> Result<&str, Error> {
    let Some(start) = text.find("<!DOCTYPE svg") else {
        return Ok("");
    };
    let rest = &text[start..];
    let (mut quote, mut subset) = (None, false);
    for (at, c) in rest.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), '<') => return Err(too_large()),
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => subset = true,
            (None, ']') => subset = false,
            (None, '>') if !subset => return Ok(&rest[..=at]),
            _ => {}
        }
    }
    Err(not_svg())
}

/// The names that JSX writes in camel case.
const CAMEL: [(&str, &str); 24] = [
    ("className", "class"),
    ("viewbox", "viewBox"),
    ("strokeWidth", "stroke-width"),
    ("strokeLinecap", "stroke-linecap"),
    ("strokeLinejoin", "stroke-linejoin"),
    ("strokeMiterlimit", "stroke-miterlimit"),
    ("strokeDasharray", "stroke-dasharray"),
    ("strokeDashoffset", "stroke-dashoffset"),
    ("strokeOpacity", "stroke-opacity"),
    ("fillOpacity", "fill-opacity"),
    ("fillRule", "fill-rule"),
    ("clipRule", "clip-rule"),
    ("clipPath", "clip-path"),
    ("stopColor", "stop-color"),
    ("stopOpacity", "stop-opacity"),
    ("fontSize", "font-size"),
    ("fontFamily", "font-family"),
    ("fontWeight", "font-weight"),
    ("textAnchor", "text-anchor"),
    ("xlinkHref", "xlink:href"),
    ("vectorEffect", "vector-effect"),
    ("paintOrder", "paint-order"),
    ("colorInterpolation", "color-interpolation"),
    ("maskType", "mask-type"),
];

/// The end of a `{...}` that `text` starts with, braces in quotes not counted.
fn braces(text: &str) -> usize {
    let (mut depth, mut quote) = (0usize, None);
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// One start tag, `text` starting after its `<`: the element name, its attributes as XML wants
/// them, whether it closes itself, and how many bytes it took.
fn start_tag(text: &str) -> (&str, Vec<(String, String)>, bool, usize) {
    let space = |c: char| c.is_ascii_whitespace();
    let end = text
        .find(|c: char| space(c) || c == '/' || c == '>')
        .unwrap_or(text.len());
    let name = &text[..end];
    let mut at = end;
    let mut attributes: Vec<(String, String)> = Vec::new();
    loop {
        at += text[at..].len() - text[at..].trim_start_matches(space).len();
        let rest = &text[at..];
        if rest.is_empty() {
            return (name, attributes, false, at);
        }
        if rest.starts_with('>') {
            return (name, attributes, false, at + 1);
        }
        if rest.starts_with("/>") {
            return (name, attributes, true, at + 2);
        }
        if rest.starts_with('{') {
            // A JSX spread or comment.
            at += braces(rest);
            continue;
        }
        let key_end = rest
            .find(|c: char| space(c) || matches!(c, '=' | '/' | '>' | '{'))
            .unwrap_or(rest.len());
        if key_end == 0 {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        }
        let key = &rest[..key_end];
        at += key_end;
        let after = text[at..].trim_start_matches(space);
        let Some(after) = after.strip_prefix('=') else {
            continue;
        };
        let value = after.trim_start_matches(space);
        at = text.len() - value.len();
        let key = CAMEL
            .iter()
            .find(|(from, _)| *from == key)
            .map_or(key, |(_, to)| *to);
        let value = if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let body = &value[1..];
            let close = body.find(quote).unwrap_or(body.len());
            at += (close + 2).min(value.len());
            Some(body[..close].to_owned())
        } else if value.starts_with('{') {
            let length = braces(value);
            at += length;
            // Braces that never close end wherever the text does, maybe inside a character.
            let inner = value
                .get(1..length.saturating_sub(1).max(1))
                .unwrap_or_default()
                .trim();
            let quoted = inner
                .strip_prefix(['"', '\'', '`'])
                .and_then(|i| i.strip_suffix(['"', '\'', '`']));
            match quoted {
                Some(text) if !text.contains("${") => Some(text.to_owned()),
                _ if inner.parse::<f64>().is_ok() => Some(inner.to_owned()),
                // A colour given by the program around it.
                _ if matches!(key, "fill" | "stroke" | "color") => Some("currentColor".to_owned()),
                _ => None,
            }
        } else {
            let close = value
                .find(|c: char| space(c) || c == '>')
                .unwrap_or(value.len());
            let close = close - usize::from(value[..close].ends_with('/'));
            at += close;
            Some(value[..close].to_owned())
        };
        if let Some(value) = value
            && !attributes.iter().any(|(k, _)| k == key)
        {
            attributes.push((
                key.to_owned(),
                value.replace('<', "&lt;").replace('"', "&quot;"),
            ));
        }
    }
}

/// A width or height in a unit that does not depend on anything around the drawing.
fn absolute(value: &str) -> bool {
    let value = value.trim();
    let number = ["px", "pt", "pc", "mm", "cm", "in"]
        .iter()
        .find_map(|unit| value.strip_suffix(unit))
        .unwrap_or(value);
    number.trim().parse::<f64>().is_ok_and(|n| n > 0.0)
}

/// The first `<svg>` of `text`, rewritten as XML. The second value says that it states its own
/// canvas, by a viewBox or by a width and a height.
fn repair(text: &str) -> Result<(String, bool), Error> {
    let mut at = 0;
    let start = loop {
        let Some(found) = text[at..].find('<') else {
            return Err(not_svg());
        };
        at += found;
        let rest = &text[at..];
        if let Some(length) = skipped(rest) {
            at += length;
        } else if rest.strip_prefix("<svg").is_some_and(|r| {
            r.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        }) {
            break at;
        } else {
            at += 1;
        }
    };
    let mut out = doctype(&text[..start])?.to_owned();
    let mut framed = false;
    let mut depth = 0usize;
    let mut at = start;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with('{') && rest[1..].trim_start().starts_with("/*") {
            at += braces(rest);
        } else if !rest.starts_with('<') {
            let next = rest
                .char_indices()
                .skip(1)
                .find(|&(_, c)| c == '<' || c == '{')
                .map_or(rest.len(), |(i, _)| i);
            out.push_str(&rest[..next]);
            at += next;
        } else if let Some(length) = skipped(rest) {
            out.push_str(&rest[..length]);
            at += length;
        } else if let Some(closing) = rest.strip_prefix("</") {
            let end = closing.find('>').ok_or_else(not_svg)?;
            out.push_str(&format!("</{}>", closing[..end].trim()));
            at += end + 3;
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Ok((out, framed));
            }
        } else {
            let (name, mut attributes, closed, length) = start_tag(&rest[1..]);
            at += 1 + length;
            if out.len() > 2 * MAX_IN {
                return Err(too_large());
            }
            if at == start + 1 + length && depth == 0 {
                let get = |attributes: &[(String, String)], key: &str| {
                    attributes.iter().find(|a| a.0 == key).map(|a| a.1.clone())
                };
                let boxed = get(&attributes, "viewBox").is_some();
                let sized = ["width", "height"]
                    .iter()
                    .all(|k| get(&attributes, k).is_some_and(|v| absolute(&v)));
                framed = boxed || sized;
                // The viewBox says more than a size in % or em, which has nothing to refer to.
                if boxed || !sized {
                    attributes.retain(|a| a.0 != "width" && a.0 != "height");
                }
                let mut add = |key: &str, value: &str| {
                    if get(&attributes, key).is_none() {
                        attributes.push((key.to_owned(), value.to_owned()));
                    }
                };
                add("xmlns", "http://www.w3.org/2000/svg");
                if text.contains("xlink") {
                    add("xmlns:xlink", "http://www.w3.org/1999/xlink");
                }
                // What `currentColor` means: the wheel's light text colour.
                add("color", "#f4f4f5");
            }
            out.push('<');
            out.push_str(name);
            for (key, value) in &attributes {
                let unknown = key.split_once(':').is_some_and(|(prefix, _)| {
                    !matches!(prefix, "xml" | "xmlns" | "xlink")
                        && !text.contains(&format!("xmlns:{prefix}"))
                });
                if !unknown {
                    out.push_str(&format!(r#" {key}="{value}""#));
                }
            }
            if closed {
                out.push_str("/>");
                if depth == 0 {
                    return Ok((out, framed));
                }
            } else {
                out.push('>');
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(too_large());
                }
            }
        }
    }
    // Cut off: the parser says so.
    Ok((out, framed))
}

/// One filled shape, in the tree's own coordinates.
struct Shape {
    path: tiny_skia::Path,
    even_odd: bool,
    color: [u8; 3],
    alpha: f32,
}

/// The one colour that stands for a paint.
fn middle(paint: &usvg::Paint) -> Option<([u8; 3], f32)> {
    let rgb = |c: usvg::Color| [c.red, c.green, c.blue];
    let stops = |stops: &[usvg::Stop]| {
        let after = stops.iter().position(|s| s.offset().get() >= 0.5);
        let (a, b) = match after {
            Some(0) => (stops.first()?, stops.first()?),
            Some(i) => (&stops[i - 1], &stops[i]),
            None => (stops.last()?, stops.last()?),
        };
        let span = b.offset().get() - a.offset().get();
        let t = if span > 0.0 {
            (0.5 - a.offset().get()) / span
        } else {
            0.0
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let (from, to) = (rgb(a.color()), rgb(b.color()));
        let color =
            std::array::from_fn(|i| mix(f32::from(from[i]), f32::from(to[i])).round() as u8);
        Some((color, mix(a.opacity().get(), b.opacity().get())))
    };
    match paint {
        usvg::Paint::Color(c) => Some((rgb(*c), 1.0)),
        usvg::Paint::LinearGradient(g) => stops(g.stops()),
        usvg::Paint::RadialGradient(g) => stops(g.stops()),
        usvg::Paint::Pattern(p) => within(p.root()),
    }
}

/// The first colour drawn inside a pattern.
fn within(group: &usvg::Group) -> Option<([u8; 3], f32)> {
    group.children().iter().find_map(|node| match node {
        usvg::Node::Group(g) => within(g),
        usvg::Node::Path(p) => middle(p.fill()?.paint()),
        _ => None,
    })
}

#[derive(Default)]
struct Shapes {
    list: Vec<Shape>,
    segments: usize,
}

impl Shapes {
    fn add(
        &mut self,
        path: Option<tiny_skia::Path>,
        even_odd: bool,
        paint: &usvg::Paint,
        alpha: f32,
    ) -> Result<(), Error> {
        let (Some(path), Some((color, own))) = (path, middle(paint)) else {
            return Ok(());
        };
        let bounds = path.bounds();
        let alpha = (alpha * own).clamp(0.0, 1.0);
        let points = path.points();
        let first = points[0];
        let flat = points.iter().find(|p| **p != first).is_none_or(|second| {
            let (x, y) = (second.x - first.x, second.y - first.y);
            let small = 1e-5 * (x.abs() + y.abs()) * (bounds.width() + bounds.height());
            points
                .iter()
                .all(|p| (x * (p.y - first.y) - y * (p.x - first.x)).abs() <= small)
        });
        // A line has no inside, and this cannot be seen.
        if alpha < 0.01 || flat {
            return Ok(());
        }
        self.segments += path.len();
        if self.list.len() >= MAX_PATHS || self.segments > MAX_SEGMENTS {
            return Err(too_large());
        }
        self.list.push(Shape {
            path,
            even_odd,
            color,
            alpha,
        });
        Ok(())
    }

    // ponytail: clip paths, masks and filters are not applied; icons rarely need them.
    fn walk(&mut self, group: &usvg::Group, outer: Transform, alpha: f32) -> Result<(), Error> {
        let transform = outer.pre_concat(group.transform());
        let alpha = alpha * group.opacity().get();
        for node in group.children() {
            match node {
                usvg::Node::Group(inner) => self.walk(inner, transform, alpha)?,
                usvg::Node::Text(text) => self.walk(text.flattened(), transform, alpha)?,
                usvg::Node::Path(path) if path.is_visible() => self.path(path, transform, alpha)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn path(&mut self, path: &usvg::Path, transform: Transform, alpha: f32) -> Result<(), Error> {
        let stroke_first = path.paint_order() == usvg::PaintOrder::StrokeAndFill;
        for fill_now in [!stroke_first, stroke_first] {
            if fill_now {
                if let Some(fill) = path.fill() {
                    self.add(
                        path.data().clone().transform(transform),
                        fill.rule() == usvg::FillRule::EvenOdd,
                        fill.paint(),
                        alpha * fill.opacity().get(),
                    )?;
                }
            } else if let Some(stroke) = path.stroke() {
                // Fine enough for the largest icon drawn, however the path is scaled.
                let fine = (transform.sx.abs()
                    + transform.kx.abs()
                    + transform.sy.abs()
                    + transform.ky.abs())
                .clamp(0.01, 100.0)
                    * 8.0;
                let style = stroke.to_tiny_skia();
                let line = match &style.dash {
                    Some(dash) => path.data().dash(dash, fine),
                    None => Some(path.data().clone()),
                };
                let outline = line
                    .and_then(|line| line.stroke(&style, fine))
                    .and_then(|outline| outline.transform(transform));
                self.add(
                    outline,
                    false,
                    stroke.paint(),
                    alpha * stroke.opacity().get(),
                )?;
            }
        }
        Ok(())
    }
}

/// Where a curve really goes, not where its control points lie.
fn extent(path: &tiny_skia::Path) -> tiny_skia::Rect {
    path.compute_tight_bounds().unwrap_or_else(|| path.bounds())
}

/// Scale and shift onto the grid, so that nothing lies outside it. `canvas` is the viewBox, if
/// the drawing has one; what lies wholly outside it is not shown by a browser either, and goes.
fn fit(list: &mut Vec<Shape>, canvas: Option<(f32, f32)>) -> Option<Transform> {
    if let Some((w, h)) = canvas {
        let seen = |shape: &Shape| {
            let b = extent(&shape.path);
            b.right() > 0.0 && b.bottom() > 0.0 && b.left() < w && b.top() < h
        };
        if list.iter().any(seen) {
            list.retain(seen);
        }
    }
    let mut all = extent(&list.first()?.path);
    for shape in list.iter() {
        let b = extent(&shape.path);
        all = tiny_skia::Rect::from_ltrb(
            all.left().min(b.left()),
            all.top().min(b.top()),
            all.right().max(b.right()),
            all.bottom().max(b.bottom()),
        )?;
    }
    let kept = canvas.filter(|&(w, h)| {
        let (x, y) = (w * 0.02, h * 0.02);
        all.left() >= -x && all.top() >= -y && all.right() <= w + x && all.bottom() <= h + y
    });
    let (scale, cx, cy) = match kept {
        Some((w, h)) => {
            let (cx, cy) = (w / 2.0, h / 2.0);
            // The viewBox, widened by what little reaches over its edge.
            let half = cx
                .max(cy)
                .max(cx - all.left())
                .max(all.right() - cx)
                .max(cy - all.top())
                .max(all.bottom() - cy);
            (12.0 / half, cx, cy)
        }
        None => (
            20.0 / all.width().max(all.height()),
            all.left() + all.width() / 2.0,
            all.top() + all.height() / 2.0,
        ),
    };
    Some(Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        12.0 - cx * scale,
        12.0 - cy * scale,
    ))
}

/// Path data with absolute M, L, C and Z only.
fn data(path: tiny_skia::Path) -> String {
    let n = |v: f32| (v * 1000.0).round() / 1000.0;
    let mut out = String::new();
    let mut at = (0.0f32, 0.0f32);
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                out.push_str(&format!("M{} {}", n(p.x), n(p.y)));
                at = (p.x, p.y);
            }
            PathSegment::LineTo(p) => {
                out.push_str(&format!("L{} {}", n(p.x), n(p.y)));
                at = (p.x, p.y);
            }
            PathSegment::QuadTo(c, p) => {
                let one = (
                    at.0 + (c.x - at.0) * 2.0 / 3.0,
                    at.1 + (c.y - at.1) * 2.0 / 3.0,
                );
                let two = (p.x + (c.x - p.x) * 2.0 / 3.0, p.y + (c.y - p.y) * 2.0 / 3.0);
                out.push_str(&format!(
                    "C{} {} {} {} {} {}",
                    n(one.0),
                    n(one.1),
                    n(two.0),
                    n(two.1),
                    n(p.x),
                    n(p.y)
                ));
                at = (p.x, p.y);
            }
            PathSegment::CubicTo(a, b, p) => {
                out.push_str(&format!(
                    "C{} {} {} {} {} {}",
                    n(a.x),
                    n(a.y),
                    n(b.x),
                    n(b.y),
                    n(p.x),
                    n(p.y)
                ));
                at = (p.x, p.y);
            }
            PathSegment::Close => out.push('Z'),
        }
    }
    out
}

/// The JSON of the icon that `input` holds.
pub fn resolve(input: &[u8]) -> Result<String, Error> {
    resolve_with(input, load_fonts, || {})
}

/// Read first: the names a drawing uses most, and the default ones for serif, sans-serif and
/// monospace.
#[cfg(windows)]
const FIRST_FONTS: [&str; 16] = [
    "arial.ttf",
    "arialbd.ttf",
    "ariali.ttf",
    "arialbi.ttf",
    "times.ttf",
    "timesbd.ttf",
    "timesi.ttf",
    "timesbi.ttf",
    "cour.ttf",
    "courbd.ttf",
    "couri.ttf",
    "courbi.ttf",
    "segoeui.ttf",
    "segoeuib.ttf",
    "segoeuii.ttf",
    "segoeuiz.ttf",
];

/// More of either than this and every font is read rather than compared.
#[cfg(windows)]
const MAX_NAMES: usize = 64;
#[cfg(windows)]
const MAX_LETTERS: usize = 4096;
#[cfg(windows)]
const FIRST_FAMILIES: [PCWSTR; 4] = [
    w!("Arial"),
    w!("Times New Roman"),
    w!("Courier New"),
    w!("Segoe UI"),
];

#[cfg(not(windows))]
pub fn load_fonts(options: &mut usvg::Options, _: &usvg::roxmltree::Document) {
    crate::picture::svg::system_fonts(options.fontdb_mut());
}

/// The fonts `document` needs: the first ones, and every font of the PC, which takes seconds when
/// cold, only if it names another or has a letter they lack.
#[cfg(windows)]
pub fn load_fonts(options: &mut usvg::Options, document: &usvg::roxmltree::Document) {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let folder = std::path::Path::new(&root).join("Fonts");
    for name in FIRST_FONTS {
        // One that is not there is made up for by reading them all.
        let _ = options.fontdb_mut().load_font_file(folder.join(name));
    }
    let enough = Wanted::of(document).is_some_and(|wanted| {
        wanted.names.iter().all(|name| {
            let query = usvg::fontdb::Query {
                families: &[usvg::fontdb::Family::Name(name)],
                ..Default::default()
            };
            options.fontdb.query(&query).is_some()
        }) && !lacks_a_letter(&wanted.letters).unwrap_or(true)
    });
    if !enough {
        options.fontdb_mut().load_system_fonts();
    }
}

#[cfg(windows)]
/// The families a drawing names and the letters it writes.
#[derive(Default)]
struct Wanted {
    names: BTreeSet<String>,
    letters: BTreeSet<char>,
}

#[cfg(windows)]
impl Wanted {
    /// Reads `document` once, without drawing it. `None` when there is too much to compare, or
    /// a `font` shorthand, which is not taken apart.
    fn of(document: &usvg::roxmltree::Document) -> Option<Wanted> {
        let mut wanted = Wanted::default();
        for node in document.descendants() {
            if node.is_element() {
                if let Some(list) = node.attribute("font-family") {
                    wanted.families(list)?;
                }
                if node.attribute("font").is_some() {
                    return None;
                }
                if let Some(style) = node.attribute("style") {
                    wanted.css(style)?;
                }
                continue;
            }
            let Some(text) = node.text().filter(|_| node.is_text()) else {
                continue;
            };
            match node.parent().map(|parent| parent.tag_name().name()) {
                Some("style") => wanted.css(text)?,
                Some("title" | "desc" | "metadata") => {}
                _ => {
                    for letter in text.chars() {
                        if !letter.is_whitespace() && !letter.is_control() {
                            wanted.letters.insert(letter);
                        }
                        if wanted.letters.len() > MAX_LETTERS {
                            return None;
                        }
                    }
                }
            }
        }
        Some(wanted)
    }

    /// The declarations of a style, or of a sheet of them.
    fn css(&mut self, text: &str) -> Option<()> {
        for declaration in text.split([';', '{', '}']) {
            let Some((key, value)) = declaration.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            if key.ends_with("font-family") {
                self.families(value)?;
            } else if key.ends_with("font") {
                return None;
            }
        }
        Some(())
    }

    /// A list as in `font-family`. The names that the first fonts stand in for are left out.
    fn families(&mut self, list: &str) -> Option<()> {
        for name in list.split(',') {
            let name = name.split('!').next().unwrap_or_default();
            let name = name.trim().trim_matches(['"', '\'']).trim();
            let generic = [
                "serif",
                "sans-serif",
                "monospace",
                "inherit",
                "initial",
                "unset",
            ];
            if !name.is_empty() && !generic.iter().any(|g| name.eq_ignore_ascii_case(g)) {
                self.names.insert(name.to_owned());
            }
            if self.names.len() > MAX_NAMES {
                return None;
            }
        }
        Some(())
    }
}

#[cfg(windows)]
/// Whether one of `letters` is in none of the first families.
fn lacks_a_letter(letters: &BTreeSet<char>) -> windows::core::Result<bool> {
    // SAFETY: plain COM calls with valid out pointers and constant names.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut collection = None;
        factory.GetSystemFontCollection(&mut collection, false)?;
        let Some(collection) = collection else {
            return Ok(true);
        };
        let mut fonts = Vec::new();
        for family in FIRST_FAMILIES {
            let (mut index, mut exists) = (0, Default::default());
            collection.FindFamilyName(family, &mut index, &mut exists)?;
            if exists.as_bool() {
                fonts.push(collection.GetFontFamily(index)?.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )?);
            }
        }
        for &letter in letters {
            let mut found = false;
            for font in &fonts {
                found = found || font.HasCharacter(u32::from(letter))?.as_bool();
            }
            if !found {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Nothing a drawing links to is opened.
fn no_images() -> usvg::ImageHrefResolver<'static> {
    usvg::ImageHrefResolver {
        resolve_string: Box::new(|_, _| None),
        resolve_data: Box::new(|_, _, _| None),
    }
}

/// `resolve`, with `fonts` run only for a drawing with letters and `ready` once nothing but the
/// drawing is left to do.
pub fn resolve_with(
    input: &[u8],
    fonts: impl FnOnce(&mut usvg::Options, &usvg::roxmltree::Document),
    ready: impl FnOnce(),
) -> Result<String, Error> {
    if input.len() > MAX_IN {
        return Err(too_large());
    }
    let text = text_of(input)?;
    let start = text.trim_start().to_ascii_lowercase();
    if ["http://", "https://", "www."]
        .iter()
        .any(|s| start.starts_with(s))
    {
        return Err(link());
    }
    let mut text = unwrap(text)?;
    if !text.contains("<svg") {
        text = bare_path(&text).ok_or_else(not_svg)?;
    }
    let (xml, framed) = repair(&text)?;

    let parsing = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    let document =
        usvg::roxmltree::Document::parse_with_options(&xml, parsing).map_err(|e| match e {
            usvg::roxmltree::Error::NodesLimitReached => too_large(),
            _ => not_svg(),
        })?;
    let elements = || document.descendants().filter(|n| n.is_element());
    let mut options = usvg::Options {
        image_href_resolver: no_images(),
        ..Default::default()
    };
    if elements().any(|n| n.tag_name().name() == "text") {
        letters_within_limit(&document).map_err(|_| too_large())?;
        fonts(&mut options, &document);
    }
    ready();
    let images = elements().any(|n| matches!(n.tag_name().name(), "image" | "feImage"));
    let tree = usvg::Tree::from_xmltree(&document, &options).map_err(|e| match e {
        usvg::Error::ElementsLimitReached => too_large(),
        _ => nothing(),
    })?;

    let mut shapes = Shapes::default();
    shapes.walk(tree.root(), Transform::identity(), 1.0)?;
    let size = tree.size();
    let canvas = framed.then_some((size.width(), size.height()));
    let empty = || if images { photo() } else { nothing() };
    let place = fit(&mut shapes.list, canvas).ok_or_else(empty)?;
    let own = shapes.list.iter().any(|s| s.color != shapes.list[0].color);
    let paths: Vec<serde_json::Value> = shapes
        .list
        .into_iter()
        .filter_map(|shape| {
            let [r, g, b] = shape.color;
            let path = shape.path.transform(place)?;
            let bounds = path.bounds();
            (bounds.left() >= -24.0
                && bounds.top() >= -24.0
                && bounds.right() <= 48.0
                && bounds.bottom() <= 48.0)
                .then(|| {
                    json!({
                        "d": data(path),
                        "rule": if shape.even_odd { "evenodd" } else { "nonzero" },
                        "color": format!("#{r:02x}{g:02x}{b:02x}"),
                        "alpha": shape.alpha,
                    })
                })
        })
        .collect();
    if paths.is_empty() {
        return Err(empty());
    }
    let out = json!({"v": 1, "own": own, "paths": paths}).to_string();
    if out.len() > MAX_OUT {
        return Err(too_large());
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
