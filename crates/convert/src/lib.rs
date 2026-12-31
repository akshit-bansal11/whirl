//! Whirl's built-in converter. Each family of formats is a module; this file holds only the table
//! of families. `whirl-convert.exe` is the command line of this library.

#[cfg(windows)]
pub mod addon;

/// Downloading add-ons is not on this system yet.
#[cfg(not(windows))]
pub mod addon {
    use std::path::Path;

    use whirl_core::addons::AddOn;

    use crate::Error;
    use crate::contract::not_here;

    pub enum Trust {
        Real,
    }

    pub fn get(
        _: &[AddOn],
        _: &str,
        _: &Path,
        _: Trust,
        _: &mut dyn FnMut(u64, u64),
    ) -> Result<(), Error> {
        Err(not_here())
    }

    pub fn check(_: &[AddOn], _: &str, _: &Path) -> Result<(), Error> {
        Err(not_here())
    }
}
pub mod contract;
pub mod docs;
pub mod icon;
#[cfg(any(windows, target_os = "macos"))]
pub mod item_icon;

/// The icons of apps and websites are not made by this program on this system.
#[cfg(not(any(windows, target_os = "macos")))]
pub mod item_icon {
    use std::io::BufRead;

    use crate::Error;
    use crate::contract::not_here;

    pub fn run(_: impl BufRead) -> Result<Vec<u8>, Error> {
        Err(not_here())
    }
}
pub mod media;
pub mod more;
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
