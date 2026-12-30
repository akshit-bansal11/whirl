//! What the settings window asks of Windows: file dialogs, folders, open programs, the clipboard
//! and things dropped on it.

use std::ffi::c_void;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use whirl_core::config::{Action, Slot};
use whirl_core::text::web_address;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, DVASPECT_CONTENT, FORMATETC,
    IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget,
    IDropTarget_Impl, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    KNOWN_FOLDER_FLAG, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use windows::core::w;
use windows::core::{PWSTR, Ref, implement};

use super::controls::{child, send, text_of};
use super::form::Tile;
use super::look::Look;

/// Takes a string Windows made for us, and frees it.
fn taken(text: PWSTR) -> Option<String> {
    // SAFETY: the string is valid until it is freed, once, here.
    unsafe {
        let owned = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        owned
    }
}

/// The file or folder the user picks, if any. The thread must have COM.
pub fn pick(owner: HWND, folder: bool) -> Option<String> {
    // SAFETY: plain COM calls on a dialog of our own.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut options = dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
        if folder {
            options |= FOS_PICKFOLDERS;
        }
        dialog.SetOptions(options).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        taken(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}

pub fn downloads() -> Option<String> {
    // SAFETY: the id is a constant; the string is freed by `taken`.
    let path = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None) };
    taken(path.ok()?)
}

/// The programs that have a window now, by exe name.
pub fn programs() -> Vec<String> {
    let mut names: Vec<String> = win::windows::list_windows()
        .map(|windows| windows.into_iter().map(|w| w.exe.to_lowercase()).collect())
        .unwrap_or_default();
    names.retain(|name| !name.is_empty() && name != "whirl.exe");
    names.sort_unstable();
    names.dedup();
    names
}

/// The text on the clipboard, by way of an edit control of our own, which knows how to paste.
pub fn clipboard_text(look: &Look, window: HWND) -> String {
    const ES_MULTILINE: u32 = 0x4;
    let Ok(edit) = child(look, window, w!("EDIT"), "", ES_MULTILINE, 0, 0) else {
        return String::new();
    };
    super::controls::show(edit, false);
    // EM_SETLIMITTEXT, then WM_PASTE.
    send(edit, 0xc5, 1 << 20, 0);
    send(edit, 0x302, 0, 0);
    let text = text_of(edit);
    // SAFETY: our own control.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(edit) };
    text
}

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
    std::fs::File::open(path)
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
    if lower.ends_with(".lnk") || lower.ends_with(".exe") {
        return made(Tile::App, stem, dropped);
    }
    made(Tile::Folder, name, dropped)
}

/// What was dropped, and where on the screen.
pub struct Dropped {
    pub items: Vec<String>,
    pub at: POINT,
}

/// The UTF-16 text a drag carries in `format`.
pub(crate) fn dropped_text(data: &IDataObject, format: u16) -> Option<String> {
    let format = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the medium holds global memory with UTF-16 text; it is released once.
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let memory = medium.u.hGlobal;
        let pointer = GlobalLock(memory) as *const u16;
        let text = (!pointer.is_null()).then(|| {
            let all = std::slice::from_raw_parts(pointer, GlobalSize(memory) / 2);
            let end = all.iter().position(|&c| c == 0).unwrap_or(all.len());
            String::from_utf16_lossy(&all[..end])
        });
        let _ = GlobalUnlock(memory);
        ReleaseStgMedium(&mut medium);
        text
    }
}

/// Takes files and links dragged onto the window, and sends them to it as `message`.
#[implement(IDropTarget)]
pub struct Target {
    pub window: isize,
    pub message: u32,
    pub ok: AtomicBool,
}

impl Target {
    fn effect(&self, effect: *mut DROPEFFECT) {
        if effect.is_null() {
            return;
        }
        // SAFETY: OLE passes a valid pointer holding what the source allows.
        unsafe {
            let allowed = (*effect).0;
            // A browser offers a link only to be linked.
            *effect = if !self.ok.load(Ordering::Relaxed) {
                DROPEFFECT_NONE
            } else if allowed & DROPEFFECT_COPY.0 != 0 {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT(allowed & DROPEFFECT_LINK.0)
            };
        }
    }
}

