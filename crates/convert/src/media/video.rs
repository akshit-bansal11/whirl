//! Video conversions and video tools.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use super::encoders::{self, Encoders, name_of};
use super::ffmpeg::{Info, args, compare, file, input, probe, push, write, write_checked};
use crate::{Ctx, Error, Job};

/// The most pictures "take out pictures" writes.
const MOST_FRAMES: u32 = 20_000;

const TEXT_SUBTITLES: &[&str] = &["subrip", "srt", "ass", "ssa", "mov_text", "webvtt", "text"];

/// What one video output is to be.
#[derive(Clone, Default)]
struct Target {
    ext: &'static str,
    /// "h264", "hevc", "av1", "vp9" or "mpeg4".
    codec: &'static str,
    /// The person or the settings want it recompressed.
    recompress: bool,
    /// Longest short side, 0 for any.
    height: u32,
    /// Frames a second, 0 for those of the original.
    fps: i64,
    /// Share of the normal bit rate.
    quality: f64,
    /// Video and sound bit rates, when a size has to be met.
    rates: Option<(u64, u64)>,
    speed: f64,
    mute: bool,
    /// The filters of Rotate or Flip, which always make new pixels. Empty otherwise.
    turn: &'static str,
}

fn extension(ext: &str) -> &'static str {
    match ext {
        "mkv" => "mkv",
        "webm" => "webm",
        "mov" => "mov",
        "avi" => "avi",
        _ => "mp4",
    }
}

fn own_codec(ext: &str, encoders: Encoders) -> &'static str {
    match ext {
        "webm" => "vp9",
        // Without H.264 an MKV is made with VP9.
        "mkv" if name_of(encoders, "h264").is_none() => "vp9",
        "avi" => "mpeg4",
        _ => "h264",
    }
}

/// The container and codec of an edit: the file's own container if this system can encode for
/// it, else MKV.
fn edit_target(same: &'static str, encoders: Encoders) -> (&'static str, &'static str) {
    let codec = own_codec(same, encoders);
    if name_of(encoders, codec).is_some() {
        (same, codec)
    } else {
        ("mkv", own_codec("mkv", encoders))
    }
}

/// Whether a stream of this codec may go into this container as it is.
fn keeps(ext: &str, kind: &str, codec: &str) -> bool {
    let list: &[&str] = match (ext, kind) {
        ("mkv", _) => return codec != "rawvideo",
        ("mp4", "Video") => &["h264", "hevc", "av1", "mpeg4"],
        ("mp4", _) => &["aac", "mp3", "ac3", "eac3", "alac"],
        ("mov", "Video") => &["h264", "hevc", "mpeg4", "prores", "mjpeg"],
        ("mov", _) => &["aac", "mp3", "ac3", "alac", "pcm_s16le", "pcm_s24le"],
        ("webm", "Video") => &["vp8", "vp9", "av1"],
        ("webm", _) => &["opus", "vorbis"],
        ("avi", "Video") => &["mpeg4", "msmpeg4v3", "mjpeg"],
        ("avi", _) => &["mp3", "ac3", "pcm_s16le"],
        _ => &[],
    };
    list.contains(&codec)
}

/// The short side is at most `height`; nothing is made larger, and both sides end up even.
fn filters(target: &Target) -> String {
    let pixels = if matches!(target.codec, "vp9" | "mpeg4") {
        "format=yuv420p"
    } else {
        "format=nv12"
    };
    if !target.turn.is_empty() {
        // FFmpeg has applied the stored turn already. Pixels end up square, by stretching the
        // short direction, so that no player has to do it and nothing is thrown away.
        let square = "scale=w='ceil(iw*max(sar,1)/2)*2':h='ceil(ih*max(1/sar,1)/2)*2':out_range=tv";
        return [target.turn, square, "setsar=1", pixels].join(",");
    }
    let mut chain = Vec::new();
    if target.speed > 0.0 {
        chain.push(format!("setpts=PTS/{}", target.speed));
    }
    if target.fps > 0 {
        chain.push(format!("fps={}", target.fps));
    }
    let h = target.height;
    if h > 0 {
        chain.push(format!(
            "scale=w='if(gt(iw,ih),-2,min({h},iw))':h='if(gt(iw,ih),min({h},ih),-2)':out_range=tv"
        ));
    } else {
        chain.push("scale=out_range=tv".into());
    }
    chain.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".into());
    chain.push(pixels.into());
    chain.join(",")
}

