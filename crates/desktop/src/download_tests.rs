//! A stand-in yt-dlp and `whirl-media`: a link's download on Linux and macOS, with no network.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use whirl_app::places::Places;
use whirl_app::video::{self, Tools, Wish};
use whirl_core::links::{Container, Output, Plan};

use super::{System, set_places};

fn fake(dir: &Path, name: &str, script: &str) -> PathBuf {
    let path = dir.join(name);
    let text = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{script}\n");
    fs::write(&path, text).expect("script");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("mode");
    // Another test's new process may hold the file open for a moment.
    while Command::new(&path).arg("--probe").status().is_err() {
        std::thread::sleep(Duration::from_millis(10));
    }
    path
}

fn scratch(name: &str) -> PathBuf {
    let name = format!("whirl-link-{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("folder");
    dir
}

#[test]
fn a_link_is_downloaded_by_the_tools() {
    let dir = scratch("fetch");
    set_places(Places {
        config: dir.join("config"),
        data: dir.join("data"),
    });
    // `$TMPDIR/..` is the staging folder of a download.
    let ytdlp = fake(
        &dir,
        "yt-dlp",
        "echo video > \"$TMPDIR/../part.v.mp4\"\n\
         echo \"DONE|$(cd \"$TMPDIR/..\" && pwd -P)/part.v.mp4\"",
    );
    // The result is the last argument.
    let media = fake(
        &dir,
        "whirl-media",
        "for last; do :; done\necho made > \"$last\"",
    );
    let tools = Tools {
        qjs: ytdlp.clone(),
        ytdlp,
        media,
        silent: Duration::from_secs(10),
        held: None,
    };
    let plan = Plan {
        video: Some("v".to_owned()),
        audio: None,
        output: Output::Video(Container::Mp4),
        sizes: [None, None],
    };
    let dest = dir.join("downloads");
    fs::create_dir(&dest).expect("folder");
    let outcome = video::fetch(
        &System,
        &tools,
        &Wish {
            url: "https://example.com/x",
            title: "a title",
            plan: &plan,
            dest: &dest,
        },
        &AtomicBool::new(false),
        &mut |_, _| {},
    );
    assert_eq!((outcome.failed, outcome.said), (0, None));
    let made = fs::read_to_string(dest.join("a title.mp4")).expect("the file");
    assert_eq!(made, "made\n");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_download_that_cannot_be_moved_is_kept() {
    let dir = scratch("stuck");
    set_places(Places {
        config: dir.join("config"),
        data: dir.join("data"),
    });
    let dest = dir.join("downloads");
    fs::create_dir(&dest).expect("folder");
    let ytdlp = fake(
        &dir,
        "yt-dlp",
        "echo video > \"$TMPDIR/../part.v.mp4\"\n\
         echo \"DONE|$(cd \"$TMPDIR/..\" && pwd -P)/part.v.mp4\"",
    );
    // Once the result is made, nothing can be put into the folder any more. The tools get no
    // `PATH`, so the program is named in full.
    let media = fake(
        &dir,
        "whirl-media",
        "for last; do :; done\necho made > \"$last\"\n/bin/chmod a-w \"${last%/*}/..\"",
    );
    let tools = Tools {
        qjs: ytdlp.clone(),
        ytdlp,
        media,
        silent: Duration::from_secs(10),
        held: None,
    };
    let plan = Plan {
        video: Some("v".to_owned()),
        audio: None,
        output: Output::Video(Container::Mp4),
        sizes: [None, None],
    };
    let outcome = video::fetch(
        &System,
        &tools,
        &Wish {
            url: "https://example.com/x",
            title: "a title",
            plan: &plan,
            dest: &dest,
        },
        &AtomicBool::new(false),
        &mut |_, _| {},
    );
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).expect("mode");
    let staging = fs::read_dir(&dest)
        .expect("folder")
        .flatten()
        .next()
        .expect("the staging folder")
        .path();
    let made = fs::read_to_string(staging.join("a title.mp4")).expect("the file");
    assert_eq!(made, "made\n");
    let name = staging.file_name().expect("name").to_string_lossy();
    assert!(
        outcome
            .said
            .is_some_and(|said| said.contains(name.as_ref()))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failure_of_the_tool_is_said_in_plain_words() {
    let dir = scratch("gone");
    let script = "echo ERROR: HTTP Error 410: Gone >&2\nexit 1";
    let ytdlp = fake(&dir, "yt-dlp", script);
    let tools = Tools {
        qjs: ytdlp.clone(),
        media: ytdlp.clone(),
        ytdlp,
        silent: Duration::from_secs(10),
        held: None,
    };
    let said = video::ask(
        &System,
        &tools,
        "https://example.com/x",
        &AtomicBool::new(false),
    );
    assert_eq!(
        said.err().as_deref(),
        Some("The video is gone or not available here")
    );
    let _ = fs::remove_dir_all(dir);
}
