//! Downloading from a dragged link, as pure code: which dropped text is an address, what
//! `yt-dlp -J` answered, what the wheel offers for it, and the command lines. Nothing here
//! starts a program, and everything a site says is untrusted.

use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

use serde_json::Value;

use crate::convert::{Menu, MenuChoice, MenuItem, MenuPage};
use crate::text::web_address;

pub const LOCAL: &str = "Addresses on this PC or network are not downloaded";
/// The most `yt-dlp -J` may say.
pub const MOST_JSON: u64 = 16 << 20;
/// The most entries of a ring.
const RING: usize = 8;
const RATES: [u32; 6] = [96, 128, 160, 192, 256, 320];
/// The icons of the qualities of a video, the highest first: a ring has at most this many.
const SCREENS: [&str; RING] = [
    "Tv",
    "Monitor",
    "Laptop",
    "Tablet",
    "Smartphone",
    "Watch",
    "Minimize",
    "Dot",
];
/// The icons of the subtitle languages, which have nothing to tell them apart but their place.
const LANGUAGES: [&str; RING] = [
    "Captions",
    "MessageSquare",
    "MessageCircle",
    "Type",
    "CaseSensitive",
    "ScrollText",
    "AlignLeft",
    "Bookmark",
];

/// The icon of one of `RATES`, a fuller signal for a higher one.
fn signal(rate: u32) -> &'static str {
    match rate {
        0..=96 => "SignalZero",
        97..=128 => "SignalLow",
        129..=160 => "SignalMedium",
        161..=192 => "SignalHigh",
        193..=256 => "Signal",
        _ => "AudioWaveform",
    }
}

/// What a drag that carries no files carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Web(String),
    /// An address of this PC or the local network, which is refused.
    Local,
}

/// The one address among what a drag offers, best first. Each is taken only when, trimmed, it is
/// one http or https address and nothing else.
pub fn dropped_link(offers: &[&str]) -> Option<Link> {
    let url = offers.iter().find_map(|text| web_address(text))?;
    // Programs disagree on where the host of an address with a backslash ends, and yt-dlp reads
    // instructions of its own out of the second mark.
    if url.contains('\\') || url.to_ascii_lowercase().contains("__youtubedl_smuggle") {
        return None;
    }
    Some(if local(host(&url)) {
        Link::Local
    } else {
        Link::Web(rewritten(&url))
    })
}

/// The address put together again, with scheme and host in lower case.
fn rewritten(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", url));
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    format!(
        "{}://{}{tail}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase()
    )
}

/// The host of an address that `web_address` accepted.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or(rest);
    match authority.strip_prefix('[') {
        Some(six) => six.split(']').next().unwrap_or(six),
        None => authority.split(':').next().unwrap_or(authority),
    }
}

fn local_four(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        // Addresses shared behind a provider.
        || (a == 100 && (64..128).contains(&b))
}

fn local_six(ip: Ipv6Addr) -> bool {
    if let Some(four) = ip.to_ipv4_mapped() {
        return local_four(four);
    }
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || first & 0xfe00 == 0xfc00
        || first & 0xffc0 == 0xfe80
}

/// Whether a typed host means this PC or its network. What a name resolves to, and where a site
/// redirects, cannot be known here.
fn local(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_lowercase();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => return local_four(ip),
        Ok(IpAddr::V6(ip)) => return local_six(ip),
        Err(_) => {}
    }
    // Percent signs, and digits, letters and dots outside ASCII, are read back as other
    // characters further on. Browsers hand over such names in their ASCII form.
    let odd = !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c));
    // `127.1` and `0x7f.0.0.1` are addresses too.
    let last = host.rsplit('.').next().unwrap_or_default();
    let numeric = last.starts_with("0x") || last.chars().all(|c| c.is_ascii_digit());
    odd || numeric
        || !host.contains('.')
        || [".localhost", ".local", ".internal", ".home.arpa", ".lan"]
            .iter()
            .any(|end| host.ends_with(end))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
    Vp9,
    Vp8,
    Aac,
    Opus,
    Vorbis,
    Mp3,
    Other,
}

