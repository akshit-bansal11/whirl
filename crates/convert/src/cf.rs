//! The few pieces of CoreFoundation that the macOS parts share. What a `Create` or `Copy` call
//! returns is owned by a `Cf` and released with it.

use std::ffi::c_void;
use std::ptr::{NonNull, null};

pub(crate) type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: [u8; 0];
    static kCFTypeDictionaryValueCallBacks: [u8; 0];
    fn CFRelease(object: Ref);
    fn CFRetain(object: Ref) -> Ref;
    fn CFStringCreateWithBytes(a: Ref, bytes: *const u8, len: isize, enc: u32, bom: u8) -> Ref;
    fn CFStringGetCString(text: Ref, out: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFDataCreate(allocator: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFDataCreateMutable(allocator: Ref, capacity: isize) -> Ref;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
    fn CFDataGetLength(data: Ref) -> isize;
    fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
    fn CFDictionaryCreateMutable(a: Ref, capacity: isize, keys: Ref, values: Ref) -> Ref;
    fn CFDictionaryCreateMutableCopy(a: Ref, capacity: isize, from: Ref) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFDictionarySetValue(dictionary: Ref, key: Ref, value: Ref);
    fn CFDictionaryRemoveValue(dictionary: Ref, key: Ref);
}

const UTF8: u32 = 0x0800_0100;
const SINT64: isize = 4;
const FLOAT64: isize = 6;

/// An owned CoreFoundation object, never null.
pub(crate) struct Cf(NonNull<c_void>);

impl Cf {
    /// Takes over one reference. Only for what a `Create` or `Copy` call returned.
    pub(crate) fn owned(object: Ref) -> Option<Cf> {
        NonNull::new(object.cast_mut()).map(Cf)
    }

    pub(crate) fn get(&self) -> Ref {
        self.0.as_ptr()
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: this value holds one reference of its own, given back once.
        unsafe { CFRelease(self.get()) }
    }
}

/// Takes a reference of its own on an object that another owns.
///
/// # Safety
/// `object` is null or a live CoreFoundation object.
pub(crate) unsafe fn retained(object: Ref) -> Option<Cf> {
    if object.is_null() {
        return None;
    }
    // SAFETY: as the caller promises.
    Cf::owned(unsafe { CFRetain(object) })
}

pub(crate) fn string(text: &str) -> Option<Cf> {
    // SAFETY: the bytes and their length are passed together, and are copied.
    Cf::owned(unsafe {
        CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as isize, UTF8, 0)
    })
}

/// The text of a `CFString` of at most 255 bytes, empty for none.
pub(crate) fn text(string: Ref) -> String {
    let mut out = [0u8; 256];
    // SAFETY: a null string is not passed on; the size of the buffer goes with it.
    if string.is_null() || unsafe { CFStringGetCString(string, out.as_mut_ptr(), 256, UTF8) } == 0 {
        return String::new();
    }
    let end = out.iter().position(|&b| b == 0).unwrap_or(0);
    String::from_utf8_lossy(&out[..end]).into_owned()
}

/// A copy of `bytes`.
pub(crate) fn data(bytes: &[u8]) -> Option<Cf> {
    // SAFETY: the bytes and their length are passed together, and are copied.
    Cf::owned(unsafe { CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize) })
}

pub(crate) fn growing_data() -> Option<Cf> {
    // SAFETY: the default allocator and no limit.
    Cf::owned(unsafe { CFDataCreateMutable(null(), 0) })
}

pub(crate) fn bytes(data: &Cf) -> Vec<u8> {
    // SAFETY: `data` is a CFData, whose pointer and length stay while it is borrowed.
    unsafe {
        let (start, len) = (CFDataGetBytePtr(data.get()), CFDataGetLength(data.get()));
        if start.is_null() || len <= 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(start, len as usize).to_vec()
    }
}

pub(crate) fn integer(value: i64) -> Option<Cf> {
    // SAFETY: the type named is the type pointed to.
    Cf::owned(unsafe { CFNumberCreate(null(), SINT64, (&raw const value).cast()) })
}

pub(crate) fn float(value: f64) -> Option<Cf> {
    // SAFETY: the type named is the type pointed to.
    Cf::owned(unsafe { CFNumberCreate(null(), FLOAT64, (&raw const value).cast()) })
}

pub(crate) fn dictionary() -> Option<Cf> {
    // SAFETY: the callbacks for CoreFoundation objects, which keep what is put in.
    Cf::owned(unsafe {
        CFDictionaryCreateMutable(
            null(),
            0,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        )
    })
}

pub(crate) fn dictionary_copy(of: Ref) -> Option<Cf> {
    if of.is_null() {
        return dictionary();
    }
    // SAFETY: `of` is a dictionary.
    Cf::owned(unsafe { CFDictionaryCreateMutableCopy(null(), 0, of) })
}

/// The value at `key`, not owned, or null.
pub(crate) fn value(dictionary: &Cf, key: Ref) -> Ref {
    // SAFETY: a dictionary and a key of it.
    unsafe { CFDictionaryGetValue(dictionary.get(), key) }
}

pub(crate) fn number(dictionary: &Cf, key: Ref) -> Option<i64> {
    let found = value(dictionary, key);
    let mut out = 0i64;
    // SAFETY: only asked of a value that is there; these keys hold numbers.
    (!found.is_null() && unsafe { CFNumberGetValue(found, SINT64, (&raw mut out).cast()) } != 0)
        .then_some(out)
}

/// Only for a dictionary made mutable here.
pub(crate) fn set(dictionary: &Cf, key: Ref, value: &Cf) {
    // SAFETY: a mutable dictionary, which keeps its own reference to the value.
    unsafe { CFDictionarySetValue(dictionary.get(), key, value.get()) }
}

pub(crate) fn remove(dictionary: &Cf, key: Ref) {
    // SAFETY: a mutable dictionary.
    unsafe { CFDictionaryRemoveValue(dictionary.get(), key) }
}

/// The texts of a `CFArray` of strings.
#[cfg(test)]
pub(crate) fn strings(array: &Cf) -> Vec<String> {
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayGetCount(array: Ref) -> isize;
        fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    }
    // SAFETY: an array of strings, and indices below its count.
    unsafe {
        (0..CFArrayGetCount(array.get()))
            .map(|i| text(CFArrayGetValueAtIndex(array.get(), i)))
            .collect()
    }
}
