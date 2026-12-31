#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod addons;
pub mod config;
pub mod convert;
pub mod defaults;
pub mod drag;
pub mod editor;
pub mod geometry;
pub mod icon_name;
pub mod keys;
pub mod layout;
pub mod library_names;
pub mod links;
mod old_names;
pub mod picture_icon;
pub mod store;
pub mod text;
pub mod undo;
pub mod upscale;
pub mod validate;
pub mod view;
pub mod wheel_state;
