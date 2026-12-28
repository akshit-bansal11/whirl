//! `menu`, `settings` and `run`: what the command line does.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{Ctx, Error, FAMILIES, Family, Input, Job, Kind, LIMITS, Offer, Setting, Settings};

const SLOTS: usize = 8;

/// Read by whirl.exe itself, when it moves the results to their place.
const OUTPUT: &[Setting] = &[
    Setting {
        key: "output.folder",
        group: "Output",
        label: "Folder (empty: next to the original)",
        input: Input::Text {
            max: 200,
            default: "",
        },
    },
    Setting {
        key: "output.pattern",
        group: "Output",
        label: "File name ({name} is the original)",
        input: Input::Text {
            max: 100,
            default: "{name}",
        },
    },
];

#[derive(Serialize)]
struct Page {
    title: &'static str,
    items: Vec<Offer>,
}

/// Every offer for these inputs, with the family that made it. The first family wins an id.
fn offers(kinds: &[Kind], count: usize) -> Vec<(&'static Family, Offer)> {
    let mut all: Vec<(&Family, Offer)> = Vec::new();
    for family in FAMILIES {
        for offer in (family.offers)(kinds, count) {
            if !all.iter().any(|(_, o)| o.id == offer.id) {
                all.push((family, offer));
            }
        }
    }
    all
}

/// The JSON of the wheel: the pages Formats, More formats and Tools, each only if it has items.
pub fn menu(extensions: &[&str], count: usize) -> String {
    let kinds: Vec<Kind> = extensions.iter().map(|e| Kind::new(e)).collect();
    let (tools, formats): (Vec<Offer>, Vec<Offer>) = offers(&kinds, count)
        .into_iter()
        .map(|(_, mut offer)| {
            offer.options.truncate(SLOTS);
            offer
        })
        .partition(|o| o.tool);
    let mut formats = formats.into_iter();
    let pages = [
        ("Formats", formats.by_ref().take(SLOTS).collect()),
        ("More formats", formats.take(SLOTS).collect()),
        ("Tools", tools.into_iter().take(SLOTS).collect()),
    ];
    let pages: Vec<Page> = pages
        .into_iter()
        .map(|(title, items): (_, Vec<Offer>)| Page { title, items })
        .filter(|p| !p.items.is_empty())
        .collect();
    json!({ "pages": pages }).to_string()
}

fn all_settings() -> impl Iterator<Item = &'static Setting> {
    OUTPUT
        .iter()
        .chain(FAMILIES.iter().flat_map(|f| f.settings.iter()))
}

/// The JSON of the Settings tab: every option some code really reads.
pub fn settings_list() -> String {
    let list: Vec<Value> = all_settings()
        .map(|s| {
            let mut one = match s.input {
                Input::Choice { choices, default } => {
                    json!({"type": "choice", "choices": choices, "default": default})
                }
                Input::Number { min, max, default } => {
                    json!({"type": "number", "min": min, "max": max, "default": default})
                }
                Input::Toggle { default } => json!({"type": "toggle", "default": default}),
                Input::Text { max, default } => {
                    json!({"type": "text", "max": max, "default": default})
                }
            };
            one["key"] = s.key.into();
            one["group"] = s.group.into();
            one["label"] = s.label.into();
            one
        })
        .collect();
    Value::Array(list).to_string()
}

/// Runs the offer `to` on the files. Every line given to `emit` is one JSON event:
/// `progress` (source, fraction), then `file` (source, state `done` with its outputs, or
/// `failed` with an error). One input's failure does not stop the others.
pub fn run(
    to: &str,
    option: Option<&str>,
    files: &[PathBuf],
    out: &Path,
    values: &Map<String, Value>,
    emit: &dyn Fn(String),
) -> Result<(), Error> {
    let kinds: Vec<Kind> = files.iter().map(|f| Kind::of(f)).collect();
    let (family, offer) = offers(&kinds, files.len())
        .into_iter()
        .find(|(_, o)| o.id == to)
        .ok_or_else(|| Error::new("These files cannot be converted like that"))?;
    let join = match option {
        Some(id) => {
            offer
                .options
                .iter()
                .find(|c| c.id == id)
                .ok_or_else(|| Error::new("That option is not known"))?
                .join
        }
        None if offer.choose => return Err(Error::new("Choose one of the options")),
        None => offer.join,
    };
    let jobs: Vec<&[PathBuf]> = if join {
        vec![files]
    } else {
        files.chunks(1).collect()
    };
    let cancel = AtomicBool::new(false);
    let mut failed = None;
    for inputs in jobs {
        let source = inputs[0].to_string_lossy();
        let report = |fraction: f32| {
            emit(json!({"event": "progress", "source": source, "fraction": fraction}).to_string());
        };
        let ctx = Ctx {
            out,
            limits: LIMITS,
            cancel: &cancel,
            report: &report,
        };
        let job = Job {
            to,
            option,
            inputs,
            settings: Settings {
                values,
                list: family.settings,
            },
        };
        let result = (family.run)(&job, &ctx).and_then(|outputs| {
            // Only what is really there and inside the output folder is called done.
            let good = !outputs.is_empty()
                && outputs
                    .iter()
                    .all(|o| o.parent() == Some(out) && o.symlink_metadata().is_ok());
            good.then_some(outputs)
                .ok_or_else(|| Error::new("Nothing could be saved"))
        });
        match result {
            Ok(outputs) => {
                let outputs: Vec<_> = outputs.iter().map(|o| o.to_string_lossy()).collect();
                emit(
                    json!({"event": "file", "source": source, "state": "done", "outputs": outputs})
                        .to_string(),
                );
            }
            Err(error) => {
                emit(
                    json!({"event": "file", "source": source, "state": "failed", "error": error.0})
                        .to_string(),
                );
                failed = Some(error);
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_names_pages_and_options() {
        let menu: Value = serde_json::from_str(&menu(&["JSON"], 1)).expect("JSON");
        let tools = menu["pages"]
            .as_array()
            .expect("pages")
            .last()
            .expect("page");
        assert_eq!(tools["title"], "Tools");
        assert_eq!(tools["items"][0]["id"], "format");
    }

    /// Whirl draws only the icons it has.
    #[test]
    fn every_icon_offered_is_one_whirl_has() {
        let have = include_str!("../../../src-tauri/src/icons.rs");
        let kinds = "jpg png gif webp bmp tiff ico heic avif jxl svg pdf mp4 mkv mov webm avi mp3 \
                     m4a wav flac ogg srt ass vtt docx odt rtf eml md html txt epub fb2 mobi azw3 \
                     cbz pptx odp xlsx xls ods csv tsv json jsonl yaml toml xml zip 7z rar tar \
                     tar.gz tar.bz2 gz bz2 iso cab ttf otf woff woff2 stl obj geojson gpx vcf ics";
        for ext in kinds.split_whitespace() {
            for (_, offer) in offers(&[Kind::new(ext), Kind::new(ext)], 2) {
                let entry = format!("\"{}\",", offer.icon);
                assert!(have.contains(&entry), "{ext}: no icon {}", offer.icon);
            }
        }
    }

    #[test]
    fn nothing_for_an_unknown_kind() {
        assert_eq!(menu(&["nothing"], 1), r#"{"pages":[]}"#);
    }

    #[test]
    fn every_setting_has_its_own_key() {
        let mut keys: Vec<_> = all_settings().map(|s| s.key).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
