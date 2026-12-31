//! Pictures as PDF images: JPG as it is, the others decoded by the system and packed with Flate.

#[cfg(windows)]
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
#[cfg(windows)]
use windows_core::Interface;

use super::object::Pdf;

/// A JPG without its comments and camera data, and its components. Pixels are not touched.
pub fn clean_jpeg(bytes: &[u8]) -> Option<(Vec<u8>, u8)> {
    let mut out = bytes.get(..2)?.to_vec();
    let mut at = 2;
    loop {
        let head = bytes.get(at..at + 4)?;
        let (marker, length) = (head[1], usize::from(u16::from_be_bytes([head[2], head[3]])));
        if head[0] != 0xff || length < 2 {
            return None;
        }
        // From the first scan on there is only picture data.
        if marker == 0xda {
            out.extend(&bytes[at..]);
            break;
        }
        let segment = bytes.get(at..at + 2 + length)?;
        // APP1 holds Exif and XMP, APP13 the editor's notes, FE a comment.
        if !matches!(marker, 0xe1 | 0xed | 0xfe) {
            out.extend(segment);
        }
        at += 2 + length;
    }
    let mut at = 2;
    loop {
        let head = out.get(at..at + 4)?;
        let marker = head[1];
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            // Only what every PDF reader decodes: 8 bits, baseline or progressive.
            let ok = marker <= 0xc2 && *out.get(at + 4)? == 8;
            let components = *out.get(at + 9)?;
            return ok.then_some((out, components));
        }
        at += 2 + usize::from(u16::from_be_bytes([head[2], head[3]]));
    }
}

/// Width, height and pixels as blue, green, red, alpha.
#[cfg(target_os = "macos")]
pub(super) fn decode(
    bytes: &[u8],
    max_pixels: u64,
) -> Result<Option<(u32, u32, Vec<u8>)>, crate::Error> {
    let (img, _) = crate::picture::system::decode(bytes, false, max_pixels)?;
    let mut pixels = img.px;
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Ok(Some((img.w, img.h, pixels)))
}

/// Width, height and pixels as blue, green, red, alpha.
#[cfg(windows)]
pub(super) fn decode(
    bytes: &[u8],
    max_pixels: u64,
) -> windows_core::Result<Option<(u32, u32, Vec<u8>)>> {
    // SAFETY: the stream borrows `bytes`, which outlives every use of it here.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > max_pixels {
            return Ok(None);
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame.cast::<IWICBitmapSource>()?,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; w as usize * h as usize * 4];
        converter.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok(Some((w, h, pixels)))
    }
}

/// Writes the image and returns its object, width and height in pixels. None if it cannot be
/// read or is too large.
pub fn image(
    pdf: &mut Pdf,
    bytes: &[u8],
    max_pixels: u64,
) -> Result<Option<(usize, u32, u32)>, String> {
    if bytes.starts_with(&[0xff, 0xd8])
        && let Some((jpeg, components @ (1 | 3))) = clean_jpeg(bytes)
    {
        let size = super::super::doc::Picture {
            bytes: jpeg,
            alt: String::new(),
        };
        let (w, h) = size.size();
        if u64::from(w) * u64::from(h) > max_pixels {
            return Ok(None);
        }
        let space = if components == 1 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
        let id = pdf.id();
        let entries = format!("{} /Filter /DCTDecode", dictionary(w, h, space));
        pdf.raw_stream(id, &entries, &size.bytes)?;
        return Ok(Some((id, w, h)));
    }
    let Ok(Some((w, h, pixels))) = decode(bytes, max_pixels) else {
        return Ok(None);
    };
    let pixels = pixels.as_chunks::<4>().0;
    let rgb: Vec<u8> = pixels.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    let alpha: Vec<u8> = pixels.iter().map(|p| p[3]).collect();
    Ok(Some((flate(pdf, w, h, &rgb, &alpha)?, w, h)))
}

/// Writes straight RGBA pixels as an image and returns its object.
pub fn rgba(pdf: &mut Pdf, w: u32, h: u32, pixels: &[u8]) -> Result<usize, String> {
    let pixels = pixels.as_chunks::<4>().0;
    let rgb: Vec<u8> = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let alpha: Vec<u8> = pixels.iter().map(|p| p[3]).collect();
    flate(pdf, w, h, &rgb, &alpha)
}

fn flate(pdf: &mut Pdf, w: u32, h: u32, rgb: &[u8], alpha: &[u8]) -> Result<usize, String> {
    let mut entries = dictionary(w, h, "DeviceRGB");
    if alpha.iter().any(|&a| a != 255) {
        let mask = pdf.id();
        pdf.stream(mask, &dictionary(w, h, "DeviceGray"), alpha)?;
        entries.push_str(&format!(" /SMask {mask} 0 R"));
    }
    let id = pdf.id();
    pdf.stream(id, &entries, rgb)?;
    Ok(id)
}

fn dictionary(w: u32, h: u32, space: &str) -> String {
    format!(
        "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /{space} /BitsPerComponent 8"
    )
}
