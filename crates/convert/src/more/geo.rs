//! Maps: GeoJSON, KML, KMZ and GPX over one feature model, and CSV out of it. All positions are
//! WGS 84, longitude before latitude, and checked. Links inside a file are never followed.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::docs::pack::{self, Pack};
use crate::docs::xml::{self, Elem};
use crate::docs::{csv, text};
use crate::{Ctx, Error, Job, Kind, Offer};

pub(super) const KINDS: &[&str] = &["geojson", "kml", "kmz", "gpx"];

const MAX_INPUT: u64 = 64 << 20;
const MAX_POINTS: usize = 2_000_000;
const MAX_FEATURES: usize = 200_000;
/// Cells of the CSV: features times the different property names.
const MAX_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    lon: f64,
    lat: f64,
    ele: Option<f64>,
}

#[derive(Debug, PartialEq)]
enum Geometry {
    Point(Point),
    Line(Vec<Point>),
    /// The outer ring first, then the holes.
    Polygon(Vec<Vec<Point>>),
    /// Several geometries of one feature; never inside each other.
    Many(Vec<Geometry>),
}

#[derive(Debug)]
struct Feature {
    geometry: Geometry,
    properties: Vec<(String, String)>,
}

#[derive(Default)]
struct Collection {
    features: Vec<Feature>,
    points: usize,
}

fn damaged() -> Error {
    Error::new("The map file is damaged")
}

fn too_big() -> Error {
    Error::new("The map file holds too much")
}

impl Collection {
    fn point(&mut self, lon: f64, lat: f64, ele: Option<f64>) -> Result<Point, Error> {
        self.points += 1;
        if self.points > MAX_POINTS {
            return Err(too_big());
        }
        // A NaN is in no range, so this refuses it too.
        let good = (-180.0..=180.0).contains(&lon)
            && (-90.0..=90.0).contains(&lat)
            && ele.is_none_or(f64::is_finite);
        if !good {
            return Err(Error::new(
                "A position is outside the world. Longitude and latitude in WGS 84 are needed",
            ));
        }
        Ok(Point { lon, lat, ele })
    }

    fn add(
        &mut self,
        mut geometries: Vec<Geometry>,
        properties: Vec<(String, String)>,
    ) -> Result<(), Error> {
        if self.features.len() >= MAX_FEATURES {
            return Err(too_big());
        }
        let geometry = match geometries.len() {
            0 => return Ok(()),
            1 => geometries.remove(0),
            _ => Geometry::Many(geometries),
        };
        self.features.push(Feature {
            geometry,
            properties,
        });
        Ok(())
    }
}

pub(super) fn offers(inputs: &[Kind]) -> Vec<Offer> {
    [
        ("geojson", "GeoJSON", "lib:map"),
        ("kml", "KML", "lib:location"),
        ("gpx", "GPX", "lib:route"),
        ("kmz", "KMZ", "lib:map-location"),
        ("csv", "CSV", "lib:table"),
    ]
    .into_iter()
    .filter(|(id, _, _)| !inputs.iter().all(|k| k.ext() == *id))
    .map(|(id, label, icon)| Offer::format(id, label, icon))
    .collect()
}

pub(super) fn convert(
    job: &Job,
    ctx: &Ctx,
    source: &Path,
    kind: &str,
) -> Result<Vec<PathBuf>, Error> {
    let bytes = super::read(ctx, source, MAX_INPUT)?;
    let all = load(bytes, kind)?;
    if all.features.is_empty() {
        return Err(Error::new("There are no places, lines or areas inside"));
    }
    ctx.progress(0.5);
    let out = match job.to {
        "geojson" => write_geojson(&all)?,
        "kml" => write_kml(&all).into_bytes(),
        "kmz" => pack::pack(&[("doc.kml", write_kml(&all).as_bytes())]).map_err(Error)?,
        "gpx" => write_gpx(&all).into_bytes(),
        "csv" => write_csv(&all)?,
        _ => return Err(Error::new("These files cannot be converted like that")),
    };
    // Done only if it opens again.
    if job.to != "csv" {
        load(out.clone(), job.to)?;
    }
    Ok(vec![super::save(ctx, source, job.to, &out)?])
}

