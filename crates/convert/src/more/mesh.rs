//! One mesh model for every 3D format: triangles over welded corners, each corner with a
//! position and, if the file has them, a normal and a colour. STL, OBJ and PLY are here.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::{gltf, render, threemf};
use crate::{Ctx, Error, Job, Kind, Offer};

pub(super) const KINDS: &[&str] = &["stl", "obj", "ply", "glb", "gltf", "3mf"];

const MAX_INPUT: u64 = 256 << 20;
pub(super) const MAX_TRIANGLES: usize = 3_000_000;
pub(super) const MAX_VERTICES: usize = 6_000_000;

pub(super) type Rgba = [u8; 4];
pub(super) const WHITE: Rgba = [255; 4];

#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub pos: [f64; 3],
    pub normal: Option<[f64; 3]>,
    pub color: Option<Rgba>,
}

impl Corner {
    pub fn at(pos: [f64; 3]) -> Corner {
        Corner {
            pos,
            normal: None,
            color: None,
        }
    }
}

/// Which axis points up, for the formats that say so.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Up {
    Y,
    Z,
}

#[derive(Default)]
pub(super) struct Mesh {
    pub positions: Vec<[f32; 3]>,
    /// Empty, or one for each position.
    pub normals: Vec<[f32; 3]>,
    /// Empty, or one for each position.
    pub colors: Vec<Rgba>,
    pub triangles: Vec<[u32; 3]>,
    /// Metres in one unit, if the file says so.
    pub unit: Option<f64>,
    pub up: Option<Up>,
}

pub(super) fn damaged() -> Error {
    Error::new("The 3D file is damaged")
}

pub(super) fn too_big() -> Error {
    Error::new("The 3D model is too large")
}

#[derive(Default)]
pub(super) struct Builder {
    mesh: Mesh,
    seen: HashMap<([u32; 6], Rgba), u32>,
    any_color: bool,
    no_normal: bool,
}

impl Builder {
    pub fn triangle(&mut self, corners: [Corner; 3]) -> Result<(), Error> {
        if self.mesh.triangles.len() >= MAX_TRIANGLES {
            return Err(too_big());
        }
        let mut t = [0u32; 3];
        for (slot, c) in t.iter_mut().zip(corners) {
            let pos = c.pos.map(|v| v as f32);
            let normal = c.normal.unwrap_or_default().map(|v| v as f32);
            if pos.iter().chain(&normal).any(|v| !v.is_finite()) {
                return Err(Error::new("The 3D file has numbers that are not numbers"));
            }
            self.no_normal |= c.normal.is_none();
            self.any_color |= c.color.is_some();
            let color = c.color.unwrap_or(WHITE);
            let mut key = [0u32; 6];
            for (k, v) in key.iter_mut().zip(pos.iter().chain(&normal)) {
                *k = v.to_bits();
            }
            let next = self.mesh.positions.len();
            *slot = match self.seen.get(&(key, color)) {
                Some(&i) => i,
                None => {
                    if next >= MAX_VERTICES {
                        return Err(too_big());
                    }
                    self.seen.insert((key, color), next as u32);
                    self.mesh.positions.push(pos);
                    self.mesh.normals.push(normal);
                    self.mesh.colors.push(color);
                    next as u32
                }
            };
        }
        self.mesh.triangles.push(t);
        Ok(())
    }

