//! The add-ons as the rest of Whirl sees them. `whirl-convert.exe` downloads them and checks
//! them, held in a job as for a conversion. Nothing here logs a path.

use std::collections::{BTreeMap, HashSet};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use whirl_core::addons::{AddOn, Line, find, present, stray, sweep};

use crate::converter::{self, Processes};

/// The most memory a download may take.
const MEMORY: u64 = 512 << 20;
/// The most time reading every file of an add-on to check it may take.
const CHECK_LIMIT: Duration = Duration::from_secs(60);
pub const CANCELLED: &str = "Download cancelled";
pub const IN_USE: &str = "In use. Try again when it has finished.";
const UPDATING: &str = "It is being updated or removed. Try again when that has finished.";
pub const NOT_THERE: &str = "The add-on is not installed. Download it on the Add-ons page.";
const UNCHECKED: &str = "The add-on could not be checked. Remove it and download it again.";
const BROKEN: &str = "The download failed. Try again.";

/// What was checked since Whirl started, by folder and id.
static CHECKED: Mutex<Option<HashSet<(PathBuf, &'static str)>>> = Mutex::new(None);

fn checked() -> MutexGuard<'static, Option<HashSet<(PathBuf, &'static str)>>> {
    CHECKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why the last use of each add-on was refused, by folder and id, for its row on the page.
static FAULTS: Mutex<BTreeMap<(PathBuf, String), String>> = Mutex::new(BTreeMap::new());

fn faults() -> MutexGuard<'static, BTreeMap<(PathBuf, String), String>> {
    FAULTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn fault(dir: &Path, id: &str) -> Option<String> {
    faults().get(&(dir.to_owned(), id.to_owned())).cloned()
}

/// Forgets why the last use was refused: something is being done about it.
pub fn forget_fault(dir: &Path, id: &str) {
    faults().remove(&(dir.to_owned(), id.to_owned()));
}

/// Has the next use check every add-on again, after a download or a removal.
pub fn forget() {
    *checked() = None;
}

/// What is in use: by how many, or `None` while one download or removal changes it.
static LOCKS: Mutex<BTreeMap<String, Option<usize>>> = Mutex::new(BTreeMap::new());

fn locks() -> MutexGuard<'static, BTreeMap<String, Option<usize>>> {
    LOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A use of add-ons. While it lives they are not updated or removed.
pub struct Use(Vec<String>);

/// Claims `ids` for a use, all of them or none.
pub fn claim_use(ids: &[&str]) -> Result<Use, String> {
    let mut locks = locks();
    if ids.iter().any(|id| locks.get(*id) == Some(&None)) {
        return Err(UPDATING.to_owned());
    }
    for id in ids {
        if let Some(users) = locks.entry((*id).to_owned()).or_insert(Some(0)) {
            *users += 1;
        }
    }
    Ok(Use(ids.iter().map(|id| (*id).to_owned()).collect()))
}

impl Drop for Use {
    fn drop(&mut self) {
        let mut locks = locks();
        for id in &self.0 {
            if let Some(Some(users)) = locks.get_mut(id) {
                *users -= 1;
                if *users == 0 {
                    locks.remove(id);
                }
            }
        }
    }
}

/// The right to update or remove one add-on.
pub struct Change(String);

pub fn claim_change(id: &str) -> Result<Change, String> {
    let mut locks = locks();
    if locks.contains_key(id) {
        return Err(IN_USE.to_owned());
    }
    locks.insert(id.to_owned(), None);
    Ok(Change(id.to_owned()))
}

impl Drop for Change {
    fn drop(&mut self) {
        locks().remove(&self.0);
    }
}

/// An add-on that is being used.
pub struct Held {
    /// Where its files are.
    pub dir: PathBuf,
    _use: Use,
}

/// What a feature calls before it runs a tool, and keeps until the tool has ended: the add-on
/// `id` of `list` checked as `installed` does it, and held, with what it needs, against Update
/// and Remove.
pub fn hold(
    list: &[AddOn],
    id: &str,
    installed: impl FnOnce(&str) -> Result<PathBuf, String>,
) -> Result<Held, String> {
    let needs = find(list, id).and_then(|addon| addon.needs);
    let ids: Vec<&str> = std::iter::once(id).chain(needs).collect();
    // Claimed first, so that nothing changes it after the check.
    let used = claim_use(&ids)?;
    Ok(Held {
        dir: installed(id)?,
        _use: used,
    })
}

/// Where the add-on `id` is, if it is installed and complete, or why it cannot be used. The
/// first time after a start this reads all of its files and compares their checksums, so it is
/// not for the main thread or a window's. To run a tool, use [`hold`].
pub fn installed(
    system: &impl Processes,
    exe: &Path,
    dir: &Path,
    list: &[AddOn],
    id: &str,
) -> Result<PathBuf, String> {
    let addon = find(list, id).ok_or(NOT_THERE)?;
    present(dir, list, id).ok_or(NOT_THERE)?;
    let result = verify(system, exe, dir, list, addon);
    let key = (dir.to_owned(), id.to_owned());
    match &result {
        Ok(()) => faults().remove(&key),
        Err(why) => faults().insert(key, why.clone()),
    };
    result.map(|()| dir.to_owned())
}

fn verify(
    system: &impl Processes,
    exe: &Path,
    dir: &Path,
    list: &[AddOn],
    addon: &AddOn,
) -> Result<(), String> {
    // Each time: a file can arrive after the checksums were compared.
    if let Some(why) = stray(dir, list) {
        return Err(why);
    }
    let key = (dir.to_owned(), addon.id);
    if checked().get_or_insert_default().contains(&key) {
        return Ok(());
    }
    let mut ask = converter::command(exe);
    ask.args(["addon-check", "--id", addon.id, "--dir"])
        .arg(dir);
    let said = converter::answer(system, ask, CHECK_LIMIT)?;
    match said.trim() {
        "ok" => {
            checked().get_or_insert_default().insert(key);
            Ok(())
        }
        "" => Err(UNCHECKED.to_owned()),
        why => Err(why.to_owned()),
    }
}

/// Downloads the add-on `id` into `dir` with `exe`. Waits until it is done. Setting `cancelled`
/// ends it. Whatever happens, no half file stays.
pub fn download(
    system: &impl Processes,
    exe: &Path,
    dir: &Path,
    id: &str,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    forget();
    let result = run(system, exe, dir, id, cancelled, on);
    // The job has ended by now, so nothing holds what was left.
    sweep(dir);
    result
}

fn run(
    system: &impl Processes,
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
    let (mut child, job) =
        converter::start(command, b"{}\n".to_vec(), |child| system.hold(child, MEMORY))
            .ok_or(converter::MISSING)?;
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

    use whirl_core::addons::ADDONS;

    use super::*;
    use crate::testing::{Fake, Temp, fake};

    /// Waits to be ended, as a long download does.
    const WAIT: (&str, &str) = ("ping -n 60 127.0.0.1 >nul", "exec sleep 60");
    const HALF: (&str, &str) = (
        "echo half> \"%~5\\x.bin.whirl-part\"\r\n",
        "echo half > \"$5/x.bin.whirl-part\"\n",
    );

    fn run_fake(
        name: &str,
        script: (&str, &str),
        cancel_after: Option<u64>,
    ) -> (Temp, Result<(), String>) {
        let dir = Temp::new(name);
        let exe = fake(&dir, script.0, script.1);
        let cancelled = AtomicBool::new(false);
        let result = thread::scope(|scope| {
            if let Some(ms) = cancel_after {
                let cancelled = &cancelled;
                scope.spawn(move || {
                    thread::sleep(Duration::from_millis(ms));
                    cancelled.store(true, Ordering::SeqCst);
                });
            }
            download(&Fake, &exe, dir.path(), "x", &cancelled, &mut |_, _| {})
        });
        (dir, result)
    }

    #[test]
    fn a_cancel_ends_the_download_and_leaves_no_half_file() {
        let script = (
            format!("{}{}", HALF.0, WAIT.0),
            format!("{}{}", HALF.1, WAIT.1),
        );
        let (dir, result) = run_fake("addon-cancel", (&script.0, &script.1), Some(2000));
        assert_eq!(result, Err(CANCELLED.to_owned()));
        assert!(!dir.path().join("x.bin.whirl-part").exists());
    }

    #[test]
    fn a_helper_that_dies_leaves_no_half_file() {
        let script = (
            format!("{}exit /b 1", HALF.0),
            format!("{}exit 1", HALF.1),
        );
        let (dir, result) = run_fake("addon-dies", (&script.0, &script.1), None);
        assert_eq!(result, Err(BROKEN.to_owned()));
        assert!(!dir.path().join("x.bin.whirl-part").exists());
    }

    #[test]
    fn the_helpers_words_are_passed_on() {
        let script = (
            "echo {\"event\":\"error\",\"message\":\"The disk is full.\"} 1>&2",
            "echo '{\"event\":\"error\",\"message\":\"The disk is full.\"}' 1>&2",
        );
        let (_dir, result) = run_fake("addon-says", script, None);
        assert_eq!(result, Err("The disk is full.".to_owned()));
        let script = (
            "echo {\"event\":\"done\"} 1>&2",
            "echo '{\"event\":\"done\"}' 1>&2",
        );
        let (_dir, result) = run_fake("addon-done", script, None);
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn an_add_on_that_is_not_there_is_not_installed() {
        let dir = Temp::new("addon-none");
        let exe = fake(&dir, "echo ok", "echo ok");
        let none = Err(NOT_THERE.to_owned());
        assert_eq!(installed(&Fake, &exe, dir.path(), ADDONS, "x"), none);
        fs::write(dir.path().join("x.addon.json"), b"{}").expect("record");
        assert_eq!(installed(&Fake, &exe, dir.path(), ADDONS, "x"), none);
    }

    /// A TEST ENTRY of one empty file.
    const ONE: &[AddOn] = &[AddOn {
        id: "one",
        group: whirl_core::addons::Group::Video,
        name: "one",
        help: "",
        credit: "",
        needs: None,
        files: &[whirl_core::addons::Download {
            source: whirl_core::addons::Source::Pinned {
                url: "https://github.com/test-only",
                size: 0,
                sha256: [0; 32],
            },
            keep: whirl_core::addons::Keep::File("one"),
        }],
    }];

    #[test]
    fn why_an_add_on_cannot_be_used_is_said_and_kept() {
        let dir = Temp::new("addon-why");
        let exe = fake(
            &dir,
            "echo The file is not right.",
            "echo The file is not right.",
        );
        let folder = dir.path().join("addons");
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("one"), b"").expect("file");
        let record = whirl_core::addons::Record {
            version: String::new(),
            files: vec![whirl_core::addons::Installed {
                name: "one".to_owned(),
                size: 0,
                sha256: [0; 32],
            }],
        };
        let text = serde_json::to_vec(&record).expect("json");
        fs::write(folder.join("one.addon.json"), text).expect("record");
        let why = "The file is not right.".to_owned();
        assert_eq!(
            installed(&Fake, &exe, &folder, ONE, "one"),
            Err(why.clone())
        );
        assert_eq!(fault(&folder, "one"), Some(why));
        fs::write(folder.join("odd.dll"), b"x").expect("stranger");
        let said = installed(&Fake, &exe, &folder, ONE, "one").expect_err("stranger");
        assert!(said.contains("odd.dll"), "{said}");
    }

    #[test]
    fn what_is_in_use_is_not_changed_and_the_other_way_round() {
        let used = claim_use(&["lock-test", "lock-engine"]).expect("use");
        let again = claim_use(&["lock-test"]).expect("a second use");
        assert_eq!(claim_change("lock-test").err(), Some(IN_USE.to_owned()));
        assert_eq!(claim_change("lock-engine").err(), Some(IN_USE.to_owned()));
        drop(used);
        assert!(claim_change("lock-test").is_err(), "still used once");
        drop(again);
        let change = claim_change("lock-test").expect("free");
        assert_eq!(claim_use(&["lock-test"]).err(), Some(UPDATING.to_owned()));
        drop(change);
        assert!(claim_use(&["lock-test"]).is_ok());
    }
}
