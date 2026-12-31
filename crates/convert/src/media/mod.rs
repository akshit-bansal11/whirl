//! The media family: video and audio through `whirl-media.exe`, subtitles through our own code.

mod audio;
mod encoders;
mod ffmpeg;
mod subs;
#[cfg(test)]
mod tests;
mod video;

use std::path::PathBuf;

use encoders::{Encoders, name_of};

use crate::{Ctx, Error, Family, Input, Job, Kind, Offer, Setting};

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: SETTINGS,
};

const VIDEO: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "flv", "mpeg", "mpg", "ts", "m2ts", "mts",
    "3gp", "ogv", "vob", "mxf",
];
const AUDIO: &[&str] = &[
    "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma", "aiff", "aif", "amr", "ape", "wv",
    "tta", "dsf", "ac3", "dts", "m4r",
];
const SUBTITLES: &[&str] = &[
    "srt", "ass", "ssa", "vtt", "smi", "sami", "lrc", "ttml", "dfxp",
];

const SETTINGS: &[Setting] = &[
    choice(
        "media.video_quality",
        "Video",
        "Quality",
        &[("high", "High"), ("normal", "Normal"), ("small", "Small")],
        "normal",
    ),
    choice(
        "media.max_height",
        "Video",
        "Largest resolution",
        &[
            ("original", "As the original"),
            ("1080", "1080p"),
            ("720", "720p"),
            ("480", "480p"),
        ],
        "original",
    ),
    number(
        "media.fps",
        "Video",
        "Frame rate (0: as the original)",
        0,
        120,
        0,
    ),
    number(
        "media.email_mb",
        "Video",
        "Size limit for e-mail (MB)",
        1,
        100,
        18,
    ),
    number(
        "media.discord_mb",
        "Video",
        "Size limit for Discord (MB)",
        1,
        500,
        10,
    ),
    choice(
        "media.audio_bitrate",
        "Audio",
        "Bit rate",
        &[
            ("auto", "Automatic"),
            ("96", "96 kbit/s"),
            ("128", "128 kbit/s"),
            ("192", "192 kbit/s"),
            ("256", "256 kbit/s"),
            ("320", "320 kbit/s"),
        ],
        "auto",
    ),
    choice(
        "media.sample_rate",
        "Audio",
        "Sample rate",
        &[
            ("auto", "As the original"),
            ("44100", "44.1 kHz"),
            ("48000", "48 kHz"),
        ],
        "auto",
    ),
    choice(
        "media.channels",
        "Audio",
        "Channels",
        &[("auto", "As the original"), ("1", "Mono"), ("2", "Stereo")],
        "auto",
    ),
];

const fn choice(
    key: &'static str,
    group: &'static str,
    label: &'static str,
    choices: &'static [(&'static str, &'static str)],
    default: &'static str,
) -> Setting {
    Setting {
        key,
        group,
        label,
        input: Input::Choice { choices, default },
    }
}

const fn number(
    key: &'static str,
    group: &'static str,
    label: &'static str,
    min: i64,
    max: i64,
    default: i64,
) -> Setting {
    Setting {
        key,
        group,
        label,
        input: Input::Number { min, max, default },
    }
}

fn all(inputs: &[Kind], of: &[&str]) -> bool {
    !inputs.is_empty() && inputs.iter().all(|k| k.is_any(of))
}

fn joining(mut offer: Offer) -> Offer {
    offer.join = true;
    offer.options(&[
        ("selected", "As selected"),
        ("name", "By name"),
        ("date", "Oldest first"),
    ])
}

const LEVELS: &[(&str, &str)] = &[
    ("light", "Light"),
    ("medium", "Medium"),
    ("strong", "Strong"),
];
const SPEEDS: &[(&str, &str)] = &[
    ("0.5", "0.5x"),
    ("0.75", "0.75x"),
    ("1.25", "1.25x"),
    ("1.5", "1.5x"),
    ("2", "2x"),
    ("4", "4x"),
];

fn needs_choice(mut offer: Offer) -> Offer {
    offer.choose = true;
    offer
}

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    offers_with(inputs, count, encoders::here())
}

