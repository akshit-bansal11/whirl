//! Audio conversions, the sound of videos, and the audio tools.

use std::ffi::OsString;
use std::path::PathBuf;

use super::ffmpeg::{Info, input, probe, push, write_checked};
use super::video::{ordered, tempo};
use crate::{Ctx, Error, Job, Kind, Settings};

const WRITABLE: &[&str] = &[
    "mp3", "m4a", "wav", "flac", "ogg", "opus", "m4r", "aac", "aiff",
];

/// The extension a track of this codec has when it is taken out unchanged.
fn native(codec: &str) -> &'static str {
    match codec {
        "aac" | "alac" => "m4a",
        "mp3" => "mp3",
        "opus" => "opus",
        "vorbis" => "ogg",
        "flac" => "flac",
        "ac3" => "ac3",
        "eac3" => "eac3",
        "dts" => "dts",
        "amr_nb" => "amr",
        "wmav1" | "wmav2" | "wmapro" => "wma",
        c if c.starts_with("pcm_") => "wav",
        _ => "mka",
    }
}

/// Whether a track of this codec is already what the target is.
fn is_already(ext: &str, option: &str, codec: &str) -> bool {
    matches!(
        (ext, codec),
        ("mp3", "mp3")
            | ("flac", "flac")
            | ("ogg", "vorbis")
            | ("opus", "opus")
            | ("aac", "aac")
            | ("wav", "pcm_s16le" | "pcm_s24le")
            | ("aiff", "pcm_s16be" | "pcm_s24be")
    ) || (ext == "m4a" && codec == if option == "alac" { "alac" } else { "aac" })
}

/// The encoder of a target. `rate` in kbit/s, 0 for the normal one.
fn encoder(ext: &str, option: &str, rate: u64) -> Vec<OsString> {
    let bits = |normal: u64| format!("{}", if rate > 0 { rate } else { normal } * 1000);
    let mut all = Vec::new();
    match ext {
        "mp3" if rate > 0 => push(&mut all, ["-c:a", "libmp3lame", "-b:a", &bits(192)]),
        "mp3" => push(&mut all, ["-c:a", "libmp3lame", "-q:a", "2"]),
        "wav" => push(&mut all, ["-c:a", "pcm_s16le"]),
        "aiff" => push(&mut all, ["-c:a", "pcm_s16be"]),
        "flac" => push(&mut all, ["-c:a", "flac"]),
        // Older players, games and tools that ask for OGG read Vorbis, not Opus.
        "ogg" if rate > 0 => push(&mut all, ["-c:a", "libvorbis", "-b:a", &bits(160)]),
        "ogg" => push(&mut all, ["-c:a", "libvorbis", "-q:a", "5"]),
        "opus" => push(&mut all, ["-c:a", "libopus", "-b:a", &bits(128)]),
        "m4a" if option == "alac" => push(&mut all, ["-c:a", "alac"]),
        _ => push(&mut all, ["-c:a", "aac", "-b:a", &bits(192)]),
    }
    all
}

/// Everything after the inputs that shapes the sound of one output.
fn shape(settings: &Settings, ext: &str, mono: bool) -> Vec<OsString> {
    let mut all = Vec::new();
    let channels = if mono {
        "1"
    } else {
        settings.text("media.channels")
    };
    if channels != "auto" {
        push(&mut all, ["-ac", channels]);
    } else if ext == "mp3" {
        // LAME takes two channels at most.
        push(&mut all, ["-ac", "2"]);
    }
    let sample_rate = settings.text("media.sample_rate");
    if sample_rate != "auto" && ext != "opus" {
        push(&mut all, ["-ar", sample_rate]);
    }
    all
}

/// Container, cover picture and tags of one output.
fn wrapping(ext: &str, info: &Info, tags_on_track: bool) -> Vec<OsString> {
    let mut all = Vec::new();
    if let Some(cover) = info.cover()
        && matches!(ext, "mp3" | "m4a" | "flac")
    {
        push(
            &mut all,
            [
                "-map",
                &format!("0:{}", cover.index),
                "-c:v",
                "copy",
                "-disposition:v",
                "attached_pic",
            ],
        );
    }
    match ext {
        "mp3" => push(&mut all, ["-id3v2_version", "3"]),
        "m4r" => push(&mut all, ["-f", "ipod"]),
        _ => {}
    }
    // Ogg keeps its tags on the sound track, the others on the file.
    let tags = if tags_on_track { "0:s:a:0" } else { "0" };
    push(&mut all, ["-map_metadata", tags]);
    all
}