impl Codec {
    fn of(name: &str) -> Codec {
        let name = name.to_ascii_lowercase();
        let starts = |all: &[&str]| all.iter().any(|p| name.starts_with(p));
        if starts(&["avc", "h264"]) {
            Codec::H264
        } else if starts(&["hvc", "hev", "h265"]) {
            Codec::Hevc
        } else if starts(&["av01", "av1"]) {
            Codec::Av1
        } else if starts(&["vp09", "vp9"]) {
            Codec::Vp9
        } else if starts(&["vp08", "vp8"]) {
            Codec::Vp8
        } else if starts(&["mp4a.6b", "mp4a.69", "mp3"]) {
            Codec::Mp3
        } else if starts(&["mp4a", "aac"]) {
            Codec::Aac
        } else if starts(&["opus"]) {
            Codec::Opus
        } else if starts(&["vorbis"]) {
            Codec::Vorbis
        } else {
            Codec::Other
        }
    }

    fn name(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Hevc => "HEVC",
            Codec::Av1 => "AV1",
            Codec::Vp9 => "VP9",
            Codec::Vp8 => "VP8",
            Codec::Aac => "AAC",
            Codec::Opus => "Opus",
            Codec::Vorbis => "Vorbis",
            Codec::Mp3 => "MP3",
            Codec::Other => "",
        }
    }
}

/// The picture or the sound of a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    Absent,
    /// There, or possibly there, in a codec the site does not name.
    Unknown,
    Is(Codec),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    pub id: String,
    pub video: Track,
    pub audio: Track,
    pub height: Option<u32>,
    pub fps: f64,
    pub size: Option<u64>,
    /// The bit rate of everything, and of the sound, in kbit/s.
    pub rate: f64,
    pub abr: Option<f64>,
    /// How much the site prefers this sound over its other languages.
    pub preference: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    pub lang: String,
    pub name: String,
    pub auto: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub title: String,
    pub formats: Vec<Format>,
    pub subtitles: Vec<Subtitle>,
}

/// What can go back to yt-dlp on its command line.
fn plain(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 100
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

const UNREADABLE: &str = "The answer of the site could not be read";
pub const LIVE: &str = "This is a live stream, which cannot be downloaded";
pub const DRM: &str = "This video is copy protected";
const NOTHING: &str = "The site offers nothing that can be downloaded";

fn format_of(value: &Value) -> Option<Format> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let number = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    let id = text("format_id").filter(|id| plain(id))?;
    // Others need ffmpeg to fetch.
    if !matches!(
        text("protocol"),
        None | Some("http" | "https" | "m3u8" | "m3u8_native" | "http_dash_segments")
    ) {
        return None;
    }
    let track = |codec: &str, ext: &str| match text(codec) {
        Some("none") => Track::Absent,
        Some(name) => Track::Is(Codec::of(name)),
        None if text(ext) == Some("none") => Track::Absent,
        None => Track::Unknown,
    };
    // A streamed sound or a plain file names no codec. Only `video_ext` tells a picture is not there.
    let video = track("vcodec", "video_ext");
    let audio = track("acodec", "");
    if (video, audio) == (Track::Absent, Track::Absent) {
        return None;
    }
    Some(Format {
        id: id.to_owned(),
        video,
        audio,
        height: number("height").map(|n| n.min(100_000.0) as u32),
        fps: number("fps").unwrap_or(0.0),
        size: number("filesize")
            .or_else(|| number("filesize_approx"))
            .map(|n| n as u64),
        rate: number("tbr").unwrap_or(0.0),
        abr: number("abr"),
        preference: value
            .get("language_preference")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    })
}

