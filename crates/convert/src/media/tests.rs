//! Real conversions with `whirl-media.exe` beside the test program. Samples are made with
//! FFmpeg's own test sources; `Bench` checks that no input changed.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use serde_json::{Map, Value};

use super::ffmpeg::{Info, parse};
use crate::testing::Bench;
use crate::{Ctx, Job, LIMITS, Settings};

/// Runs the encoder directly, to make samples and to look at results.
fn ffmpeg(args: &[&str]) -> (bool, String) {
    let exe = std::env::current_exe()
        .expect("test program")
        .with_file_name(format!("whirl-media{}", std::env::consts::EXE_SUFFIX));
    let out = Command::new(&exe)
        .args(["-hide_banner", "-nostdin", "-y"])
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{} does not run: {e}", exe.display()));
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A sample: `seconds` of a moving test picture and a tone, written as `name` with these options.
fn make(dir: &Path, name: &str, seconds: f64, size: &str, options: &[&str]) -> Vec<u8> {
    let path = dir.join(name);
    let mut args = Vec::new();
    let video = format!("testsrc2=s={size}:r=25:d={seconds}[v]");
    let sound = format!("sine=r=48000:d={seconds}[a]");
    let picture = !size.is_empty();
    let graph = if picture {
        format!("{video};{sound}")
    } else {
        sound
    };
    args.extend(["-filter_complex", &graph]);
    if picture {
        args.extend(["-map", "[v]"]);
    }
    args.extend(["-map", "[a]", "-ac", "2"]);
    args.extend(options);
    args.push(path.to_str().expect("path"));
    let (ok, log) = ffmpeg(&args);
    assert!(ok, "sample {name}: {log}");
    std::fs::read(path).expect("sample")
}

fn look(path: &Path) -> Info {
    let name = format!("file:{}", path.display());
    let (_, log) = ffmpeg(&[
        "-i", &name, "-map", "0", "-c", "copy", "-t", "0", "-f", "null", "-",
    ]);
    parse(&log)
}

fn codecs(info: &Info) -> (String, Vec<String>) {
    (
        info.video().map_or_else(String::new, |v| v.codec.clone()),
        info.audio().map(|a| a.codec.clone()).collect(),
    )
}

fn close(info: &Info, seconds: f64) {
    assert!(
        (info.duration - seconds).abs() < 0.6,
        "duration {} for {seconds}",
        info.duration
    );
}

fn one(bench: &Bench, to: &str, option: Option<&str>) -> PathBuf {
    let outputs = bench
        .run(to, option)
        .unwrap_or_else(|e| panic!("{to} {option:?} of {:?}: {}", bench.inputs, e.0));
    assert_eq!(outputs.len(), 1);
    outputs[0].clone()
}

/// An empty folder that lives as long as the test.
fn folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("folder")
}

mod video;

/// The loudness of the middle half of every second of a file, decoded to mono.
fn levels(path: &Path, to: &Path) -> Vec<f64> {
    let from = format!("file:{}", path.display());
    let (ok, log) = ffmpeg(&[
        "-i",
        &from,
        "-vn",
        "-ac",
        "1",
        "-ar",
        "48000",
        "-c:a",
        "pcm_s16le",
        to.to_str().expect("path"),
    ]);
    assert!(ok, "{log}");
    let bytes = std::fs::read(to).expect("wav");
    let at = bytes.windows(4).position(|w| w == b"data").expect("data") + 8;
    let samples: Vec<f64> = bytes[at..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| f64::from(i16::from_le_bytes(b)))
        .collect();
    // To the nearest second: an encoder may add a few hundredths.
    let seconds = (samples.len() + 24_000) / 48_000;
    assert!(
        samples.len().abs_diff(seconds * 48_000) < 9_600,
        "{} samples",
        samples.len()
    );
    (0..seconds)
        .map(|s| {
            let part = &samples[s * 48_000 + 12_000..s * 48_000 + 36_000];
            (part.iter().map(|v| v * v).sum::<f64>() / part.len() as f64).sqrt()
        })
        .collect()
}

