//! Subtitles with our own readers and writers. Every result is UTF-8.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use crate::{Ctx, Error, Job, Kind};

/// The largest subtitle file that is read.
const MOST: u64 = 16 << 20;
/// The most text all cues may hold together, also what a result may be, and the most cues and
/// time tags on a line. Small files must not grow without end.
const MOST_TEXT: usize = 64 << 20;
const MOST_CUES: usize = 200_000;
const MOST_TAGS: usize = 1_000;
/// How long a line stays when its format does not say.
const UNTIMED: u64 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cue {
    pub start: u64,
    /// Milliseconds.
    pub end: u64,
    /// Lines parted by `\n`; only `<i>`, `<b>` and `<u>` are left as markup.
    pub text: String,
}

fn too_large() -> Error {
    Error::new("The file is too large")
}

/// The one way every reader adds a cue: the bounds are checked before anything is copied.
#[derive(Default)]
struct Cues {
    list: Vec<Cue>,
    text: usize,
}

impl Cues {
    fn push(&mut self, start: u64, end: u64, text: &str) -> Result<(), Error> {
        self.text = self.text.saturating_add(text.len());
        if self.text > MOST_TEXT || self.list.len() >= MOST_CUES {
            return Err(too_large());
        }
        self.list.push(Cue {
            start,
            end,
            text: text.to_owned(),
        });
        Ok(())
    }
}

#[cfg(windows)]
fn code_page(bytes: &[u8]) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            bytes: *const u8,
            count: i32,
            wide: *mut u16,
            room: i32,
        ) -> i32;
    }
    let Ok(count) = i32::try_from(bytes.len()) else {
        return String::new();
    };
    // One byte never makes more than one UTF-16 unit in an ANSI code page.
    let mut wide = vec![0u16; bytes.len()];
    // SAFETY: both buffers are valid for the lengths given with them. 0 is the ANSI code page.
    let written =
        unsafe { MultiByteToWideChar(0, 0, bytes.as_ptr(), count, wide.as_mut_ptr(), count) };
    String::from_utf16_lossy(&wide[..usize::try_from(written).unwrap_or(0)])
}