fn subtitles_of(value: &Value, key: &str, auto: bool) -> Vec<Subtitle> {
    let Some(all) = value.get(key).and_then(Value::as_object) else {
        return Vec::new();
    };
    all.iter()
        .filter(|(lang, _)| plain(lang) && *lang != "live_chat")
        .map(|(lang, list)| Subtitle {
            lang: lang.clone(),
            name: list
                .get(0)
                .and_then(|first| first.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(lang)
                .chars()
                .take(40)
                .collect(),
            auto,
        })
        .collect()
}

/// Reads what `yt-dlp -J` printed. Whatever is missing or of another type is left out.
pub fn parse_listing(json: &str) -> Result<Listing, &'static str> {
    let mut top: Value = serde_json::from_str(json).map_err(|_| UNREADABLE)?;
    let title = top
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .take(300)
        .collect();
    // A page with several videos: the first one, which `--playlist-items 1` then fetches.
    if top.get("_type").and_then(Value::as_str) == Some("playlist") {
        top = top
            .get("entries")
            .and_then(|e| e.get(0))
            .cloned()
            .ok_or(NOTHING)?;
    }
    if top.get("is_live").and_then(Value::as_bool) == Some(true)
        || matches!(
            top.get("live_status").and_then(Value::as_str),
            Some("is_live" | "is_upcoming")
        )
    {
        return Err(LIVE);
    }
    let listed = top.get("formats").and_then(Value::as_array);
    let all: Vec<&Value> = match listed {
        Some(list) => list.iter().take(2000).collect(),
        None => vec![&top],
    };
    let protected = |f: &&Value| f.get("has_drm").and_then(Value::as_bool) == Some(true);
    let formats: Vec<Format> = all
        .iter()
        .filter(|f| !protected(f))
        .filter_map(|f| format_of(f))
        .collect();
    if formats.is_empty() {
        return Err(if all.iter().any(protected) {
            DRM
        } else {
            NOTHING
        });
    }
    let mut subtitles = subtitles_of(&top, "subtitles", false);
    if subtitles.is_empty() {
        subtitles = subtitles_of(&top, "automatic_captions", true);
    }
    Ok(Listing {
        title,
        formats,
        subtitles,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Mp4,
    Webm,
    Mkv,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Webm => "webm",
            Container::Mkv => "mkv",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Container::Mp4 => "MP4",
            Container::Webm => "WEBM",
            Container::Mkv => "MKV",
        }
    }

    /// The one the menu of files has.
    fn icon(self) -> &'static str {
        match self {
            Container::Mp4 => "FileVideo",
            Container::Webm => "Globe",
            Container::Mkv => "Film",
        }
    }

    /// How well a picture of `codec` suits it, the best first. `None`: it does not go in.
    fn picture(self, codec: Codec) -> Option<u8> {
        let order: &[Codec] = match self {
            Container::Mp4 => &[Codec::H264, Codec::Hevc, Codec::Av1, Codec::Vp9],
            Container::Webm => &[Codec::Vp9, Codec::Av1, Codec::Vp8],
            Container::Mkv => &[
                Codec::H264,
                Codec::Vp9,
                Codec::Av1,
                Codec::Hevc,
                Codec::Vp8,
                Codec::Other,
            ],
        };
        order.iter().position(|c| *c == codec).map(|i| i as u8)
    }

    fn sound(self, track: Track) -> Option<u8> {
        let order: &[Codec] = match self {
            Container::Mp4 => &[Codec::Aac, Codec::Opus, Codec::Mp3],
            Container::Webm => &[Codec::Opus, Codec::Vorbis],
            Container::Mkv => &[
                Codec::Opus,
                Codec::Aac,
                Codec::Vorbis,
                Codec::Mp3,
                Codec::Other,
            ],
        };
        match track {
            Track::Absent => Some(0),
            // Streamed sound without a name is AAC or MP3 in practice, never a WEBM codec.
            Track::Unknown => (self != Container::Webm).then_some(order.len() as u8),
            Track::Is(codec) => order.iter().position(|c| *c == codec).map(|i| i as u8),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Mp3,
    M4a,
    Opus,
}

impl Sound {
    pub fn extension(self) -> &'static str {
        match self {
            Sound::Mp3 => "mp3",
            Sound::M4a => "m4a",
            Sound::Opus => "opus",
        }
    }

    /// The one the menu of files has.
    fn icon(self) -> &'static str {
        match self {
            Sound::Mp3 => "FileMusic",
            Sound::M4a => "FileAudio",
            Sound::Opus => "Radio",
        }
    }

    fn codec(self) -> Codec {
        match self {
            Sound::Mp3 => Codec::Mp3,
            Sound::M4a => Codec::Aac,
            Sound::Opus => Codec::Opus,
        }
    }

    fn encoder(self) -> &'static str {
        match self {
            Sound::Mp3 => "libmp3lame",
            Sound::M4a => "aac",
            Sound::Opus => "libopus",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Video(Container),
    /// The codecs are not known: MP4 when the result takes it, otherwise MKV.
    Auto,
    /// A rate in kbit/s, or `None` to keep the sound as it is.
    Sound(Sound, Option<u32>),
    Subtitles {
        lang: String,
        auto: bool,
    },
}