/// The filter of one choice of Rotate or Flip.
fn turn(tool: &str, option: &str) -> &'static str {
    match (tool, option) {
        ("rotate", "l90") => "transpose=cclock",
        ("rotate", "r90") => "transpose=clock",
        ("rotate", _) => "hflip,vflip",
        (_, "v") => "vflip",
        _ => "hflip",
    }
}

/// Bits a second for this picture: by its size and rate, never much above the original's.
fn bit_rate(info: &Info, target: &Target) -> u64 {
    let Some(video) = info.video() else {
        return 1_000_000;
    };
    let (mut w, mut h) = (
        f64::from(video.width.max(16)),
        f64::from(video.height.max(16)),
    );
    let short = w.min(h);
    if target.height > 0 && short > f64::from(target.height) {
        let scale = f64::from(target.height) / short;
        (w, h) = (w * scale, h * scale);
    }
    let fps = if target.fps > 0 {
        target.fps as f64
    } else if video.fps > 0.0 {
        video.fps.min(60.0)
    } else {
        30.0
    };
    let mut rate = w * h * fps * 0.1 * target.quality;
    if target.quality < 1.0 && info.duration > 0.0 {
        let source = info.size as f64 * 8.0 / info.duration;
        rate = rate.min(source * target.quality);
    }
    (rate as u64).max(100_000)
}

/// The arguments of this system's encoder. `hardware` only matters for the Media Foundation ones.
pub(super) fn encoder(codec: &str, rate: u64, hardware: bool) -> Result<Vec<OsString>, Error> {
    let name = name_of(encoders::here(), codec).ok_or_else(|| missing_encoder(codec))?;
    let rate = rate.to_string();
    Ok(match codec {
        "vp9" => args([
            "-c:v",
            "libvpx-vp9",
            "-b:v",
            &rate,
            "-deadline",
            "good",
            "-cpu-used",
            "5",
            "-row-mt",
            "1",
        ]),
        "mpeg4" => args(["-c:v", "mpeg4", "-b:v", &rate]),
        _ => {
            let mut all = args(["-c:v", name, "-b:v", &rate]);
            if name.ends_with("_videotoolbox") {
                // Also where there is no encoder in hardware.
                push(&mut all, ["-allow_sw", "1"]);
            } else if hardware && name.ends_with("_mf") {
                push(&mut all, ["-hw_encoding", "1"]);
            }
            all
        }
    })
}

/// Whether this computer can encode with this codec at all.
pub(super) fn can_encode(ctx: &Ctx, codec: &str) -> bool {
    let Some(name) = name_of(encoders::here(), codec) else {
        return false;
    };
    [true, false].into_iter().any(|hardware| {
        let mut all = args([
            "-filter_complex",
            "color=s=320x240:r=30:d=0.2,format=nv12[v]",
            "-map",
            "[v]",
            "-c:v",
            name,
        ]);
        if name.ends_with("_videotoolbox") {
            push(&mut all, ["-allow_sw", "1"]);
        } else if hardware {
            push(&mut all, ["-hw_encoding", "1"]);
        }
        push(&mut all, ["-f", "null", "-"]);
        ctx.media(&all, &mut |_| {}).is_ok()
    })
}

fn missing_encoder(codec: &str) -> Error {
    if codec == "h264" && encoders::can_get_h264() {
        return Error::new(encoders::GET_H264);
    }
    if cfg!(not(windows)) {
        let system = if cfg!(target_os = "macos") {
            "This Mac"
        } else {
            "Linux"
        };
        return Error::new(match codec {
            "h264" => format!("{system} cannot make H.264 video here. Choose WEBM."),
            "hevc" => format!("{system} cannot make HEVC video here. Choose WEBM."),
            "av1" => format!("{system} cannot make AV1 video here. Choose WEBM."),
            _ => "The file could not be converted".into(),
        });
    }
    Error::new(match codec {
        "h264" => {
            "This Windows cannot make H.264 video. Add the Media Feature Pack in Windows' optional features, or choose WEBM."
        }
        "hevc" => "This Windows or graphics card cannot make HEVC video. Choose H.264.",
        "av1" => "This graphics card cannot make AV1 video. Choose H.264.",
        _ => "The file could not be converted",
    })
}

