//! Downloading an add-on, and checking one before it is used.
//!
//! Only from the hosts of the built-in list, over HTTPS with the system's own certificate checks.
//! No cookies, logins or referrer are sent. The proxy is the one Windows is set to use, or the
//! one the environment names elsewhere: the bytes are checked whatever carries them. A file has a
//! temporary name until its size and SHA-256 are right.

#[cfg_attr(windows, path = "addon/winhttp.rs")]
#[cfg_attr(unix, path = "addon/unix.rs")]
mod system;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use whirl_core::addons::{
    AddOn, HOSTS, Installed, Keep, LINKED, OPENH264, PART, RECORD, Record, Source, Swap, find,
    folder, h264_possible, here, linked, stray, sweep,
};

use crate::Error;
use crate::item_icon::web::{Address, join, parts};
use system::{Body, Sha256, send};

const UNREACHED: &str = "Could not connect. Check the internet connection and try again.";
const STOPPED: &str = "The download stopped before it was complete. Try again.";
const WRONG: &str = "The file is not the expected one, so it was removed.";
const TOO_BIG: &str = "The file is larger than expected, so it was removed.";
const REFUSED: &str = "The server points to an address Whirl does not download from.";
const FULL: &str = "The disk is full.";
const NOT_SAVED: &str = "The file could not be saved.";
const IN_USE: &str = "A file in use could not be replaced. Close what uses it and try again.";
const MISSING: &str = "The add-on is not installed completely. Remove it and download it again.";
const UNKNOWN: &str = "There is no add-on of that name.";

const SUMS: &str = "SHA2-256SUMS";
const SUMS_MOST: u64 = 1 << 20;
const REDIRECTS: usize = 5;
/// Each step of a request may take this long.
const TIMEOUT_MS: i32 = 30_000;

/// Which addresses may be asked.
#[derive(Clone, Copy)]
pub enum Trust {
    /// HTTPS, on the port of HTTPS, to a host of the list.
    Real,
    /// A server of a test on this PC. Not in any program that is built.
    #[cfg(test)]
    Local,
}

fn allowed(url: &str, trust: Trust) -> Option<Address> {
    let address = parts(url)?;
    let may = match trust {
        Trust::Real => {
            address.secure && address.port == 443 && HOSTS.contains(&address.host.as_str())
        }
        #[cfg(test)]
        Trust::Local => !address.secure && address.host == "127.0.0.1",
    };
    may.then_some(address)
}

enum Reply {
    Body(Body),
    Redirect(String),
}

/// The body behind `url`, and the first address it was sent on to, if it was.
fn open(url: &str, trust: Trust) -> Result<(Body, Option<String>), Error> {
    let mut url = url.to_owned();
    let mut first = None;
    for _ in 0..=REDIRECTS {
        let address = allowed(&url, trust).ok_or_else(|| Error::new(REFUSED))?;
        match send(&address)? {
            Reply::Body(body) => return Ok((body, first)),
            Reply::Redirect(to) => {
                url = join(&url, &to).ok_or_else(|| Error::new(REFUSED))?;
                first.get_or_insert_with(|| url.clone());
            }
        }
    }
    Err(Error::new("The server redirects too often."))
}

fn not_saved(error: std::io::Error) -> Error {
    Error::new(if error.kind() == std::io::ErrorKind::StorageFull {
        FULL
    } else {
        NOT_SAVED
    })
}

/// Copies at most `most` bytes while hashing them, and says how many there were and their sum.
fn receive(
    from: &mut dyn Read,
    to: &mut dyn Write,
    most: u64,
    on: &mut dyn FnMut(u64),
) -> Result<(u64, [u8; 32]), Error> {
    let mut sum = Sha256::new()?;
    let mut buffer = vec![0; 64 << 10];
    let mut length = 0;
    loop {
        let got = from.read(&mut buffer).map_err(|_| Error::new(STOPPED))?;
        if got == 0 {
            break;
        }
        length += got as u64;
        if length > most {
            return Err(Error::new(TOO_BIG));
        }
        sum.add(&buffer[..got])?;
        to.write_all(&buffer[..got]).map_err(not_saved)?;
        on(length);
    }
    to.flush().map_err(not_saved)?;
    Ok((length, sum.end()?))
}

