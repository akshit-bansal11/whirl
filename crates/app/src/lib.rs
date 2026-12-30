//! What the Whirl app does that no system decides. No system is called here: the app of each
//! system hands in what only it can do.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod frame;
/// The file stays in the Windows app's folder: a test of the converter reads it from there.
#[path = "../../../src-tauri/src/icons.rs"]
pub mod icons;
pub mod library_icons;
pub mod motion;
pub mod svg;
