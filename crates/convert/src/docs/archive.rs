//! Archives. ZIP, TAR, gzip, bzip2, xz and zstd are read here; 7z, RAR, ISO and CAB are turned
//! into a TAR stream by Windows' own `tar.exe`. Either way every name is checked and every file is
//! written by this code, never by the other program.

use std::collections::HashSet;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bzip2::read::MultiBzDecoder;
use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzReader, XzWriter};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Ctx, Error};

const MAX_ENTRIES: usize = 100_000;
const MAX_PARTS: usize = 64;
/// A long name or a set of PAX records; real ones take a few hundred bytes.
const MAX_LONG: u64 = 1 << 20;
/// What an XZ block may ask for: the largest preset needs 65 MB.
const XZ_MEMORY_KB: u32 = 256 << 10;
#[cfg(windows)]
const MARK: &str = ":Zone.Identifier";

pub const ARCHIVES: &[&str] = &[
    "zip", "7z", "rar", "tar", "tar.gz", "tgz", "tar.bz2", "tar.xz", "tar.zst", "gz", "xz", "zst",
    "iso", "cab", "bz2", "cbz",
];

/// A name from an archive as a relative path that stays where it is put.
pub fn safe_name(name: &str) -> Result<PathBuf, Error> {
    let refused = || Error::new("The archive holds a name that is not safe, so nothing was taken");
    let name = name.replace('\\', "/");
    if name.starts_with('/') {
        return Err(refused());
    }
    let mut path = PathBuf::new();
    let mut parts = 0;
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        parts += 1;
        if parts > MAX_PARTS {
            return Err(refused());
        }
        let base = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        // Windows takes the superscript digits for digits here.
        let numbered = base.chars().count() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.ends_with(|c: char| c.is_ascii_digit() || "\u{b9}\u{b2}\u{b3}".contains(c));
        let device = numbered
            || matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            );
        // `..` ends in a dot; `:` is a drive letter or an alternate stream.
        if device
            || part.ends_with(['.', ' '])
            || part.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
        {
            return Err(refused());
        }
        path.push(part);
    }
    Ok(path)
}

struct Sink<'a> {
    root: &'a Path,
    ctx: &'a Ctx<'a>,
    left: u64,
    entries: usize,
    /// Links that were not made.
    links: usize,
}

impl Sink<'_> {
    fn put(&mut self, name: &str, folder: bool, from: &mut dyn Read) -> Result<(), Error> {
        if self.ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        self.entries += 1;
        if self.entries > MAX_ENTRIES {
            return Err(Error::new("The archive holds too many files"));
        }
        let path = safe_name(name)?;
        if path.as_os_str().is_empty() {
            self.entries -= 1;
            return Ok(());
        }
        let path = self.root.join(path);
        if folder {
            fs::create_dir_all(path)?;
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // `create_new`: a second entry of the same name is refused, not written over the first.
        let mut file = File::options().write(true).create_new(true).open(path)?;
        let from = Watched(from, self.ctx);
        let written = io::copy(&mut from.take(self.left.saturating_add(1)), &mut file)?;
        if written > self.left {
            return Err(Error::new("The archive unpacks to too much"));
        }
        self.left -= written;
        Ok(())
    }

    /// Entries are taken raw, so a long name is measured before it is read into memory.
    fn tar(&mut self, from: impl Read) -> Result<(), Error> {
        let mut archive = tar::Archive::new(from);
        let mut long: Option<String> = None;
        for entry in archive.entries()?.raw(true) {
            let mut entry = entry?;
            let kind = entry.header().entry_type();
            if kind.is_gnu_longname()
                || kind.is_gnu_longlink()
                || kind.is_pax_local_extensions()
                || kind.is_pax_global_extensions()
            {
                if entry.size() > MAX_LONG {
                    return Err(Error::new("The archive holds a name that is too long"));
                }
                let mut data = Vec::new();
                entry.read_to_end(&mut data)?;
                if kind.is_gnu_longname() {
                    let name = data.split(|b| *b == 0).next().unwrap_or_default();
                    long = Some(String::from_utf8_lossy(name).into_owned());
                } else if kind.is_pax_local_extensions()
                    && let Some(name) = pax_path(&data)?
                {
                    long = Some(name);
                }
                continue;
            }
            let name = long
                .take()
                .unwrap_or_else(|| String::from_utf8_lossy(&entry.path_bytes()).into_owned());
            if kind.is_dir() || kind.is_file() || kind.is_contiguous() {
                self.put(&name, kind.is_dir(), &mut entry)?;
            } else if kind.is_symlink() || kind.is_hard_link() {
                self.links += 1;
            } else {
                return Err(Error::new("The archive holds something that is not a file"));
            }
        }
        Ok(())
    }

    fn zip(&mut self, source: &Path) -> Result<(), Error> {
        let damaged = |_| Error::new("The archive is damaged");
        let mut zip = ZipArchive::new(File::open(source)?).map_err(damaged)?;
        for i in 0..zip.len() {
            let mut part = zip
                .by_index(i)
                .map_err(|_| Error::new("The archive is damaged or has a password"))?;
            if part.unix_mode().is_some_and(|m| m & 0o170_000 == 0o120_000) {
                self.links += 1;
                continue;
            }
            let name = part
                .name()
                .map_err(|_| Error::new("The archive is damaged"))?;
            let (name, folder) = (name.into_owned(), part.is_dir());
            self.put(&name, folder, &mut part)?;
        }
        Ok(())
    }
}