/// The temporary file of `name`, made new: whatever had that name goes first.
fn part(dir: &Path, name: &str) -> Result<(PathBuf, File), Error> {
    let path = dir.join(format!("{name}{PART}"));
    let _ = fs::remove_file(&path);
    let file = File::create_new(&path).map_err(not_saved)?;
    // The programs are the files without an ending.
    #[cfg(unix)]
    if Path::new(name).extension().is_none() {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(not_saved)?;
    }
    Ok((path, file))
}

fn hex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The address of the newest `asset`, its release, and the sum that release gives it.
fn latest(releases: &str, asset: &str, trust: Trust) -> Result<(String, String, [u8; 32]), Error> {
    let wrong = || Error::new("The release could not be read.");
    let (mut body, first) = open(&format!("{releases}/latest/download/{SUMS}"), trust)?;
    // The address it is sent on to names the release, and the file is taken from that one.
    let tag = first
        .as_deref()
        .and_then(|url| url.strip_prefix(releases))
        .and_then(|rest| rest.strip_prefix("/download/"))
        .and_then(|rest| rest.split('/').next())
        .filter(|tag| {
            !tag.is_empty()
                && tag
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        })
        .ok_or_else(wrong)?
        .to_owned();
    let mut sums = Vec::new();
    receive(&mut body, &mut sums, SUMS_MOST, &mut |_| {})?;
    let sum = String::from_utf8_lossy(&sums)
        .lines()
        .find_map(|line| {
            let (sum, name) = line.split_once(char::is_whitespace)?;
            (name.trim().trim_start_matches('*') == asset).then(|| hex(sum))?
        })
        .ok_or_else(wrong)?;
    Ok((format!("{releases}/download/{tag}/{asset}"), tag, sum))
}

/// One add-on downloaded to temporary files, each already checked.
struct Fetched<'a> {
    addon: &'a AddOn,
    record: Record,
}

fn fetch<'a>(
    addon: &'a AddOn,
    dir: &Path,
    trust: Trust,
    on: &mut dyn FnMut(u64),
) -> Result<Fetched<'a>, Error> {
    let mut record = Record {
        version: String::new(),
        files: Vec::new(),
    };
    let mut before = 0;
    for download in addon.files {
        let (url, size, sum, most) = match download.source {
            Source::Pinned { url, size, sha256 } => (url.to_owned(), Some(size), sha256, size),
            Source::Latest {
                releases,
                asset,
                most,
                ..
            } => {
                let (url, tag, sum) = latest(releases, asset, trust)?;
                record.version = tag;
                (url, None, sum, most)
            }
        };
        let name = match download.keep {
            Keep::File(name) => name.to_owned(),
            Keep::Bunzip2 { .. } => format!("{}.bz2", addon.id),
            Keep::Unzip(_) => format!("{}.zip", addon.id),
        };
        let (path, mut file) = part(dir, &name)?;
        let (mut body, _) = open(&url, trust)?;
        let (length, got) = receive(&mut body, &mut file, most, &mut |n| on(before + n))?;
        drop(file);
        if size.is_some_and(|size| length < size) {
            return Err(Error::new(STOPPED));
        }
        if got != sum {
            return Err(Error::new(WRONG));
        }
        before += length;
        match download.keep {
            Keep::File(_) => record.files.push(Installed {
                name,
                size: length,
                sha256: got,
            }),
            Keep::Bunzip2 { name, size, sha256 } => {
                let packed = File::open(&path).map_err(not_saved)?;
                let mut from = bzip2::read::BzDecoder::new(packed);
                let (_, mut to) = part(dir, name)?;
                let got = receive(&mut from, &mut to, size, &mut |_| {})
                    .map_err(|_| Error::new(WRONG))?;
                if got != (size, sha256) {
                    return Err(Error::new(WRONG));
                }
                record.files.push(Installed {
                    name: name.to_owned(),
                    size,
                    sha256,
                });
                fs::remove_file(&path).map_err(not_saved)?;
            }
            Keep::Unzip(members) => {
                let unreadable = |_| Error::new(WRONG);
                let zip = File::open(&path).map_err(not_saved)?;
                let mut zip = zip::ZipArchive::new(zip).map_err(unreadable)?;
                for member in members {
                    let mut from = zip.by_name(member.path).map_err(unreadable)?;
                    let (_, mut to) = part(dir, member.name)?;
                    let (size, sha256) = receive(&mut from, &mut to, member.size, &mut |_| {})?;
                    if (size, sha256) != (member.size, member.sha256) {
                        return Err(Error::new(WRONG));
                    }
                    record.files.push(Installed {
                        name: member.name.to_owned(),
                        size,
                        sha256,
                    });
                }
                drop(zip);
                fs::remove_file(&path).map_err(not_saved)?;
            }
        }
    }
    Ok(Fetched { addon, record })
}

