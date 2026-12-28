//! glTF 2.0, as one GLB file or as JSON. Only data inside the file and plain file names next to
//! it are read; no other path and no address.

use std::path::Path;

use serde_json::{Value, json};

use super::mesh::{Builder, Corner, MAX_TRIANGLES, Mesh, Rgba, Up, damaged, too_big};
use crate::Error;
use crate::docs::base64;

const MAX_BUFFERS: u64 = 256 << 20;
const MAX_NODES: usize = 100_000;

/// Column-major, as glTF writes it.
type Matrix = [f64; 16];

const IDENTITY: Matrix = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        let (col, row) = (i / 4, i % 4);
        (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum()
    })
}

fn apply(m: &Matrix, p: [f64; 3], w: f64) -> [f64; 3] {
    std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r] * w)
}

fn numbers<const N: usize>(v: &Value, default: [f64; N]) -> [f64; N] {
    match v.as_array() {
        Some(a) if a.len() == N => std::array::from_fn(|i| a[i].as_f64().unwrap_or(default[i])),
        _ => default,
    }
}

fn local(node: &Value) -> Matrix {
    if node["matrix"].is_array() {
        return numbers(&node["matrix"], IDENTITY);
    }
    let [tx, ty, tz] = numbers(&node["translation"], [0.; 3]);
    let [x, y, z, w] = numbers(&node["rotation"], [0., 0., 0., 1.]);
    let [sx, sy, sz] = numbers(&node["scale"], [1.; 3]);
    [
        (1. - 2. * (y * y + z * z)) * sx,
        2. * (x * y + z * w) * sx,
        2. * (x * z - y * w) * sx,
        0.,
        2. * (x * y - z * w) * sy,
        (1. - 2. * (x * x + z * z)) * sy,
        2. * (y * z + x * w) * sy,
        0.,
        2. * (x * z + y * w) * sz,
        2. * (y * z - x * w) * sz,
        (1. - 2. * (x * x + y * y)) * sz,
        0.,
        tx,
        ty,
        tz,
        1.,
    ]
}

fn linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// From linear light, as glTF stores colour, to the usual sRGB byte.
fn srgb(c: f64) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

struct Doc {
    json: Value,
    buffers: Vec<Vec<u8>>,
}

fn index(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

impl Doc {
    /// The numbers of an accessor, `width` for each element, and the elements.
    fn accessor(&self, at: &Value) -> Result<(Vec<f64>, usize), Error> {
        let a = &self.json["accessors"][index(at).ok_or_else(damaged)?];
        if !a["sparse"].is_null() {
            return Err(Error::new("This glTF uses a form that is not read"));
        }
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err(damaged()),
        };
        let kind = a["componentType"].as_u64().ok_or_else(damaged)?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(damaged()),
        };
        let count = index(&a["count"]).ok_or_else(damaged)?;
        if count > MAX_TRIANGLES * 3 {
            return Err(too_big());
        }
        let view = &self.json["bufferViews"][index(&a["bufferView"]).ok_or_else(damaged)?];
        let buffer = self
            .buffers
            .get(index(&view["buffer"]).ok_or_else(damaged)?)
            .ok_or_else(damaged)?;
        let start = index(&view["byteOffset"]).unwrap_or(0);
        let length = index(&view["byteLength"]).ok_or_else(damaged)?;
        let data = start
            .checked_add(length)
            .and_then(|end| buffer.get(start..end))
            .ok_or_else(damaged)?;
        let step = index(&view["byteStride"]).unwrap_or(width * size);
        if step < width * size || step > 255 {
            return Err(damaged());
        }
        let offset = index(&a["byteOffset"]).unwrap_or(0);
        // The bytes must be there before anything is allocated for them.
        let needed = match count {
            0 => 0,
            n => (n - 1) * step + width * size,
        };
        if offset.checked_add(needed).is_none_or(|end| end > data.len()) {
            return Err(damaged());
        }
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            for c in 0..width {
                let at = offset + i * step + c * size;
                let mut b = [0u8; 4];
                b[..size].copy_from_slice(&data[at..at + size]);
                let (value, most) = match kind {
                    5120 => (f64::from(b[0] as i8), 127.0),
                    5121 => (f64::from(b[0]), 255.0),
                    5122 => (f64::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                    5123 => (f64::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                    5125 => (f64::from(u32::from_le_bytes(b)), 1.0),
                    _ => (f64::from(f32::from_le_bytes(b)), 1.0),
                };
                out.push(if normalized { value / most } else { value });
            }
        }
        Ok((out, width))
    }

    fn primitive(&self, p: &Value, matrix: &Matrix, mesh: &mut Builder) -> Result<(), Error> {
        let mode = p["mode"].as_u64().unwrap_or(4);
        let attributes = &p["attributes"];
        if !(4..=6).contains(&mode) || attributes["POSITION"].is_null() {
            return Ok(());
        }
        let (positions, width) = self.accessor(&attributes["POSITION"])?;
        if width != 3 {
            return Err(damaged());
        }
        let count = positions.len() / 3;
        let normals = match &attributes["NORMAL"] {
            Value::Null => None,
            a => Some(self.accessor(a)?).filter(|(n, w)| *w == 3 && n.len() == count * 3),
        };
        let colors = match &attributes["COLOR_0"] {
            Value::Null => None,
            a => Some(self.accessor(a)?).filter(|(n, w)| *w >= 3 && n.len() == count * w),
        };
        let factor = index(&p["material"]).map(|m| {
            numbers(
                &self.json["materials"][m]["pbrMetallicRoughness"]["baseColorFactor"],
                [1.; 4],
            )
        });
        let indices = match &p["indices"] {
            Value::Null => (0..count).collect::<Vec<_>>(),
            a => self.accessor(a)?.0.iter().map(|&v| v as usize).collect(),
        };
        let corner = |i: usize| -> Result<Corner, Error> {
            if i >= count {
                return Err(damaged());
            }
            let pos = std::array::from_fn(|c| positions[i * 3 + c]);
            let normal = normals.as_ref().map(|(n, _)| {
                let n = apply(matrix, std::array::from_fn(|c| n[i * 3 + c]), 0.0);
                let length = n.iter().map(|v| v * v).sum::<f64>().sqrt();
                n.map(|v| if length > 0.0 { v / length } else { 0.0 })
            });
            let color: Option<Rgba> = (colors.is_some() || factor.is_some()).then(|| {
                let mut c = factor.unwrap_or([1.; 4]);
                if let Some((values, w)) = &colors {
                    for (k, v) in values[i * w..(i + 1) * w].iter().take(4).enumerate() {
                        c[k] *= v;
                    }
                }
                let alpha = (c[3].clamp(0.0, 1.0) * 255.0).round() as u8;
                [srgb(c[0]), srgb(c[1]), srgb(c[2]), alpha]
            });
            Ok(Corner {
                pos: apply(matrix, pos, 1.0),
                normal,
                color,
            })
        };
        let step = if mode == 4 { 3 } else { 1 };
        let mut at = 0;
        while at + 2 < indices.len() {
            let [a, b, c] = match mode {
                5 if at % 2 == 1 => [at + 1, at, at + 2],
                6 => [0, at + 1, at + 2],
                _ => [at, at + 1, at + 2],
            };
            mesh.triangle([
                corner(indices[a])?,
                corner(indices[b])?,
                corner(indices[c])?,
            ])?;
            at += step;
        }
        Ok(())
    }
}

