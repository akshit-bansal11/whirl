#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

fn main() {
    whirl_lib::run()
}
