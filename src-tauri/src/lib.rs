//! Whirl shell: one tray process with one pre-created, hidden wheel window.

mod autostart;
mod context;
mod drag;
mod drop_target;
pub mod filee;
mod hotkey;
mod input;
mod run;
mod settings;
pub mod shell;
mod tray;
mod wheel;
mod window;

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Manager, WindowEvent};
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

#[cfg(feature = "e2e")]
fn with_e2e_args<R: tauri::Runtime>(mut ctx: tauri::Context<R>) -> tauri::Context<R> {
    for w in &mut ctx.config_mut().app.windows {
        w.additional_browser_args = Some(E2E_ARGS.to_owned());
    }
    ctx
}

pub fn run() {
    init_logging();
    let context = tauri::generate_context!();
    #[cfg(feature = "e2e")]
    let context = with_e2e_args(context);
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
            app.manage(wheel::AppState::new(loaded));
            if let Some(hwnd) = window::handle(app.handle()) {
                window::strip_frame(hwnd);
            }
            tray::setup(app)?;
            hotkey::register(app.handle(), &hotkey);
            #[cfg(feature = "e2e")]
            if std::env::args().any(|arg| arg == "--settings") {
                settings::open(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == settings::LABEL {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    settings::close_requested(window.app_handle());
                }
                return;
            }
            if window.label() != window::LABEL {
                return;
            }
            match event {
                WindowEvent::Focused(false) => wheel::blur(window.app_handle()),
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    wheel::close(window.app_handle(), "request");
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            wheel::wheel_mounted,
            wheel::painted,
            wheel::close_wheel,
            wheel::set_ring,
            wheel::begin_hold,
            wheel::cancel_hold,
            wheel::ring_children,
            wheel::activate,
            wheel::converting::cancel_convert,
            wheel::converting::undo_last,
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
        .run(context);
    if let Err(e) = result {
        tracing::error!("run failed: {e}");
        std::process::exit(1);
    }
}
