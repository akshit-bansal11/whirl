//! The add-ons: optional tools the person can download. The one list of them, with every address
//! and checksum, and what of each is in the folder. The download itself is in the converter.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Whether the Add-ons page can be reached. Off until a feature uses what it downloads.
pub const PAGE: bool = false;

/// The only hosts anything is downloaded from, also after a redirect. The last two are where
/// GitHub keeps the files of its releases.
pub const HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Every add-on Whirl offers.
pub const ADDONS: &[AddOn] = &[];

/// The end of a file that is still being downloaded.
pub const PART: &str = ".whirl-part";
/// The end of the record of an installed add-on, after its id.
pub const RECORD: &str = ".addon.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Upscaling,
    Video,
    /// What others need. Not a row of its own: it comes with the first and goes with the last.
    Shared,
}

pub struct AddOn {
    pub id: &'static str,
    pub group: Group,
    pub name: &'static str,
    /// One line of help.
    pub help: &'static str,
    /// Licence and whom to credit.
    pub credit: &'static str,
    /// The id of a shared add-on this one cannot work without.
    pub needs: Option<&'static str>,
    pub files: &'static [Download],
}

/// One file as it is downloaded.
pub struct Download {
    pub source: Source,
    pub keep: Keep,
}

pub enum Source {
    /// Built in: the address, the exact size and the SHA-256.
    Pinned {
        url: &'static str,
        size: u64,
        sha256: [u8; 32],
    },
    /// The newest of a project's releases, checked against the `SHA2-256SUMS` of that release.
    Latest {
        /// The address of its releases, without `/latest`.
        releases: &'static str,
        asset: &'static str,
        /// The most it may be.
        most: u64,
        /// What it is now, to show before the download.
        about: u64,
    },
}

/// What becomes of a download.
pub enum Keep {
    /// Kept as it is, under this name.
    File(&'static str),
    /// A zip file, of which these members are kept.
    Unzip(&'static [Member]),
}

pub struct Member {
    /// Its path in the zip file.
    pub path: &'static str,
    pub name: &'static str,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// A SHA-256 written in hex. In a constant, anything else does not compile.
pub const fn sha256(hex: &str) -> [u8; 32] {
    const fn digit(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("not a lower case hex digit"),
        }
    }
    let hex = hex.as_bytes();
    assert!(hex.len() == 64, "a SHA-256 has 64 hex digits");
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = digit(hex[2 * i]) * 16 + digit(hex[2 * i + 1]);
        i += 1;
    }
    out
}

/// What the downloader says, one line of JSON each.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Line {
    Progress { done: u64, total: u64 },
    Done,
    Error { message: String },
}

/// What was installed, written last, so that an add-on with a record is a whole one.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The release it came from, for the newest of a project. Else empty.
    pub version: String,
    pub files: Vec<Installed>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub name: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

pub fn find<'a>(list: &'a [AddOn], id: &str) -> Option<&'a AddOn> {
    list.iter().find(|addon| addon.id == id)
}