/// What one entry of the wheel downloads.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Format ids. A format with both, or the only one, is `video`; separate sound is `audio`.
    pub video: Option<String>,
    pub audio: Option<String>,
    pub output: Output,
    /// Expected bytes of each of the two, where the site says.
    pub sizes: [Option<u64>; 2],
}

fn better(a: &Format, b: &Format) -> std::cmp::Ordering {
    (a.preference, a.abr.unwrap_or(a.rate))
        .partial_cmp(&(b.preference, b.abr.unwrap_or(b.rate)))
        .unwrap_or(std::cmp::Ordering::Equal)
}

fn sounds(listing: &Listing) -> impl Iterator<Item = &Format> {
    listing.formats.iter().filter(|f| f.video == Track::Absent)
}

/// The best separate sound that goes into `container`.
fn sound_for(listing: &Listing, container: Container) -> Option<&Format> {
    sounds(listing)
        .filter_map(|f| Some((container.sound(f.audio)?, f)))
        .min_by(|(rank, a), (other, b)| {
            (b.preference, *rank)
                .cmp(&(a.preference, *other))
                .then_with(|| better(b, a))
        })
        .map(|(_, f)| f)
}

/// A picture and its sound that go into `container` as they are.
fn pair<'a>(
    listing: &'a Listing,
    video: &'a Format,
    container: Container,
) -> Option<(u8, &'a Format, Option<&'a Format>)> {
    let Track::Is(codec) = video.video else {
        return None;
    };
    let rank = container.picture(codec)?;
    if video.audio != Track::Absent {
        container.sound(video.audio)?;
        return Some((rank, video, None));
    }
    let sound = sound_for(listing, container);
    // Never a silent file of a video that has sound.
    if sound.is_none() && sounds(listing).next().is_some() {
        return None;
    }
    Some((rank, video, sound))
}

/// The best pair of each height that goes into `container`, the highest first.
fn heights(listing: &Listing, container: Container) -> Vec<(u32, &Format, Option<&Format>)> {
    let mut all: Vec<_> = listing
        .formats
        .iter()
        .filter_map(|f| Some((f.height?, pair(listing, f, container)?)))
        .collect();
    all.sort_by(|(a, x), (b, y)| {
        b.cmp(a)
            .then(x.0.cmp(&y.0))
            .then(y.1.fps.total_cmp(&x.1.fps))
            .then(y.1.rate.total_cmp(&x.1.rate))
    });
    all.dedup_by_key(|(height, _)| *height);
    all.into_iter()
        .take(RING)
        .map(|(height, (_, video, sound))| (height, video, sound))
        .collect()
}

fn size_of(bytes: u64) -> String {
    let mb = bytes.div_ceil(1_000_000);
    if mb >= 1000 {
        format!("{}.{} GB", mb / 1000, mb % 1000 / 100)
    } else {
        format!("{mb} MB")
    }
}

fn video_plan(video: &Format, sound: Option<&Format>, output: Output) -> Plan {
    Plan {
        video: Some(video.id.clone()),
        audio: sound.map(|s| s.id.clone()),
        output,
        sizes: [video.size, sound.and_then(|s| s.size)],
    }
}

fn best(listing: &Listing) -> Plan {
    let mkv = heights(listing, Container::Mkv);
    let mp4 = heights(listing, Container::Mp4);
    if let Some(&(height, video, sound)) = mkv.first() {
        // MP4 only when it loses neither height nor frames.
        return match mp4.first() {
            Some(&(other, v, s)) if other == height && v.fps >= video.fps => {
                video_plan(v, s, Output::Video(Container::Mp4))
            }
            _ => video_plan(video, sound, Output::Video(Container::Mkv)),
        };
    }
    // Nothing is known of the codecs. The last format is the one yt-dlp likes best.
    let pictured = listing.formats.iter().filter(|f| f.video != Track::Absent);
    match pictured.max_by_key(|f| f.height) {
        Some(video) => {
            let sound = (video.audio == Track::Absent)
                .then(|| sounds(listing).max_by(|a, b| better(a, b)))
                .flatten();
            video_plan(video, sound, Output::Auto)
        }
        // Sound only.
        None => {
            let sound = sounds(listing).max_by(|a, b| better(a, b));
            let format = match sound.map(|s| s.audio) {
                Some(Track::Is(Codec::Mp3)) => Sound::Mp3,
                Some(Track::Is(Codec::Opus)) => Sound::Opus,
                _ => Sound::M4a,
            };
            Plan {
                video: None,
                audio: sound.map(|s| s.id.clone()),
                output: Output::Sound(format, None),
                sizes: [None, sound.and_then(|s| s.size)],
            }
        }
    }
}

