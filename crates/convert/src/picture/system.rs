//! Pictures on macOS and Linux; `wic.rs` is this module on Windows. PNG, GIF and WEBP are read
//! here. The rest goes through ImageIO on macOS (`system/imageio.rs`) and through `whirl-media`
//! on Linux, where a written JPG, BMP or TIFF holds no other metadata than a JPG's colour
//! profile.

use std::borrow::Cow;
#[cfg(not(target_os = "macos"))]
use std::fs::File;
use std::io::Cursor;
#[cfg(not(target_os = "macos"))]
use std::io::{Read, Write};
#[cfg(not(target_os = "macos"))]
use std::os::fd::FromRawFd;
#[cfg(not(target_os = "macos"))]
use std::process::{Command, Stdio};

use super::img::Img;
#[cfg(not(target_os = "macos"))]
use super::meta;
use crate::Error;
#[cfg(not(target_os = "macos"))]
use crate::contract::{die_with_us, media_program, not_here};

#[cfg(target_os = "macos")]
mod imageio;
#[cfg(target_os = "macos")]
pub(crate) use imageio::{Rect, pages, pixels, raw, reads, writes};
#[cfg(target_os = "macos")]
use imageio::{decode as other, encode as other_encode};

/// Read through `whirl-media`.
#[cfg(not(target_os = "macos"))]
const BY_MEDIA: &[&str] = &[
    "jpg", "bmp", "dib", "tiff", "dds", "ico", "cur", "heic", "heif", "avif",
];
/// Nothing here reads these.
#[cfg(not(target_os = "macos"))]
const UNREAD: &[&str] = &[
    "jxr", "wdp", "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "pef", "srw",
];
const FAILED: &str = "This picture could not be converted";

#[cfg(not(target_os = "macos"))]
pub fn reads(ext: &str) -> bool {
    !UNREAD.contains(&ext) && (media_program().is_some() || !BY_MEDIA.contains(&ext))
}

#[cfg(not(target_os = "macos"))]
pub fn writes(format: &str) -> bool {
    media_program().is_some() || !matches!(format, "jpg" | "bmp" | "tiff")
}

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Png,
    Jpg,
    Bmp,
    Tiff,
    /// Only to make samples.
    #[cfg(all(test, target_os = "macos"))]
    Heic,
}

#[derive(Clone, Copy)]
pub struct Options<'a> {
    pub format: Format,
    /// JPG quality, 1 to 100.
    pub quality: u8,
    /// TIFF compression: 1 none, 6 ZIP, else LZW.
    pub tiff: u8,
    /// Not written on Linux.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub dpi: f64,
    pub icc: &'a [u8],
    /// Not copied on Linux.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub metadata: Option<&'a [u8]>,
}

fn too_large() -> Error {
    Error::new("The picture is too large")
}

#[cfg(not(target_os = "macos"))]
/// One run of `whirl-media`, the input on stdin and the result from stdout. With `seek` the input
/// is a file in memory, for a demuxer that goes back and forth.
fn media(
    before: &[&str],
    after: &[&str],
    input: &[u8],
    seek: bool,
    most: u64,
) -> Result<Vec<u8>, Error> {
    let (protocol, name, stdin) = if seek {
        ("file", "/dev/stdin", Stdio::from(in_memory(input)?))
    } else {
        ("pipe", "pipe:0", Stdio::piped())
    };
    let failed = || Error::new(FAILED);
    let mut command = Command::new(media_program().ok_or_else(not_here)?);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            protocol,
        ])
        .args(before)
        .args(["-i", name])
        .args(after)
        .args(["-f", "image2pipe", "pipe:1"])
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    die_with_us(&mut command);
    let mut child = command.spawn()?;
    let to = child.stdin.take();
    let from = child.stdout.take().ok_or_else(failed)?;
    let mut out = Vec::new();
    let read = std::thread::scope(|scope| {
        // A program that stops reading shows in its status.
        if let Some(mut to) = to {
            scope.spawn(move || {
                let _ = to.write_all(input);
            });
        }
        let read = from.take(most).read_to_end(&mut out);
        if out.len() as u64 >= most {
            let _ = child.kill();
        }
        read
    });
    let status = child.wait()?;
    read?;
    if status.success() && !out.is_empty() {
        Ok(out)
    } else {
        Err(failed())
    }
}

