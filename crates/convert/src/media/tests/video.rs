use super::*;

const MPEG4: &[&str] = &["-c:v", "mpeg4", "-c:a", "aac"];
#[cfg(windows)]
const MPEG2: &[&str] = &["-c:v", "mpeg2video", "-c:a", "ac3"];

fn every_target(name: &str, options: &[&str]) {
    let dir = folder();
    let sample = make(dir.path(), name, 2.0, "320x240", options);
    let bench = Bench::new(&[(name, &sample)]);
    for (to, video, sound) in [
        ("mp4", "", ""),
        ("mkv", "", ""),
        ("mov", "", ""),
        ("webm", "vp9", "opus"),
        ("avi", "", ""),
        ("gif", "gif", ""),
        ("mp3", "", "mp3"),
        ("m4a", "", "aac"),
        ("wav", "", "pcm_s16le"),
    ] {
        // Linux offers no MP4 or MOV: there is no H.264 encoder.
        if cfg!(target_os = "linux") && matches!(to, "mp4" | "mov") {
            continue;
        }
        // An MP4 is made an MP4 again only with a codec named.
        let option = (to == "mp4" && name.ends_with(".mp4")).then_some("h264");
        let info = look(&one(&bench, to, option));
        let (got_video, got_sound) = codecs(&info);
        close(&info, 2.0);
        if !video.is_empty() {
            assert!(
                got_video == video || (video == "vp9" && got_video == "vp8"),
                "{name} to {to}: picture {got_video}"
            );
        }
        if !sound.is_empty() {
            assert_eq!(got_sound, [sound], "{name} to {to}");
        }
        if matches!(to, "mp4" | "mkv" | "mov" | "webm" | "avi" | "gif") {
            let v = info.video().unwrap_or_else(|| {
                let out = one(&bench, to, None);
                let out = out.to_str().expect("path");
                panic!("{name} to {to}: {}", ffmpeg(&["-i", out]).1)
            });
            assert_eq!((v.width, v.height), (320, 240), "{name} to {to}");
        }
    }
    one(&bench, "webp", None);
    one(&bench, "audio", None);
}

