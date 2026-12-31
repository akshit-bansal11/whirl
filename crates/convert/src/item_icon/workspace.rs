//! The picture of an app on macOS, the one Finder shows, asked of `NSWorkspace` through the
//! Objective-C runtime.

use std::ffi::{CStr, c_void};
use std::path::Path;
use std::ptr::null;

use super::{MAX_PIXELS, SIDE};
use crate::Error;
use crate::cf::{self, Ref};
use crate::picture::img::Img;
use crate::picture::system::{self, Rect};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const u8) -> Ref;
    fn sel_registerName(name: *const u8) -> Ref;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

type Plain = unsafe extern "C" fn(Ref, Ref) -> Ref;
type WithObject = unsafe extern "C" fn(Ref, Ref, Ref) -> Ref;
type Drawn = unsafe extern "C" fn(Ref, Ref, *mut Rect, Ref, Ref) -> Ref;

/// What AppKit makes on the way is released when this goes.
struct Pool(*mut c_void);

impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: the pool pushed for this value, popped once on the same thread.
        unsafe { objc_autoreleasePoolPop(self.0) }
    }
}

fn selector(name: &CStr) -> Ref {
    // SAFETY: a name that ends in zero.
    unsafe { sel_registerName(name.as_ptr().cast()) }
}

pub(super) fn icon(target: &str) -> Result<Img, Error> {
    let failed = || Error::new("The icon of this app could not be read");
    let path = Path::new(target);
    // macOS gives a blank page's picture for what is not there.
    if !path.is_absolute() || !path.exists() {
        return Err(failed());
    }
    let text = cf::string(target).ok_or_else(failed)?;
    // SAFETY: a pool of this thread's own.
    let _pool = Pool(unsafe { objc_autoreleasePoolPush() });
    let send: unsafe extern "C" fn() = objc_msgSend;
    // SAFETY: `objc_msgSend` is called as the method it reaches is declared. A CFString is an
    // NSString. A message to nil gives nil, and the image, which the pool or its owner keeps,
    // is used before the pool goes.
    unsafe {
        let plain = std::mem::transmute::<unsafe extern "C" fn(), Plain>(send);
        let with = std::mem::transmute::<unsafe extern "C" fn(), WithObject>(send);
        let drawn = std::mem::transmute::<unsafe extern "C" fn(), Drawn>(send);
        let workspace = plain(
            objc_getClass(c"NSWorkspace".as_ptr().cast()),
            selector(c"sharedWorkspace"),
        );
        let image = with(workspace, selector(c"iconForFile:"), text.get());
        if image.is_null() {
            return Err(failed());
        }
        // Asks for the drawing that suits this size.
        let side = f64::from(SIDE);
        let mut rect = Rect {
            x: 0.0,
            y: 0.0,
            w: side,
            h: side,
        };
        let drawing = drawn(
            image,
            selector(c"CGImageForProposedRect:context:hints:"),
            &mut rect,
            null(),
            null(),
        );
        if drawing.is_null() {
            return Err(failed());
        }
        Ok(system::pixels(drawing, MAX_PIXELS, false)?.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(img: &Img) -> usize {
        img.px
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 128)
            .count()
    }

    #[test]
    fn two_apps_have_two_icons() {
        let calculator = icon("/System/Applications/Calculator.app").expect("Calculator");
        let edit = icon("/System/Applications/TextEdit.app").expect("TextEdit");
        assert!(seen(&calculator) > 500 && seen(&edit) > 500);
        assert!(calculator.px != edit.px);
    }

    #[test]
    fn what_is_not_there_has_none() {
        assert!(icon("/Applications/No Such.app").is_err());
        assert!(icon("Calculator.app").is_err());
    }

    #[test]
    fn the_whole_request_gives_a_png() {
        let line = br#"{"app": "/System/Applications/Calculator.app"}"#;
        let png = crate::item_icon::run(&line[..]).expect("icon");
        assert!(png.starts_with(b"\x89PNG"));
    }
}
