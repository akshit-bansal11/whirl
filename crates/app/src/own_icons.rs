//! A person's own icons: the converter turns what they give into filled paths, which are kept in
//! the icons folder. A slot names one as `own:<16 hex digits>`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serde::Deserialize;
use whirl_core::config::{Body, Config};
use whirl_core::icon_name::{self, IconName};
use whirl_core::store;

use crate::converter::{self, Processes};
use crate::svg::Segment;

const PREFIX: &str = "own:";
pub const MAX_IN: usize = 1 << 20;
const MAX_STORED: u64 = 64 << 10;
const MAX_PATHS: usize = 400;
/// The whole import, the reading of the PC's fonts included.
const LIMIT: Duration = Duration::from_secs(20);
/// The drawing itself, once the fonts are read.
const DRAW_LIMIT: Duration = Duration::from_secs(5);
pub const TOO_LARGE: &str = "This SVG is too large or complicated for an icon";
pub const FAILED: &str = "The icon could not be added";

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
fn parse(json: &[u8]) -> Option<Icon> {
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
        tracing::warn!(target: "whirl_lib::own_icons", "an own icon is missing or damaged");
    }
    icon
}

/// FNV-1a: the same name for the same content, in every version.
pub(crate) fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The helper's own sentence, if it gave one, cut to what a note can show.
fn sentence(errors: &[u8]) -> String {
    let said = serde_json::from_slice::<serde_json::Value>(errors.trim_ascii()).ok();
    said.as_ref()
        .and_then(|v| v["message"].as_str())
        .map_or_else(|| FAILED.to_string(), |s| s.chars().take(200).collect())
}

/// Writes `json` as `path`: all of it or nothing. The name stands for the content, so a file that
/// is there with other content is not replaced.
fn store_file(path: &Path, json: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    match fs::read(path) {
        Ok(there) if there == json => return Ok(()),
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{next}.tmp", std::process::id()));
    let written = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(json)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Has the converter at `helper` make an icon of `bytes`, and keeps it in `dir`.
pub fn import(
    system: &impl Processes,
    helper: &Path,
    dir: &Path,
    bytes: &[u8],
) -> Result<String, String> {
    if bytes.len() > MAX_IN {
        return Err(TOO_LARGE.to_string());
    }
    let failed = || FAILED.to_string();
    // No answer in time is what a drawing without end looks like.
    let memory = converter::memory_limit(system.physical_memory());
    let input = bytes.to_vec();
    let (out, errors) = converter::feed(system, helper, "icon", input, LIMIT, DRAW_LIMIT, memory)
        .ok_or_else(|| TOO_LARGE.to_string())?;
    let json = out.trim_ascii();
    if parse(json).is_none() {
        return Err(sentence(&errors));
    }
    let name = format!("{PREFIX}{:016x}", hash(json));
    let path = file(dir, &name).ok_or_else(failed)?;
    fs::create_dir_all(dir)
        .and_then(|()| store_file(&path, json))
        .map_err(|_| failed())?;
    Ok(name)
}

/// The names of the icons stored in `dir`.
pub fn list(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.ok()?.file_name();
            let name = format!("{PREFIX}{}", file_name.to_str()?.strip_suffix(".json")?);
            file(dir, &name).map(|_| name)
        })
        .collect();
    names.sort();
    names
}

/// Whether a slot of `config` shows the icon `name`.
pub fn used(config: &Config, name: &str) -> bool {
    config
        .sets
        .iter()
        .chain([&config.text])
        .chain(config.apps.iter().map(|app| &app.set))
        .flat_map(|set| &set.slots)
        .any(|slot| {
            slot.icon == name
                || matches!(&slot.body, Body::Ring(children) if children.iter().flat_map(|c| [c].into_iter().chain(&c.items)).any(|c| c.icon == name))
        })
}

/// Refuses unless the saved settings in `data` can be read and neither they nor `editing`, the
/// settings being changed, show `name`. Writes nothing.
fn unused(data: &Path, editing: &Config, name: &str) -> Result<(), String> {
    let saved =
        store::read_existing(data).ok_or("The settings cannot be read, so the icon is kept")?;
    if used(&saved, name) || used(editing, name) {
        return Err("A slot still uses this icon".to_string());
    }
    Ok(())
}