/// Everything before the output's name.
fn command(
    ctx: &Ctx,
    source: &Path,
    info: &Info,
    target: &Target,
    copy_video: bool,
    hardware: bool,
) -> Result<Vec<OsString>, Error> {
    let ext = target.ext;
    let video = info
        .video()
        .ok_or_else(|| Error::new("There is no picture in the file"))?;
    let mut all = args(["-fflags", "+genpts"]);
    input(&mut all, ctx, source)?;
    push(&mut all, ["-map", &format!("0:{}", video.index)]);
    if copy_video {
        push(&mut all, ["-c:v", "copy"]);
        if video.codec == "hevc" && matches!(ext, "mp4" | "mov") {
            push(&mut all, ["-tag:v", "hvc1"]);
        }
    } else {
        let mut rate = target
            .rates
            .map_or_else(|| bit_rate(info, target), |(v, _)| v);
        // New pixels for a turn: never fewer bits than the picture had.
        if !target.turn.is_empty() {
            let whole = info.size as f64 * 8.0 / info.duration.max(0.1);
            rate = rate.max(if video.rate > 0 {
                video.rate
            } else {
                whole as u64
            });
        }
        push(&mut all, ["-filter:v:0", &filters(target)]);
        all.extend(encoder(target.codec, rate, hardware)?);
        push(
            &mut all,
            ["-fps_mode", if ext == "avi" { "cfr" } else { "vfr" }],
        );
        if target.codec == "hevc" {
            push(&mut all, ["-tag:v", "hvc1"]);
        }
    }

    if !target.mute {
        for (n, stream) in info.audio().enumerate() {
            push(&mut all, ["-map", &format!("0:{}", stream.index)]);
            let codec = format!("-c:a:{n}");
            let copy =
                target.speed == 0.0 && target.rates.is_none() && keeps(ext, "Audio", &stream.codec);
            if copy {
                push(&mut all, [&codec, "copy"]);
                continue;
            }
            let encoder = match ext {
                "webm" => "libopus",
                "avi" => "libmp3lame",
                _ => "aac",
            };
            let rate = target.rates.map_or(160_000, |(_, a)| a).to_string();
            push(&mut all, [&codec, encoder, &format!("-b:a:{n}"), &rate]);
            // Surround does not fit a small file, and LAME takes two channels at most.
            if target.rates.is_some() || ext == "avi" {
                push(&mut all, [&format!("-ac:a:{n}"), "2"]);
            }
            if target.speed > 0.0 {
                push(&mut all, [&format!("-filter:a:{n}"), &tempo(target.speed)]);
            }
        }
    }

    // Subtitles: text ones are carried over, picture ones only into MKV. A changed speed would
    // leave their times wrong.
    if target.speed == 0.0 && ext != "avi" {
        let mut n = 0;
        for stream in info.subtitles() {
            let text = TEXT_SUBTITLES.contains(&stream.codec.as_str());
            if !text && ext != "mkv" {
                continue;
            }
            let codec = match ext {
                "mp4" | "mov" => "mov_text",
                "webm" => "webvtt",
                _ if stream.codec == "mov_text" => "srt",
                _ => "copy",
            };
            push(
                &mut all,
                [
                    "-map",
                    &format!("0:{}", stream.index),
                    &format!("-c:s:{n}"),
                    codec,
                ],
            );
            n += 1;
        }
    }

    // A cover picture and, in MKV, attached fonts.
    if ext == "mkv" {
        push(&mut all, ["-map", "0:t?", "-c:t", "copy"]);
    }
    if let Some(cover) = info.cover()
        && matches!(ext, "mp4" | "mkv")
    {
        push(
            &mut all,
            [
                "-map",
                &format!("0:{}", cover.index),
                "-c:v:1",
                "copy",
                "-disposition:v:1",
                "attached_pic",
            ],
        );
    }
    if matches!(ext, "mp4" | "mov") {
        push(&mut all, ["-movflags", "+faststart"]);
    }
    push(&mut all, ["-map_metadata", "0"]);
    // Under this name FFmpeg would pick a writer that takes fewer codecs.
    if !target.turn.is_empty() && ext == "mp4" && crate::Kind::of(source).ext() == "m4v" {
        push(&mut all, ["-f", "mp4"]);
    }
    Ok(all)
}

