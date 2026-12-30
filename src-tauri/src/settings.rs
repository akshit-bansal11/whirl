//! What the settings window does to the app: reading and saving the config, Start with Windows,
//! the app list and the converter's options. Plain functions, so the window needs no more than an [`App`].

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, MutexGuard};

use whirl_core::addons::{ADDONS, AddOn};
use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::picture_icon::What;
use whirl_core::store;
use whirl_core::validate::validate;

use crate::auto_icons;
use crate::settings_ui::icon_source::{self, Icon};
use crate::settings_ui::system;
use crate::wheel::AppState;
use crate::{converter, data_dir, settings_ui, shell_autostart, shell_hotkey};

/// The running app, as far as the settings need it.
pub trait App: Send + Sync {
    /// The config in memory. A wheel copies what it needs when it opens.
    fn config(&self) -> MutexGuard<'_, Config>;
    fn data_dir(&self) -> Option<PathBuf>;
    /// The shortcut Windows really holds for Whirl.
    fn registered(&self) -> Option<String>;
    /// Registers a shortcut if it is not yet. `Ok(true)` means this call did it.
    fn claim(&self, hotkey: &str) -> Result<bool, &'static str>;
    fn release(&self, hotkey: &str) -> Result<(), &'static str>;
    fn autostart(&self) -> Result<bool, String>;
    fn set_autostart(&self, on: bool) -> Result<(), String>;
    /// Slow: not for the window's thread.
    fn converter_options(&self) -> Result<Vec<Setting>, String>;

    /// The programs with a window now, for a new wheel.
    fn programs(&self) -> Vec<String> {
        system::programs()
    }
    /// The icons the user added.
    fn own_icons(&self) -> Vec<Icon> {
        icon_source::own()
    }
    /// Makes an own icon of SVG or of a picture, as `icon_source::import` does.
    fn import_icon(
        &self,
        bytes: Vec<u8>,
        svg: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    ) {
        icon_source::import(bytes, svg, done);
    }
    /// Removes an own icon that neither the saved settings nor `editing` use.
    fn remove_icon(&self, name: &str, editing: &Config) -> Result<(), String> {
        crate::own_icons::remove(name, editing)
    }
    /// Gets the icon of an app or a website. Returns at once; `done` gets the icon's name or a
    /// sentence, on any thread.
    fn request_icon(&self, what: What, done: Box<dyn FnOnce(Result<String, String>) + Send>);

    /// Whether the Add-ons page can be reached.
    fn addons_page(&self) -> bool {
        whirl_core::addons::PAGE
    }
    /// What the page offers.
    fn addon_list(&self) -> &'static [AddOn] {
        ADDONS
    }
    /// Where add-ons are kept.
    fn addon_dir(&self) -> Option<PathBuf> {
        crate::addons::folder()
    }
    /// Downloads one, until it is done or `cancelled`. Slow: not for the window's thread.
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
}

pub const TAKEN: &str = "Shortcut is taken by another app";
pub const LATE: &str = "Whirl did not answer in time. Try again.";

fn message(failed: shell_hotkey::Failed) -> &'static str {
    match failed {
        shell_hotkey::Failed::Taken => TAKEN,
        shell_hotkey::Failed::Late => LATE,
    }
}

/// The file as the window last saw it. `None` before the first load.
pub type Seen = Option<Option<Vec<u8>>>;

pub struct ConfigView {
    pub config: Config,
    pub problem: Option<String>,
}

pub struct AppChoice {
    pub name: String,
    pub target: String,
}

/// Whether the file is not the one that was last read or written.
pub fn changed(app: &dyn App, seen: &Seen) -> bool {
    app.data_dir()
        .is_some_and(|dir| store::snapshot(&dir).ok() != *seen)
}

/// Reads the file again, so a hand edit shows up.
pub fn load(app: &dyn App, seen: &mut Seen) -> Result<ConfigView, String> {
    let dir = app.data_dir().ok_or("No settings folder")?;
    let loaded = store::load(&dir);
    // Not shown as defaults: an edit would replace a file nobody has read.
    let Some(bytes) = loaded.bytes else {
        return Err("config.json could not be read. Your file is unchanged.".to_owned());
    };
    *seen = Some(bytes);
    let wanted = &loaded.config.hotkey;
    let old = app.registered();
    // A hand-edited shortcut takes over only when it can be registered.
    let mut problem = loaded.problem;
    if old.as_ref() != Some(wanted)
        && app.claim(wanted) == Ok(true)
        && let Some(old) = &old
        && let Err(e) = app.release(old)
    {
        problem = problem.or_else(|| Some(e.to_owned()));
    }
    if app.registered().is_none() {
        let text = format!("The shortcut {wanted} could not be registered. Pick another.");
        problem = Some(problem.map_or(text.clone(), |first| format!("{first} {text}")));
    }
    *app.config() = loaded.config.clone();
    Ok(ConfigView {
        config: loaded.config,
        problem,
    })
}

/// Validates, registers a changed shortcut while the old one still works, writes, then swaps.
/// `Ok(Some)` is saved, with something to show.
pub fn save(
    app: &dyn App,
    seen: &mut Seen,
    config: &Config,
) -> Result<Option<&'static str>, Vec<String>> {
    validate(config)?;
    let dir = app
        .data_dir()
        .ok_or_else(|| vec!["No settings folder".to_owned()])?;
    let old = app.registered();
    let stored = app.config().hotkey.clone();
    // False when nothing new was registered.
    let claimed = match shell_hotkey::needed(old.as_deref(), &stored, &config.hotkey) {
        shell_hotkey::Claim::Keep => false,
        shell_hotkey::Claim::Must => app.claim(&config.hotkey).map_err(|e| vec![e.to_owned()])?,
        shell_hotkey::Claim::Try => app.claim(&config.hotkey).unwrap_or(false),
    };
    // Nothing seen yet means the file was never loaded.
    let before = seen.clone().unwrap_or_default();
    match store::save_unchanged(&dir, config, &before) {
        Ok(written) => *seen = Some(Some(written)),
        Err(errors) => {
            let mut errors = errors;
            if app.registered() != old {
                // The old one is held again and the new one is not.
                if let Err(e) = app.release(&config.hotkey) {
                    errors.push(e.to_owned());
                }
                if let Some(old) = &old
                    && let Err(e) = app.claim(old)
                {
                    errors.push(e.to_owned());
                }
            }
            return Err(errors);
        }
    }
    *app.config() = config.clone();
    let mut warning = None;
    if claimed && let Some(old) = old {
        warning = app.release(&old).err();
    }
    tracing::info!("config saved");
    Ok(warning)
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

    fn data_dir(&self) -> Option<PathBuf> {
        data_dir()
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
