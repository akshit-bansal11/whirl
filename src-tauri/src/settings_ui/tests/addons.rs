use super::*;

pub(super) const HANGS: u8 = 0;
pub(super) const WORKS: u8 = 1;
pub(super) const FAILS: u8 = 2;

/// TEST ENTRIES. No real address, size or checksum.
const NONE: [u8; 32] = sha256("0000000000000000000000000000000000000000000000000000000000000000");

macro_rules! test_entry {
    ($id:literal, $group:ident, $name:literal, $size:literal, $needs:expr) => {
        AddOn {
            id: $id,
            group: Group::$group,
            name: $name,
            help: "A line of help, for the tests.",
            credit: "Test licence, test author.",
            needs: $needs,
            files: &[Download {
                source: Source::Pinned {
                    url: "https://github.com/test-only",
                    size: $size,
                    sha256: NONE,
                },
                keep: Keep::File($id),
            }],
        }
    };
}

pub(super) const TEST_LIST: &[AddOn] = &[
    test_entry!("engine", Shared, "Engine", 2_000_000, None),
    test_entry!(
        "photo",
        Upscaling,
        "Photo (Real-ESRGAN)",
        33_400_000,
        Some("engine")
    ),
    test_entry!(
        "anime",
        Upscaling,
        "Drawings and anime",
        9_000_000,
        Some("engine")
    ),
    test_entry!("fast", Upscaling, "Fast", 2_400_000, Some("engine")),
    test_entry!(
        "hifi",
        Upscaling,
        "High Fidelity",
        33_000_000,
        Some("engine")
    ),
    AddOn {
        id: "tools",
        group: Group::Video,
        name: "Download tools",
        help: "A line of help, for the tests.",
        credit: "Test licence, test author.",
        needs: None,
        files: &[Download {
            source: Source::Latest {
                releases: "https://github.com/test-only/releases",
                asset: "test.exe",
                most: 100_000_000,
                about: 26_000_000,
            },
            keep: Keep::File("tools"),
        }],
    },
];

/// Puts files of the right sizes and a record there, as a download of `id` does.
pub(super) fn install(dir: &Path, id: &str) {
    fs::create_dir_all(dir).expect("folder");
    let addon = find(TEST_LIST, id).expect("entry");
    if let Some(needed) = addon.needs {
        install(dir, needed);
    }
    let size = if addon.updates() { 3 } else { addon.size() };
    fs::File::create(dir.join(addon.id))
        .and_then(|f| f.set_len(size))
        .expect("file");
    let record = Record {
        version: if addon.updates() { "2026.01.02" } else { "" }.to_owned(),
        files: vec![Installed {
            name: addon.id.to_owned(),
            size,
            sha256: NONE,
        }],
    };
    let text = serde_json::to_vec(&record).expect("json");
    fs::write(record_path(dir, id), text).expect("record");
}

/// How many controls that can be seen have this text.
fn count(window: HWND, name: &str) -> usize {
    children(window)
        .into_iter()
        .filter(|c| shown(*c) && text(*c) == name)
        .count()
}

fn top_of(window: HWND, name: &str) -> i32 {
    let control = named(window, name).expect(name);
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetWindowRect(control, &mut rect) }.expect("rect");
    rect.top
}

fn add_ons(app: &Arc<Fake>, dpi: Option<u32>) -> HWND {
    let window = open(app, dpi);
    click(window, "Add-ons");
    until("the page", || {
        named(window, "Download Photo (Real-ESRGAN)").is_some()
            || named(window, "Remove Photo (Real-ESRGAN)").is_some()
    });
    window
}

#[test]
fn the_add_ons_page_can_be_hidden() {
    let _serial = serial();
    let app = fake("hidden");
    app.addons.store(false, Ordering::SeqCst);
    let window = open(&app, None);
    assert!(named(window, "Converter").is_some());
    assert!(named(window, "Add-ons").is_none());
    general(window);
    assert!(named(window, "Whirl goes online only for this.").is_some());
    let _ = super::super::close();
}

