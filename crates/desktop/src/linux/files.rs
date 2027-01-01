//! The folders, the files and the programs Whirl starts, as Linux does them: what
//! `whirl_app::converter` asks of a system, the bin and the addresses of dragged files.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::OnceLock;

use whirl_app::addons::{self, Held};
use whirl_app::converter::{self, Files, Processes, Tree};
use whirl_app::places::Places;
use whirl_app::video::{self, Downloader, Tools, Unready};
use whirl_core::addons::{VIDEO, folder, here, present};
use whirl_core::convert::candidate;
use whirl_core::links::{Link, dropped_link, host};

use super::{desktop, sys};

/// The most copies of one name that are tried.
const MAX_NAMES: u32 = 999;

static PLACES: OnceLock<Places> = OnceLock::new();

pub fn set_places(places: Places) {
    let _ = PLACES.set(places);
}

/// Where the person's own icons and the pictures of items are.
pub fn icons() -> Option<PathBuf> {
    PLACES.get().map(|places| places.data.join("icons"))
}

pub fn places() -> Option<Places> {
    PLACES.get().map(|places| Places {
        config: places.config.clone(),
        data: places.data.clone(),
    })
}

/// What `whirl_app` asks of Linux.
pub struct Linux;

/// A started program and what it starts: a process group of its own.
struct Group(i32);

impl Tree for Group {
    fn end(&self) {
        sys::end_group(self.0);
    }

    /// No limit is set, so none is ever hit.
    fn out_of_memory(&self) -> bool {
        false
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

// ponytail: if Whirl itself dies, what it started lives on until it ends by itself; and no memory
// limit, which would need a cgroup.
impl Processes for Linux {
    fn hold(&self, child: &Child, _memory: u64) -> Option<Box<dyn Tree>> {
        let number = i32::try_from(child.id()).ok()?;
        Some(Box::new(Group(number)))
    }

    fn physical_memory(&self) -> u64 {
        let info = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kilobytes = info
            .lines()
            .find_map(|line| line.strip_prefix("MemTotal:"))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|number| number.parse::<u64>().ok());
        kilobytes.map_or(0, |kb| kb * 1024)
    }

    fn running(&self, pid: u32) -> bool {
        Path::new("/proc").join(pid.to_string()).exists()
    }
}

impl Files for Linux {
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
        for n in 1..=MAX_NAMES {
            let target = to_dir.join(candidate(name, n));
            match sys::rename_new(from, &target) {
                Ok(()) => return Ok(target),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("Could not move a converted file".to_owned()),
            }
        }
        Err("Too many files with the same name".to_owned())
    }

    fn recycle(&self, folder: &Path) -> bool {
        trash(folder)
    }

    fn records(&self) -> Option<PathBuf> {
        PLACES.get().map(|places| places.data.join("staging"))
    }
}

impl Downloader for Linux {
    fn programs(&self) -> PathBuf {
        // Nothing: never a program of the system's, such as another ffmpeg.
        PathBuf::from("/dev/null")
    }

    /// Linux has no mark of its own for a downloaded file.
    fn mark_downloaded(&self, _file: &Path) {}
}

/// What a feature calls before it runs a tool: see `whirl_app::addons::hold`. It reads files:
/// not for the main thread.
pub fn hold_addon(id: &str) -> Result<Held, String> {
    addons::hold(here(), id, |id| {
        let exe = converter::find().ok_or(converter::MISSING)?;
        let dir = folder().ok_or(addons::NOT_THERE)?;
        addons::installed(&Linux, &exe, &dir, here(), id)
    })
}

/// The tools of a link's download, checked and held.
pub fn tools() -> Result<Tools, Unready> {
    let folder = folder().ok_or(Unready::Missing)?;
    if present(&folder, here(), VIDEO).is_none() {
        return Err(Unready::Missing);
    }
    let held = hold_addon(VIDEO).map_err(Unready::Why)?;
    let media = converter::find()
        .map(|exe| exe.with_file_name("whirl-media"))
        .filter(|exe| exe.is_file())
        .ok_or_else(|| Unready::Why(converter::MISSING.to_owned()))?;
    Ok(Tools {
        ytdlp: held.dir.join("yt-dlp"),
        qjs: held.dir.join("qjs"),
        media,
        silent: video::SILENT,
        held: Some(held),
    })
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
}

