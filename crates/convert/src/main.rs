//! `whirl-convert menu --count N --ext a,b [-- files...]`, `whirl-convert settings`, `whirl-convert item-icon`,
//! `whirl-convert icon` with the SVG on stdin,
//! `whirl-convert run --to ID [--option ID] --out DIR -- files...`, with the settings as one line on stdin,
//! `whirl-convert addon-get --id ID --dir DIR`, after one line on stdin, and
//! `whirl-convert addon-check --id ID --dir DIR`

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::json;
use whirl_convert::Error;
use whirl_convert::addon::{self, Trust};
use whirl_core::addons::{Line, here};

const USAGE: &str = "Unknown command";

fn line(text: String) {
    // Nobody is left to tell if the pipe is gone.
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

fn command(args: &[OsString]) -> Result<(), Error> {
    let usage = || Error::new(USAGE);
    let (name, rest) = args.split_first().ok_or_else(usage)?;
    let split = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
    let (flags, files) = rest.split_at(split);
    let flag = |wanted: &str| {
        flags
            .as_chunks::<2>()
            .0
            .iter()
            .find(|pair| pair[0] == wanted)
            .map(|pair| &pair[1])
    };
    let text = |wanted: &str| flag(wanted).and_then(|v| v.to_str());
    let out = |text: String| writeln!(std::io::stdout(), "{text}").map_err(Error::from);
    match name.to_str() {
        // Answers on stdout either way: the PNG, or one sentence that says why not.
        Some("item-icon") => {
            let answer = whirl_convert::item_icon::run(std::io::stdin().lock());
            let mut to = std::io::stdout().lock();
            match answer {
                Ok(png) => to.write_all(&png).map_err(Error::from),
                Err(error) => {
                    let _ = to.write_all(error.0.as_bytes());
                    Err(error)
                }
            }
        }
        Some("menu") => {
            let count = text("--count")
                .and_then(|c| c.parse().ok())
                .ok_or_else(usage)?;
            let extensions: Vec<&str> = text("--ext").ok_or_else(usage)?.split(',').collect();
            let files: Vec<PathBuf> = files.iter().skip(1).map(PathBuf::from).collect();
            out(whirl_convert::menu_for(&extensions, count, &files))
        }
        Some("settings") => out(whirl_convert::settings_list()),
        Some("icon") => {
            let mut input = Vec::new();
            // One byte more than is allowed, so that too much is seen.
            std::io::stdin()
                .take(whirl_convert::icon::MAX_IN as u64 + 1)
                .read_to_end(&mut input)?;
            use whirl_convert::icon::{load_fonts, resolve_with};
            // whirl.exe times the drawing from this line on.
            out(resolve_with(&input, load_fonts, || {
                line(json!({"event": "drawing"}).to_string());
            })?)
        }
        // Only what is in the built-in list, by its id: no address can be given.
        Some("addon-get") => {
            let id = text("--id").ok_or_else(usage)?;
            let dir = PathBuf::from(flag("--dir").ok_or_else(usage)?);
            // Sent by whirl.exe when its job holds this program.
            whirl_convert::settings_from(std::io::stdin().lock())?;
            let say = |said: &Line| line(serde_json::to_string(said).unwrap_or_default());
            addon::get(here(), id, &dir, Trust::Real, &mut |done, total| {
                say(&Line::Progress { done, total });
            })?;
            say(&Line::Done);
            Ok(())
        }
        Some("addon-check") => {
            let id = text("--id").ok_or_else(usage)?;
            let dir = PathBuf::from(flag("--dir").ok_or_else(usage)?);
            // On stdout either way: "ok", or why not.
            out(match addon::check(here(), id, &dir) {
                Ok(()) => "ok".to_owned(),
                Err(error) => error.0,
            })
        }
        Some("run") => {
            let files: Vec<PathBuf> = files.iter().skip(1).map(PathBuf::from).collect();
            if files.is_empty() {
                return Err(usage());
            }
            // Nothing is started before this: whirl.exe sends it when its job holds this program.
            let values = whirl_convert::settings_from(std::io::stdin().lock())?;
            whirl_convert::run(
                text("--to").ok_or_else(usage)?,
                text("--option"),
                &files,
                &PathBuf::from(flag("--out").ok_or_else(usage)?),
                &values,
                &line,
            )
        }
        _ => Err(usage()),
    }
}

/// What the job of whirl.exe does on Windows, as far as this program can do it itself: it ends
/// with its parent, its children end with it, and it has a memory limit.
#[cfg(unix)]
fn hold() {
    // SAFETY: plain calls about this process, before any other thread or child exists.
    unsafe {
        libc::setpgid(0, 0);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: as above. macOS does not enforce `RLIMIT_AS`.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        let mut most = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::getrlimit(libc::RLIMIT_AS, &mut most);
        // Only the soft limit: a graphics driver reserves far more, and the engine lifts it.
        most.rlim_cur = most.rlim_max.min(4 << 30);
        libc::setrlimit(libc::RLIMIT_AS, &most);
    }
    #[cfg(target_os = "macos")]
    watch_parent();
}

/// Ends the whole process group when the parent ends.
#[cfg(target_os = "macos")]
fn watch_parent() {
    // SAFETY: plain getters.
    let (parent, group) = unsafe { (libc::getppid(), libc::getpgrp()) };
    std::thread::spawn(move || {
        // SAFETY: one event in and at most one out, both owned here.
        unsafe {
            let queue = libc::kqueue();
            let mut event: libc::kevent = std::mem::zeroed();
            event.ident = parent as libc::uintptr_t;
            event.filter = libc::EVFILT_PROC;
            event.flags = libc::EV_ADD;
            event.fflags = libc::NOTE_EXIT;
            let none = std::ptr::null();
            let mut got: libc::kevent = std::mem::zeroed();
            if libc::kevent(queue, &event, 1, &mut got, 1, none) == 1 {
                libc::killpg(group, libc::SIGKILL);
            }
        }
    });
}

fn main() -> ExitCode {
    #[cfg(unix)]
    hold();
    // A panic message of a parser could hold a path or file content.
    std::panic::set_hook(Box::new(|_| {
        line(json!({"event": "error", "message": "The file could not be converted"}).to_string());
    }));
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match command(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            line(json!({"event": "error", "message": error.0}).to_string());
            ExitCode::FAILURE
        }
    }
}
