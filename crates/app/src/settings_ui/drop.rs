//! What is dropped on the window, and a file taken for an icon. All of it comes from outside: it
//! is named or copied, never started, and what it may be is checked here for every system.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use whirl_core::config::{Action, Slot};
use whirl_core::editor::{Dest, Spot};
use whirl_core::text::web_address;

use super::form::{BAD_ADDRESS, Model, Tile};
use super::words;

/// A name that fits a label.
fn short(name: &str) -> String {
    let short: String = name.trim().chars().take(10).collect();
    short.trim_end().to_owned()
}

/// How much of a `.url` file is read.
const SHORTCUT_BYTES: u64 = 64 * 1024;

/// The address a `.url` file points to, from its own section only.
fn address_in(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    open(path)
        .ok()?
        .take(SHORTCUT_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let file = String::from_utf8_lossy(&bytes);
    let mut ours = false;
    for line in file.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.starts_with('[') {
            ours = line.eq_ignore_ascii_case("[InternetShortcut]");
        } else if ours && let Some(address) = line.strip_prefix("URL=") {
            return web_address(address);
        }
    }
    None
}

/// The item a dropped file, folder, program, shortcut or link makes. Nothing is started: a
/// program or shortcut is only named in the item.
pub fn item_for(dropped: &str) -> Option<Slot> {
    let lower = dropped.to_lowercase();
    let made = |tile: Tile, label: &str, target: &str| {
        let mut slot = tile.slot();
        slot.label = short(label);
        if slot.label.is_empty() {
            slot.label = tile.name().chars().take(10).collect();
        }
        slot.body = whirl_core::config::Body::Action(Action::Open {
            target: target.to_owned(),
        });
        Some(slot)
    };
    let host = |url: &str| {
        let rest = url.split_once("//").map_or(url, |(_, rest)| rest);
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        host.trim_start_matches("www.")
            .split('.')
            .next()
            .unwrap_or(host)
            .to_owned()
    };
    if lower.starts_with("http://") || lower.starts_with("https://") {
        // A browser may add the page's title on a second line.
        let url = web_address(dropped.lines().next()?)?;
        return made(Tile::Website, &host(&url), &url);
    }
    let path = Path::new(dropped);
    if !path.is_absolute() {
        return None;
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or(dropped);
    if lower.ends_with(".url") {
        return made(Tile::Website, stem, &address_in(path)?);
    }
    if words::is_app(&lower) {
        return made(Tile::App, stem, dropped);
    }
    made(Tile::Folder, name, dropped)
}

/// Whether text that is dragged may be taken: what is not an address is refused again, with the
/// reason, when it is dropped.
pub fn is_link_text(text: &str) -> bool {
    text.to_lowercase().starts_with("http")
}

/// Puts the items the dropped things make on the wheel, from `to` on, and says so if one of them
/// makes none.
pub fn drop_items(model: &mut Model, dropped: &[String], to: Dest) {
    let items: Vec<_> = dropped.iter().filter_map(|i| item_for(i)).collect();
    let mut to = to;
    let refused = items.len() < dropped.len();
    for item in items {
        let id = item.id.clone();
        model.add_item(item, to);
        // No room: the reason is on screen.
        if model.face().is_none_or(|face| face.id != id) {
            break;
        }
        // The next one goes after it.
        to = Dest::Before(model.sel.at(model.sel.index() + 1));
    }
    if refused {
        model.message = Some(BAD_ADDRESS.to_owned());
    }
}

/// The most of a file that is taken for an icon.
const ICON_BYTES: u64 = 8 * 1024 * 1024;

/// Whether an icon file is read as SVG and not as a picture.
pub fn is_svg(path: &Path) -> bool {
    path.to_string_lossy().to_lowercase().ends_with(".svg")
}

/// The bytes of a file picked or dropped as an icon.
pub fn read_icon(path: &Path) -> Result<Vec<u8>, String> {
    let unread = |_| "The file could not be read.".to_owned();
    let mut bytes = Vec::new();
    open(path)
        .map_err(unread)?
        .take(ICON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    if bytes.len() as u64 > ICON_BYTES {
        return Err("The file is over 8 MB.".to_owned());
    }
    Ok(bytes)
}

/// Opens a file to read. Off Windows only a plain file is opened: a pipe would be waited for
/// without end.
fn open(path: &Path) -> std::io::Result<File> {
    #[cfg(unix)]
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    File::open(path)
}

#[cfg(test)]
mod tests;
