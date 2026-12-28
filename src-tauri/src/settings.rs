//! What the settings window does to the app: reading and saving the config, Start with Windows,
//! the app list and Filee. Plain functions, so the window needs no more than an [`App`].

use std::path::PathBuf;
use std::sync::{Arc, MutexGuard, mpsc};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use whirl_core::config::Config;
use whirl_core::store;
use whirl_core::validate::validate;

use crate::wheel::{self, AppState};
use crate::{autostart, data_dir, filee, hotkey, settings_ui};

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
    fn filee_status(&self) -> FileeStatus;
    fn install_filee(&self) -> Result<(), String>;
}

/// How long a call that needs the main thread may take.
pub const MAIN_LIMIT: Duration = Duration::from_secs(2);
pub const TAKEN: &str = "Shortcut is taken by another app";
pub const LATE: &str = "Whirl did not answer in time. Try again.";

/// Runs `job` on a thread of its own and waits at most `limit` for it. A result that comes later
/// goes to `late`.
pub fn timed<T: Send + 'static>(
    limit: Duration,
    job: impl FnOnce() -> T + Send + 'static,
    late: impl FnOnce(T) + Send + 'static,
) -> Option<T> {
    // No room in the channel: the send succeeds only if the caller is still there to take it.
    let (send, receive) = mpsc::sync_channel(0);
    std::thread::spawn(move || {
        if let Err(mpsc::SendError(value)) = send.send(job()) {
            late(value);
        }
    });
    receive.recv_timeout(limit).ok()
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

pub struct FileeStatus {
    pub path: Option<String>,
    pub version: Option<String>,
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
    let claimed = match hotkey::needed(old.as_deref(), &stored, &config.hotkey) {
        hotkey::Claim::Keep => false,
        hotkey::Claim::Must => app
            .claim(&config.hotkey)
            .map_err(|e| vec![e.to_owned()])?,
        hotkey::Claim::Try => app.claim(&config.hotkey).unwrap_or(false),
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

/// Reads the registry and the disk: not for the window's thread.
pub fn filee_status() -> FileeStatus {
    let path = filee::find();
    FileeStatus {
        version: path.as_ref().and_then(|_| filee::installed_version()),
        path: path.map(|p| p.display().to_string()),
    }
}

/// The same installer start as the wheel's item. Only the settings button calls this.
pub fn install_filee() -> Result<(), String> {
    tracing::info!("run kind=install");
    wheel::converting::install()
}

struct Shell {
    app: AppHandle,
    state: AppState,
}

impl App for Shell {
    fn config(&self) -> MutexGuard<'_, Config> {
        self.state.config()
    }

    fn data_dir(&self) -> Option<PathBuf> {
        data_dir()
    }

    fn registered(&self) -> Option<String> {
        hotkey::registered()
    }

    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        let (app, wanted) = (self.app.clone(), hotkey.to_owned());
        let (undo, unwanted) = (self.app.clone(), hotkey.to_owned());
        let claimed = timed(
            MAIN_LIMIT,
            move || hotkey::claim(&app, &wanted),
            // Nobody waits for it any more, so it is not kept.
            move |claimed| {
                if claimed == Ok(true) {
                    hotkey::release(&undo, &unwanted);
                }
            },
        );
        claimed.ok_or(LATE)?.map_err(|()| TAKEN)
    }

    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        let (app, held) = (self.app.clone(), hotkey.to_owned());
        timed(MAIN_LIMIT, move || hotkey::release(&app, &held), |()| {}).ok_or(LATE)
    }

    fn autostart(&self) -> Result<bool, String> {
        self.app
            .autolaunch()
            .is_enabled()
            .map_err(|e| e.to_string())
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        let manager = self.app.autolaunch();
        if !on {
            return manager.disable().map_err(|e| e.to_string());
        }
        manager.enable().map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        autostart::write_quoted(&self.app.package_info().name, &exe)
    }

    fn filee_status(&self) -> FileeStatus {
        filee_status()
    }

    fn install_filee(&self) -> Result<(), String> {
        install_filee()
    }
}

/// Shows the settings window, creating it when there is none.
pub fn open(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    settings_ui::open(Arc::new(Shell {
        app: app.clone(),
        state: state.inner().clone(),
    }));
}
