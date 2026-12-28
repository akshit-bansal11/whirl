//! Whirl shell: one tray process. The wheel is a native window (`wheel::create`).

mod autostart;
mod context;
mod drag;
mod drop_target;
pub mod filee;
mod hotkey;
mod icons;
mod input;
mod paint;
mod run;
mod settings;
pub mod shell;
mod svg;
mod tray;
mod ui;
mod uia;
mod wheel;
mod window;

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use whirl_core::defaults::defaults;
use whirl_core::store::{self, Loaded};

const LOG_LIMIT: u64 = 1024 * 1024;

/// `%APPDATA%\Whirl`, where the config and the logs live.
fn data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Whirl"))
}

fn load_config() -> Loaded {
    let loaded = data_dir().map_or_else(
        || Loaded {
            config: defaults(),
            problem: None,
        },
        |dir| store::load(&dir),
    );
    // The reason can quote the file, so only the fact is logged.
    if loaded.problem.is_some() {
        tracing::warn!("config problem");
    }
    loaded
}

/// Writes to `%APPDATA%\Whirl\logs\whirl.log`. Without a usable file it runs unlogged.
fn init_logging() {
    let Some(dir) = data_dir().map(|d| d.join("logs")) else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("whirl.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > LOG_LIMIT) {
        // A failed rotation only means the log keeps growing until the next start.
        let _ = fs::rename(&path, dir.join("whirl.old.log"));
    }
    if let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(Mutex::new(file))
            .init();
    }
}

/// Test builds only (cargo feature `e2e`): a remote-debugging port for the smoke test.
#[cfg(feature = "e2e")]
const E2E_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=9222 --remote-debugging-address=127.0.0.1";

/// What the wheel asks of the Tauri program around it.
struct Shell(AppHandle);

impl wheel::Host for Shell {
    fn set_tooltip(&self, text: &str) {
        tray::set_tooltip(&self.0, text);
    }

    fn set_converting(&self, converting: bool) {
        tray::set_converting(&self.0, converting);
    }

    fn set_undo(&self, available: bool) {
        tray::set_undo(&self.0, available);
    }

    fn open_settings(&self) {
        settings::open(&self.0);
    }

    fn quit(&self) {
        self.0.exit(0);
    }
}

impl wheel::Handle for AppHandle {
    fn state(&self) -> Option<wheel::AppState> {
        self.try_state::<wheel::AppState>()
            .map(|state| state.inner().clone())
    }
}

pub fn run() {
    init_logging();
    let mut context = tauri::generate_context!();
    // The configured wheel page is gone: the window is made by `wheel::create`.
    context.config_mut().app.windows.clear();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            wheel::open(app);
        }))
        // Off until the settings window turns it on.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(hotkey::plugin())
        .setup(|app| {
            let loaded = load_config();
            let hotkey = loaded.config.hotkey.clone();
            let state = wheel::AppState::new(loaded, Box::new(Shell(app.handle().clone())));
            app.manage(state.clone());
            tray::setup(app)?;
            // Before the shortcut, so that a press with a file held finds the drop target.
            wheel::create(&state)?;
            hotkey::register(app.handle(), &hotkey);
            tracing::info!("ready");
            #[cfg(feature = "e2e")]
            if std::env::args().any(|arg| arg == "--settings") {
                settings::open(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == settings::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                settings::close_requested(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            settings::close_settings,
            settings::get_config,
            settings::save_config,
            settings::default_config,
            settings::list_apps,
            settings::get_autostart,
            settings::set_autostart,
            settings::filee_status,
            settings::install_filee
        ])
        .build(context)
        .map(|app| {
            app.run(|_app, event| {
                // No code: the last window was closed. Whirl lives in the tray until Quit.
                if let RunEvent::ExitRequested {
                    code: None, api, ..
                } = event
                {
                    api.prevent_exit();
                }
            });
        });
    if let Err(e) = result {
        tracing::error!("run failed: {e}");
        std::process::exit(1);
    }
}
