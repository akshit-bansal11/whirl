//! Archives. ZIP, TAR, gzip, bzip2, xz and zstd are read here; 7z, RAR, ISO and CAB are turned
//! into a TAR stream by Windows' own `tar.exe`. Either way every name is checked and every file is
//! written by this code, never by the other program.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bzip2::read::MultiBzDecoder;
use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzReader, XzWriter};
use ruzstd::decoding::StreamingDecoder;
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Ctx, Error};

const MAX_ENTRIES: usize = 100_000;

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
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let base = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        let numbered = base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.ends_with(|c: char| c.is_ascii_digit());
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
        let written = io::copy(&mut from.take(self.left.saturating_add(1)), &mut file)?;
        if written > self.left {
            return Err(Error::new("The archive unpacks to too much"));
        }
        self.left -= written;
        Ok(())
    }

    fn tar(&mut self, from: impl Read) -> Result<(), Error> {
        let mut archive = tar::Archive::new(from);
        for entry in archive.entries()? {
            let mut entry = entry?;
            let kind = entry.header().entry_type();
            let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
            if kind.is_dir() || kind.is_file() || kind.is_contiguous() {
                self.put(&name, kind.is_dir(), &mut entry)?;
            } else if !kind.is_pax_global_extensions() {
                return Err(Error::new("The archive holds a link, so nothing was taken"));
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
                return Err(Error::new("The archive holds a link, so nothing was taken"));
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

#[cfg(not(windows))]
fn system32() -> Option<PathBuf> {
    None
}

fn tar_exe() -> Result<Command, Error> {
    let exe = system32()
        .map(|d| d.join("tar.exe"))
        .filter(|p| p.is_file())
        .ok_or_else(|| Error::new("This version of Windows cannot do that format"))?;
    let mut command = Command::new(exe);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

/// Only the first frame: tools write one.
fn zstd(source: &Path) -> Result<impl Read, Error> {
    StreamingDecoder::new(File::open(source)?).map_err(|_| Error::new("The archive is damaged"))
}

/// Unpacks `source` into `root`, which exists and is empty.
pub fn extract(ctx: &Ctx, source: &Path, kind: &str, root: &Path) -> Result<(), Error> {
    let mut sink = Sink {
        root,
        ctx,
        left: ctx.limits.unpacked,
        entries: 0,
    };
    match kind {
        "zip" | "cbz" => sink.zip(source),
        "tar" => sink.tar(File::open(source)?),
        "tar.gz" | "tgz" => sink.tar(MultiGzDecoder::new(File::open(source)?)),
        "tar.bz2" => sink.tar(MultiBzDecoder::new(File::open(source)?)),
        // ponytail: the decoder allocates the dictionary the file asks for, up to the format's 4 GB.
        "tar.xz" => sink.tar(XzReader::new(File::open(source)?, true)),
        "tar.zst" => sink.tar(zstd(source)?),
        "gz" | "bz2" | "xz" | "zst" => {
            let name = source.file_stem().unwrap_or_default().to_string_lossy();
            let file = File::open(source)?;
            let mut from: Box<dyn Read> = match kind {
                "gz" => Box::new(MultiGzDecoder::new(file)),
                "bz2" => Box::new(MultiBzDecoder::new(file)),
                "xz" => Box::new(XzReader::new(file, true)),
                _ => Box::new(zstd(source)?),
            };
            sink.put(&name, false, &mut from)
        }
        _ => {
            let mut child = tar_exe()?
                .args([
                    "--format=pax",
                    "--options=pax:hdrcharset=UTF-8",
                    "-cf",
                    "-",
                    "@-",
                ])
                .stdin(File::open(source)?)
                .stdout(Stdio::piped())
                .spawn()?;
            let out = child
                .stdout
                .take()
                .ok_or_else(|| Error::new("The archive could not be read"))?;
            let read = sink.tar(out);
            if read.is_err() {
                let _ = child.kill();
            }
            let status = child.wait()?;
            read?;
            if status.success() {
                Ok(())
            } else {
                Err(Error::new("The archive is damaged or has a password"))
            }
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
fn write_tar<W: Write>(list: &[(PathBuf, String)], to: W) -> Result<W, Error> {
    let mut tar = tar::Builder::new(to);
    for (path, name) in list {
        let file = File::open(path)?;
        tar.append_pax_extensions([("path", name.as_bytes())])?;
        let mut header = tar::Header::new_ustar();
        header.set_size(file.metadata()?.len());
        header.set_mode(0o644);
        header.set_path("file")?;
        header.set_cksum();
        tar.append(&header, file)?;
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

/// `level` is `store`, `normal` or `best`.
pub fn create(inputs: &[PathBuf], to: &str, level: &str, target: &Path) -> Result<(), Error> {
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
                io::copy(&mut File::open(path)?, &mut zip)?;
            }
            zip.finish().map_err(|_| failed())?.flush()?;
        }
        "tar" | "tar.gz" => {
            let file = File::create_new(target)?;
            if to == "tar" {
                write_tar(&list, file)?.flush()?;
            } else {
                write_tar(&list, GzEncoder::new(file, gz))?.finish()?;
            }
        }
        "tar.xz" => {
            let preset = match level {
                "store" => 0,
                "best" => 9,
                _ => 6,
            };
            let out = XzWriter::new(File::create_new(target)?, XzOptions::with_preset(preset))?;
            write_tar(&list, out)?.finish()?;
        }
        // ponytail: this zstd writer has one fast level; the `zstd` C library would add 400 KB.
        "tar.zst" => {
            let plain = target.with_extension("part");
            write_tar(&list, File::create_new(&plain)?)?.flush()?;
            let packed = compress_to_vec(File::open(&plain)?, CompressionLevel::Fastest);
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
            let fed = write_tar(&list, input).map(drop);
            let status = child.wait()?;
            fed?;
            if !status.success() {
                return Err(failed());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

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
