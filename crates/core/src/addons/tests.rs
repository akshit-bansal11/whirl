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

#[test]
fn a_library_nobody_put_there_stops_the_add_ons() {
    let dir = tempfile::tempdir().expect("folder");
    fs::write(dir.path().join("a.bin"), b"x").expect("file");
    fs::write(dir.path().join(format!("libx.so.8{PART}")), b"x").expect("half");
    assert_eq!(stray(dir.path(), LIST), None);
    fs::write(dir.path().join("libc.so.6"), b"x").expect("stranger");
    let why = stray(dir.path(), LIST).expect("refused");
    assert!(why.contains("libc.so.6"), "{why}");
    // The library of the H.264 add-on is one of its own.
    let own = tempfile::tempdir().expect("folder");
    fs::write(own.path().join("libopenh264.so.8"), b"x").expect("file");
    assert_eq!(stray(own.path(), LINUX), None);
}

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
    let script = include_str!("../../../../installer/whirl.nsi");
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
fn the_lists_of_linux_and_macos_are_safe_to_download_from() {
    let all = [LINUX, MAC].into_iter();
    for (list, addon) in all.flat_map(|l| l.iter().map(move |a| (l, a))) {
        if let Some(needed) = addon.needs {
            assert!(find(list, needed).is_some(), "{needed} is not listed");
        }
        for download in addon.files {
            let url = match download.source {
                Source::Pinned { url, .. } => url,
                Source::Latest { releases, .. } => releases,
            };
            let host = url
                .strip_prefix("https://")
                .and_then(|u| u.split('/').next());
            assert!(host.is_some_and(|h| HOSTS.contains(&h)), "{url}");
        }
        for name in addon.names() {
            assert!(!name.contains(['/', '\\', ':']), "{name}");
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
