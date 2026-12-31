//! What the Whirl app does that no system decides. No system is called here: the app of each
//! system hands in what only it can do.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod converter;
pub mod drag;
pub mod escape;
pub mod frame;
pub mod icons;
pub mod library_icons;
pub mod motion;
pub mod quick;
pub mod session;
pub mod svg;
pub mod view;
