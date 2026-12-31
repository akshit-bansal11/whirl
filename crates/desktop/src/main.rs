//! Whirl for the systems other than Windows: macOS, and Linux with X11.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
// The macOS app is to use it too; until then its tests run there.
#[cfg(any(target_os = "linux", all(test, unix)))]
mod single;

fn main() {
    #[cfg(target_os = "linux")]
    linux::run();
    #[cfg(target_os = "macos")]
    mac::run();
}
