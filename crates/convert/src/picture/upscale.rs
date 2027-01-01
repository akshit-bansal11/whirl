//! Upscaling: the entry of the wheel, and the run of the downloaded engine. The engine is a
//! child of this program, so the job that holds this program holds it too.

use std::io::{Read, Seek, SeekFrom};
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use whirl_core::addons::{folder, here, present};
use whirl_core::upscale::{
    AMOUNTS, ENGINE, MAX_PIXELS, MODELS, Model, NO_PICTURE, NO_VULKAN, OFFER, Step, args, check,
    option, overall, passes, percent, steps, why,
};

use super::img::Img;
use super::{decode, system};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
#[cfg(windows)]
use windows::core::HSTRING;

use crate::{Choice, Ctx, Error, Job, Kind, Offer};

const GET_ONE: &str = "Download an upscaling model on the Add-ons page first";
const SEVERAL_PAGES: &str = "This picture has several pages. Convert it to pictures first";
const ANIMATED: &str = "Animated pictures cannot be upscaled";
const STUCK: &str = "The graphics card stopped responding";
/// A slow graphics chip may need minutes for one tile, and says nothing meanwhile. Only an engine
/// that says nothing for this long is taken for stuck.
const QUIET: Duration = Duration::from_secs(30 * 60);
/// The most time the sizes of all files together may take, while the wheel waits.
const PROBE: Duration = Duration::from_secs(1);
const FULL: &str = "The disk is full.";

fn installed() -> Vec<&'static Model> {
    let Some(dir) = folder() else {
        return Vec::new();
    };
    MODELS
        .iter()
        .filter(|m| present(&dir, here(), m.addon).is_some())
        .collect()
}

fn model_icon(key: &str) -> &'static str {
    match key {
        "photo" => "lib:camera",
        "drawings" => "lib:brush",
        "fast" => "lib:bolt",
        _ => "lib:gem",
    }
}

/// The entry for these models. Without one it has no options, and whirl.exe opens the Add-ons
/// page for it.
fn entry(models: &[&Model]) -> Offer {
    let mut offer = Offer::tool(OFFER, "Upscale", "lib:sparkles");
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        offer.off = Some(whirl_core::addons::NO_ENGINE.to_owned());
    }
    if models.is_empty() {
        return offer;
    }
    offer.choose = true;
    offer.options = AMOUNTS
        .iter()
        .zip(["lib:sparkle", "lib:sparkles", "lib:flame", "lib:rocket"])
        .map(|(amount, icon)| {
            let label = format!("{amount}x");
            match models {
                [one] => Choice {
                    icon: Some(icon),
                    ..Choice::new(format!("{amount}x:{}", one.key), label)
                },
                _ => {
                    let mut choice = Choice::new(label.clone(), label);
                    choice.icon = Some(icon);
                    choice.options = models
                        .iter()
                        .map(|m| Choice {
                            icon: Some(model_icon(m.key)),
                            ..Choice::new(format!("{amount}x:{}", m.key), m.label)
                        })
                        .collect();
                    choice
                }
            }
        })
        .collect();
    offer
}

pub(super) fn offer() -> Offer {
    entry(&installed())
}

/// What the header of a picture says about it.
#[derive(Clone, Copy)]
enum Probe {
    Size(u32, u32),
    /// Animated, or of several pages: not offered.
    Several,
    Unknown,
}

/// FILE_ATTRIBUTE_OFFLINE and FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: opening such a file would
/// fetch it.
#[cfg(windows)]
const AWAY: u32 = 0x1000 | 0x40_0000;

#[cfg(windows)]
fn away(attributes: u32) -> bool {
    attributes & AWAY != 0
}

