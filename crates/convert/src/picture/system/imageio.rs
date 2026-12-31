//! What ImageIO reads and writes on macOS: HEIC, AVIF, camera RAW and the common formats.

use std::ptr::null;

use super::{Format, Options};
use crate::Error;
use crate::cf::{self, Cf, Ref};
use crate::picture::img::Img;

const FAILED: &str = "This picture could not be converted";
const DAMAGED: &str = "This picture is damaged or not in this format";

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Premultiplied RGBA, in this order in memory.
const DRAWN: u32 = 1 | (4 << 12);
/// Straight RGBA, and RGBX.
const STRAIGHT: u32 = 3 | (4 << 12);
const OPAQUE: u32 = 5 | (4 << 12);
const RGB_MODEL: i32 = 1;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGColorSpaceCreateWithICCData(data: Ref) -> Ref;
    fn CGColorSpaceCopyICCData(space: Ref) -> Ref;
    fn CGColorSpaceCopyName(space: Ref) -> Ref;
    fn CGColorSpaceGetModel(space: Ref) -> i32;
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
    fn CGImageGetColorSpace(image: Ref) -> Ref;
    fn CGBitmapContextCreate(
        data: *mut u8,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Ref,
        info: u32,
    ) -> Ref;
    fn CGContextDrawImage(context: Ref, rect: Rect, image: Ref);
    fn CGDataProviderCreateWithCFData(data: Ref) -> Ref;
    fn CGImageCreate(
        w: usize,
        h: usize,
        bits: usize,
        pixel_bits: usize,
        row: usize,
        space: Ref,
        info: u32,
        provider: Ref,
        decode: *const f64,
        interpolate: u8,
        intent: i32,
    ) -> Ref;
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceShouldCache: Ref;
    static kCGImageSourceTypeIdentifierHint: Ref;
    static kCGImagePropertyPixelWidth: Ref;
    static kCGImagePropertyPixelHeight: Ref;
    static kCGImagePropertyOrientation: Ref;
    static kCGImagePropertyDPIWidth: Ref;
    static kCGImagePropertyDPIHeight: Ref;
    static kCGImagePropertyTIFFDictionary: Ref;
    static kCGImagePropertyTIFFOrientation: Ref;
    static kCGImagePropertyTIFFCompression: Ref;
    static kCGImageDestinationLossyCompressionQuality: Ref;
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceGetCount(source: Ref) -> usize;
    fn CGImageSourceGetType(source: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
    fn CGImageSourceCreateImageAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
    fn CGImageDestinationCreateWithData(data: Ref, kind: Ref, count: usize, options: Ref) -> Ref;
    fn CGImageDestinationAddImage(destination: Ref, image: Ref, properties: Ref);
    fn CGImageDestinationFinalize(destination: Ref) -> bool;
    #[cfg(test)]
    fn CGImageSourceCopyTypeIdentifiers() -> Ref;
}

pub fn reads(ext: &str) -> bool {
    // ImageIO has no JPEG XR; a test holds it to that.
    !matches!(ext, "jxr" | "wdp")
}

pub fn writes(_: &str) -> bool {
    true
}

struct Source {
    source: Cf,
    count: usize,
}

fn open(file: &[u8], hint: Option<&str>) -> Result<Source, Error> {
    let damaged = || Error::new(DAMAGED);
    let data = cf::data(file).ok_or_else(damaged)?;
    let options = cf::dictionary().ok_or_else(damaged)?;
    if let Some(hint) = hint.and_then(cf::string) {
        // SAFETY: a constant of the framework.
        cf::set(&options, unsafe { kCGImageSourceTypeIdentifierHint }, &hint);
    }
    // SAFETY: the source keeps its own reference to the data.
    let source = Cf::owned(unsafe { CGImageSourceCreateWithData(data.get(), options.get()) })
        .ok_or_else(damaged)?;
    // SAFETY: a source, and a type name that it owns.
    let (kind, count) = unsafe {
        (
            cf::text(CGImageSourceGetType(source.get())),
            CGImageSourceGetCount(source.get()),
        )
    };
    // ImageIO also opens documents. They have their own limits elsewhere and are not pictures.
    if count == 0
        || matches!(
            kind.as_str(),
            "" | "com.adobe.pdf" | "com.adobe.encapsulated-postscript" | "public.svg-image"
        )
    {
        return Err(damaged());
    }
    Ok(Source { source, count })
}

