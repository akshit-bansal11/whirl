//! The open wheel of the app, for the website's demo: `whirl_app::view::View` fed by a page and
//! painted by `whirl_render` into memory. What the app asks of the system (timers, closing,
//! running an item) is answered here. Nothing is ever run, and no file is read.

#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

mod ffi;
mod wheel;

pub use wheel::{Kind, Wheel};
