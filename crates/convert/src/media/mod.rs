//! The media family: video and audio through `whirl-media.exe`, subtitles through our own code.

mod audio;
mod ffmpeg;
mod subs;
#[cfg(test)]
mod tests;
mod video;

use std::path::PathBuf;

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
        ("selected", "As selected", "ListOrdered"),
        ("name", "By name", "ArrowDownAZ"),
        ("date", "Oldest first", "CalendarArrowDown"),
    ])
}

const LEVELS: &[(&str, &str, &str)] = &[
    ("light", "Light", "SignalLow"),
    ("medium", "Medium", "SignalMedium"),
    ("strong", "Strong", "SignalHigh"),
];
const CODECS: &[(&str, &str, &str)] = &[
    ("h264", "H.264", "FileVideo"),
    ("hevc", "HEVC", "Film"),
    ("av1", "AV1", "Clapperboard"),
];
const SPEEDS: &[(&str, &str, &str)] = &[
    ("0.5", "0.5x", "Snail"),
    ("0.75", "0.75x", "Turtle"),
    ("1.25", "1.25x", "Footprints"),
    ("1.5", "1.5x", "Rabbit"),
    ("2", "2x", "FastForward"),
    ("4", "4x", "Rocket"),
];

fn needs_choice(mut offer: Offer) -> Offer {
    offer.choose = true;
    offer
}

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    let format = Offer::format;
    let tool = Offer::tool;
    if all(inputs, SUBTITLES) {
        return [
            ("srt", "SRT", "Captions"),
            ("vtt", "VTT", "Globe"),
            ("ass", "ASS", "Palette"),
            ("txt", "Text", "FileText"),
            ("smi", "SMI", "MessageSquare"),
            ("lrc", "LRC", "Music"),
            ("ttml", "TTML", "FileCode"),
        ]
        .into_iter()
        .map(|(id, label, icon)| format(id, label, icon))
        .collect();
    }
    let video = all(inputs, VIDEO);
    if !video && !inputs.iter().all(|k| k.is_any(VIDEO) || k.is_any(AUDIO)) {
        return Vec::new();
    }
    if inputs.is_empty() {
        return Vec::new();
    }
    let mp3 = format("mp3", "MP3", "FileMusic");
    let m4a = format("m4a", "M4A", "FileAudio").options(&[
        ("aac", "AAC", "AudioLines"),
        ("alac", "Lossless", "Gem"),
    ]);
    let wav = format("wav", "WAV", "AudioWaveform");
    let mut offers = Vec::new();
    if video {
        let mp4 = format("mp4", "MP4", "FileVideo").options(CODECS);
        // An MP4 is not made an MP4 again without saying with which codec.
        offers.push(if all(inputs, &["mp4"]) {
            needs_choice(mp4)
        } else {
            mp4
        });
        offers.extend([
            format("gif", "GIF", "ImagePlay"),
            mp3,
            format("mkv", "MKV", "Film"),
            format("webm", "WEBM", "Globe"),
            format("mov", "MOV", "Clapperboard"),
            m4a,
            wav,
            format("avi", "AVI", "Video"),
            format("webp", "WEBP", "FileImage"),
            format("audio", "Sound as it is", "Headphones"),
            format("frames", "Pictures", "Images").options(&[
                ("second", "One a second", "Clock"),
                ("ten", "One in 10 s", "Timer"),
                ("all", "Every frame", "Images"),
            ]),
            format("subtitles", "Subtitles", "Captions"),
        ]);
        offers.push(tool("compress", "Compress", "Minimize2").options(LEVELS));
        offers.push(needs_choice(
            tool("share", "For sharing", "Share2").options(&[
                ("email", "E-mail", "Mail"),
                ("discord", "Discord", "MessageCircle"),
            ]),
        ));
        offers.push(needs_choice(
            tool("resize", "Resize", "Scaling").options(&[
                ("1080", "1080p", "Tv"),
                ("720", "720p", "Monitor"),
                ("480", "480p", "Smartphone"),
            ]),
        ));
        offers.extend([crate::turns::rotate(), crate::turns::flip()]);
        offers.push(tool("mute", "Mute", "VolumeX"));
        if count > 1 {
            offers.push(joining(tool("join", "Join", "Files")));
        }
        offers.push(needs_choice(
            tool("speed", "Speed", "Gauge").options(SPEEDS),
        ));
    } else {
        offers.extend([
            mp3,
            m4a,
            wav,
            format("flac", "FLAC", "Gem"),
            format("ogg", "OGG", "Disc3"),
            format("opus", "OPUS", "Radio"),
            format("m4r", "Ringtone", "Bell"),
            format("aac", "AAC", "Music"),
            format("aiff", "AIFF", "AudioLines"),
        ]);
        // Mixed video and audio: only the sound of each.
        if all(inputs, AUDIO) {
            offers.push(tool("compress", "Compress", "Minimize2").options(LEVELS));
            if count > 1 {
                offers.push(joining(tool("join", "Join", "Files")));
            }
            offers.push(tool("mono", "Mono", "Mic"));
            offers.push(tool("loudness", "Even loudness", "Volume2"));
            offers.push(needs_choice(
                tool("speed", "Speed", "Gauge").options(SPEEDS),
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