struct Plans(Vec<Plan>);

impl Plans {
    fn choice(
        &mut self,
        label: String,
        icon: &str,
        note: Option<String>,
        plan: Plan,
    ) -> MenuChoice {
        let id = self.0.len().to_string();
        self.0.push(plan);
        MenuChoice {
            id,
            label,
            icon: Some(icon.to_owned()),
            join: false,
            options: Vec::new(),
            off: None,
            note,
        }
    }
}

fn group(
    id: &str,
    label: &str,
    icon: &str,
    options: Vec<MenuChoice>,
    off: Option<String>,
) -> MenuChoice {
    MenuChoice {
        id: id.to_owned(),
        label: label.to_owned(),
        icon: Some(icon.to_owned()),
        join: false,
        options,
        off,
        note: None,
    }
}

fn item(id: &str, label: &str, icon: &str, choose: bool, options: Vec<MenuChoice>) -> MenuItem {
    MenuItem {
        id: id.to_owned(),
        label: label.to_owned(),
        icon: icon.to_owned(),
        options,
        choose,
        join: false,
        off: None,
    }
}

fn video_ring(listing: &Listing, plans: &mut Plans) -> Vec<MenuChoice> {
    [Container::Mp4, Container::Webm, Container::Mkv]
        .into_iter()
        .map(|container| {
            let options: Vec<_> = heights(listing, container)
                .into_iter()
                .zip(SCREENS)
                .map(|((height, video, sound), icon)| {
                    let mut note = Vec::new();
                    let size = video
                        .size
                        .map(|v| v + sound.and_then(|s| s.size).unwrap_or(0));
                    if let Some(size) = size {
                        note.push(size_of(size));
                    }
                    if let Track::Is(codec) = video.video {
                        note.extend(Some(codec.name().to_owned()).filter(|n| !n.is_empty()));
                    }
                    if video.fps > 30.5 {
                        note.push(format!("{:.0}fps", video.fps));
                    }
                    let note = Some(note.join(" ")).filter(|n| !n.is_empty());
                    let plan = video_plan(video, sound, Output::Video(container));
                    plans.choice(format!("{height}p"), icon, note, plan)
                })
                .collect();
            let off = options
                .is_empty()
                .then(|| format!("No {} without re-encoding", container.label()));
            let id = container.extension();
            group(id, container.label(), container.icon(), options, off)
        })
        .collect()
}

fn audio_ring(listing: &Listing, plans: &mut Plans) -> Vec<MenuChoice> {
    let mut sources: Vec<&Format> = sounds(listing).collect();
    let separate = !sources.is_empty();
    if !separate {
        sources = listing
            .formats
            .iter()
            .filter(|f| f.audio != Track::Absent)
            .collect();
    }
    let preferred = sources.iter().map(|f| f.preference).max().unwrap_or(0);
    sources.retain(|f| f.preference == preferred);
    // With a picture in it, the smallest of the best sounding is fetched.
    let loudest = |a: &&&Format, b: &&&Format| better(a, b).then(b.rate.total_cmp(&a.rate));
    let Some(&best) = sources.iter().max_by(loudest) else {
        return Vec::new();
    };
    let known = best
        .abr
        .or_else(|| separate.then_some(best.rate).filter(|r| *r > 0.0));
    let rates: Vec<u32> = match known {
        Some(rate) => {
            // A site's 129 is 128.
            let cap = RATES
                .into_iter()
                .find(|step| f64::from(*step) >= rate * 0.97)
                .unwrap_or(320);
            RATES.into_iter().filter(|step| *step <= cap).collect()
        }
        None => vec![128, 192],
    };
    [Sound::Mp3, Sound::M4a, Sound::Opus]
        .into_iter()
        .map(|sound| {
            let plan = |source: &Format, rate| Plan {
                video: None,
                audio: Some(source.id.clone()),
                output: Output::Sound(sound, rate),
                sizes: [None, source.size],
            };
            let mut options = Vec::new();
            let original = sources
                .iter()
                .filter(|f| f.audio == Track::Is(sound.codec()))
                .max_by(loudest);
            if let Some(&original) = original {
                let plan = plan(original, None);
                options.push(plans.choice("Original".to_owned(), "Gem", None, plan));
            }
            for &rate in &rates {
                // Eight places.
                if options.len() < RING {
                    let label = format!("{rate} kbps");
                    let plan = plan(best, Some(rate));
                    options.push(plans.choice(label, signal(rate), None, plan));
                }
            }
            let id = sound.extension();
            group(id, &id.to_uppercase(), sound.icon(), options, None)
        })
        .collect()
}

