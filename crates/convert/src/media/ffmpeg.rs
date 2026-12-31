//! Talking to `whirl-media.exe`: what a file holds, and one run that writes one file.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Ctx, Error};

/// A file as an argument. The `file:` prefix makes every name a plain local file, also one that
/// starts with `-` or holds `%` or `:`.
pub(super) fn file(path: &Path) -> Result<OsString, Error> {
    let mut arg = OsString::from("file:");
    arg.push(std::path::absolute(path)?);
    Ok(arg)
}

pub(super) fn args<const N: usize>(list: [&str; N]) -> Vec<OsString> {
    list.into_iter().map(OsString::from).collect()
}

pub(super) fn push<const N: usize>(to: &mut Vec<OsString>, list: [&str; N]) {
    to.extend(list.into_iter().map(OsString::from));
}

/// The containers a video or sound file may really be. FFmpeg guesses from the content, so without
/// this a script or playlist with a video's name could make it open other files. No picture
/// readers, and nothing that follows references. MOV's `enable_drefs` and `use_absolute_path`
/// stay off, as they are by default.
const CONTAINERS: &str = "aac,ac3,aiff,amr,ape,asf,avi,dsf,dts,dtshd,eac3,flac,flv,h264,hevc,matroska,mov,mp3,mpeg,mpegts,mpegvideo,mxf,ogg,tta,w64,wav,wv";

/// `-i file:...` with the limits every input gets.
pub(super) fn input(to: &mut Vec<OsString>, ctx: &Ctx, path: &Path) -> Result<(), Error> {
    push(to, ["-max_pixels"]);
    to.push(ctx.limits.pixels.to_string().into());
    push(to, ["-format_whitelist", CONTAINERS, "-i"]);
    to.push(file(path)?);
    Ok(())
}

#[derive(Debug, Default, Clone)]
pub(super) struct Stream {
    pub index: u32,
    /// "Video", "Audio", "Subtitle", "Data" or "Attachment".
    pub kind: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Bits a second of a picture, 0 if the file does not say.
    pub rate: u64,
    /// A cover picture, not the film.
    pub cover: bool,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Info {
    /// Seconds, 0 if unknown.
    pub duration: f64,
    /// The duration is only FFmpeg's guess from the bit rate.
    pub guessed: bool,
    pub streams: Vec<Stream>,
    /// The stored turn the picture is shown with, counter-clockwise, 0 to 359.
    pub rotation: i32,
    /// Bytes of the file.
    pub size: u64,
}

impl Info {
    /// How long the source says it is, 0 if it does not say for certain.
    pub fn claim(&self) -> f64 {
        if self.guessed { 0.0 } else { self.duration }
    }

    pub fn video(&self) -> Option<&Stream> {
        self.streams.iter().find(|s| s.kind == "Video" && !s.cover)
    }

    pub fn audio(&self) -> impl Iterator<Item = &Stream> {
        self.streams.iter().filter(|s| s.kind == "Audio")
    }

    pub fn subtitles(&self) -> impl Iterator<Item = &Stream> {
        self.streams.iter().filter(|s| s.kind == "Subtitle")
    }