    /// A polygon as a fan from its first corner.
    // ponytail: a concave face comes out wrong; ear clipping if such files turn up.
    pub fn polygon(&mut self, corners: &[Corner]) -> Result<(), Error> {
        for pair in corners.windows(2).skip(1) {
            self.triangle([corners[0], pair[0], pair[1]])?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<Mesh, Error> {
        if self.mesh.triangles.is_empty() {
            return Err(Error::new("There are no triangles inside"));
        }
        if self.no_normal {
            self.mesh.normals = Vec::new();
        }
        if !self.any_color {
            self.mesh.colors = Vec::new();
        }
        Ok(self.mesh)
    }
}

pub(super) fn offers(inputs: &[Kind]) -> Vec<Offer> {
    let all = [
        Offer::format("glb", "GLB", "lib:box").options(&[(
            "model",
            "No textures, no motion",
            "lib:box",
        )]),
        Offer::format("stl", "STL", "lib:shapes").options(&[
            ("binary", "Binary, shape only", "lib:binary"),
            ("text", "Text, shape only", "lib:text"),
        ]),
        Offer::format("obj", "OBJ", "lib:boxes").options(&[(
            "model",
            "Colours, no textures",
            "lib:box",
        )]),
        Offer::format("3mf", "3MF", "lib:package").options(&[(
            "model",
            "Colours, no textures",
            "lib:box",
        )]),
        Offer::format("ply", "PLY", "lib:pyramid").options(&[
            ("binary", "Binary, no textures", "lib:binary"),
            ("text", "Text, no textures", "lib:text"),
        ]),
        Offer::format("gltf", "GLTF", "lib:cuboid").options(&[(
            "model",
            "No textures, no motion",
            "lib:box",
        )]),
        Offer::format("png", "PNG preview", "lib:image"),
    ];
    all.into_iter()
        .filter(|o| !inputs.iter().all(|k| k.ext() == o.id))
        .collect()
}

pub(super) fn load(ctx: &Ctx, source: &Path, kind: &str) -> Result<Mesh, Error> {
    let bytes = super::read(ctx, source, MAX_INPUT)?;
    parse(&bytes, source, kind)
}

fn parse(bytes: &[u8], source: &Path, kind: &str) -> Result<Mesh, Error> {
    match kind {
        "stl" => stl(bytes),
        "obj" => obj(bytes, source),
        "ply" => ply(bytes),
        "3mf" => threemf::read(bytes.to_vec()),
        _ => gltf::read(bytes, source),
    }
}

pub(super) fn convert(
    job: &Job,
    ctx: &Ctx,
    source: &Path,
    kind: &str,
) -> Result<Vec<PathBuf>, Error> {
    let mesh = load(ctx, source, kind)?;
    ctx.progress(0.5);
    let text = job.option == Some("text");
    let out = match job.to {
        "stl" => write_stl(&mesh, text)?,
        "ply" => write_ply(&mesh, text),
        "glb" => gltf::write_glb(&mesh)?,
        "gltf" => gltf::write_gltf(&mesh)?,
        "3mf" => threemf::write(&mesh)?,
        "png" => render::png(&mesh, ctx)?,
        "obj" => return write_obj(&mesh, ctx, source),
        _ => return Err(Error::new("These files cannot be converted like that")),
    };
    // Done only if it opens again.
    if job.to != "png" {
        parse(&out, source, job.to)?;
    }
    Ok(vec![super::save(ctx, source, job.to, &out)?])
}

fn number(word: Option<&str>) -> Result<f64, Error> {
    word.and_then(|w| w.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(damaged)
}

fn three<'a>(words: &mut impl Iterator<Item = &'a str>) -> Result<[f64; 3], Error> {
    Ok([
        number(words.next())?,
        number(words.next())?,
        number(words.next())?,
    ])
}

fn stl(bytes: &[u8]) -> Result<Mesh, Error> {
    let mut mesh = Builder::default();
    let count = bytes
        .get(80..84)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64);
    let size = count.map(|n| 84 + 50 * n);
    let len = bytes.len() as u64;
    let looks_text = bytes.trim_ascii_start().starts_with(b"solid");
    // A binary file may also begin with "solid": the length decides first.
    if size == Some(len) || (!looks_text && size.is_some_and(|s| s <= len)) {
        let n = count.unwrap_or(0) as usize;
        if n > MAX_TRIANGLES {
            return Err(too_big());
        }
        for record in bytes[84..].as_chunks::<50>().0.iter().take(n) {
            let f = |at: usize| {
                f64::from(f32::from_le_bytes([
                    record[at],
                    record[at + 1],
                    record[at + 2],
                    record[at + 3],
                ]))
            };
            mesh.triangle(std::array::from_fn(|c| {
                let at = 12 + 12 * c;
                Corner::at([f(at), f(at + 4), f(at + 8)])
            }))?;
        }
    } else if looks_text {
        let text = std::str::from_utf8(bytes).map_err(|_| damaged())?;
        let mut words = text.split_ascii_whitespace();
        let mut face = Vec::new();
        while let Some(word) = words.next() {
            match word {
                "vertex" => face.push(Corner::at(three(&mut words)?)),
                "endloop" => {
                    if face.len() != 3 {
                        return Err(damaged());
                    }
                    mesh.triangle([face[0], face[1], face[2]])?;
                    face.clear();
                }
                _ => {}
            }
            if face.len() > 3 {
                return Err(damaged());
            }
        }
    } else {
        return Err(damaged());
    }
    mesh.finish()
}

pub(super) fn normal_of(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let v: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 && length.is_finite() {
        n.map(|x| x / length)
    } else {
        [0.0; 3]
    }
}

fn write_stl(mesh: &Mesh, text: bool) -> Result<Vec<u8>, Error> {
    let corners = |t: &[u32; 3]| t.map(|i| mesh.positions[i as usize]);
    if text {
        // About 250 bytes a triangle, and the reader takes no more than MAX_INPUT.
        if mesh.triangles.len() as u64 * 250 > MAX_INPUT {
            return Err(Error::new("Too large for text STL. Choose binary."));
        }
        let mut out = String::from("solid model\n");
        for t in &mesh.triangles {
            let [a, b, c] = corners(t);
            let n = normal_of(a, b, c);
            let _ = writeln!(out, "facet normal {} {} {}\nouter loop", n[0], n[1], n[2]);
            for v in [a, b, c] {
                let _ = writeln!(out, "vertex {} {} {}", v[0], v[1], v[2]);
            }
            out.push_str("endloop\nendfacet\n");
        }
        out.push_str("endsolid model\n");
        return Ok(out.into_bytes());
    }
    let mut out = vec![0u8; 80];
    out.extend((mesh.triangles.len() as u32).to_le_bytes());
    for t in &mesh.triangles {
        let [a, b, c] = corners(t);
        for v in [normal_of(a, b, c), a, b, c] {
            out.extend(v.iter().flat_map(|x| x.to_le_bytes()));
        }
        out.extend([0, 0]);
    }
    Ok(out)
}

/// The colours of the materials of an MTL file that lies next to the OBJ.
fn materials(bytes: &[u8], into: &mut HashMap<String, Rgba>) {
    let text = String::from_utf8_lossy(bytes);
    let mut name = String::new();
    for line in text.lines() {
        let line = line.trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let mut values = rest.split_ascii_whitespace();
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        match key {
            "newmtl" if into.len() < 10_000 => name = rest.to_string(),
            "Kd" => {
                if let Ok(c) = three(&mut values) {
                    let alpha = into.get(&name).map_or(255, |c| c[3]);
                    into.insert(name.clone(), [byte(c[0]), byte(c[1]), byte(c[2]), alpha]);
                }
            }
            "d" => {
                if let Ok(a) = number(values.next()) {
                    into.entry(name.clone()).or_insert(WHITE)[3] = byte(a);
                }
            }
            _ => {}
        }
    }
}

fn obj(bytes: &[u8], source: &Path) -> Result<Mesh, Error> {
    let text = String::from_utf8_lossy(bytes);
    let mut mesh = Builder::default();
    let mut points: Vec<([f64; 3], Option<Rgba>)> = Vec::new();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut colors = HashMap::new();
    let mut material = None;
    let mut libraries = 0;
    // 1 is the first item, -1 the last one so far.
    let index = |word: &str, len: usize| -> Result<usize, Error> {
        let n: i64 = word.parse().map_err(|_| damaged())?;
        let at = if n < 0 { len as i64 + n } else { n - 1 };
        usize::try_from(at)
            .ok()
            .filter(|&a| a < len)
            .ok_or_else(damaged)
    };
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("v") => {
                if points.len() >= MAX_VERTICES {
                    return Err(too_big());
                }
                let pos = three(&mut words)?;
                let rest: Vec<f64> = words.filter_map(|w| w.parse().ok()).take(4).collect();
                let color = (rest.len() == 3).then(|| {
                    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                    [b(rest[0]), b(rest[1]), b(rest[2]), 255]
                });
                points.push((pos, color));
            }
            Some("vn") => {
                if normals.len() >= MAX_VERTICES {
                    return Err(too_big());
                }
                normals.push(three(&mut words)?);
            }
            Some("f") => {
                let mut face = Vec::new();
                for word in words {
                    if face.len() >= 1000 {
                        return Err(too_big());
                    }
                    let mut parts = word.split('/');
                    let v = index(parts.next().unwrap_or(""), points.len())?;
                    let normal = match parts.nth(1) {
                        Some(n) if !n.is_empty() => Some(normals[index(n, normals.len())?]),
                        _ => None,
                    };
                    face.push(Corner {
                        pos: points[v].0,
                        normal,
                        color: points[v].1.or(material),
                    });
                }
                mesh.polygon(&face)?;
            }
            Some("mtllib") if libraries < 8 => {
                libraries += 1;
                let name = line.trim_start()["mtllib".len()..].trim();
                if let Some(bytes) = super::beside(source, name, 4 << 20) {
                    materials(&bytes, &mut colors);
                }
            }
            Some("usemtl") => {
                let name = line.trim_start()["usemtl".len()..].trim();
                material = colors.get(name).copied();
            }
            _ => {}
        }
    }
    mesh.finish()
}