impl AddOn {
    /// The names of the files it puts in the folder.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        for download in self.files {
            match (&download.keep, &download.source) {
                (Keep::File(name), _) => names.push(*name),
                (Keep::Unzip(members), _) => names.extend(members.iter().map(|m| m.name)),
            }
        }
        names
    }

    /// How much is downloaded for it. Not exact for the newest of a project.
    pub fn size(&self) -> u64 {
        self.files
            .iter()
            .map(|download| match download.source {
                Source::Pinned { size, .. } => size,
                Source::Latest { about, .. } => about,
            })
            .sum()
    }

    /// Whether a newer one can come out.
    pub fn updates(&self) -> bool {
        self.files
            .iter()
            .any(|d| matches!(d.source, Source::Latest { .. }))
    }

    /// What its record must say, as far as that is built in. `None` for a file whose checksum
    /// only the release knows.
    fn expected(&self, name: &str) -> Option<(u64, [u8; 32])> {
        self.files.iter().find_map(|download| match &download.keep {
            Keep::File(file) if *file == name => match download.source {
                Source::Pinned { size, sha256, .. } => Some((size, sha256)),
                Source::Latest { .. } => None,
            },
            Keep::File(_) => None,
            Keep::Unzip(members) => members
                .iter()
                .find(|m| m.name == name)
                .map(|m| (m.size, m.sha256)),
        })
    }

    /// The record of this add-on in `dir`, if it names exactly its files, with the built-in sizes
    /// and checksums where there are any. Reads no file but the record.
    pub fn record(&self, dir: &Path) -> Option<Record> {
        let text = fs::read(record_path(dir, self.id)).ok()?;
        let record: Record = serde_json::from_slice(&text).ok()?;
        let names = self.names();
        let fits = record.files.len() == names.len()
            && names.iter().all(|name| {
                record.files.iter().any(|f| {
                    f.name == *name
                        && self
                            .expected(name)
                            .is_none_or(|built| built == (f.size, f.sha256))
                })
            });
        fits.then_some(record)
    }
}

pub fn record_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{RECORD}"))
}

/// The add-on's version if it and what it needs are all there, with the right sizes. Cheap: the
/// checksums are compared before it is used.
pub fn present(dir: &Path, list: &[AddOn], id: &str) -> Option<String> {
    let addon = find(list, id)?;
    let record = addon.record(dir)?;
    let whole = record.files.iter().all(|file| {
        fs::symlink_metadata(dir.join(&file.name))
            .is_ok_and(|m| m.is_file() && m.len() == file.size)
    });
    let needed = addon
        .needs
        .is_none_or(|id| present(dir, list, id).is_some());
    (whole && needed).then_some(record.version)
}