macro_rules! reads {
    ($($(#[$only:meta])* $test:ident: $name:literal, $options:expr;)*) => {
        $(#[test]
        $(#[$only])*
        fn $test() {
            every_target($name, $options);
        })*
    };
}

reads! {
    from_mp4: "a.mp4", MPEG4;
    from_m4v: "a.m4v", &["-c:v", "mpeg4", "-c:a", "aac", "-f", "mp4"];
    from_mov: "a.mov", MPEG4;
    from_mkv: "a.mkv", MPEG4;
    #[cfg(windows)]
    from_webm: "a.webm", &["-c:v", "libvpx-vp9", "-c:a", "libopus"];
    from_avi: "a.avi", &["-c:v", "mpeg4", "-c:a", "libmp3lame"];
    from_wmv: "a.wmv", &["-c:v", "mpeg4", "-c:a", "libmp3lame", "-f", "asf"];
    #[cfg(windows)]
    from_flv: "a.flv", &["-c:v", "h264_mf", "-c:a", "aac"];
    #[cfg(windows)]
    from_mpeg: "a.mpeg", &["-c:v", "mpeg2video", "-c:a", "ac3", "-f", "vob"];
    #[cfg(windows)]
    from_mpg: "a.mpg", &["-c:v", "mpeg2video", "-c:a", "ac3", "-f", "vob"];
    #[cfg(windows)]
    from_ts: "a.ts", MPEG2;
    #[cfg(windows)]
    from_m2ts: "a.m2ts", &["-c:v", "mpeg2video", "-c:a", "ac3", "-f", "mpegts"];
    from_3gp: "a.3gp", &["-c:v", "mpeg4", "-c:a", "aac", "-f", "3gp"];
    #[cfg(windows)]
    from_vob: "a.vob", MPEG2;
    #[cfg(windows)]
    from_mxf: "a.mxf", &["-c:v", "mpeg2video", "-c:a", "pcm_s16le"];
}

#[cfg(target_os = "macos")]
#[test]
fn h264_by_videotoolbox() {
    let dir = folder();
    let sample = make(dir.path(), "a.avi", 2.0, "320x240", MPEG4);
    let bench = Bench::new(&[("a.avi", &sample)]);
    assert_eq!(codecs(&look(&one(&bench, "mp4", Some("h264")))).0, "h264");
    assert_eq!(codecs(&look(&one(&bench, "mp4", Some("hevc")))).0, "hevc");
}

#[cfg(target_os = "linux")]
#[test]
fn what_linux_cannot_make_is_refused_by_name() {
    let dir = folder();
    let sample = make(dir.path(), "a.avi", 1.0, "160x120", MPEG4);
    let bench = Bench::new(&[("a.avi", &sample)]);
    for to in ["mp4", "mov", "share"] {
        let error = bench.run(to, None).expect_err(to);
        assert!(
            error.0.contains("Linux") || error.0.contains("Add-ons"),
            "{}",
            error.0
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn edits_of_an_mp4_are_made_as_mkv_with_vp9() {
    let dir = folder();
    let sample = make(dir.path(), "a.mp4", 4.0, "1280x720", MPEG4);
    let bench = Bench::new(&[("a.mp4", &sample)]);
    for (to, option, seconds) in [
        ("compress", "strong", 4.0),
        ("resize", "480", 4.0),
        ("speed", "2", 2.0),
    ] {
        let out = one(&bench, to, Some(option));
        assert_eq!(
            out.extension().and_then(|e| e.to_str()),
            Some("mkv"),
            "{to}"
        );
        let info = look(&out);
        assert_eq!(codecs(&info).0, "vp9", "{to}");
        close(&info, seconds);
    }
}

#[cfg(not(windows))]
#[test]
fn pictures_are_taken_into_their_folder() {
    let dir = folder();
    let sample = make(dir.path(), "a.mkv", 3.0, "160x120", MPEG4);
    let bench = Bench::new(&[("a.mkv", &sample)]);
    let frames = one(&bench, "frames", Some("second"));
    assert!(std::fs::read_dir(frames).expect("frames").count() >= 3);
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn h264_by_windows_and_copied_after() {
    let dir = folder();
    // RGB keeps the odd sides; most encoders would round them.
    let path = dir.path().join("a.avi");
    let (ok, log) = ffmpeg(&[
        "-filter_complex",
        "testsrc2=s=321x241:d=2,format=rgb24[v]",
        "-map",
        "[v]",
        "-c:v",
        "png",
        path.to_str().expect("path"),
    ]);
    assert!(ok, "{log}");
    let sample = std::fs::read(path).expect("sample");
    let bench = Bench::new(&[("a.avi", &sample)]);
    let made = one(&bench, "mp4", Some("h264"));
    let info = look(&made);
    assert_eq!(codecs(&info).0, "h264");
    let v = info.video().expect("picture");
    assert_eq!((v.width, v.height), (322, 242), "odd sides are padded");
    let again = Bench::new(&[("b.mp4", &std::fs::read(made).expect("mp4"))]);
    assert_eq!(codecs(&look(&one(&again, "mkv", None))).0, "h264");
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn tools() {
    let dir = folder();
    let sample = make(
        dir.path(),
        "a.mkv",
        4.0,
        "1280x720",
        &["-c:v", "mpeg4", "-q:v", "1", "-c:a", "flac"],
    );
    let mut bench = Bench::new(&[("a.mkv", &sample)]);
    for level in ["light", "medium", "strong"] {
        let out = one(&bench, "compress", Some(level));
        assert!(std::fs::metadata(&out).expect("size").len() < sample.len() as u64);
        close(&look(&out), 4.0);
    }
    for (height, width) in [("720", 1280), ("480", 854)] {
        let info = look(&one(&bench, "resize", Some(height)));
        let v = info.video().expect("picture");
        assert_eq!((v.width, v.height.to_string()), (width, height.into()));
    }
    let muted = look(&one(&bench, "mute", None));
    assert_eq!(muted.audio().count(), 0);
    close(&look(&one(&bench, "speed", Some("2"))), 2.0);
    let frames = one(&bench, "frames", Some("second"));
    assert!(std::fs::read_dir(frames).expect("frames").count() >= 4);
    bench.values.insert("media.discord_mb".into(), 1.into());
    for target in ["discord", "email"] {
        let out = one(&bench, "share", Some(target));
        let limit = if target == "discord" { 1 } else { 18 };
        assert!(std::fs::metadata(&out).expect("size").len() <= limit * 1_000_000);
        close(&look(&out), 4.0);
    }
}

/// Rotate and Flip make new pixels: every player shows the same picture, whatever it does
/// with a stored turn or with pixels that are not square.
#[test]
fn rotate_and_flip_make_upright_square_pixels() {
    // The corners, in the order top left, top right, bottom left, bottom right.
    const COLOURS: [[bool; 3]; 4] = [
        [true, false, false],
        [false, true, false],
        [false, false, true],
        [true, true, false],
    ];
    // For each place of the result, the corner of the picture it shows.
    const LEFT: [usize; 4] = [1, 3, 0, 2];
    const CHOICES: [(&str, &str, [usize; 4], bool); 6] = [
        ("rotate", "l90", LEFT, true),
        ("rotate", "r90", [2, 0, 3, 1], true),
        ("rotate", "l180", [3, 2, 1, 0], false),
        ("rotate", "r180", [3, 2, 1, 0], false),
        ("flip", "h", [1, 0, 3, 2], false),
        ("flip", "v", [2, 3, 0, 1], false),
    ];
    let dir = folder();
    let text = |p: &Path| p.to_str().expect("path").to_owned();
    for (name, width, height, sar, stored) in [
        ("land.mp4", 320, 240, (1, 1), false),
        ("port.mp4", 240, 320, (1, 1), false),
        ("wide.mp4", 320, 240, (4, 3), false),
        ("turned.mp4", 320, 240, (1, 1), true),
        ("both.mp4", 320, 240, (4, 3), true),
    ] {
        let (w, h) = (width / 2, height / 2);
        let graph = format!(
            "color=red:s={w}x{h}:r=25:d=1[a];color=lime:s={w}x{h}:r=25:d=1[b];\
             color=blue:s={w}x{h}:r=25:d=1[c];color=yellow:s={w}x{h}:r=25:d=1[d];\
             [a][b]hstack[top];[c][d]hstack[low];[top][low]vstack,setsar={}/{}[v]",
            sar.0, sar.1
        );
        let plain = dir.path().join(format!("plain-{name}"));
        let (ok, log) = ffmpeg(&[
            "-filter_complex",
            &graph,
            "-map",
            "[v]",
            "-c:v",
            "mpeg4",
            "-q:v",
            "2",
            &text(&plain),
        ]);
        assert!(ok, "{name}: {log}");
        let source = if stored {
            let path = dir.path().join(name);
            let (ok, log) = ffmpeg(&[
                "-display_rotation",
                "90",
                "-i",
                &text(&plain),
                "-c",
                "copy",
                &text(&path),
            ]);
            assert!(ok, "{name}: {log}");
            assert_eq!(look(&path).rotation, 90, "{name}");
            path
        } else {
            plain
        };
        let bench = Bench::new(&[(name, &std::fs::read(source).expect("sample"))]);
        for (tool, option, shows, quarter) in CHOICES {
            let what = format!("{name} {tool} {option}");
            let out = one(&bench, tool, Some(option));
            let info = look(&out);
            assert_eq!(info.rotation, 0, "{what}");
            let (_, log) = ffmpeg(&[
                "-i",
                &text(&out),
                "-c",
                "copy",
                "-t",
                "0",
                "-f",
                "null",
                "-",
            ]);
            assert!(
                !log.contains("SAR ") || log.contains("SAR 1:1 "),
                "{what}: {log}"
            );

            // What the source shows: its stored turn, then the chosen one.
            let (mut w, mut h) = (width, height);
            let (mut num, mut den) = sar;
            for turned in [stored, quarter] {
                if turned {
                    (w, h, num, den) = (h, w, den, num);
                }
            }
            let even = |side: u32, up: u32, down: u32| (side * up).div_ceil(down * 2) * 2;
            let size = if num >= den {
                (even(w, num, den), h)
            } else {
                (w, even(h, den, num))
            };
            let v = info.video().expect("picture");
            assert_eq!((v.width, v.height), size, "{what}");

            let raw = dir.path().join(format!("{name}-{tool}-{option}.raw"));
            let (ok, log) = ffmpeg(&[
                "-i",
                &text(&out),
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                &text(&raw),
            ]);
            assert!(ok, "{what}: {log}");
            let pixels = std::fs::read(raw).expect("frame");
            let (w, h) = (size.0 as usize, size.1 as usize);
            let at = |x: usize, y: usize| {
                let p = (y * w + x) * 3;
                [pixels[p] > 128, pixels[p + 1] > 128, pixels[p + 2] > 128]
            };
            let got = [
                at(w / 8, h / 8),
                at(w * 7 / 8, h / 8),
                at(w / 8, h * 7 / 8),
                at(w * 7 / 8, h * 7 / 8),
            ];
            let base = if stored { LEFT } else { [0, 1, 2, 3] };
            assert_eq!(got, shows.map(|i| COLOURS[base[i]]), "{what}");
        }
    }
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn joins_in_the_order_asked() {
    let dir = folder();
    let long = make(dir.path(), "b.mp4", 3.0, "320x240", MPEG4);
    let silent = {
        let path = dir.path().join("a.mkv");
        let (ok, log) = ffmpeg(&[
            "-filter_complex",
            "testsrc2=s=160x120:d=1[v]",
            "-map",
            "[v]",
            "-c:v",
            "mpeg4",
            path.to_str().expect("path"),
        ]);
        assert!(ok, "{log}");
        std::fs::read(path).expect("sample")
    };
    let bench = Bench::new(&[("b.mp4", &long), ("a.mkv", &silent)]);
    let info = look(&one(&bench, "join", Some("name")));
    close(&info, 4.0);
    let v = info.video().expect("picture");
    assert_eq!((v.width, v.height), (160, 120), "the first by name leads");
    assert_eq!(info.audio().count(), 1);
}

#[test]
fn keeps_tracks_and_takes_subtitles_out() {
    let dir = folder();
    let srt = dir.path().join("s.srt");
    std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:01,000\nHello\n").expect("srt");
    let path = dir.path().join("a.mkv");
    let (ok, log) = ffmpeg(&[
        "-i",
        srt.to_str().expect("path"),
        "-filter_complex",
        "testsrc2=s=160x120:d=2[v];sine=d=2[a];sine=f=800:d=2[b]",
        "-map",
        "[v]",
        "-map",
        "[a]",
        "-map",
        "[b]",
        "-map",
        "0",
        "-c:v",
        "mpeg4",
        "-c:a",
        "aac",
        "-metadata",
        "title=Kept",
        path.to_str().expect("path"),
    ]);
    assert!(ok, "{log}");
    let bench = Bench::new(&[("a.mkv", &std::fs::read(path).expect("sample"))]);
    // FFmpeg wrote the sample's subtitles as ASS, and MKV to MKV copies them.
    let (to, subtitles) = if cfg!(target_os = "linux") {
        ("mkv", "ass")
    } else {
        ("mp4", "mov_text")
    };
    let info = look(&one(&bench, to, None));
    assert_eq!(info.audio().count(), 2);
    assert_eq!(
        info.subtitles()
            .map(|s| s.codec.as_str())
            .collect::<Vec<_>>(),
        [subtitles]
    );
    let text = std::fs::read_to_string(one(&bench, "subtitles", None)).expect("srt");
    assert!(text.contains("Hello"));
    assert_eq!(look(&one(&bench, "audio", None)).audio().count(), 2);
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn odd_names_are_only_names() {
    let dir = folder();
    let sample = make(dir.path(), "a.mp4", 1.0, "160x120", MPEG4);
    for name in ["-i %d 100%.mp4", "-y.mp4", "caf\u{e9} \u{65e5} [1] 'q'.mp4"] {
        let bench = Bench::new(&[(name, &sample)]);
        one(&bench, "mkv", None);
        one(&bench, "frames", Some("second"));
    }
}

#[test]
fn broken_files_leave_nothing() {
    let dir = folder();
    let whole = make(dir.path(), "a.mp4", 1.0, "160x120", MPEG4);
    let noise: Vec<u8> = (0..4096u32).map(|n| (n * 7919 % 251) as u8).collect();
    for bytes in [
        &[][..],
        &noise,
        &whole[..whole.len() / 3],
        b"ffconcat version 1.0\nfile 'x'\n",
    ] {
        let bench = Bench::new(&[("bad.mp4", bytes)]);
        for to in ["mp4", "mp3", "gif", "compress", "frames"] {
            let option = (to == "frames").then_some("second");
            assert!(bench.run(to, option).is_err(), "{to} of a broken file");
        }
        assert_eq!(std::fs::read_dir(&bench.out).expect("out").count(), 0);
    }
}

#[test]
fn scripts_and_playlists_named_as_videos_are_refused() {
    let dir = folder();
    make(dir.path(), "other.mp4", 1.0, "160x120", MPEG4);
    let other = dir.path().join("other.mp4");
    let other = other.to_str().expect("path").replace('\\', "/");
    for text in [
        format!("ffconcat version 1.0\nfile '{other}'\n"),
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nfile:{other}\n#EXT-X-ENDLIST\n"),
        format!(
            "v=0\no=- 0 0 IN IP4 127.0.0.1\ns={other}\nc=IN IP4 127.0.0.1\nt=0 0\nm=video 5004 RTP/AVP 96\n"
        ),
    ] {
        let bench = Bench::new(&[("bad.mp4", text.as_bytes())]);
        assert!(bench.run("mkv", None).is_err(), "{text}");
        assert_eq!(std::fs::read_dir(&bench.out).expect("out").count(), 0);
    }
}

/// Makes every track of a MOV point at another file, as an old "alias" reference does.
fn point_elsewhere(data: &[u8], alias: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    while rest.len() >= 8 {
        let size = u32::from_be_bytes(rest[..4].try_into().expect("size")) as usize;
        assert!((8..=rest.len()).contains(&size), "a plain box");
        let (one, after) = rest.split_at(size);
        let name = &one[4..8];
        let body = match name {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"dinf" => {
                point_elsewhere(&one[8..], alias)
            }
            // Version, flags and a count of one, then the entry.
            b"dref" => [&[0, 0, 0, 0, 0, 0, 0, 1][..], alias].concat(),
            _ => one[8..].to_vec(),
        };
        out.extend((body.len() as u32 + 8).to_be_bytes());
        out.extend(name);
        out.extend(body);
        rest = after;
    }
    out
}

#[test]
fn an_external_reference_in_a_mov_is_not_followed() {
    let dir = folder();
    let sample = make(dir.path(), "a.mov", 1.0, "160x120", MPEG4);
    make(dir.path(), "other.mov", 3.0, "64x48", MPEG4);
    let other = dir.path().join("other.mov");
    let other = other.to_str().expect("path").as_bytes();
    // Fixed fields, then record 2 (a full path) and the end record.
    let mut body = vec![0u8; 150];
    body.extend([0, 2]);
    body.extend((other.len() as u16).to_be_bytes());
    body.extend(other);
    body.resize(body.len() + other.len() % 2, 0);
    body.extend([0xff, 0xff, 0, 0]);
    let mut alias = (body.len() as u32 + 12).to_be_bytes().to_vec();
    alias.extend(b"alis\0\0\0\0");
    alias.extend(body);
    let pointing = point_elsewhere(&sample, &alias);

    let path = dir.path().join("p.mov");
    std::fs::write(&path, &pointing).expect("sample");
    let (_, log) = ffmpeg(&["-i", path.to_str().expect("path")]);
    assert!(log.contains("Skipped opening external track"), "{log}");
    let bench = Bench::new(&[("p.mov", &pointing)]);
    // The track is left unread, so there is no picture to convert.
    assert!(bench.run("mkv", None).is_err());
    assert_eq!(std::fs::read_dir(&bench.out).expect("out").count(), 0);
}

#[test]
fn a_percent_name_is_one_file_not_a_series() {
    let dir = folder();
    let short = make(dir.path(), "s.mp4", 1.0, "160x120", MPEG4);
    let long = make(dir.path(), "l.mp4", 3.0, "160x120", MPEG4);
    let bench = Bench::new(&[("a%03d.mp4", &short)]);
    let beside = bench.inputs[0].parent().expect("folder");
    for name in ["a000.mp4", "a001.mp4"] {
        std::fs::write(beside.join(name), &long).expect("sibling");
    }
    close(&look(&one(&bench, "mkv", None)), 1.0);
}

#[test]
fn cancel_stops_and_leaves_nothing() {
    let dir = folder();
    make(dir.path(), "a.mp4", 60.0, "640x480", MPEG4);
    let inputs = [dir.path().join("a.mp4")];
    let out = folder();
    let cancel = AtomicBool::new(false);
    let report = |_| cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let ctx = Ctx {
        out: out.path(),
        limits: LIMITS,
        cancel: &cancel,
        report: &report,
        alive: &|| {},
        beaten: &Default::default(),
        note: &|_| {},
    };
    let values = Map::<String, Value>::new();
    let job = Job {
        to: "webm",
        option: None,
        inputs: &inputs,
        settings: Settings {
            values: &values,
            list: super::super::FAMILY.settings,
        },
    };
    let error = super::super::run(&job, &ctx).expect_err("cancelled");
    assert_eq!(error.0, "Conversion cancelled");
    assert_eq!(std::fs::read_dir(out.path()).expect("out").count(), 0);
}

/// Whether the wheel would be told that the source looks incomplete.
fn incomplete(name: &str, bytes: &[u8], to: &str) -> bool {
    let bench = Bench::new(&[(name, bytes)]);
    let lines = std::cell::RefCell::new(Vec::new());
    crate::run(to, None, &bench.inputs, &bench.out, &Map::new(), &|line| {
        lines.borrow_mut().push(line)
    })
    .unwrap_or_else(|e| panic!("{to} of {name}: {}", e.0));
    let lines = lines.into_inner();
    assert!(std::fs::read_dir(&bench.out).expect("out").count() > 0);
    lines.iter().any(|l| l.contains("looks incomplete"))
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn a_half_downloaded_source_is_said_to_be_one() {
    let dir = folder();
    let mkv = make(dir.path(), "a.mkv", 30.0, "160x120", MPEG4);
    let ts = make(dir.path(), "a.ts", 30.0, "160x120", MPEG2);
    for to in ["mp4", "mp3", "gif", "webp"] {
        assert!(!incomplete("a.mkv", &mkv, to), "whole MKV to {to}");
        assert!(
            incomplete("a.mkv", &mkv[..mkv.len() / 2], to),
            "cut MKV to {to}"
        );
    }
    // A TS says nothing about its whole length, so a cut one is just shorter.
    assert!(!incomplete("a.ts", &ts, "mp4"));
    assert!(!incomplete("a.ts", &ts[..ts.len() / 2 / 188 * 188], "mp4"));
}

#[test]
fn a_sound_file_is_not_called_incomplete_by_mistake() {
    let dir = folder();
    let flac = make(dir.path(), "a.flac", 30.0, "", &["-c:a", "flac"]);
    assert!(!incomplete("a.flac", &flac, "mp3"));
    assert!(incomplete("a.flac", &flac[..flac.len() / 2], "mp3"));
    // Without its header an MP3 of changing bit rate only lets its length be guessed.
    let path = dir.path().join("v.mp3");
    let (ok, log) = ffmpeg(&[
        "-filter_complex",
        "sine=d=15,volume=0[x];sine=f=3000:d=15[y];[x][y]concat=v=0:a=1[a]",
        "-map",
        "[a]",
        "-c:a",
        "libmp3lame",
        "-q:a",
        "4",
        "-write_xing",
        "0",
        path.to_str().expect("path"),
    ]);
    assert!(ok, "{log}");
    let mp3 = std::fs::read(path).expect("sample");
    for to in ["wav", "aac"] {
        assert!(!incomplete("v.mp3", &mp3, to), "{to}");
    }
}

/// The watchdog ends a run that shows no progress. While the colours of a GIF are counted,
/// the count of pictures read must rise, not stand until the end.
#[test]
fn counting_the_colours_of_a_gif_shows_progress() {
    let dir = folder();
    make(dir.path(), "a.mkv", 4.0, "160x120", MPEG4);
    let source = format!("file:{}", dir.path().join("a.mkv").display());
    let palette = dir.path().join("p.png");
    let mut all = Vec::new();
    super::super::video::palette_pass(&mut all, "[0:v]null", palette.as_os_str());
    let exe = std::env::current_exe()
        .expect("test program")
        .with_file_name(format!("whirl-media{}", std::env::consts::EXE_SUFFIX));
    // Read no faster than it plays, so that the run takes long enough to report often.
    let mut run = Command::new(exe)
        .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .args(["-progress", "pipe:1", "-re", "-i"])
        .arg(&source)
        .args(&all)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("whirl-media");
    // When each rise of the count arrived.
    let mut seen = Default::default();
    let mut rises = Vec::new();
    for line in BufReader::new(run.stdout.take().expect("pipe")).lines() {
        let line = line.expect("line");
        if line.starts_with("frame=") && crate::contract::advanced(&mut seen, &line) {
            rises.push(std::time::Instant::now());
        }
    }
    assert!(run.wait().expect("end").success());
    // Not all at the end: the third came while most of the four seconds were still to read.
    assert!(rises.len() > 3, "{}", rises.len());
    assert!(
        rises[2].elapsed().as_secs_f64() > 2.0,
        "{:?}",
        rises[2].elapsed()
    );
    assert!(palette.metadata().is_ok_and(|m| m.len() > 0));
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn every_frame_of_a_long_video_is_refused() {
    let dir = folder();
    // 20,025 pictures; the second copy does not say how long it is.
    for (name, options) in [("a.mkv", &[][..]), ("b.mkv", &["-live", "1"][..])] {
        let path = dir.path().join(name);
        let mut args = vec![
            "-filter_complex",
            "color=s=16x16:r=25:d=801[v]",
            "-map",
            "[v]",
            "-c:v",
            "mpeg4",
        ];
        args.extend(options);
        args.push(path.to_str().expect("path"));
        let (ok, log) = ffmpeg(&args);
        assert!(ok, "{log}");
        assert_eq!(look(&path).duration > 0.0, options.is_empty(), "{name}");
        let bench = Bench::new(&[(name, &std::fs::read(&path).expect("sample"))]);
        let error = bench.run("frames", Some("all")).expect_err(name);
        assert!(error.0.contains("20,000"), "{}", error.0);
        assert_eq!(std::fs::read_dir(&bench.out).expect("out").count(), 0);
    }
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
/// whirl.exe gives the converter and its encoders 2 GB at the least.
#[test]
fn four_k_stays_under_the_memory_limit() {
    let dir = folder();
    make(dir.path(), "a.mp4", 3.0, "3840x2160", MPEG4);
    let source = format!("file:{}", dir.path().join("a.mp4").display());
    for codec in ["vp9", "h264"] {
        let encoder = super::super::video::encoder(codec, 20_000_000, false).expect("encoder");
        let mut args = vec!["-benchmark", "-i", &source, "-vf", "format=yuv420p"];
        args.extend(encoder.iter().map(|a| a.to_str().expect("text")));
        args.extend(["-c:a", "aac", "-f", "null", "-"]);
        let (ok, log) = ffmpeg(&args);
        assert!(ok, "{codec}: {log}");
        let peak: u64 = log
            .split_once("maxrss=")
            .and_then(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|kib| kib.parse().ok())
            .unwrap_or_else(|| panic!("no maxrss: {log}"));
        println!("MEMORY 4K to {codec}: {} MB", peak / 1024);
        // The rest is for the converter itself.
        assert!(peak < 1_536 * 1024, "{codec}: {peak} KiB");
    }
}

// Needs the H.264 encoder of Media Foundation.
#[cfg(windows)]
#[test]
fn ten_seconds_of_1080p() {
    let dir = folder();
    let sample = make(dir.path(), "a.mp4", 10.0, "1920x1080", MPEG4);
    let bench = Bench::new(&[("a.mp4", &sample)]);
    for (to, option) in [("mp4", Some("h264")), ("webm", None), ("mkv", None)] {
        let start = std::time::Instant::now();
        one(&bench, to, option);
        println!(
            "TIME 10 s 1080p to {to}: {:.1} s",
            start.elapsed().as_secs_f32()
        );
    }
}
