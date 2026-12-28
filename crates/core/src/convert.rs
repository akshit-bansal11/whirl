//! Every conversion decision, as pure code. Filee does the converting, through its CLI.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::Deserialize;

/// The part of `filee-cli formats <ext> --json` that Whirl reads.
#[derive(Deserialize)]
pub struct FormatInfo {
    pub id: String,
    pub category: String,
    pub targets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConvertOp {
    To { format: String, quality: Option<u8> },
    Preset { id: String, sort_name: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConvertItem {
    pub label: String,
    pub icon: &'static str,
    pub op: Option<ConvertOp>,
    pub children: Vec<ConvertItem>,
    pub default_child: Option<u8>,
}

/// The stdout of `filee-cli convert --json`.
#[derive(Deserialize)]
pub struct Report {
    pub converted: u32,
    pub skipped: u32,
    pub failed: u32,
    pub files: Vec<ReportFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportFile {
    pub source: String,
    pub state: String,
    #[serde(default)]
    pub outputs: Vec<String>,
    pub error: Option<String>,
    pub error_key: Option<String>,
    #[serde(default)]
    pub needs_engines: Vec<String>,
}

const MENU_CAP: usize = 8;

/// The lowercase extension, with `tar.gz` and its siblings kept whole.
pub fn extension(file_name: &str) -> Option<String> {
    let name = file_name.to_ascii_lowercase();
    let compound = ["tar.gz", "tar.bz2", "tar.xz"].into_iter().find(|c| {
        name.strip_suffix(c)
            .and_then(|stem| stem.strip_suffix('.'))
            .is_some_and(|stem| !stem.is_empty())
    });
    let ext = match compound {
        Some(c) => c,
        None => {
            let (stem, ext) = name.rsplit_once('.')?;
            if stem.is_empty() {
                return None;
            }
            ext
        }
    };
    let valid = (1..=12).contains(&ext.len())
        && ext
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.');
    valid.then(|| ext.to_string())
}

fn preferred(category: &str) -> &'static [&'static str] {
    match category {
        "image" => &[
            "jpg", "png", "webp", "pdf", "avif", "@half", "@strip", "ico",
        ],
        "pdf" | "document" | "spreadsheet" | "presentation" | "hwp" | "text" | "ebook" => {
            &["pdf", "docx", "txt", "html", "md", "png", "jpg", "epub"]
        }
        "video" => &["mp4", "webm", "gif", "mp3", "wav", "@smaller", "mov", "mkv"],
        "audio" => &["mp3", "wav", "flac", "m4a", "ogg", "aac", "opus", "alac"],
        _ => &["pdf", "png", "jpg", "txt"],
    }
}

fn category_icon(category: &str) -> &'static str {
    match category {
        "image" => "Image",
        "video" => "Video",
        "audio" => "Music",
        _ => "FileText",
    }
}

fn label(format: &str) -> String {
    let known = match format {
        "jpg" => "JPG",
        "png" => "PNG",
        "webp" => "WebP",
        "pdf" => "PDF",
        "avif" => "AVIF",
        "md" => "Markdown",
        "txt" => "Text",
        "html" => "HTML",
        "gif" => "GIF",
        "mp4" => "MP4",
        "webm" => "WebM",
        "docx" => "DOCX",
        "epub" => "EPUB",
        "ico" => "Icon",
        other => return other.to_uppercase().chars().take(10).collect(),
    };
    known.to_string()
}

fn leaf(label: &str, icon: &'static str, op: ConvertOp) -> ConvertItem {
    ConvertItem {
        label: label.to_string(),
        icon,
        op: Some(op),
        children: Vec::new(),
        default_child: None,
    }
}

fn preset(label: &str, icon: &'static str, id: &str, sort_name: bool) -> ConvertItem {
    let id = id.to_string();
    leaf(label, icon, ConvertOp::Preset { id, sort_name })
}

fn to(label: &str, icon: &'static str, format: &str, quality: Option<u8>) -> ConvertItem {
    let format = format.to_string();
    leaf(label, icon, ConvertOp::To { format, quality })
}

fn item(format: &str, category: &str, file_count: usize) -> ConvertItem {
    let icon = category_icon(category);
    let mut item = to(&label(format), icon, format, None);
    if category != "image" {
        return item;
    }
    match format {
        "jpg" | "webp" | "avif" => {
            item.op = None;
            item.children = vec![
                to("Small", "Minimize2", format, Some(60)),
                to("Balanced", "Equal", format, Some(80)),
                to("Best", "Sparkle", format, Some(95)),
            ];
            item.default_child = Some(1);
        }
        // No default: a drop on PDF waits for the choice.
        "pdf" if file_count > 1 => {
            item.op = None;
            item.children = vec![
                preset("One PDF", "FileText", "merge-pdf", true),
                to("Separate", "FileText", "pdf", None),
            ];
        }
        _ => {}
    }
    item
}

/// The wheel for these files. Empty means they share no target format.
pub fn menu(infos: &[FormatInfo], file_count: usize) -> Vec<ConvertItem> {
    let Some((first, rest)) = infos.split_first() else {
        return Vec::new();
    };
    let common: Vec<&str> = first
        .targets
        .iter()
        .filter(|t| rest.iter().all(|info| info.targets.contains(t)))
        .map(String::as_str)
        .collect();
    if common.is_empty() {
        return Vec::new();
    }
    let category = if rest.iter().all(|info| info.category == first.category) {
        first.category.as_str()
    } else {
        "mixed"
    };
    let preferred = preferred(category);
    let listed = preferred
        .iter()
        .copied()
        .filter(|f| f.starts_with('@') || common.contains(f));
    let others = common.iter().copied().filter(|f| !preferred.contains(f));
    listed
        .chain(others)
        .take(MENU_CAP)
        .map(|entry| match entry {
            "@half" => preset("Half", "Minimize2", "half-size", false),
            "@strip" => preset("Strip info", "MapPinOff", "remove-metadata", false),
            "@smaller" => preset("Smaller", "Minimize2", "compress-video", false),
            format => item(format, category, file_count),
        })
        .collect()
}

/// The arguments for one `filee-cli convert` run.
pub fn args(op: &ConvertOp, files: &[PathBuf], out: &std::path::Path) -> Vec<OsString> {
    let mut args = vec![OsString::from("convert")];
    args.extend(files.iter().map(|f| f.clone().into_os_string()));
    match op {
        ConvertOp::To { format, quality } => {
            args.extend(["--to".into(), format.into()]);
            if let Some(q) = quality {
                args.extend(["--quality".into(), q.to_string().into()]);
            }
        }
        ConvertOp::Preset { id, sort_name } => {
            args.extend(["--preset".into(), id.into()]);
            if *sort_name {
                args.extend(["--sort".into(), "name".into()]);
            }
        }
    }
    args.extend(["--json".into(), "-o".into(), out.into()]);
    args
}

/// A stderr line of a running conversion: the source file and how far along it is.
pub fn parse_progress(line: &str) -> Option<(String, f64)> {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        source: String,
        fraction: f64,
    }
    let event: Event = serde_json::from_str(line).ok()?;
    (event.event == "progress").then(|| (event.source, event.fraction.clamp(0.0, 1.0)))
}

/// A stderr line saying a source is finished: the source and the complete files made of it.
pub fn parse_done(line: &str) -> Option<(String, Vec<String>)> {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        source: String,
        state: String,
        #[serde(default)]
        outputs: Vec<String>,
    }
    let event: Event = serde_json::from_str(line).ok()?;
    (event.event == "file" && event.state == "done").then_some((event.source, event.outputs))
}