#[test]
fn add_ons_are_downloaded_one_after_the_other_and_removed() {
    let _serial = serial();
    let app = fake("addons");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    let window = add_ons(&app, None);
    assert!(lock(&app.downloads).is_empty(), "nothing before a button");
    assert_eq!(unreached(window), Vec::<String>::new(), "Add-ons");
    let pressed = top_of(window, "Download Photo (Real-ESRGAN)");

    click(window, "Download Photo (Real-ESRGAN)");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    click(window, "Download Fast");
    until("the queue", || named(window, "Waiting").is_some());
    assert_eq!(
        top_of(window, "Cancel Photo (Real-ESRGAN)"),
        pressed,
        "it moved"
    );
    click(window, "Cancel Fast");
    until("no more waiting", || named(window, "Waiting").is_none());
    click(window, "Download Fast");
    app.download.store(WORKS, Ordering::SeqCst);
    until("both installed", || count(window, "Installed") == 2);
    assert_eq!(*lock(&app.downloads), ["photo", "fast"]);
    assert_eq!(
        top_of(window, "Remove Photo (Real-ESRGAN)"),
        pressed,
        "it moved"
    );
    until("it to be said", || {
        lock(&window::SAID)
            .iter()
            .any(|said| said.contains("Fast: installed"))
    });

    click(window, "Remove Photo (Real-ESRGAN)");
    until("one left", || count(window, "Installed") == 1);
    assert!(dir.join("engine").exists(), "Fast still needs it");
    click(window, "Remove Fast");
    until("none left", || count(window, "Installed") == 0);
    assert!(!dir.join("engine").exists());

    // An update is offered only where a newer one can come out.
    click(window, "Download Download tools");
    until("the version", || {
        named(window, "Installed, version 2026.01.02").is_some()
    });
    app.download.store(HANGS, Ordering::SeqCst);
    click(window, "Update Download tools");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    click(window, "Cancel Download tools");
    until("the cancel", || {
        named(window, "Installed, version 2026.01.02").is_some()
    });

    app.download.store(FAILS, Ordering::SeqCst);
    click(window, "Download Fast");
    until("the error", || {
        named(
            window,
            "Could not connect. Check the internet connection and try again.",
        )
        .is_some()
    });

    // Closing ends what loads, and waits for it.
    app.download.store(HANGS, Ordering::SeqCst);
    click(window, "Download Fast");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    let before = lock(&app.downloads).len();
    assert!(super::super::close());
    assert_eq!(
        lock(&app.downloads).get(before).map(String::as_str),
        Some("cancelled")
    );
}

#[test]
fn pictures_of_the_add_ons_page() {
    let _serial = serial();
    if std::env::var_os("WHIRL_SHOTS").is_none() {
        return;
    }
    for (width, height) in [(860, 600), (1280, 800)] {
        for dpi in [96, 144] {
            let app = fake("addon-shots");
            app.addons.store(true, Ordering::SeqCst);
            let _ = fs::remove_dir_all(app.dir.join("addons"));
            let window = add_ons(&app, Some(dpi));
            size(window, width, height, dpi);
            sleep(Duration::from_millis(500));
            let percent = dpi * 100 / 96;
            let shot = |name: &str| {
                picture(
                    window,
                    &format!("addons-{name}-{width}x{height}-{percent}.png"),
                );
            };
            shot("none");
            click(window, "Download Photo (Real-ESRGAN)");
            click(window, "Download Drawings and anime");
            until("the queue", || named(window, "Waiting").is_some());
            shot("loading");
            app.download.store(WORKS, Ordering::SeqCst);
            until("installed", || count(window, "Installed") == 2);
            shot("installed");
            app.download.store(FAILS, Ordering::SeqCst);
            click(window, "Download Fast");
            sleep(Duration::from_millis(500));
            shot("error");
            let _ = super::super::close();
        }
    }
    // The entries Whirl really offers.
    for (width, height) in [(860, 600), (1280, 800)] {
        let app = fake("addon-real");
        app.addons.store(true, Ordering::SeqCst);
        app.real.store(true, Ordering::SeqCst);
        let _ = fs::remove_dir_all(app.dir.join("addons"));
        let window = open(&app, Some(96));
        click(window, "Add-ons");
        until("the page", || {
            named(window, "Download Photo and drawings").is_some()
        });
        size(window, width, height, 96);
        sleep(Duration::from_millis(500));
        picture(window, &format!("addons-real-{width}x{height}.png"));
        let _ = super::super::close();
    }
}

#[test]
fn a_stranger_library_is_said_in_the_row() {
    let _serial = serial();
    let app = fake("stray");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    install(&dir, "photo");
    fs::write(dir.join("odd.dll"), b"x").expect("stranger");
    let window = add_ons(&app, None);
    let why = "The add-ons folder holds a file Whirl did not put there: odd.dll. Delete it.";
    // The engine is not a row: only the photo model says it.
    assert_eq!(count(window, why), 1);
    assert!(named(window, "Remove Photo (Real-ESRGAN)").is_some());
    let _ = super::super::close();
}

#[test]
fn an_add_on_in_use_is_neither_removed_nor_updated() {
    let _serial = serial();
    let app = fake("held");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    install(&dir, "photo");
    install(&dir, "tools");
    let window = add_ons(&app, None);
    let used = crate::addons::claim_use(&["photo", "engine", "tools"]).expect("use");
    click(window, "Remove Photo (Real-ESRGAN)");
    until("the refusal", || count(window, crate::addons::IN_USE) == 1);
    assert!(dir.join("photo").exists() && dir.join("engine").exists());
    click(window, "Update Download tools");
    until("the second refusal", || {
        count(window, crate::addons::IN_USE) == 2
    });
    assert!(lock(&app.downloads).is_empty(), "nothing was downloaded");
    drop(used);
    click(window, "Remove Photo (Real-ESRGAN)");
    until("the removal", || !dir.join("photo").exists());
    let _ = super::super::close();
}