/// Moves the checked files to their names, the old ones out of the way first. The records come
/// last. If one cannot be moved, everything stays as it was.
fn place(fetched: &[Fetched], dir: &Path) -> Result<(), Error> {
    let mut records = Vec::new();
    for f in fetched {
        let text = serde_json::to_vec(&f.record).map_err(|_| Error::new(NOT_SAVED))?;
        let name = format!("{}{RECORD}", f.addon.id);
        let (_, mut file) = part(dir, &name)?;
        file.write_all(&text).map_err(not_saved)?;
        records.push(name);
    }
    let mut swap = Swap::new(dir);
    let files = fetched.iter().flat_map(|f| &f.record.files);
    for name in files.map(|f| &f.name).chain(&records) {
        swap.aside(name)
            .and_then(|()| swap.put(name))
            .map_err(|_| Error::new(IN_USE))?;
    }
    swap.keep();
    Ok(())
}

/// Downloads the add-on `id`, with the shared one it needs if that is not whole. `on` gets the
/// bytes so far and in all.
pub fn get(
    list: &[AddOn],
    id: &str,
    dir: &Path,
    trust: Trust,
    on: &mut dyn FnMut(u64, u64),
) -> Result<(), Error> {
    let addon = find(list, id).ok_or_else(|| Error::new(UNKNOWN))?;
    if addon.files.is_empty() {
        return Err(Error::new(addon.help));
    }
    let mut wanted = Vec::new();
    if let Some(needed) = addon.needs
        && check(list, needed, dir).is_err()
    {
        wanted.push(find(list, needed).ok_or_else(|| Error::new(UNKNOWN))?);
    }
    wanted.push(addon);
    if linked(dir) {
        return Err(Error::new(LINKED));
    }
    let total: u64 = wanted.iter().map(|a| a.size()).sum();
    fs::create_dir_all(dir).map_err(not_saved)?;
    sweep(dir);
    let mut all = || {
        let (mut before, mut said) = (0, 0);
        let mut fetched = Vec::new();
        on(0, total);
        for addon in &wanted {
            fetched.push(fetch(addon, dir, trust, &mut |n| {
                let done = (before + n).min(total);
                // Not for every piece: two hundred lines are smooth enough.
                if done - said >= total / 200 {
                    said = done;
                    on(done, total);
                }
            })?);
            before += addon.size();
        }
        place(&fetched, dir)
    };
    let done = all();
    sweep(dir);
    done
}

/// Whether every file of the add-on and of what it needs is the one that was downloaded, and the
/// folder holds no program or library that is not one of an add-on.
pub fn check(list: &[AddOn], id: &str, dir: &Path) -> Result<(), Error> {
    let addon = find(list, id).ok_or_else(|| Error::new(UNKNOWN))?;
    let missing = || Error::new(MISSING);
    if let Some(why) = stray(dir, list) {
        return Err(Error::new(why));
    }
    let record = addon.record(dir).ok_or_else(missing)?;
    for installed in &record.files {
        let path = dir.join(&installed.name);
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            return Err(missing());
        }
        let mut file = File::open(path).map_err(|_| missing())?;
        let got = receive(&mut file, &mut std::io::sink(), installed.size, &mut |_| {})
            .map_err(|_| missing())?;
        if got != (installed.size, installed.sha256) {
            return Err(missing());
        }
    }
    match addon.needs {
        Some(needed) => check(list, needed, dir),
        None => Ok(()),
    }
}

/// The folder of Cisco's H.264 library, where it is installed, whole, and can be used. Looked for
/// once in the life of the program.
pub(crate) fn openh264() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let dir = folder()?;
        (h264_possible() && check(here(), OPENH264, &dir).is_ok()).then_some(dir)
    });
    found.as_deref()
}

#[cfg(test)]
mod tests;