pub(super) fn tempo(speed: f64) -> String {
    format!("atempo={speed}")
}

/// Makes one video: copying the picture when nothing asks otherwise, else encoding it, on the
/// graphics card first and by Windows' software encoder if that fails.
fn encode(
    ctx: &Ctx,
    source: &Path,
    info: &Info,
    target: &Target,
    out: &Path,
) -> Result<PathBuf, Error> {
    let video = info
        .video()
        .ok_or_else(|| Error::new("There is no picture in the file"))?;
    let duration = if target.speed > 0.0 {
        info.duration / target.speed
    } else {
        info.duration
    };
    let claim = if target.speed > 0.0 {
        info.claim() / target.speed
    } else {
        info.claim()
    };
    let too_large = target.height > 0 && video.width.min(video.height) > target.height;
    let copy = !target.recompress && !too_large && keeps(target.ext, "Video", &video.codec);
    if copy {
        let all = command(ctx, source, info, target, true, false)?;
        match write_checked(ctx, all, out, duration, claim) {
            Ok(path) => return Ok(path),
            Err(error) if ctx.cancelled() => return Err(error),
            // Some streams cannot be moved as they are; recompressing them still works.
            Err(_) => {}
        }
    }
    let mf = matches!(target.codec, "h264" | "hevc" | "av1");
    let mut last = Error::new("The file could not be converted");
    for hardware in [true, false] {
        let all = command(ctx, source, info, target, false, hardware && mf)?;
        match write_checked(ctx, all, out, duration, claim) {
            Ok(path) => return Ok(path),
            Err(error) if ctx.cancelled() => return Err(error),
            Err(error) => last = error,
        }
        if !mf {
            return Err(last);
        }
    }
    Err(if can_encode(ctx, target.codec) {
        last
    } else {
        missing_encoder(target.codec)
    })
}

/// A video at most `limit` bytes. The rate is computed, the result measured, and tried again lower.
fn fit(ctx: &Ctx, source: &Path, info: &Info, limit: u64, out: &Path) -> Result<PathBuf, Error> {
    let too_long = || Error::new("The video is too long for this size limit");
    if info.duration <= 0.0 {
        return Err(Error::new("The length of the video is not known"));
    }
    let mut target = Target {
        ext: "mp4",
        codec: "h264",
        quality: 1.0,
        ..Target::default()
    };
    // Already small enough and playable everywhere: only rewrapped.
    let plays = info.video().is_some_and(|v| v.codec == "h264")
        && info.audio().all(|a| a.codec == "aac")
        && info.size <= limit;
    if plays {
        let path = encode(ctx, source, info, &target, out)?;
        if fs::metadata(&path)?.len() <= limit {
            return Ok(path);
        }
        fs::remove_file(&path)?;
    }
    target.recompress = true;
    let total = (limit as f64 * 8.0 * 0.95 / info.duration) as u64;
    let sound = if info.audio().next().is_none() {
        0
    } else if total > 600_000 {
        128_000
    } else {
        48_000
    };
    let tracks = info.audio().count() as u64;
    let mut video = total.checked_sub(sound * tracks).ok_or_else(too_long)?;
    for _ in 0..4 {
        if video < 40_000 {
            break;
        }
        target.height = match video {
            0..800_000 => 480,
            800_000..2_500_000 => 720,
            _ => 1080,
        };
        // No more than the picture can use.
        video = video.min(bit_rate(info, &target) * 2);
        target.rates = Some((video, sound));
        let path = encode(ctx, source, info, &target, out)?;
        let size = fs::metadata(&path)?.len();
        if size <= limit {
            return Ok(path);
        }
        fs::remove_file(&path)?;
        video = (video as f64 * limit as f64 / size as f64 * 0.9) as u64;
    }
    Err(too_long())
}

