//! Tray icon with "Open wheel", "Settings", "Cancel conversion", "Undo last conversion",
//! "Licences" and "Quit".

use std::path::{Path, PathBuf};

use index_apps::com::ComGuard;
use index_apps::launch::open_path;
use tauri::Wry;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

use crate::{settings, settings_ui, wheel};

const ID: &str = "main";
const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";

/// The notices file installed next to the exe, if it is there.
fn notices() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(NOTICES);
    path.is_file().then_some(path)
}

/// Off the main thread, because opening blocks.
fn show(path: &Path) {
    let path = path.to_owned();
    std::thread::spawn(move || {
        // The errors hold the path, so only the fact is logged.
        let opened = ComGuard::new().is_ok_and(|_com| open_path(&path).is_ok());
        if !opened {
            tracing::warn!("licences did not open");
        }
    });
}

/// The items that are only enabled at times.
struct Items {
    cancel: MenuItem<Wry>,
    undo: MenuItem<Wry>,
}

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open wheel", true, None::<&str>)?;
    let prefs = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let cancel = MenuItem::with_id(app, "cancel", "Cancel conversion", false, None::<&str>)?;
    let undo = MenuItem::with_id(app, "undo", "Undo last conversion", false, None::<&str>)?;
    let notices = notices();
    let licences = MenuItem::with_id(app, "licences", "Licences", notices.is_some(), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &prefs, &cancel, &undo, &licences, &quit])?;
    app.manage(Items { cancel, undo });
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("Whirl")
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => wheel::open(app),
            "settings" => settings::open(app),
            "cancel" => wheel::converting::cancel(app),
            "undo" => wheel::converting::undo(app),
            "licences" => {
                if let Some(path) = &notices {
                    show(path);
                }
            }
            "quit" => {
                // Off this thread: a last save may need it for the shortcut.
                let app = app.clone();
                std::thread::spawn(move || {
                    // Not while there is an edit the person still wants to fix.
                    if settings_ui::close() {
                        wheel::converting::quit(&app);
                    }
                });
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn set_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(ID)
        && let Err(e) = tray.set_tooltip(Some(text))
    {
        tracing::warn!("tooltip failed: {e}");
    }
}

fn enable(item: &MenuItem<Wry>, enabled: bool) {
    if let Err(e) = item.set_enabled(enabled) {
        tracing::warn!("tray item failed: {e}");
    }
}

pub fn set_converting(app: &AppHandle, converting: bool) {
    if let Some(items) = app.try_state::<Items>() {
        enable(&items.cancel, converting);
    }
}

pub fn set_undo(app: &AppHandle, available: bool) {
    if let Some(items) = app.try_state::<Items>() {
        enable(&items.undo, available);
    }
}