/// Whether `lang` is the language `wanted`, in any of its regions.
fn is(lang: &str, wanted: &str) -> bool {
    lang.split(['-', '_'])
        .next()
        .is_some_and(|l| l.eq_ignore_ascii_case(wanted))
}

fn subtitle_ring(listing: &Listing, language: &str, plans: &mut Plans) -> Vec<MenuChoice> {
    let mut all: Vec<&Subtitle> = listing.subtitles.iter().collect();
    all.sort_by_key(|s| {
        let rank = if is(&s.lang, language) {
            0
        } else if is(&s.lang, "en") {
            1
        } else {
            2
        };
        (rank, s.lang.clone())
    });
    all.into_iter()
        .zip(LANGUAGES)
        .map(|(s, icon)| {
            let plan = Plan {
                video: None,
                audio: None,
                output: Output::Subtitles {
                    lang: s.lang.clone(),
                    auto: s.auto,
                },
                sizes: [None, None],
            };
            let note = s.auto.then(|| "auto".to_owned());
            plans.choice(s.name.clone(), icon, note, plan)
        })
        .collect()
}

/// The wheel for a listing. The option id of each leaf, and of "Best quality", is the place of
/// its plan in the list. `language` is that of Windows, as "de".
pub fn menu(listing: &Listing, language: &str) -> (Menu, Vec<Plan>) {
    let mut plans = Plans(vec![best(listing)]);
    let mut items = vec![item("best", "Best quality", "Sparkles", false, Vec::new())];
    if listing.formats.iter().any(|f| f.video != Track::Absent) {
        let video = video_ring(listing, &mut plans);
        // Without heights and codecs there is nothing to choose between.
        if video.iter().any(|c| c.off.is_none()) {
            items.push(item("video", "Video", "Video", true, video));
        }
    }
    let audio = audio_ring(listing, &mut plans);
    if !audio.is_empty() {
        items.push(item("audio", "Audio", "Music", true, audio));
    }
    let subtitles = subtitle_ring(listing, language, &mut plans);
    if !subtitles.is_empty() {
        items.push(item("subtitles", "Subtitles", "FileText", true, subtitles));
    }
    let page = MenuPage {
        title: "Download".to_owned(),
        items,
    };
    (Menu { pages: vec![page] }, plans.0)
}

/// The id of the one entry when the download tools are not there.
pub const GET_TOOLS: &str = "get-tools";

pub fn tools_menu() -> Menu {
    let items = vec![item(
        GET_TOOLS,
        "Get the download tools",
        "Download",
        false,
        Vec::new(),
    )];
    Menu {
        pages: vec![MenuPage {
            title: "Download".to_owned(),
            items,
        }],
    }
}

/// What every run of yt-dlp is given. No configuration, plugin, outside program or code of its
/// own choosing; no cookies, logins or playlists.
fn common_args(qjs: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-exec",
        "--no-remote-components",
        "--fixup",
        "never",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--windows-filenames",
        "--newline",
        "--no-cache-dir",
        "--encoding",
        "utf-8",
        "--socket-timeout",
        "20",
        "--retries",
        "2",
        "--extractor-retries",
        "1",
        "--fragment-retries",
        "3",
        "--no-js-runtimes",
        "--js-runtimes",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    let mut runtime = OsString::from("quickjs:");
    runtime.push(qjs);
    args.push(runtime);
    args
}

