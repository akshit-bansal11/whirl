//! The Windows side of a person's own icons, kept in `%APPDATA%\Whirl\icons`, and whether
//! Windows is in a contrast theme. The rest is `whirl_app::own_icons`.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use whirl_app::own_icons as app;
pub use whirl_app::own_icons::{Icon, Part, load, used};
use whirl_core::config::Config;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

use crate::converter::{self, Windows};
use crate::{data_dir, shell};

/// Whether Windows is in a contrast theme.
pub(crate) fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the call fills the struct, whose size it is told.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Where the icons are.
pub(crate) fn folder() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("icons"))
}

#[cfg(test)]
fn import_with(helper: &Path, dir: &Path, bytes: &[u8]) -> Result<String, String> {
    app::import(&Windows, helper, dir, bytes)
}

/// Adds the SVG in `bytes`, a file's content or pasted text, and returns the name for a slot's
/// `icon`. The error is one sentence to show. It waits for the helper: not for a UI thread.
pub fn import(bytes: &[u8]) -> Result<String, String> {
    let helper = converter::find().ok_or(converter::MISSING)?;
    let dir = folder().ok_or(app::FAILED)?;
    app::import(&Windows, &helper, &dir, bytes)
}

/// The names of the stored icons.
pub fn list() -> Vec<String> {
    folder().map_or_else(Vec::new, |dir| app::list(&dir))
}

/// Sends the icon `name` to the Recycle Bin, unless a slot of the saved settings or of `editing`
/// shows it.
pub fn remove(name: &str, editing: &Config) -> Result<(), String> {
    let data = data_dir().ok_or("No settings folder")?;
    let dir = folder().ok_or("No such icon")?;
    app::remove(&data, &dir, editing, name, shell::recycle)
}

#[cfg(test)]
mod tests;