/// The first run of a GIF: the colours of all pictures, as a picture at `palette`. FFmpeg reports
/// no progress until every output has begun, and the palette begins at the end. So the pictures
/// also go to an output that keeps nothing, which writes `frame=` and the number of each picture
/// to the progress pipe as it gets it.
pub(super) fn palette_pass(all: &mut Vec<OsString>, from: &str, palette: &OsStr) {
    let graph = format!("{from},split[a][b];[b]palettegen[p]");
    push(all, ["-filter_complex", &graph]);
    push(all, ["-map", "[a]", "-stats_enc_pre:v", "pipe:1"]);
    push(all, ["-stats_enc_pre_fmt:v", "frame={n}"]);
    push(all, ["-f", "null", "-", "-map", "[p]"]);
    push(all, ["-frames:v", "1", "-update", "1"]);
    all.push(palette.to_owned());
}

/// An animation without sound: GIF with its own palette, or WEBP.
fn animation(
    ctx: &Ctx,
    source: &Path,
    info: &Info,
    ext: &str,
    out: &Path,
) -> Result<PathBuf, Error> {
    let video = info
        .video()
        .ok_or_else(|| Error::new("There is no picture in the file"))?;
    let base = "fps=12,scale='min(480,iw)':-2:flags=lanczos";
    let from = format!("[0:{}]{base}", video.index);
    let mut all = Vec::new();
    input(&mut all, ctx, source)?;
    let path = if ext == "gif" {
        // Two runs: the colours of a long video take minutes to count, and one run shows no
        // progress until they are all counted.
        let palette = ctx.output(Path::new("palette"), "png");
        palette_pass(&mut all, &from, &file(&palette)?);
        let frames = info.duration * 12.0;
        let counted = ctx.media(&all, &mut |line| {
            if let Some(n) = line.strip_prefix("frame=")
                && let Ok(n) = n.trim().parse::<f64>()
                && frames > 0.0
            {
                ctx.progress((n / frames).min(1.0) as f32 / 2.0);
            }
        });
        let made = counted.and_then(|_| {
            let mut all = Vec::new();
            input(&mut all, ctx, source)?;
            push(&mut all, ["-f", "png_pipe", "-i"]);
            all.push(file(&palette)?);
            let graph = format!("{from}[v];[v][1:v]paletteuse");
            push(&mut all, ["-filter_complex", &graph, "-loop", "0"]);
            write(ctx, all, out, info.duration)
        });
        let _ = std::fs::remove_file(&palette);
        made?
    } else {
        push(
            &mut all,
            [
                "-map",
                &format!("0:{}", video.index),
                "-an",
                "-vf",
                base,
                "-c:v",
                "libwebp_anim",
                "-quality",
                "75",
                "-loop",
                "0",
            ],
        );
        write(ctx, all, out, info.duration)?
    };
    // Our own build opens no animated WEBP, so its frame times are added up here.
    let made = if ext == "gif" {
        gif_seconds(&path)
    } else {
        webp_seconds(&ctx.read(&path)?)
    };
    compare(ctx, info.claim(), made);
    Ok(path)
}

/// How long a GIF plays, 0 if it cannot be told. Our readers for video open no GIF.
fn gif_seconds(path: &Path) -> f64 {
    let Ok(mut gif) = fs::File::open(path)
        .map_err(drop)
        .and_then(|file| gif::DecodeOptions::new().read_info(file).map_err(drop))
    else {
        return 0.0;
    };
    let mut hundredths = 0u64;
    while let Ok(Some(frame)) = gif.next_frame_info() {
        hundredths += u64::from(frame.delay);
    }
    hundredths as f64 / 100.0
}

/// How long an animated WEBP plays: the sum of the durations of its `ANMF` chunks.
fn webp_seconds(bytes: &[u8]) -> f64 {
    let mut rest = bytes.get(12..).unwrap_or_default();
    let mut ms = 0u64;
    while rest.len() >= 8 {
        let size = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        if rest.starts_with(b"ANMF")
            && let Some(&[a, b, c]) = rest.get(20..23)
        {
            ms += u64::from(u32::from_le_bytes([a, b, c, 0]));
        }
        // Chunks start at even places.
        rest = rest.get(8 + size + size % 2..).unwrap_or_default();
    }
    ms as f64 / 1000.0
}

