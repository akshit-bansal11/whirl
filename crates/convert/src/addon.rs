//! Downloading an add-on, and checking one before it is used.
//!
//! Only from the hosts of the built-in list, over HTTPS with Windows' own certificate checks. No
//! cookies, logins, Windows logon or referrer are sent. The proxy is the one Windows is set to
//! use, as a browser would: the bytes are checked whatever carries them. A file has a temporary
//! name until its size and SHA-256 are right.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use whirl_core::addons::{
    AddOn, HOSTS, Installed, Keep, PART, Record, Source, find, record_path, sweep,
};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::Error;
use crate::item_icon::web::{Address, join, parts};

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

struct Handle(*mut std::ffi::c_void);

impl Handle {
    fn new(handle: *mut std::ffi::c_void) -> Result<Self, Error> {
        if handle.is_null() {
            Err(Error::new(UNREACHED))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: ours, and closed only here.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// An answer that is being read. The fields close in this order.
struct Body {
    request: Handle,
    _server: Handle,
    _session: Handle,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let mut got = 0;
        // SAFETY: the buffer is given with its length.
        unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut got,
            )
        }
        .map_err(std::io::Error::other)?;
        Ok(got as usize)
    }
}

enum Reply {
    Body(Body),
    Redirect(String),
}

/// One `GET`.
fn send(address: &Address) -> Result<Reply, Error> {
    let failed = |_| Error::new(UNREACHED);
    // SAFETY: WinHTTP calls on handles owned here, in the order they are made, with buffers of
    // the sizes given.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Whirl"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
            .map_err(failed)?;
        let server = Handle::new(WinHttpConnect(
            session.0,
            &HSTRING::from(address.host.as_str()),
            address.port,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(address.path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if address.secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ))?;
        // No redirect is followed by Windows: each address is checked here.
        for (option, value) in [
            (
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_COOKIES
                    | WINHTTP_DISABLE_AUTHENTICATION
                    | WINHTTP_DISABLE_REDIRECTS,
            ),
            (
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
            ),
        ] {
            WinHttpSetOption(Some(request.0), option, Some(&value.to_ne_bytes()))
                .map_err(failed)?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(failed)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(failed)?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(failed)?;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            // GitHub's addresses of release files carry a long signature.
            let mut to = vec![0u16; 8192];
            let mut size = (to.len() * 2) as u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(to.as_mut_ptr().cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(failed)?;
            let to = to.get(..size as usize / 2).unwrap_or_default();
            return Ok(Reply::Redirect(String::from_utf16_lossy(to)));
        }
        if status != 200 {
            return Err(Error::new(format!(
                "The server did not give the file (status {status})."
            )));
        }
        Ok(Reply::Body(Body {
            request,
            _server: server,
            _session: session,
        }))
    }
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

struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    fn new() -> Result<Self, Error> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: the pseudo handle of SHA-256, and Windows keeps the object.
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))?;
        Ok(Self(handle))
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        // SAFETY: an open hash and a slice.
        unsafe { BCryptHashData(self.0, bytes, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))
    }

    fn end(self) -> Result<[u8; 32], Error> {
        let mut sum = [0; 32];
        // SAFETY: an open hash and room for its result.
        unsafe { BCryptFinishHash(self.0, &mut sum, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))?;
        Ok(sum)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // SAFETY: ours, and destroyed only here.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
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

/// Moves the checked files to their names. The record comes last.
fn place(fetched: &Fetched, dir: &Path) -> Result<(), Error> {
    let record = record_path(dir, fetched.addon.id);
    match fs::remove_file(&record) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::new(IN_USE)),
        _ => {}
    }
    for file in &fetched.record.files {
        fs::rename(
            dir.join(format!("{}{PART}", file.name)),
            dir.join(&file.name),
        )
        .map_err(|_| Error::new(IN_USE))?;
    }
    let text = serde_json::to_vec(&fetched.record).map_err(|_| Error::new(NOT_SAVED))?;
    let name = format!("{}{}", fetched.addon.id, whirl_core::addons::RECORD);
    let (path, mut file) = part(dir, &name)?;
    file.write_all(&text).map_err(not_saved)?;
    drop(file);
    fs::rename(path, record).map_err(not_saved)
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
    let mut wanted = Vec::new();
    if let Some(needed) = addon.needs
        && check(list, needed, dir).is_err()
    {
        wanted.push(find(list, needed).ok_or_else(|| Error::new(UNKNOWN))?);
    }
    wanted.push(addon);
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
        fetched.iter().try_for_each(|f| place(f, dir))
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
    // A library beside a program is loaded by it, so a stranger's is not let in.
    let known: Vec<&str> = list.iter().flat_map(AddOn::names).collect();
    for entry in fs::read_dir(dir).map_err(|_| missing())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let code = [".exe", ".dll", ".com", ".bat", ".cmd"]
            .iter()
            .any(|end| name.to_ascii_lowercase().ends_with(end));
        if code && !known.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
            return Err(Error::new(format!(
                "The add-ons folder holds a file Whirl did not put there: {name}. Delete it."
            )));
        }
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

#[cfg(test)]
mod tests;