/// Runs one case on a thread of its own: an encoder that never ends must fail the test, not
/// stop it. Says what went wrong.
fn within_a_minute(name: String, case: impl FnOnce() + Send + 'static) -> Option<String> {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        case();
        let _ = done.send(());
    });
    match wait.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(()) => None,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(format!("{name}: never ends")),
        Err(_) => Some(format!("{name}: failed")),
    }
}

mod audio {
    use super::*;

    /// True digital silence before, between and after tones, to every lossy and packed format.
    #[test]
    fn silence_beside_a_tone_converts_at_full_length_and_level() {
        const TONE: &str = "sine=f=3000:r=48000:d=";
        let mut bad = Vec::new();
        for (place, parts) in [
            ("start", [(15, 0), (5, 1), (0, 1)]),
            ("middle", [(5, 1), (10, 0), (5, 1)]),
            ("end", [(5, 1), (15, 0), (0, 0)]),
        ] {
            let parts: Vec<_> = parts.into_iter().filter(|p| p.0 > 0).collect();
            let mut graph = String::new();
            let mut pads = String::new();
            for (n, (seconds, volume)) in parts.iter().enumerate() {
                graph += &format!("{TONE}{seconds},volume={volume}[p{n}];");
                pads += &format!("[p{n}]");
            }
            graph += &format!("{pads}concat=n={}:v=0:a=1[a]", parts.len());
            let length: u32 = parts.iter().map(|p| p.0).sum();
            for channels in ["1", "2"] {
                let dir = std::sync::Arc::new(folder());
                let wav = dir.path().join("s.wav");
                let mkv = dir.path().join("s.mkv");
                let (ok, log) = ffmpeg(&[
                    "-filter_complex",
                    &graph,
                    "-map",
                    "[a]",
                    "-ac",
                    channels,
                    wav.to_str().expect("path"),
                ]);
                assert!(ok, "{log}");
                let (ok, log) = ffmpeg(&[
                    "-filter_complex",
                    &format!("testsrc2=s=160x120:r=25:d={length}[v];{graph}"),
                    "-map",
                    "[v]",
                    "-map",
                    "[a]",
                    "-ac",
                    channels,
                    "-c:v",
                    "mpeg4",
                    "-c:a",
                    "pcm_s16le",
                    mkv.to_str().expect("path"),
                ]);
                assert!(ok, "{log}");
                for to in [
                    "m4a", "aac", "m4r", "mp3", "ogg", "opus", "flac", "mp4", "ac3",
                ] {
                    // Linux makes no MP4.
                    if cfg!(target_os = "linux") && to == "mp4" {
                        continue;
                    }
                    let name = format!("{place}, {channels} channels, to {to}");
                    let (dir, wav, mkv) = (dir.clone(), wav.clone(), mkv.clone());
                    bad.extend(within_a_minute(name.clone(), move || {
                        let source = if to == "mp4" { &mkv } else { &wav };
                        let sample = std::fs::read(source).expect("sample");
                        let file = source.file_name().and_then(|n| n.to_str()).expect("name");
                        let bench = Bench::new(&[(file, &sample)]);
                        // Whirl writes no AC-3 of its own; the encoder is in the build.
                        let out = if to == "ac3" {
                            let out = bench.out.join("s.ac3");
                            let (ok, log) = ffmpeg(&[
                                "-i",
                                wav.to_str().expect("path"),
                                "-c:a",
                                "ac3",
                                out.to_str().expect("path"),
                            ]);
                            assert!(ok, "{log}");
                            out
                        } else {
                            one(&bench, to, None)
                        };
                        let want = levels(&wav, &dir.path().join(format!("{to}.want.wav")));
                        let got = levels(&out, &dir.path().join(format!("{to}.got.wav")));
                        assert_eq!(got.len(), want.len(), "{name}: seconds");
                        // An MP3 of one channel is written with two, each at half the power.
                        let gain = if to == "mp3" && channels == "1" {
                            std::f64::consts::FRAC_1_SQRT_2
                        } else {
                            1.0
                        };
                        for (second, (got, want)) in got.iter().zip(&want).enumerate() {
                            let want = want * gain;
                            assert!(
                                (got - want).abs() <= want * 0.1 + 30.0,
                                "{name}: second {second} is {got:.0}, not {want:.0}"
                            );
                        }
                    }));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    const TARGETS: &[(&str, &str)] = &[
        ("mp3", "mp3"),
        ("m4a", "aac"),
        ("wav", "pcm_s16le"),
        ("flac", "flac"),
        ("ogg", "vorbis"),
        ("opus", "opus"),
        ("m4r", "aac"),
        ("aac", "aac"),
        ("aiff", "pcm_s16be"),
    ];

    fn every_target(name: &str, options: &[&str]) {
        let dir = folder();
        let sample = make(dir.path(), name, 2.0, "", options);
        let bench = Bench::new(&[(name, &sample)]);
        for &(to, codec) in TARGETS {
            let info = look(&one(&bench, to, None));
            assert_eq!(codecs(&info).1, [codec], "{name} to {to}");
            // A bare AAC stream does not say how long it is.
            if to != "aac" && !name.ends_with(".aac") {
                close(&info, 2.0);
            }
        }
    }

    macro_rules! reads {
        ($($test:ident: $name:literal, $options:expr;)*) => {
            $(#[test]
            fn $test() {
                every_target($name, $options);
            })*
        };
    }

    reads! {
        from_mp3: "a.mp3", &["-c:a", "libmp3lame"];
        from_m4a: "a.m4a", &["-c:a", "aac"];
        from_alac: "b.m4a", &["-c:a", "alac"];
        from_aac: "a.aac", &["-c:a", "aac"];
        from_wav: "a.wav", &["-c:a", "pcm_s16le"];
        from_flac: "a.flac", &["-c:a", "flac"];
        from_ogg: "a.ogg", &["-c:a", "libvorbis"];
        from_ogg_opus: "b.ogg", &["-c:a", "libopus"];
        from_opus: "a.opus", &["-c:a", "libopus"];
        from_wma: "a.wma", &["-c:a", "libmp3lame", "-f", "asf"];
        from_aiff: "a.aiff", &["-c:a", "pcm_s16be"];
        from_ac3: "a.ac3", &["-c:a", "ac3"];
    }

    #[test]
    fn tools_and_tags() {
        let dir = folder();
        let sample = make(
            dir.path(),
            "a.wav",
            40.0,
            "",
            &["-c:a", "pcm_s16le", "-metadata", "title=Kept"],
        );
        let bench = Bench::new(&[("a.wav", &sample)]);
        for level in ["light", "medium", "strong"] {
            let out = one(&bench, "compress", Some(level));
            assert!(std::fs::metadata(out).expect("size").len() < sample.len() as u64);
        }
        close(&look(&one(&bench, "m4r", None)), 30.0);
        close(&look(&one(&bench, "speed", Some("4"))), 10.0);
        one(&bench, "loudness", None);
        let mono = one(&bench, "mono", None);
        let (_, log) = ffmpeg(&["-i", mono.to_str().expect("path")]);
        assert!(log.contains("mono"), "{log}");
        let tagged = one(&bench, "mp3", None);
        let (_, log) = ffmpeg(&["-i", tagged.to_str().expect("path")]);
        assert!(log.contains("Kept"), "{log}");
    }

    #[test]
    fn joins() {
        let dir = folder();
        let a = make(dir.path(), "a.mp3", 1.0, "", &["-c:a", "libmp3lame"]);
        let b = make(dir.path(), "b.flac", 2.0, "", &["-c:a", "flac"]);
        let bench = Bench::new(&[("a.mp3", &a), ("b.flac", &b)]);
        close(&look(&one(&bench, "join", None)), 3.0);
    }
}

mod subtitles {
    use super::super::subs::{Cue, decode, parse, print};
    use super::*;

    fn cues() -> Vec<Cue> {
        vec![
            Cue {
                start: 1_000,
                end: 2_500,
                text: "<i>Caf\u{e9}</i> & co\nsecond, line".into(),
            },
            Cue {
                start: 3_661_000,
                end: 3_662_000,
                text: "Bye".into(),
            },
        ]
    }

    #[test]
    fn each_format_reads_what_it_wrote() {
        for ext in ["srt", "vtt", "ass", "smi", "lrc", "ttml"] {
            let back = parse(ext, &print(ext, &cues())).expect(ext);
            let mut wanted = cues();
            if ext == "lrc" {
                for cue in &mut wanted {
                    cue.text = cue.text.replace('\n', " ");
                }
            }
            if matches!(ext, "lrc" | "ttml") {
                for cue in &mut wanted {
                    cue.text = cue.text.replace("<i>", "").replace("</i>", "");
                }
            }
            assert_eq!(back, wanted, "{ext}");
        }
    }

    #[test]
    fn old_encodings_become_utf8() {
        assert_eq!(decode(b"Caf\xe9\r\n"), "Caf\u{e9}\n");
        assert_eq!(decode(b"\xef\xbb\xbfhi"), "hi");
        assert_eq!(decode(b"\xff\xfeh\0i\0"), "hi");
        assert_eq!(decode(b"\0h\0i"), "hi");
    }

    #[test]
    fn through_the_converter() {
        let text = b"1\r\n00:00:01,000 --> 00:00:02,000\r\nCaf\xe9\r\n";
        let bench = Bench::new(&[("a.srt", text)]);
        for to in ["srt", "vtt", "ass", "txt", "smi", "lrc", "ttml"] {
            let out = std::fs::read_to_string(one(&bench, to, None)).expect("UTF-8");
            assert!(out.contains("Caf\u{e9}"), "{to}");
        }
    }

    #[test]
    fn unclosed_paragraphs_still_convert() {
        let text = "<tt><body><div><p begin=\"1s\" end=\"2s\">one<P begin=\"3s\" end=\"4s\">no\n\
            <p begin=\"5s\" end=\"6s\">two</p><p begin=\"7s\" end=\"8s\">three";
        let found: Vec<String> = parse("ttml", text)
            .expect("cues")
            .into_iter()
            .map(|c| c.text)
            .collect();
        // Element names are case-sensitive in XML: `<P` ends a paragraph but is not one.
        assert_eq!(found, ["one", "two", "three"]);
    }

    #[test]
    fn hostile_growth_ends_quickly() {
        let paragraphs = "<p begin=\"1s\">x".repeat((5 << 20) / 16);
        let tags = "[00:01.00]".repeat(100_000) + &"long ".repeat(200_000);
        for (name, text) in [("a.ttml", paragraphs), ("a.lrc", tags)] {
            let bench = Bench::new(&[(name, text.as_bytes())]);
            let start = std::time::Instant::now();
            let error = bench.run("srt", None).expect_err(name);
            assert!(start.elapsed().as_secs_f32() < 2.0, "{name}");
            assert_eq!(error.0, "The file is too large", "{name}");
            assert_eq!(std::fs::read_dir(&bench.out).expect("out").count(), 0);
        }
    }

    #[test]
    fn many_opening_brackets_take_no_longer() {
        let mut text = "<".repeat((16 << 20) - 1);
        text.push('>');
        let start = std::time::Instant::now();
        assert!(parse("ttml", &text).expect("parsed").is_empty());
        assert!(start.elapsed().as_secs_f32() < 2.0, "{:?}", start.elapsed());
        // The paragraph after stray brackets is still found.
        let found = parse("ttml", "< <<p begin=\"1s\">one</p>").expect("parsed");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_file_without_subtitles_is_refused() {
        for name in ["a.srt", "a.ass", "a.ttml", "a.smi", "a.lrc", "a.vtt"] {
            let bench = Bench::new(&[(name, b"<<<<{{{{ [ --> \n&#99999999; <sync start=x>")]);
            assert!(bench.run("srt", None).is_err(), "{name}");
        }
    }
}
