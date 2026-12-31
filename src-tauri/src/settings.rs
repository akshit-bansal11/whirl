//! The Windows side of the settings: the shortcut, Start with Windows, the app list and the
//! converter's options. The rules are `whirl_app::settings`.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, MutexGuard};

use whirl_app::places::Places;
pub use whirl_app::settings::{App, AppChoice, LATE, TAKEN};
#[cfg(test)]
pub use whirl_app::settings::{load, save};
use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::picture_icon::What;

use crate::auto_icons;
use crate::settings_ui::icon_source::{self, Icon};
use crate::settings_ui::system;
use crate::wheel::AppState;
use crate::{converter, data_dir, settings_ui, shell_autostart, shell_hotkey};

fn message(failed: shell_hotkey::Failed) -> &'static str {
    match failed {
        shell_hotkey::Failed::Taken => TAKEN,
        shell_hotkey::Failed::Late => LATE,
    }
}

/// The installed apps, by name. Slow: not for the window's thread.
pub fn list_apps() -> Result<Vec<AppChoice>, String> {
    let index = index_apps::AppIndex::new();
    index
        .refresh_blocking()
        .map_err(|_| "Could not list the apps".to_owned())?;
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
}

/// Every option some part of the converter reads. Starts it, so not for the window's thread.
pub fn converter_options() -> Result<Vec<Setting>, String> {
    let exe = converter::find().ok_or(converter::MISSING)?;
    let json = converter::settings_list(&exe)?;
    serde_json::from_str(&json).map_err(|_| "The converter's options could not be read".to_owned())
}

struct Shell(AppState);

/// The name of the "Start with Windows" entry, which the uninstaller removes.
const RUN_NAME: &str = "Whirl";

impl App for Shell {
    fn config(&self) -> MutexGuard<'_, Config> {
        self.0.config()
    }

    // Windows keeps both in one folder.
    fn places(&self) -> Option<Places> {
        data_dir().map(|dir| Places {
            config: dir.clone(),
            data: dir,
        })
    }

    fn registered(&self) -> Option<String> {
        shell_hotkey::registered()
    }

    // The main thread does the work, and is waited for two seconds at most.
    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        shell_hotkey::claim(hotkey).map_err(message)
    }

    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        shell_hotkey::release(hotkey).map_err(message)
    }

    fn autostart(&self) -> Result<bool, String> {
        Ok(shell_autostart::enabled(RUN_NAME))
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        shell_autostart::set(RUN_NAME, &exe, on)
    }

    fn converter_options(&self) -> Result<Vec<Setting>, String> {
        converter_options()
    }

    fn apps(&self) -> Result<Vec<AppChoice>, String> {
        list_apps()
    }

    fn downloads(&self) -> Option<String> {
        system::downloads()
    }

    fn programs(&self) -> Vec<String> {
        system::programs()
    }

    fn fonts(&self) -> Option<Vec<String>> {
        Some(crate::paint::fonts())
    }

    fn reduced_motion(&self) -> bool {
        !crate::ui::motion()
    }

    fn own_icons(&self) -> Vec<Icon> {
        icon_source::own()
    }

    fn import_icon(
        &self,
        bytes: Vec<u8>,
        svg: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    ) {
        icon_source::import(bytes, svg, done);
    }

    fn remove_icon(&self, name: &str, editing: &Config) -> Result<(), String> {
        crate::own_icons::remove(name, editing)
    }

    fn addon_dir(&self) -> Option<PathBuf> {
        crate::addons::folder()
    }

    fn download_addon(
        &self,
        id: &str,
        cancelled: &AtomicBool,
        on: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        let exe = converter::find().ok_or(converter::MISSING)?;
        let dir = self.addon_dir().ok_or(converter::MISSING)?;
        crate::addons::download(&exe, &dir, id, cancelled, on)
    }

    fn request_icon(&self, what: What, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
        auto_icons::request(&self.0, what, move |_, answer| done(answer));
    }
}

/// Shows the settings window, creating it when there is none.
pub fn open(state: &AppState) {
    if state.quitting() {
        return;
    }
    let app = Arc::new(Shell(state.clone()));
    // Returns at once: the window has a thread of its own, and asks this one for the shortcut.
    settings_ui::open(app);
}

/// Like `open`, on the Add-ons page.
pub fn open_addons(state: &AppState) {
    if !state.quitting() {
        settings_ui::open_addons(Arc::new(Shell(state.clone())));
    }
}