fn too_many_frames() -> Error {
    Error::new(
        "That would make more than 20,000 pictures. Choose fewer pictures or a shorter video",
    )
}

/// `-fps_mode` or the filter for a choice, and how many pictures a second it makes, 0 if the
/// video does not say.
fn every(option: &str, fps: f64) -> ([&'static str; 2], f64) {
    match option {
        "all" => (["-fps_mode", "passthrough"], fps),
        "ten" => (["-vf", "fps=1/10:round=up"], 0.1),
        _ => (["-vf", "fps=1:round=up"], 1.0),
    }
}

fn frames(ctx: &Ctx, source: &Path, info: &Info, option: &str) -> Result<PathBuf, Error> {
    let video = info
        .video()
        .ok_or_else(|| Error::new("There is no picture in the file"))?;
    let (choice, rate) = every(option, video.fps);
    // Refused before anything is written, when the video says enough.
    if info.claim() * rate > f64::from(MOST_FRAMES) {
        return Err(too_many_frames());
    }
    let folder = ctx.output(source, "frames");
    fs::create_dir(&folder)?;
    let mut all = Vec::new();
    input(&mut all, ctx, source)?;
    push(&mut all, ["-map", &format!("0:{}", video.index)]);
    push(&mut all, choice);
    // One more than allowed, so that too many shows.
    let stop = (MOST_FRAMES + 1).to_string();
    push(&mut all, ["-frames:v", &stop, "-f", "image2"]);
    // The muxer reads `%` in the whole name as a number to fill in.
    let mut pattern = OsString::from("file:");
    let absolute = std::path::absolute(&folder)?;
    pattern.push(absolute.to_string_lossy().replace('%', "%%"));
    pattern.push(std::path::MAIN_SEPARATOR_STR);
    pattern.push("frame-%05d.png");
    all.push(pattern);
    let result = ctx.media(&all, &mut |_| {});
    let made = fs::read_dir(&folder)?.count();
    let error = match result {
        Ok(_) if made > MOST_FRAMES as usize => too_many_frames(),
        Ok(_) if made > 0 => {
            if rate > 0.0 {
                compare(ctx, info.claim(), made as f64 / rate);
            }
            return Ok(folder);
        }
        Ok(_) => Error::new("No picture could be taken"),
        Err(error) => error,
    };
    let _ = fs::remove_dir_all(&folder);
    Err(error)
}

fn subtitle_files(ctx: &Ctx, source: &Path, info: &Info) -> Result<Vec<PathBuf>, Error> {
    let mut all = Vec::new();
    for stream in info.subtitles() {
        if !TEXT_SUBTITLES.contains(&stream.codec.as_str()) {
            continue;
        }
        let (ext, codec) = if matches!(stream.codec.as_str(), "ass" | "ssa") {
            ("ass", "ass")
        } else {
            ("srt", "srt")
        };
        let mut arguments = Vec::new();
        input(&mut arguments, ctx, source)?;
        push(
            &mut arguments,
            ["-map", &format!("0:{}", stream.index), "-c:s", codec],
        );
        all.push(write(
            ctx,
            arguments,
            &ctx.output(source, ext),
            info.duration,
        )?);
    }
    if all.is_empty() {
        return Err(Error::new(
            "There are no text subtitles in the file (subtitles that are pictures cannot be taken out)",
        ));
    }
    Ok(all)
}

/// The files in the order asked for.
pub(super) fn ordered(inputs: &[PathBuf], option: Option<&str>) -> Vec<PathBuf> {
    let mut all = inputs.to_vec();
    match option {
        Some("name") => all.sort_by_key(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        }),
        Some("date") => all.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok()),
        _ => {}
    }
    all
}