/// The `path` of PAX records, each "length key=value\n".
fn pax_path(mut data: &[u8]) -> Result<Option<String>, Error> {
    let bad = || Error::new("The archive is damaged");
    let mut path = None;
    while !data.is_empty() {
        let space = data.iter().position(|b| *b == b' ').ok_or_else(bad)?;
        let length: usize = std::str::from_utf8(&data[..space])
            .ok()
            .and_then(|n| n.parse().ok())
            .filter(|n| *n > space + 1 && *n <= data.len())
            .ok_or_else(bad)?;
        let record = &data[space + 1..length - 1];
        data = &data[length..];
        let equals = record.iter().position(|b| *b == b'=').ok_or_else(bad)?;
        match &record[..equals] {
            b"path" => path = Some(String::from_utf8_lossy(&record[equals + 1..]).into_owned()),
            // Only used past 8 GB, or for files with holes.
            key if key == b"size" || key.starts_with(b"GNU.sparse") => {
                return Err(Error::new("The archive unpacks to too much"));
            }
            _ => {}
        }
    }
    Ok(path)
}

#[cfg(windows)]
fn with_stream(path: &Path) -> OsString {
    let mut name = path.as_os_str().to_owned();
    name.push(MARK);
    name
}

#[cfg(target_os = "macos")]
const CANNOT_MARK: &str =
    "The mark of a file from the internet could not be kept, so nothing was saved";

/// The note Windows keeps on a file that came from elsewhere.
#[cfg(windows)]
pub fn read_mark(source: &Path) -> Result<Option<Vec<u8>>, Error> {
    let read = || {
        let mut bytes = Vec::new();
        File::open(with_stream(source))
            .ok()?
            .take(64 << 10)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(bytes)
    };
    Ok(read())
}

#[cfg(windows)]
fn set_mark(path: &Path, note: &[u8]) -> Result<(), Error> {
    // A drive without such streams keeps the file without it.
    let _ = fs::write(with_stream(path), note);
    Ok(())
}

#[cfg(target_os = "macos")]
const QUARANTINE: &std::ffi::CStr = c"com.apple.quarantine";

#[cfg(target_os = "macos")]
fn c_path(path: &Path) -> Result<std::ffi::CString, Error> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::new(CANNOT_MARK))
}

/// The attribute macOS keeps on a file that came from elsewhere.
#[cfg(target_os = "macos")]
pub fn read_mark(source: &Path) -> Result<Option<Vec<u8>>, Error> {
    let path = c_path(source)?;
    let mut bytes = vec![0u8; 64 << 10];
    // SAFETY: two C strings, and a buffer of the length given.
    let length = unsafe {
        libc::getxattr(
            path.as_ptr(),
            QUARANTINE.as_ptr(),
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            0,
            0,
        )
    };
    if let Ok(length) = usize::try_from(length) {
        bytes.truncate(length);
        return Ok(Some(bytes));
    }
    match io::Error::last_os_error().raw_os_error() {
        // No mark, or a drive that cannot hold one.
        Some(libc::ENOATTR | libc::ENOTSUP) => Ok(None),
        _ => Err(Error::new(CANNOT_MARK)),
    }
}

#[cfg(target_os = "macos")]
fn set_mark(path: &Path, note: &[u8]) -> Result<(), Error> {
    let path = c_path(path)?;
    // SAFETY: two C strings, and a value with its length.
    let done = unsafe {
        libc::setxattr(
            path.as_ptr(),
            QUARANTINE.as_ptr(),
            note.as_ptr().cast(),
            note.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(Error::new(CANNOT_MARK))
    }
}

/// Linux keeps no such mark on a file, so there is nothing to read or to set.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn read_mark(_: &Path) -> Result<Option<Vec<u8>>, Error> {
    Ok(None)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn set_mark(_: &Path, _: &[u8]) -> Result<(), Error> {
    Ok(())
}

/// The mark a result of these gets: that of any of them, or of a file in a folder among them. On
/// Windows the one of the highest zone, kept as it is. On macOS one the person has not approved
/// comes first, and no approval passes to a new file.
pub(crate) fn mark_of(inputs: &[PathBuf]) -> Result<Option<Vec<u8>>, Error> {
    fn walk(path: &Path, best: &mut Option<Vec<u8>>) -> Result<(), Error> {
        if let Some(note) = read_mark(path)?
            && best
                .as_ref()
                .is_none_or(|had| strictness(&note) > strictness(had))
        {
            *best = Some(note);
        }
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                // A link is not packed, so what it points to does not count.
                if !entry.file_type()?.is_symlink() {
                    walk(&entry.path(), best)?;
                }
            }
        }
        Ok(())
    }
    let mut best = None;
    for input in inputs {
        walk(input, &mut best)?;
    }
    Ok(best.map(unapproved))
}

/// The bit of a quarantine value that says the person has approved the file.
const APPROVED: u32 = 0x0040;

/// The hexadecimal flags a quarantine value starts with, and the rest of it.
fn quarantine(note: &[u8]) -> Option<(u32, &str)> {
    let text = std::str::from_utf8(note).ok()?;
    let (flags, rest) = text.split_at(text.find(';')?);
    Some((u32::from_str_radix(flags, 16).ok()?, rest))
}

