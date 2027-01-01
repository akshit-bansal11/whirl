//! PDF pages drawn on Linux by the system's poppler, `pdftoppm` of poppler-utils, as a child
//! process. Nothing of it is shipped; where it is not installed, no page becomes a picture.

use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lopdf::{Document, Object};

use super::edit;
use crate::Error;
use crate::contract::die_with_us;

/// The memory one page may take to draw.
const MEMORY: libc::rlim_t = 2 << 30;
/// The longest one page may take.
const TIME: Duration = Duration::from_secs(60);
const FAILED: &str = "poppler could not draw this PDF";
pub const MISSING: &str = "Needs poppler-utils";

/// `pdftoppm` in a folder of `PATH`. A folder that is not absolute, such as `.`, is not looked
/// in: it could hold anything.
fn find() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("pdftoppm"))
        .find(|tool| {
            tool.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Whether pages can be drawn here.
pub fn installed() -> bool {
    find().is_some()
}

pub struct Pages {
    tool: PathBuf,
    file: Vec<u8>,
    /// The width and height of each page, in points.
    sizes: Vec<(f32, f32)>,
}

impl Pages {
    pub fn open(file: &[u8]) -> Result<Self, Error> {
        let tool = find().ok_or_else(|| Error::new(MISSING))?;
        let document = Document::load_mem(file).map_err(edit::broken)?;
        let sizes = document
            .get_pages()
            .into_values()
            .map(|page| size(&document, page))
            .collect();
        Ok(Self {
            tool,
            file: file.to_vec(),
            sizes,
        })
    }

    /// Page `index` (from 0) as a PNG file at `dpi`.
    pub fn png(&self, index: u32, dpi: u32, max_pixels: u64) -> Result<Vec<u8>, Error> {
        let (w, h) = self
            .sizes
            .get(index as usize)
            .copied()
            .ok_or_else(|| Error::new(FAILED))?;
        let scale = f64::from(dpi) / 72.0;
        if f64::from(w) * scale * f64::from(h) * scale > max_pixels as f64 {
            return Err(Error::new("The page is too large at this DPI"));
        }
        let page = (index + 1).to_string();
        let mut command = Command::new(&self.tool);
        // Numbers and `-`, its standard input: no name of a file, so nothing reads as an option.
        command
            .args(["-png", "-q", "-r", &dpi.to_string()])
            .args(["-f", &page, "-l", &page, "-singlefile", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        die_with_us(&mut command);
        // SAFETY: `setrlimit` is safe to call between fork and exec.
        unsafe {
            command.pre_exec(|| {
                let most = libc::rlimit {
                    rlim_cur: MEMORY,
                    rlim_max: MEMORY,
                };
                libc::setrlimit(libc::RLIMIT_AS, &most);
                Ok(())
            });
        }
        // A PNG is never much larger than its pixels.
        run(command, &self.file, max_pixels.saturating_mul(5), TIME)
    }
}

/// What a page of `pdftoppm` measures: its media box. A page without one is taken for A4.
fn size(document: &Document, page: lopdf::ObjectId) -> (f32, f32) {
    let sides = edit::inherited(document, page, b"MediaBox").and_then(|object| {
        let numbers: Vec<f32> = object
            .as_array()
            .ok()?
            .iter()
            .filter_map(|n| match n {
                Object::Reference(id) => document.get_object(*id).ok()?.as_float().ok(),
                n => n.as_float().ok(),
            })
            .collect();
        match numbers[..] {
            [a, b, c, d] => Some(((c - a).abs(), (d - b).abs())),
            _ => None,
        }
    });
    sides.unwrap_or((595.3, 841.9))
}

/// Runs `command` with `input` on its standard input and gives what it writes, at most `most`
/// bytes and in at most `time`.
fn run(mut command: Command, input: &[u8], most: u64, time: Duration) -> Result<Vec<u8>, Error> {
    let failed = || Error::new(FAILED);
    let mut child = command.spawn().map_err(|_| failed())?;
    let mut to = child.stdin.take().ok_or_else(failed)?;
    let from = child.stdout.take().ok_or_else(failed)?;
    let mut out = Vec::new();
    let end = Instant::now() + time;
    let (read, status) = std::thread::scope(|scope| {
        // A program that stops reading shows in its status.
        scope.spawn(move || {
            let _ = to.write_all(input);
        });
        let out = &mut out;
        let reader = scope.spawn(move || from.take(most).read_to_end(out));
        let status = loop {
            let over = Instant::now() >= end || reader.is_finished();
            match child.try_wait() {
                Ok(None) if !over => std::thread::sleep(Duration::from_millis(10)),
                Ok(Some(status)) => break Some(status),
                _ => {
                    // Done writing, or out of time; a moment to leave by itself first.
                    if Instant::now() < end {
                        std::thread::sleep(Duration::from_millis(200));
                        if let Ok(Some(status)) = child.try_wait() {
                            break Some(status);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        (reader.join(), status)
    });
    let read = read.map_err(|_| failed())?;
    read.map_err(|_| failed())?;
    if status.is_some_and(|s| s.success()) && !out.is_empty() && (out.len() as u64) < most {
        Ok(out)
    } else {
        Err(failed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        command
    }

    #[test]
    fn a_child_is_held_to_its_time_and_size() {
        let started = Instant::now();
        let quick = Duration::from_millis(300);
        assert!(run(shell("exec sleep 30"), b"", 100, quick).is_err());
        assert!(run(shell("exec yes"), b"", 100, quick).is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(
            run(shell("cat"), b"abc", 100, Duration::from_secs(10)).unwrap(),
            b"abc"
        );
    }

    #[test]
    fn pictures_of_pages_are_offered_exactly_when_they_can_be_made() {
        let menu = crate::menu(&["pdf"], 1);
        assert_eq!(menu.contains(MISSING), !installed(), "{menu}");
        if !installed() {
            assert!(Pages::open(b"%PDF-1.7").is_err());
        }
    }
}