/// One MP4 out of several videos, all brought to the size and rate of the first.
fn join(job: &Job, ctx: &Ctx) -> Result<PathBuf, Error> {
    let inputs = ordered(job.inputs, job.option);
    let infos = inputs
        .iter()
        .map(|p| probe(ctx, p))
        .collect::<Result<Vec<_>, _>>()?;
    let first = infos
        .first()
        .and_then(Info::video)
        .ok_or_else(|| Error::new("There is no picture in the file"))?;
    let (w, h) = (first.width.max(2) / 2 * 2, first.height.max(2) / 2 * 2);
    let fps = if first.fps > 0.0 {
        first.fps.min(60.0)
    } else {
        30.0
    };
    let sound = infos.iter().any(|i| i.audio().next().is_some());
    let mut all = Vec::new();
    let mut graph = String::new();
    let mut pads = String::new();
    for (n, (path, info)) in inputs.iter().zip(&infos).enumerate() {
        input(&mut all, ctx, path)?;
        let video = info
            .video()
            .ok_or_else(|| Error::new("There is no picture in one of the files"))?;
        graph += &format!(
            "[{n}:{}]scale={w}:{h}:force_original_aspect_ratio=decrease:out_range=tv,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=nv12[v{n}];",
            video.index
        );
        pads += &format!("[v{n}]");
        if sound {
            let shape = "aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo";
            match info.audio().next() {
                Some(audio) => graph += &format!("[{n}:{}]{shape}[a{n}];", audio.index),
                // A silent stretch keeps the other files' sound in step.
                None => {
                    graph += &format!(
                        "anullsrc=r=48000:cl=stereo,atrim=duration={},{shape}[a{n}];",
                        info.duration.max(0.1)
                    );
                }
            }
            pads += &format!("[a{n}]");
        }
    }
    graph += &format!(
        "{pads}concat=n={}:v=1:a={}[v]{}",
        inputs.len(),
        u8::from(sound),
        if sound { "[a]" } else { "" }
    );
    push(&mut all, ["-filter_complex", &graph, "-map", "[v]"]);
    if sound {
        push(&mut all, ["-map", "[a]", "-c:a", "aac", "-b:a", "160000"]);
    }
    let target = Target {
        quality: 1.0,
        ..Target::default()
    };
    let rate = bit_rate(&infos[0], &target);
    let duration = infos.iter().map(|i| i.duration).sum();
    let certain = infos.iter().all(|i| !i.guessed);
    let claim = if certain { duration } else { 0.0 };
    let out = ctx.output(&inputs[0], "mp4");
    let mut last = None;
    for hardware in [true, false] {
        let mut one = all.clone();
        one.extend(encoder("h264", rate, hardware)?);
        push(&mut one, ["-movflags", "+faststart"]);
        match write_checked(ctx, one, &out, duration, claim) {
            Ok(path) => return Ok(path),
            Err(error) if ctx.cancelled() => return Err(error),
            Err(error) => last = Some(error),
        }
    }
    Err(match last {
        Some(error) if can_encode(ctx, "h264") => error,
        _ => missing_encoder("h264"),
    })
}

