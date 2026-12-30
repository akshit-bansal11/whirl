//! A stand-in yt-dlp for what goes wrong, and, where the test is told of them, the real tools
//! against a local server.

use whirl_core::links::{Container, Sound, menu};

use super::*;
use crate::converter::tests::Temp;

/// A tool that is a batch file. `%TEMP%\..` is the staging folder of a download.
fn fake(dir: &Temp, script: &str) -> Tools {
    let program = dir.file("fake.cmd", format!("@echo off\r\n{script}\r\n").as_bytes());
    Tools {
        ytdlp: program.clone(),
        qjs: program.clone(),
        media: program,
        silent: Duration::from_secs(3),
        _held: None,
    }
}

fn plan() -> Plan {
    Plan {
        video: Some("v".to_owned()),
        audio: None,
        output: Output::Video(Container::Mp4),
        sizes: [None, None],
    }
}

fn downloads(dir: &Temp) -> PathBuf {
    let dest = dir.path().join("downloads");
    fs::create_dir_all(&dest).expect("folder");
    dest
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn download(tools: &Tools, dest: &Path, cancel_after: Option<u64>) -> Outcome {
    let cancelled = AtomicBool::new(false);
    thread::scope(|scope| {
        if let Some(ms) = cancel_after {
            let cancelled = &cancelled;
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(ms));
                cancelled.store(true, Ordering::SeqCst);
            });
        }
        let url = "https://example.com/x";
        fetch(
            tools,
            url,
            "a title",
            &plan(),
            dest,
            &cancelled,
            &mut |_, _| {},
        )
    })
}

const HALF: &str = "echo half> \"%TEMP%\\..\\part.v.mp4.part\"\r\n";

#[test]
fn cancel_ends_every_process_and_leaves_nothing() {
    let dir = Temp::new("video-cancel");
    let tools = fake(&dir, &format!("{HALF}ping -n 60 127.0.0.1 >nul"));
    let dest = downloads(&dir);
    let started = Instant::now();
    let outcome = download(&tools, &dest, Some(1000));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(outcome.said.as_deref(), Some(CANCELLED));
    assert_eq!((outcome.failed, outcome.created.len()), (0, 0));
    assert!(names(&dest).is_empty(), "{:?}", names(&dest));
}

#[test]
fn silence_ends_the_run() {
    let dir = Temp::new("video-silent");
    let tools = fake(&dir, &format!("{HALF}ping -n 60 127.0.0.1 >nul"));
    let dest = downloads(&dir);
    let outcome = download(&tools, &dest, None);
    assert_eq!(outcome.said.as_deref(), Some(STOPPED));
    assert!(names(&dest).is_empty());
}

#[test]
fn a_failure_is_said_in_plain_words() {
    let dir = Temp::new("video-gone");
    let tools = fake(&dir, "echo ERROR: HTTP Error 410: Gone 1>&2\r\nexit /b 1");
    let outcome = download(&tools, &downloads(&dir), None);
    assert_eq!(
        outcome.said.as_deref(),
        Some("The video is gone or not available here")
    );
    assert_eq!(outcome.failed, 1);
}

#[test]
fn a_file_outside_the_staging_folder_is_never_taken() {
    let dir = Temp::new("video-outside");
    let outside = dir.file("part.v.exe", b"not ours");
    let tools = fake(&dir, &format!("echo DONE^|{}", outside.display()));
    let dest = downloads(&dir);
    let outcome = download(&tools, &dest, None);
    assert_eq!(outcome.said.as_deref(), Some(FAILED));
    assert!(outside.exists() && names(&dest).is_empty());
}

#[test]
fn an_answer_that_is_not_a_listing_is_refused() {
    let dir = Temp::new("video-hostile");
    let tools = fake(&dir, "echo {\"formats\":[{\"format_id\":\"--exec\"}]}");
    let cancelled = AtomicBool::new(false);
    assert!(ask(&tools, "https://example.com/x", &cancelled).is_err());
}

#[test]
fn variables_that_steer_python_or_the_tool_are_taken_away() {
    for name in [
        "PYTHONPATH",
        "pythonhome",
        "SSLKEYLOGFILE",
        "YTDLP_X",
        "_MEIPASS2",
    ] {
        assert!(changes_the_tool(name), "{name}");
    }
    for name in ["PATH", "HTTPS_PROXY", "SystemRoot"] {
        assert!(!changes_the_tool(name), "{name}");
    }
}

