//! What Windows Imaging Component reads and writes. HEIC, AVIF, WEBP and camera RAW open here
//! when this Windows has the codec.

use std::path::Path;

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IStream,
    STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{GUID, HSTRING, Interface, PWSTR, w};

use super::img::Img;
use crate::Error;

fn failed(_: windows::core::Error) -> Error {
    Error::new("Windows could not convert this picture")
}

fn factory() -> Result<IWICImagingFactory, Error> {
    // SAFETY: plain COM calls; a thread that is already set up stays as it is.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER).map_err(failed)
    }
}

fn decoder(factory: &IWICImagingFactory, file: &[u8]) -> Result<IWICBitmapDecoder, Error> {
    // SAFETY: the stream borrows `file`, and both are dropped before the callers return.
    unsafe {
        let stream = factory.CreateStream().map_err(failed)?;
        stream.InitializeFromMemory(file).map_err(failed)?;
        factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|_| {
                Error::new(
                    "This picture cannot be opened. It is damaged, or Windows needs an image \
                     extension for this format",
                )
            })
    }
}

fn size(source: &IWICBitmapSource) -> Result<(u32, u32), Error> {
    let (mut w, mut h) = (0, 0);
    // SAFETY: two plain out values.
    unsafe { source.GetSize(&mut w, &mut h) }.map_err(failed)?;
    Ok((w, h))
}

fn profile(factory: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Option<Vec<u8>> {
    // SAFETY: the slices live through each call and their lengths are passed with them.
    unsafe {
        let mut count = 0;
        frame.GetColorContexts(&mut [], &mut count).ok()?;
        let mut contexts: Vec<Option<IWICColorContext>> = (0..count.min(4))
            .map(|_| factory.CreateColorContext().ok())
            .collect();
        frame.GetColorContexts(&mut contexts, &mut count).ok()?;
        contexts.into_iter().flatten().find_map(|c| {
            if c.GetType().ok()? != WICColorContextProfile {
                return None;
            }
            let mut len = 0;
            c.GetProfileBytes(&mut [], &mut len).ok()?;
            let mut bytes = vec![0; len.min(4 << 20) as usize];
            c.GetProfileBytes(&mut bytes, &mut len).ok()?;
            Some(bytes)
        })
    }
}

fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    // SAFETY: the value is owned here and cleared when dropped.
    unsafe {
        let mut value = PROPVARIANT::default();
        frame
            .GetMetadataQueryReader()
            .and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut value))
            .ok()
            .and_then(|()| u16::try_from(&value).ok())
            .unwrap_or(1)
    }
}

/// The first picture of a file, or the largest one for icons, turned upright, with its RGB
/// colour profile (empty for none).
pub fn decode(file: &[u8], largest: bool, max_pixels: u64) -> Result<(Img, Vec<u8>), Error> {
    let factory = factory()?;
    let decoder = decoder(&factory, file)?;
    // SAFETY: COM calls on objects that live through this function.
    let frame = unsafe {
        let count = decoder.GetFrameCount().map_err(failed)?;
        let mut frame = decoder.GetFrame(0).map_err(failed)?;
        if largest {
            for i in 1..count.min(256) {
                let next = decoder.GetFrame(i).map_err(failed)?;
                if size(&next)?.0 > size(&frame)?.0 {
                    frame = next;
                }
            }
        }
        frame
    };
    read_frame(&factory, &frame, max_pixels)
}

/// The size of the first picture, turned upright, and how many the file holds. For an icon the
/// largest. Reads no pixels, and no more of the file than Windows needs for that.
pub fn dimensions(path: &Path) -> Result<(u32, u32, u32), Error> {
    let factory = factory()?;
    // SAFETY: COM calls on objects that live through this function.
    let (count, frame) = unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(failed)?;
        let count = decoder.GetFrameCount().map_err(failed)?;
        let mut frame = decoder.GetFrame(0).map_err(failed)?;
        for i in 1..count.min(256) {
            let next = decoder.GetFrame(i).map_err(failed)?;
            if size(&next)?.0 > size(&frame)?.0 {
                frame = next;
            }
        }
        (count, frame)
    };
    let (w, h) = size(&frame)?;
    let turned = (5..=8).contains(&orientation(&frame));
    Ok(if turned { (h, w, count) } else { (w, h, count) })
}

