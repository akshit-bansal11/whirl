//! Pictures through `whirl-media.exe`: what Windows cannot read or write. Files go through the
//! output folder and are removed again.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Picture;
use crate::{Ctx, Error, Kind};

/// A file as an argument that is always a plain local file.
fn file(path: &Path) -> Result<OsString, Error> {
    let mut arg = OsString::from("file:");
    arg.push(std::path::absolute(path)?);
    Ok(arg)
}

const PNG: &[&str] = &["-f", "png_pipe"];
const APNG: &[&str] = &["-f", "apng"];

/// The demuxer for a file the person gave: chosen by its extension and checked against its first
/// bytes, so FFmpeg never guesses what a file is.
fn demuxer(ext: &str, head: &[u8]) -> Result<&'static [&'static str], Error> {
    let starts = |signatures: &[&[u8]]| signatures.iter().any(|s| head.starts_with(s));
    let (ok, format): (bool, &'static [&'static str]) = match ext {
        "psd" => (starts(&[b"8BPS"]), &["-f", "psd_pipe"]),
        "jp2" | "j2k" => (
            starts(&[b"\0\0\0\x0cjP  ", b"\xff\x4f\xff\x51"]),
            &["-f", "j2k_pipe"],
        ),
        "exr" => (starts(&[b"\x76\x2f\x31\x01"]), &["-f", "exr_pipe"]),
        "dpx" => (starts(&[b"SDPX", b"XPDS"]), &["-f", "dpx_pipe"]),
        "pcx" => (
            matches!(head, [0x0a, 0..=5, 1, ..]),
            &["-f", "pcx_pipe"],
        ),
        "dds" => (starts(&[b"DDS "]), &["-f", "dds_pipe"]),
        "hdr" => (starts(&[b"#?"]), &["-f", "hdr_pipe"]),
        "qoi" => (starts(&[b"qoif"]), &["-f", "qoi_pipe"]),
        "ppm" | "pgm" | "pbm" | "pnm" => match head {
            [b'P', b'1' | b'4', ..] => (true, &["-f", "pbm_pipe"]),
            [b'P', b'2' | b'5', ..] => (true, &["-f", "pgm_pipe"]),
            [b'P', b'3' | b'6', ..] => (true, &["-f", "ppm_pipe"]),
            _ => (false, &[]),
        },
        // No signature: the header has to make sense, and `%` in the name must stay a letter.
        "tga" => (
            matches!(head, [_, 0 | 1, 1..=3 | 9..=11, ..])
                && matches!(head.get(16), Some(8 | 15 | 16 | 24 | 32)),
            &["-f", "image2", "-pattern_type", "none"],
        ),
        _ => (false, &[]),
    };
    ok.then_some(format)
        .ok_or_else(|| Error::new("This picture is damaged or not in this format"))
}

/// Runs one conversion of `source` to a file with this extension and returns that file.
fn run(
    ctx: &Ctx,
    source: &Path,
    format: &[&str],
    extra: &[&str],
    ext: &str,
) -> Result<Vec<u8>, Error> {
    let out = ctx.output(Path::new("temporary"), ext);
    let mut args: Vec<OsString> = vec![
        "-max_pixels".into(),
        ctx.limits.pixels.to_string().into(),
    ];
    args.extend(format.iter().map(OsString::from));
    args.extend(["-i".into(), file(source)?]);
    args.extend(extra.iter().map(OsString::from));
    args.push(file(&out)?);
    let result = ctx.media(&args, &mut |_| {}).and_then(|_| ctx.read(&out));
    let _ = std::fs::remove_file(&out);
    result
}

/// What FFmpeg reads, as a PNG file.
pub fn to_png(source: &Path, ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let format = demuxer(Kind::of(source).ext(), &ctx.read(source)?)?;
    let extra = ["-frames:v", "1", "-update", "1"];
    run(ctx, source, format, &extra, "png")
}

fn temporary(ctx: &Ctx, png: &[u8]) -> Result<PathBuf, Error> {
    let path = ctx.output(Path::new("sample"), "png");
    std::fs::write(&path, png)?;
    Ok(path)
}