fn strictness(note: &[u8]) -> u32 {
    if cfg!(windows) {
        return String::from_utf8_lossy(note)
            .lines()
            .find_map(|line| line.trim().strip_prefix("ZoneId=")?.parse().ok())
            .unwrap_or(0);
    }
    match quarantine(note) {
        // One that cannot be read counts as the strictest.
        None => 2,
        Some((flags, _)) if flags & APPROVED == 0 => 1,
        Some(_) => 0,
    }
}

fn unapproved(note: Vec<u8>) -> Vec<u8> {
    match quarantine(&note) {
        Some((flags, rest)) if !cfg!(windows) => {
            format!("{:04x}{rest}", flags & !APPROVED).into_bytes()
        }
        _ => note,
    }
}

/// Puts the note on a file, or on every file of a folder of our own; on macOS on the folders too,
/// since an app is one.
pub fn mark(path: &Path, note: Option<&[u8]>) -> Result<(), Error> {
    let Some(note) = note else {
        return Ok(());
    };
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            mark(&entry?.path(), Some(note))?;
        }
        if cfg!(windows) {
            return Ok(());
        }
    }
    set_mark(path, note)
}

#[cfg(windows)]
fn system32() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable and its length is the one given.
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), 260) } as usize;
    (length > 0 && length < 260).then(|| std::ffi::OsString::from_wide(&buffer[..length]).into())
}

/// Windows' own `tar.exe`, which is `bsdtar`, as is the program of that name elsewhere. macOS has
/// it; on Linux it is there when libarchive's tools are installed.
#[cfg(not(windows))]
fn tar_path() -> Option<PathBuf> {
    Some(PathBuf::from("/usr/bin/bsdtar")).filter(|p| p.is_file())
}

#[cfg(windows)]
fn tar_path() -> Option<PathBuf> {
    system32()
        .map(|d| d.join("tar.exe"))
        .filter(|p| p.is_file())
}

/// Whether 7z can be written, and 7z, rar, iso and cab read.
pub(crate) fn has_tar() -> bool {
    cfg!(windows) || tar_path().is_some()
}

fn tar_exe() -> Result<Command, Error> {
    let exe =
        tar_path().ok_or_else(|| Error::new("This version of Windows cannot do that format"))?;
    let mut command = Command::new(exe);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

/// Every zstd frame to the end of the file, each with its checksum compared.
struct Zstd {
    from: BufReader<File>,
    frame: FrameDecoder,
    inside: bool,
}

impl Zstd {
    fn open(source: &Path) -> Result<Zstd, Error> {
        Ok(Zstd {
            from: BufReader::new(File::open(source)?),
            // Refuses a window above 128 MB.
            frame: FrameDecoder::new(),
            inside: false,
        })
    }
}

impl Read for Zstd {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let damaged = || io::Error::other("damaged zstd data");
        loop {
            if !self.inside {
                if self.from.fill_buf()?.is_empty() {
                    return Ok(0);
                }
                let mut magic = [0; 4];
                self.from.read_exact(&mut magic)?;
                // A frame for other programs: its length follows.
                if u32::from_le_bytes(magic) & 0xffff_fff0 == 0x184d_2a50 {
                    let mut length = [0; 4];
                    self.from.read_exact(&mut length)?;
                    let length = u64::from(u32::from_le_bytes(length));
                    io::copy(&mut (&mut self.from).take(length), &mut io::sink())?;
                    continue;
                }
                self.frame
                    .init((&magic[..]).chain(&mut self.from))
                    .map_err(|_| damaged())?;
                self.inside = true;
            }
            while self.frame.can_collect() == 0 && !self.frame.is_finished() {
                self.frame
                    .decode_blocks(&mut self.from, BlockDecodingStrategy::UptoBlocks(1))
                    .map_err(|_| damaged())?;
            }
            let read = self.frame.read(out)?;
            if read > 0 || out.is_empty() {
                return Ok(read);
            }
            let stored = self.frame.get_checksum_from_data();
            if stored.is_some() && stored != self.frame.get_calculated_checksum() {
                return Err(damaged());
            }
            self.inside = false;
        }
    }
}

/// A compressed stream, read to its very end so that every checksum is met.
fn unzipped(source: &Path, kind: &str) -> Result<Box<dyn Read>, Error> {
    Ok(match kind {
        "gz" | "tar.gz" | "tgz" => Box::new(MultiGzDecoder::new(File::open(source)?)),
        "bz2" | "tar.bz2" => Box::new(MultiBzDecoder::new(File::open(source)?)),
        "xz" | "tar.xz" => Box::new(XzReader::new_mem_limit(
            File::open(source)?,
            true,
            XZ_MEMORY_KB,
        )),
        _ => Box::new(Zstd::open(source)?),
    })
}

fn cancelled() -> Error {
    Error::new("Conversion cancelled")
}

/// Reads through, asking `cancelled` for every chunk, which is also the sign that a long archive
/// is still at work. A cancel reads as the end of the file, so no writer is left half way; the
/// caller asks again and throws the result away.
struct Watched<'a, R>(R, &'a Ctx<'a>);

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.1.cancelled() {
            return Ok(0);
        }
        self.0.read(out)
    }
}