#[cfg(not(target_os = "macos"))]
fn in_memory(bytes: &[u8]) -> Result<File, Error> {
    // SAFETY: a fixed name; the descriptor that comes back is owned by nobody else.
    let made = unsafe { libc::memfd_create(c"whirl".as_ptr(), libc::MFD_CLOEXEC) };
    if made < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: as above.
    let mut file = unsafe { File::from_raw_fd(made) };
    file.write_all(bytes)?;
    Ok(file)
}

/// HEIC or AVIF, by the brand of the first box.
#[cfg(not(target_os = "macos"))]
fn is_heif(file: &[u8]) -> bool {
    const BRANDS: [&[u8]; 10] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1", b"avif", b"avis",
    ];
    file.get(4..8) == Some(b"ftyp".as_slice())
        && file.get(8..12).is_some_and(|brand| BRANDS.contains(&brand))
}

/// Whether a size the file states (`ispe`: of a picture, a tile or a whole grid) is over the
/// limit. The decoder's own limit does not cover the picture a grid is put together into.
#[cfg(not(target_os = "macos"))]
fn states_more_than(file: &[u8], max_pixels: u64) -> bool {
    let number = |at: usize| {
        let bytes = file.get(at..at + 4)?.try_into().ok()?;
        Some(u64::from(u32::from_be_bytes(bytes)))
    };
    file.windows(4)
        .enumerate()
        .filter(|(_, name)| *name == b"ispe")
        .any(|(at, _)| {
            let size = number(at + 8).zip(number(at + 12));
            size.is_some_and(|(w, h)| w.saturating_mul(h) > max_pixels)
        })
}

/// Whether the file states Display P3 by its numbers only (`colr` of kind `nclx`: primaries 12
/// with the curve of sRGB), as AVIF often does. Nothing after this reads those numbers.
#[cfg(not(target_os = "macos"))]
fn states_p3(file: &[u8]) -> bool {
    file.windows(12)
        .any(|b| b.starts_with(b"colrnclx\0\x0c\0\x0d"))
}

/// Display P3 to sRGB, which is what a picture without a profile is taken for. Both have the
/// same curve; a colour sRGB does not have is cut to the nearest it has.
#[cfg(not(target_os = "macos"))]
fn p3_to_srgb(img: &mut Img) {
    let linear: Vec<f32> = (0..=255u8)
        .map(|v| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
        .collect();
    let curved = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    };
    for px in img.px.as_chunks_mut::<4>().0 {
        let [r, g, b] = [0, 1, 2].map(|i| linear[usize::from(px[i])]);
        px[0] = curved(1.224_940_1 * r - 0.224_940_4 * g);
        px[1] = curved(-0.042_056_9 * r + 1.042_057_1 * g);
        px[2] = curved(-0.019_637_6 * r - 0.078_636_1 * g + 1.098_273_5 * b);
    }
}

fn png(file: &[u8], max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    let broken = |_| Error::new("This picture is damaged");
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(broken)?;
    let (w, h) = (reader.info().width, reader.info().height);
    if u64::from(w) * u64::from(h) > max_pixels {
        return Err(too_large());
    }
    let icc = reader.info().icc_profile.as_deref().map(<[u8]>::to_vec);
    let mut data = vec![0; reader.output_buffer_size().ok_or_else(too_large)?];
    let frame = reader.next_frame(&mut data).map_err(broken)?;
    data.truncate(frame.buffer_size());
    let grey = frame.color_type == png::ColorType::GrayscaleAlpha;
    let px = if grey {
        data.as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect()
    } else {
        data
    };
    // A grey profile does not describe the RGB pixels made here.
    let icc = icc
        .filter(|p| p.get(16..20) == Some(b"RGB ".as_slice()))
        .unwrap_or_default();
    Ok((Img { w, h, px }, icc))
}

/// The first picture of a file, turned upright, with its RGB colour profile (empty for none).
/// Only ImageIO needs `_largest`: `whirl-media` takes the largest picture of an icon by itself.
pub fn decode(file: &[u8], _largest: bool, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    if file.starts_with(b"\x89PNG") {
        return png(file, max_pixels);
    }
    if file.starts_with(b"GIF8") {
        let frame = super::anim::read_gif(file, max_pixels)?.into_iter().next();
        let frame = frame.ok_or_else(|| Error::new("This picture is damaged"))?;
        return Ok((frame.img, Vec::new()));
    }
    if file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP".as_slice()) {
        let picture = super::read_webp(file, max_pixels);
        let picture = picture.ok_or_else(|| Error::new("This picture is damaged"))?;
        let frame = picture.frames.into_iter().next();
        let frame = frame.ok_or_else(|| Error::new("This picture is damaged"))?;
        return Ok((frame.img, picture.icc));
    }
    other(file, _largest, max_pixels)
}

