//! PDF pages drawn by Windows (`Windows.Data.Pdf`).

use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, IStream, STREAM_SEEK_SET};
use windows::Win32::System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream};
use windows::Win32::UI::Shell::SHCreateMemStream;

use crate::Error;
use crate::picture::system::read_all;

fn failed(_: windows::core::Error) -> Error {
    Error::new("Windows could not draw this PDF")
}

fn memory(bytes: Option<&[u8]>) -> Result<(IStream, IRandomAccessStream), Error> {
    // SAFETY: the stream copies `bytes`; COM set up twice is harmless.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let stream = SHCreateMemStream(bytes).ok_or_else(|| Error::new("Not enough memory"))?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(failed)?;
        let random = CreateRandomAccessStreamOverStream(&stream, BSOS_DEFAULT).map_err(failed)?;
        Ok((stream, random))
    }
}

pub struct Pages(PdfDocument);

impl Pages {
    pub fn open(file: &[u8]) -> Result<Self, Error> {
        let (_, input) = memory(Some(file))?;
        let document = PdfDocument::LoadFromStreamAsync(&input)
            .and_then(|load| load.join())
            .map_err(failed)?;
        Ok(Self(document))
    }

    /// Page `index` (from 0) as a PNG file at `dpi`.
    pub fn png(&self, index: u32, dpi: u32, max_pixels: u64) -> Result<Vec<u8>, Error> {
        let page = self.0.GetPage(index).map_err(failed)?;
        let size = page.Size().map_err(failed)?;
        // The size is in units of 1/96 inch.
        let scale = dpi as f32 / 96.0;
        let w = ((size.Width * scale).round() as u32).max(1);
        let h = ((size.Height * scale).round() as u32).max(1);
        if u64::from(w) * u64::from(h) > max_pixels {
            return Err(Error::new("The page is too large at this DPI"));
        }
        let options = PdfPageRenderOptions::new().map_err(failed)?;
        options.SetDestinationWidth(w).map_err(failed)?;
        options.SetDestinationHeight(h).map_err(failed)?;
        let (stream, output) = memory(None)?;
        page.RenderWithOptionsToStreamAsync(&output, &options)
            .and_then(|render| render.join())
            .map_err(failed)?;
        read_all(&stream)
    }
}