#[cfg(not(windows))]
fn code_page(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// UTF-8 or UTF-16 by their marks or their look; anything else is in this Windows' code page,
/// which is what old subtitle files were written in.
pub(super) fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], big: bool| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if big {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, false),
        [0xfe, 0xff, rest @ ..] => utf16(rest, true),
        [a, 0, b, 0, ..] if *a != 0 && *b != 0 => utf16(bytes, false),
        [0, a, 0, b, ..] if *a != 0 && *b != 0 => utf16(bytes, true),
        _ => std::str::from_utf8(bytes).map_or_else(|_| code_page(bytes), str::to_owned),
    };
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `h:mm:ss.fff`, `mm:ss,ff` and their like, in milliseconds.
fn clock(text: &str) -> Option<u64> {
    let mut total = 0.0;
    for part in text.trim().replace(',', ".").split(':') {
        let value: f64 = part.parse().ok()?;
        if !(0.0..1e7).contains(&value) {
            return None;
        }
        total = total * 60.0 + value;
    }
    Some((total * 1000.0).round() as u64)
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let name = rest
            .bytes()
            .skip(1)
            .take(9)
            .position(|b| b == b';')
            .map(|end| &rest[1..=end]);
        let found = name.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (found, name) {
            (Some(c), Some(name)) => {
                out.push(c);
                rest = &rest[name.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Removes every tag but italics, bold and underline; `<br>` becomes a new line.
fn untag(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out += &rest[..at];
        rest = &rest[at..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = rest[1..end].trim().to_ascii_lowercase();
        if matches!(tag.as_str(), "i" | "/i" | "b" | "/b" | "u" | "/u") {
            let _ = write!(out, "<{tag}>");
        } else if tag
            .split([' ', '/'])
            .find(|s| !s.is_empty())
            .is_some_and(|name| name == "br" || name == "tt:br")
        {
            out.push('\n');
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

fn tidy(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// SRT and VTT: a line with `-->`, then the text up to an empty line.
fn timed_blocks(text: &str) -> Result<Cues, Error> {
    let mut cues = Cues::default();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some((from, to)) = line.split_once("-->") else {
            continue;
        };
        let to = to.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (clock(from), clock(to)) else {
            continue;
        };
        let body: Vec<&str> = lines
            .by_ref()
            .take_while(|l| !l.trim().is_empty())
            .collect();
        let text = tidy(&entities(&untag(&body.join("\n"))));
        cues.push(start, end, &text)?;
    }
    Ok(cues)
}

/// Removes the `{...}` override blocks of ASS; italics, bold and underline become markup.
fn overrides(body: &str) -> String {
    let mut plain = String::new();
    let mut rest = body;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((block, after)) = after.split_once('}') else {
            break;
        };
        plain += before;
        for code in block.split('\\') {
            if let [tag @ ('i' | 'b' | 'u'), on @ ('0' | '1')] =
                code.chars().collect::<Vec<_>>()[..]
            {
                let slash = if on == '0' { "/" } else { "" };
                let _ = write!(plain, "<{slash}{tag}>");
            }
        }
        rest = after;
    }
    plain + rest
}

/// ASS and SSA: the `Dialogue` lines of the events, in the field order their `Format` names.
fn ass(text: &str) -> Result<Cues, Error> {
    let mut fields: Vec<String> = [
        "layer", "start", "end", "style", "name", "l", "r", "v", "effect", "text",
    ]
    .map(String::from)
    .to_vec();
    let mut events = false;
    let mut cues = Cues::default();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            events = line.eq_ignore_ascii_case("[events]");
        } else if !events {
        } else if let Some(format) = line.strip_prefix("Format:") {
            fields = format
                .split(',')
                .take(32)
                .map(|f| f.trim().to_ascii_lowercase())
                .collect();
        } else if let Some(dialogue) = line.strip_prefix("Dialogue:") {
            // The text is last and may hold commas.
            let parts: Vec<&str> = dialogue.splitn(fields.len(), ',').collect();
            let field = |name: &str| {
                fields
                    .iter()
                    .position(|f| f == name)
                    .and_then(|i| parts.get(i))
                    .copied()
            };
            let (Some(start), Some(end), Some(body)) = (
                field("start").and_then(clock),
                field("end").and_then(clock),
                field("text"),
            ) else {
                continue;
            };
            let plain = overrides(body);
            let text = tidy(
                &plain
                    .replace("\\N", "\n")
                    .replace("\\n", "\n")
                    .replace("\\h", " "),
            );
            cues.push(start, end, &text)?;
        }
    }
    Ok(cues)
}

/// SAMI: each `<SYNC Start=ms>` shows its text until the next one. Of several languages, the
/// first class that appears is taken.
fn smi(text: &str) -> Result<Cues, Error> {
    let lower = text.to_ascii_lowercase();
    let end = lower.find("</body>").unwrap_or(lower.len());
    let marks: Vec<usize> = lower[..end].match_indices("<sync").map(|m| m.0).collect();
    let class = |block: &str| {
        let after = block.split_once("class=")?.1;
        Some(
            after
                .trim_start_matches(['"', '\''])
                .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
                .next()
                .unwrap_or("")
                .to_owned(),
        )
    };
    let mut wanted = None;
    let mut cues = Cues::default();
    let mut open = false;
    for (n, &from) in marks.iter().enumerate() {
        let to = marks.get(n + 1).copied().unwrap_or(end);
        let block = &lower[from..to];
        let Some(start) = block.split_once("start=").and_then(|(_, after)| {
            after
                .trim_start_matches(['"', '\''])
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u64>()
                .ok()
        }) else {
            continue;
        };
        if let Some(class) = class(block)
            && wanted.get_or_insert_with(|| class.clone()) != &class
        {
            continue;
        }
        if open && let Some(last) = cues.list.last_mut() {
            last.end = start;
        }
        let body = text[from..to].split_once('>').map_or("", |(_, b)| b);
        // Line ends in the source mean nothing in HTML.
        let body = tidy(&entities(&untag(&body.replace('\n', " "))));
        open = !body.is_empty();
        if open {
            cues.push(start, start + UNTIMED, &body)?;
        }
    }
    Ok(cues)
}

/// LRC: `[mm:ss.ff]` before a line, several for a line that is sung again.
fn lrc(text: &str) -> Result<Cues, Error> {
    let mut offset: i64 = 0;
    let mut lines: Vec<(u64, &str)> = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(value) = tag.strip_prefix("offset:") {
                offset = value.trim().parse().unwrap_or(0);
            } else if let Some(time) = clock(tag) {
                if times.len() >= MOST_TAGS {
                    return Err(too_large());
                }
                times.push(time);
            }
            rest = after;
        }
        if lines.len() + times.len() > MOST_CUES {
            return Err(too_large());
        }
        let words = rest.trim();
        lines.extend(times.into_iter().map(|time| (time, words)));
    }
    lines.sort_by_key(|l| l.0);
    // A positive offset shows the words sooner.
    let moved = |time: u64| time.saturating_add_signed(offset.saturating_neg());
    let mut cues = Cues::default();
    for (n, (time, words)) in lines.iter().enumerate() {
        let next = lines.get(n + 1).map_or(time + UNTIMED, |l| l.0);
        cues.push(moved(*time), moved(next), words)?;
    }
    Ok(cues)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.match_indices(name).find(|(at, _)| {
        tag[..*at].ends_with([' ', '\n', '\t', ':']) && tag[at + name.len()..].starts_with('=')
    })?;
    let value = &tag[at.0 + name.len() + 1..];
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value[1..].split(quote).next()
}

/// Where a paragraph stops: at its end tag, at the next paragraph if it has none, or at the end.
fn paragraph_end(inner: &str) -> usize {
    let is_paragraph = |at: &usize| {
        let after = &inner.as_bytes()[at + 1..];
        let after = after.strip_prefix(b"/").unwrap_or(after);
        let after = match after.get(..3) {
            Some(prefix) if prefix.eq_ignore_ascii_case(b"tt:") => &after[3..],
            _ => after,
        };
        matches!(after.first(), Some(b'p' | b'P'))
            && after
                .get(1)
                .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
    };
    inner
        .match_indices('<')
        .map(|(at, _)| at)
        .find(is_paragraph)
        .unwrap_or(inner.len())
}

/// TTML: the `<p>` elements. No DTD, no entities of its own, nothing outside the file.
fn ttml(text: &str) -> Result<Cues, Error> {
    let rate = |name: &str, normal: f64| {
        attribute(text, name)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|r| *r > 0.0)
            .unwrap_or(normal)
    };
    let (frames, ticks) = (rate("frameRate", 30.0), rate("tickRate", 1.0));
    let time = |value: &str| -> Option<u64> {
        let units = [
            ("ms", 1.0),
            ("h", 3_600_000.0),
            ("m", 60_000.0),
            ("s", 1000.0),
        ];
        for (suffix, ms) in units
            .into_iter()
            .chain([("f", 1000.0 / frames), ("t", 1000.0 / ticks)])
        {
            if let Some(number) = value.strip_suffix(suffix) {
                return number.parse::<f64>().ok().map(|n| (n * ms) as u64);
            }
        }
        match value.split(':').collect::<Vec<_>>()[..] {
            [h, m, s, f] => Some(
                clock(&format!("{h}:{m}:{s}"))? + (f.parse::<f64>().ok()? * 1000.0 / frames) as u64,
            ),
            _ => clock(value),
        }
    };
    let mut cues = Cues::default();
    let mut rest = text;
    // From each `>` back to the last `<` before it, so no text is gone over twice however many
    // `<` there are.
    while let Some(close) = rest.find('>') {
        let (head, after) = (&rest[..close], &rest[close + 1..]);
        let Some(at) = head.rfind('<') else {
            rest = after;
            continue;
        };
        let tag = &head[at + 1..];
        let name = tag.split([' ', '\n', '\t', '/']).next().unwrap_or("");
        if name != "p" && name != "tt:p" || tag.ends_with('/') {
            rest = after;
            continue;
        }
        let inner = after;
        let (body, after) = inner.split_at(paragraph_end(inner));
        rest = after;
        let Some(start) = attribute(tag, "begin").and_then(time) else {
            continue;
        };
        let end = attribute(tag, "end")
            .and_then(time)
            .or_else(|| attribute(tag, "dur").and_then(time).map(|d| start + d))
            .unwrap_or(start + UNTIMED);
        let text = tidy(&entities(&untag(&body.replace('\n', " "))));
        cues.push(start, end, &text)?;
    }
    Ok(cues)
}

pub(super) fn parse(ext: &str, text: &str) -> Result<Vec<Cue>, Error> {
    let cues = match ext {
        "ass" | "ssa" => ass(text),
        "smi" | "sami" => smi(text),
        "lrc" => lrc(text),
        "ttml" | "dfxp" => ttml(text),
        _ => timed_blocks(text),
    }?;
    let mut cues = cues.list;
    cues.retain(|c| !c.text.is_empty() && c.end >= c.start);
    cues.sort_by_key(|c| c.start);
    Ok(cues)
}

fn stamp(ms: u64, fraction: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{fraction}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escapes the text but keeps italics, bold and underline as markup.
fn marked(text: &str) -> String {
    let mut out = xml(text);
    for tag in ["i", "b", "u", "/i", "/b", "/u"] {
        out = out.replace(&format!("&lt;{tag}&gt;"), &format!("<{tag}>"));
    }
    out
}

/// The text without any markup.
fn bare(text: &str) -> String {
    let mut out = text.to_owned();
    for tag in ["i", "b", "u", "/i", "/b", "/u"] {
        out = out.replace(&format!("<{tag}>"), "");
    }
    out
}

pub(super) fn print(ext: &str, cues: &[Cue]) -> String {
    let mut out = String::new();
    match ext {
        "vtt" => {
            out += "WEBVTT\n\n";
            for c in cues {
                let _ = writeln!(
                    out,
                    "{} --> {}\n{}\n",
                    stamp(c.start, '.'),
                    stamp(c.end, '.'),
                    marked(&c.text)
                );
            }
        }
        "ass" => {
            out += "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
            let time = |ms: u64| {
                format!(
                    "{}:{:02}:{:02}.{:02}",
                    ms / 3_600_000,
                    ms / 60_000 % 60,
                    ms / 1000 % 60,
                    ms % 1000 / 10
                )
            };
            for c in cues {
                // Braces would start an override block.
                let mut text = c
                    .text
                    .replace('{', "(")
                    .replace('}', ")")
                    .replace('\n', "\\N");
                for tag in ["i", "b", "u"] {
                    text = text
                        .replace(&format!("<{tag}>"), &format!("{{\\{tag}1}}"))
                        .replace(&format!("</{tag}>"), &format!("{{\\{tag}0}}"));
                }
                let _ = writeln!(
                    out,
                    "Dialogue: 0,{},{},Default,,0,0,0,,{text}",
                    time(c.start),
                    time(c.end)
                );
            }
        }
        "smi" => {
            out += "<SAMI>\n<HEAD>\n<STYLE TYPE=\"text/css\">\n<!--\n.CC { Name: Subtitles; }\n-->\n</STYLE>\n</HEAD>\n<BODY>\n";
            for (n, c) in cues.iter().enumerate() {
                let text = marked(&c.text).replace('\n', "<br>");
                let _ = writeln!(out, "<SYNC Start={}><P Class=CC>{text}", c.start);
                if cues.get(n + 1).is_none_or(|next| next.start > c.end) {
                    let _ = writeln!(out, "<SYNC Start={}><P Class=CC>&nbsp;", c.end);
                }
            }
            out += "</BODY>\n</SAMI>\n";
        }
        "lrc" => {
            let time = |ms: u64| {
                format!(
                    "{:02}:{:02}.{:02}",
                    ms / 60_000,
                    ms / 1000 % 60,
                    ms % 1000 / 10
                )
            };
            for (n, c) in cues.iter().enumerate() {
                let text = bare(&c.text).replace('\n', " ");
                let _ = writeln!(out, "[{}]{text}", time(c.start));
                if cues.get(n + 1).is_none_or(|next| next.start > c.end) {
                    let _ = writeln!(out, "[{}]", time(c.end));
                }
            }
        }
        "ttml" => {
            out += "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tt xmlns=\"http://www.w3.org/ns/ttml\">\n<body>\n<div>\n";
            for c in cues {
                let _ = writeln!(
                    out,
                    "<p begin=\"{}\" end=\"{}\">{}</p>",
                    stamp(c.start, '.'),
                    stamp(c.end, '.'),
                    xml(&bare(&c.text)).replace('\n', "<br/>")
                );
            }
            out += "</div>\n</body>\n</tt>\n";
        }
        "txt" => {
            for c in cues {
                let _ = writeln!(out, "{}", bare(&c.text));
            }
        }
        _ => {
            for (n, c) in cues.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "{}\n{} --> {}\n{}\n",
                    n + 1,
                    stamp(c.start, ','),
                    stamp(c.end, ','),
                    c.text
                );
            }
        }
    }
    out
}

pub(super) fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let source = &job.inputs[0];
    if fs::metadata(source)?.len() > MOST {
        return Err(Error::new("The file is too large"));
    }
    let cues = parse(Kind::of(source).ext(), &decode(&ctx.read(source)?))?;
    if cues.is_empty() {
        return Err(Error::new("No subtitles were found in the file"));
    }
    let out = ctx.output(source, job.to);
    let text = print(job.to, &cues);
    if text.len() > MOST_TEXT {
        return Err(too_large());
    }
    fs::write(&out, text)?;
    Ok(vec![out])
}
