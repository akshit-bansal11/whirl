//! `menu`, `settings` and `run`: what the command line does.

use std::cell::{Cell, RefCell};
use std::io::BufRead;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::docs::archive::{mark, mark_of};
use crate::{
    Choice, Ctx, Error, FAMILIES, Family, Input, Job, Kind, LIMITS, Offer, Setting, Settings,
};
use whirl_core::config::SLOTS;

/// The most bytes of settings that are read.
const SETTINGS_LIMIT: u64 = 1 << 20;

/// The stored settings: one line of JSON, sent by whirl.exe once the converter is held by its
/// job, so this also waits for that. Never the defaults instead: a choice such as "remove
/// metadata" would be dropped without a word.
pub fn settings_from(from: impl BufRead) -> Result<Map<String, Value>, Error> {
    let failed = || Error::new("The converter settings could not be read");
    let mut line = Vec::new();
    from.take(SETTINGS_LIMIT + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| failed())?;
    // Without its end the line was cut short, or is too long.
    if line.pop() != Some(b'\n') {
        return Err(failed());
    }
    serde_json::from_slice(&line).map_err(|_| failed())
}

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

/// The JSON of the wheel. The conversions, which make another kind of file, are on "Convert" and
/// "Convert 2"; the edits, which keep the kind, on "Edit" and "Edit 2". A page is there only if
/// it has items. No family offers more than two pages of either (see the tests).
pub fn menu(extensions: &[&str], count: usize) -> String {
    menu_for(extensions, count, &[])
}

/// Like `menu`, with the files themselves, so that an entry can say what it makes of them.
pub fn menu_for(extensions: &[&str], count: usize, files: &[PathBuf]) -> String {
    let kinds: Vec<Kind> = extensions.iter().map(|e| Kind::new(e)).collect();
    let mut all: Vec<Offer> = offers(&kinds, count).into_iter().map(|(_, o)| o).collect();
    crate::picture::upscale::size_up(&mut all, files);
    let (edits, conversions): (Vec<Offer>, Vec<Offer>) = all.into_iter().partition(|o| o.tool);
    let mut pages = Vec::new();
    for (titles, list) in [
        (["Convert", "Convert 2"], conversions),
        (["Edit", "Edit 2"], edits),
    ] {
        // A second page only when one cannot hold them, and never for a single entry.
        let first = if list.len() > SLOTS {
            SLOTS.min(list.len() - 2)
        } else {
            list.len()
        };
        let mut list = list.into_iter();
        for (title, count) in titles.into_iter().zip([first, SLOTS]) {
            let items: Vec<Offer> = list.by_ref().take(count).collect();
            if !items.is_empty() {
                pages.push(Page { title, items });
            }
        }
    }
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

/// A request for something that is not offered. macOS and Linux leave out what they cannot make,
/// so the sentence names the system.
fn refused(text: &str) -> Error {
    Error::new(if cfg!(windows) {
        text.to_owned()
    } else if cfg!(target_os = "macos") {
        format!("{text} on macOS")
    } else {
        format!("{text} on Linux")
    })
}

/// The choice with this id that can be run: one without choices of its own, at either level.
fn choice<'a>(options: &'a [Choice], id: &str) -> Option<&'a Choice> {
    options.iter().find_map(|c| {
        if c.options.is_empty() {
            (c.id == id).then_some(c)
        } else {
            choice(&c.options, id)
        }
    })
}