fn write_obj(mesh: &Mesh, ctx: &Ctx, source: &Path) -> Result<Vec<PathBuf>, Error> {
    let size = mesh.positions.len() as u64 * 100 + mesh.triangles.len() as u64 * 50;
    if size > MAX_INPUT {
        return Err(too_big());
    }
    let unit = |c: u8| f64::from(c) / 255.0;
    // A material for each colour that fills whole triangles; the v lines carry the rest.
    let mut names: HashMap<Rgba, usize> = HashMap::new();
    let mut library = String::new();
    let face_color = |t: &[u32; 3]| {
        let c = mesh.colors.get(t[0] as usize)?;
        t.iter()
            .all(|&i| mesh.colors[i as usize] == *c)
            .then_some(*c)
    };
    for color in mesh.triangles.iter().filter_map(face_color) {
        if names.len() < 4096 && !names.contains_key(&color) {
            let n = names.len();
            names.insert(color, n);
            let [r, g, b, a] = color.map(unit);
            let _ = writeln!(library, "newmtl c{n}\nKd {r} {g} {b}\nd {a}");
        }
    }
    let mtl = (!library.is_empty()).then(|| ctx.output(source, "mtl"));
    let mut out = String::new();
    if let Some(name) = mtl.as_ref().and_then(|p| p.file_name()) {
        let _ = writeln!(out, "mtllib {}", name.to_string_lossy());
    }
    for (i, p) in mesh.positions.iter().enumerate() {
        let _ = write!(out, "v {} {} {}", p[0], p[1], p[2]);
        if let Some(c) = mesh.colors.get(i) {
            let [r, g, b, _] = c.map(unit);
            let _ = write!(out, " {r} {g} {b}");
        }
        out.push('\n');
    }
    for n in &mesh.normals {
        let _ = writeln!(out, "vn {} {} {}", n[0], n[1], n[2]);
    }
    let mut current = None;
    for t in &mesh.triangles {
        let name = face_color(t).and_then(|c| names.get(&c).copied());
        if let Some(name) = name.filter(|_| name != current) {
            let _ = writeln!(out, "usemtl c{name}");
            current = Some(name);
        }
        out.push('f');
        for i in t.map(|i| i + 1) {
            if mesh.normals.is_empty() {
                let _ = write!(out, " {i}");
            } else {
                let _ = write!(out, " {i}//{i}");
            }
        }
        out.push('\n');
    }
    let mut outputs = Vec::new();
    if let Some(path) = mtl {
        std::fs::write(&path, library)?;
        outputs.push(path);
    }
    let path = super::save(ctx, source, "obj", out.as_bytes())?;
    outputs.insert(0, path);
    Ok(outputs)
}

