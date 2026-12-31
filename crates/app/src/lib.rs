//! What the Whirl app does that no system decides. No system is called here: the app of each
//! system hands in what only it can do.

#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod addons;
pub mod auto_icons;
pub mod converter;
pub mod drag;
pub mod escape;
pub mod frame;
pub mod icons;
pub mod library_icons;
pub mod logfile;
pub mod look;
pub mod motion;
pub mod own_icons;
pub mod places;
pub mod quick;
pub mod run;
pub mod session;
pub mod settings;
pub mod settings_ui;
pub mod svg;
#[cfg(test)]
mod testing;
pub mod video;
pub mod view;