/// The JSON chunk and the binary chunk of a GLB file.
fn chunks(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), Error> {
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(damaged)
    };
    if word(4)? != 2 {
        return Err(Error::new("Only glTF version 2 is read"));
    }
    let mut at = 12;
    let mut json = None;
    let mut binary = None;
    while at + 8 <= bytes.len() {
        let length = word(at)?;
        let data = bytes[at + 8..].get(..length).ok_or_else(damaged)?;
        match &bytes[at + 4..at + 8] {
            b"JSON" => json = Some(data),
            b"BIN\0" => binary = Some(data),
            _ => {}
        }
        at += 8 + length;
    }
    Ok((json.ok_or_else(damaged)?, binary))
}

pub(super) fn read(bytes: &[u8], source: &Path) -> Result<Mesh, Error> {
    let (text, binary) = if bytes.starts_with(b"glTF") {
        chunks(bytes)?
    } else {
        (bytes, None)
    };
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let json: Value = serde_json::from_slice(text).map_err(|_| damaged())?;
    let required = json["extensionsRequired"].as_array();
    if required.is_some_and(|r| r.iter().any(|e| e != "KHR_materials_unlit")) {
        return Err(Error::new("This glTF uses a form that is not read"));
    }
    let mut buffers = Vec::new();
    let mut total = 0u64;
    for (i, buffer) in json["buffers"].as_array().into_iter().flatten().enumerate() {
        let data = match buffer["uri"].as_str() {
            None => binary.filter(|_| i == 0).ok_or_else(damaged)?.to_vec(),
            Some(uri) if uri.starts_with("data:") => {
                let (_, data) = uri.split_once(";base64,").ok_or_else(damaged)?;
                base64::decode(data.as_bytes())
            }
            Some(uri) => {
                super::beside(source, &uri.replace("%20", " "), MAX_BUFFERS).ok_or_else(|| {
                    Error::new("The data of the model has to be a file next to it")
                })?
            }
        };
        total += data.len() as u64;
        if total > MAX_BUFFERS {
            return Err(too_big());
        }
        buffers.push(data);
    }
    let doc = Doc { json, buffers };
    let nodes = doc.json["nodes"].as_array().cloned().unwrap_or_default();
    let meshes = &doc.json["meshes"];
    let scene = &doc.json["scenes"][index(&doc.json["scene"]).unwrap_or(0)]["nodes"];
    let roots: Vec<usize> = match scene.as_array() {
        Some(a) => a.iter().filter_map(index).collect(),
        None => {
            let children: std::collections::HashSet<usize> = nodes
                .iter()
                .flat_map(|n| n["children"].as_array().into_iter().flatten())
                .filter_map(index)
                .collect();
            (0..nodes.len()).filter(|i| !children.contains(i)).collect()
        }
    };
    let mut mesh = Builder::default();
    let mut stack: Vec<(usize, Matrix, u32)> =
        roots.into_iter().map(|r| (r, IDENTITY, 0)).collect();
    let mut visits = 0;
    let mut primitives = 0;
    while let Some((i, parent, depth)) = stack.pop() {
        visits += 1;
        // A loop of nodes ends here.
        if visits > MAX_NODES || depth > 64 || stack.len() > MAX_NODES {
            return Err(too_big());
        }
        let node = nodes.get(i).ok_or_else(damaged)?;
        let matrix = times(&parent, &local(node));
        if let Some(m) = index(&node["mesh"]) {
            for p in meshes[m]["primitives"].as_array().into_iter().flatten() {
                primitives += 1;
                if primitives > 10_000 {
                    return Err(too_big());
                }
                doc.primitive(p, &matrix, &mut mesh)?;
            }
        }
        for child in node["children"].as_array().into_iter().flatten() {
            stack.push((index(child).ok_or_else(damaged)?, matrix, depth + 1));
        }
    }
    let mut mesh = mesh.finish()?;
    mesh.unit = Some(1.0);
    mesh.up = Some(Up::Y);
    Ok(mesh)
}

