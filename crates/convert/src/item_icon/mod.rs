//! `whirl-convert item-icon`: the picture of one menu item, taken from the shell for an app and
//! from the site itself for a website. It runs here, away from `whirl.exe`, because every file it
//! reads may come from a stranger. No error names a path or an address.

#[cfg(windows)]
mod shell;
#[cfg(all(test, windows))]
mod tests;
pub(crate) mod web;
#[cfg(test)]
mod web_tests;
#[cfg(target_os = "macos")]
mod workspace;

use std::io::{BufRead, Read};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::Error;
use crate::picture::img::Img;
#[cfg(any(windows, target_os = "macos"))]
use crate::picture::read_webp_still;
use crate::picture::{svg, system};

/// The side of the picture that is written.
const SIDE: u32 = 96;
/// The most one whole request may take.
const LIMIT: Duration = Duration::from_secs(8);
/// The largest picture a user can pick.
const MAX_PICTURE: u64 = 8 << 20;
const MAX_PIXELS: u64 = 16 << 20;

enum Ask {
    App(String),
    Site(String),
    /// The bytes of the file follow the line.
    Picture,
}

/// `{"app": "..."}`, `{"site": "..."}` or `{"picture": null}`.
fn asked(line: &str) -> Option<Ask> {
    let value: Value = serde_json::from_str(line).ok()?;
    let (key, value) = value.as_object()?.iter().next()?;
    let text = || value.as_str().map(str::to_owned);
    match key.as_str() {
        "app" => text().map(Ask::App),
        "site" => text().map(Ask::Site),
        "picture" => Some(Ask::Picture),
        _ => None,
    }
}

/// One line of JSON, then the file when a picture was picked. Gives the PNG.
pub fn run(mut input: impl BufRead) -> Result<Vec<u8>, Error> {
    let mut line = String::new();
    input.by_ref().take(16 << 10).read_line(&mut line)?;
    let ask = asked(&line).ok_or_else(|| Error::new("Unknown request"))?;
    let mut picture = Vec::new();
    if matches!(ask, Ask::Picture) {
        input.take(MAX_PICTURE + 1).read_to_end(&mut picture)?;
    }
    // On a thread of its own, so that nothing can hold the answer back for longer.
    let work = thread::spawn(move || make(ask, &picture));
    let until = Instant::now() + LIMIT;
    while !work.is_finished() {
        if Instant::now() > until {
            return Err(Error::new("Getting the icon took too long"));
        }
        thread::sleep(Duration::from_millis(10));
    }
    work.join()
        .unwrap_or_else(|_| Err(Error::new("The icon could not be made")))
}

fn make(ask: Ask, picture: &[u8]) -> Result<Vec<u8>, Error> {
    let img = match ask {
        #[cfg(windows)]
        Ask::App(target) => shell::icon(&target)?,
        #[cfg(target_os = "macos")]
        Ask::App(target) => workspace::icon(&target)?,
        // An app is not asked for its icon from this program on this system.
        #[cfg(not(any(windows, target_os = "macos")))]
        Ask::App(target) => {
            drop(target);
            return Err(crate::contract::not_here());
        }
        Ask::Site(address) => web::icon(&address, web::is_outside)?,
        Ask::Picture => picked(picture)?,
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
        return Ok(system::decode(file, ico, MAX_PIXELS)?.0);
    }
    if is_webp(file) {
        let made = system::decode(file, false, MAX_PIXELS).map(|(img, _)| img);
        // Windows without the WEBP extension.
        #[cfg(any(windows, target_os = "macos"))]
        let made = made.or_else(|error| read_webp_still(file, MAX_PIXELS).ok_or(error));
        return made;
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