impl Source {
    fn properties(&self, index: usize) -> Result<Cf, Error> {
        // SAFETY: a source and an index below its count; reads no pixels.
        Cf::owned(unsafe { CGImageSourceCopyPropertiesAtIndex(self.source.get(), index, null()) })
            .ok_or_else(|| Error::new(DAMAGED))
    }

    /// Width, height and orientation as the file states them.
    fn stated(&self, index: usize) -> Result<(u64, u64, i64), Error> {
        let of = self.properties(index)?;
        // SAFETY: constants of the framework.
        let (w, h, turn) = unsafe {
            (
                cf::number(&of, kCGImagePropertyPixelWidth),
                cf::number(&of, kCGImagePropertyPixelHeight),
                cf::number(&of, kCGImagePropertyOrientation),
            )
        };
        match (
            w.and_then(|w| w.try_into().ok()),
            h.and_then(|h| h.try_into().ok()),
        ) {
            (Some(w), Some(h)) => Ok((w, h, turn.unwrap_or(1))),
            _ => Err(Error::new(DAMAGED)),
        }
    }

    /// One picture, turned upright, with its RGB colour profile.
    fn read(&self, index: usize, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
        let (w, h, turn) = self.stated(index)?;
        // Before anything is decoded.
        if w.saturating_mul(h) > max_pixels {
            return Err(super::too_large());
        }
        let options = cf::dictionary().ok_or_else(|| Error::new(FAILED))?;
        let no = cf::integer(0).ok_or_else(|| Error::new(FAILED))?;
        // SAFETY: a constant of the framework.
        cf::set(&options, unsafe { kCGImageSourceShouldCache }, &no);
        // SAFETY: a source and an index below its count.
        let image = Cf::owned(unsafe {
            CGImageSourceCreateImageAtIndex(self.source.get(), index, options.get())
        })
        .ok_or_else(|| Error::new(DAMAGED))?;
        let (img, icc) = pixels(image.get(), max_pixels, true)?;
        Ok((img.upright(turn), icc))
    }

    fn largest(&self) -> Result<usize, Error> {
        let mut best = (0, 0);
        for index in 0..self.count.min(256) {
            let w = self.stated(index)?.0;
            if w > best.0 {
                best = (w, index);
            }
        }
        Ok(best.1)
    }
}

fn srgb() -> Result<Cf, Error> {
    // SAFETY: a named colour space of the system.
    Cf::owned(unsafe { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) })
        .ok_or_else(|| Error::new(FAILED))
}