/// The JSON and the one buffer of a mesh.
fn build(mesh: &Mesh) -> Result<(Value, Vec<u8>), Error> {
    if mesh.positions.len() as u64 * 40 + mesh.triangles.len() as u64 * 12 > MAX_BUFFERS / 2 {
        return Err(too_big());
    }
    let scale = mesh.unit.unwrap_or(1.0) as f32;
    let turn = |v: [f32; 3]| match mesh.up {
        Some(Up::Z) => [v[0], v[2], -v[1]],
        _ => v,
    };
    let positions: Vec<[f32; 3]> = mesh
        .positions
        .iter()
        .map(|&p| turn(p).map(|v| v * scale))
        .collect();
    let mut low = [f32::MAX; 3];
    let mut high = [f32::MIN; 3];
    for p in &positions {
        for i in 0..3 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let count = positions.len();
    let mut data = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut add = |bytes: Vec<u8>, target: u32, mut accessor: Value| {
        views.push(
            json!({"buffer": 0, "byteOffset": data.len(), "byteLength": bytes.len(), "target": target}),
        );
        data.extend(bytes);
        accessor["bufferView"] = (views.len() - 1).into();
        accessors.push(accessor);
        accessors.len() - 1
    };
    let floats = |all: &[[f32; 3]]| all.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let mut attributes = json!({});
    attributes["POSITION"] = add(
        floats(&positions),
        34962,
        json!({"componentType": 5126, "count": count, "type": "VEC3", "min": low, "max": high}),
    )
    .into();
    // A normal of no length is not allowed, so then there are none.
    if !mesh.normals.is_empty() && mesh.normals.iter().all(|n| *n != [0.0; 3]) {
        let normals: Vec<[f32; 3]> = mesh.normals.iter().map(|&n| turn(n)).collect();
        attributes["NORMAL"] = add(
            floats(&normals),
            34962,
            json!({"componentType": 5126, "count": count, "type": "VEC3"}),
        )
        .into();
    }
    if !mesh.colors.is_empty() {
        let bytes = mesh
            .colors
            .iter()
            .flat_map(|c| {
                [
                    linear(c[0]),
                    linear(c[1]),
                    linear(c[2]),
                    f32::from(c[3]) / 255.0,
                ]
            })
            .flat_map(f32::to_le_bytes)
            .collect();
        attributes["COLOR_0"] = add(
            bytes,
            34962,
            json!({"componentType": 5126, "count": count, "type": "VEC4"}),
        )
        .into();
    }
    let indices = add(
        mesh.triangles
            .iter()
            .flatten()
            .flat_map(|i| i.to_le_bytes())
            .collect(),
        34963,
        json!({"componentType": 5125, "count": mesh.triangles.len() * 3, "type": "SCALAR"}),
    );
    let json = json!({
        "asset": {"version": "2.0", "generator": "Whirl"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": attributes, "indices": indices, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"metallicFactor": 0}, "doubleSided": true}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": data.len()}],
    });
    Ok((json, data))
}

pub(super) fn write_glb(mesh: &Mesh) -> Result<Vec<u8>, Error> {
    let (json, mut data) = build(mesh)?;
    let mut text = json.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    data.resize(data.len().next_multiple_of(4), 0);
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(((12 + 8 + text.len() + 8 + data.len()) as u32).to_le_bytes());
    for (kind, chunk) in [(b"JSON", text), (b"BIN\0", data)] {
        out.extend((chunk.len() as u32).to_le_bytes());
        out.extend(kind);
        out.extend(chunk);
    }
    Ok(out)
}

pub(super) fn write_gltf(mesh: &Mesh) -> Result<Vec<u8>, Error> {
    let (mut json, data) = build(mesh)?;
    json["buffers"][0]["uri"] = format!(
        "data:application/octet-stream;base64,{}",
        base64::encode(&data)
    )
    .into();
    Ok(json.to_string().into_bytes())
}