fn load(bytes: Vec<u8>, kind: &str) -> Result<Collection, Error> {
    let mut all = Collection::default();
    match kind {
        "geojson" => read_geojson(&bytes, &mut all)?,
        "gpx" => read_gpx(&root(&bytes)?, &mut all)?,
        "kml" => read_kml(&root(&bytes)?, &mut all)?,
        _ => {
            let mut pack = Pack::open(bytes).map_err(Error)?;
            let name = pack
                .names()
                .into_iter()
                .filter(|n| n.to_ascii_lowercase().ends_with(".kml"))
                .min_by_key(|n| (n != "doc.kml", n.len()))
                .ok_or_else(damaged)?;
            let bytes = pack.read(&name).map_err(Error)?;
            read_kml(&root(&bytes)?, &mut all)?;
        }
    }
    Ok(all)
}

fn root(bytes: &[u8]) -> Result<Elem, Error> {
    xml::parse(&text::decode(bytes)).map_err(Error)
}

fn read_geojson(bytes: &[u8], all: &mut Collection) -> Result<(), Error> {
    // serde_json refuses deep nesting and numbers that are not finite.
    let value: Value = serde_json::from_str(&text::decode(bytes)).map_err(|_| damaged())?;
    if let Some(name) = value["crs"]["properties"]["name"].as_str()
        && !name.ends_with("CRS84")
        && !name.ends_with("4326")
    {
        return Err(Error::new("Only WGS 84 coordinates are read"));
    }
    let features = match value["type"].as_str() {
        Some("FeatureCollection") => value["features"]
            .as_array()
            .ok_or_else(damaged)?
            .iter()
            .collect(),
        Some(_) => vec![&value],
        None => return Err(damaged()),
    };
    for feature in features {
        let shape = if feature["type"] == "Feature" {
            &feature["geometry"]
        } else {
            feature
        };
        let mut geometries = Vec::new();
        geometry(shape, all, 0, &mut geometries)?;
        let properties = feature["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| {
                let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
                (k.clone(), text)
            })
            .collect();
        all.add(geometries, properties)?;
    }
    Ok(())
}

fn position(value: &Value, all: &mut Collection) -> Result<Point, Error> {
    let n = |i: usize| value.get(i).and_then(Value::as_f64);
    let (lon, lat) = n(0).zip(n(1)).ok_or_else(damaged)?;
    all.point(lon, lat, n(2))
}

fn array(value: &Value) -> Result<&Vec<Value>, Error> {
    value.as_array().ok_or_else(damaged)
}

fn positions(value: &Value, all: &mut Collection) -> Result<Vec<Point>, Error> {
    array(value)?.iter().map(|p| position(p, all)).collect()
}

fn rings(value: &Value, all: &mut Collection) -> Result<Vec<Vec<Point>>, Error> {
    array(value)?.iter().map(|r| positions(r, all)).collect()
}

fn geometry(
    value: &Value,
    all: &mut Collection,
    depth: u8,
    into: &mut Vec<Geometry>,
) -> Result<(), Error> {
    if depth > 8 || into.len() > MAX_FEATURES {
        return Err(too_big());
    }
    let c = &value["coordinates"];
    match value["type"].as_str() {
        None if value.is_null() => {}
        Some("Point") => into.push(Geometry::Point(position(c, all)?)),
        Some("MultiPoint") => {
            for p in positions(c, all)? {
                into.push(Geometry::Point(p));
            }
        }
        Some("LineString") => into.push(Geometry::Line(positions(c, all)?)),
        Some("MultiLineString") => {
            for line in rings(c, all)? {
                into.push(Geometry::Line(line));
            }
        }
        Some("Polygon") => into.push(Geometry::Polygon(rings(c, all)?)),
        Some("MultiPolygon") => {
            for polygon in array(c)? {
                into.push(Geometry::Polygon(rings(polygon, all)?));
            }
        }
        Some("GeometryCollection") => {
            for g in array(&value["geometries"])? {
                geometry(g, all, depth + 1, into)?;
            }
        }
        _ => return Err(damaged()),
    }
    Ok(())
}

fn number(text: &str) -> Result<f64, Error> {
    text.trim().parse().map_err(|_| damaged())
}

