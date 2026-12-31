//! A person's own icons as they are stored: filled paths in a JSON file. A slot names one as
//! `own:<16 hex digits>`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use whirl_core::icon_name::{self, IconName};

use crate::svg::Segment;

pub const MAX_STORED: u64 = 64 << 10;
const MAX_PATHS: usize = 400;

/// One filled path.
pub struct Part {
    pub segments: Vec<Segment>,
    pub even_odd: bool,
    pub color: u32,
    pub alpha: f32,
}

/// A stored icon, on a 24 x 24 grid.
pub struct Icon {
    /// It has more than one colour and keeps them; else it takes the slot's colour.
    pub own: bool,
    pub parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    v: u32,
    own: bool,
    paths: Vec<StoredPath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPath {
    d: String,
    rule: String,
    color: String,
    alpha: f32,
}

/// Absolute M, L, C and Z with finite numbers near the grid, and nothing else.
fn segments(d: &str) -> Option<Vec<Segment>> {
    let mut spaced = String::with_capacity(d.len() * 2);
    for c in d.chars() {
        if matches!(c, 'M' | 'L' | 'C' | 'Z') {
            spaced.extend([' ', c, ' ']);
        } else {
            spaced.push(c);
        }
    }
    let mut words = spaced.split_ascii_whitespace();
    let mut out = Vec::new();
    while let Some(command) = words.next() {
        let mut number = || {
            let value: f32 = words.next()?.parse().ok()?;
            (-24.0..=48.0).contains(&value).then_some(value)
        };
        out.push(match command {
            "M" => Segment::Move(number()?, number()?),
            "L" => Segment::Line(number()?, number()?),
            "C" => Segment::Cubic([
                number()?,
                number()?,
                number()?,
                number()?,
                number()?,
                number()?,
            ]),
            "Z" => Segment::Close,
            _ => return None,
        });
    }
    matches!(out.first(), Some(Segment::Move(..))).then_some(out)
}

/// The stored text, checked again: the file could have been changed by anything.
pub fn parse(json: &[u8]) -> Option<Icon> {
    if json.len() as u64 > MAX_STORED {
        return None;
    }
    let stored: Stored = serde_json::from_slice(json).ok()?;
    if stored.v != 1 || !(1..=MAX_PATHS).contains(&stored.paths.len()) {
        return None;
    }
    let parts = stored
        .paths
        .iter()
        .map(|path| {
            let hex = path.color.strip_prefix('#')?;
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some(Part {
                segments: segments(&path.d)?,
                even_odd: match path.rule.as_str() {
                    "evenodd" => true,
                    "nonzero" => false,
                    _ => return None,
                },
                color: u32::from_str_radix(hex, 16).ok()?,
                alpha: (0.0..=1.0).contains(&path.alpha).then_some(path.alpha)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Icon {
        own: stored.own,
        parts,
    })
}

/// The file of `name`, only for `own:` and exactly 16 hex digits.
pub fn file(dir: &Path, name: &str) -> Option<PathBuf> {
    match icon_name::parse(name) {
        Some(IconName::Own(id)) => Some(dir.join(format!("{id}.json"))),
        _ => None,
    }
}

/// The icon `name` in `dir`. A missing or damaged one gives a log line with no name in it.
pub fn load(dir: &Path, name: &str) -> Option<Icon> {
    let icon = file(dir, name).and_then(|path| {
        let mut json = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(MAX_STORED + 1)
            .read_to_end(&mut json)
            .ok()?;
        parse(&json)
    });
    if icon.is_none() {
        tracing::warn!("an own icon is missing or damaged");
    }
    icon
}