/// Unpacks `source` into `root`, which exists and is empty. Returns how many links were left out.
pub fn extract(ctx: &Ctx, source: &Path, kind: &str, root: &Path) -> Result<usize, Error> {
    let mut sink = Sink {
        root,
        ctx,
        left: ctx.limits.unpacked,
        entries: 0,
        links: 0,
    };
    match kind {
        "zip" | "cbz" => sink.zip(source),
        "tar" => sink.tar(File::open(source)?),
        "tar.gz" | "tgz" | "tar.bz2" | "tar.xz" | "tar.zst" => {
            let mut from = unzipped(source, kind)?;
            sink.tar(&mut from)?;
            // TAR stops at its own end mark, before the checksum of what carries it.
            let limit = ctx.limits.unpacked;
            io::copy(&mut from.take(limit), &mut io::sink())?;
            Ok(())
        }
        "gz" | "bz2" | "xz" | "zst" => {
            let name = source.file_stem().unwrap_or_default().to_string_lossy();
            sink.put(&name, false, &mut unzipped(source, kind)?)
        }
        _ => sink.through_tar(source, kind),
    }?;
    if ctx.cancelled() {
        return Err(cancelled());
    }
    if sink.entries == 0 {
        return Err(Error::new("There is nothing to take out of the archive"));
    }
    Ok(sink.links)
}

/// An ISO 9660 image starts with 32 KiB that belong to whoever made it.
const ISO_SYSTEM_AREA: usize = 32 << 10;

/// `tar.exe` picks the format from the content, and one of those it knows (`mtree`) is a list of
/// files on this computer or a server to read. So it only gets a file that starts as the named
/// format does; the start of an ISO image says nothing, so it is blanked on the way.
fn signed(source: &Path, kind: &str) -> Result<File, Error> {
    let mut file = File::open(source)?;
    let mut head = Vec::new();
    (&mut file)
        .take(ISO_SYSTEM_AREA as u64 + 6)
        .read_to_end(&mut head)?;
    let good = match kind {
        "rar" => head.starts_with(b"Rar!\x1a\x07\0") || head.starts_with(b"Rar!\x1a\x07\x01\0"),
        "7z" => head.starts_with(b"7z\xbc\xaf\x27\x1c"),
        "cab" => head.starts_with(b"MSCF\0\0\0\0"),
        "iso" => head.get(ISO_SYSTEM_AREA + 1..) == Some(b"CD001"),
        _ => false,
    };
    if !good {
        return Err(Error::new(
            "The file is damaged or is not what its name says",
        ));
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(file)
}

impl Sink<'_> {
    fn through_tar(&mut self, source: &Path, kind: &str) -> Result<(), Error> {
        let mut file = signed(source, kind)?;
        let mut command = tar_exe()?;
        command
            .args([
                "--format=pax",
                "--options=pax:hdrcharset=UTF-8",
                "-cf",
                "-",
                "@-",
            ])
            .stdout(Stdio::piped());
        let iso = kind == "iso";
        if iso {
            file.seek(SeekFrom::Start(ISO_SYSTEM_AREA as u64))?;
            command.stdin(Stdio::piped());
        } else {
            command.stdin(file.try_clone()?);
        }
        let mut child = command.spawn()?;
        let feed = child.stdin.take().map(|mut to| {
            std::thread::spawn(move || {
                // A reader that stops early has said why through its exit code.
                let _ = to
                    .write_all(&[0; ISO_SYSTEM_AREA])
                    .and_then(|()| io::copy(&mut file, &mut to));
            })
        });
        let out = child
            .stdout
            .take()
            .ok_or_else(|| Error::new("The archive could not be read"))?;
        let read = self.tar(out);
        if read.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        if let Some(feed) = feed {
            let _ = feed.join();
        }
        read?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::new("The archive is damaged or has a password"))
        }
    }
}

/// Files and folders to put in an archive: (path on disk, name inside). Links are left out.
fn walk(path: &Path, name: String, list: &mut Vec<(PathBuf, String)>) -> Result<(), Error> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_file() {
        list.push((path.to_path_buf(), name));
    } else if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let inner = format!("{name}/{}", entry.file_name().to_string_lossy());
            walk(&entry.path(), inner, list)?;
        }
    }
    if list.len() > MAX_ENTRIES {
        return Err(Error::new("There are too many files"));
    }
    Ok(())
}

/// A TAR stream with every name as a UTF-8 pax record.
fn write_tar<W: Write>(ctx: &Ctx, list: &[(PathBuf, String)], to: W) -> Result<W, Error> {
    let mut tar = tar::Builder::new(to);
    for (path, name) in list {
        let file = File::open(path)?;
        tar.append_pax_extensions([("path", name.as_bytes())])?;
        let mut header = tar::Header::new_ustar();
        header.set_size(file.metadata()?.len());
        header.set_mode(0o644);
        header.set_path("file")?;
        header.set_cksum();
        tar.append(&header, Watched(file, ctx))?;
    }
    Ok(tar.into_inner()?)
}

/// Two inputs from different folders can have the same name.
fn names(inputs: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut seen = HashSet::new();
    inputs
        .iter()
        .map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut unique = name.to_string();
            let mut n = 1;
            while !seen.insert(unique.to_lowercase()) {
                n += 1;
                unique = format!("{n} {name}");
            }
            (path.clone(), unique)
        })
        .collect()
}

/// What a step ran into, unless it was cancelled: that cuts the reading short, which can look like
/// any other failure.
fn unless_cancelled<T>(ctx: &Ctx, done: Result<T, Error>) -> Result<T, Error> {
    if ctx.cancelled() {
        Err(cancelled())
    } else {
        done
    }
}