/// "lon,lat[,height]" groups apart by white space.
fn coordinates(e: &Elem, all: &mut Collection) -> Result<Vec<Point>, Error> {
    let text = e.child("coordinates").map(Elem::text).unwrap_or_default();
    text.split_ascii_whitespace()
        .map(|group| {
            let mut parts = group.split(',');
            let lon = number(parts.next().unwrap_or(""))?;
            let lat = number(parts.next().unwrap_or(""))?;
            let ele = parts.next().map(number).transpose()?;
            all.point(lon, lat, ele)
        })
        .collect()
}

fn kml_geometry(e: &Elem, all: &mut Collection, into: &mut Vec<Geometry>) -> Result<(), Error> {
    if into.len() > MAX_FEATURES {
        return Err(too_big());
    }
    match e.local() {
        "Point" => into.extend(coordinates(e, all)?.first().map(|&p| Geometry::Point(p))),
        "LineString" | "LinearRing" => into.push(Geometry::Line(coordinates(e, all)?)),
        "Polygon" => {
            let mut rings = Vec::new();
            for side in ["outerBoundaryIs", "innerBoundaryIs"] {
                for boundary in e.elems().filter(|c| c.local() == side) {
                    for ring in boundary.elems() {
                        rings.push(coordinates(ring, all)?);
                    }
                }
            }
            into.push(Geometry::Polygon(rings));
        }
        "Track" => {
            let mut line = Vec::new();
            for c in e.elems().filter(|c| c.local() == "coord") {
                let text = c.text();
                let mut parts = text.split_ascii_whitespace();
                let lon = number(parts.next().unwrap_or(""))?;
                let lat = number(parts.next().unwrap_or(""))?;
                let ele = parts.next().map(number).transpose()?;
                line.push(all.point(lon, lat, ele)?);
            }
            into.push(Geometry::Line(line));
        }
        // The XML reader bounds how deep this goes.
        "MultiGeometry" | "MultiTrack" => {
            for child in e.elems() {
                kml_geometry(child, all, into)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn read_kml(e: &Elem, all: &mut Collection) -> Result<(), Error> {
    if e.local() != "Placemark" {
        // A NetworkLink is only an address: nothing is fetched.
        for child in e.elems() {
            read_kml(child, all)?;
        }
        return Ok(());
    }
    let mut geometries = Vec::new();
    let mut properties = Vec::new();
    for child in e.elems() {
        match child.local() {
            key @ ("name" | "description") => {
                properties.push((key.to_string(), child.text().trim().to_string()));
            }
            "ExtendedData" => {
                for data in child.elems() {
                    let simple = data.elems().filter(|c| c.local() == "SimpleData");
                    for one in simple.chain((data.local() == "Data").then_some(data)) {
                        let Some(name) = one.attr("name") else {
                            continue;
                        };
                        let value = match one.local() {
                            "Data" => one.child("value").map(Elem::text).unwrap_or_default(),
                            _ => one.text(),
                        };
                        properties.push((name.to_string(), value));
                    }
                }
            }
            _ => kml_geometry(child, all, &mut geometries)?,
        }
    }
    all.add(geometries, properties)
}

fn gpx_point(e: &Elem, all: &mut Collection) -> Result<Point, Error> {
    let lat = number(e.attr("lat").ok_or_else(damaged)?)?;
    let lon = number(e.attr("lon").ok_or_else(damaged)?)?;
    let ele = e.child("ele").map(|c| number(&c.text())).transpose()?;
    all.point(lon, lat, ele)
}

fn gpx_properties(e: &Elem) -> Vec<(String, String)> {
    e.elems()
        .filter(|c| ["name", "desc", "cmt", "time", "type", "sym"].contains(&c.local()))
        .map(|c| {
            let key = match c.local() {
                "desc" => "description",
                other => other,
            };
            (key.to_string(), c.text().trim().to_string())
        })
        .collect()
}

fn read_gpx(root: &Elem, all: &mut Collection) -> Result<(), Error> {
    if root.local() != "gpx" {
        return Err(damaged());
    }
    for e in root.elems() {
        let mut geometries = Vec::new();
        match e.local() {
            "wpt" => geometries.push(Geometry::Point(gpx_point(e, all)?)),
            "rte" => {
                let line = e.elems().filter(|c| c.local() == "rtept");
                let line: Result<_, _> = line.map(|p| gpx_point(p, all)).collect();
                geometries.push(Geometry::Line(line?));
            }
            "trk" => {
                for segment in e.elems().filter(|c| c.local() == "trkseg") {
                    let line = segment.elems().filter(|c| c.local() == "trkpt");
                    let line: Result<_, _> = line.map(|p| gpx_point(p, all)).collect();
                    geometries.push(Geometry::Line(line?));
                }
            }
            _ => continue,
        }
        all.add(geometries, gpx_properties(e))?;
    }
    Ok(())
}

fn coords(p: &Point) -> Value {
    match p.ele {
        Some(e) => json!([p.lon, p.lat, e]),
        None => json!([p.lon, p.lat]),
    }
}

fn shape(g: &Geometry) -> Value {
    let line = |l: &[Point]| l.iter().map(coords).collect::<Vec<_>>();
    match g {
        Geometry::Point(p) => json!({"type": "Point", "coordinates": coords(p)}),
        Geometry::Line(l) => json!({"type": "LineString", "coordinates": line(l)}),
        Geometry::Polygon(r) => {
            json!({"type": "Polygon", "coordinates": r.iter().map(|l| line(l)).collect::<Vec<_>>()})
        }
        Geometry::Many(all) => {
            let shapes: Vec<Value> = all.iter().map(shape).collect();
            // One kind only becomes its Multi form.
            let kind = shapes[0]["type"].as_str().unwrap_or_default();
            if shapes.iter().all(|s| s["type"] == kind) {
                let coordinates: Vec<&Value> = shapes.iter().map(|s| &s["coordinates"]).collect();
                json!({"type": format!("Multi{kind}"), "coordinates": coordinates})
            } else {
                json!({"type": "GeometryCollection", "geometries": shapes})
            }
        }
    }
}

fn write_geojson(all: &Collection) -> Result<Vec<u8>, Error> {
    let features: Vec<Value> = all
        .features
        .iter()
        .map(|f| {
            let properties: Map<String, Value> = f
                .properties
                .iter()
                .map(|(k, v)| (k.clone(), v.clone().into()))
                .collect();
            json!({"type": "Feature", "properties": properties, "geometry": shape(&f.geometry)})
        })
        .collect();
    let out = json!({"type": "FeatureCollection", "features": features});
    serde_json::to_vec(&out).map_err(|_| Error::new("The map could not be written"))
}

fn property<'a>(f: &'a Feature, key: &str) -> Option<&'a str> {
    f.properties
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn kml_coordinates(line: &[Point], out: &mut String) {
    out.push_str("<coordinates>");
    for (i, p) in line.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{},{}", p.lon, p.lat);
        if let Some(e) = p.ele {
            let _ = write!(out, ",{e}");
        }
    }
    out.push_str("</coordinates>");
}

fn kml_shape(g: &Geometry, out: &mut String) {
    match g {
        Geometry::Point(p) => {
            out.push_str("<Point>");
            kml_coordinates(std::slice::from_ref(p), out);
            out.push_str("</Point>");
        }
        Geometry::Line(l) => {
            out.push_str("<LineString>");
            kml_coordinates(l, out);
            out.push_str("</LineString>");
        }
        Geometry::Polygon(rings) => {
            out.push_str("<Polygon>");
            for (i, ring) in rings.iter().enumerate() {
                let side = if i == 0 { "outer" } else { "inner" };
                let _ = write!(out, "<{side}BoundaryIs><LinearRing>");
                kml_coordinates(ring, out);
                let _ = write!(out, "</LinearRing></{side}BoundaryIs>");
            }
            out.push_str("</Polygon>");
        }
        Geometry::Many(all) => {
            out.push_str("<MultiGeometry>");
            all.iter().for_each(|g| kml_shape(g, out));
            out.push_str("</MultiGeometry>");
        }
    }
}

fn write_kml(all: &Collection) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document>",
    );
    for f in &all.features {
        out.push_str("<Placemark>");
        for key in ["name", "description"] {
            if let Some(v) = property(f, key) {
                let _ = write!(out, "<{key}>{}</{key}>", xml::escape(v));
            }
        }
        let mut rest = f
            .properties
            .iter()
            .filter(|(k, _)| k != "name" && k != "description")
            .peekable();
        if rest.peek().is_some() {
            out.push_str("<ExtendedData>");
            for (k, v) in rest {
                let _ = write!(
                    out,
                    "<Data name=\"{}\"><value>{}</value></Data>",
                    xml::escape(k),
                    xml::escape(v)
                );
            }
            out.push_str("</ExtendedData>");
        }
        kml_shape(&f.geometry, &mut out);
        out.push_str("</Placemark>");
    }
    out.push_str("</Document></kml>\n");
    out
}