    pub fn cover(&self) -> Option<&Stream> {
        self.streams.iter().find(|s| s.cover)
    }
}

/// Reads what the log says about the first input. Lines of tags are indented further than the
/// lines read here, so text from the file cannot pose as one.
pub(super) fn parse(log: &str) -> Info {
    let mut info = Info::default();
    // Streams tied together, a film and its time code, are listed one step further in.
    let mut grouped = false;
    for line in log.lines() {
        if line.starts_with("Output #") || line.starts_with("Stream mapping") {
            break;
        }
        if line.contains("Estimating duration from bitrate") {
            info.guessed = true;
        } else if let Some(rest) = line.strip_prefix("  Duration: ") {
            info.duration = seconds(rest.split(',').next().unwrap_or(""));
        } else if line.starts_with("  Stream group #0:") {
            grouped = true;
        } else if let Some(rest) = line
            .strip_prefix("  Stream #0:")
            .or_else(|| line.strip_prefix("    Stream #0:").filter(|_| grouped))
        {
            if let Some(stream) = stream(rest) {
                info.streams.push(stream);
            }
        } else if let Some(angle) = rotation(line) {
            info.rotation = angle;
        }
    }
    // FFmpeg turns the picture upright when it recompresses, so the sides swap.
    if info.rotation % 180 == 90
        && let Some(video) = info.streams.iter_mut().find(|s| s.kind == "Video")
    {
        std::mem::swap(&mut video.width, &mut video.height);
    }
    info
}

/// The angle of a line about a stream's display matrix, however FFmpeg names that. A tag cannot
/// pose as one: its line starts with the tag's name.
fn rotation(line: &str) -> Option<i32> {
    let (head, tail) = line.split_once("rotation of ")?;
    let head = head.trim_start().to_ascii_lowercase();
    if !(head.starts_with("display") && head.ends_with("matrix: ")) {
        return None;
    }
    let degrees: f64 = tail.split(' ').next()?.parse().ok()?;
    Some((degrees.round() as i32).rem_euclid(360))
}

fn stream(rest: &str) -> Option<Stream> {
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let index = rest[..digits].parse().ok()?;
    let (kind, detail) = ["Video", "Audio", "Subtitle", "Data", "Attachment"]
        .into_iter()
        .find_map(|kind| Some((kind, rest.split_once(&format!(": {kind}: "))?.1)))?;
    let codec = detail
        .split([' ', ',', '('])
        .next()
        .unwrap_or("")
        .to_owned();
    let mut stream = Stream {
        index,
        kind: kind.into(),
        codec,
        cover: detail.contains("(attached pic)"),
        ..Stream::default()
    };
    if kind == "Video" {
        for part in detail.split(", ") {
            let word = part.split(' ').next().unwrap_or("");
            if stream.width == 0
                && let Some((w, h)) = word.split_once('x')
                && let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>())
            {
                (stream.width, stream.height) = (w, h);
            }
            if let Some(kb) = part
                .split(" (")
                .next()
                .and_then(|p| p.strip_suffix(" kb/s"))
            {
                stream.rate = kb.parse::<u64>().map_or(0, |kb| kb * 1000);
            }
            if let Some(fps) = part.strip_suffix(" fps") {
                stream.fps = fps.parse().unwrap_or(0.0);
            }
        }
    }
    Some(stream)
}

fn seconds(clock: &str) -> f64 {
    let parts: Option<Vec<f64>> = clock.split(':').map(|p| p.trim().parse().ok()).collect();
    parts.map_or(0.0, |p| p.iter().fold(0.0, |all, x| all * 60.0 + x))
}

/// Opens a file and says what it holds. An error if FFmpeg cannot read it.
pub(super) fn probe(ctx: &Ctx, path: &Path) -> Result<Info, Error> {
    let size = fs::metadata(path)?.len();
    let mut all = Vec::new();
    input(&mut all, ctx, path)?;
    // Copying no time at all opens the file and names its streams, decoding nothing.
    push(
        &mut all,
        [
            "-map", "0:v?", "-map", "0:a?", "-map", "0:s?", "-c", "copy", "-t", "0", "-f", "null",
            "-",
        ],
    );
    let log = ctx.media(&all, &mut |_| {}).map_err(|e| {
        if ctx.cancelled() {
            e
        } else {
            Error::new("The file is damaged or not a kind that can be read")
        }
    })?;
    let info = parse(&log);
    if info.video().is_none() && info.audio().next().is_none() {
        return Err(Error::new("There is no picture or sound in the file"));
    }
    Ok(Info { size, ..info })
}

