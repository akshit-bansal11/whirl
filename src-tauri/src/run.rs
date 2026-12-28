//! Carries out an action that was looked up in a session.

use std::path::Path;

use index_apps::com::ComGuard;
use index_apps::launch::open_path;
use tauri::AppHandle;
use whirl_core::config::Action;
use whirl_core::view::{Session, SessionAction};

const FAILED: &str = "Could not open it";

/// Blocks, so call it off the main thread. The error is text for the wheel to show.
pub fn run(_app: &AppHandle, action: SessionAction, _session: Session) -> Result<(), String> {
    match action {
        SessionAction::Config(Action::Open { target }) => {
            // The launch errors hold the target, so they are replaced, never passed on.
            let _com = ComGuard::new().map_err(|_| FAILED.to_owned())?;
            open_path(Path::new(&target)).map_err(|_| FAILED.to_owned())
        }
        SessionAction::Config(_) => Err("Not available yet".to_owned()),
    }
}

/// The only thing about an action that goes into the log.
pub fn kind(action: &SessionAction) -> &'static str {
    let SessionAction::Config(action) = action;
    match action {
        Action::Open { .. } => "open",
        Action::Run { .. } => "run",
        Action::System { .. } => "system",
        Action::Switch { .. } => "switch",
        Action::Paste { .. } => "paste",
        Action::Snip => "snip",
        Action::Keys { .. } => "keys",
        Action::Text { .. } => "text",
        Action::Convert { .. } => "convert",
        Action::Combo { .. } => "combo",
    }
}
