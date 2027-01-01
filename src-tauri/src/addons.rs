//! The Windows side of the add-ons: where they are kept, and the job each download and check
//! runs in. The rest is `whirl_app::addons`.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use whirl_app::addons as app;
pub use whirl_app::addons::{
    CANCELLED, Change, Held, IN_USE, claim_change, claim_use, fault, forget, forget_fault,
};
use whirl_core::addons::ADDONS;

use crate::converter::{self, Windows};

/// `%LOCALAPPDATA%\Whirl\addons`. The uninstaller removes it.
pub fn folder() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Whirl").join("addons"))
}

/// What a feature calls before it runs a tool: see `whirl_app::addons::hold`.
pub fn hold(id: &str) -> Result<Held, String> {
    app::hold(ADDONS, id, installed)
}

/// Where the add-on `id` is, or why it cannot be used. It reads files: not for a window's
/// thread.
pub fn installed(id: &str) -> Result<PathBuf, String> {
    let exe = converter::find().ok_or(converter::MISSING)?;
    let dir = folder().ok_or(app::NOT_THERE)?;
    app::installed(&Windows, &exe, &dir, ADDONS, id)
}

pub(crate) fn download(
    exe: &Path,
    dir: &Path,
    id: &str,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    app::download(&Windows, exe, dir, id, cancelled, on)
}
