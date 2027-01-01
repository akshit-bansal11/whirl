//! The wheel's window: one see-through panel that never takes the place of the program in front,
//! made once and kept. Its view hands mouse, keys and drags to the wheel; its layer shows the
//! pixels. Where it goes is worked out here, because macOS does not keep a panel on the screen.
//!
//! Points here have their origin at the top left of the first screen, as `whirl_core::layout`
//! wants them. AppKit counts from the bottom left.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use whirl_core::layout::{Bounds, Rect, wheel_bounds};

use super::sys::{Id, Ref, guard, items, ns};
use super::{drag, ui};

static PANEL: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());

/// A screen as AppKit gives it: from the bottom left of the first one.
#[derive(Clone, Copy)]
struct Screen {
    /// Left, bottom, width, height.
    frame: [f64; 4],
    /// The same without the menu bar and the Dock.
    visible: [f64; 4],
    scale: f64,
}

fn numbers(rect: NSRect) -> [f64; 4] {
    [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ]
}

fn screens() -> Vec<Screen> {
    // SAFETY: reads the list of screens and three properties of each.
    unsafe {
        let all: Id = msg_send![class!(NSScreen), screens];
        items(all)
            .into_iter()
            .map(|screen| {
                let frame: NSRect = msg_send![screen, frame];
                let visible: NSRect = msg_send![screen, visibleFrame];
                let scale: f64 = msg_send![screen, backingScaleFactor];
                Screen {
                    frame: numbers(frame),
                    visible: numbers(visible),
                    scale,
                }
            })
            .collect()
    }
}

/// The height of the first screen, which turns one way of counting into the other.
fn first_height(screens: &[Screen]) -> f64 {
    screens.first().map_or(0.0, |s| s.frame[3])
}

fn mouse() -> NSPoint {
    // SAFETY: only reads where the pointer is.
    unsafe { msg_send![class!(NSEvent), mouseLocation] }
}

/// Where the pointer is.
pub fn pointer() -> (i32, i32) {
    let at = mouse();
    let top = first_height(&screens()) - at.y;
    (at.x.round() as i32, top.round() as i32)
}

/// The wheel for a pointer at `at` (from the bottom left): in points, inside the free part of the
/// screen that has the pointer, and the pixels of one point there.
fn bounds_on(screens: &[Screen], at: (f64, f64), factor: f64) -> Option<(Bounds, f64)> {
    let has = |s: &&Screen| {
        let [x, y, w, h] = s.frame;
        // The very top row of a screen counts: the pointer can rest at its upper edge.
        (x..x + w).contains(&at.0) && at.1 > y && at.1 <= y + h
    };
    let screen = screens.iter().find(has).or_else(|| screens.first())?;
    let height = first_height(screens);
    let [x, y, w, h] = screen.visible;
    let free = Rect {
        x: x.round() as i32,
        y: (height - y - h).round() as i32,
        w: w.round() as u32,
        h: h.round() as u32,
    };
    let cursor = (at.0.round() as i32, (height - at.1).round() as i32);
    Some((wheel_bounds(cursor, free, factor), screen.scale))
}

pub fn place() -> Option<(Bounds, f64)> {
    let at = mouse();
    bounds_on(&screens(), (at.x, at.y), super::ui::wheel_factor())
}

fn panel() -> Id {
    PANEL.load(Ordering::Relaxed)
}

/// The panel's number, once it is made. 0 is none.
pub fn number() -> isize {
    let panel = panel();
    if panel.is_null() {
        return 0;
    }
    // SAFETY: our own window.
    unsafe { msg_send![panel, windowNumber] }
}

/// The panel has the keyboard.
pub fn is_key() -> bool {
    let panel = panel();
    // SAFETY: our own window.
    !panel.is_null() && unsafe { msg_send![panel, isKeyWindow] }
}