/// The offers of a system that has these video encoders. What needs a missing one is left out.
fn offers_with(inputs: &[Kind], count: usize, encoders: Encoders) -> Vec<Offer> {
    let format = Offer::format;
    let tool = Offer::tool;
    if all(inputs, SUBTITLES) {
        return [
            ("srt", "SRT"),
            ("vtt", "VTT"),
            ("ass", "ASS"),
            ("txt", "Text"),
            ("smi", "SMI"),
            ("lrc", "LRC"),
            ("ttml", "TTML"),
        ]
        .into_iter()
        .map(|(id, label)| format(id, label, "FileText"))
        .collect();
    }
    let video = all(inputs, VIDEO);
    if !video && !inputs.iter().all(|k| k.is_any(VIDEO) || k.is_any(AUDIO)) {
        return Vec::new();
    }
    if inputs.is_empty() {
        return Vec::new();
    }
    let mut offers = Vec::new();
    if video {
        let has_h264 = name_of(encoders, "h264").is_some();
        let codecs: Vec<(&str, &str)> = [("h264", "H.264"), ("hevc", "HEVC"), ("av1", "AV1")]
            .into_iter()
            .filter(|(id, _)| name_of(encoders, id).is_some())
            .collect();
        // An MP4 is not made an MP4 again: the first slot makes it smaller, the codecs are a tool.
        if has_h264 {
            offers.push(if all(inputs, &["mp4"]) {
                let smaller = Offer::format("compress", "MP4 smaller", "Minimize2");
                smaller.options(LEVELS)
            } else {
                format("mp4", "MP4", "Video").options(&codecs)
            });
        }
        offers.push(format("gif", "GIF", "Image"));
        offers.push(format("mp3", "MP3", "Music"));
        offers.extend([
            format("mkv", "MKV", "Video"),
            format("webm", "WEBM", "Video"),
        ]);
        // A MOV is made with H.264. An MKV can also be made with VP9.
        if has_h264 {
            offers.push(format("mov", "MOV", "Video"));
        }
    } else {
        offers.push(format("mp3", "MP3", "Music"));
    }
    offers.push(format("m4a", "M4A", "Music").options(&[("aac", "AAC"), ("alac", "Lossless")]));
    offers.push(format("wav", "WAV", "Music"));
    if video {
        offers.extend([
            format("avi", "AVI", "Video"),
            format("webp", "WEBP", "Image"),
            format("audio", "Sound as it is", "Music"),
        ]);
        if has_h264 {
            if all(inputs, &["mp4"]) {
                offers.push(tool("mp4", "Codec", "Video").options(&codecs));
            } else {
                offers.push(tool("compress", "Compress", "Minimize2").options(LEVELS));
            }
            offers.push(needs_choice(
                tool("share", "For sharing", "Mail")
                    .options(&[("email", "E-mail"), ("discord", "Discord")]),
            ));
            offers.push(needs_choice(
                tool("resize", "Resize", "Monitor").options(&[
                    ("1080", "1080p"),
                    ("720", "720p"),
                    ("480", "480p"),
                ]),
            ));
        }
        // These store a turn without encoding, or are made with VP9 or MPEG-4.
        if has_h264 || all(inputs, &["mp4", "m4v", "mov", "mkv", "webm", "avi"]) {
            offers.push(tool("rotate", "Rotate", "RefreshCw").options(&[
                ("right", "Right"),
                ("left", "Left"),
                ("turn", "Upside down"),
            ]));
        }
        offers.push(tool("mute", "Mute", "VolumeX"));
        if count > 1 && has_h264 {
            offers.push(joining(tool("join", "Join", "Files")));
        }
        if has_h264 {
            offers.push(needs_choice(
                tool("speed", "Speed", "Clock").options(SPEEDS),
            ));
        }
        offers.push(tool("frames", "Pictures", "Image").options(&[
            ("second", "One a second"),
            ("ten", "One in 10 s"),
            ("all", "Every frame"),
        ]));
        offers.push(tool("subtitles", "Subtitles", "FileText"));
    } else {
        offers.extend([
            format("flac", "FLAC", "Music"),
            format("ogg", "OGG", "Music"),
            format("opus", "OPUS", "Music"),
            format("m4r", "Ringtone", "Music"),
            format("aac", "AAC", "Music"),
            format("aiff", "AIFF", "Music"),
        ]);
        // Mixed video and audio: only the sound of each.
        if all(inputs, AUDIO) {
            offers.push(tool("compress", "Compress", "Minimize2").options(LEVELS));
            if count > 1 {
                offers.push(joining(tool("join", "Join", "Files")));
            }
            offers.push(tool("mono", "Mono", "Music"));
            offers.push(tool("loudness", "Even loudness", "Sparkles"));
            offers.push(needs_choice(
                tool("speed", "Speed", "Clock").options(SPEEDS),
            ));
        }
    }
    offers
}