pub fn list_args(qjs: &Path, url: &str) -> Vec<OsString> {
    let mut args = common_args(qjs);
    args.extend(["-J", "--", url].map(OsString::from));
    args
}

const PROGRESS: &str = "download:WP|%(info.format_id)s|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.fragment_index)s|%(progress.fragment_count)s";
const DONE: &str = "after_move:DONE|%(filepath)s";

/// The command line that fetches what `plan` needs into `folder`, as `part.<format id>.<ext>`.
pub fn fetch_args(qjs: &Path, url: &str, plan: &Plan, folder: &Path) -> Vec<OsString> {
    let mut args = common_args(qjs);
    args.push("--paths".into());
    args.push(folder.into());
    // A fragment left out would make a broken file.
    args.push("--abort-on-unavailable-fragments".into());
    if let Output::Subtitles { lang, auto } = &plan.output {
        let write = if *auto {
            "--write-auto-subs"
        } else {
            "--write-subs"
        };
        args.extend(
            [
                "--skip-download",
                write,
                "--sub-langs",
                lang,
                "--sub-format",
                "vtt/srt/best",
                "-o",
                "part.%(ext)s",
            ]
            .map(OsString::from),
        );
    } else {
        // Never "+": joining that way needs ffmpeg.
        let formats: Vec<String> = plan
            .video
            .iter()
            .chain(&plan.audio)
            .map(|id| format!("all[format_id='{id}']"))
            .collect();
        args.extend(
            [
                "-f",
                &formats.join(","),
                "-o",
                "part.%(format_id)s.%(ext)s",
                "--no-mtime",
                "--no-simulate",
                "--progress",
                "--progress-delta",
                "0.5",
                "--progress-template",
                PROGRESS,
                "--print",
                DONE,
            ]
            .map(OsString::from),
        );
    }
    args.extend(["--", url].map(OsString::from));
    args
}

/// The file a line says is complete.
pub fn done_path(line: &str) -> Option<&str> {
    line.strip_prefix("DONE|")
}

/// How far the fetching is, over every file of a plan.
#[derive(Debug, Default)]
pub struct Progress {
    /// Format id, fraction, bytes so far, bytes in all.
    parts: Vec<(String, f64, u64, Option<u64>)>,
    /// The highest fraction said: the bar never goes back.
    said: f64,
}

/// What is left of the bar for the joining after the download.
pub const FETCHED: f64 = 0.9;

impl Progress {
    pub fn new(plan: &Plan) -> Progress {
        let parts = [&plan.video, &plan.audio]
            .into_iter()
            .zip(plan.sizes)
            .filter_map(|(id, size)| Some((id.clone()?, 0.0, 0, size)))
            .collect();
        Progress { parts, said: 0.0 }
    }

