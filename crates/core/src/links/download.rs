use super::*;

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
