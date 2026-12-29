//! 3MF: a ZIP of XML. Parts are read from inside the package only.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::mesh::{Builder, Corner, Mesh, Rgba, Up, WHITE, damaged, too_big};
use crate::Error;
use crate::docs::pack::{self, Pack};
use crate::docs::xml::Elem;

const UNITS: &[(&str, f64)] = &[
    ("micron", 1e-6),
    ("millimeter", 0.001),
    ("centimeter", 0.01),
    ("inch", 0.0254),
    ("foot", 0.3048),
    ("meter", 1.0),
];

/// Rows of x, y and z axes, then the shift, as 3MF writes it.
type Matrix = [f64; 12];

const IDENTITY: Matrix = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.];

fn matrix(text: Option<&str>) -> Result<Matrix, Error> {
    let Some(text) = text else {
        return Ok(IDENTITY);
    };
    let n: Vec<f64> = text
        .split_ascii_whitespace()
        .take(13)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| damaged())?;
    n.try_into().map_err(|_| damaged())
}

fn apply(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|c| p[0] * m[c] + p[1] * m[3 + c] + p[2] * m[6 + c] + m[9 + c])
}

/// First `inner`, then `outer`.
fn then(inner: &Matrix, outer: &Matrix) -> Matrix {
    let mut out = IDENTITY;
    for row in 0..4 {
        let p: [f64; 3] = std::array::from_fn(|c| inner[row * 3 + c]);
        // The first three rows are directions: the shift of `outer` is only for the fourth.
        let mut turn = *outer;
        if row < 3 {
            turn[9..].fill(0.0);
        }
        let q = apply(&turn, p);
        out[row * 3..row * 3 + 3].copy_from_slice(&q);
    }
    out
}

fn color(text: &str) -> Option<Rgba> {
    let hex = text.strip_prefix('#')?;
    if !hex.is_ascii() || (hex.len() != 6 && hex.len() != 8) {
        return None;
    }
    let mut c = WHITE;
    for (i, slot) in c.iter_mut().enumerate().take(hex.len() / 2) {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(c)
}

struct Model {
    parts: HashMap<String, Elem>,
}

impl Model {
    fn resources<'a>(&'a self, part: &str) -> impl Iterator<Item = &'a Elem> {
        self.parts
            .get(part)
            .and_then(|m| m.child("resources"))
            .into_iter()
            .flat_map(Elem::elems)
    }

    /// The colours of each colour group or base material list of a part.
    fn palettes(&self, part: &str) -> HashMap<&str, Vec<Rgba>> {
        self.resources(part)
            .filter_map(|r| {
                let attr = match r.local() {
                    "colorgroup" => "color",
                    "basematerials" => "displaycolor",
                    _ => return None,
                };
                let colors = r
                    .elems()
                    .map(|c| c.attr(attr).and_then(color).unwrap_or(WHITE))
                    .collect();
                Some((r.attr("id")?, colors))
            })
            .collect()
    }
}

struct Walk<'a> {
    model: &'a Model,
    mesh: Builder,
    visits: usize,
}

impl Walk<'_> {
    fn object(&mut self, part: &str, id: &str, m: &Matrix, depth: u32) -> Result<(), Error> {
        self.visits += 1;
        if depth > 16 || self.visits > 10_000 {
            return Err(too_big());
        }
        let model = self.model;
        let object = model
            .resources(part)
            .find(|r| r.local() == "object" && r.attr("id") == Some(id))
            .ok_or_else(damaged)?;
        for c in object.child("components").into_iter().flat_map(Elem::elems) {
            let id = c.attr("objectid").ok_or_else(damaged)?;
            // Only `p:path` has this local name, and it names a part of this package.
            let part = c.attr("path").unwrap_or(part).trim_start_matches('/');
            let next = then(&matrix(c.attr("transform"))?, m);
            self.object(part, id, &next, depth + 1)?;
        }
        let Some(mesh) = object.child("mesh") else {
            return Ok(());
        };
        let mut points = Vec::new();
        for v in mesh.child("vertices").into_iter().flat_map(Elem::elems) {
            let n = |name| {
                v.attr(name)
                    .and_then(|t| t.parse::<f64>().ok())
                    .ok_or_else(damaged)
            };
            points.push(apply(m, [n("x")?, n("y")?, n("z")?]));
        }
        let palettes = model.palettes(part);
        for t in mesh.child("triangles").into_iter().flat_map(Elem::elems) {
            let n = |name| t.attr(name).and_then(|x| x.parse::<usize>().ok());
            let palette = t
                .attr("pid")
                .or_else(|| object.attr("pid"))
                .and_then(|p| palettes.get(p));
            let first = n("p1").or_else(|| object.attr("pindex").and_then(|x| x.parse().ok()));
            let mut corners = [Corner::at([0.; 3]); 3];
            for (i, (slot, (v, p))) in corners
                .iter_mut()
                .zip([("v1", "p1"), ("v2", "p2"), ("v3", "p3")])
                .enumerate()
            {
                let at = n(v).ok_or_else(damaged)?;
                slot.pos = *points.get(at).ok_or_else(damaged)?;
                let which = if i == 0 { first } else { n(p).or(first) };
                slot.color = palette.zip(which).and_then(|(c, w)| c.get(w).copied());
            }
            self.mesh.triangle(corners)?;
        }
        Ok(())
    }
}

