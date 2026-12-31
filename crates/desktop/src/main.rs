//! Whirl for the systems other than Windows: macOS, and Linux with X11.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

// The settings of both systems. Linux has no window yet: there only the run that drives the app
// uses them.
#[cfg(any(target_os = "macos", all(target_os = "linux", feature = "e2e")))]
mod icons;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(unix)]
mod single;

fn main() {
    #[cfg(target_os = "linux")]
    linux::run();
    #[cfg(target_os = "macos")]
    mac::run();
}
