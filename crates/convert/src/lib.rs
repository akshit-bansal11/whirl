//! Whirl's built-in converter. Each family of formats is a module; this file holds only the table
//! of families. `whirl-convert.exe` is the command line of this library.

pub mod addon;
pub mod contract;
#[cfg(unix)]
mod curl;
pub mod docs;
pub mod icon;
pub mod item_icon;
pub mod media;
pub mod more;
mod net;
pub mod pdf;
pub mod picture;
mod run;
#[cfg(test)]
mod testing;
mod turns;

#[cfg(target_os = "macos")]
mod cf;

pub use contract::{
    Choice, Ctx, Error, Input, Job, Kind, LIMITS, Limits, Offer, Setting, Settings,
};
pub use run::{menu, menu_for, run, settings_from, settings_list};

/// One family of formats.
pub struct Family {
    /// What it can do with all of these inputs together, best first. Nothing if it cannot read
    /// every one of them. Must not open a file.
    pub offers: fn(&[Kind], usize) -> Vec<Offer>,
    /// Does one of its offers, writing only inside `ctx.out`.
    pub run: fn(&Job, &Ctx) -> Result<Vec<std::path::PathBuf>, Error>,
    /// The options of the Settings tab that this family really reads.
    pub settings: &'static [Setting],
}

pub const FAMILIES: &[Family] = &[
    picture::FAMILY,
    pdf::FAMILY,
    media::FAMILY,
    docs::FAMILY,
    more::FAMILY,
];