    /// Takes a line of yt-dlp. The fraction and "12 of 240 MB", or nothing for any other line.
    pub fn line(&mut self, line: &str) -> Option<(f64, String)> {
        let mut fields = line.strip_prefix("WP|")?.split('|');
        let id = fields.next()?;
        let finished = fields.next()? == "finished";
        let mut number = || {
            fields
                .next()
                .and_then(|f| f.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        let (done, total, estimate, fragment, fragments) =
            (number(), number(), number(), number(), number());
        let part = self.parts.iter_mut().find(|p| p.0 == id)?;
        if let Some(done) = done {
            part.2 = done as u64;
        }
        if let Some(total) = total.filter(|t| *t > 0.0) {
            part.3 = Some(total as u64);
        }
        // Bytes when the whole is known, else the pieces, else what yt-dlp guesses.
        let fraction = if finished {
            Some(1.0)
        } else if let Some(total) = total.filter(|t| *t > 0.0) {
            done.map(|d| d / total)
        } else if let Some(all) = fragments.filter(|n| *n > 0.0) {
            fragment.map(|f| f / all)
        } else {
            let whole = estimate.or(part.3.map(|s| s as f64)).filter(|t| *t > 0.0);
            done.zip(whole).map(|(d, t)| d / t)
        };
        if let Some(fraction) = fraction {
            part.1 = fraction.clamp(0.0, 1.0);
        }
        Some(self.now())
    }

    fn now(&mut self) -> (f64, String) {
        let sized: Option<u64> = self.parts.iter().map(|p| p.3).sum();
        let fraction = match sized.filter(|s| *s > 0) {
            Some(all) => {
                self.parts
                    .iter()
                    .map(|p| p.1 * p.3.unwrap_or(0) as f64)
                    .sum::<f64>()
                    / all as f64
            }
            None => self.parts.iter().map(|p| p.1).sum::<f64>() / self.parts.len().max(1) as f64,
        };
        self.said = self.said.max(fraction * FETCHED);
        let done: u64 = self.parts.iter().map(|p| p.2).sum();
        let mb = |bytes: u64| bytes / 1_000_000;
        let amount = match sized {
            Some(all) if all >= 1_000_000 => format!("{} of {} MB", mb(done.min(all)), mb(all)),
            _ if done >= 1_000_000 => format!("{} MB", mb(done)),
            _ => String::new(),
        };
        (self.said, amount)
    }
}

/// The arguments of `whirl-media.exe` that make `out` from the fetched files. It never
/// re-encodes a picture.
pub fn media_args(output: &Output, inputs: &[&Path], out: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
        "-y",
    ]
    .map(OsString::from)
    .into();
    for input in inputs {
        args.push("-i".into());
        args.push(input.into());
    }
    let mut add = |all: &[&str]| args.extend(all.iter().map(OsString::from));
    match output {
        Output::Video(_) | Output::Auto => {
            if inputs.len() > 1 {
                add(&["-map", "0:v:0", "-map", "1:a:0"]);
            } else {
                add(&["-map", "0:v:0", "-map", "0:a:0?"]);
            }
            add(&["-c", "copy"]);
        }
        Output::Sound(sound, rate) => {
            add(&["-vn", "-map", "0:a:0", "-c:a"]);
            match rate {
                Some(rate) => add(&[sound.encoder(), "-b:a", &format!("{rate}k")]),
                None => add(&["copy"]),
            }
        }
        Output::Subtitles { .. } => {}
    }
    args.push(out.into());
    args
}

const FULL: &str = "The disk is full";
pub const FAILED: &str = "The download failed. Try updating the download tools in Settings";

/// What to say for what yt-dlp or whirl-media wrote when it failed. Never their own words.
pub fn message(errors: &str) -> &'static str {
    let lower: String = errors
        .lines()
        .filter(|l| !l.starts_with("WARNING"))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    let has = |all: &[&str]| all.iter().any(|s| lower.contains(s));
    if has(&["drm"]) {
        DRM
    } else if has(&[
        "live event",
        "is live",
        "live stream",
        "livestream",
        "premieres in",
    ]) || has(&["m3u8 download detected but ffmpeg"])
    {
        LIVE
    } else if has(&[
        "not a bot",
        "captcha",
        "error 429",
        "too many requests",
        "error 403",
    ]) {
        "The site refused. Try again later, or update the download tools in Settings"
    } else if has(&[
        "sign in",
        "log in",
        "login",
        "private video",
        "members-only",
        "error 401",
    ]) || has(&["confirm your age", "age-restricted", "--cookies"])
    {
        "The site asks for a login, which Whirl does not do"
    } else if has(&[
        "error 404",
        "error 410",
        "video unavailable",
        "has been removed",
    ]) || has(&["video is not available", "does not exist"])
    {
        "The video is gone or not available here"
    } else if has(&["unsupported url"]) {
        "Whirl cannot download from this site"
    } else if has(&[
        "no space left",
        "errno 28",
        "disk is full",
        "not enough space",
    ]) {
        FULL
    } else if has(&[
        "getaddrinfo",
        "failed to resolve",
        "connection",
        "timed out",
    ]) || has(&[
        "network is unreachable",
        "errno 10054",
        "errno 10060",
        "errno 10061",
    ]) {
        "No connection. Check the internet and try again"
    } else if has(&["requested format is not available"]) {
        "That quality is not there any more. Drop the link again"
    } else if has(&[
        "unable to extract",
        "please report this issue",
        "nsig",
        "signature",
    ]) {
        "The download tools may be out of date. Update them in Settings"
    } else {
        FAILED
    }
}

/// A title as a file name Windows takes, without extension.
pub fn file_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let joined = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(120).collect();
    let name = cut.trim_matches([' ', '.']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (stem.chars().count() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c)));
    match name {
        "" => "video".to_owned(),
        name if device => format!("_{name}"),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests;