/// Whether a result of this format can carry something active, and so gets the mark of its inputs.
/// The question is whether the program that usually opens it can run something from the content:
/// in archives (CBZ is a ZIP, and so are 3MF and KMZ), web pages and SVG, XML and what is written
/// in it, Office formats, sheets as text (Excel runs their formulas), Markdown, PDF, e-books,
/// fonts (their instructions are copied), SAMI and ASS subtitles, contacts, calendars, maps,
/// drawings and Windows Media. Where in doubt, it can. Raster pictures, sound, video, other
/// subtitles, plain text, plain data and meshes cannot: Whirl has written every byte of those anew,
/// and a mark would only bring needless warnings. A new format has to be put here; until then it
/// counts as active.
fn known(format: &str) -> Option<bool> {
    Some(match format {
        "zip" | "7z" | "rar" | "tar" | "tar.gz" | "tgz" | "tar.bz2" | "tar.xz" | "tar.zst"
        | "gz" | "bz2" | "xz" | "zst" | "iso" | "cab" | "cbz" | "3mf" | "kmz" | "html" | "svg"
        | "svgz" | "xml" | "epub" | "mobi" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp"
        | "rtf" | "csv" | "tsv" | "md" | "pdf" | "ttf" | "otf" | "woff" | "woff2" | "smi"
        | "ass" | "ssa" | "ttml" | "vcf" | "ics" | "kml" | "gpx" | "dxf" | "wma" => true,
        "jpg" | "png" | "apng" | "webp" | "gif" | "bmp" | "tiff" | "ico" | "icns" | "jp2"
        | "tga" | "qoi" | "jxl" | "heic" | "avif" => false,
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "mp3" | "m4a" | "m4r" | "wav" | "flac"
        | "ogg" | "opus" | "aac" | "ac3" | "aiff" => false,
        "srt" | "vtt" | "lrc" | "txt" | "json" | "jsonl" | "yaml" | "toml" | "geojson" | "stl"
        | "obj" | "ply" | "glb" | "gltf" => false,
        _ => return None,
    })
}