fn join(job: &Job, ctx: &Ctx) -> Result<PathBuf, Error> {
    let inputs = ordered(job.inputs, job.option);
    let first = Kind::of(&inputs[0]);
    let ext = WRITABLE
        .iter()
        .find(|e| first.ext() == **e)
        .copied()
        .unwrap_or("mp3");
    let mut all = Vec::new();
    let mut graph = String::new();
    let mut pads = String::new();
    let mut duration = 0.0;
    let mut certain = true;
    for (n, path) in inputs.iter().enumerate() {
        let info = probe(ctx, path)?;
        let audio = info
            .audio()
            .next()
            .ok_or_else(|| Error::new("There is no sound in one of the files"))?;
        input(&mut all, ctx, path)?;
        graph += &format!(
            "[{n}:{}]aresample=48000,aformat=channel_layouts=stereo[a{n}];",
            audio.index
        );
        pads += &format!("[a{n}]");
        duration += info.duration;
        certain &= !info.guessed;
    }
    graph += &format!("{pads}concat=n={}:v=0:a=1[a]", inputs.len());
    push(&mut all, ["-filter_complex", &graph, "-map", "[a]"]);
    all.extend(encoder(ext, "", 0));
    if ext == "m4r" {
        push(&mut all, ["-f", "ipod"]);
    }
    let claim = if certain { duration } else { 0.0 };
    write_checked(ctx, all, &ctx.output(&inputs[0], ext), duration, claim)
}

pub(super) fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    if job.to == "join" {
        return join(job, ctx).map(|p| vec![p]);
    }
    let source = &job.inputs[0];
    let info = probe(ctx, source)?;
    let first = info
        .audio()
        .next()
        .ok_or_else(|| Error::new("There is no sound in the file"))?;
    let option = job.option.unwrap_or("");
    let settings = &job.settings;
    let mut rate: u64 = settings.text("media.audio_bitrate").parse().unwrap_or(0);

    if job.to == "audio" {
        // All tracks, unchanged. Several of them need a container that holds several.
        let ext = if info.audio().count() > 1 {
            "mka"
        } else {
            native(&first.codec)
        };
        let mut all = Vec::new();
        input(&mut all, ctx, source)?;
        push(
            &mut all,
            ["-map", "0:a", "-c", "copy", "-map_metadata", "0"],
        );
        let out = ctx.output(source, ext);
        return write_checked(ctx, all, &out, info.duration, info.claim()).map(|p| vec![p]);
    }

    let kind = Kind::of(source);
    let same = WRITABLE
        .iter()
        .find(|e| kind.ext() == **e)
        .copied()
        .unwrap_or("mp3");
    let mut duration = info.duration;
    let mut claim = info.claim();
    let mut filter = None;
    let mut mono = false;
    let ext = match job.to {
        "mono" => {
            mono = true;
            same
        }
        "loudness" => {
            filter = Some("loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000".to_owned());
            same
        }
        "speed" => {
            let speed: f64 = option.parse().unwrap_or(2.0);
            filter = Some(tempo(speed));
            duration /= speed;
            claim /= speed;
            same
        }
        "compress" => {
            rate = match option {
                "light" => 160,
                "strong" => 64,
                _ => 96,
            };
            // Lossless sound stays lossless only if it stays large.
            match same {
                "opus" | "ogg" | "m4a" | "aac" => same,
                _ => "mp3",
            }
        }
        to => to,
    };

    let mut all = Vec::new();
    input(&mut all, ctx, source)?;
    push(&mut all, ["-map", &format!("0:{}", first.index)]);
    if ext == "m4r" {
        push(&mut all, ["-t", "30"]);
        duration = duration.min(30.0);
        claim = claim.min(30.0);
    }
    let shaped = shape(settings, ext, mono);
    let untouched = matches!(
        job.to,
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aac" | "aiff"
    ) && rate == 0
        && settings.text("media.sample_rate") == "auto"
        && settings.text("media.channels") == "auto"
        && is_already(ext, option, &first.codec);
    if untouched {
        push(&mut all, ["-c:a", "copy"]);
    } else {
        all.extend(encoder(ext, option, rate));
        all.extend(shaped);
    }
    if let Some(filter) = filter {
        push(&mut all, ["-filter:a", &filter]);
    }
    let tags_on_track = kind.is_any(&["ogg", "opus"]) && !matches!(ext, "ogg" | "opus");
    all.extend(wrapping(ext, &info, tags_on_track));
    write_checked(ctx, all, &ctx.output(source, ext), duration, claim).map(|p| vec![p])
}