/// Every page of a file that has several, such as a scanned TIFF.
pub fn pages(file: &[u8], max_pixels: u64) -> Result<Vec<(Img, Vec<u8>)>, Error> {
    let factory = factory()?;
    let decoder = decoder(&factory, file)?;
    // SAFETY: COM calls on an object that lives through this function.
    let count = unsafe { decoder.GetFrameCount() }.map_err(failed)?;
    let mut total = 0;
    let mut all = Vec::new();
    for i in 0..count {
        // SAFETY: as above, and `i` is below the count.
        let frame = unsafe { decoder.GetFrame(i) }.map_err(failed)?;
        let page = read_frame(&factory, &frame, max_pixels)?;
        total += u64::from(page.0.w) * u64::from(page.0.h);
        if i >= 1000 || total > 2 * max_pixels {
            return Err(Error::new("The file has too many pages"));
        }
        all.push(page);
    }
    Ok(all)
}

fn read_frame(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    max_pixels: u64,
) -> Result<(Img, Vec<u8>), Error> {
    // SAFETY: COM calls with buffers that are as large as the sizes passed.
    unsafe {
        let (w, h) = size(frame)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > max_pixels {
            return Err(Error::new("The picture is too large"));
        }
        let converter = factory.CreateFormatConverter().map_err(failed)?;
        converter
            .Initialize(
                frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(failed)?;
        let mut img = Img::new(w, h, [0; 4]);
        converter
            .CopyPixels(std::ptr::null(), w * 4, &mut img.px)
            .map_err(failed)?;
        img = match orientation(frame) {
            2 => img.flip_horizontal(),
            3 => img.rotate(2),
            4 => img.flip_vertical(),
            5 => img.rotate(1).flip_horizontal(),
            6 => img.rotate(1),
            7 => img.rotate(3).flip_horizontal(),
            8 => img.rotate(3),
            _ => img,
        };
        // A CMYK or grey profile does not describe the RGB pixels made here.
        let icc = profile(factory, frame)
            .filter(|p| p.get(16..20) == Some(b"RGB ".as_slice()))
            .unwrap_or_default();
        Ok((img, icc))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Png,
    Jpg,
    Bmp,
    Tiff,
    /// Only to make samples.
    #[cfg(test)]
    Jxr,
    #[cfg(test)]
    Dds,
}

#[derive(Clone, Copy)]
pub struct Options<'a> {
    pub format: Format,
    /// JPG quality, 1 to 100.
    pub quality: u8,
    /// TIFF compression as WIC numbers it: 1 none, 3 CCITT, 4 LZW, 6 ZIP.
    pub tiff: u8,
    /// DPI written to the file, 0 to leave it.
    pub dpi: f64,
    pub icc: &'a [u8],
    /// The original file, to take its metadata from.
    pub metadata: Option<&'a [u8]>,
}

fn property(
    bag: &windows::Win32::System::Com::StructuredStorage::IPropertyBag2,
    name: &str,
    value: VARIANT,
) {
    let mut wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let option = PROPBAG2 {
        pstrName: PWSTR(wide.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: one option and one value, both alive during the call.
    // An encoder that does not know the option keeps its default.
    let _ = unsafe { bag.Write(1, &option, &value) };
}

fn copy_metadata(factory: &IWICImagingFactory, from: &[u8], to: &IWICBitmapFrameEncode) {
    // Containers differ in what they can hold, so whatever does not fit is left out.
    let Ok(decoder) = decoder(factory, from) else {
        return;
    };
    // SAFETY: plain COM calls on objects that live through this function.
    unsafe {
        let Ok(frame) = decoder.GetFrame(0) else {
            return;
        };
        if let (Ok(writer), Ok(reader)) = (
            to.cast::<IWICMetadataBlockWriter>(),
            frame.cast::<IWICMetadataBlockReader>(),
        ) {
            let _ = writer.InitializeFromBlockReader(&reader);
        }
        // The pixels are upright already.
        if let Ok(query) = to.GetMetadataQueryWriter() {
            let _ = query.RemoveMetadataByName(w!("/app1/ifd/{ushort=274}"));
            let _ = query.RemoveMetadataByName(w!("/ifd/{ushort=274}"));
        }
    }
}

pub(crate) fn read_all(stream: &IStream) -> Result<Vec<u8>, Error> {
    // SAFETY: reads at most the length of `out` into it.
    unsafe {
        let mut len = 0u64;
        stream
            .Seek(0, STREAM_SEEK_END, Some(&mut len))
            .map_err(failed)?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(failed)?;
        let mut out = vec![0u8; usize::try_from(len).map_err(|_| Error::new("Too large"))?];
        let mut done = 0;
        while done < out.len() {
            let mut got = 0u32;
            let want = (out.len() - done).min(1 << 24) as u32;
            stream
                .Read(out[done..].as_mut_ptr().cast(), want, Some(&mut got))
                .ok()
                .map_err(failed)?;
            if got == 0 {
                return Err(Error::new("Windows could not convert this picture"));
            }
            done += got as usize;
        }
        Ok(out)
    }
}

pub fn encode(img: &Img, options: &Options) -> Result<Vec<u8>, Error> {
    let factory = factory()?;
    let (container, mut pixels): (GUID, GUID) = match options.format {
        Format::Png => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
        Format::Jpg => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
        Format::Bmp => (GUID_ContainerFormatBmp, GUID_WICPixelFormat32bppBGRA),
        Format::Tiff => (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA),
        #[cfg(test)]
        Format::Jxr => (GUID_ContainerFormatWmp, GUID_WICPixelFormat32bppBGRA),
        #[cfg(test)]
        Format::Dds => (GUID_ContainerFormatDds, GUID_WICPixelFormat32bppBGRA),
    };
    if img.opaque()
        && matches!(
            options.format,
            Format::Png | Format::Jpg | Format::Bmp | Format::Tiff
        )
    {
        pixels = GUID_WICPixelFormat24bppBGR;
    }
    // SAFETY: COM calls on objects that live through this function.
    unsafe {
        let stream = SHCreateMemStream(None).ok_or_else(|| Error::new("Not enough memory"))?;
        let encoder = factory
            .CreateEncoder(&container, std::ptr::null())
            .map_err(failed)?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(failed)?;
        let (mut frame, mut bag) = (None, None);
        encoder
            .CreateNewFrame(&mut frame, &mut bag)
            .map_err(failed)?;
        let frame = frame.ok_or_else(|| Error::new("Windows could not convert this picture"))?;
        if let Some(bag) = &bag {
            match options.format {
                Format::Jpg => property(
                    bag,
                    "ImageQuality",
                    VARIANT::from(f32::from(options.quality) / 100.0),
                ),
                Format::Tiff => {
                    property(bag, "TiffCompressionMethod", VARIANT::from(options.tiff));
                }
                _ => {}
            }
        }
        frame.Initialize(bag.as_ref()).map_err(failed)?;
        frame.SetSize(img.w, img.h).map_err(failed)?;
        if options.dpi > 0.0 {
            frame
                .SetResolution(options.dpi, options.dpi)
                .map_err(failed)?;
        }
        frame.SetPixelFormat(&mut pixels).map_err(failed)?;
        if let Some(from) = options.metadata {
            copy_metadata(&factory, from, &frame);
        }
        if !options.icc.is_empty()
            && let Ok(context) = factory.CreateColorContext()
            && context.InitializeFromMemory(options.icc).is_ok()
        {
            // BMP cannot hold a profile.
            let _ = frame.SetColorContexts(&[Some(context)]);
        }
        let bitmap = factory
            .CreateBitmapFromMemory(
                img.w,
                img.h,
                &GUID_WICPixelFormat32bppRGBA,
                img.w * 4,
                &img.px,
            )
            .map_err(failed)?;
        let converter = factory.CreateFormatConverter().map_err(failed)?;
        converter
            .Initialize(
                &bitmap,
                &pixels,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(failed)?;
        frame
            .WriteSource(&converter, std::ptr::null())
            .map_err(failed)?;
        frame.Commit().map_err(failed)?;
        encoder.Commit().map_err(failed)?;
        read_all(&stream)
    }
}

/// Every kind of the lists is read here, when this Windows has the codec.
pub fn reads(_ext: &str) -> bool {
    true
}

pub fn writes(_format: &str) -> bool {
    true
}
