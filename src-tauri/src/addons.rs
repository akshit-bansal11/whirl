//! The add-ons as the rest of Whirl sees them. `whirl-convert.exe` downloads them and checks
//! them, held in a job as for a conversion. Nothing here logs a path.

use std::collections::HashSet;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use whirl_core::addons::{ADDONS, AddOn, Line, present, sweep};

use crate::converter::{self, Job};

/// The most memory a download may take.
const MEMORY: u64 = 512 << 20;
/// The most time reading every file of an add-on to check it may take.
const CHECK_LIMIT: Duration = Duration::from_secs(60);
pub const CANCELLED: &str = "Download cancelled";
const BROKEN: &str = "The download failed. Try again.";

/// `%LOCALAPPDATA%\Whirl\addons`. The uninstaller removes it.
pub fn folder() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Whirl").join("addons"))
}

/// What was checked since Whirl started, by folder and id.
static CHECKED: Mutex<Option<HashSet<(PathBuf, &'static str)>>> = Mutex::new(None);

fn checked() -> MutexGuard<'static, Option<HashSet<(PathBuf, &'static str)>>> {
    CHECKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Has the next use check every add-on again, after a download or a removal.
pub(crate) fn forget() {
    *checked() = None;
}

/// Where the add-on `id` is, if it is installed and complete. The first time after a start this
/// reads all of its files and compares their checksums, so it is not for the main thread or a
/// window's. Ask again before each use: a removal is seen at once.
pub fn installed(id: &str) -> Option<PathBuf> {
    installed_in(&converter::find()?, &folder()?, ADDONS, id)
}

fn installed_in(exe: &Path, dir: &Path, list: &[AddOn], id: &str) -> Option<PathBuf> {
    let addon = whirl_core::addons::find(list, id)?;
    present(dir, list, id)?;
    let key = (dir.to_owned(), addon.id);
    if checked().get_or_insert_default().contains(&key) {
        return Some(dir.to_owned());
    }
    let mut ask = converter::command(exe);
    ask.args(["addon-check", "--id", id, "--dir"]).arg(dir);
    if converter::answer(ask, CHECK_LIMIT).ok()?.trim() != "ok" {
        return None;
    }
    checked().get_or_insert_default().insert(key);
    Some(dir.to_owned())
}

/// Downloads the add-on `id` into `dir` with `exe`. Waits until it is done. Setting `cancelled`
/// ends it. Whatever happens, no half file stays.
pub(crate) fn download(
    exe: &Path,
    dir: &Path,
    id: &str,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    forget();
    let result = run(exe, dir, id, cancelled, on);
    // The job has ended by now, so nothing holds what was left.
    sweep(dir);
    result
}

fn run(
    exe: &Path,
    dir: &Path,
    id: &str,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let mut command = converter::command(exe);
    command
        .args(["addon-get", "--id", id, "--dir"])
        .arg(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let hold = |child: &Child| Job::holding(child, MEMORY);
    let (mut child, job) =
        converter::start(command, b"{}\n".to_vec(), hold).ok_or(converter::MISSING)?;
    let (send, lines) = mpsc::channel();
    if let Some(pipe) = child.stderr.take() {
        thread::spawn(move || {
            converter::each_line(BufReader::new(pipe), |line| send.send(line).is_ok());
        });
    }
    let mut outcome = Err(BROKEN.to_owned());
    let mut read = |line: String| match serde_json::from_str(&line) {
        Ok(Line::Progress { done, total }) => on(done, total),
        Ok(Line::Done) => outcome = Ok(()),
        Ok(Line::Error { message }) => outcome = Err(message),
        Err(_) => {}
    };
    loop {
        if cancelled.load(Ordering::SeqCst) {
            job.end();
            let _ = child.wait();
            return Err(CANCELLED.to_owned());
        }
        match lines.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => read(line),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !matches!(child.try_wait(), Ok(None)) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    // What is still on its way, without waiting for a pipe something else holds.
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(200)) {
        read(line);
    }
    drop(job);
    let _ = child.wait();
    outcome
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::converter::tests::{Temp, fake};

    fn run_fake(name: &str, script: &str, cancel_after: Option<u64>) -> (Temp, Result<(), String>) {
        let dir = Temp::new(name);
        let exe = fake(&dir, script);
        let cancelled = AtomicBool::new(false);
        let result = thread::scope(|scope| {
            if let Some(ms) = cancel_after {
                let cancelled = &cancelled;
                scope.spawn(move || {
                    thread::sleep(Duration::from_millis(ms));
                    cancelled.store(true, Ordering::SeqCst);
                });
            }
            download(&exe, dir.path(), "x", &cancelled, &mut |_, _| {})
        });
        (dir, result)
    }

    const HALF: &str = "echo half> \"%~5\\x.bin.whirl-part\"\r\n";

    #[test]
    fn a_cancel_ends_the_download_and_leaves_no_half_file() {
        let script = format!("{HALF}ping -n 60 127.0.0.1 >nul");
        let (dir, result) = run_fake("addon-cancel", &script, Some(2000));
        assert_eq!(result, Err(CANCELLED.to_owned()));
        assert!(!dir.path().join("x.bin.whirl-part").exists());
    }

    #[test]
    fn a_helper_that_dies_leaves_no_half_file() {
        let (dir, result) = run_fake("addon-dies", &format!("{HALF}exit /b 1"), None);
        assert_eq!(result, Err(BROKEN.to_owned()));
        assert!(!dir.path().join("x.bin.whirl-part").exists());
    }

    #[test]
    fn the_helpers_words_are_passed_on() {
        let script = "echo {\"event\":\"error\",\"message\":\"The disk is full.\"} 1>&2";
        let (_dir, result) = run_fake("addon-says", script, None);
        assert_eq!(result, Err("The disk is full.".to_owned()));
        let (_dir, result) = run_fake("addon-done", "echo {\"event\":\"done\"} 1>&2", None);
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn an_add_on_that_is_not_there_is_not_installed() {
        let dir = Temp::new("addon-none");
        let exe = fake(&dir, "echo ok");
        assert_eq!(installed_in(&exe, dir.path(), ADDONS, "x"), None);
        fs::write(dir.path().join("x.addon.json"), b"{}").expect("record");
        assert_eq!(installed_in(&exe, dir.path(), ADDONS, "x"), None);
    }
}