pub fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let first = job
        .inputs
        .first()
        .ok_or_else(|| Error::new("There is nothing to convert"))?;
    let kind = Kind::of(first);
    if kind.is_any(SUBTITLES) {
        return subs::run(job, ctx);
    }
    let result = match job.to {
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "m4r" | "aac" | "aiff" | "audio"
        | "mono" | "loudness" => audio::run(job, ctx),
        "compress" | "speed" | "join" if kind.is_any(AUDIO) => audio::run(job, ctx),
        _ => video::run(job, ctx),
    }?;
    ctx.progress(1.0);
    Ok(result)
}

#[cfg(test)]
mod offer_tests {
    use super::*;

    /// Every offer as `id(options)`, tools marked with `*`.
    fn list(encoders: Encoders, extensions: &[&str]) -> String {
        let kinds: Vec<Kind> = extensions.iter().map(|e| Kind::new(e)).collect();
        offers_with(&kinds, kinds.len(), encoders)
            .iter()
            .map(|o| {
                let options: Vec<_> = o.options.iter().map(|c| c.id.to_string()).collect();
                let tool = if o.tool { "*" } else { "" };
                format!("{tool}{}({})", o.id, options.join(","))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn windows_offers_everything() {
        assert_eq!(
            list(encoders::WINDOWS, &["mp4"]),
            "compress(light,medium,strong) gif() mp3() mkv() webm() mov() m4a(aac,alac) wav() \
             avi() webp() audio() *mp4(h264,hevc,av1) *share(email,discord) \
             *resize(1080,720,480) *rotate(right,left,turn) *mute() \
             *speed(0.5,0.75,1.25,1.5,2,4) *frames(second,ten,all) *subtitles()"
        );
        assert_eq!(
            list(encoders::WINDOWS, &["wmv", "mov"]),
            "mp4(h264,hevc,av1) gif() mp3() mkv() webm() mov() m4a(aac,alac) wav() avi() webp() \
             audio() *compress(light,medium,strong) *share(email,discord) \
             *resize(1080,720,480) *rotate(right,left,turn) *mute() *join(selected,name,date) \
             *speed(0.5,0.75,1.25,1.5,2,4) *frames(second,ten,all) *subtitles()"
        );
    }

    #[test]
    fn macos_offers_no_av1() {
        for kinds in [&["mp4"][..], &["wmv", "mov"]] {
            assert_eq!(
                list(encoders::MAC, kinds),
                list(encoders::WINDOWS, kinds).replace(",av1", "")
            );
        }
    }

    #[test]
    fn linux_offers_only_what_needs_no_h264() {
        assert_eq!(
            list(encoders::LINUX, &["mp4"]),
            "gif() mp3() mkv() webm() m4a(aac,alac) wav() avi() webp() audio() \
             *rotate(right,left,turn) *mute() *frames(second,ten,all) *subtitles()"
        );
        // A turned WMV would have to be an H.264 MP4.
        assert_eq!(
            list(encoders::LINUX, &["wmv", "mov"]),
            "gif() mp3() mkv() webm() m4a(aac,alac) wav() avi() webp() audio() *mute() \
             *frames(second,ten,all) *subtitles()"
        );
    }
}
