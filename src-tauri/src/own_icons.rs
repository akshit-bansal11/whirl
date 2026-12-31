//! A person's own icons: `whirl-convert icon` turns what they give into filled paths, which are
//! kept in `%APPDATA%\Whirl\icons`. A slot names one as `own:<16 hex digits>`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

pub(crate) use whirl_app::own_icon::{Icon, load};
use whirl_app::own_icon::{file, parse};
use whirl_core::config::{Body, Config};
use whirl_core::icon_name::{self, IconName};
use whirl_core::store;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

use crate::{converter, data_dir, shell};

const PREFIX: &str = "own:";
const MAX_IN: usize = 1 << 20;
/// The whole import, the reading of the PC's fonts included.
const LIMIT: Duration = Duration::from_secs(20);
/// The drawing itself, once the fonts are read.
const DRAW_LIMIT: Duration = Duration::from_secs(5);
const TOO_LARGE: &str = "This SVG is too large or complicated for an icon";
const FAILED: &str = "The icon could not be added";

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

/// FNV-1a: the same name for the same content, in every version.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The helper's own sentence, if it gave one, cut to what a note can show.
fn sentence(errors: &[u8]) -> String {
    let said = serde_json::from_slice::<serde_json::Value>(errors.trim_ascii()).ok();
    said.as_ref()
        .and_then(|v| v["message"].as_str())
        .map_or_else(|| FAILED.to_string(), |s| s.chars().take(200).collect())
}

/// Writes `json` as `path`: all of it or nothing. The name stands for the content, so a file that
/// is there with other content is not replaced.
fn store_file(path: &Path, json: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    match fs::read(path) {
        Ok(there) if there == json => return Ok(()),
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{next}.tmp", std::process::id()));
    let written = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(json)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn import_with(helper: &Path, dir: &Path, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_IN {
        return Err(TOO_LARGE.to_string());
    }
    let failed = || FAILED.to_string();
    // No answer in time is what a drawing without end looks like.
    let (out, errors) = converter::feed(helper, "icon", bytes.to_vec(), LIMIT, DRAW_LIMIT)
        .ok_or_else(|| TOO_LARGE.to_string())?;
    let json = out.trim_ascii();
    if parse(json).is_none() {
        return Err(sentence(&errors));
    }
    let name = format!("{PREFIX}{:016x}", hash(json));
    let path = file(dir, &name).ok_or_else(failed)?;
    fs::create_dir_all(dir)
        .and_then(|()| store_file(&path, json))
        .map_err(|_| failed())?;
    Ok(name)
}

/// Adds the SVG in `bytes`, a file's content or pasted text, and returns the name for a slot's
/// `icon`. The error is one sentence to show. It waits for the helper: not for a UI thread.
pub fn import(bytes: &[u8]) -> Result<String, String> {
    let helper = converter::find().ok_or(converter::MISSING)?;
    let dir = folder().ok_or(FAILED)?;
    import_with(&helper, &dir, bytes)
}

fn list_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.ok()?.file_name();
            let name = format!("{PREFIX}{}", file_name.to_str()?.strip_suffix(".json")?);
            file(dir, &name).map(|_| name)
        })
        .collect();
    names.sort();
    names
}

/// The names of the stored icons.
pub fn list() -> Vec<String> {
    folder().map_or_else(Vec::new, |dir| list_in(&dir))
}

/// Whether a slot of `config` shows the icon `name`.
pub fn used(config: &Config, name: &str) -> bool {
    config
        .sets
        .iter()
        .chain([&config.text])
        .chain(config.apps.iter().map(|app| &app.set))
        .flat_map(|set| set.slots.iter().flatten())
        .any(|slot| {
            slot.icon == name
                || matches!(&slot.body, Body::Ring(children) if children.iter().any(|c| c.icon == name))
        })
}

/// Refuses unless the saved settings in `data` can be read and neither they nor `editing`, the
/// settings being changed, show `name`. Writes nothing.
fn unused(data: &Path, editing: &Config, name: &str) -> Result<(), String> {
    let saved =
        store::read_existing(data).ok_or("The settings cannot be read, so the icon is kept")?;
    if used(&saved, name) || used(editing, name) {
        return Err("A slot still uses this icon".to_string());
    }
    Ok(())
}

/// Sends the icon `name` to the Recycle Bin, unless a slot of the saved settings or of `editing`
/// shows it.
pub fn remove(name: &str, editing: &Config) -> Result<(), String> {
    let data = data_dir().ok_or("No settings folder")?;
    let path = folder()
        .and_then(|dir| file(&dir, name))
        .ok_or("No such icon")?;
    unused(&data, editing, name)?;
    match shell::recycle(std::slice::from_ref(&path))? {
        0 if !path.exists() => Ok(()),
        _ => Err("The icon could not be removed".to_string()),
    }
}

#[cfg(test)]
mod tests;
