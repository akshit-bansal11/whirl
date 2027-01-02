//! The Windows side of a dragged link: where `yt-dlp.exe` is, what it may search for programs,
//! and the mark a download gets. The rest is `whirl_app::video`.

use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::AtomicBool;

use whirl_app::video as app;
pub use whirl_app::video::{Tools, Unready, sweep_asks};
use whirl_core::addons::{ADDONS, VIDEO, present};
#[cfg(test)]
use whirl_core::links::{Listing, Plan};

#[cfg(test)]
use crate::converter::Outcome;
use crate::converter::{self, Windows};

impl app::Downloader for Windows {
    fn programs(&self) -> PathBuf {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:/Windows".into());
        PathBuf::from(windows).join("System32")
    }

    /// Drives without streams cannot hold the mark.
    fn mark_downloaded(&self, file: &Path) {
        let mut mark = file.as_os_str().to_owned();
        mark.push(":Zone.Identifier");
        let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}

/// The tools, checked and held. Reads their files the first time: not for a window's thread.
pub fn tools() -> Result<Tools, Unready> {
    let folder = crate::addons::folder().ok_or(Unready::Missing)?;
    if present(&folder, ADDONS, VIDEO).is_none() {
        return Err(Unready::Missing);
    }
    let held = crate::addons::hold(VIDEO).map_err(Unready::Why)?;
    let media = converter::find()
        .map(|exe| exe.with_file_name("whirl-media.exe"))
        .filter(|exe| exe.is_file())
        .ok_or_else(|| Unready::Why(converter::MISSING.to_owned()))?;
    Ok(Tools {
        ytdlp: held.dir.join("yt-dlp.exe"),
        qjs: held.dir.join("qjs.exe"),
        media,
        silent: app::SILENT,
        held: Some(held),
    })
}

#[cfg(test)]
/// What the link offers. The error is a sentence for the wheel.
pub(crate) fn ask(tools: &Tools, url: &str, cancelled: &AtomicBool) -> Result<Listing, String> {
    app::ask(&Windows, tools, url, cancelled)
}

#[cfg(test)]
/// Downloads what `plan` says into `dest`, never over a file that is there. Whatever happens, no
/// half file stays.
pub(crate) fn fetch(
    tools: &Tools,
    url: &str,
    title: &str,
    plan: &Plan,
    dest: &Path,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(f64, String),
) -> Outcome {
    let wish = app::Wish {
        url,
        title,
        plan,
        dest,
    };
    app::fetch(&Windows, tools, &wish, cancelled, on)
}

#[cfg(test)]
mod tests;
