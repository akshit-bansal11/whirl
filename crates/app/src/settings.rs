//! What the settings window does to the app: reading and saving the config and the shortcut.
//! Plain functions, so a window needs no more than an [`App`], which each system implements.

use std::path::PathBuf;
use std::sync::MutexGuard;
use std::sync::atomic::AtomicBool;

use whirl_core::addons::{ADDONS, AddOn};
use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::picture_icon::What;
use whirl_core::store;
use whirl_core::validate::validate;

use crate::places::Places;

/// An icon of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    /// The name a slot stores.
    pub name: String,
    pub label: String,
    /// What else it is found by.
    pub words: String,
}

/// The running app, as far as the settings need it.
pub trait App: Send + Sync {
    /// The config in memory. A wheel copies what it needs when it opens.
    fn config(&self) -> MutexGuard<'_, Config>;
    /// `None` when the system names no folder.
    fn places(&self) -> Option<Places>;
    /// The shortcut the system really holds for Whirl.
    fn registered(&self) -> Option<String>;
    /// Registers a shortcut if it is not yet. `Ok(true)` means this call did it.
    fn claim(&self, hotkey: &str) -> Result<bool, &'static str>;
    fn release(&self, hotkey: &str) -> Result<(), &'static str>;
    fn autostart(&self) -> Result<bool, String>;
    fn set_autostart(&self, on: bool) -> Result<(), String>;
    /// Slow: not for the window's thread.
    fn converter_options(&self) -> Result<Vec<Setting>, String>;
    /// The installed apps, by name. Slow: not for the window's thread.
    fn apps(&self) -> Result<Vec<AppChoice>, String>;
    /// The Downloads folder, when the system names one.
    fn downloads(&self) -> Option<String>;

    /// The programs with a window now, for a new wheel.
    fn programs(&self) -> Vec<String>;
    /// What an app wheel is compared with, for the program picked as a file: as [`App::programs`]
    /// names it. Windows names a program by its file, which is what this does.
    fn program_name(&self, path: &str) -> Option<String> {
        let name = std::path::Path::new(path).file_name()?;
        name.to_str().map(str::to_lowercase)
    }
    /// The font families of the computer, for the "Look" group. `None` where the wheel cannot
    /// yet be drawn in another look, which leaves the group out.
    fn fonts(&self) -> Option<Vec<String>> {
        None
    }
    /// The icons the user added.
    fn own_icons(&self) -> Vec<Icon>;
    /// Makes an own icon of SVG or of a picture. Returns at once; `done` gets the icon's name or
    /// a sentence, on any thread.
    fn import_icon(
        &self,
        bytes: Vec<u8>,
        svg: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    );
    /// Removes an own icon that neither the saved settings nor `editing` use.
    fn remove_icon(&self, name: &str, editing: &Config) -> Result<(), String>;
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
    fn addon_dir(&self) -> Option<PathBuf>;
    /// Downloads one, until it is done or `cancelled`. Slow: not for the window's thread.
    fn download_addon(
        &self,
        id: &str,
        cancelled: &AtomicBool,
        on: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String>;
}

pub const TAKEN: &str = "Shortcut is taken by another app";
pub const LATE: &str = "Whirl did not answer in time. Try again.";

/// What a save has to do about the shortcut.
#[derive(Debug, PartialEq)]
pub enum Claim {
    /// It is registered already.
    Keep,
    /// A new one: the save fails without it.
    Must,
    /// The stored one that failed before: tried again, and other edits are saved either way.
    Try,
}

pub fn needed(registered: Option<&str>, stored: &str, new: &str) -> Claim {
    if registered == Some(new) {
        Claim::Keep
    } else if new != stored {
        Claim::Must
    } else {
        Claim::Try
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
    app.places()
        .is_some_and(|places| store::snapshot(&places.config).ok() != *seen)
}

/// Lets a hand-edited shortcut take over, only when it can be registered. What to tell the
/// person, if anything.
pub fn take_over(
    wanted: &str,
    registered: impl Fn() -> Option<String>,
    claim: impl Fn(&str) -> Result<bool, &'static str>,
    release: impl Fn(&str) -> Result<(), &'static str>,
) -> Option<String> {
    let old = registered();
    let mut problem = None;
    if old.as_deref() != Some(wanted)
        && claim(wanted) == Ok(true)
        && let Some(old) = &old
        && let Err(e) = release(old)
    {
        problem = Some(e.to_owned());
    }
    if registered().is_none() {
        let text = format!("The shortcut {wanted} could not be registered. Pick another.");
        problem = Some(problem.map_or(text.clone(), |first| format!("{first} {text}")));
    }
    problem
}

/// Reads the file again, so a hand edit shows up.
pub fn load(app: &dyn App, seen: &mut Seen) -> Result<ConfigView, String> {
    let dir = app.places().ok_or("No settings folder")?.config;
    let loaded = store::load(&dir);
    // Not shown as defaults: an edit would replace a file nobody has read.
    let Some(bytes) = loaded.bytes else {
        return Err("config.json could not be read. Your file is unchanged.".to_owned());
    };
    *seen = Some(bytes);
    let wanted = &loaded.config.hotkey;
    let mut problem = loaded.problem;
    if let Some(e) = take_over(
        wanted,
        || app.registered(),
        |hotkey| app.claim(hotkey),
        |hotkey| app.release(hotkey),
    ) {
        problem = Some(problem.map_or(e.clone(), |first| format!("{first} {e}")));
    }
    crate::look::set_weight(loaded.config.icon_weight);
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
        .places()
        .ok_or_else(|| vec!["No settings folder".to_owned()])?
        .config;
    let old = app.registered();
    let stored = app.config().hotkey.clone();
    // False when nothing new was registered.
    let claimed = match needed(old.as_deref(), &stored, &config.hotkey) {
        Claim::Keep => false,
        Claim::Must => app.claim(&config.hotkey).map_err(|e| vec![e.to_owned()])?,
        Claim::Try => app.claim(&config.hotkey).unwrap_or(false),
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
    crate::look::set_weight(config.icon_weight);
    *app.config() = config.clone();
    let mut warning = None;
    if claimed && let Some(old) = old {
        warning = app.release(&old).err();
    }
    tracing::info!("config saved");
    Ok(warning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_compares_with_what_is_really_registered() {
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyQ"),
            Claim::Keep
        );
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyW"),
            Claim::Must
        );
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyQ"), Claim::Try);
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyW"), Claim::Must);
    }
}