#[cfg(not(target_os = "macos"))]
fn other(file: &[u8], _: bool, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    if is_heif(file) {
        return heif(file, max_pixels);
    }
    let demuxer = match file {
        [0xff, 0xd8, 0xff, ..] => "jpeg_pipe",
        [b'B', b'M', ..] => "bmp_pipe",
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => "tiff_pipe",
        [b'D', b'D', b'S', b' ', ..] => "dds_pipe",
        [0, 0, 1, 0, ..] => "ico",
        _ => return Err(Error::new("This picture is damaged or not in this format")),
    };
    let pixels = max_pixels.to_string();
    let whole = file.len().to_string();
    let mut before = vec!["-max_pixels", &pixels, "-noautorotate", "-f", demuxer];
    // Nothing splits these into packets, so the file has to be one.
    if matches!(demuxer, "tiff_pipe" | "dds_pipe") {
        before.extend(["-frame_size", &whole]);
    }
    let after = ["-frames:v", "1", "-c:v", "png"];
    let made = media(&before, &after, file, false, max_pixels.saturating_mul(8))?;
    let (mut img, _) = png(&made, max_pixels)?;
    let mut icc = Vec::new();
    if let Some(info) = meta::jpeg(file) {
        img = img.upright(i64::from(info.orientation));
        if info.icc.get(16..20) == Some(b"RGB ".as_slice()) {
            icc = info.icc;
        }
    }
    Ok((img, icc))
}

#[cfg(not(target_os = "macos"))]
const TURNED_TILES: &str =
    "This picture is made of turned tiles, which would come out wrong. It was not converted";

/// The boxes that follow one another in `data`: the name and the inside of each.
#[cfg(not(target_os = "macos"))]
fn boxes(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        // 0 is "to the end"; the long form of a size is not used by what is looked for here.
        let size = if size == 0 { data.len() } else { size };
        let one = data.get(..size)?;
        data = &data[size..];
        Some((one.get(4..8)?, one.get(8..)?))
    })
}

/// Whether a tile of a grid has a turn or a mirror of its own. FFmpeg applies it, and then that
/// of the whole picture again.
#[cfg(not(target_os = "macos"))]
fn turns_tiles(file: &[u8]) -> bool {
    turned_tile(file).is_some()
}

#[cfg(not(target_os = "macos"))]
fn turned_tile(file: &[u8]) -> Option<()> {
    fn inside<'a>(data: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
        boxes(data).find(|b| b.0 == name).map(|b| b.1)
    }
    // A number of `long` bytes, taken off the front.
    let take = |data: &mut &[u8], long: usize| {
        let all: &[u8] = data;
        let (head, rest) = all.split_at_checked(long)?;
        *data = rest;
        Some(head.iter().fold(0_u32, |n, &b| n << 8 | u32::from(b)))
    };
    // These two have a version and flags before what they hold.
    let meta = inside(file, b"meta")?.get(4..)?;
    let mut iref = inside(meta, b"iref")?;
    let long = if take(&mut iref, 4)? >> 24 == 0 { 2 } else { 4 };
    let mut tiles = Vec::new();
    for (name, mut body) in boxes(iref) {
        if name == b"dimg" {
            take(&mut body, long)?;
            for _ in 0..take(&mut body, 2)? {
                tiles.push(take(&mut body, long)?);
            }
        }
    }
    let iprp = inside(meta, b"iprp")?;
    // Counted from 1, as the items name them.
    let turns: Vec<u32> = boxes(inside(iprp, b"ipco")?)
        .zip(1..)
        .filter(|((name, body), _)| {
            *name == b"imir" || (*name == b"irot" && body.first().is_some_and(|a| a & 3 != 0))
        })
        .map(|(_, at)| at)
        .collect();
    let mut ipma = inside(iprp, b"ipma")?;
    let head = take(&mut ipma, 4)?;
    let item = if head >> 24 == 0 { 2 } else { 4 };
    let wide = if head & 1 == 0 { 1 } else { 2 };
    for _ in 0..take(&mut ipma, 4)? {
        let tile = tiles.contains(&take(&mut ipma, item)?);
        for _ in 0..take(&mut ipma, 1)? {
            // The top bit says whether the property has to be understood.
            let at = take(&mut ipma, wide)? & !(1 << (8 * wide - 1));
            if tile && turns.contains(&at) {
                return Some(());
            }
        }
    }
    None
}

