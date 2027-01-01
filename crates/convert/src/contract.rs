//! The types every family is written against.

use std::borrow::Cow;
use std::cell::Cell;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Map, Value};

/// What an input is, told by its name alone. A family still checks the bytes when it opens one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind(String);

impl Kind {
    /// From an extension without the dot, in any case. Two spellings of a format become one.
    pub fn new(ext: &str) -> Kind {
        let ext = ext.to_ascii_lowercase();
        Kind(match ext.as_str() {
            "jpeg" | "jpe" | "jfif" => "jpg".into(),
            "tif" => "tiff".into(),
            "htm" => "html".into(),
            "yml" => "yaml".into(),
            _ => ext,
        })
    }

    /// The kind of a file; `tar.gz` and its siblings are kept whole.
    pub fn of(path: &Path) -> Kind {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        for whole in ["tar.gz", "tar.bz2", "tar.xz", "tar.zst"] {
            if name.ends_with(&format!(".{whole}")) {
                return Kind::new(whole);
            }
        }
        Kind::new(name.rsplit_once('.').map_or("", |(_, ext)| ext))
    }

    pub fn ext(&self) -> &str {
        &self.0
    }

    pub fn is_any(&self, of: &[&str]) -> bool {
        of.contains(&self.0.as_str())
    }
}

/// A choice in the ring of an offer.
#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    /// What `--option` gets. A sub-option names its parent in it too where the run needs both.
    pub id: Cow<'static, str>,
    pub label: Cow<'static, str>,
    /// Its own icon, a name as in `Offer::icon`. Without one it shows the offer's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<&'static str>,
    /// All inputs go into one job, not one job each.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub join: bool,
    /// A third level, at most 8. A choice that has some is not run itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// Why it cannot be used, in a few words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
    /// A short line about it, such as the size of the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Choice {
    pub fn new(id: impl Into<Cow<'static, str>>, label: impl Into<Cow<'static, str>>) -> Choice {
        Choice {
            id: id.into(),
            label: label.into(),
            icon: None,
            join: false,
            options: Vec::new(),
            off: None,
            note: None,
        }
    }
}

/// One slot of the wheel.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub id: &'static str,
    pub label: &'static str,
    /// An icon of the project's icon library, for example "lib:image" or "lib:docs".
    pub icon: &'static str,
    /// At most 8 are shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// Why the entry cannot be used, in a few words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
    /// A drop on the slot itself does nothing: one of the options has to be taken.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub choose: bool,
    /// Shown on the Edit pages, not on the Convert pages: the file type stays.
    #[serde(skip)]
    pub tool: bool,
    /// Without an option, all inputs go into one job.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub join: bool,
}

impl Offer {
    /// A target format, one job for each input, no options.
    pub fn format(id: &'static str, label: &'static str, icon: &'static str) -> Offer {
        Offer {
            id,
            label,
            icon,
            options: Vec::new(),
            off: None,
            choose: false,
            tool: false,
            join: false,
        }
    }

    /// Like `format`, on the Edit pages.
    pub fn tool(id: &'static str, label: &'static str, icon: &'static str) -> Offer {
        Offer {
            tool: true,
            ..Offer::format(id, label, icon)
        }
    }

    pub fn options(mut self, options: &[(&'static str, &'static str, &'static str)]) -> Offer {
        self.options = options
            .iter()
            .map(|&(id, label, icon)| Choice {
                join: self.join,
                icon: Some(icon),
                ..Choice::new(id, label)
            })
            .collect();
        self
    }
}

/// The kind of control an option of the Settings tab has, and its default.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// (stored value, shown text)
    Choice {
        choices: &'static [(&'static str, &'static str)],
        default: &'static str,
    },
    Number {
        min: i64,
        max: i64,
        default: i64,
    },
    Toggle {
        default: bool,
    },
    Text {
        max: usize,
        default: &'static str,
    },
}

/// One option of the Settings tab, stored in config.json under `convert.<key>`.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// For example "jpg.quality".
    pub key: &'static str,
    /// The heading it is under, for example "JPG".
    pub group: &'static str,
    pub label: &'static str,
    pub input: Input,
}