/// A PNG file as JP2, TGA or QOI.
pub fn from_png(ctx: &Ctx, png: &[u8], ext: &str) -> Result<Vec<u8>, Error> {
    let codec = match ext {
        "jp2" => "jpeg2000",
        "tga" => "targa",
        _ => "qoi",
    };
    let source = temporary(ctx, png)?;
    let extra = ["-frames:v", "1", "-c:v", codec, "-update", "1"];
    let result = run(ctx, &source, PNG, &extra, ext);
    let _ = std::fs::remove_file(&source);
    result
}

/// WEBP through libwebp: lossy at a quality, or lossless; animated when there are frames.
pub fn webp(
    ctx: &Ctx,
    picture: &Picture,
    lossless: bool,
    quality: i64,
) -> Result<Vec<u8>, Error> {
    let first = &picture.frames[0].img;
    let animated = picture.frames.len() > 1;
    let png = if animated {
        super::anim::write_apng(&picture.frames)?
    } else {
        super::png_of(first, &[])?
    };
    let source = temporary(ctx, &png)?;
    let quality = quality.to_string();
    let codec = if animated { "libwebp_anim" } else { "libwebp" };
    let mut extra = vec!["-c:v", codec, "-quality", &quality];
    extra.extend(["-lossless", if lossless { "1" } else { "0" }]);
    if animated {
        extra.extend(["-loop", "0"]);
    } else {
        extra.extend(["-frames:v", "1"]);
    }
    let format = if animated { APNG } else { PNG };
    let result = run(ctx, &source, format, &extra, "webp");
    let _ = std::fs::remove_file(&source);
    let bytes = result?;
    if picture.icc.is_empty() || animated {
        return Ok(bytes);
    }
    with_profile(&bytes, &picture.icc, first.w, first.h, !first.opaque())
        .ok_or_else(|| Error::new("The picture could not be written as WEBP"))
}

/// Puts a colour profile into a WEBP file, which needs the extended header `VP8X`.
fn with_profile(file: &[u8], icc: &[u8], w: u32, h: u32, alpha: bool) -> Option<Vec<u8>> {
    let mut rest = file.get(12..)?;
    let mut header = [0u8; 10];
    let mut body = Vec::new();
    while rest.len() >= 8 {
        let len = u32::from_le_bytes(rest[4..8].try_into().ok()?) as usize;
        let end = (8 + len + (len & 1)).min(rest.len());
        if &rest[..4] == b"VP8X" {
            header.copy_from_slice(rest.get(8..18)?);
        } else if &rest[..4] != b"ICCP" {
            body.extend_from_slice(&rest[..end]);
        }
        rest = &rest[end..];
    }
    header[0] |= 0x20 | if alpha { 0x10 } else { 0 };
    header[4..7].copy_from_slice(&(w - 1).to_le_bytes()[..3]);
    header[7..10].copy_from_slice(&(h - 1).to_le_bytes()[..3]);
    let mut out = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    out.extend(header);
    out.extend(*b"ICCP");
    out.extend((icc.len() as u32).to_le_bytes());
    out.extend_from_slice(icc);
    if icc.len() % 2 == 1 {
        out.push(0);
    }
    out.extend(body);
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_goes_in() {
        let mut plain = b"RIFF\0\0\0\0WEBPVP8 \x03\0\0\0abc\0".to_vec();
        plain[4] = (plain.len() - 8) as u8;
        let out = with_profile(&plain, b"profile", 3, 2, false).unwrap();
        assert_eq!(&out[12..16], b"VP8X");
        assert_eq!(out[20], 0x20);
        assert_eq!((out[24], out[27]), (2, 1));
        assert!(out.windows(7).any(|w| w == b"profile"));
        assert!(out.ends_with(b"VP8 \x03\0\0\0abc\0"));
        let size = u32::from_le_bytes(out[4..8].try_into().unwrap());
        assert_eq!(size as usize, out.len() - 8);
    }
}