/// `level` is `store`, `normal` or `best`.
/// Returns how many files it put in.
pub fn create(
    ctx: &Ctx,
    inputs: &[PathBuf],
    to: &str,
    level: &str,
    target: &Path,
) -> Result<usize, Error> {
    unless_cancelled(ctx, write_archive(ctx, inputs, to, level, target))
}

fn write_archive(
    ctx: &Ctx,
    inputs: &[PathBuf],
    to: &str,
    level: &str,
    target: &Path,
) -> Result<usize, Error> {
    let failed = || Error::new("The archive could not be written");
    let mut list = Vec::new();
    for (path, name) in names(inputs) {
        walk(&path, name, &mut list)?;
    }
    let gz = match level {
        "store" => Compression::none(),
        "best" => Compression::best(),
        _ => Compression::default(),
    };
    match to {
        "zip" | "cbz" => {
            let mut zip = ZipWriter::new(File::create_new(target)?);
            let method = if level == "store" {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .compression_level((level == "best").then_some(9))
                .large_file(true);
            for (path, name) in &list {
                zip.start_file(name.as_str(), options)
                    .map_err(|_| failed())?;
                io::copy(&mut Watched(File::open(path)?, ctx), &mut zip)?;
            }
            zip.finish().map_err(|_| failed())?.flush()?;
        }
        "tar" | "tar.gz" => {
            let file = File::create_new(target)?;
            if to == "tar" {
                write_tar(ctx, &list, file)?.flush()?;
            } else {
                write_tar(ctx, &list, GzEncoder::new(file, gz))?.finish()?;
            }
        }
        "tar.xz" => {
            let preset = match level {
                "store" => 0,
                "best" => 9,
                _ => 6,
            };
            let out = XzWriter::new(File::create_new(target)?, XzOptions::with_preset(preset))?;
            write_tar(ctx, &list, out)?.finish()?;
        }
        // ponytail: this zstd writer has one fast level; the `zstd` C library would add 400 KB.
        "tar.zst" => {
            let plain = target.with_extension("part");
            write_tar(ctx, &list, File::create_new(&plain)?)?.flush()?;
            let from = Watched(File::open(&plain)?, ctx);
            let packed = compress_to_vec(from, CompressionLevel::Fastest);
            fs::remove_file(&plain)?;
            fs::write(target, packed)?;
        }
        _ => {
            let mut command = tar_exe()?;
            command.arg("--format=7zip");
            match level {
                "best" => {
                    command.arg("--options=7zip:compression-level=9");
                }
                "store" => {
                    command.arg("--options=7zip:compression=store");
                }
                _ => {}
            }
            // Names and contents go through pipes: as arguments, tar.exe loses non-ANSI letters.
            let mut child = command
                .args(["-cf", "-", "@-"])
                .stdin(Stdio::piped())
                .stdout(File::create_new(target)?)
                .spawn()?;
            let input = child.stdin.take().ok_or_else(failed)?;
            let fed = write_tar(ctx, &list, input).map(drop);
            let status = child.wait()?;
            fed?;
            if !status.success() {
                return Err(failed());
            }
        }
    }
    Ok(list.len())
}

/// The files of a TAR stream, read to the end of what carries it.
fn count_entries(ctx: &Ctx, from: impl Read) -> Result<usize, Error> {
    let mut archive = tar::Archive::new(Watched(from, ctx));
    let mut found = 0;
    for entry in archive.entries()? {
        io::copy(&mut entry?, &mut io::sink())?;
        found += 1;
    }
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(found)
}

/// Opens a written archive again and reads it through.
pub fn verify(ctx: &Ctx, target: &Path, to: &str, files: usize) -> Result<(), Error> {
    unless_cancelled(ctx, read_back(ctx, target, to, files))
}

fn read_back(ctx: &Ctx, target: &Path, to: &str, files: usize) -> Result<(), Error> {
    let failed = || Error::new("The archive could not be written");
    let found = match to {
        "zip" | "cbz" => {
            let mut zip = ZipArchive::new(File::open(target)?).map_err(|_| failed())?;
            for i in 0..zip.len() {
                let part = zip.by_index(i).map_err(|_| failed())?;
                io::copy(&mut Watched(part, ctx), &mut io::sink())?;
            }
            zip.len()
        }
        // `tar -tf` passes a cut 7z, so it is unpacked to a stream and counted.
        "7z" => {
            let mut child = tar_exe()?
                .args(["--format=pax", "-cf", "-", "@-"])
                .stdin(signed(target, "7z")?)
                .stdout(Stdio::piped())
                .spawn()?;
            let out = child.stdout.take().ok_or_else(failed)?;
            let found = count_entries(ctx, out);
            if found.is_err() {
                let _ = child.kill();
            }
            if child.wait()?.success() {
                found?
            } else {
                return Err(failed());
            }
        }
        _ => {
            let from: Box<dyn Read> = if to == "tar" {
                Box::new(File::open(target)?)
            } else {
                unzipped(target, to)?
            };
            count_entries(ctx, from)?
        }
    };
    if found == files {
        Ok(())
    } else {
        Err(failed())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::testing::Bench;

    fn context<'a>(
        out: &'a Path,
        cancel: &'a AtomicBool,
        alive: &'a dyn Fn(),
        beaten: &'a Cell<Option<Instant>>,
    ) -> Ctx<'a> {
        Ctx {
            out,
            limits: crate::LIMITS,
            cancel,
            report: &|_| {},
            alive,
            beaten,
            note: &|_| {},
        }
    }

    #[test]
    fn a_long_archive_shows_that_it_is_alive_and_can_be_cancelled() {
        let bench = Bench::new(&[("a.txt", b"some text to pack")]);
        for to in ["zip", "tar", "tar.gz", "tar.xz", "tar.zst", "7z"] {
            let target = bench.out.join(format!("x.{to}"));
            let beats = Cell::new(0);
            let alive = || beats.set(beats.get() + 1);
            let (cancel, beaten) = (AtomicBool::new(false), Cell::new(None));
            let ctx = context(&bench.out, &cancel, &alive, &beaten);
            let count = create(&ctx, &bench.inputs, to, "normal", &target).expect(to);
            assert!(beats.get() > 0, "{to}: nothing while writing");
            beats.set(0);
            beaten.set(None);
            verify(&ctx, &target, to, count).expect(to);
            assert!(beats.get() > 0, "{to}: nothing while checking");
            cancel.store(true, Ordering::Relaxed);
            let error = verify(&ctx, &target, to, count).expect_err(to);
            assert_eq!(error.0, "Conversion cancelled", "{to}");
            let other = bench.out.join(format!("y.{to}"));
            let error = create(&ctx, &bench.inputs, to, "normal", &other).expect_err(to);
            assert_eq!(error.0, "Conversion cancelled", "{to}");
        }
    }

    fn unpack(bench: &Bench, source: &Path) -> PathBuf {
        let again = Bench::new(&[(
            &source.file_name().unwrap().to_string_lossy(),
            &fs::read(source).unwrap(),
        )]);
        let out = again.run("extract", None).expect("extract");
        let kept = bench.out.join("unpacked");
        fs::create_dir_all(&kept).unwrap();
        for name in ["a.txt", "ü Ω.txt"] {
            let found: Vec<_> = fs::read_dir(&out[0])
                .unwrap()
                .flatten()
                .map(|e| e.file_name())
                .collect();
            fs::copy(out[0].join(name), kept.join(name))
                .unwrap_or_else(|_| panic!("{name} from {source:?}: {found:?}"));
        }
        kept
    }

    #[test]
    fn files_go_into_every_archive_and_come_out_again() {
        let samples: [(&str, &[u8]); 2] = [("a.txt", b"one"), ("ü Ω.txt", b"two")];
        for to in ["zip", "7z"] {
            let bench = Bench::new(&samples);
            let out = bench.run(to, None).expect(to);
            let kept = unpack(&bench, &out[0]);
            assert_eq!(fs::read(kept.join("ü Ω.txt")).unwrap(), b"two", "{to}");
            // And from one archive into each of the others.
            let bytes = fs::read(&out[0]).unwrap();
            for other in ["zip", "7z", "tar", "tar.gz", "tar.xz", "tar.zst"] {
                if other == to {
                    continue;
                }
                let again = Bench::new(&[(&format!("x.{to}"), &bytes)]);
                let out = again.run(other, None).expect(other);
                unpack(&again, &out[0]);
            }
        }
    }

    /// An `mtree` list names files for `tar.exe` to read. The first half shows what the runner's
    /// `tar.exe` does with one; the second that none of it reaches an output.
    #[cfg(windows)]
    #[test]
    fn a_list_in_disguise_reads_no_file() {
        const SECRET: &str = "planted-secret-7f3a";
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret.txt");
        fs::write(&secret, SECRET).unwrap();
        let local = secret.to_string_lossy().replace('\\', "/");
        let (drive, rest) = local.split_once(":/").unwrap();
        let unc = format!("//localhost/{drive}$/{rest}");
        let holds = |bytes: &[u8]| bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes());

        for path in [&local, &unc] {
            let list = format!("#mtree\n./taken.txt type=file content={path}\n");
            let in_iso = |text: &str| {
                let mut iso = text.as_bytes().to_vec();
                iso.resize(ISO_SYSTEM_AREA + 1, b'\n');
                iso.extend_from_slice(b"CD001");
                iso
            };
            let iso = in_iso(&list);
            // Other bytes ahead of the list.
            let late = format!("leading junk\n\n{list}");
            // With a true signature in front of the list, too.
            let after = |signature: &[u8]| [signature, b"\n", list.as_bytes()].concat();
            let samples = [
                ("a.rar", list.clone().into_bytes()),
                ("a.7z", list.clone().into_bytes()),
                ("a.cab", list.clone().into_bytes()),
                ("a.iso", list.clone().into_bytes()),
                ("b.iso", iso),
                ("d.rar", late.clone().into_bytes()),
                ("d.7z", late.clone().into_bytes()),
                ("d.cab", late.clone().into_bytes()),
                ("d.iso", late.clone().into_bytes()),
                ("e.iso", in_iso(&late)),
                ("b.rar", after(b"Rar!\x1a\x07\0")),
                ("c.rar", after(b"Rar!\x1a\x07\x01\0")),
                ("b.7z", after(b"7z\xbc\xaf\x27\x1c")),
                ("b.cab", after(b"MSCF\0\0\0\0")),
            ];
            for (name, bytes) in &samples {
                let file = dir.path().join(name);
                fs::write(&file, bytes).unwrap();
                let raw = tar_exe()
                    .unwrap()
                    .args(["--format=pax", "-cf", "-", "@-"])
                    .stdin(File::open(&file).unwrap())
                    .output()
                    .unwrap();
                println!(
                    "tar.exe unguarded, {name}, unc={}: exit {:?}, secret read: {}",
                    path == &unc,
                    raw.status.code(),
                    holds(&raw.stdout)
                );
                for to in ["extract", "zip", "tar"] {
                    if name.ends_with(to) {
                        continue;
                    }
                    let bench = Bench::new(&[(name, bytes)]);
                    assert!(bench.run(to, None).is_err(), "{name} {to} {path}");
                    assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0, "{name} {to}");
                }
            }
        }
    }

    fn extracted(name: &str, bytes: &[u8]) -> (Bench, Result<Vec<PathBuf>, Error>) {
        let bench = Bench::new(&[(name, bytes)]);
        let out = bench.run("extract", None);
        (bench, out)
    }

    fn tarred(kind: tar::EntryType, name: &str, to: Option<&mut tar::Builder<Vec<u8>>>) -> Vec<u8> {
        let mut own = tar::Builder::new(Vec::new());
        let tar = to.unwrap_or(&mut own);
        let mut header = tar::Header::new_ustar();
        header.set_entry_type(kind);
        header.set_size(0);
        header.set_mode(0o644);
        if kind.is_symlink() {
            header.set_link_name("elsewhere").unwrap();
        }
        tar.append_data(&mut header, name, io::empty()).unwrap();
        own.into_inner().unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn the_note_of_where_it_came_from_goes_along() {
        const NOTE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        let zip = super::super::pack::pack(&[("in/a.txt", b"x")]).unwrap();
        for to in ["extract", "tar"] {
            let bench = Bench::new(&[("a.zip", &zip)]);
            fs::write(with_stream(&bench.inputs[0]), NOTE).unwrap();
            let out = bench.run(to, None).unwrap();
            let file = if to == "extract" {
                out[0].join("in").join("a.txt")
            } else {
                out[0].clone()
            };
            assert_eq!(read_mark(&file).unwrap().as_deref(), Some(NOTE), "{to}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_quarantine_goes_along() {
        const NOTE: &[u8] = b"0081;00000000;Safari;";
        let zip = super::super::pack::pack(&[("In.app/a.txt", b"x")]).unwrap();
        for (to, note) in [
            ("extract", Some(NOTE)),
            ("tar", Some(NOTE)),
            ("extract", None),
            ("tar", None),
        ] {
            let bench = Bench::new(&[("a.zip", &zip)]);
            mark(&bench.inputs[0], note).unwrap();
            let out = bench.run(to, None).unwrap();
            let mut all = vec![out[0].clone()];
            if to == "extract" {
                all.push(out[0].join("In.app"));
                all.push(out[0].join("In.app").join("a.txt"));
            }
            for path in all {
                assert_eq!(read_mark(&path).unwrap().as_deref(), note, "{to} {path:?}");
            }
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn one_marked_file_of_several_marks_the_result() {
        const NOTE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        let png = {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[1, 2, 3, 255]).unwrap();
            writer.finish().unwrap();
            out
        };
        for (to, option, carries) in [
            ("zip", None, true),
            ("pdf", Some("one"), true),
            ("join", None, false),
        ] {
            for note in [Some(NOTE), None] {
                let bench = Bench::new(&[("a.png", &png), ("b.png", &png)]);
                mark(&bench.inputs[1], note).unwrap();
                let out = bench.run(to, option).unwrap();
                let expected = note.filter(|_| carries);
                assert_eq!(read_mark(&out[0]).unwrap().as_deref(), expected, "{to}");
            }
        }
        // Data and sheets whose usual program can run something from them.
        let sheet = Bench::new(&[("a.csv", b"a,b\n1,2\n")]);
        let xlsx = std::fs::read(&sheet.run("xlsx", None).unwrap()[0]).unwrap();
        for (name, bytes, to) in [
            ("a.json", &br#"{"a":1}"#[..], "xml"),
            ("a.xlsx", &xlsx[..], "csv"),
        ] {
            let bench = Bench::new(&[(name, bytes)]);
            mark(&bench.inputs[0], Some(NOTE)).unwrap();
            let out = bench.run(to, None).unwrap();
            assert_eq!(read_mark(&out[0]).unwrap().as_deref(), Some(NOTE), "{to}");
        }
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("a").join("b");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("c.txt"), b"x").unwrap();
        let folder = [dir.path().join("a")];
        assert_eq!(mark_of(&folder).unwrap(), None);
        mark(&deep.join("c.txt"), Some(NOTE)).unwrap();
        assert_eq!(mark_of(&folder).unwrap().as_deref(), Some(NOTE));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_approval_never_passes_on() {
        const APPROVED_ONE: &[u8] = b"00c1;00000000;a;";
        const NEW_ONE: &[u8] = b"0081;00000000;b;";
        let dir = tempfile::tempdir().unwrap();
        let two = [dir.path().join("a"), dir.path().join("b")];
        for (path, note) in two.iter().zip([APPROVED_ONE, NEW_ONE]) {
            fs::write(path, b"x").unwrap();
            mark(path, Some(note)).unwrap();
        }
        assert_eq!(mark_of(&two).unwrap().as_deref(), Some(NEW_ONE));
        let one = mark_of(&two[..1]).unwrap();
        assert_eq!(one.as_deref(), Some(&b"0081;00000000;a;"[..]));
    }

    #[test]
    fn every_member_is_read_and_checked() {
        // Two zstd frames after one another are one file.
        let mut two = compress_to_vec(&b"one "[..], CompressionLevel::Fastest);
        two.extend(compress_to_vec(&b"two"[..], CompressionLevel::Fastest));
        let (_bench, out) = extracted("n.zst", &two);
        assert_eq!(fs::read(out.unwrap()[0].join("n")).unwrap(), b"one two");
        // A wrong checksum behind the end mark of the TAR inside.
        let inner = tarred(tar::EntryType::Regular, "a", None);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&inner).unwrap();
        let mut packed = gz.finish().unwrap();
        let at = packed.len() - 8;
        packed[at] ^= 1;
        assert!(extracted("x.tar.gz", &packed).1.is_err());
    }

    #[test]
    fn a_huge_xz_dictionary_is_refused() {
        let mut xz = XzWriter::new(Vec::new(), XzOptions::with_preset(0)).unwrap();
        xz.write_all(b"x").unwrap();
        let mut packed = xz.finish().unwrap();
        // The block header: size, flags, filter, length of its setting, the dictionary, a CRC.
        let end = 12 + (usize::from(packed[12]) + 1) * 4;
        assert_eq!(packed[14], 0x21);
        packed[16] = 40;
        let mut crc = flate2::Crc::new();
        crc.update(&packed[12..end - 4]);
        packed[end - 4..end].copy_from_slice(&crc.sum().to_le_bytes());
        assert!(extracted("n.xz", &packed).1.is_err());
    }

    #[test]
    fn long_name_records_are_measured_first() {
        let mut tar = tar::Builder::new(Vec::new());
        tar.append_pax_extensions([("comment", vec![b'x'; 2 << 20].as_slice())])
            .unwrap();
        tarred(tar::EntryType::Regular, "a", Some(&mut tar));
        assert!(extracted("a.tar", &tar.into_inner().unwrap()).1.is_err());
        // A long name of a usual size still works.
        let name = "n".repeat(150);
        let mut tar = tar::Builder::new(Vec::new());
        tar.append_pax_extensions([("path", name.as_bytes())])
            .unwrap();
        tarred(tar::EntryType::Regular, "short", Some(&mut tar));
        let (_bench, out) = extracted("b.tar", &tar.into_inner().unwrap());
        assert!(out.unwrap()[0].join(&name).is_file());
    }

    #[test]
    fn links_are_counted_and_an_empty_result_is_an_error() {
        let mut tar = tar::Builder::new(Vec::new());
        tarred(tar::EntryType::Regular, "a", Some(&mut tar));
        tarred(tar::EntryType::Symlink, "b", Some(&mut tar));
        let bytes = tar.into_inner().unwrap();
        let bench = Bench::new(&[("a.tar", &bytes)]);
        let events = std::cell::RefCell::new(String::new());
        crate::run(
            "extract",
            None,
            &bench.inputs,
            &bench.out,
            &bench.values,
            &|line| events.borrow_mut().push_str(&line),
        )
        .unwrap();
        assert!(events.borrow().contains("1 link left out"));
        let only = tarred(tar::EntryType::Symlink, "b", None);
        let (bench, out) = extracted("b.tar", &only);
        assert!(out.is_err());
        assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0);
    }

    #[test]
    fn deep_and_superscript_device_names_are_refused() {
        assert!(safe_name(&"a/".repeat(64)).is_ok());
        assert!(safe_name(&"a/".repeat(65)).is_err());
        for name in ["COM\u{b9}", "lpt\u{b3}.txt"] {
            assert!(safe_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_cut_archive_does_not_pass_the_second_look() {
        let bench = Bench::new(&[("a.txt", b"some text to pack")]);
        let cancel = AtomicBool::new(false);
        let beaten = Cell::new(None);
        let ctx = context(&bench.out, &cancel, &|| {}, &beaten);
        for to in ["zip", "tar.gz", "tar.xz", "tar.zst", "7z"] {
            let target = bench.out.join(format!("x.{to}"));
            let count = create(&ctx, &bench.inputs, to, "normal", &target).unwrap();
            verify(&ctx, &target, to, count).unwrap();
            let whole = fs::read(&target).unwrap();
            // tar.exe fills the end of what it writes with zeros; the cut is into what stands before.
            let used = whole.iter().rposition(|b| *b != 0).unwrap() + 1;
            fs::write(&target, &whole[..used / 2]).unwrap();
            assert!(verify(&ctx, &target, to, count).is_err(), "{to}");
        }
    }

    #[test]
    fn unsafe_names_are_refused() {
        for name in [
            "../x",
            "a/../../x",
            "/x",
            "C:/x",
            "C:x",
            "a:stream",
            "CON",
            "com1.txt",
            "a./b",
            "..\\x",
        ] {
            assert!(safe_name(name).is_err(), "{name}");
        }
        assert_eq!(
            safe_name("./a/b.txt").unwrap(),
            Path::new("a").join("b.txt")
        );
    }

    #[test]
    fn hostile_and_broken_archives_leave_nothing() {
        let zip = super::super::pack::pack(&[("../evil.txt", b"x")]).unwrap();
        for (name, bytes) in [
            ("bad.zip", zip.as_slice()),
            ("broken.zip", b"PK\x03\x04".as_slice()),
            ("broken.7z", b"7z\xbc\xaf\x27\x1c....".as_slice()),
        ] {
            let bench = Bench::new(&[(name, bytes)]);
            assert!(bench.run("extract", None).is_err(), "{name}");
            assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0, "{name}");
        }
    }
}