/// One run writing `out`, whose path is added last. A failed run leaves nothing behind.
pub(super) fn write(
    ctx: &Ctx,
    mut all: Vec<OsString>,
    out: &Path,
    duration: f64,
) -> Result<PathBuf, Error> {
    // FFmpeg's own choice of AAC coder encodes one frame for ever when a tone follows seconds of
    // true silence in one channel: it ignores the quantity its caller turns down to make the
    // frame fit. This one, the choice before 9.0, obeys it. Without AAC the option does nothing.
    push(&mut all, ["-aac_coder", "twoloop"]);
    all.push(file(out)?);
    let result = ctx.media(&all, &mut |line| {
        if let Some(us) = line.strip_prefix("out_time_us=")
            && let Ok(us) = us.parse::<f64>()
            && duration > 0.0
        {
            ctx.progress((us / 1e6 / duration).min(0.99) as f32);
        }
    });
    let written = fs::metadata(out).is_ok_and(|m| m.len() > 0);
    match result {
        Ok(_) if written => Ok(out.to_path_buf()),
        other => {
            // Our own half-written file in the output folder.
            let _ = fs::remove_file(out);
            Err(other
                .err()
                .unwrap_or_else(|| Error::new("The file could not be converted")))
        }
    }
}

/// Notes a result that is shorter than the source claims by more than 2 seconds and 2 percent.
/// A length that is not known, 0, says nothing.
pub(super) fn compare(ctx: &Ctx, claim: f64, got: f64) {
    if claim > 0.0 && got > 0.0 && claim - got > (claim * 0.02).max(2.0) {
        ctx.note("The source looks incomplete");
    }
}

/// `write`, then the result is opened again before it counts, and its length compared with
/// `claim`.
pub(super) fn write_checked(
    ctx: &Ctx,
    all: Vec<OsString>,
    out: &Path,
    duration: f64,
    claim: f64,
) -> Result<PathBuf, Error> {
    let path = write(ctx, all, out, duration)?;
    match probe(ctx, &path) {
        Ok(made) => compare(ctx, claim, made.claim()),
        Err(error) => {
            let _ = fs::remove_file(&path);
            return Err(error);
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_turn() {
        for (line, angle) in [
            ("      displaymatrix: rotation of -90.00 degrees", Some(270)),
            ("      Display Matrix: rotation of 90.00 degrees", Some(90)),
            (
                "      displaymatrix: rotation of -180.00 degrees",
                Some(180),
            ),
            (
                "    title           : displaymatrix: rotation of 90.00 degrees",
                None,
            ),
        ] {
            assert_eq!(rotation(line), angle, "{line}");
        }
    }

    #[test]
    fn reads_the_log() {
        let log = "Input #0, mov, from 'x':\n  Metadata:\n    title           : Stream #0:9: Video: no\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 100 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 640x360 [SAR 1:1 DAR 16:9], 90 kb/s, 29.97 fps, 30 tbr (default)\n  Stream #0:1: Audio: aac (LC), 48000 Hz, stereo\n  Stream #0:2: Video: png, rgb24, 20x20, 90k tbr (attached pic)\nOutput #0, null, to 'pipe:':\n  Stream #0:0: Video: wrapped\n";
        let info = parse(log);
        assert_eq!(info.duration, 62.5);
        assert_eq!(info.streams.len(), 3);
        let grouped =
            parse("  Stream group #0:0: Track Reference:\n    Stream #0:0: Video: h264, 8x8\n");
        assert_eq!(grouped.streams.len(), 1);
        let video = info.video().expect("video");
        assert_eq!(
            (video.codec.as_str(), video.width, video.height, video.fps),
            ("h264", 640, 360, 29.97)
        );
        assert_eq!(info.cover().map(|s| s.index), Some(2));
        assert_eq!(info.claim(), 62.5);
        let guess = parse(
            "[mp3 @ 0] Estimating duration from bitrate, this may be inaccurate\n  Duration: 00:01:00.00\n",
        );
        assert_eq!((guess.duration, guess.claim()), (60.0, 0.0));
    }
}