/// Whether this result gets the mark of the inputs. A folder holds extracted files.
fn carries_mark(output: &Path) -> bool {
    output.is_dir() || known(Kind::of(output).ext()).unwrap_or(true)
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
        .ok_or_else(|| refused("These files cannot be converted like that"))?;
    if let Some(why) = &offer.off {
        return Err(Error::new(why.clone()));
    }
    let join = match option {
        Some(id) => {
            choice(&offer.options, id)
                .ok_or_else(|| refused("That option is not known"))?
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
        let alive = || emit(json!({"event": "alive"}).to_string());
        let beaten = Cell::new(None);
        let notes = RefCell::new(Vec::<String>::new());
        let note = |text: &str| {
            let mut notes = notes.borrow_mut();
            if !notes.iter().any(|n| n == text) {
                notes.push(text.to_string());
            }
        };
        let ctx = Ctx {
            out,
            limits: LIMITS,
            cancel: &cancel,
            report: &report,
            alive: &alive,
            beaten: &beaten,
            note: &note,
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
        let run = || guarded(|| (family.run)(&job, &ctx));
        let made = mark_of(inputs).and_then(|note| Ok((note, run()?)));
        let result = made.and_then(|(note, outputs)| {
            // Only what is really there and inside the output folder is called done.
            let good = !outputs.is_empty()
                && outputs
                    .iter()
                    .all(|o| o.parent() == Some(out) && o.symlink_metadata().is_ok());
            let outputs = good
                .then_some(outputs)
                .ok_or_else(|| Error::new("Nothing could be saved"))?;
            for output in outputs.iter().filter(|o| carries_mark(o)) {
                mark(output, note.as_deref()).inspect_err(|_| {
                    for output in &outputs {
                        let _ = std::fs::remove_file(output);
                        let _ = std::fs::remove_dir_all(output);
                    }
                })?;
            }
            Ok(outputs)
        });
        match result {
            Ok(outputs) => {
                let outputs: Vec<_> = outputs.iter().map(|o| o.to_string_lossy()).collect();
                let mut done =
                    json!({"event": "file", "source": source, "state": "done", "outputs": outputs});
                let notes = notes.borrow().join(", ");
                if !notes.is_empty() {
                    done["note"] = notes.into();
                }
                emit(done.to_string());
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

/// A panic in a parser fails its own file, not the ones after it.
fn guarded<T>(run: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    catch_unwind(AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err(Error::new("The file could not be converted")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use whirl_core::config::{MAX_CHILDREN, MAX_OPTIONS};

    #[test]
    fn a_panic_fails_one_file_and_the_next_is_still_done() {
        let made: Vec<bool> = [true, false]
            .into_iter()
            .map(|broken| {
                guarded(|| {
                    assert!(!broken, "a parser gave up");
                    Ok(())
                })
                .is_ok()
            })
            .collect();
        assert_eq!(made, [false, true]);
    }

    #[test]
    fn settings_are_read_whole_or_not_at_all() {
        let values = settings_from(&b"{\"a\":1}\nrest"[..]).expect("settings");
        assert_eq!(values["a"], 1);
        let long = format!("{{\"a\":\"{}\"}}\n", "x".repeat(1 << 20));
        for bad in ["", "{}", "{\"a\":1", "[1]\n", "nonsense\n", &long] {
            assert!(settings_from(bad.as_bytes()).is_err(), "{:.20}", bad);
        }
    }

    #[test]
    fn a_stuck_encoder_gives_no_sign_of_life() {
        let mut seen = Default::default();
        let mut advanced = |line| crate::contract::advanced(&mut seen, line);
        assert!(advanced("out_time_us=15000091"));
        for same in [
            "out_time_us=15000091",
            "out_time_us=N/A",
            "progress=continue",
        ] {
            assert!(!advanced(same), "{same}");
        }
        assert!(advanced("frame=2"));
        assert!(advanced("out_time_us=15000092"));
    }

    #[test]
    fn a_long_step_gives_a_sign_of_life() {
        let beats = Cell::new(0);
        let alive = || beats.set(beats.get() + 1);
        let ctx = Ctx {
            out: Path::new("."),
            limits: LIMITS,
            cancel: &AtomicBool::new(false),
            report: &|_| {},
            alive: &alive,
            beaten: &Cell::new(None),
            note: &|_| {},
        };
        ctx.cancelled();
        ctx.cancelled();
        ctx.progress(0.5);
        assert_eq!(beats.get(), 1, "once, then not again for a while");
    }

    #[test]
    fn menu_names_pages_and_options() {
        let menu: Value = serde_json::from_str(&menu(&["JSON"], 1)).expect("JSON");
        let tools = menu["pages"]
            .as_array()
            .expect("pages")
            .last()
            .expect("page");
        assert_eq!(tools["title"], "Edit");
        assert_eq!(tools["items"][0]["id"], "format");
    }

    /// Whirl draws only the icons it has.
    #[test]
    fn every_icon_offered_is_one_whirl_has() {
        let have = include_str!("../../core/src/library_names.rs");
        let kinds = "jpg png gif webp bmp tiff ico heic avif jxl svg pdf mp4 mkv mov webm avi mp3 \
                     m4a wav flac ogg srt ass vtt docx odt rtf eml md html txt epub fb2 mobi azw3 \
                     cbz pptx odp xlsx xls ods csv tsv json jsonl yaml toml xml zip 7z rar tar \
                     tar.gz tar.bz2 gz bz2 iso cab ttf otf woff woff2 stl obj geojson gpx vcf ics";
        for ext in kinds.split_whitespace() {
            for (_, offer) in offers(&[Kind::new(ext), Kind::new(ext)], 2) {
                let inner = offer.options.iter().flat_map(|c| &c.options);
                let choices = offer.options.iter().chain(inner).filter_map(|c| c.icon);
                for icon in choices.chain([offer.icon]) {
                    let name = icon.strip_prefix("lib:").expect("a library icon");
                    let entry = format!("(\"{name}\",");
                    assert!(have.contains(&entry), "{ext}: no icon {icon}");
                }
            }
        }
    }

    #[test]
    fn nothing_for_an_unknown_kind() {
        assert_eq!(menu(&["nothing"], 1), r#"{"pages":[]}"#);
    }

    #[test]
    fn every_format_offered_is_in_the_table_of_marks() {
        // Entries named for what they do, not for a format.
        let other = [
            "compress",
            "extract",
            "audio",
            "frames",
            "subtitles",
            "pictures",
        ];
        for ext in KNOWN.split_whitespace() {
            for count in [1, 2] {
                for (_, offer) in offers(&vec![Kind::new(ext); count], count) {
                    if !offer.tool && !other.contains(&offer.id) {
                        assert!(known(offer.id).is_some(), "{ext}: {}", offer.id);
                    }
                }
            }
        }
        assert!(carries_mark(Path::new("a.unheard-of")));
        assert!(!carries_mark(Path::new("a.png")));
    }

    #[test]
    fn every_setting_has_its_own_key() {
        let mut keys: Vec<_> = all_settings().map(|s| s.key).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    /// Every extension some family reads, each the only spelling of its format.
    const KNOWN: &str = "jpg png apng webp gif bmp dib tiff ico cur icns heic heif avif jxl jxr wdp \
        dds svg svgz cr2 cr3 nef arw dng orf rw2 raf pef srw pdf mp4 m4v mov mkv webm avi wmv flv \
        mpeg mpg ts m2ts mts 3gp ogv vob mxf mp3 m4a aac wav flac ogg opus wma aiff aif amr ape \
        wv tta dsf ac3 dts m4r srt ass ssa vtt smi sami lrc ttml dfxp docx docm odt rtf eml md \
        html txt epub fb2 pptx odp xlsx xlsm xls xlsb ods csv tsv json jsonl yaml toml xml zip 7z \
        rar tar tar.gz tar.bz2 tar.xz tar.zst gz bz2 xz zst iso cab mobi azw3 azw cbz ttf otf woff \
        woff2 stl obj ply glb gltf 3mf geojson kml kmz gpx dxf vcf ics";

    fn pages(extensions: &[&str], count: usize) -> Vec<(String, Vec<String>)> {
        let menu: Value = serde_json::from_str(&menu(extensions, count)).expect("JSON");
        let text = |v: &Value| v.as_str().expect("text").to_owned();
        let list = |v: &Value| v.as_array().expect("list").clone();
        list(&menu["pages"])
            .iter()
            .map(|p| {
                let items = list(&p["items"]);
                for item in &items {
                    ring(&item["options"]);
                }
                distinct(&items);
                (
                    text(&p["title"]),
                    items.iter().map(|i| text(&i["label"])).collect(),
                )
            })
            .collect()
    }

    /// The entries of one page or ring are at most ten and their icons all differ.
    fn distinct(entries: &[Value]) {
        assert!(entries.len() <= SLOTS, "{entries:?}");
        let mut icons: Vec<&str> = entries
            .iter()
            .map(|e| e["icon"].as_str().expect("an icon of its own"))
            .collect();
        icons.sort_unstable();
        icons.dedup();
        assert_eq!(icons.len(), entries.len(), "an icon twice: {entries:?}");
    }

    fn ring(options: &Value) {
        if let Some(options) = options.as_array() {
            distinct(options);
            for option in options {
                let third = option["options"].as_array();
                assert!(third.is_none_or(|t| t.len() <= MAX_OPTIONS), "{option:?}");
                ring(&option["options"]);
            }
        }
    }

    fn page(extensions: &[&str], count: usize, title: &str) -> Vec<String> {
        pages(extensions, count)
            .into_iter()
            .find(|p| p.0 == title)
            .map_or_else(Vec::new, |p| p.1)
    }

    /// Every label of every menu, at every place of a wheel, is inside its slice; those of the
    /// slots are not even cut.
    #[test]
    fn every_label_offered_stays_inside_its_slice() {
        use std::collections::BTreeSet;
        use whirl_core::geometry::{
            child_arc, child_holds, hub_name, ring_label, slot_holds, slot_label, text_width,
        };

        fn options(value: &Value, into: &mut BTreeSet<String>) {
            for option in value.as_array().into_iter().flatten() {
                into.insert(option["label"].as_str().expect("label").to_owned());
                options(&option["options"], into);
            }
        }

        let (mut slots, mut children) = (BTreeSet::new(), BTreeSet::new());
        for extension in KNOWN.split_whitespace() {
            for count in [1, 2] {
                let extensions = vec![extension; count];
                let menu: Value = serde_json::from_str(&menu(&extensions, count)).expect("JSON");
                for page in menu["pages"].as_array().expect("pages") {
                    for item in page["items"].as_array().expect("items") {
                        slots.insert(item["label"].as_str().expect("label").to_owned());
                        options(&item["options"], &mut children);
                    }
                }
            }
        }
        // The middle of the wheel shows every name of a slot whole.
        for label in &slots {
            let at = hub_name(label, &mut text_width);
            let shown = format!("{} {}", at.text, at.more);
            assert_eq!(shown.trim_end(), label);
        }
        for label in &children {
            assert!(hub_name(label, &mut text_width).font >= 11.0);
        }
        for n in 1..=SLOTS {
            let width = 360.0 / n as f64;
            for i in 0..n {
                let a0 = (i as f64 - 0.5) * width;
                let a1 = a0 + width - if n > 1 { 0.0 } else { 0.05 };
                for label in &slots {
                    let at = slot_label(a0, a1, label, &mut text_width);
                    assert!(slot_holds(&at, a0, a1, &mut text_width), "{n}/{i}: {at:?}");
                    let shown = format!("{} {}", at.text, at.more);
                    assert_eq!(shown.trim_end(), label, "{n}/{i}");
                }
                for count in 1..=MAX_CHILDREN {
                    let arc = child_arc(i, n, count);
                    let (a0, a1) = (arc.start - arc.width / 2.0, arc.start + arc.width / 2.0);
                    for label in &children {
                        let at = ring_label(a0, a1, label, &mut text_width);
                        assert!(child_holds(&at, a0, a1, &mut text_width), "{n}/{i}: {at:?}");
                    }
                }
            }
        }
    }

    /// Nothing is left out, and no conversion comes after an edit.
    fn complete(extensions: &[&str], count: usize) {
        let kinds: Vec<Kind> = extensions.iter().map(|e| Kind::new(e)).collect();
        let pages = pages(extensions, count);
        let shown: usize = pages.iter().map(|p| p.1.len()).sum();
        assert_eq!(
            shown,
            offers(&kinds, count).len(),
            "{extensions:?}: {pages:?}"
        );
        let order: Vec<&str> = pages.iter().map(|p| p.0.as_str()).collect();
        let expected: Vec<&str> = ["Convert", "Convert 2", "Edit", "Edit 2"]
            .into_iter()
            .filter(|title| order.contains(title))
            .collect();
        assert_eq!(order, expected, "{extensions:?}");
    }

    #[test]
    fn every_known_kind_has_one_menu() {
        for ext in KNOWN.split_whitespace() {
            let claims: Vec<_> = FAMILIES
                .iter()
                .enumerate()
                // Two families add one target of their own to a kind another family reads: pictures
                // packed into a comic book, and a CSV made into contacts.
                .filter(|(_, f)| {
                    (f.offers)(&[Kind::new(ext)], 1)
                        .iter()
                        .any(|o| o.id != "cbz" && !(ext == "csv" && o.id == "vcf"))
                })
                .map(|(i, _)| i)
                .collect();
            assert!(claims.len() <= 1, "{ext} is claimed by families {claims:?}");
            for count in [1, 2] {
                let kinds = vec![ext; count];
                complete(&kinds, count);
                let pages = pages(&kinds, count);
                println!("{ext} x{count}: {pages:?}");
                let mut labels: Vec<_> = pages.iter().flat_map(|p| p.1.clone()).collect();
                let all = labels.len();
                labels.sort();
                labels.dedup();
                assert_eq!(labels.len(), all, "{ext}: a label twice");
                let ids: Vec<_> = offers(&[Kind::new(ext)], count)
                    .iter()
                    .map(|(_, o)| o.id)
                    .collect();
                for (i, id) in ids.iter().enumerate() {
                    assert!(!ids[..i].contains(id), "{ext}: {id} twice");
                }
            }
        }
    }

    /// Several files of different kinds together.
    #[test]
    fn mixed_drops_drop_nothing() {
        let known: Vec<&str> = KNOWN.split_whitespace().collect();
        for pair in known.windows(2) {
            complete(pair, 2);
        }
    }

    #[test]
    fn the_most_useful_come_first() {
        assert_eq!(page(&["jpg"], 1, "Convert")[..3], ["PNG", "WEBP", "PDF"]);
        // Linux with a glibc too old for Cisco's library has no H.264: no MP4, nothing to share.
        // A newer one shows them, switched off until the library is downloaded.
        let linux = cfg!(target_os = "linux") && !whirl_core::addons::h264_possible();
        for ext in ["mp4", "mov"] {
            let convert = page(&[ext], 1, "Convert");
            if linux {
                assert_eq!(convert[..2], ["GIF", "MP3"]);
            } else {
                assert_eq!(convert[..3], ["MP4", "GIF", "MP3"]);
            }
        }
        if cfg!(any(windows, target_os = "macos")) {
            assert_eq!(page(&["pdf"], 1, "Convert")[..2], ["JPG", "DOCX"]);
        }
        let mut edits = vec![
            "Compress",
            "For sharing",
            "Resize",
            "Rotate",
            "Flip",
            "Mute",
            "Speed",
        ];
        if linux {
            edits.retain(|e| *e != "For sharing");
        }
        assert_eq!(page(&["mp4"], 1, "Edit"), edits);
        assert_eq!(
            page(&["pdf", "pdf"], 2, "Edit")[..2],
            ["Merge", "Split pages"]
        );
    }

    #[test]
    fn a_mixed_drop_offers_only_what_takes_all() {
        let mixed: Vec<&str> = KNOWN.split_whitespace().step_by(5).take(20).collect();
        assert_eq!(mixed.len(), 20);
        assert_eq!(page(&mixed, 20, "Convert"), ["ZIP", "7Z"]);
        assert_eq!(pages(&mixed, 20).len(), 1);
    }
}
