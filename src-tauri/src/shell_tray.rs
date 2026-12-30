//! The tray icon and its menu, through `Shell_NotifyIconW` version 4. A left click opens the
//! wheel. What the menu shows is kept in statics, so any thread may set it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MF_GRAYED, MF_STRING, PostMessageW, SM_CXSMICON,
    SM_CYSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, WM_APP, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

use crate::shell_window;

/// The message the icon sends to the shell window.
pub const CALLBACK: u32 = WM_APP + 1;
pub const ID: u32 = 1;
const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";

/// What the icon and its menu ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Open,
    /// The global shortcut, apart from the other ways to open: its keys may still be held.
    Hotkey,
    Settings,
    Cancel,
    Undo,
    Licences,
    Quit,
}

static CONVERTING: AtomicBool = AtomicBool::new(false);
static UNDO: AtomicBool = AtomicBool::new(false);
static TOOLTIP: Mutex<String> = Mutex::new(String::new());
static ICON: AtomicIsize = AtomicIsize::new(0);

pub fn set_converting(converting: bool) {
    CONVERTING.store(converting, Ordering::SeqCst);
}

pub fn converting() -> bool {
    CONVERTING.load(Ordering::SeqCst)
}

pub fn set_undo(available: bool) {
    UNDO.store(available, Ordering::SeqCst);
}

pub fn set_tooltip(text: &str) {
    text.clone_into(&mut TOOLTIP.lock().unwrap_or_else(PoisonError::into_inner));
    if let Some(window) = shell_window::handle() {
        let mut data = data(window);
        data.uFlags = NIF_TIP | NIF_SHOWTIP;
        fill_tip(&mut data);
        // SAFETY: `data` is complete and lives through the call.
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            tracing::warn!("tooltip failed");
        }
    }
}

/// The notices file installed next to the exe, if it is there.
pub fn notices() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(NOTICES);
    path.is_file().then_some(path)
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ID,
        ..Default::default()
    }
}

fn fill_tip(data: &mut NOTIFYICONDATAW) {
    let text = TOOLTIP.lock().unwrap_or_else(PoisonError::into_inner);
    let text = if text.is_empty() {
        "Whirl"
    } else {
        text.as_str()
    };
    // The last unit stays zero.
    let room = data.szTip.len() - 1;
    for (to, from) in data.szTip[..room].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

/// The program icon in the size the taskbar's scaling asks for.
fn icon(window: HWND) -> HICON {
    // SAFETY: plain calls; resource 1 is the icon of `app.rc`, and the handle is destroyed below.
    unsafe {
        let dpi = GetDpiForWindow(window);
        let loaded = GetModuleHandleW(None).ok().and_then(|module| {
            LoadImageW(
                Some(module.into()),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                GetSystemMetricsForDpi(SM_CXSMICON, dpi),
                GetSystemMetricsForDpi(SM_CYSMICON, dpi),
                LR_DEFAULTCOLOR,
            )
            .ok()
        });
        match loaded {
            Some(handle) => HICON(handle.0),
            // A shared icon, which is never destroyed.
            None => LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        }
    }
}

/// Adds the icon, or renews it: after Explorer restarts, or a change of scaling.
pub fn show(window: HWND) -> bool {
    let fresh = icon(window);
    let mut data = data(window);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = fresh;
    fill_tip(&mut data);
    // SAFETY: `data` is complete and lives through the calls.
    let shown = unsafe {
        if Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
            true
        } else if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        } else {
            false
        }
    };
    destroy(ICON.swap(fresh.0 as isize, Ordering::SeqCst));
    if !shown {
        // Explorer may not be up yet; `TaskbarCreated` brings another chance.
        tracing::warn!("tray icon not added");
    }
    shown
}

fn destroy(icon: isize) {
    if icon != 0 {
        // SAFETY: a handle `icon` returned. Destroying a shared one fails and does nothing.
        let _ = unsafe { DestroyIcon(HICON(icon as *mut _)) };
    }
}

pub fn remove(window: HWND) {
    // SAFETY: `data` lives through the call.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window)) };
    destroy(ICON.swap(0, Ordering::SeqCst));
}

/// The menu from top to bottom: what each line does, its text, and whether it can be chosen.
fn items(converting: bool, undo: bool, licences: bool) -> [(Command, &'static str, bool); 6] {
    [
        (Command::Open, "Open wheel", true),
        (Command::Settings, "Settings", true),
        (Command::Cancel, "Cancel conversion", converting),
        (Command::Undo, "Undo last conversion", undo),
        (Command::Licences, "Licences", licences),
        (Command::Quit, "Quit", true),
    ]
}

/// Shows the menu at `(x, y)` and waits for a choice.
fn menu(window: HWND, x: i32, y: i32) -> Option<Command> {
    let items = items(
        converting(),
        UNDO.load(Ordering::SeqCst),
        notices().is_some(),
    );
    // SAFETY: the menu is created, used and destroyed here, on the window's thread.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (index, (_, text, enabled)) in items.iter().enumerate() {
            let flags = if *enabled {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            if let Err(e) = AppendMenuW(menu, flags, index + 1, &HSTRING::from(*text)) {
                tracing::warn!("tray item failed: {e}");
            }
        }
        // Without this the menu stays open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenuEx(menu, flags.0, x, y, window, None).0;
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        items
            .get(usize::try_from(chosen).ok()?.checked_sub(1)?)
            .map(|i| i.0)
    }
}

/// What a message from the icon asks for.
pub fn on_callback(window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<Command> {
    const NIN_SELECT: u32 = windows::Win32::UI::Shell::NIN_SELECT;
    const NIN_KEYSELECT: u32 = NIN_SELECT | windows::Win32::UI::Shell::NINF_KEY;
    const MENU: u32 = windows::Win32::UI::WindowsAndMessaging::WM_CONTEXTMENU;
    // Version 4 puts the event in the low word of `lparam` and the anchor in `wparam`.
    match (lparam.0 & 0xFFFF) as u32 {
        NIN_SELECT | NIN_KEYSELECT => Some(Command::Open),
        MENU => {
            let at = POINT {
                x: i32::from((wparam.0 & 0xFFFF) as u16 as i16),
                y: i32::from(((wparam.0 >> 16) & 0xFFFF) as u16 as i16),
            };
            menu(window, at.x, at.y)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_keeps_its_wording_and_greys_what_cannot_be_done() {
        let idle: Vec<_> = items(false, false, true).map(|i| (i.1, i.2)).into();
        assert_eq!(
            idle,
            [
                ("Open wheel", true),
                ("Settings", true),
                ("Cancel conversion", false),
                ("Undo last conversion", false),
                ("Licences", true),
                ("Quit", true),
            ]
        );
        let busy = items(true, true, false);
        assert!(busy[2].2 && busy[3].2 && !busy[4].2);
    }
}