/// The real tools in `WHIRL_TEST_TOOLS` against the local server at `WHIRL_TEST_SITE`. A local
/// address is passed straight to `ask` and `fetch`: the check that refuses one is where a drag
/// is read, so no build has a way around it.
#[test]
#[ignore = "needs the tools and the local server, which the links job provides"]
fn the_real_tools_against_a_local_server() {
    let var = |name: &str| std::env::var(name).expect("set by the links job");
    let folder = PathBuf::from(var("WHIRL_TEST_TOOLS"));
    let site = var("WHIRL_TEST_SITE");
    let tools = Tools {
        ytdlp: folder.join("yt-dlp.exe"),
        qjs: folder.join("qjs.exe"),
        media: folder.join("whirl-media.exe"),
        silent: SILENT,
        _held: None,
    };
    let dir = Temp::new("video-real");
    let dest = downloads(&dir);
    let cancelled = AtomicBool::new(false);
    let probe = |path: &Path| {
        let out = converter::command(&tools.media)
            .args(["-hide_banner", "-i"])
            .arg(path)
            .output()
            .expect("probe");
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Stream #"))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let get = |url: &str, title: &str, plan: &Plan| {
        let mut seen = 0.0;
        let outcome = fetch(&tools, url, title, plan, &dest, &cancelled, &mut |f, _| {
            assert!(f >= seen, "the bar went back");
            seen = f;
        });
        assert_eq!(outcome.said, None, "{url} {plan:?}");
        let path = outcome.created[0].path.clone();
        println!(
            "{url} {:?} -> {}: {}",
            plan.output,
            path.file_name().unwrap_or_default().to_string_lossy(),
            probe(&path)
        );
        path
    };
    let mut wanted = Vec::new();
    for page in [
        "hls-ts/master.m3u8",
        "hls-fmp4/master.m3u8",
        "dash-h264/index.mpd",
        "dash-vp9/index.mpd",
        "muxed/index.m3u8",
        "direct.mp4",
        "unicode.html",
    ] {
        let url = format!("{site}/{page}");
        let listing = ask(&tools, &url, &cancelled).unwrap_or_else(|why| panic!("{page}: {why}"));
        let (menu, plans) = menu(&listing, "en");
        let title = page.replace('/', " ");
        get(&url, &title, &plans[0]);
        for item in &menu.pages[0].items {
            for group in &item.options {
                // One height of each container, every rate of no sound twice.
                let leaf = group.options.first().unwrap_or(group);
                let Ok(at) = leaf.id.parse::<usize>() else {
                    continue;
                };
                wanted.push(item.id.clone());
                get(&url, &title, &plans[at]);
                if let Some(last) = group.options.last().filter(|_| item.id == "audio") {
                    get(
                        &url,
                        &title,
                        &plans[last.id.parse::<usize>().expect("place")],
                    );
                }
            }
        }
    }
    for kind in ["video", "audio", "subtitles"] {
        assert!(wanted.iter().any(|w| w == kind), "{kind} was never offered");
    }
    // The title outside the code page arrived whole, and names never collide.
    let all = names(&dest);
    assert!(all.iter().any(|n| n.contains("unicode")), "{all:?}");
    assert!(all.iter().any(|n| n.contains("(2)")), "{all:?}");
    assert!(all.iter().all(|n| !n.starts_with(".whirl")), "{all:?}");

    // Each sound format of a streamed list is what it says.
    let listing = ask(&tools, &format!("{site}/dash-vp9/index.mpd"), &cancelled).expect("list");
    for (sound, codec) in [
        (Sound::Mp3, "mp3"),
        (Sound::M4a, "aac"),
        (Sound::Opus, "opus"),
    ] {
        let (_, plans) = menu(&listing, "en");
        let plan = plans
            .iter()
            .find(|p| matches!(p.output, Output::Sound(s, Some(_)) if s == sound))
            .expect("offered");
        let path = get(&format!("{site}/dash-vp9/index.mpd"), "sound", plan);
        assert!(probe(&path).contains(codec), "{sound:?}");
    }

    let live = ask(&tools, &format!("{site}/muxed/live.m3u8"), &cancelled);
    assert_eq!(live, Err(links::LIVE.to_owned()));
    let gone = ask(&tools, &format!("{site}/gone/video"), &cancelled);
    assert_eq!(
        gone,
        Err("The video is gone or not available here".to_owned())
    );

    // Cancel in the middle of a slow file.
    let url = format!("{site}/slow/big.mp4");
    let listing = ask(&tools, &url, &cancelled).expect("list");
    let (_, plans) = menu(&listing, "en");
    let before = names(&dest);
    let stop = AtomicBool::new(false);
    let outcome = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_secs(6));
            stop.store(true, Ordering::SeqCst);
        });
        fetch(
            &tools,
            &url,
            "slow",
            &plans[0],
            &dest,
            &stop,
            &mut |_, _| {},
        )
    });
    assert_eq!(outcome.said.as_deref(), Some(CANCELLED));
    assert_eq!(outcome.leftover, None);
    assert_eq!(names(&dest), before);
}