/// The bytes of a path as an address writes them.
fn escape(path: &Path) -> String {
    let mut out = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The path a `file:` address of this computer names.
pub fn file_path(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let slash = rest.find('/')?;
    let (host, path) = rest.split_at(slash);
    let here = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    if !(host.is_empty() || host == "localhost" || host == here.trim()) {
        return None;
    }
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let hex = tail
            .get(..2)
            .filter(|_| first == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

/// The lines of a `text/uri-list`.
pub fn addresses(list: &str) -> Vec<&str> {
    list.lines()
        .map(|line| line.trim_end_matches('\0').trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// Moves `path` to the bin of the home folder, as the XDG trash standard says. False when it
/// stays where it is.
// ponytail: only the home bin, so a file on another file system stays.
pub fn trash(path: &Path) -> bool {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.has_root())
        .or_else(|| Some(home()?.join(".local/share")));
    let (Some(data), Some(name)) = (data, path.file_name().and_then(|n| n.to_str())) else {
        return false;
    };
    let (files, info) = (data.join("Trash/files"), data.join("Trash/info"));
    if fs::create_dir_all(&files).is_err() || fs::create_dir_all(&info).is_err() {
        return false;
    }
    let when = Command::new("date")
        .arg("+%Y-%m-%dT%H:%M:%S")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .unwrap_or_default();
    for n in 1..=MAX_NAMES {
        let free = candidate(name, n);
        let note = info.join(format!("{free}.trashinfo"));
        // Making the note first reserves the name.
        let Ok(mut file) = fs::File::create_new(&note) else {
            continue;
        };
        let text = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            escape(path),
            when.trim()
        );
        let moved = file.write_all(text.as_bytes()).is_ok()
            && sys::rename_new(path, &files.join(&free)).is_ok();
        if !moved {
            let _ = fs::remove_file(&note);
        }
        return moved;
    }
    false
}

/// The user's Downloads folder, as `user-dirs.dirs` names it.
pub fn downloads() -> Result<PathBuf, String> {
    desktop::user_dir("DOWNLOAD", "Downloads").ok_or_else(|| "No Downloads folder".to_owned())
}

/// What a drag carries.
#[derive(Clone)]
pub enum Dragged {
    Files(Vec<PathBuf>),
    Link(Link),
    Nothing,
}

/// What a `text/uri-list` holds.
pub fn dragged(list: &str) -> Dragged {
    let all = addresses(list);
    let paths: Vec<PathBuf> = all.iter().filter_map(|a| file_path(a)).collect();
    if !paths.is_empty() {
        return Dragged::Files(paths);
    }
    match dropped_link(&all) {
        // A host in other letters can hide an address of this computer, so it is not asked for.
        Some(Link::Web(url)) if !host(&url).is_ascii() => Dragged::Nothing,
        Some(link) => Dragged::Link(link),
        None => Dragged::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_files_are_read_and_written() {
        let list = "# from a file manager\r\nfile:///tmp/a%20b%23.csv\r\n";
        assert_eq!(addresses(list), ["file:///tmp/a%20b%23.csv"]);
        let path = PathBuf::from("/tmp/a b#.csv");
        assert_eq!(file_path("file:///tmp/a%20b%23.csv"), Some(path.clone()));
        assert_eq!(escape(&path), "/tmp/a%20b%23.csv");
        assert_eq!(file_path("file://elsewhere/x"), None);
        assert_eq!(file_path("https://example.com/x"), None);
        assert_eq!(file_path("file:///100%"), Some(PathBuf::from("/100%")));
    }
}

/// A stand-in yt-dlp and `whirl-media`: a link's download on Linux, with no network.
#[cfg(test)]
mod download_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use whirl_core::links::{Container, Output, Plan};

    use super::*;

    fn fake(dir: &Path, name: &str, script: &str) -> PathBuf {
        let path = dir.join(name);
        let text = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{script}\n");
        fs::write(&path, text).expect("script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("mode");
        // Another test's new process may hold the file open for a moment.
        while Command::new(&path).arg("--probe").status().is_err() {
            std::thread::sleep(Duration::from_millis(10));
        }
        path
    }

    fn scratch(name: &str) -> PathBuf {
        let name = format!("whirl-link-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("folder");
        dir
    }

    #[test]
    fn a_link_is_downloaded_by_the_tools() {
        let dir = scratch("fetch");
        set_places(Places {
            config: dir.join("config"),
            data: dir.join("data"),
        });
        // `$TMPDIR/..` is the staging folder of a download.
        let ytdlp = fake(
            &dir,
            "yt-dlp",
            "echo video > \"$TMPDIR/../part.v.mp4\"\n\
             echo \"DONE|$(cd \"$TMPDIR/..\" && pwd -P)/part.v.mp4\"",
        );
        // The result is the last argument.
        let media = fake(
            &dir,
            "whirl-media",
            "for last; do :; done\necho made > \"$last\"",
        );
        let tools = Tools {
            qjs: ytdlp.clone(),
            ytdlp,
            media,
            silent: Duration::from_secs(10),
            held: None,
        };
        let plan = Plan {
            video: Some("v".to_owned()),
            audio: None,
            output: Output::Video(Container::Mp4),
            sizes: [None, None],
        };
        let dest = dir.join("downloads");
        fs::create_dir(&dest).expect("folder");
        let outcome = video::fetch(
            &Linux,
            &tools,
            "https://example.com/x",
            "a title",
            &plan,
            &dest,
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        assert_eq!((outcome.failed, outcome.said), (0, None));
        let made = fs::read_to_string(dest.join("a title.mp4")).expect("the file");
        assert_eq!(made, "made\n");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_download_that_cannot_be_moved_is_kept() {
        let dir = scratch("stuck");
        set_places(Places {
            config: dir.join("config"),
            data: dir.join("data"),
        });
        let dest = dir.join("downloads");
        fs::create_dir(&dest).expect("folder");
        let ytdlp = fake(
            &dir,
            "yt-dlp",
            "echo video > \"$TMPDIR/../part.v.mp4\"\n\
             echo \"DONE|$(cd \"$TMPDIR/..\" && pwd -P)/part.v.mp4\"",
        );
        // Once the result is made, nothing can be put into the folder any more. The tools get no
        // `PATH`, so the program is named in full.
        let media = fake(
            &dir,
            "whirl-media",
            "for last; do :; done\necho made > \"$last\"\nchmod a-w \"$(dirname \"$last\")/..\"",
        );
        let tools = Tools {
            qjs: ytdlp.clone(),
            ytdlp,
            media,
            silent: Duration::from_secs(10),
            held: None,
        };
        let plan = Plan {
            video: Some("v".to_owned()),
            audio: None,
            output: Output::Video(Container::Mp4),
            sizes: [None, None],
        };
        let outcome = video::fetch(
            &Linux,
            &tools,
            "https://example.com/x",
            "a title",
            &plan,
            &dest,
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).expect("mode");
        let staging = fs::read_dir(&dest)
            .expect("folder")
            .flatten()
            .next()
            .expect("the staging folder")
            .path();
        let made = fs::read_to_string(staging.join("a title.mp4")).expect("the file");
        assert_eq!(made, "made\n");
        let name = staging.file_name().expect("name").to_string_lossy();
        assert!(
            outcome
                .said
                .is_some_and(|said| said.contains(name.as_ref()))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failure_of_the_tool_is_said_in_plain_words() {
        let dir = scratch("gone");
        let script = "echo ERROR: HTTP Error 410: Gone >&2\nexit 1";
        let ytdlp = fake(&dir, "yt-dlp", script);
        let tools = Tools {
            qjs: ytdlp.clone(),
            media: ytdlp.clone(),
            ytdlp,
            silent: Duration::from_secs(10),
            held: None,
        };
        let said = video::ask(
            &Linux,
            &tools,
            "https://example.com/x",
            &AtomicBool::new(false),
        );
        assert_eq!(
            said.err().as_deref(),
            Some("The video is gone or not available here")
        );
        let _ = fs::remove_dir_all(dir);
    }
}
