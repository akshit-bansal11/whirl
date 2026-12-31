//! What every part here needs of Objective-C and of the main thread's queue.

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::NSString;

pub type Id = *mut AnyObject;
/// A CoreFoundation or CoreGraphics object.
pub type Ref = *const c_void;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

pub fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

/// The text of an `NSString`. `None` for nil.
pub fn text(string: Id) -> Option<String> {
    if string.is_null() {
        return None;
    }
    // SAFETY: the object is an NSString, whose bytes live as long as it does; they are copied.
    unsafe {
        let bytes: *const c_char = msg_send![string, UTF8String];
        (!bytes.is_null()).then(|| CStr::from_ptr(bytes).to_string_lossy().into_owned())
    }
}

/// The elements of an `NSArray`. Empty for nil.
pub fn items(array: Id) -> Vec<Id> {
    if array.is_null() {
        return Vec::new();
    }
    // SAFETY: the object is an NSArray, read within its count.
    unsafe {
        let count: usize = msg_send![array, count];
        (0..count)
            .map(|i| msg_send![array, objectAtIndex: i])
            .collect()
    }
}

/// Runs a callback of the system: a panic must not cross into it.
pub fn guard<R: Default>(f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_default()
}

type Task = Box<dyn FnOnce() + Send>;

#[repr(C)]
struct Queue {
    _private: [u8; 0],
}

unsafe extern "C" {
    #[link_name = "_dispatch_main_q"]
    static MAIN_QUEUE: Queue;
    fn dispatch_async_f(
        queue: *const Queue,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(
        when: u64,
        queue: *const Queue,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

extern "C" fn work(context: *mut c_void) {
    // SAFETY: the pointer is the box made below, and the queue calls this once.
    let task = unsafe { Box::from_raw(context.cast::<Task>()) };
    guard(task);
}

fn boxed(task: impl FnOnce() + Send + 'static) -> *mut c_void {
    let task: Task = Box::new(task);
    Box::into_raw(Box::new(task)).cast()
}

/// Runs `task` on the main thread, after what it is doing now. From any thread.
pub fn on_main(task: impl FnOnce() + Send + 'static) {
    // SAFETY: the main queue lives as long as the program; `work` frees the box.
    unsafe { dispatch_async_f(&raw const MAIN_QUEUE, boxed(task), work) };
}

/// [`on_main`] in `ms` milliseconds.
pub fn after(ms: u32, task: impl FnOnce() + Send + 'static) {
    // SAFETY: as above. 0 is "now".
    unsafe {
        let when = dispatch_time(0, i64::from(ms) * 1_000_000);
        dispatch_after_f(when, &raw const MAIN_QUEUE, boxed(task), work);
    }
}