/// What the person stored. A value that does not fit its option reads as the default.
#[derive(Clone, Copy)]
pub struct Settings<'a> {
    pub values: &'a Map<String, Value>,
    pub list: &'a [Setting],
}

impl Settings<'_> {
    fn input(&self, key: &str) -> Option<Input> {
        self.list.iter().find(|s| s.key == key).map(|s| s.input)
    }

    pub fn number(&self, key: &str) -> i64 {
        let Some(Input::Number { min, max, default }) = self.input(key) else {
            return 0;
        };
        self.values
            .get(key)
            .and_then(Value::as_i64)
            .filter(|n| (min..=max).contains(n))
            .unwrap_or(default)
    }

    pub fn toggle(&self, key: &str) -> bool {
        let Some(Input::Toggle { default }) = self.input(key) else {
            return false;
        };
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    /// The stored value of a choice or a text.
    pub fn text(&self, key: &str) -> &str {
        let stored = self.values.get(key).and_then(Value::as_str);
        match self.input(key) {
            Some(Input::Choice { choices, default }) => stored
                .filter(|s| choices.iter().any(|(value, _)| value == s))
                .unwrap_or(default),
            Some(Input::Text { max, default }) => stored
                .filter(|s| s.chars().count() <= max)
                .unwrap_or(default),
            _ => "",
        }
    }
}

/// The message is shown to the person: plain words, never a path or file content.
#[derive(Debug)]
pub struct Error(pub String);

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        // The full text of an I/O error can hold a path.
        Error(format!(
            "A file could not be read or written ({})",
            error.kind()
        ))
    }
}

/// The bounds every parser keeps to. Inputs cannot be trusted.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Bytes of one input that is read into memory.
    pub input: u64,
    /// Bytes that one input may unpack to.
    pub unpacked: u64,
    pub pixels: u64,
    pub pages: u32,
    /// Nesting of anything that nests.
    pub depth: u32,
}

pub const LIMITS: Limits = Limits {
    input: 512 << 20,
    unpacked: 2 << 30,
    pixels: 120_000_000,
    pages: 2_000,
    depth: 64,
};

/// What one job asks for.
pub struct Job<'a> {
    /// The id of the offer.
    pub to: &'a str,
    /// The id of the choice, if one was taken. Without it the family uses its default.
    pub option: Option<&'a str>,
    /// One file, or all of them for a joining offer or choice. Opened read-only, never changed.
    pub inputs: &'a [PathBuf],
    pub settings: Settings<'a>,
}

/// How often a long step says it is still at work. whirl.exe ends a converter that says nothing
/// for ten minutes.
const BEAT: Duration = Duration::from_secs(30);

/// Whether this line of `-progress` says that the output got further. `seen` holds the last
/// frame count, time and size.
pub(crate) fn advanced(seen: &mut [String; 3], line: &str) -> bool {
    let keys = ["frame=", "out_time_us=", "total_size="];
    let Some(at) = keys.iter().position(|key| line.starts_with(key)) else {
        return false;
    };
    if line.ends_with("=N/A") || seen[at] == line {
        return false;
    }
    seen[at] = line.to_owned();
    true
}

/// What a job may use.
pub struct Ctx<'a> {
    /// The only folder a job writes in.
    pub out: &'a Path,
    pub limits: Limits,
    pub(crate) cancel: &'a AtomicBool,
    pub(crate) report: &'a dyn Fn(f32),
    pub(crate) note: &'a dyn Fn(&str),
    pub(crate) alive: &'a dyn Fn(),
    /// When `alive` was last called.
    pub(crate) beaten: &'a Cell<Option<Instant>>,
}