/// The one line shown when a run ends. `saved` holds the names of the new files.
pub fn summary(report: &Report, saved: &[String]) -> String {
    let failed = report.failed;
    match (saved, failed) {
        ([], 0) => "Nothing saved".to_string(),
        ([name], 0) => format!("Saved {name}"),
        (_, 0) => format!("Saved {} files", saved.len()),
        ([], _) => {
            let mut engines: Vec<&str> = report
                .files
                .iter()
                .flat_map(|f| f.needs_engines.iter().map(String::as_str))
                .collect();
            engines.sort_unstable();
            engines.dedup();
            if engines.is_empty() {
                report
                    .files
                    .iter()
                    .find_map(|f| f.error.clone())
                    .unwrap_or_else(|| "Nothing saved".to_string())
            } else {
                let engines = engines.join(", ");
                format!("Needs a Filee engine: {engines}. Add it in Filee.")
            }
        }
        _ => format!("Saved {}, {failed} failed", saved.len()),
    }
}

/// The nth name to try when `name` is taken.
pub fn candidate(name: &str, n: u32) -> String {
    if n <= 1 {
        return name.to_string();
    }
    match extension(name) {
        Some(ext) => {
            let (stem, ext) = name.split_at(name.len() - ext.len() - 1);
            format!("{stem} ({n}){ext}")
        }
        None => format!("{name} ({n})"),
    }
}

