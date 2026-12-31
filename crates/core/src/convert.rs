//! What the wheel and the app need to know about a conversion, as pure code. `whirl-convert.exe`
//! decides what can be made from what and does the converting.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

/// What one item of the converter wheel runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConvertOp {
    pub to: String,
    pub option: Option<String>,
    /// All files go into one job.
    pub join: bool,
}

/// The JSON of `whirl-convert menu`.
#[derive(Deserialize)]
pub struct Menu {
    pub pages: Vec<MenuPage>,
}

#[derive(Deserialize)]
pub struct MenuPage {
    pub title: String,
    pub items: Vec<MenuItem>,
}

#[derive(Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub icon: String,
    #[serde(default)]
    pub options: Vec<MenuChoice>,
    #[serde(default)]
    pub choose: bool,
    #[serde(default)]
    pub join: bool,
    /// Why it cannot be used.
    #[serde(default)]
    pub off: Option<String>,
}

#[derive(Deserialize)]
pub struct MenuChoice {
    pub id: String,
    pub label: String,
    /// Without one the item shows the icon of what it belongs to.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub join: bool,
    /// The third level. A choice that has some is not run itself.
    #[serde(default)]
    pub options: Vec<MenuChoice>,
    /// Why it cannot be used.
    #[serde(default)]
    pub off: Option<String>,
    /// A short line about it, such as the size of the result.
    #[serde(default)]
    pub note: Option<String>,
}

/// The arguments for `whirl-convert menu`. `extensions` are those of the files.
pub fn menu_args(extensions: &[String], count: usize) -> Vec<String> {
    let mut extensions = extensions.to_vec();
    extensions.sort_unstable();
    extensions.dedup();
    vec![
        "menu".into(),
        "--count".into(),
        count.to_string(),
        "--ext".into(),
        extensions.join(","),
    ]
}

/// The arguments for one `whirl-convert run`. The files come last, so none is taken for a flag.
pub fn run_args(op: &ConvertOp, files: &[PathBuf], out: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["run".into(), "--to".into(), (&op.to).into()];
    if let Some(option) = &op.option {
        args.extend(["--option".into(), option.into()]);
    }
    args.extend(["--out".into(), out.into()]);
    args.push("--".into());
    args.extend(files.iter().map(|f| f.clone().into_os_string()));
    args
}

/// A line of a running conversion.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Line {
    /// How far the job of this source is.
    Progress { source: String, fraction: f64 },
    /// The job of this source ended: `done` with its complete files, or `failed`.
    File {
        source: String,
        state: String,
        #[serde(default)]
        outputs: Vec<String>,
        #[serde(default)]
        error: Option<String>,
        /// What to know about a result that is done.
        #[serde(default)]
        note: Option<String>,
    },
    /// The whole run ended early.
    Error { message: String },
}

pub fn parse_line(line: &str) -> Option<Line> {
    serde_json::from_str(line).ok()
}

/// The one line shown when a run ends. `saved` holds the names of the new files.
pub fn summary(failed: usize, error: Option<&str>, saved: &[String]) -> String {
    match (saved, failed) {
        ([], 0) => "Nothing saved".to_string(),
        ([name], 0) => format!("Saved {name}"),
        (_, 0) => format!("Saved {} files", saved.len()),
        ([], _) => error.unwrap_or("Nothing saved").to_string(),
        _ => format!("Saved {}, {failed} failed", saved.len()),
    }
}

/// The name a result gets when it is moved to its place: `pattern` with `{name}` replaced by the
/// stem. A pattern that could name another folder is not used.
pub fn patterned(name: &str, pattern: &str) -> String {
    let usable = pattern.contains("{name}")
        && pattern.chars().count() <= 100
        && !pattern.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c));
    if !usable {
        return name.to_string();
    }
    let (stem, ext) = match extension(name) {
        Some(ext) => name.split_at(name.len() - ext.len() - 1),
        None => (name, ""),
    };
    format!("{}{ext}", pattern.replace("{name}", stem))
}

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

/// One option of the Settings tab, as `whirl-convert settings` lists it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Setting {
    pub key: String,
    pub group: String,
    pub label: String,
    #[serde(flatten)]
    pub input: SettingInput,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SettingInput {
    /// (stored value, shown text)
    Choice {
        choices: Vec<(String, String)>,
        default: String,
    },
    Number {
        min: i64,
        max: i64,
        default: i64,
    },
    Toggle {
        default: bool,
    },
    Text {
        max: usize,
        default: String,
    },
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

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
        let extensions = ["png".to_string(), "jpg".to_string(), "png".to_string()];
        assert_eq!(
            menu_args(&extensions, 3),
            ["menu", "--count", "3", "--ext", "jpg,png"]
        );
        let op = ConvertOp {
            to: "jpg".to_string(),
            option: Some("small".to_string()),
            join: false,
        };
        let files = [PathBuf::from("--a.png")];
        assert_eq!(
            run_args(&op, &files, Path::new("o")),
            [
                "run", "--to", "jpg", "--option", "small", "--out", "o", "--", "--a.png"
            ]
        );
    }

    #[test]
    fn lines() {
        let line = r#"{"event":"file","source":"a","state":"done","outputs":["b"]}"#;
        assert_eq!(
            parse_line(line),
            Some(Line::File {
                source: "a".to_string(),
                state: "done".to_string(),
                outputs: vec!["b".to_string()],
                error: None,
                note: None,
            })
        );
        let line = r#"{"event":"progress","source":"a","fraction":0.5}"#;
        assert_eq!(
            parse_line(line),
            Some(Line::Progress {
                source: "a".to_string(),
                fraction: 0.5,
            })
        );
        assert_eq!(parse_line("warning: something"), None);
    }

    #[test]
    fn summaries() {
        let one = ["a.jpg".to_string()];
        let two = ["a.jpg".to_string(), "b.jpg".to_string()];
        assert_eq!(summary(0, None, &one), "Saved a.jpg");
        assert_eq!(summary(0, None, &two), "Saved 2 files");
        assert_eq!(summary(0, None, &[]), "Nothing saved");
        assert_eq!(summary(1, None, &two), "Saved 2, 1 failed");
        assert_eq!(summary(1, Some("Broken file"), &[]), "Broken file");
    }

    #[test]
    fn name_patterns() {
        assert_eq!(patterned("a.jpg", "{name}"), "a.jpg");
        assert_eq!(patterned("a.tar.gz", "{name} new"), "a new.tar.gz");
        assert_eq!(patterned("a.jpg", r"..\{name}"), "a.jpg");
        assert_eq!(patterned("a.jpg", "fixed"), "a.jpg");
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