/// Removes an add-on, and the shared one it needs when nothing installed or in `wanted` needs it.
pub fn remove(dir: &Path, list: &[AddOn], id: &str, wanted: &[&str]) -> std::io::Result<()> {
    let Some(addon) = find(list, id) else {
        return Ok(());
    };
    // The record first: from here on the add-on counts as not installed.
    for name in
        std::iter::once(format!("{id}{RECORD}")).chain(addon.names().into_iter().map(str::to_owned))
    {
        match fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    if let Some(needed) = addon.needs {
        let used = list.iter().any(|other| {
            other.needs == Some(needed)
                && (wanted.contains(&other.id) || record_path(dir, other.id).exists())
        });
        if !used {
            remove(dir, list, needed, wanted)?;
        }
    }
    Ok(())
}

/// Removes what a download that never ended left behind.
pub fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().ends_with(PART) {
            // One that cannot go now goes the next time.
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// `bytes` in megabytes, without the unit.
pub fn megabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000) / 100_000;
    if tenths < 100 {
        format!("{}.{}", tenths / 10, tenths % 10)
    } else {
        ((bytes + 500_000) / 1_000_000).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TEST ENTRIES. No real address, size or checksum.
    const TEST_SUM: [u8; 32] =
        sha256("00000000000000000000000000000000000000000000000000000000000000ff");

    const fn pinned(url: &'static str, name: &'static str) -> Download {
        Download {
            source: Source::Pinned {
                url,
                size: 3,
                sha256: TEST_SUM,
            },
            keep: Keep::File(name),
        }
    }

    const fn entry(
        id: &'static str,
        needs: Option<&'static str>,
        files: &'static [Download],
    ) -> AddOn {
        AddOn {
            id,
            group: Group::Upscaling,
            name: id,
            help: "",
            credit: "",
            needs,
            files,
        }
    }

    const LIST: &[AddOn] = &[
        entry(
            "engine",
            None,
            &[pinned("https://github.com/e", "engine.exe")],
        ),
        entry(
            "a",
            Some("engine"),
            &[pinned("https://github.com/a", "a.bin")],
        ),
        entry(
            "b",
            Some("engine"),
            &[pinned("https://github.com/b", "b.bin")],
        ),
    ];

    fn install(dir: &Path, id: &str) {
        let addon = find(LIST, id).expect("entry");
        let files = addon
            .names()
            .into_iter()
            .map(|name| {
                fs::write(dir.join(name), b"abc").expect("file");
                Installed {
                    name: name.to_owned(),
                    size: 3,
                    sha256: TEST_SUM,
                }
            })
            .collect();
        let record = Record {
            version: String::new(),
            files,
        };
        let text = serde_json::to_vec(&record).expect("json");
        fs::write(record_path(dir, id), text).expect("record");
    }

    #[test]
    fn a_checksum_is_read_from_hex() {
        assert_eq!(TEST_SUM[31], 255);
        assert_eq!(TEST_SUM[0], 0);
    }

    #[test]
    fn the_list_is_safe_to_download_from() {
        let script = include_str!("../../../installer/whirl.nsi");
        let mut ids = Vec::new();
        let mut names = Vec::new();
        for addon in ADDONS {
            assert!(!ids.contains(&addon.id), "{} twice", addon.id);
            ids.push(addon.id);
            if let Some(needed) = addon.needs {
                assert!(find(ADDONS, needed).is_some(), "{needed} is not listed");
            }
            for download in addon.files {
                let url = match download.source {
                    Source::Pinned { url, size, .. } => {
                        assert!(size > 0, "{url}");
                        url
                    }
                    Source::Latest { releases, .. } => releases,
                };
                let host = url
                    .strip_prefix("https://")
                    .and_then(|u| u.split('/').next());
                assert!(host.is_some_and(|h| HOSTS.contains(&h)), "{url}");
            }
            for name in addon.names() {
                assert!(
                    !name.contains(['/', '\\', ':']) && !name.starts_with('.'),
                    "{name}"
                );
                assert!(!names.contains(&name), "{name} twice");
                names.push(name);
                // The uninstaller removes each file by its name.
                assert!(
                    script.contains(&format!("\"$INSTDIR\\addons\\{name}\"")),
                    "whirl.nsi does not remove {name}"
                );
            }
        }
    }

    #[test]
    fn only_a_whole_add_on_is_present() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        install(dir, "a");
        assert_eq!(present(dir, LIST, "a"), None, "without its engine");
        install(dir, "engine");
        assert_eq!(present(dir, LIST, "a"), Some(String::new()));
        fs::write(dir.join("a.bin"), b"ab").expect("cut");
        assert_eq!(present(dir, LIST, "a"), None, "a file cut short");
        fs::write(dir.join("a.bin"), b"abc").expect("back");
        fs::write(
            record_path(dir, "a"),
            br#"{"version":"","files":[{"name":"a.bin","size":3,"sha256":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]}"#,
        )
        .expect("record");
        assert_eq!(
            present(dir, LIST, "a"),
            None,
            "a record of another checksum"
        );
    }

    #[test]
    fn the_engine_goes_with_the_last_model() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        for id in ["engine", "a", "b"] {
            install(dir, id);
        }
        remove(dir, LIST, "a", &[]).expect("a");
        assert!(dir.join("engine.exe").exists(), "b still needs it");
        assert!(!dir.join("a.bin").exists());
        remove(dir, LIST, "b", &["a"]).expect("b");
        assert!(dir.join("engine.exe").exists(), "a is waiting for it");
        remove(dir, LIST, "b", &[]).expect("again");
        assert!(!dir.join("engine.exe").exists());
        assert_eq!(fs::read_dir(dir).expect("folder").count(), 0);
    }

    #[test]
    fn leftovers_are_swept_and_nothing_else() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        for name in ["a.bin.whirl-part", "a.bin", "notes.txt"] {
            fs::write(dir.join(name), b"x").expect("file");
        }
        sweep(dir);
        assert!(!dir.join("a.bin.whirl-part").exists());
        assert!(dir.join("a.bin").exists() && dir.join("notes.txt").exists());
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(megabytes(2_400_000), "2.4");
        assert_eq!(megabytes(33_400_000), "33");
        assert_eq!(megabytes(0), "0.0");
    }
}
