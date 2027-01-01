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
        ("selected", "As selected", "lib:list-ordered"),
        ("name", "By name", "lib:sort-az"),
        ("date", "Oldest first", "lib:calendar-arrow-down"),
    ])
}

const LEVELS: &[(&str, &str, &str)] = &[
    ("light", "Light", "lib:signal-low"),
    ("medium", "Medium", "lib:signal-medium"),
    ("strong", "Strong", "lib:signal-high"),
];
const CODECS: &[(&str, &str, &str)] = &[
    ("h264", "H.264", "lib:video"),
    ("hevc", "HEVC", "lib:film"),
    ("av1", "AV1", "lib:clapperboard"),
];
const SPEEDS: &[(&str, &str, &str)] = &[
    ("0.5", "0.5x", "lib:snail"),
    ("0.75", "0.75x", "lib:turtle"),
    ("1.25", "1.25x", "lib:footprints"),
    ("1.5", "1.5x", "lib:rabbit"),
    ("2", "2x", "lib:fast-forward"),
    ("4", "4x", "lib:rocket"),
];

fn needs_choice(mut offer: Offer) -> Offer {
    offer.choose = true;
    offer
}

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    let plain = offers_with(inputs, count, encoders::here());
    if !encoders::can_get_h264() {
        return plain;
    }
    ask_for_h264(plain, offers_with(inputs, count, encoders::LINUX_H264))
}

/// What needs H.264 stays in the menu, switched off, and says how to get it.
fn ask_for_h264(plain: Vec<Offer>, full: Vec<Offer>) -> Vec<Offer> {
    full.into_iter()
        .map(|mut offer| {
            if let Some(as_it_is) = plain.iter().find(|p| p.id == offer.id) {
                return as_it_is.clone();
            }
            offer.options.clear();
            (offer.choose, offer.join) = (false, false);
            offer.off = Some(encoders::GET_H264.to_owned());
            offer
        })
        .collect()
}