/// Gives the panel the keyboard, without bringing Whirl to the front.
pub fn make_key() {
    let panel = panel();
    if !panel.is_null() {
        // SAFETY: our own window.
        unsafe {
            let _: () = msg_send![panel, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
        }
    }
}

/// Puts the panel on screen at `bounds`, empty, without the keyboard.
pub fn show(bounds: Bounds) {
    let panel = panel();
    if panel.is_null() {
        return;
    }
    let size = f64::from(bounds.size);
    let bottom = first_height(&screens()) - f64::from(bounds.y) - size;
    let frame = NSRect::new(
        NSPoint::new(f64::from(bounds.x), bottom),
        NSSize::new(size, size),
    );
    // SAFETY: our own window.
    unsafe {
        let _: () = msg_send![panel, setFrame: frame, display: false];
        let _: () = msg_send![panel, orderFrontRegardless];
    }
}

/// A CoreGraphics image, as AppKit is handed one.
#[repr(C)]
pub struct CGImage {
    _private: [u8; 0],
}

// SAFETY: the encoding of `CGImageRef`.
unsafe impl objc2::RefEncode for CGImage {
    const ENCODING_REF: objc2::Encoding =
        objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGImage", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGColorSpaceRelease(space: Ref);
    fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release: extern "C" fn(*mut c_void, *const c_void, usize),
    ) -> Ref;
    fn CGDataProviderRelease(provider: Ref);
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: Ref,
        bitmap_info: u32,
        provider: Ref,
        decode: *const f64,
        interpolate: bool,
        intent: i32,
    ) -> Ref;
    fn CGImageRelease(image: Ref);
}

extern "C" fn free(info: *mut c_void, _data: *const c_void, _size: usize) {
    // SAFETY: the box made in `present`, released by its provider once.
    drop(unsafe { Box::from_raw(info.cast::<Vec<u8>>()) });
}

/// The layer of the panel's view.
fn layer() -> Id {
    let panel = panel();
    if panel.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: our own window and its view, which has a layer.
    unsafe {
        let view: Id = msg_send![panel, contentView];
        msg_send![view, layer]
    }
}

fn set_contents(image: Ref, scale: f64) {
    let layer = layer();
    if layer.is_null() {
        return;
    }
    let contents: Id = image.cast_mut().cast();
    // SAFETY: our own layer; it keeps the image it is given. Without the block the layer would
    // fade from the picture before.
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
        let _: () = msg_send![layer, setContentsScale: scale];
        let _: () = msg_send![layer, setContents: contents];
        let _: () = msg_send![class!(CATransaction), commit];
    }
}

/// Shows `pixels`, a square of `side` premultiplied RGBA pixels, `scale` of them in a point.
pub fn present(pixels: Vec<u8>, side: usize, scale: f64) {
    if let Some(image) = image(pixels, side) {
        set_contents(image, scale);
        release(image);
    }
}

/// Gives up an image of [`image`].
pub fn release(image: Ref) {
    // SAFETY: one reference of ours.
    unsafe { CGImageRelease(image) };
}

/// An image of a square of premultiplied RGBA pixels, to be given to [`release`].
pub fn image(pixels: Vec<u8>, side: usize) -> Option<Ref> {
    let length = pixels.len();
    if length != side * side * 4 {
        return None;
    }
    let pixels = Box::new(pixels);
    let data = pixels.as_ptr().cast();
    let info = Box::into_raw(pixels).cast();
    // SAFETY: the provider owns the box, so the bytes live as long as the image. 1 is
    // premultiplied alpha last.
    unsafe {
        let provider = CGDataProviderCreateWithData(info, data, length, free);
        let space = CGColorSpaceCreateDeviceRGB();
        let image = CGImageCreate(
            side,
            side,
            8,
            32,
            side * 4,
            space,
            1,
            provider,
            std::ptr::null(),
            false,
            0,
        );
        CGColorSpaceRelease(space);
        CGDataProviderRelease(provider);
        (!image.is_null()).then_some(image)
    }
}

/// Has what was set shown now.
pub fn flush() {
    // SAFETY: commits what is pending.
    unsafe {
        let _: () = msg_send![class!(CATransaction), flush];
    }
}

pub fn set_alpha(alpha: f64) {
    let panel = panel();
    if !panel.is_null() {
        // SAFETY: our own window.
        unsafe {
            let _: () = msg_send![panel, setAlphaValue: alpha];
        }
    }
}

pub fn hide() {
    let panel = panel();
    if panel.is_null() {
        return;
    }
    // SAFETY: our own window.
    unsafe {
        let _: () = msg_send![panel, orderOut: std::ptr::null_mut::<AnyObject>()];
    }
    set_contents(std::ptr::null(), 1.0);
}

/// A place in the window, from its top left, in points.
fn inside(view: Id, window_point: NSPoint) -> (f64, f64) {
    // SAFETY: our own view.
    unsafe {
        let at: NSPoint = msg_send![view, convertPoint: window_point, fromView: std::ptr::null_mut::<AnyObject>()];
        let bounds: NSRect = msg_send![view, bounds];
        (at.x, bounds.size.height - at.y)
    }
}

fn location(view: Id, event: Id) -> (f64, f64) {
    // SAFETY: `event` is the mouse event this call arrived with.
    let at: NSPoint = unsafe { msg_send![event, locationInWindow] };
    inside(view, at)
}

extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool {
    Bool::YES
}

extern "C-unwind" fn yes_to(_: *mut AnyObject, _: Sel, _: Id) -> Bool {
    Bool::YES
}

extern "C-unwind" fn mouse_moved(view: *mut AnyObject, _: Sel, event: Id) {
    guard(|| ui::moved(location(view, event)));
}

extern "C-unwind" fn mouse_down(view: *mut AnyObject, _: Sel, event: Id) {
    guard(|| ui::press(location(view, event)));
}

extern "C-unwind" fn mouse_up(_: *mut AnyObject, _: Sel, _: Id) {
    guard(ui::release);
}

extern "C-unwind" fn right_down(_: *mut AnyObject, _: Sel, _: Id) {
    guard(ui::secondary);
}

extern "C-unwind" fn mouse_exited(_: *mut AnyObject, _: Sel, _: Id) {
    guard(ui::leave);
}

extern "C-unwind" fn scroll(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        // SAFETY: `event` is the scroll event this call arrived with.
        let (x, y, precise): (f64, f64, Bool) = unsafe {
            (
                msg_send![event, scrollingDeltaX],
                msg_send![event, scrollingDeltaY],
                msg_send![event, hasPreciseScrollingDeltas],
            )
        };
        ui::scroll(x, y, precise.as_bool());
    });
}

extern "C-unwind" fn key_down(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| ui::key_down(event));
}

extern "C-unwind" fn key_equivalent(_: *mut AnyObject, _: Sel, event: Id) -> Bool {
    Bool::new(guard(|| ui::undo_key(event)))
}

extern "C-unwind" fn key_up(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| ui::key_up(event));
}

extern "C-unwind" fn flags_changed(_: *mut AnyObject, _: Sel, _: Id) {
    guard(ui::modifiers_changed);
}

extern "C-unwind" fn became_key(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| ui::focus(true));
}

extern "C-unwind" fn resigned_key(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| ui::focus(false));
}

fn dragged_to(view: Id, info: Id) -> (f64, f64) {
    // SAFETY: `info` is the drag this call is about.
    let at: NSPoint = unsafe { msg_send![info, draggingLocation] };
    inside(view, at)
}

extern "C-unwind" fn drag_entered(view: *mut AnyObject, _: Sel, info: Id) -> usize {
    guard(|| {
        ui::drag_over(dragged_to(view, info));
        drag::entered(info)
    })
}

extern "C-unwind" fn drag_updated(view: *mut AnyObject, _: Sel, info: Id) -> usize {
    guard(|| {
        ui::drag_over(dragged_to(view, info));
        drag::operation()
    })
}

extern "C-unwind" fn drag_exited(_: *mut AnyObject, _: Sel, _: Id) {
    guard(drag::leave);
}

extern "C-unwind" fn perform_drop(view: *mut AnyObject, _: Sel, info: Id) -> Bool {
    Bool::new(guard(|| drag::dropped(info, dragged_to(view, info))))
}

fn view_class() -> Option<&'static AnyClass> {
    let mut view = ClassBuilder::new(c"WhirlView", class!(NSView))?;
    type Event = extern "C-unwind" fn(*mut AnyObject, Sel, Id);
    let events: [(Sel, Event); 13] = [
        (sel!(mouseMoved:), mouse_moved),
        (sel!(mouseDragged:), mouse_moved),
        (sel!(mouseDown:), mouse_down),
        (sel!(mouseUp:), mouse_up),
        (sel!(rightMouseDown:), right_down),
        (sel!(mouseExited:), mouse_exited),
        (sel!(scrollWheel:), scroll),
        (sel!(keyDown:), key_down),
        (sel!(keyUp:), key_up),
        (sel!(flagsChanged:), flags_changed),
        (sel!(draggingExited:), drag_exited),
        (sel!(windowDidBecomeKey:), became_key),
        (sel!(windowDidResignKey:), resigned_key),
    ];
    // SAFETY: each function has the signature its selector is called with.
    unsafe {
        for (selector, function) in events {
            view.add_method(selector, function);
        }
        view.add_method(
            sel!(performKeyEquivalent:),
            key_equivalent as extern "C-unwind" fn(_, _, _) -> _,
        );
        view.add_method(
            sel!(acceptsFirstResponder),
            yes as extern "C-unwind" fn(_, _) -> _,
        );
        view.add_method(
            sel!(acceptsFirstMouse:),
            yes_to as extern "C-unwind" fn(_, _, _) -> _,
        );
        view.add_method(
            sel!(prepareForDragOperation:),
            yes_to as extern "C-unwind" fn(_, _, _) -> _,
        );
        view.add_method(
            sel!(draggingEntered:),
            drag_entered as extern "C-unwind" fn(_, _, _) -> _,
        );
        view.add_method(
            sel!(draggingUpdated:),
            drag_updated as extern "C-unwind" fn(_, _, _) -> _,
        );
        view.add_method(
            sel!(performDragOperation:),
            perform_drop as extern "C-unwind" fn(_, _, _) -> _,
        );
    }
    Some(view.register())
}