// ponytail: the XML reader stops at two million nodes, about 500,000 triangles with their
// corners; a streaming reader if larger 3MF files turn up.
pub(super) fn read(bytes: Vec<u8>) -> Result<Mesh, Error> {
    let mut pack = Pack::open(bytes).map_err(Error)?;
    let mut names = pack.names();
    names.retain(|n| n.to_ascii_lowercase().ends_with(".model"));
    if names.len() > 64 {
        return Err(too_big());
    }
    let mut model = Model {
        parts: HashMap::new(),
    };
    for name in names {
        model.parts.insert(
            name.trim_start_matches('/').to_string(),
            pack.xml(&name).map_err(Error)?,
        );
    }
    // The root part is the one that has something to build.
    let (root, top) = model
        .parts
        .iter()
        .filter(|(_, m)| m.child("build").is_some_and(|b| b.elems().next().is_some()))
        .min_by_key(|(name, _)| (!name.eq_ignore_ascii_case("3D/3dmodel.model"), name.len()))
        .ok_or_else(damaged)?;
    let unit = top.attr("unit").unwrap_or("millimeter");
    let unit = UNITS.iter().find(|u| u.0 == unit).map(|u| u.1);
    let mut walk = Walk {
        model: &model,
        mesh: Builder::default(),
        visits: 0,
    };
    for item in top.child("build").into_iter().flat_map(Elem::elems) {
        let id = item.attr("objectid").ok_or_else(damaged)?;
        let part = item.attr("path").unwrap_or(root).trim_start_matches('/');
        walk.object(part, id, &matrix(item.attr("transform"))?, 0)?;
    }
    let mut mesh = walk.mesh.finish()?;
    mesh.unit = unit;
    mesh.up = Some(Up::Z);
    Ok(mesh)
}

pub(super) fn write(mesh: &Mesh) -> Result<Vec<u8>, Error> {
    if mesh.triangles.len() + mesh.positions.len() > 900_000 {
        return Err(Error::new("The model is too large for 3MF"));
    }
    let unit = mesh
        .unit
        .and_then(|u| UNITS.iter().find(|(_, m)| (m - u).abs() < 1e-9))
        .map_or("millimeter", |u| u.0);
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"{unit}\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\"><resources>"
    );
    let mut palette: Vec<Rgba> = Vec::new();
    let mut slots: HashMap<Rgba, usize> = HashMap::new();
    for &c in &mesh.colors {
        slots.entry(c).or_insert_with(|| {
            palette.push(c);
            palette.len() - 1
        });
    }
    let coloured = !palette.is_empty();
    if coloured {
        xml.push_str("<m:colorgroup id=\"2\">");
        for [r, g, b, a] in &palette {
            let _ = write!(xml, "<m:color color=\"#{r:02X}{g:02X}{b:02X}{a:02X}\"/>");
        }
        xml.push_str("</m:colorgroup>");
    }
    let pid = if coloured {
        " pid=\"2\" pindex=\"0\""
    } else {
        ""
    };
    let _ = write!(xml, "<object id=\"1\" type=\"model\"{pid}><mesh><vertices>");
    for &p in &mesh.positions {
        let [x, y, z] = match mesh.up {
            Some(Up::Y) => [p[0], -p[2], p[1]],
            _ => p,
        };
        let _ = write!(xml, "<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>");
    }
    xml.push_str("</vertices><triangles>");
    for t in &mesh.triangles {
        let _ = write!(
            xml,
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"",
            t[0], t[1], t[2]
        );
        if coloured {
            let [a, b, c] = t.map(|i| slots[&mesh.colors[i as usize]]);
            let _ = write!(xml, " pid=\"2\" p1=\"{a}\" p2=\"{b}\" p3=\"{c}\"");
        }
        xml.push_str("/>");
    }
    xml.push_str(
        "</triangles></mesh></object></resources><build><item objectid=\"1\"/></build></model>",
    );
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
    pack::pack(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("3D/3dmodel.model", xml.as_bytes()),
    ])
    .map_err(Error)
}