/// The straight RGBA pixels of a `CGImage`. With `keep`, an RGB picture stays in its own colour
/// space and its profile comes with it; anything else is converted to sRGB.
pub(crate) fn pixels(image: Ref, max_pixels: u64, keep: bool) -> Result<(Img, Vec<u8>), Error> {
    // SAFETY: the caller's image, which lives through this function.
    let (w, h, space) = unsafe {
        (
            CGImageGetWidth(image),
            CGImageGetHeight(image),
            CGImageGetColorSpace(image),
        )
    };
    if w == 0 || h == 0 || (w as u64).saturating_mul(h as u64) > max_pixels {
        return Err(super::too_large());
    }
    let mut img = Img::new(w as u32, h as u32, [0; 4]);
    let srgb = srgb()?;
    // SAFETY: a colour space that belongs to the image.
    let rgb = keep && !space.is_null() && unsafe { CGColorSpaceGetModel(space) } == RGB_MODEL;
    let mut draw_into = |space: Ref| {
        // SAFETY: the buffer holds `h` rows of `w * 4` bytes and outlives the context.
        Cf::owned(unsafe {
            CGBitmapContextCreate(img.px.as_mut_ptr(), w, h, 8, w * 4, space, DRAWN)
        })
    };
    // Some spaces cannot be drawn into with eight bits: those are converted.
    let (context, own) = match rgb.then(|| draw_into(space)).flatten() {
        Some(own) => (own, true),
        None => (
            draw_into(srgb.get()).ok_or_else(|| Error::new(FAILED))?,
            false,
        ),
    };
    let all = Rect {
        x: 0.0,
        y: 0.0,
        w: w as f64,
        h: h as f64,
    };
    // SAFETY: a context and an image that are both alive.
    unsafe { CGContextDrawImage(context.get(), all, image) };
    drop(context);
    for p in img.px.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut icc = Vec::new();
    // SAFETY: the image's colour space; the name and the profile are copies owned here.
    if own
        && cf::text(
            Cf::owned(unsafe { CGColorSpaceCopyName(space) })
                .as_ref()
                .map_or(null(), Cf::get),
        ) != "kCGColorSpaceSRGB"
        && let Some(profile) = Cf::owned(unsafe { CGColorSpaceCopyICCData(space) })
    {
        icc = cf::bytes(&profile);
        if icc.len() > 4 << 20 || icc.get(16..20) != Some(b"RGB ".as_slice()) {
            icc.clear();
        }
    }
    Ok((img, icc))
}

pub fn decode(file: &[u8], largest: bool, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    let source = open(file, None)?;
    let index = if largest { source.largest()? } else { 0 };
    source.read(index, max_pixels)
}

/// A camera's file. Most are TIFF inside, so ImageIO is told what the name says; else it can take
/// the small preview for the picture.
pub fn raw(file: &[u8], ext: &str, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    let hint = match ext {
        "cr2" => "com.canon.cr2-raw-image",
        "cr3" => "com.canon.cr3-raw-image",
        "nef" => "com.nikon.raw-image",
        "arw" => "com.sony.arw-raw-image",
        "orf" => "com.olympus.raw-image",
        "rw2" => "com.panasonic.rw2-raw-image",
        "raf" => "com.fuji.raw-image",
        "pef" => "com.pentax.raw-image",
        "srw" => "com.samsung.raw-image",
        _ => "com.adobe.raw-image",
    };
    open(file, Some(hint))?.read(0, max_pixels)
}

/// Every page of a file that has several, such as a scanned TIFF.
pub fn pages(file: &[u8], max_pixels: u64) -> Result<Vec<(Img, Vec<u8>)>, Error> {
    let source = open(file, None)?;
    let mut total = 0;
    let mut all = Vec::new();
    for index in 0..source.count {
        let page = source.read(index, max_pixels)?;
        total += u64::from(page.0.w) * u64::from(page.0.h);
        if index >= 1000 || total > 2 * max_pixels {
            return Err(Error::new("The file has too many pages"));
        }
        all.push(page);
    }
    Ok(all)
}

/// A `CGImage` of these pixels, in the profile's colour space if there is a usable one.
fn image(img: &Img, icc: &[u8]) -> Result<Cf, Error> {
    let failed = || Error::new(FAILED);
    let profile = cf::data(icc)
        .filter(|_| !icc.is_empty())
        // SAFETY: a CFData; a profile that is no good gives null.
        .and_then(|data| Cf::owned(unsafe { CGColorSpaceCreateWithICCData(data.get()) }))
        // SAFETY: a colour space just made.
        .filter(|space| unsafe { CGColorSpaceGetModel(space.get()) } == RGB_MODEL);
    let space = match profile {
        Some(space) => space,
        None => srgb()?,
    };
    let data = cf::data(&img.px).ok_or_else(failed)?;
    // SAFETY: the provider keeps its own reference to the data.
    let provider =
        Cf::owned(unsafe { CGDataProviderCreateWithCFData(data.get()) }).ok_or_else(failed)?;
    let (w, h) = (img.w as usize, img.h as usize);
    let alpha = if img.opaque() { OPAQUE } else { STRAIGHT };
    // SAFETY: the provider holds `h` rows of `w * 4` bytes, as described.
    Cf::owned(unsafe {
        CGImageCreate(
            w,
            h,
            8,
            32,
            w * 4,
            space.get(),
            alpha,
            provider.get(),
            null(),
            0,
            0,
        )
    })
    .ok_or_else(failed)
}