/// Makes the hidden panel. Once, on the main thread. False when it cannot be made.
pub fn create() -> bool {
    let Some(view_class) = view_class() else {
        return false;
    };
    let Some(mut panel_class) = ClassBuilder::new(c"WhirlPanel", class!(NSPanel)) else {
        return false;
    };
    // SAFETY: a panel without a title bar can take the keyboard only if it says so.
    unsafe {
        panel_class.add_method(
            sel!(canBecomeKeyWindow),
            yes as extern "C-unwind" fn(_, _) -> _,
        );
    }
    let panel_class = panel_class.register();
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
    // SAFETY: AppKit objects made and set up on the main thread. The panel and its view are never
    // released.
    unsafe {
        let panel: Id = msg_send![panel_class, alloc];
        // Without a border (0), never activating its program (128), drawn into a buffer (2).
        let panel: Id = msg_send![panel, initWithContentRect: rect, styleMask: 128usize, backing: 2usize, defer: false];
        if panel.is_null() {
            return false;
        }
        let clear: Id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![panel, setBackgroundColor: clear];
        let _: () = msg_send![panel, setOpaque: false];
        let _: () = msg_send![panel, setHasShadow: false];
        let _: () = msg_send![panel, setHidesOnDeactivate: false];
        let _: () = msg_send![panel, setReleasedWhenClosed: false];
        // No animation of the system's own as it comes and goes.
        let _: () = msg_send![panel, setAnimationBehavior: 2isize];
        // The level of a pop-up menu.
        let _: () = msg_send![panel, setLevel: 101isize];
        // On all Spaces (1), not moved with them (16), over full-screen apps (256).
        let _: () = msg_send![panel, setCollectionBehavior: 1usize | 16 | 256];

        let view: Id = msg_send![view_class, alloc];
        let view: Id = msg_send![view, initWithFrame: rect];
        let _: () = msg_send![view, setWantsLayer: true];
        // Entered and left (0x01), moved (0x02), also while another program is in front (0x80),
        // over the whole view whatever its size (0x200).
        let area: Id = msg_send![class!(NSTrackingArea), alloc];
        let area: Id = msg_send![area, initWithRect: rect, options: 0x283usize, owner: view, userInfo: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![view, addTrackingArea: area];
        let types: Id = msg_send![class!(NSMutableArray), array];
        for kind in ["public.file-url", "public.url"] {
            let _: () = msg_send![types, addObject: &*ns(kind)];
        }
        let _: () = msg_send![view, registerForDraggedTypes: types];
        let _: () = msg_send![panel, setContentView: view];
        let _: () = msg_send![panel, setDelegate: view];
        let _: bool = msg_send![panel, makeFirstResponder: view];
        PANEL.store(panel, Ordering::Relaxed);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_stays_on_the_screen_that_has_the_pointer() {
        let first = Screen {
            frame: [0.0, 0.0, 1440.0, 900.0],
            visible: [0.0, 0.0, 1440.0, 875.0],
            scale: 2.0,
        };
        // To the left of the first, and lower.
        let second = Screen {
            frame: [-1000.0, -200.0, 1000.0, 800.0],
            visible: [-1000.0, -200.0, 1000.0, 800.0],
            scale: 1.0,
        };
        let screens = [first, second];
        let sized =
            |x, y, factor| bounds_on(&screens, (x, y), factor).map(|(b, k)| (b.x, b.y, b.size, k));
        let bounds = |x, y| sized(x, y, 1.0);
        assert_eq!(bounds(720.0, 450.0), Some((460, 190, 520, 2.0)));
        // The corner at the top left: under the menu bar, not beyond the edge.
        assert_eq!(bounds(0.0, 900.0), Some((0, 25, 520, 2.0)));
        assert_eq!(bounds(-999.0, -199.0), Some((-1000, 580, 520, 1.0)));
        // A larger wheel, and never one beyond the screen.
        assert_eq!(sized(720.0, 450.0, 1.5), Some((330, 60, 780, 2.0)));
        assert_eq!(sized(-999.0, -199.0, 2.0), Some((-1000, 300, 800, 1.0)));
    }
}
