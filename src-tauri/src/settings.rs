//! The settings window and its commands. These are the only commands that write the config, so
//! each one checks the calling window itself, on top of the capability file.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use whirl_core::config::Config;
use whirl_core::defaults::defaults;
use whirl_core::store;
use whirl_core::validate::validate;

use crate::wheel::{self, AppState};
use crate::{autostart, data_dir, filee, hotkey};

pub const LABEL: &str = "settings";
/// How long the page has to write a pending edit before the window goes anyway.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);
/// Counts the windows built, so that a late timer leaves a newer one alone.
static BUILT: AtomicU32 = AtomicU32::new(0);

/// Held while the file and the memory copy change, so two saves cannot interleave. It holds the
/// file as the page last saw it.
static WRITING: Mutex<Option<Option<Vec<u8>>>> = Mutex::new(None);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    config: Config,
    problem: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppChoice {
    name: String,
    target: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileeStatus {
    path: Option<String>,
    version: Option<String>,
}

/// Shows the settings window, creating it when there is none.
pub fn open(app: &AppHandle) {
    let app = app.clone();
    // Creating a window from an event handler on the main thread deadlocks WebView2.
    std::thread::spawn(move || {
        if let Err(e) = show(&app) {
            tracing::warn!("settings failed: {e}");
        }
    });
}

fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        return app.emit_to(LABEL, "settings://focus", ());
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("settings.html".into()))
        .title("Whirl settings")
        .inner_size(960.0, 640.0)
        .min_inner_size(760.0, 520.0)
        .center()
        // The page reorders slots with HTML drag and drop.
        .disable_drag_drop_handler();
    // WebView2 refuses a second window whose arguments differ from the first one's.
    #[cfg(feature = "e2e")]
    let builder = builder.additional_browser_args(crate::E2E_ARGS);
    builder.build()?;
    BUILT.fetch_add(1, Ordering::SeqCst);
    tracing::info!("settings open");
    Ok(())
}

fn destroy(window: &WebviewWindow) {
    if let Err(e) = window.destroy() {
        tracing::warn!("settings did not close: {e}");
    }
}

/// The window was asked to close: the page first gets a moment to write what is pending.
pub fn close_requested(app: &AppHandle) {
    let app = app.clone();
    let asked = BUILT.load(Ordering::SeqCst);
    if let Err(e) = app.emit_to(LABEL, "settings://close", ()) {
        tracing::warn!("emit failed: {e}");
    }
    std::thread::spawn(move || {
        std::thread::sleep(FLUSH_LIMIT);
        if BUILT.load(Ordering::SeqCst) == asked
            && let Some(window) = app.get_webview_window(LABEL)
        {
            destroy(&window);
        }
    });
}

/// The page has written what it had.
#[tauri::command]
pub fn close_settings(window: WebviewWindow) -> Result<(), String> {
    only_settings(&window)?;
    destroy(&window);
    Ok(())
}

fn only_settings(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == LABEL {
        Ok(())
    } else {
        Err("Not allowed from this window".to_owned())
    }
}

/// Reads the file again, so a hand edit shows up.
#[tauri::command]
pub fn get_config(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ConfigView, String> {
    only_settings(&window)?;
    let mut seen = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = data_dir().ok_or("No settings folder")?;
    let loaded = store::load(&dir);
    *seen = store::snapshot(&dir).ok();
    let wanted = &loaded.config.hotkey;
    let old = hotkey::registered();
    // A hand-edited shortcut takes over only when it can be registered.
    if old.as_ref() != Some(wanted)
        && hotkey::claim(&app, wanted) == Ok(true)
        && let Some(old) = &old
    {
        hotkey::release(&app, old);
    }
    let mut problem = loaded.problem;
    if hotkey::registered().is_none() {
        let text = format!("The shortcut {wanted} could not be registered. Pick another.");
        problem = Some(problem.map_or(text.clone(), |first| format!("{first} {text}")));
    }
    *state.config() = loaded.config.clone();
    Ok(ConfigView {
        config: loaded.config,
        problem,
    })
}

/// Validates, registers a changed shortcut while the old one still works, writes, then swaps.
#[tauri::command]
pub fn save_config(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> Result<(), Vec<String>> {
    only_settings(&window).map_err(|e| vec![e])?;
    let mut seen = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    validate(&config)?;
    let dir = data_dir().ok_or_else(|| vec!["No settings folder".to_owned()])?;
    let old = hotkey::registered();
    let taken = || vec!["Shortcut is taken by another app".to_owned()];
    let needed = hotkey::needed(old.as_deref(), &state.config().hotkey, &config.hotkey);
    // False when nothing new was registered.
    let claimed = match needed {
        hotkey::Claim::Keep => false,
        hotkey::Claim::Must => hotkey::claim(&app, &config.hotkey).map_err(|()| taken())?,
        hotkey::Claim::Try => hotkey::claim(&app, &config.hotkey).unwrap_or(false),
    };
    // Nothing seen yet means the page never loaded the file.
    let before = seen.as_ref().cloned().unwrap_or_default();
    if let Err(errors) = store::save_unchanged(&dir, &config, &before) {
        if claimed {
            hotkey::release(&app, &config.hotkey);
        }
        return Err(errors);
    }
    *seen = store::snapshot(&dir).ok();
    *state.config() = config;
    if claimed && let Some(old) = old {
        hotkey::release(&app, &old);
    }
    tracing::info!("config saved");
    Ok(())
}

#[tauri::command]
pub fn default_config(window: WebviewWindow) -> Result<Config, String> {
    only_settings(&window)?;
    Ok(defaults())
}

#[tauri::command]
pub async fn list_apps(window: WebviewWindow) -> Result<Vec<AppChoice>, String> {
    only_settings(&window)?;
    let failed = || "Could not list the apps".to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let index = index_apps::AppIndex::new();
        index.refresh_blocking().map_err(|_| failed())?;
        let mut apps: Vec<AppChoice> = index
            .entries()
            .iter()
            .map(|entry| AppChoice {
                name: entry.name.clone(),
                target: entry.shell_path(),
            })
            .collect();
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        Ok(apps)
    })
    .await
    .map_err(|_| failed())?
}

#[tauri::command]
pub fn get_autostart(window: WebviewWindow, app: AppHandle) -> Result<bool, String> {
    only_settings(&window)?;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_autostart(window: WebviewWindow, app: AppHandle, on: bool) -> Result<(), String> {
    only_settings(&window)?;
    let manager = app.autolaunch();
    if !on {
        return manager.disable().map_err(|e| e.to_string());
    }
    manager.enable().map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    autostart::write_quoted(&app.package_info().name, &exe)
}

#[tauri::command]
pub fn filee_status(window: WebviewWindow) -> Result<FileeStatus, String> {
    only_settings(&window)?;
    let path = filee::find();
    Ok(FileeStatus {
        version: path.as_ref().and_then(|_| filee::installed_version()),
        path: path.map(|p| p.display().to_string()),
    })
}

/// The same installer start as the wheel's item. Only the settings button calls this.
#[tauri::command]
pub fn install_filee(window: WebviewWindow) -> Result<(), String> {
    only_settings(&window)?;
    tracing::info!("run kind=install");
    wheel::converting::install()
}