/// What is written beside the pixels: the original's metadata if it is kept, and the options.
fn properties(options: &Options) -> Option<Cf> {
    let original = options
        .metadata
        .and_then(|file| open(file, None).ok())
        .and_then(|source| source.properties(0).ok());
    let all = cf::dictionary_copy(original.as_ref().map_or(null(), Cf::get))?;
    // SAFETY: constants of the framework.
    unsafe {
        let tiff = cf::dictionary_copy(cf::value(&all, kCGImagePropertyTIFFDictionary))?;
        // The pixels are upright already.
        cf::remove(&tiff, kCGImagePropertyTIFFOrientation);
        cf::set(&all, kCGImagePropertyOrientation, &cf::integer(1)?);
        match options.format {
            Format::Jpg => cf::set(
                &all,
                kCGImageDestinationLossyCompressionQuality,
                &cf::float(f64::from(options.quality) / 100.0)?,
            ),
            Format::Tiff => {
                // TIFF's own numbers: 1 none, 5 LZW, 8 ZIP.
                let compression = match options.tiff {
                    1 => 1,
                    6 => 8,
                    _ => 5,
                };
                cf::set(
                    &tiff,
                    kCGImagePropertyTIFFCompression,
                    &cf::integer(compression)?,
                );
            }
            _ => {}
        }
        if options.dpi > 0.0 {
            let dpi = cf::float(options.dpi)?;
            cf::set(&all, kCGImagePropertyDPIWidth, &dpi);
            cf::set(&all, kCGImagePropertyDPIHeight, &dpi);
        }
        cf::set(&all, kCGImagePropertyTIFFDictionary, &tiff);
    }
    Some(all)
}

fn kind_of(format: Format) -> &'static str {
    match format {
        Format::Png => "public.png",
        Format::Jpg => "public.jpeg",
        Format::Bmp => "com.microsoft.bmp",
        Format::Tiff => "public.tiff",
        #[cfg(test)]
        Format::Heic => "public.heic",
    }
}

fn write(images: &[Cf], properties: Option<&Cf>, kind: &str) -> Result<Vec<u8>, Error> {
    let failed = || Error::new(FAILED);
    let out = cf::growing_data().ok_or_else(failed)?;
    let kind = cf::string(kind).ok_or_else(failed)?;
    // SAFETY: the destination writes into `out`, which outlives it.
    let destination = Cf::owned(unsafe {
        CGImageDestinationCreateWithData(out.get(), kind.get(), images.len(), null())
    })
    .ok_or_else(failed)?;
    for image in images {
        // SAFETY: a destination with room for this many images.
        unsafe {
            CGImageDestinationAddImage(
                destination.get(),
                image.get(),
                properties.map_or(null(), Cf::get),
            );
        }
    }
    // SAFETY: a destination with all its images.
    if unsafe { CGImageDestinationFinalize(destination.get()) } {
        Ok(cf::bytes(&out))
    } else {
        Err(failed())
    }
}

pub fn encode(img: &Img, options: &Options) -> Result<Vec<u8>, Error> {
    write(
        &[image(img, options.icc)?],
        properties(options).as_ref(),
        kind_of(options.format),
    )
}

#[cfg(test)]
mod tests;