#[cfg(not(target_os = "macos"))]
/// HEIC and AVIF. `whirl-media` puts the tiles of a grid together, turns and mirrors as the file
/// says, adds the transparency and keeps the colour profile.
fn heif(file: &[u8], max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    if states_more_than(file, max_pixels) {
        return Err(too_large());
    }
    if turns_tiles(file) {
        return Err(Error::new(TURNED_TILES));
    }
    let pixels = max_pixels.to_string();
    let before = ["-max_pixels", &pixels, "-f", "mov"];
    let after = ["-frames:v", "1", "-c:v", "png"];
    let made = media(&before, &after, file, true, max_pixels.saturating_mul(8))?;
    let (mut img, icc) = png(&made, max_pixels)?;
    if icc.is_empty() && states_p3(file) {
        p3_to_srgb(&mut img);
    }
    Ok((img, icc))
}

#[cfg(not(target_os = "macos"))]
/// How many pages a TIFF file lists, at most 2.
fn tiff_pages(file: &[u8]) -> usize {
    let little = file.starts_with(b"II");
    let number = |at: usize, len: usize| {
        let bytes = file.get(at..at.checked_add(len)?)?;
        let add = |n: usize, &b: &u8| n << 8 | usize::from(b);
        Some(if little {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    };
    let next = || {
        let first = number(4, 4)?;
        let entries = number(first, 2)?;
        number(first.checked_add(2 + 12 * entries)?, 4)
    };
    if next().is_some_and(|at| at != 0) {
        2
    } else {
        1
    }
}

#[cfg(not(target_os = "macos"))]
/// Every page of a file. Only the first of a TIFF can be read here, so more are refused.
pub fn pages(file: &[u8], max_pixels: u64) -> Result<Vec<(Img, Vec<u8>)>, Error> {
    if (file.starts_with(b"II") || file.starts_with(b"MM")) && tiff_pages(file) > 1 {
        return Err(Error::new(
            "A TIFF with several pages cannot be read on this system",
        ));
    }
    Ok(vec![decode(file, false, max_pixels)?])
}

fn write_png(img: &Img, icc: &[u8]) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::new(FAILED);
    let opaque = img.opaque();
    let mut info = png::Info::with_size(img.w, img.h);
    info.color_type = if opaque {
        png::ColorType::Rgb
    } else {
        png::ColorType::Rgba
    };
    info.bit_depth = png::BitDepth::Eight;
    if !icc.is_empty() {
        info.icc_profile = Some(Cow::Borrowed(icc));
    }
    let mut out = Vec::new();
    let mut writer = png::Encoder::with_info(&mut out, info)
        .map_err(failed)?
        .write_header()
        .map_err(failed)?;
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
    writer.finish().map_err(failed)?;
    Ok(out)
}

pub fn encode(img: &Img, options: &Options) -> Result<Vec<u8>, Error> {
    if options.format == Format::Png {
        return write_png(img, options.icc);
    }
    other_encode(img, options)
}

#[cfg(not(target_os = "macos"))]
fn other_encode(img: &Img, options: &Options) -> Result<Vec<u8>, Error> {
    // FFmpeg's scale runs the other way, from 2 at its best.
    let scale = ((100 - u32::from(options.quality.min(100))) / 7)
        .max(2)
        .to_string();
    let compression = match options.tiff {
        1 => "raw",
        6 => "deflate",
        _ => "lzw",
    };
    let after: &[&str] = match options.format {
        Format::Jpg => &[
            "-c:v",
            "mjpeg",
            "-pix_fmt",
            "yuvj420p",
            "-q:v",
            &scale,
            "-flags:v",
            "+bitexact",
        ],
        Format::Bmp => &["-c:v", "bmp"],
        _ => &["-c:v", "tiff", "-compression_algo", compression],
    };
    let png = write_png(img, &[])?;
    let most = u64::from(img.w) * u64::from(img.h) * 8 + (1 << 20);
    let mut out = media(&["-f", "png_pipe"], after, &png, false, most)?;
    // One APP2 segment holds a profile of up to 65519 bytes; a larger one is left out.
    if options.format == Format::Jpg
        && (1..=65_519).contains(&options.icc.len())
        && out.starts_with(&[0xff, 0xd8])
    {
        let length = (options.icc.len() + 16) as u16;
        let mut segment = vec![0xff, 0xe2];
        segment.extend(length.to_be_bytes());
        segment.extend(*b"ICC_PROFILE\0\x01\x01");
        segment.extend_from_slice(options.icc);
        out.splice(2..2, segment);
    }
    Ok(out)
}

#[cfg(all(test, not(target_os = "macos")))]
#[path = "system/heif_tests.rs"]
mod heif_tests;