/// Bins the icon `name` of `dir` with `recycle`, which counts what stayed, unless a slot of the
/// saved settings in `data` or of `editing` shows it.
pub fn remove(
    data: &Path,
    dir: &Path,
    editing: &Config,
    name: &str,
    recycle: impl FnOnce(&[PathBuf]) -> Result<usize, String>,
) -> Result<(), String> {
    let path = file(dir, name).ok_or("No such icon")?;
    unused(data, editing, name)?;
    match recycle(std::slice::from_ref(&path))? {
        0 if !path.exists() => Ok(()),
        _ => Err("The icon could not be removed".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_icons::DRAWINGS;
    use crate::svg;
    use crate::testing::Temp;

    #[test]
    fn a_name_with_dots_opens_nothing() {
        let dir = Temp::new("own-dots");
        for name in [
            "own:../config",
            r"own:..\..\..\..\a.json",
            "own:0123456789abcde/",
            "own:0123456789ABCDEF",
            "0123456789abcdef",
            "own:",
        ] {
            assert!(file(dir.path(), name).is_none(), "{name}");
            assert!(load(dir.path(), name).is_none(), "{name}");
            let editing = whirl_core::defaults::defaults();
            let removed = remove(dir.path(), dir.path(), &editing, name, |_| Ok(0));
            assert!(removed.is_err(), "{name}");
        }
    }

    #[test]
    fn damaged_json_is_no_icon() {
        let one = |d: &str, rule: &str, color: &str, alpha: &str| {
            format!(
                r##"{{"v":1,"own":false,"paths":[{{"d":"{d}","rule":"{rule}","color":"{color}","alpha":{alpha}}}]}}"##
            )
        };
        let good = one("M1 1L9 1L9 9Z", "nonzero", "#000000", "1");
        assert!(parse(good.as_bytes()).is_some());
        let many = format!("M0 0{}", "L1 1".repeat(20_000));
        let damaged = [
            String::new(),
            "{".to_owned(),
            good.replace("\"v\":1", "\"v\":2"),
            good.replace("\"own\"", "\"more\":1,\"own\""),
            r#"{"v":1,"own":false,"paths":[]}"#.to_owned(),
            one("L1 1", "nonzero", "#000000", "1"),
            one("M1", "nonzero", "#000000", "1"),
            one("M1 1Q2 2 3 3", "nonzero", "#000000", "1"),
            one("M1 1L1e999 2", "nonzero", "#000000", "1"),
            one("M1 1LNaN 2", "nonzero", "#000000", "1"),
            one("M1 1L49 2", "nonzero", "#000000", "1"),
            one("M1 1", "odd", "#000000", "1"),
            one("M1 1", "nonzero", "#+00000", "1"),
            one("M1 1", "nonzero", "#000000", "2"),
            one(&many, "nonzero", "#000000", "1"),
        ];
        for json in damaged {
            assert!(parse(json.as_bytes()).is_none(), "{json:.120}");
        }
        let dir = Temp::new("own-damaged");
        dir.file("0123456789abcdef.json", b"{broken");
        assert!(load(dir.path(), "own:0123456789abcdef").is_none());
    }

    #[test]
    fn a_slot_in_any_wheel_counts_as_use() {
        let mut config = whirl_core::defaults::defaults();
        assert!(!used(&config, "own:0123456789abcdef"));
        let slot = config.text.slots.first_mut().expect("slot");
        slot.icon = "own:0123456789abcdef".to_owned();
        assert!(used(&config, "own:0123456789abcdef"));
    }

    #[test]
    fn every_library_icon_is_read_and_stays_on_the_grid() {
        assert_eq!(DRAWINGS.len(), 329);
        let names = whirl_core::library_names::LIBRARY;
        for ((strokes, fills), name) in DRAWINGS
            .iter()
            .zip(names)
            .flat_map(|(weights, (name, _))| weights.iter().map(move |drawing| (drawing, name)))
        {
            let mut segments = 0;
            for d in std::iter::once(strokes).chain(*fills) {
                for segment in svg::parse(d) {
                    let points: Vec<f32> = match segment {
                        Segment::Move(x, y) | Segment::Line(x, y) => vec![x, y],
                        Segment::Cubic(c) => vec![c[4], c[5]],
                        Segment::Arc { to, .. } => vec![to.0, to.1],
                        Segment::Close => vec![],
                    };
                    assert!(
                        points.iter().all(|v| (0.0..=24.0).contains(v)),
                        "{name}: {points:?}"
                    );
                    segments += 1;
                }
            }
            // Every command letter of the data became a segment, so none ended it early.
            let letters: usize = std::iter::once(strokes)
                .chain(*fills)
                .map(|d| d.bytes().filter(u8::is_ascii_alphabetic).count())
                .sum();
            assert!(
                segments >= letters && segments > 1,
                "{name}: {segments} of {letters}"
            );
        }
    }

    #[test]
    fn a_file_with_other_content_is_not_replaced() {
        let dir = Temp::new("own-other");
        let path = dir.path().join("0123456789abcdef.json");
        store_file(&path, b"one").expect("new");
        store_file(&path, b"one").expect("the same again");
        assert!(store_file(&path, b"two").is_err());
        assert_eq!(std::fs::read(&path).expect("read"), b"one");
        assert_eq!(std::fs::read_dir(dir.path()).expect("folder").count(), 1);
    }

    #[test]
    fn a_message_of_the_helper_is_cut() {
        let long = format!(r#"{{"message":"{}"}}"#, "é".repeat(500));
        assert_eq!(sentence(long.as_bytes()).chars().count(), 200);
        assert_eq!(sentence(b"panic"), FAILED);
    }

    #[test]
    fn an_icon_is_kept_unless_the_settings_can_be_read_and_do_not_use_it() {
        let dir = Temp::new("own-kept");
        let name = "own:0123456789abcdef";
        let plain = whirl_core::defaults::defaults();
        let mut editing = plain.clone();
        let slot = editing.text.slots.first_mut().expect("slot");
        slot.icon = name.to_owned();
        // No file: refused, and none is written.
        assert!(unused(dir.path(), &plain, name).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).expect("folder").count(), 0);
        dir.file("config.json", b"{broken");
        assert!(unused(dir.path(), &plain, name).is_err());
        store::save(dir.path(), &plain).expect("save");
        assert!(unused(dir.path(), &plain, name).is_ok());
        assert!(unused(dir.path(), &editing, name).is_err());
    }
}