/// The points and the lines of a geometry; the rings of an area count as lines.
fn flatten<'a>(g: &'a Geometry, points: &mut Vec<&'a Point>, lines: &mut Vec<&'a [Point]>) {
    match g {
        Geometry::Point(p) => points.push(p),
        Geometry::Line(l) => lines.push(l),
        Geometry::Polygon(rings) => lines.extend(rings.iter().map(Vec::as_slice)),
        Geometry::Many(all) => all.iter().for_each(|g| flatten(g, points, lines)),
    }
}

fn gpx_tag(out: &mut String, tag: &str, p: &Point, inside: &str) {
    let _ = write!(out, "<{tag} lat=\"{}\" lon=\"{}\">", p.lat, p.lon);
    if let Some(e) = p.ele {
        let _ = write!(out, "<ele>{e}</ele>");
    }
    let _ = write!(out, "{inside}</{tag}>");
}

/// GPX knows points and tracks. An area becomes the track of its edge.
fn write_gpx(all: &Collection) -> String {
    let (mut waypoints, mut tracks) = (String::new(), String::new());
    for f in &all.features {
        let mut named = String::new();
        for (key, tag) in [("name", "name"), ("description", "desc")] {
            if let Some(v) = property(f, key) {
                let _ = write!(named, "<{tag}>{}</{tag}>", xml::escape(v));
            }
        }
        let (mut points, mut lines) = (Vec::new(), Vec::new());
        flatten(&f.geometry, &mut points, &mut lines);
        for p in points {
            gpx_tag(&mut waypoints, "wpt", p, &named);
        }
        if !lines.is_empty() {
            let _ = write!(tracks, "<trk>{named}");
            for line in lines {
                tracks.push_str("<trkseg>");
                for p in line {
                    gpx_tag(&mut tracks, "trkpt", p, "");
                }
                tracks.push_str("</trkseg>");
            }
            tracks.push_str("</trk>");
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"Whirl\" xmlns=\"http://www.topografix.com/GPX/1/1\">{waypoints}{tracks}</gpx>\n"
    )
}

/// A geometry as Well-Known Text, for the CSV cell of a line or an area.
fn wkt(g: &Geometry) -> String {
    let at = |p: &Point| format!("{} {}", p.lon, p.lat);
    let line = |l: &[Point]| l.iter().map(at).collect::<Vec<_>>().join(", ");
    match g {
        Geometry::Point(p) => format!("POINT ({})", at(p)),
        Geometry::Line(l) => format!("LINESTRING ({})", line(l)),
        Geometry::Polygon(r) => {
            let rings: Vec<_> = r.iter().map(|l| format!("({})", line(l))).collect();
            format!("POLYGON ({})", rings.join(", "))
        }
        Geometry::Many(all) => {
            let parts: Vec<_> = all.iter().map(wkt).collect();
            format!("GEOMETRYCOLLECTION ({})", parts.join(", "))
        }
    }
}

fn write_csv(all: &Collection) -> Result<Vec<u8>, Error> {
    let mut keys: Vec<&str> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (k, _) in all.features.iter().flat_map(|f| &f.properties) {
        if seen.insert(k.as_str()) {
            keys.push(k);
        }
    }
    if (keys.len() + 4).saturating_mul(all.features.len()) > MAX_CELLS {
        return Err(too_big());
    }
    let shapes = all
        .features
        .iter()
        .any(|f| !matches!(f.geometry, Geometry::Point(_)));
    let mut head: Vec<String> = keys.iter().map(|k| super::inert(k)).collect();
    head.extend(["longitude", "latitude", "elevation"].map(String::from));
    if shapes {
        head.push("wkt".into());
    }
    let mut rows = vec![head];
    for f in &all.features {
        let mut values = std::collections::HashMap::new();
        for (k, v) in &f.properties {
            values.entry(k.as_str()).or_insert(v.as_str());
        }
        let mut row: Vec<String> = keys
            .iter()
            .map(|k| super::inert(values.get(k).copied().unwrap_or("")))
            .collect();
        match &f.geometry {
            Geometry::Point(p) => {
                row.extend([p.lon.to_string(), p.lat.to_string()]);
                row.push(p.ele.map_or_else(String::new, |e| e.to_string()));
                if shapes {
                    row.push(String::new());
                }
            }
            other => row.extend([String::new(), String::new(), String::new(), wkt(other)]),
        }
        rows.push(row);
    }
    text::encode(&csv::write(&rows, ','), "utf8bom").map_err(Error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    const SAMPLE: &str = r#"{"type":"FeatureCollection","features":[
        {"type":"Feature","properties":{"name":"A & <B>","n":3},"geometry":{"type":"Point","coordinates":[13.4,52.5,34]}},
        {"type":"Feature","properties":{"name":"road"},"geometry":{"type":"LineString","coordinates":[[1,2],[3,4]]}},
        {"type":"Feature","properties":{},"geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}}]}"#;

    fn points(all: &Collection) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for f in &all.features {
            let (mut p, mut l) = (Vec::new(), Vec::new());
            flatten(&f.geometry, &mut p, &mut l);
            out.extend(
                p.into_iter()
                    .chain(l.into_iter().flatten())
                    .map(|p| (p.lon, p.lat)),
            );
        }
        out.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
        out
    }

    #[test]
    fn every_map_format_keeps_the_places_both_ways() {
        let wanted = points(&load(SAMPLE.into(), "geojson").expect("sample"));
        for first in KINDS {
            let bytes = if *first == "geojson" {
                SAMPLE.as_bytes().to_vec()
            } else {
                let bench = Bench::new(&[("a.geojson", SAMPLE.as_bytes())]);
                let out = bench.run(first, None).expect(first);
                std::fs::read(&out[0]).expect("output")
            };
            let name = format!("b.{first}");
            for to in ["geojson", "kml", "kmz", "gpx", "csv"] {
                if to == *first {
                    continue;
                }
                let again = Bench::new(&[(&name, &bytes)]);
                let out = again.run(to, None).expect(to);
                let made = std::fs::read(&out[0]).expect("output");
                if to == "csv" {
                    let text = text::decode(&made);
                    assert!(
                        text.contains("A & <B>") && text.contains("13.4,52.5,34"),
                        "{text}"
                    );
                } else {
                    assert_eq!(
                        points(&load(made, to).expect(to)),
                        wanted,
                        "{first} to {to}"
                    );
                }
            }
        }
    }

    #[test]
    fn hostile_maps_are_refused() {
        let deep = format!(
            "{{\"type\":\"GeometryCollection\",\"geometries\":[{}",
            "{\"type\":\"GeometryCollection\",\"geometries\":[".repeat(200)
        );
        let bad: [(&str, &str); 6] = [
            (
                "a.geojson",
                r#"{"type":"Point","coordinates":[52.5,213.4]}"#,
            ),
            ("a.geojson", r#"{"type":"Point","coordinates":[1e999,0]}"#),
            ("a.geojson", &deep),
            (
                "a.kml",
                "<kml><Placemark><Point><coordinates>NaN,1</coordinates></Point></Placemark></kml>",
            ),
            (
                "a.gpx",
                "<!DOCTYPE g [<!ENTITY x SYSTEM \"file:///x\">]><gpx>&x;</gpx>",
            ),
            ("a.kmz", "PK\u{3}\u{4}junk"),
        ];
        for (name, text) in bad {
            let to = if name.ends_with("csv") { "kml" } else { "csv" };
            assert!(
                Bench::new(&[(name, text.as_bytes())])
                    .run(to, None)
                    .is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn no_property_reaches_a_table_as_a_formula() {
        let source = br#"{"type":"Feature","properties":{"=k":"@v"},"geometry":{"type":"Point","coordinates":[-13.4,52.5]}}"#;
        let all = load(source.to_vec(), "geojson").expect("map");
        let csv = String::from_utf8(write_csv(&all).expect("table")).expect("text");
        assert!(csv.contains("'=k") && csv.contains("'@v,-13.4"), "{csv}");
    }
}
