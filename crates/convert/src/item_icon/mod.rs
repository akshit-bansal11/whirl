//! `whirl-convert item-icon`: the picture of one menu item, taken from the shell for an app and
//! from the site itself for a website. It runs here, away from `whirl.exe`, because every file it
//! reads may come from a stranger. No error names a path or an address.

mod shell;
#[cfg(test)]
mod tests;
mod web;

use std::io::{BufRead, Read};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::Deserialize;

use crate::Error;
use crate::picture::img::Img;
use crate::picture::{read_webp_still, svg, wic};

/// The side of the picture that is written.
const SIDE: u32 = 96;
/// The most one whole request may take.
const LIMIT: Duration = Duration::from_secs(8);
/// The largest picture a user can pick.
const MAX_PICTURE: u64 = 8 << 20;
const MAX_PIXELS: u64 = 16 << 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Ask {
    App(String),
    Site(String),
    /// The bytes of the file follow the line.
    Picture(()),
}

/// One line of JSON, then the file when a picture was picked. Gives the PNG.
pub fn run(mut input: impl BufRead) -> Result<Vec<u8>, Error> {
    let bad = || Error::new("Unknown request");
    let mut line = String::new();
    input.by_ref().take(16 << 10).read_line(&mut line)?;
    let ask: Ask = serde_json::from_str(&line).map_err(|_| bad())?;
    let mut picture = Vec::new();
    if matches!(ask, Ask::Picture(())) {
        input.take(MAX_PICTURE + 1).read_to_end(&mut picture)?;
    }
    // On a thread of its own, so that nothing can hold the answer back for longer.
    let (send, got) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(make(ask, &picture));
    });
    got.recv_timeout(LIMIT)
        .unwrap_or_else(|_| Err(Error::new("Getting the icon took too long")))
}

fn make(ask: Ask, picture: &[u8]) -> Result<Vec<u8>, Error> {
    let img = match ask {
        Ask::App(target) => shell::icon(&target)?,
        Ask::Site(address) => web::icon(&address, web::is_public)?,
        Ask::Picture(()) => picked(picture)?,
    };
    png_of(&fit(&img))
}

fn picked(file: &[u8]) -> Result<Img, Error> {
    if file.len() as u64 > MAX_PICTURE {
        return Err(Error::new("The picture is too large"));
    }
    let allowed = file.starts_with(b"\x89PNG")
        || file.starts_with(&[0xff, 0xd8, 0xff])
        || file.starts_with(&[0, 0, 1, 0])
        || is_webp(file);
    if !allowed {
        return Err(Error::new("Pick a PNG, JPG, ICO or WEBP picture"));
    }
    decode(file)
}

fn is_webp(file: &[u8]) -> bool {
    file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP".as_slice())
}

/// An icon as a website or a user gives it, told by its bytes and never by its name or type.
fn decode(file: &[u8]) -> Result<Img, Error> {
    let ico = file.starts_with(&[0, 0, 1, 0]);
    let raster = ico
        || file.starts_with(b"\x89PNG")
        || file.starts_with(&[0xff, 0xd8, 0xff])
        || file.starts_with(b"GIF8")
        || file.starts_with(b"BM");
    if raster {
        return Ok(wic::decode(file, ico, MAX_PIXELS)?.0);
    }
    if is_webp(file) {
        // Windows without the WEBP extension.
        return wic::decode(file, false, MAX_PIXELS)
            .map(|(img, _)| img)
            .or_else(|error| read_webp_still(file, MAX_PIXELS).ok_or(error));
    }
    let start = file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file);
    let markup = start.trim_ascii_start().starts_with(b"<");
    if markup || file.starts_with(&[0x1f, 0x8b]) {
        return Ok(svg::draw(file, SIDE, MAX_PIXELS, 4 << 20)?.0);
    }
    Err(Error::new("This is not a picture"))
}

/// The picture whole, in the middle of a clear square.
fn fit(img: &Img) -> Img {
    let long = img.w.max(img.h).max(1);
    let scaled = |side: u32| ((u64::from(side) * u64::from(SIDE) / u64::from(long)) as u32).max(1);
    let small = img.resize(scaled(img.w), scaled(img.h));
    let mut out = Img::new(SIDE, SIDE, [0; 4]);
    let (left, top) = ((SIDE - small.w) / 2, (SIDE - small.h) / 2);
    for y in 0..small.h {
        for x in 0..small.w {
            out.put(left + x, top + y, small.get(x, y));
        }
    }
    out
}

fn png_of(img: &Img) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::new("The icon could not be written");
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, img.w, img.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&img.px).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}