/// Only headers are read. What cannot be told that way (SVG, JXL, ICNS, the rarer formats) is
/// judged by the run.
fn probe(path: &Path) -> Probe {
    let kind = Kind::of(path);
    if kind.is_any(super::RARE) || kind.is_any(&["svg", "svgz", "jxl", "icns"]) {
        return Probe::Unknown;
    }
    let there = std::fs::metadata(path).is_ok_and(|m| m.is_file() && !in_the_cloud(&m));
    if !there {
        return Probe::Unknown;
    }
    if std::fs::File::open(path).is_ok_and(animated) {
        return Probe::Several;
    }
    let icon = kind.is_any(&["ico", "cur"]);
    match dimensions(path) {
        Ok((w, h, frames)) if frames == 1 || icon => Probe::Size(w, h),
        Ok(_) => Probe::Several,
        Err(_) => Probe::Unknown,
    }
}

#[cfg(windows)]
fn in_the_cloud(file: &std::fs::Metadata) -> bool {
    away(file.file_attributes())
}

/// Unix has no common mark for a file that is not really here.
#[cfg(unix)]
fn in_the_cloud(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(windows)]
fn dimensions(path: &Path) -> Result<(u32, u32, u32), Error> {
    system::dimensions(path)
}

// ponytail: only PNG and JPEG are told from their headers; the others get no note, and the run
// checks their size.
#[cfg(unix)]
fn dimensions(path: &Path) -> Result<(u32, u32, u32), Error> {
    let mut head = Vec::new();
    std::fs::File::open(path)?
        .take(256 << 10)
        .read_to_end(&mut head)?;
    header_size(&head)
        .map(|(w, h)| (w, h, 1))
        .ok_or_else(|| Error::new(NO_PICTURE))
}

#[cfg(unix)]
fn header_size(file: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize, long: usize| {
        let bytes = file.get(at..at + long)?;
        Some(bytes.iter().fold(0, |n, &b| n << 8 | u32::from(b)))
    };
    if file.starts_with(b"\x89PNG") {
        return Some((number(16, 4)?, number(20, 4)?));
    }
    if !file.starts_with(b"\xff\xd8") {
        return None;
    }
    let mut at = 2;
    while *file.get(at)? == 0xff {
        let marker = *file.get(at + 1)?;
        // A start of frame; the other three of the range are tables.
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            return Some((number(at + 7, 2)?, number(at + 5, 2)?));
        }
        at += 2 + number(at + 2, 2)? as usize;
    }
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
fn has_vulkan() -> bool {
    // SAFETY: a fixed name. The library stays loaded, which is of no account.
    !unsafe { libc::dlopen(c"libvulkan.so.1".as_ptr(), libc::RTLD_LAZY) }.is_null()
}

/// The engine brings its own way to Metal. Whether there is a graphics card, it says itself.
#[cfg(target_os = "macos")]
fn has_vulkan() -> bool {
    true
}

/// An APNG or an animated WEBP, which Windows may read as one still picture.
fn animated(mut file: impl Read + Seek) -> bool {
    let mut head = [0; 21];
    if file.read_exact(&mut head).is_err() {
        return false;
    }
    if head.starts_with(b"RIFF") && &head[8..16] == b"WEBPVP8X" {
        // The animation bit of the extended header.
        return head[20] & 2 != 0;
    }
    if !head.starts_with(b"\x89PNG") || file.seek(SeekFrom::Start(8)).is_err() {
        return false;
    }
    // The chunk that makes it one comes before the first of the pixels.
    let mut chunk = [0; 8];
    for _ in 0..1000 {
        if file.read_exact(&mut chunk).is_err() {
            break;
        }
        match &chunk[4..] {
            b"acTL" => return true,
            b"IDAT" => break,
            _ => {}
        }
        let length = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        if file.seek(SeekFrom::Current(i64::from(length) + 4)).is_err() {
            break;
        }
    }
    false
}

/// The largest size among the files. Looked at on a thread of its own, so a slow or stuck file
/// cannot hold up the menu: after `budget` the size is unknown. That thread ends with the
/// program. `None` when a file is not offered.
fn largest(
    files: &[PathBuf],
    budget: Duration,
    look: impl Fn(&Path) -> Probe + Send + 'static,
) -> Option<Option<(u32, u32)>> {
    let (send, probes) = mpsc::channel();
    let files = files.to_vec();
    let count = files.len();
    std::thread::spawn(move || {
        for file in &files {
            if send.send(look(file)).is_err() {
                break;
            }
        }
    });
    let began = Instant::now();
    let mut largest: Option<(u32, u32)> = None;
    for _ in 0..count {
        let left = budget.saturating_sub(began.elapsed());
        match probes.recv_timeout(left) {
            Ok(Probe::Size(w, h)) => {
                let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
                if largest.is_none_or(|l| area((w, h)) > area(l)) {
                    largest = Some((w, h));
                }
            }
            Ok(Probe::Several) => return None,
            Ok(Probe::Unknown) => {}
            // Too slow, or the reader of one of them crashed.
            Err(_) => return Some(None),
        }
    }
    Some(largest)
}

