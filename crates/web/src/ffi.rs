//! What `site/wheel.js` calls. A wheel is a number from 1; memory passes as pointer and length.
//! The only `unsafe` of the crate: the exported names, and reading what the page wrote.

use std::cell::RefCell;
use std::time::Instant;

use crate::wheel::{Kind, Wheel};

struct Held {
    wheel: Wheel,
    /// The last state handed out, which the page reads after the call.
    state: String,
}

thread_local! {
    static WHEELS: RefCell<Vec<Option<Held>>> = const { RefCell::new(Vec::new()) };
}

fn with<T>(handle: u32, then: impl FnOnce(&mut Held) -> T) -> Option<T> {
    WHEELS.with_borrow_mut(|all| {
        let at = (handle as usize).checked_sub(1)?;
        all.get_mut(at)?.as_mut().map(then)
    })
}

/// # Safety
/// `ptr` and `len` are a block of [`whirl_alloc`] that has not been freed, or `len` is 0.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: the caller's promise.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// `len` zeroed bytes for the page to write to.
// SAFETY: the name is the crate's own, so no other symbol has it. The same for each export.
#[unsafe(no_mangle)]
pub extern "C" fn whirl_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` came from `whirl_alloc(len)` and is freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn whirl_free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller's promise: the same boxed slice.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// A new wheel: `kind` 1 is the files wheel. The fonts are copied.
///
/// # Safety
/// Each pointer and length is a live block of [`whirl_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn whirl_new(
    kind: u32,
    regular: *const u8,
    regular_len: usize,
    semibold: *const u8,
    semibold_len: usize,
) -> u32 {
    // SAFETY: the caller's promise.
    let (regular, semibold) =
        unsafe { (bytes(regular, regular_len), bytes(semibold, semibold_len)) };
    let kind = if kind == 1 {
        Kind::Files
    } else {
        Kind::Everyday
    };
    let wheel = Wheel::new(kind, regular.to_vec(), semibold.to_vec(), Instant::now());
    let held = Held {
        wheel,
        state: String::new(),
    };
    WHEELS.with_borrow_mut(|all| {
        let at = all.iter().position(Option::is_none).unwrap_or_else(|| {
            all.push(None);
            all.len() - 1
        });
        all[at] = Some(held);
        at as u32 + 1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn whirl_destroy(handle: u32) {
    WHEELS.with_borrow_mut(|all| {
        if let Some(slot) = (handle as usize)
            .checked_sub(1)
            .and_then(|at| all.get_mut(at))
        {
            *slot = None;
        }
    });
}

/// One command as JSON. 1 when the wheel took it.
///
/// # Safety
/// `ptr` and `len` are a live block of [`whirl_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn whirl_send(handle: u32, ptr: *const u8, len: usize) -> u32 {
    // SAFETY: the caller's promise.
    let text = unsafe { bytes(ptr, len) };
    let Ok(command) = serde_json::from_slice::<serde_json::Value>(text) else {
        return 0;
    };
    let taken = with(handle, |held| held.wheel.command(&command, Instant::now()));
    u32::from(taken == Some(true))
}

/// Carries out what is due. The milliseconds until it wants to be called again, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn whirl_tick(handle: u32) -> i32 {
    with(handle, |held| held.wheel.tick(Instant::now()))
        .flatten()
        .map_or(-1, |wait| {
            i32::try_from(wait.as_micros().div_ceil(1000)).unwrap_or(i32::MAX)
        })
}

/// The picture, `size * size * 4` bytes of RGBA, good until the next call. Null when nothing
/// changed.
#[unsafe(no_mangle)]
pub extern "C" fn whirl_draw(handle: u32, size: u32) -> *const u8 {
    with(handle, |held| held.wheel.draw(size, Instant::now()).map(<[u8]>::as_ptr))
        .flatten()
        .unwrap_or(std::ptr::null())
}

/// The state as JSON, [`whirl_state_len`] bytes, good until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn whirl_state(handle: u32) -> *const u8 {
    with(handle, |held| {
        held.state = held.wheel.state();
        held.state.as_ptr()
    })
    .unwrap_or(std::ptr::null())
}

#[unsafe(no_mangle)]
pub extern "C" fn whirl_state_len(handle: u32) -> usize {
    with(handle, |held| held.state.len()).unwrap_or(0)
}
