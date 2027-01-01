//! What running an action needs of Windows. The rules are in `whirl_app::run`.

use std::path::Path;

use index_apps::AppsError;
use index_apps::com::ComGuard;
use index_apps::launch::{LaunchKind, open_path};
use index_apps::run::{run_typed, split_command};
use whirl_app::run::{Launch, Launched, NOT_YET};
use whirl_core::config::SystemCommand;
use whirl_core::keys::Chord;
use win::clipboard;
use win::media::MediaCmd;
use win::radios::RadioKind;
use windows::ApplicationModel::DataTransfer::Clipboard;

use crate::{input, launched};

const FAILED: &str = "Could not open it";
const VK_VOLUME_MUTE: u16 = 0xAD;

pub struct Windows;

/// The launch errors hold the target, so they are replaced, never passed on.
fn launch(start: impl FnOnce() -> Result<(), AppsError>) -> Result<Launched, String> {
    let _com = ComGuard::new().map_err(|_| FAILED.to_owned())?;
    outcome(start())
}

fn outcome(launched: Result<(), AppsError>) -> Result<Launched, String> {
    match launched {
        Ok(()) => Ok(Launched::Done),
        Err(AppsError::Cancelled) => Ok(Launched::Cancelled),
        Err(_) => Err(FAILED.to_owned()),
    }
}

fn media(command: MediaCmd) -> Result<(), String> {
    match win::media::control(command) {
        Ok(true) => Ok(()),
        Ok(false) => Err("Nothing is playing".to_owned()),
        Err(_) => Err("Windows would not do it".to_owned()),
    }
}

impl Launch for Windows {
    fn open(&self, target: &str) -> Result<Launched, String> {
        launched::starting(target);
        launch(|| open_path(Path::new(target)))
    }

    fn run_typed(&self, command: &str) -> Result<Launched, String> {
        launched::starting(split_command(command, Path::exists).0);
        launch(|| run_typed(command, LaunchKind::Normal))
    }

    fn snip(&self) -> Result<Launched, String> {
        self.open("ms-screenclip:")
    }

    fn system(&self, command: SystemCommand) -> Result<(), String> {
        let failed = |_| "Windows would not do it".to_owned();
        match command {
            SystemCommand::Lock => win::power::lock().map_err(failed),
            SystemCommand::Sleep => win::power::sleep().map_err(failed),
            SystemCommand::Restart => win::power::restart().map_err(failed),
            SystemCommand::ShutDown => win::power::shutdown().map_err(failed),
            SystemCommand::DarkMode => {
                win::personalize::set_dark_mode(win::personalize::DarkMode::Toggle)
                    .map(drop)
                    .map_err(failed)
            }
            SystemCommand::Mute => input::press_system_key(VK_VOLUME_MUTE),
            SystemCommand::PlayPause => media(MediaCmd::PlayPause),
            SystemCommand::NextTrack => media(MediaCmd::Next),
            SystemCommand::PreviousTrack => media(MediaCmd::Previous),
            SystemCommand::Wifi => {
                let on = win::radios::radio_state(RadioKind::Wifi)
                    .map_err(failed)?
                    .ok_or("No Wi-Fi adapter")?;
                win::radios::set_radio(RadioKind::Wifi, !on).map_err(failed)
            }
            SystemCommand::ClearClipboardHistory => match Clipboard::ClearHistory() {
                Ok(true) => Ok(()),
                Ok(false) => Err("Clipboard history is off".to_owned()),
                Err(_) => Err("Windows would not do it".to_owned()),
            },
            SystemCommand::WhirlSettings => Err(NOT_YET.to_owned()),
        }
    }

    fn window_of(&self, program: &str) -> Result<Option<isize>, String> {
        Ok(win::windows::list_windows()
            .map_err(|_| "Could not list the windows")?
            .into_iter()
            .find(|w| w.exe.eq_ignore_ascii_case(program))
            .map(|w| w.hwnd))
    }

    fn focus(&self, window: isize) -> Result<bool, String> {
        Ok(win::windows::focus(window).is_ok())
    }

    fn foreground(&self) -> Result<isize, String> {
        Ok(input::foreground().0)
    }

    fn is_ours(&self, window: isize) -> bool {
        input::is_ours(window)
    }

    /// Also whether it belongs to what was launched: this is what a launch waits for before it
    /// types, so no other program's window is taken.
    fn is_visible(&self, window: isize) -> bool {
        input::is_visible(window) && launched::is(window)
    }

    fn windows(&self) -> Result<Vec<isize>, String> {
        input::top_level_windows()
    }

    fn send_keys(&self, chords: &[Chord], expected: isize) -> Result<(), String> {
        input::send_chords(chords, expected)
    }

    fn paste(&self, text: &str, expected: isize) -> Result<(), String> {
        input::paste(text, expected)
    }

    fn set_clipboard(&self, text: &str) -> Result<(), String> {
        clipboard::write_text(text).map_err(|_| "Could not copy it".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_elevation_prompt_is_a_cancel() {
        assert_eq!(outcome(Ok(())), Ok(Launched::Done));
        assert_eq!(outcome(Err(AppsError::Cancelled)), Ok(Launched::Cancelled));
    }
}
