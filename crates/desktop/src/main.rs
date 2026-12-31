//! Whirl for the systems other than Windows: macOS, and Linux with X11.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

// The settings of both systems, which only the run that drives the app uses until it has a window.
#[cfg(all(unix, feature = "e2e"))]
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
