//! PDF pages drawn by CoreGraphics, on macOS. It draws what the page holds, not the annotations
//! laid over it.

use crate::Error;
use crate::cf::{self, Cf, Ref};
use crate::picture::img::Img;
use crate::picture::system::{self, Rect};

const FAILED: &str = "This PDF could not be drawn";

#[repr(C)]
#[derive(Clone, Copy)]
struct Transform([f64; 6]);

const MEDIA_BOX: i32 = 0;
const CROP_BOX: i32 = 1;
/// Premultiplied RGBA; on a white page every pixel is opaque.
const DRAWN: u32 = 1 | (4 << 12);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGDataProviderCreateWithCFData(data: Ref) -> Ref;
    fn CGPDFDocumentCreateWithProvider(provider: Ref) -> Ref;
    fn CGPDFDocumentIsUnlocked(document: Ref) -> bool;
    fn CGPDFDocumentUnlockWithPassword(document: Ref, password: *const u8) -> bool;
    fn CGPDFDocumentGetPage(document: Ref, number: usize) -> Ref;
    fn CGPDFDocumentGetNumberOfPages(document: Ref) -> usize;
    fn CGPDFPageGetBoxRect(page: Ref, which: i32) -> Rect;
    fn CGPDFPageGetRotationAngle(page: Ref) -> i32;
    fn CGPDFPageGetDrawingTransform(
        page: Ref,
        which: i32,
        rect: Rect,
        rotate: i32,
        keep_shape: bool,
    ) -> Transform;
    fn CGBitmapContextCreate(
        data: *mut u8,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Ref,
        info: u32,
    ) -> Ref;
    fn CGContextSetRGBFillColor(context: Ref, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(context: Ref, rect: Rect);
    fn CGContextScaleCTM(context: Ref, x: f64, y: f64);
    fn CGContextConcatCTM(context: Ref, transform: Transform);
    fn CGContextClipToRect(context: Ref, rect: Rect);
    fn CGContextDrawPDFPage(context: Ref, page: Ref);
}

/// How many pages CoreGraphics finds, or none if it does not open the file.
pub(crate) fn page_count(file: &[u8]) -> Option<u32> {
    let pages = Pages::open(file).ok()?;
    // SAFETY: a document that `pages` holds.
    u32::try_from(unsafe { CGPDFDocumentGetNumberOfPages(pages.0.get()) }).ok()
}

pub struct Pages(Cf);

impl Pages {
    pub fn open(file: &[u8]) -> Result<Self, Error> {
        let failed = || Error::new(FAILED);
        let data = cf::data(file).ok_or_else(failed)?;
        // SAFETY: the provider and then the document keep their own references.
        let document = unsafe {
            let provider =
                Cf::owned(CGDataProviderCreateWithCFData(data.get())).ok_or_else(failed)?;
            Cf::owned(CGPDFDocumentCreateWithProvider(provider.get())).ok_or_else(failed)?
        };
        // SAFETY: a document, and an empty password that ends in zero. A file locked with a
        // password of its own stays locked.
        let open = unsafe {
            CGPDFDocumentIsUnlocked(document.get())
                || CGPDFDocumentUnlockWithPassword(document.get(), c"".as_ptr().cast())
        };
        if open {
            Ok(Self(document))
        } else {
            Err(failed())
        }
    }

    /// Page `index` (from 0) as a PNG file at `dpi`.
    pub fn png(&self, index: u32, dpi: u32, max_pixels: u64) -> Result<Vec<u8>, Error> {
        let failed = || Error::new(FAILED);
        // SAFETY: page numbers start at 1; a number the document has not gives null. The page
        // belongs to the document, which `self` holds.
        let page = unsafe { CGPDFDocumentGetPage(self.0.get(), index as usize + 1) };
        if page.is_null() {
            return Err(failed());
        }
        // SAFETY: a page, as above.
        let (media, crop, turn) = unsafe {
            (
                CGPDFPageGetBoxRect(page, MEDIA_BOX),
                CGPDFPageGetBoxRect(page, CROP_BOX),
                CGPDFPageGetRotationAngle(page),
            )
        };
        // What is seen is the crop box where it lies on the paper.
        let mut pw = (crop.x + crop.w).min(media.x + media.w) - crop.x.max(media.x);
        let mut ph = (crop.y + crop.h).min(media.y + media.h) - crop.y.max(media.y);
        if turn.rem_euclid(180) == 90 {
            (pw, ph) = (ph, pw);
        }
        // Sizes are in points, 1/72 inch.
        let scale = f64::from(dpi) / 72.0;
        let side = |v: f64| (v * scale).round().max(1.0);
        let (w, h) = (side(pw), side(ph));
        if !(pw > 0.0 && ph > 0.0) || w * h > max_pixels as f64 {
            return Err(Error::new("The page is too large at this DPI"));
        }
        let mut img = Img::new(w as u32, h as u32, [0; 4]);
        let (w, h) = (w as usize, h as usize);
        {
            // SAFETY: a named colour space of the system.
            let space = Cf::owned(unsafe { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) })
                .ok_or_else(failed)?;
            // SAFETY: the buffer holds `h` rows of `w * 4` bytes and outlives the context.
            let context = Cf::owned(unsafe {
                CGBitmapContextCreate(img.px.as_mut_ptr(), w, h, 8, w * 4, space.get(), DRAWN)
            })
            .ok_or_else(failed)?;
            let c = context.get();
            let all = Rect {
                x: 0.0,
                y: 0.0,
                w: w as f64,
                h: h as f64,
            };
            let paper = Rect {
                w: pw,
                h: ph,
                ..all
            };
            // SAFETY: a context and a page that are both alive.
            unsafe {
                CGContextSetRGBFillColor(c, 1.0, 1.0, 1.0, 1.0);
                CGContextFillRect(c, all);
                CGContextScaleCTM(c, scale, scale);
                CGContextClipToRect(c, paper);
                CGContextConcatCTM(
                    c,
                    CGPDFPageGetDrawingTransform(page, CROP_BOX, paper, 0, true),
                );
                CGContextDrawPDFPage(c, page);
            }
        }
        system::encode(
            &img,
            &system::Options {
                format: system::Format::Png,
                quality: 100,
                tiff: 0,
                dpi: f64::from(dpi),
                icc: &[],
                metadata: None,
            },
        )
    }
}