#[derive(Clone, Copy)]
enum Scalar {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Scalar {
    fn named(name: &str) -> Result<Scalar, Error> {
        Ok(match name {
            "char" | "int8" => Scalar::I8,
            "uchar" | "uint8" => Scalar::U8,
            "short" | "int16" => Scalar::I16,
            "ushort" | "uint16" => Scalar::U16,
            "int" | "int32" => Scalar::I32,
            "uint" | "uint32" => Scalar::U32,
            "float" | "float32" => Scalar::F32,
            "double" | "float64" => Scalar::F64,
            _ => return Err(damaged()),
        })
    }
}

/// The body of a PLY file, one number at a time.
enum Body<'a> {
    Text(std::str::SplitAsciiWhitespace<'a>),
    Bytes(&'a [u8], bool),
}

impl Body<'_> {
    fn next(&mut self, kind: Scalar) -> Result<f64, Error> {
        let value = match self {
            Body::Text(words) => number(words.next())?,
            Body::Bytes(bytes, big) => {
                let size = match kind {
                    Scalar::I8 | Scalar::U8 => 1,
                    Scalar::I16 | Scalar::U16 => 2,
                    Scalar::F64 => 8,
                    _ => 4,
                };
                let (head, rest) = bytes.split_at_checked(size).ok_or_else(damaged)?;
                *bytes = rest;
                let mut b = [0u8; 8];
                b[..size].copy_from_slice(head);
                if *big {
                    b[..size].reverse();
                }
                let four = [b[0], b[1], b[2], b[3]];
                match kind {
                    Scalar::I8 => f64::from(b[0] as i8),
                    Scalar::U8 => f64::from(b[0]),
                    Scalar::I16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    Scalar::U16 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    Scalar::I32 => f64::from(i32::from_le_bytes(four)),
                    Scalar::U32 => f64::from(u32::from_le_bytes(four)),
                    Scalar::F32 => f64::from(f32::from_le_bytes(four)),
                    Scalar::F64 => f64::from_le_bytes(b),
                }
            }
        };
        Ok(value)
    }
}

struct Property {
    name: String,
    kind: Scalar,
    /// The type of the length, if the property is a list.
    list: Option<Scalar>,
}

fn ply(bytes: &[u8]) -> Result<Mesh, Error> {
    let marker = b"end_header";
    let head = &bytes[..bytes.len().min(64 << 10)];
    let end = head
        .windows(marker.len())
        .position(|w| w == marker)
        .ok_or_else(damaged)?;
    let start = end
        + head[end..]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(damaged)?
        + 1;
    let header = std::str::from_utf8(&bytes[..end]).map_err(|_| damaged())?;
    if !header.starts_with("ply") {
        return Err(damaged());
    }
    let mut format = "";
    let mut elements: Vec<(&str, usize, Vec<Property>)> = Vec::new();
    for line in header.lines() {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            ["format", f, _] => format = *f,
            ["element", name, count] => {
                let count = count.parse().map_err(|_| damaged())?;
                elements.push((*name, count, Vec::new()));
            }
            ["property", rest @ ..] => {
                let last = elements.last_mut().ok_or_else(damaged)?;
                if last.2.len() >= 64 {
                    return Err(damaged());
                }
                last.2.push(match rest {
                    ["list", length, kind, name] => Property {
                        name: (*name).to_string(),
                        kind: Scalar::named(kind)?,
                        list: Some(Scalar::named(length)?),
                    },
                    [kind, name] => Property {
                        name: (*name).to_string(),
                        kind: Scalar::named(kind)?,
                        list: None,
                    },
                    _ => return Err(damaged()),
                });
            }
            _ => {}
        }
    }
    let data = &bytes[start..];
    let mut body = match format {
        "ascii" => Body::Text(
            std::str::from_utf8(data)
                .map_err(|_| damaged())?
                .split_ascii_whitespace(),
        ),
        "binary_little_endian" => Body::Bytes(data, false),
        "binary_big_endian" => Body::Bytes(data, true),
        _ => return Err(damaged()),
    };
    let mut points: Vec<Corner> = Vec::new();
    let mut mesh = Builder::default();
    for (name, count, properties) in &elements {
        // Every property takes at least one byte, so a count the file cannot hold is a lie.
        if properties.is_empty() || *count > data.len() / properties.len() {
            return Err(damaged());
        }
        if *name == "vertex" {
            if *count > MAX_VERTICES {
                return Err(too_big());
            }
            points.reserve(*count);
        }
        for _ in 0..*count {
            let mut pos = [0.0; 3];
            let mut normal = [None; 3];
            let mut color = [None; 4];
            let mut indices = Vec::new();
            for p in properties {
                if let Some(length) = p.list {
                    let n = body.next(length)?;
                    if !(0.0..=1000.0).contains(&n) {
                        return Err(damaged());
                    }
                    for _ in 0..n as usize {
                        let v = body.next(p.kind)?;
                        if p.name.starts_with("vertex_ind") {
                            indices.push(v);
                        }
                    }
                    continue;
                }
                let v = body.next(p.kind)?;
                let byte = match p.kind {
                    Scalar::F32 | Scalar::F64 => v * 255.0,
                    _ => v,
                }
                .clamp(0.0, 255.0)
                .round() as u8;
                match p.name.as_str() {
                    "x" => pos[0] = v,
                    "y" => pos[1] = v,
                    "z" => pos[2] = v,
                    "nx" => normal[0] = Some(v),
                    "ny" => normal[1] = Some(v),
                    "nz" => normal[2] = Some(v),
                    "red" => color[0] = Some(byte),
                    "green" => color[1] = Some(byte),
                    "blue" => color[2] = Some(byte),
                    "alpha" => color[3] = Some(byte),
                    _ => {}
                }
            }
            let color = match color {
                [Some(r), Some(g), Some(b), a] => Some([r, g, b, a.unwrap_or(255)]),
                _ => None,
            };
            if *name == "vertex" {
                let normal = match normal {
                    [Some(x), Some(y), Some(z)] => Some([x, y, z]),
                    _ => None,
                };
                points.push(Corner { pos, normal, color });
            } else if *name == "face" {
                let mut face = Vec::with_capacity(indices.len());
                for i in indices {
                    if i < 0.0 {
                        return Err(damaged());
                    }
                    let mut corner = *points.get(i as usize).ok_or_else(damaged)?;
                    corner.color = color.or(corner.color);
                    face.push(corner);
                }
                mesh.polygon(&face)?;
            }
        }
    }
    mesh.finish()
}