/// The offers of a system that has these video encoders. What needs a missing one is left out.
fn offers_with(inputs: &[Kind], count: usize, encoders: Encoders) -> Vec<Offer> {
    let format = Offer::format;
    let tool = Offer::tool;
    if all(inputs, SUBTITLES) {
        return [
            ("srt", "SRT", "lib:captions"),
            ("vtt", "VTT", "lib:globe"),
            ("ass", "ASS", "lib:palette"),
            ("txt", "Text", "lib:docs"),
            ("smi", "SMI", "lib:message-square"),
            ("lrc", "LRC", "lib:music"),
            ("ttml", "TTML", "lib:file-code"),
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
    let can = |codec: &str| name_of(encoders, codec).is_some();
    let has_h264 = can("h264");
    let codecs: Vec<_> = CODECS.iter().copied().filter(|c| can(c.0)).collect();
    let mp3 = format("mp3", "MP3", "lib:file-music");
    let m4a = format("m4a", "M4A", "lib:file-audio")
        .options(&[("aac", "AAC", "lib:music"), ("alac", "Lossless", "lib:gem")]);
    let wav = format("wav", "WAV", "lib:sound-wave");
    let mut offers = Vec::new();
    if video {
        if !codecs.is_empty() {
            let mut mp4 = format("mp4", "MP4", "lib:file-video");
            // One codec left needs no ring.
            if codecs.len() > 1 {
                mp4 = mp4.options(&codecs);
                // An MP4 is not made an MP4 again without saying with which codec.
                mp4.choose = all(inputs, &["mp4"]);
            }
            offers.push(mp4);
        }
        offers.extend([
            format("gif", "GIF", "lib:image-play"),
            mp3,
            format("mkv", "MKV", "lib:film"),
            format("webm", "WEBM", "lib:globe"),
            format("mov", "MOV", "lib:clapperboard"),
            m4a,
            wav,
            format("avi", "AVI", "lib:video"),
            format("webp", "WEBP", "lib:file-image"),
            format("audio", "Sound as it is", "lib:headphones"),
            format("frames", "Pictures", "lib:gallery").options(&[
                ("second", "One a second", "lib:clock"),
                ("ten", "One in 10 s", "lib:timer"),
                ("all", "Every frame", "lib:gallery"),
            ]),
            format("subtitles", "Subtitles", "lib:captions"),
        ]);
        offers.push(tool("compress", "Compress", "lib:compress").options(LEVELS));
        offers.push(needs_choice(
            tool("share", "For sharing", "lib:share").options(&[
                ("email", "E-mail", "lib:mail"),
                ("discord", "Discord", "lib:message"),
            ]),
        ));
        offers.push(needs_choice(
            tool("resize", "Resize", "lib:resize").options(&[
                ("1080", "1080p", "lib:tv"),
                ("720", "720p", "lib:monitor"),
                ("480", "480p", "lib:phone"),
            ]),
        ));
        offers.extend([crate::turns::rotate(), crate::turns::flip()]);
        offers.push(tool("mute", "Mute", "lib:volume-mute"));
        if count > 1 && has_h264 {
            offers.push(joining(tool("join", "Join", "lib:combine")));
        }
        offers.push(needs_choice(
            tool("speed", "Speed", "lib:speedometer").options(SPEEDS),
        ));
        if !has_h264 {
            // A MOV and a shared file are made with H.264 only.
            offers.retain(|o| !matches!(o.id, "mov" | "share"));
            // The other edits are made with VP9, which goes into an MKV where the file's own
            // container has no encoder.
            if !all(inputs, &["mkv", "webm", "avi"]) {
                let edits = ["compress", "resize", "rotate", "flip", "speed"];
                for offer in offers.iter_mut().filter(|o| edits.contains(&o.id)) {
                    for choice in &mut offer.options {
                        choice.note = Some("Saved as MKV".into());
                    }
                }
            }
        }
    } else {
        offers.extend([
            mp3,
            m4a,
            wav,
            format("flac", "FLAC", "lib:equalizer"),
            format("ogg", "OGG", "lib:vinyl"),
            format("opus", "OPUS", "lib:broadcast"),
            format("m4r", "Ringtone", "lib:bell"),
            format("aac", "AAC", "lib:music"),
            format("aiff", "AIFF", "lib:waveform"),
        ]);
        // Mixed video and audio: only the sound of each.
        if all(inputs, AUDIO) {
            offers.push(tool("compress", "Compress", "lib:compress").options(LEVELS));
            if count > 1 {
                offers.push(joining(tool("join", "Join", "lib:combine")));
            }
            offers.push(tool("mono", "Mono", "lib:mono"));
            offers.push(tool("loudness", "Even loudness", "lib:volume-up"));
            offers.push(needs_choice(
                tool("speed", "Speed", "lib:speedometer").options(SPEEDS),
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

    /// Without Cisco's library on a system that could have it: switched off, not gone.
    #[test]
    fn what_needs_h264_says_how_to_get_it() {
        let kinds = [Kind::new("mkv"), Kind::new("mkv")];
        let plain = offers_with(&kinds, 2, encoders::LINUX);
        let full = offers_with(&kinds, 2, encoders::LINUX_H264);
        let shown = ask_for_h264(plain.clone(), full);
        let off: Vec<_> = shown
            .iter()
            .filter(|o| o.off.as_deref() == Some(encoders::GET_H264))
            .map(|o| o.id)
            .collect();
        assert_eq!(off, ["mp4", "mov", "share", "join"]);
        let closed = shown
            .iter()
            .all(|o| o.off.is_none() || o.options.is_empty());
        assert!(closed);
        assert!(plain.iter().all(|p| shown.iter().any(|o| o.id == p.id)));
    }

    /// The Windows menu of videos, entry by entry: what another system lacks never changes it.
    #[test]
    fn windows_offers_everything() {
        assert_eq!(
            list(encoders::WINDOWS, &["mp4"]),
            "mp4(h264,hevc,av1) gif() mp3() mkv() webm() mov() m4a(aac,alac) wav() avi() webp() \
             audio() frames(second,ten,all) subtitles() *compress(light,medium,strong) \
             *share(email,discord) *resize(1080,720,480) *rotate(l90,r90,l180,r180) *flip(h,v) \
             *mute() *speed(0.5,0.75,1.25,1.5,2,4)"
        );
        assert_eq!(
            list(encoders::WINDOWS, &["wmv", "mov"]),
            "mp4(h264,hevc,av1) gif() mp3() mkv() webm() mov() m4a(aac,alac) wav() avi() webp() \
             audio() frames(second,ten,all) subtitles() *compress(light,medium,strong) \
             *share(email,discord) *resize(1080,720,480) *rotate(l90,r90,l180,r180) *flip(h,v) \
             *mute() *join(selected,name,date) *speed(0.5,0.75,1.25,1.5,2,4)"
        );
        let offers = offers_with(&[Kind::new("mp4")], 1, encoders::WINDOWS);
        assert!(offers[0].choose, "an MP4 to MP4 needs a codec");
        let mut choices = offers.iter().flat_map(|o| &o.options);
        assert!(choices.all(|c| c.note.is_none()));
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
    fn linux_offers_only_what_it_can_make() {
        for kinds in [&["mp4"][..], &["wmv", "mov"]] {
            assert_eq!(
                list(encoders::LINUX, kinds),
                "gif() mp3() mkv() webm() m4a(aac,alac) wav() avi() webp() audio() \
                 frames(second,ten,all) subtitles() *compress(light,medium,strong) \
                 *resize(1080,720,480) *rotate(l90,r90,l180,r180) *flip(h,v) *mute() \
                 *speed(0.5,0.75,1.25,1.5,2,4)"
            );
        }
    }
}