#[cfg(windows)]
fn has_vulkan() -> bool {
    std::env::var_os("SystemRoot")
        .is_some_and(|root| Path::new(&root).join("System32/vulkan-1.dll").is_file())
}

/// Puts the size of each result in the entry, judged by the largest file, and greys what cannot
/// be made.
fn annotate(offer: &mut Offer, largest: Option<(u32, u32)>, vulkan: bool) {
    for (choice, amount) in offer.options.iter_mut().zip(AMOUNTS) {
        if let Some((w, h)) = largest {
            let times = u64::from(amount);
            choice.note = Some(format!(
                "{} x {}",
                u64::from(w) * times,
                u64::from(h) * times
            ));
            choice.off = check(w, h, amount).err().map(str::to_owned);
        }
        if !vulkan {
            choice.off = Some(NO_VULKAN.trim_end_matches('.').to_owned());
        }
    }
}

/// Looks at the files for the entry in `offers`. It is taken out when one of them is animated.
pub(crate) fn size_up(offers: &mut Vec<Offer>, files: &[PathBuf]) {
    let Some(at) = offers.iter().position(|o| o.id == OFFER) else {
        return;
    };
    // Without a model there is nothing to say, and no file is opened.
    if offers[at].options.is_empty() {
        return;
    }
    match largest(files, PROBE, probe) {
        Some(size) => annotate(&mut offers[at], size, has_vulkan()),
        None => {
            offers.remove(at);
        }
    }
}

pub(super) fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let (amount, model) = job
        .option
        .and_then(option)
        .ok_or_else(|| Error::new(GET_ONE))?;
    let dir = folder()
        .filter(|dir| present(dir, here(), model.addon).is_some())
        .ok_or_else(|| Error::new(GET_ONE))?;
    upscale(&dir.join(ENGINE), &dir, &job.inputs[0], amount, model, ctx)
}