pub(super) fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    if job.to == "join" {
        return join(job, ctx).map(|p| vec![p]);
    }
    let source = &job.inputs[0];
    let info = probe(ctx, source)?;
    if info.video().is_none() {
        return Err(Error::new("There is no picture in the file"));
    }
    let option = job.option.unwrap_or("");
    let settings = &job.settings;
    let same = extension(crate::Kind::of(source).ext());
    let mut target = Target {
        ext: same,
        codec: own_codec(same, encoders::here()),
        height: settings.text("media.max_height").parse().unwrap_or(0),
        fps: settings.number("media.fps"),
        quality: match settings.text("media.video_quality") {
            "high" => 1.6,
            "small" => 0.6,
            _ => 1.0,
        },
        ..Target::default()
    };
    // Compress, Resize and Speed make an H.264 MP4 wherever that can be made.
    let smaller = if name_of(encoders::here(), "h264").is_some() {
        ("mp4", "h264")
    } else {
        edit_target(same, encoders::here())
    };
    let chosen_quality = settings.text("media.video_quality") != "normal";
    match job.to {
        "gif" | "webp" => {
            let out = ctx.output(source, job.to);
            return animation(ctx, source, &info, job.to, &out).map(|p| vec![p]);
        }
        "frames" => return frames(ctx, source, &info, option).map(|p| vec![p]),
        "subtitles" => return subtitle_files(ctx, source, &info),
        "share" => {
            let key = if option == "discord" {
                "media.discord_mb"
            } else {
                "media.email_mb"
            };
            let limit = settings.number(key).unsigned_abs() * 1_000_000;
            let out = ctx.output(source, "mp4");
            return fit(ctx, source, &info, limit, &out).map(|p| vec![p]);
        }
        "mute" => {
            let mut target = Target {
                mute: true,
                height: 0,
                fps: 0,
                ..target
            };
            // Nothing else changes, so MKV takes over if the container cannot hold the picture.
            let codec = info.video().map_or("", |v| v.codec.as_str());
            if !keeps(target.ext, "Video", codec) {
                (target.ext, target.codec) = ("mkv", own_codec("mkv", encoders::here()));
            }
            let out = ctx.output(source, target.ext);
            return encode(ctx, source, &info, &target, &out).map(|p| vec![p]);
        }
        "rotate" | "flip" => {
            (target.ext, target.codec) = edit_target(same, encoders::here());
            target.turn = turn(job.to, option);
            (target.height, target.fps, target.quality) = (0, 0, 1.0);
            target.recompress = true;
        }
        "compress" => {
            (target.ext, target.codec) = smaller;
            target.recompress = true;
            target.quality = match option {
                "light" => 0.8,
                "strong" => 0.35,
                _ => 0.55,
            };
        }
        "resize" => {
            (target.ext, target.codec) = smaller;
            target.height = option.parse().unwrap_or(720);
        }
        "speed" => {
            (target.ext, target.codec) = smaller;
            target.recompress = true;
            target.speed = option.parse().unwrap_or(2.0);
        }
        to => {
            target.ext = extension(to);
            target.codec = match option {
                "hevc" => "hevc",
                "av1" => "av1",
                _ => own_codec(target.ext, encoders::here()),
            };
            // Where H.264 is the only codec, MP4 has no ring: an MP4 is then encoded again.
            let again = to == "mp4"
                && crate::Kind::of(source).ext() == "mp4"
                && ["hevc", "av1"]
                    .iter()
                    .all(|c| name_of(encoders::here(), c).is_none());
            target.recompress = again || !option.is_empty() || chosen_quality || target.fps > 0;
        }
    }
    let name = match job.to {
        "rotate" | "flip" if target.ext == "mp4" && crate::Kind::of(source).ext() == "m4v" => "m4v",
        _ => target.ext,
    };
    let out = ctx.output(source, name);
    let path = encode(ctx, source, &info, &target, &out)?;
    // Compressing that makes a file larger is no help to anyone.
    if job.to == "compress" && fs::metadata(&path)?.len() >= info.size {
        fs::remove_file(&path)?;
        return Err(Error::new(
            "The video is already as small as this level makes it",
        ));
    }
    Ok(vec![path])
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::LIMITS;
    use crate::media::ffmpeg::parse;

    #[test]
    fn a_turn_makes_new_pixels_and_leaves_the_stored_rotation_to_ffmpeg() {
        let info = parse(
            "  Duration: 00:00:02.00, start: 0.000000, bitrate: 9000 kb/s\n  Stream #0:0: Video: h264, yuv420p, 320x240, 8000 kb/s, 25 fps\n  Stream #0:1: Audio: pcm_s24le, 48000 Hz\n",
        );
        let target = Target {
            ext: "mov",
            // Linux has no H.264 encoder.
            codec: name_of(encoders::here(), "h264").map_or("vp9", |_| "h264"),
            recompress: true,
            quality: 1.0,
            turn: turn("rotate", "r90"),
            ..Target::default()
        };
        let cancel = AtomicBool::new(false);
        let ctx = Ctx {
            out: Path::new("."),
            limits: LIMITS,
            cancel: &cancel,
            report: &|_| {},
            alive: &|| {},
            beaten: &Default::default(),
            note: &|_| {},
        };
        let all = command(&ctx, Path::new("a.mov"), &info, &target, false, false).expect("command");
        let line = all
            .iter()
            .map(|a| a.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!line.contains("-display_rotation"), "{line}");
        assert!(line.contains("transpose=clock,scale="), "{line}");
        assert!(line.contains("setsar=1"), "{line}");
        assert!(line.contains("-b:v 8000000"), "{line}");
        assert!(line.contains("-c:a:0 copy"), "{line}");
    }
}