/// The latest finished file, skipping partial downloads and system files.
pub fn newest(entries: &[(PathBuf, SystemTime)]) -> Option<PathBuf> {
    entries
        .iter()
        .filter(|(path, _)| {
            let Some(name) = path.file_name() else {
                return false;
            };
            let name = name.to_string_lossy().to_ascii_lowercase();
            !(name.starts_with('.')
                || name.starts_with("~$")
                || name == "desktop.ini"
                || [".crdownload", ".part", ".tmp", ".download"]
                    .iter()
                    .any(|end| name.ends_with(end)))
        })
        .max_by_key(|(_, time)| *time)
        .map(|(path, _)| path.clone())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;

    fn info(id: &str, category: &str, targets: &[&str]) -> FormatInfo {
        FormatInfo {
            id: id.to_string(),
            category: category.to_string(),
            targets: targets.iter().map(ToString::to_string).collect(),
        }
    }

    fn png() -> FormatInfo {
        info(
            "png",
            "image",
            &["bmp", "jpg", "webp", "pdf", "avif", "ico"],
        )
    }

    fn labels(items: &[ConvertItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn menu_for_one_png() {
        let items = menu(&[png()], 1);
        assert_eq!(
            labels(&items),
            [
                "JPG",
                "WebP",
                "PDF",
                "AVIF",
                "Half",
                "Strip info",
                "Icon",
                "BMP"
            ]
        );
        assert_eq!(items[0].op, None);
        assert_eq!(labels(&items[0].children), ["Small", "Balanced", "Best"]);
        assert_eq!(items[0].default_child, Some(1));
        assert!(items[2].children.is_empty());
    }

    #[test]
    fn menu_drops_what_is_not_common() {
        let jpg = info("jpg", "image", &["png", "webp", "pdf"]);
        let items = menu(&[png(), jpg], 2);
        assert_eq!(labels(&items), ["WebP", "PDF", "Half", "Strip info"]);
    }

    #[test]
    fn two_images_choose_how_to_make_a_pdf() {
        let items = menu(&[png(), png()], 2);
        let pdf = items.iter().find(|i| i.label == "PDF").expect("PDF item");
        assert_eq!(pdf.op, None);
        assert_eq!(labels(&pdf.children), ["One PDF", "Separate"]);
        assert_eq!(pdf.default_child, None);
    }

    #[test]
    fn video_has_no_quality_ring() {
        let mp4 = info("mp4", "video", &["webm", "gif", "mp3"]);
        let items = menu(&[mp4], 1);
        assert_eq!(labels(&items), ["WebM", "GIF", "MP3", "Smaller"]);
        assert!(items.iter().all(|i| i.children.is_empty()));
    }

    #[test]
    fn nothing_in_common_is_an_empty_menu() {
        let mp3 = info("mp3", "audio", &["wav", "flac"]);
        assert!(menu(&[mp3, png()], 2).is_empty());
        assert!(menu(&[], 0).is_empty());
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("A.PNG").as_deref(), Some("png"));
        assert_eq!(extension("a.TAR.GZ").as_deref(), Some("tar.gz"));
        assert_eq!(extension("noext"), None);
        assert_eq!(extension(".gitignore"), None);
        assert_eq!(extension("a.-x"), None);
        assert_eq!(extension("a.abcdefghijklm"), None);
    }

    #[test]
    fn arguments() {
        let op = ConvertOp::To {
            format: "jpg".to_string(),
            quality: Some(80),
        };
        assert_eq!(
            args(&op, &[PathBuf::from("a.png")], Path::new("o")),
            [
                "convert",
                "a.png",
                "--to",
                "jpg",
                "--quality",
                "80",
                "--json",
                "-o",
                "o"
            ]
        );
        let op = ConvertOp::Preset {
            id: "merge-pdf".to_string(),
            sort_name: true,
        };
        assert_eq!(
            args(&op, &[PathBuf::from("a.png")], Path::new("o")),
            [
                "convert",
                "a.png",
                "--preset",
                "merge-pdf",
                "--sort",
                "name",
                "--json",
                "-o",
                "o"
            ]
        );
    }

    #[test]
    fn progress() {
        let line = r#"{"event":"progress","source":"a.png","fraction":1.5}"#;
        assert_eq!(parse_progress(line), Some(("a.png".to_string(), 1.0)));
        assert_eq!(parse_progress("warning: something"), None);
    }

    #[test]
    fn done_lines() {
        let line = r#"{"event":"file","source":"a","state":"done","outputs":["b"]}"#;
        assert_eq!(
            parse_done(line),
            Some(("a".to_string(), vec!["b".to_string()]))
        );
        assert_eq!(parse_done(&line.replace("done", "failed")), None);
        assert_eq!(parse_done("warning"), None);
    }

    #[test]
    fn summaries() {
        let report = |failed, engines: &[&str]| Report {
            converted: 0,
            skipped: 0,
            failed,
            files: vec![ReportFile {
                source: "a".to_string(),
                state: "failed".to_string(),
                outputs: Vec::new(),
                error: Some("Broken file".to_string()),
                error_key: None,
                needs_engines: engines.iter().map(ToString::to_string).collect(),
            }],
        };
        let one = ["a.jpg".to_string()];
        let two = ["a.jpg".to_string(), "b.jpg".to_string()];
        assert_eq!(summary(&report(0, &[]), &one), "Saved a.jpg");
        assert_eq!(summary(&report(0, &[]), &two), "Saved 2 files");
        assert_eq!(summary(&report(0, &[]), &[]), "Nothing saved");
        assert_eq!(summary(&report(1, &[]), &two), "Saved 2, 1 failed");
        assert_eq!(summary(&report(1, &[]), &[]), "Broken file");
        assert_eq!(
            summary(&report(1, &["pandoc"]), &[]),
            "Needs a Filee engine: pandoc. Add it in Filee."
        );
    }

    #[test]
    fn candidates() {
        assert_eq!(candidate("a.jpg", 1), "a.jpg");
        assert_eq!(candidate("A.JPG", 2), "A (2).JPG");
        assert_eq!(candidate("a.tar.gz", 3), "a (3).tar.gz");
        assert_eq!(candidate("folder", 2), "folder (2)");
    }

    #[test]
    fn newest_skips_unfinished_files() {
        let at = |name: &str, secs| {
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
            (PathBuf::from(name), time)
        };
        let entries = [
            at("old.png", 1),
            at("new.png", 2),
            at("x.crdownload", 9),
            at("x.part", 9),
            at("x.tmp", 9),
            at("x.download", 9),
            at(".hidden", 9),
            at("~$doc.docx", 9),
            at("desktop.ini", 9),
        ];
        assert_eq!(newest(&entries), Some(PathBuf::from("new.png")));
        assert_eq!(newest(&entries[2..]), None);
    }
}