/// The folder for what is made on the way, gone again however the run ends.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        // What cannot go now goes with the staging folder.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn upscale(
    engine: &Path,
    dir: &Path,
    source: &Path,
    amount: u32,
    model: &Model,
    ctx: &Ctx,
) -> Result<Vec<PathBuf>, Error> {
    let mut picture = decode(source, ctx)?;
    if picture.frames.len() > 1 {
        return Err(Error::new(if picture.pages {
            SEVERAL_PAGES
        } else {
            ANIMATED
        }));
    }
    let img = picture.frames.swap_remove(0).img;
    let (w, h) = (img.w, img.h);
    check(w, h, amount).map_err(Error::new)?;
    let icc = std::mem::take(&mut picture.icc);

    // Its own for each file: one that cannot be removed does not stop the next.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let work = Work(ctx.out.join(format!(".upscale-{n}")));
    std::fs::create_dir(&work.0)?;
    let mut input = work.0.join("in.png");
    let raw = u64::from(w) * u64::from(h) * 4;
    write_png(&input, &img).map_err(|e| or_full(ctx.out, raw, e))?;
    drop(img);

    // The engine is given `models/..`, which Windows reads by the text alone. Elsewhere the
    // folder has to be there: the engine of macOS crashes without it. A failure is the engine's
    // to report.
    #[cfg(unix)]
    let _ = std::fs::create_dir(dir.join("models"));
    let sizes = passes(w, h, amount);
    let (mut pass, mut made) = (0, input.clone());
    for (i, step) in steps(amount).iter().enumerate() {
        if ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        match step {
            Step::Pass => {
                made = work.0.join(format!("{i}.png"));
                let size = sizes[pass];
                let mut command = Command::new(engine);
                command
                    .args(args(dir, &input, &made, model, size))
                    .current_dir(dir);
                // The last few percent are for what comes after the engine.
                let bytes = size.0 * size.1 * 4;
                #[cfg(target_os = "linux")]
                free_memory(&mut command);
                one_pass(command, ctx, &|p| {
                    ctx.progress(overall(&sizes, pass, p) * 0.95);
                })
                .and_then(|()| verify(&made, size))
                .map_err(|e| or_full(ctx.out, bytes, e))?;
                pass += 1;
            }
            Step::Half => {
                let file = std::fs::read(&made)?;
                let (big, _) = system::decode(&file, false, MAX_PIXELS)?;
                drop(file);
                let small = big.resize(big.w / 2, big.h / 2);
                drop(big);
                made = work.0.join(format!("{i}.png"));
                let bytes = u64::from(small.w) * u64::from(small.h) * 4;
                write_png(&made, &small).map_err(|e| or_full(ctx.out, bytes, e))?;
            }
        }
        // What the last step read is not needed any more.
        let _ = std::fs::remove_file(&input);
        input.clone_from(&made);
    }

    let stem = source
        .file_stem()
        .map_or_else(|| "file".into(), |s| s.to_string_lossy());
    let path = ctx.output(Path::new(&format!("{stem} ({amount}x).png")), "png");
    if icc.is_empty() {
        std::fs::rename(&made, &path)?;
    } else {
        let file = std::fs::read(&made)?;
        let need = file.len() as u64 + icc.len() as u64;
        std::fs::write(&path, with_profile(&file, &icc)?)
            .map_err(|e| or_full(ctx.out, need, e.into()))?;
    }
    ctx.progress(1.0);
    Ok(vec![path])
}

/// A graphics driver reserves far more addresses than the limit of this program allows. The
/// engine ends with this program.
#[cfg(target_os = "linux")]
fn free_memory(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    crate::contract::die_with_us(command);
    // SAFETY: `getrlimit` and `setrlimit` are safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            let mut most = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            libc::getrlimit(libc::RLIMIT_AS, &mut most);
            most.rlim_cur = most.rlim_max;
            libc::setrlimit(libc::RLIMIT_AS, &most);
            Ok(())
        });
    }
}

/// `error`, unless there was no room for the `need` bytes of the step that failed: the engine
/// says nothing of a full disk, it leaves no picture.
#[cfg(windows)]
fn or_full(dir: &Path, need: u64, error: Error) -> Error {
    let mut free = 0;
    // SAFETY: a folder's path and one plain out value.
    let asked = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None) };
    if asked.is_ok() && free < need {
        Error::new(FULL)
    } else {
        error
    }
}

#[cfg(unix)]
fn or_full(dir: &Path, need: u64, error: Error) -> Error {
    use std::os::unix::ffi::OsStrExt;
    let Ok(dir) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return error;
    };
    // SAFETY: a zeroed out value and a folder's path that ends with a zero.
    let free = unsafe {
        let mut all: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(dir.as_ptr(), &mut all) == 0)
            // The types differ from system to system.
            .then(|| (all.f_bavail as u64).saturating_mul(all.f_frsize as u64))
    };
    if free.is_some_and(|free| free < need) {
        Error::new(FULL)
    } else {
        error
    }
}