fn write_ply(mesh: &Mesh, text: bool) -> Vec<u8> {
    let (normals, colors) = (!mesh.normals.is_empty(), !mesh.colors.is_empty());
    let format = if text {
        "ascii"
    } else {
        "binary_little_endian"
    };
    let mut head = format!(
        "ply\nformat {format} 1.0\nelement vertex {}\n",
        mesh.positions.len()
    );
    head.push_str("property float x\nproperty float y\nproperty float z\n");
    if normals {
        head.push_str("property float nx\nproperty float ny\nproperty float nz\n");
    }
    if colors {
        for c in ["red", "green", "blue", "alpha"] {
            let _ = writeln!(head, "property uchar {c}");
        }
    }
    let _ = writeln!(
        head,
        "element face {}\nproperty list uchar int vertex_indices\nend_header",
        mesh.triangles.len()
    );
    let mut out = head.into_bytes();
    for (i, p) in mesh.positions.iter().enumerate() {
        let floats = p.iter().chain(mesh.normals.get(i).into_iter().flatten());
        let color = mesh.colors.get(i);
        if text {
            let mut words: Vec<String> = floats.map(f32::to_string).collect();
            words.extend(color.into_iter().flatten().map(u8::to_string));
            out.extend(words.join(" ").bytes());
            out.push(b'\n');
        } else {
            out.extend(floats.flat_map(|v| v.to_le_bytes()));
            out.extend(color.into_iter().flatten());
        }
    }
    for t in &mesh.triangles {
        if text {
            out.extend(format!("3 {} {} {}\n", t[0], t[1], t[2]).bytes());
        } else {
            out.push(3);
            out.extend(t.iter().flat_map(|i| i.to_le_bytes()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    const OBJ: &[u8] = b"mtllib c.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nusemtl red\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n";
    const MTL: &[u8] = b"newmtl red\nKd 1 0 0\n";

    fn tetra() -> Bench {
        Bench::new(&[("a.obj", OBJ), ("c.mtl", MTL)])
    }

    fn open(path: &Path) -> Mesh {
        let bytes = std::fs::read(path).expect("output");
        parse(&bytes, path, Kind::of(path).ext()).expect("readable")
    }

    fn only_first(mut bench: Bench) -> Bench {
        bench.inputs.truncate(1);
        bench
    }

    #[test]
    fn every_format_reads_what_every_other_wrote() {
        for first in ["stl", "ply", "glb", "gltf", "3mf", "obj"] {
            let bench = only_first(tetra());
            let made = match first {
                "obj" => bench.inputs.clone(),
                _ => bench.run(first, None).expect(first),
            };
            let mesh = open(&made[0]);
            assert_eq!(mesh.triangles.len(), 4, "{first}");
            if first != "stl" {
                assert_eq!(mesh.colors[0], [255, 0, 0, 255], "{first}");
            }
            let bytes = std::fs::read(&made[0]).expect("output");
            let name = format!("b.{first}");
            let mtl = made.get(1).map(|p| std::fs::read(p).expect("mtl"));
            for to in KINDS.iter().filter(|t| **t != first) {
                let mut samples: Vec<(&str, &[u8])> = vec![(&name, &bytes)];
                if first == "obj" {
                    samples.push(("c.mtl", mtl.as_deref().unwrap_or(MTL)));
                }
                let again = only_first(Bench::new(&samples));
                let out = again.run(to, None).expect(to);
                assert_eq!(open(&out[0]).triangles.len(), 4, "{first} to {to}");
            }
        }
    }

    #[test]
    fn text_forms_and_a_preview() {
        for to in ["stl", "ply"] {
            let bench = only_first(tetra());
            let out = bench.run(to, Some("text")).expect(to);
            assert_eq!(open(&out[0]).triangles.len(), 4);
        }
        let bench = only_first(tetra());
        let out = bench.run("png", None).expect("png");
        let png = std::fs::read(&out[0]).expect("png");
        assert!(png.starts_with(b"\x89PNG") && png.ends_with(b"IEND\xae\x42\x60\x82"));
    }

    #[test]
    fn hostile_models_are_refused() {
        let mut huge = vec![0u8; 80];
        huge.extend(u32::MAX.to_le_bytes());
        huge.extend([0; 50]);
        let bad: [(&str, &[u8]); 8] = [
            ("a.stl", &huge),
            ("a.stl", b"solid x\nvertex nan 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\n"),
            ("a.obj", b"v 0 0 0\nv 1 0 0\nv 0 inf 0\nf 1 2 3\n"),
            ("a.obj", b"v 0 0 0\nf 1 2 9999999999\n"),
            ("a.ply", b"ply\nformat ascii 1.0\nelement vertex 999999999999\nproperty float x\nend_header\n"),
            ("a.glb", b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\xffJSON"),
            ("a.gltf", br#"{"asset":{"version":"2.0"},"buffers":[{"uri":"../secret.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0}]}"#),
            ("a.3mf", b"PK\x03\x04junk"),
        ];
        for (name, bytes) in bad {
            let to = if name == "a.stl" { "ply" } else { "stl" };
            assert!(
                Bench::new(&[(name, bytes)]).run(to, None).is_err(),
                "{name}"
            );
        }
    }

    #[test]
    fn files_elsewhere_are_never_opened() {
        let source = Path::new("x/a.obj");
        for name in [
            "../a.mtl",
            "c:\\a.mtl",
            "http://a/b.mtl",
            "\\\\host\\a",
            "..",
            "",
        ] {
            assert!(super::super::beside(source, name, 100).is_none(), "{name}");
        }
    }
}
