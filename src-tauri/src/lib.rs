//! Whirl shell: one tray process with one pre-created, hidden wheel window.

mod drag;
mod hotkey;
mod tray;
mod wheel;
mod window;

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

const LOG_LIMIT: u64 = 1024 * 1024;

/// Writes to `%APPDATA%\Whirl\logs\whirl.log`. Without a usable file it runs unlogged.
fn init_logging() {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return;
    };
    let dir = PathBuf::from(appdata).join("Whirl").join("logs");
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
fn with_e2e_args<R: tauri::Runtime>(mut ctx: tauri::Context<R>) -> tauri::Context<R> {
    const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=9222 --remote-debugging-address=127.0.0.1";
    for w in &mut ctx.config_mut().app.windows {
        w.additional_browser_args = Some(ARGS.to_owned());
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
        .plugin(hotkey::plugin())
        .setup(|app| {
            app.manage(wheel::AppState::default());
            tray::setup(app)?;
            hotkey::register(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != window::LABEL {
                return;
            }
            match event {
                WindowEvent::Focused(false) => wheel::close(window.app_handle(), "blur"),
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    wheel::close(window.app_handle(), "request");
                }
                WindowEvent::DragDrop(event) => drag::on_event(window.app_handle(), event),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            wheel::wheel_mounted,
            wheel::painted,
            wheel::close_wheel
        ])
        .run(context);
    if let Err(e) = result {
        tracing::error!("run failed: {e}");
        std::process::exit(1);
    }
}