/// RGB when nothing is clear, which saves the engine a quarter of its memory.
fn write_png(path: &Path, img: &Img) -> Result<(), Error> {
    let failed = |_| Error::new("A file could not be written");
    let file = std::io::BufWriter::new(std::fs::File::create_new(path)?);
    let mut encoder = png::Encoder::new(file, img.w, img.h);
    let opaque = img.opaque();
    encoder.set_color(if opaque {
        png::ColorType::Rgb
    } else {
        png::ColorType::Rgba
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    if opaque {
        let rgb: Vec<u8> = img
            .px
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        writer.write_image_data(&rgb).map_err(failed)?;
    } else {
        writer.write_image_data(&img.px).map_err(failed)?;
    }
    writer.finish().map_err(failed)
}

/// Ends the engine however its pass ends.
struct Engine(Child);

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs the engine once. `on` gets each percent it says. A sign of life goes out while it runs,
/// also when it says nothing for minutes.
fn one_pass(mut command: Command, ctx: &Ctx, on: &dyn Fn(f32)) -> Result<(), Error> {
    let failed = || Error::new("The upscaling engine could not be started.");
    let mut engine = Engine(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| failed())?,
    );
    let mut pipe = engine.0.stderr.take().ok_or_else(failed)?;
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut chunk, mut line) = ([0; 4096], Vec::new());
        while let Ok(got @ 1..) = pipe.read(&mut chunk) {
            for &byte in &chunk[..got] {
                if byte == b'\n' || byte == b'\r' {
                    let _ = send.send(String::from_utf8_lossy(&line).into_owned());
                    line.clear();
                } else if line.len() < 4096 {
                    line.push(byte);
                }
            }
        }
        let _ = send.send(String::from_utf8_lossy(&line).into_owned());
    });
    let mut no_gpu = false;
    // Added up, and at most a second at a time, so that sleep does not count.
    let (mut quiet, mut looked) = (Duration::ZERO, Instant::now());
    loop {
        if ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        let got = lines.recv_timeout(Duration::from_millis(200));
        quiet += looked.elapsed().min(Duration::from_secs(1));
        looked = Instant::now();
        match got {
            Ok(line) => {
                quiet = Duration::ZERO;
                no_gpu |= line.contains("invalid gpu device");
                if let Some(p) = percent(&line) {
                    on(p);
                }
            }
            Err(RecvTimeoutError::Timeout) if quiet > QUIET => return Err(Error::new(STUCK)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = engine.0.wait()?;
    if status.success() && !no_gpu {
        Ok(())
    } else {
        Err(Error::new(why(status.code(), no_gpu)))
    }
}

/// The engine can end well and leave nothing, or half a file.
fn verify(path: &Path, size: (u64, u64)) -> Result<(), Error> {
    let none = || Error::new(NO_PICTURE);
    let mut file = std::fs::File::open(path).map_err(|_| none())?;
    let mut head = [0; 24];
    let mut tail = [0; 8];
    file.read_exact(&mut head).map_err(|_| none())?;
    file.seek(SeekFrom::End(-8)).map_err(|_| none())?;
    file.read_exact(&mut tail).map_err(|_| none())?;
    let number = |at: usize| {
        u64::from(u32::from_be_bytes([
            head[at],
            head[at + 1],
            head[at + 2],
            head[at + 3],
        ]))
    };
    // The end chunk and its checksum.
    let whole = head.starts_with(b"\x89PNG") && tail == *b"IEND\xae\x42\x60\x82";
    if whole && (number(16), number(20)) == size {
        Ok(())
    } else {
        Err(none())
    }
}

/// The PNG with this colour profile, in place of any other word about its colours. The pixels are
/// not touched.
fn with_profile(png: &[u8], icc: &[u8]) -> Result<Vec<u8>, Error> {
    let broken = || Error::new(NO_PICTURE);
    let mut out = png.get(..8).ok_or_else(broken)?.to_vec();
    out.reserve(png.len() + icc.len());
    let mut at = 8;
    while at < png.len() {
        let head = png.get(at..at + 8).ok_or_else(broken)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let chunk = png.get(at..at + 12 + length).ok_or_else(broken)?;
        at += 12 + length;
        let name = &head[4..];
        if [&b"iCCP"[..], b"sRGB", b"gAMA", b"cHRM"].contains(&name) {
            continue;
        }
        out.extend_from_slice(chunk);
        if name == b"IHDR" {
            let mut body = b"iCCPicc\0\0".to_vec();
            body.extend(miniz_oxide::deflate::compress_to_vec_zlib(icc, 6));
            let mut crc = flate2::Crc::new();
            crc.update(&body);
            out.extend(((body.len() - 4) as u32).to_be_bytes());
            out.extend(body);
            out.extend(crc.sum().to_be_bytes());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