impl Ctx<'_> {
    /// How far this job is, from 0 to 1.
    pub fn progress(&self, fraction: f32) {
        self.beat();
        (self.report)(fraction.clamp(0.0, 1.0));
    }

    /// Something the person should know about a result that is done, in a few plain words.
    pub fn note(&self, text: &str) {
        (self.note)(text);
    }

    /// Every long loop asks this, so it is also where a sign of life is given.
    pub fn cancelled(&self) -> bool {
        self.beat();
        self.cancel.load(Ordering::Relaxed)
    }

    fn beat(&self) {
        if self.beaten.get().is_none_or(|last| last.elapsed() >= BEAT) {
            self.beaten.set(Some(Instant::now()));
            (self.alive)();
        }
    }

    /// A whole input, if it is within `limits.input`.
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(self.limits.input + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > self.limits.input {
            return Err(Error::new("The file is too large"));
        }
        Ok(bytes)
    }

    /// A free name in the output folder: the stem of `source` with this extension.
    pub fn output(&self, source: &Path, ext: &str) -> PathBuf {
        let stem = source
            .file_stem()
            .map_or_else(|| "file".into(), |s| s.to_string_lossy());
        let stem = stem.strip_suffix(".tar").unwrap_or(&stem);
        let mut path = self.out.join(format!("{stem}.{ext}"));
        let mut n = 1;
        while path.symlink_metadata().is_ok() {
            n += 1;
            path = self.out.join(format!("{stem} ({n}).{ext}"));
        }
        path
    }

    /// Runs `whirl-media.exe`, which lies next to this program. It may open local files only:
    /// the protocol list is set before every `-i`. `tick` gets each line of `-progress`.
    /// Returns what it wrote to stderr, which holds paths: read it, never show it.
    pub fn media(
        &self,
        args: &[std::ffi::OsString],
        tick: &mut dyn FnMut(&str),
    ) -> Result<String, Error> {
        let missing = || Error::new("A part of Whirl is missing. Install Whirl again.");
        let exe = media_program().ok_or_else(missing)?;
        let mut command = Command::new(exe);
        die_with_us(&mut command);
        // Cisco's library, found before the stand-in that lies beside the program.
        if let Some(dir) = crate::addon::openh264() {
            command.env("LD_LIBRARY_PATH", dir);
        }
        command.args(["-hide_banner", "-nostdin", "-n", "-progress", "pipe:1"]);
        for arg in args {
            if arg == "-i" {
                command.args(["-protocol_whitelist", "file,pipe"]);
            }
            command.arg(arg);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stderr = child.stderr.take().ok_or_else(missing)?;
        let errors = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut stderr).take(1 << 20).read_to_end(&mut bytes);
            // A broken file can log without end: the rest is read and dropped, so the encoder
            // never waits for room to write.
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let stdout = child.stdout.take().ok_or_else(missing)?;
        let mut seen = Default::default();
        for line in BufReader::new(stdout).lines() {
            // Not `cancelled()`: an encoder that is stuck goes on printing, and only work that
            // advances may count as a sign of life.
            // No limit on the time: a long video is not a stuck one, and a clock here would count
            // the PC's sleep and send the job on to the software encoder. whirl.exe ends a run
            // that stops advancing.
            if self.cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            let line = line?;
            if advanced(&mut seen, &line) {
                self.beat();
                tick(&line);
            }
        }
        let status = child.wait()?;
        let errors = errors.join().unwrap_or_default();
        if self.cancelled() {
            Err(Error::new("Conversion cancelled"))
        } else if status.success() {
            Ok(errors)
        } else {
            // Shown by the tests only: it holds paths.
            #[cfg(test)]
            eprintln!("{errors}");
            Err(Error::new("The file could not be converted"))
        }
    }
}

/// The one answer for a job this system has no way to do. Its entry is left out of the menu.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn not_here() -> Error {
    Error::new("This is not possible on this system")
}

/// `whirl-media`, if it lies next to this program.
pub(crate) fn media_program() -> Option<PathBuf> {
    let name = format!("whirl-media{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    path.is_file().then_some(path)
}

/// On Windows the job of whirl.exe holds every child. On Linux the child asks to be killed when
/// this program ends; macOS has no such request, and relies on the process group.
pub(crate) fn die_with_us(command: &mut Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `prctl` is safe to call between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}