fn items_of(data: Option<&IDataObject>) -> Vec<String> {
    let paths = crate::drop_target::read_paths(data);
    if !paths.is_empty() {
        return paths
            .iter()
            .filter_map(|p| p.to_str().map(str::to_owned))
            .collect();
    }
    // What is not an address is refused again, with the reason, when it is dropped.
    data.and_then(|d| dropped_text(d, CF_UNICODETEXT.0))
        .filter(|t| t.to_lowercase().starts_with("http"))
        .into_iter()
        .collect()
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.ok
            .store(!items_of(data.as_ref()).is_empty(), Ordering::Relaxed);
        self.effect(effect);
        Ok(())
    }

    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.effect(effect);
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let dropped = Dropped {
            items: items_of(data.as_ref()),
            at: POINT { x: at.x, y: at.y },
        };
        self.ok.store(!dropped.items.is_empty(), Ordering::Relaxed);
        self.effect(effect);
        // SAFETY: the window reads `dropped` during the call, on this thread.
        unsafe {
            SendMessageW(
                HWND(self.window as *mut c_void),
                self.message,
                Some(WPARAM(0)),
                Some(LPARAM((&raw const dropped) as isize)),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(dropped: &str) -> Option<(Tile, String, String)> {
        let slot = item_for(dropped)?;
        let whirl_core::config::Body::Action(action) = &slot.body else {
            return None;
        };
        let Action::Open { target } = action else {
            return None;
        };
        Some((Tile::of(action), slot.label, target.clone()))
    }

    #[test]
    fn dropped_things_make_the_fitting_item_with_their_name() {
        let cases = [
            (r"C:\Menu\Paint Studio Pro.lnk", Tile::App, "Paint Stud"),
            (r"C:\Tools\calc.exe", Tile::App, "calc"),
            (r"C:\Docs\notes.txt", Tile::Folder, "notes.txt"),
            ("https://www.example.org/a?b", Tile::Website, "example"),
        ];
        for (dropped, tile, label) in cases {
            let expected = Some((tile, label.to_owned(), dropped.to_owned()));
            assert_eq!(made(dropped), expected, "{dropped}");
        }
        let link = std::env::temp_dir().join(format!("Home page-{}.url", std::process::id()));
        std::fs::write(&link, "[InternetShortcut]\r\nURL=https://example.net/\r\n").expect("write");
        let found = made(link.to_str().expect("path")).expect("item");
        assert_eq!(
            (found.0, found.2.as_str()),
            (Tile::Website, "https://example.net/")
        );
        assert_eq!(made("some words"), None);
    }

    #[test]
    fn a_shortcut_file_cannot_smuggle_anything_in() {
        let file = std::env::temp_dir().join(format!("smuggle-{}.url", std::process::id()));
        let path = file.to_str().expect("path");
        let shortcut = |url: &str| format!("[InternetShortcut]\r\nURL={url}\r\n");
        let long = format!(
            "[InternetShortcut]\r\n{}URL=https://example.net/\r\n",
            ";\r\n".repeat(30_000)
        );
        for text in [
            shortcut("file:///C:/x.exe"),
            shortcut(r"\\server\share"),
            shortcut(r"C:\x.exe"),
            shortcut("calc.exe"),
            shortcut("javascript:alert(1)"),
            shortcut("ms-settings:display"),
            "[Other]\r\nURL=https://example.net/\r\n".to_owned(),
            "URL=https://example.net/\r\n".to_owned(),
            long,
        ] {
            std::fs::write(&file, &text).expect("write");
            assert!(item_for(path).is_none(), "{:.80}", text);
        }
        for good in ["http://example.net/", "https://example.net/a"] {
            std::fs::write(&file, shortcut(good)).expect("write");
            assert!(item_for(path).is_some(), "{good}");
        }
        assert!(item_for("https://user:password@example.net/").is_none());
    }
}
