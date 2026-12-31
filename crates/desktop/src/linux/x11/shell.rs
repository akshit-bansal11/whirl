//! The X11 side of a wheel session. The rules of one are in `whirl_app::session`; here is what
//! only the system can do for them. A "window" of the rules is an X window.

use std::path::PathBuf;

use whirl_app::addons::Held;
use whirl_app::run::Launch;
use whirl_app::session::{AppState, DragStep, Host, Shell, choose};
use whirl_app::video::{Downloader, Tools, Unready};
use whirl_core::layout::Bounds;
use whirl_core::store::Loaded;
use whirl_core::view::{Mode, Session, WheelModel, config_session};
use x11rb::protocol::xproto::AtomEnum;

use super::super::settings::window as settings;
use super::super::{files, portal, tray};
use super::{Msg, drag, keys, launch, send, ui, window, x};

struct Program {
    tray: tray::Tray,
}

/// Says in a wheel why something is not there, after what is going on now.
fn say(text: &'static str) {
    if let Some(app) = APP.get() {
        app.post(move |app| whirl_app::session::notify(app, text.to_owned()));
    }
}

static APP: std::sync::OnceLock<AppState> = std::sync::OnceLock::new();

/// For the run that drives the app: what the settings are told.
#[cfg(feature = "e2e")]
fn report(app: AppState) {
    use super::super::settings::app::LinuxSettings;
    use whirl_app::settings::App as _;

    std::thread::spawn(move || {
        let settings = LinuxSettings(app);
        if let Ok(on) = std::env::var("WHIRL_E2E_AUTOSTART")
            && settings.set_autostart(on == "on").is_err()
        {
            tracing::warn!("autostart not changed");
        }
        tracing::info!(
            "settings apps={} programs={} autostart={}",
            settings.apps().map_or(0, |apps| apps.len()),
            settings.programs().len(),
            settings.autostart() == Ok(true),
        );
    });
}

impl Host for Program {
    fn set_tooltip(&self, text: &str) {
        self.tray.set_tooltip(text);
    }

    fn set_converting(&self, converting: bool) {
        self.tray.set_converting(converting);
    }

    fn set_undo(&self, available: bool) {
        self.tray.set_undo(available);
    }

    fn open_settings(&self) {
        tracing::info!("settings asked");
        #[cfg(feature = "e2e")]
        if let Some(app) = APP.get() {
            report(app.clone());
        }
        if let Some(app) = APP.get() {
            settings::open(app.clone());
        }
    }

    fn open_addons(&self) {
        say("Add-ons are not available on Linux yet");
    }

    fn quit(&self) {
        // Not before the settings have saved, or been told what to do with what they cannot.
        settings::close(Box::new(|| send(Msg::Quit)));
    }
}

struct X11;

/// The state of the program as it runs on X11.
pub fn new(loaded: Loaded, tray: tray::Tray) -> AppState {
    let app = AppState::new(loaded, Box::new(Program { tray }), Box::new(X11));
    let _ = APP.set(app.clone());
    app
}

/// The selected text, when it is the program in front that holds it. Another program's is left
/// over from earlier.
fn selection(front: u32) -> Option<String> {
    let x = x::get();
    let owner = x.owner(AtomEnum::PRIMARY.into());
    // The high bits of a window's number name the program it belongs to.
    let others = !x11rb::connection::Connection::setup(&x.conn).resource_id_mask;
    if owner == 0 || front == 0 || owner & others != front & others {
        return None;
    }
    let bytes = x.selection(AtomEnum::PRIMARY.into(), x.atoms.UTF8_STRING)?;
    let text = String::from_utf8(bytes).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

impl Shell for X11 {
    fn wake(&self) {
        send(Msg::Wake);
    }

    fn show(&self) -> bool {
        let Some(bounds) = window::place() else {
            tracing::warn!("open failed: no screen");
            return false;
        };
        ui::show(bounds)
    }

    fn hide(&self) {
        ui::close();
    }

    fn set_model(&self, model: WheelModel) {
        ui::set_model(model);
    }

    fn wheel(&self) -> Option<isize> {
        Some(x::get().wheel() as isize).filter(|&w| w != 0)
    }

    fn foreground(&self) -> isize {
        launch::front() as isize
    }

    fn set_foreground(&self, window: isize) {
        launch::activate(window as u32);
    }

    fn focus(&self, window: isize) -> bool {
        launch::activate(window as u32);
        launch::front() == window as u32
    }

    fn button_down(&self) -> bool {
        keys::is_down(0x01)
    }

    fn takes_drops(&self) -> bool {
        true
    }

    fn drag(&self, app: &AppState, step: DragStep) {
        match step {
            DragStep::Watch(session) => drag::watch(app, session),
            DragStep::Expect(session) => drag::expect(app, session),
            DragStep::End => drag::end(),
        }
    }

    fn dragging(&self) -> bool {
        drag::active()
    }

    fn is_down(&self, key: u16) -> bool {
        keys::is_down(key)
    }

    fn system_down(&self) -> bool {
        keys::is_down(0x5B)
    }

    fn take_escape(&self, mods: u32, on: bool) {
        keys::take_escape(mods, on);
    }

    fn own_desktop(&self) -> bool {
        // ponytail: X11 has no one way to ask a lock screen.
        true
    }

    fn let_go(&self) {
        ui::let_go();
    }

    /// A release of Alt opens no menu in programs for X11.
    fn mask_release(&self) {}

    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        Ok(launch::programs()
            .into_iter()
            .map(|p| (p.window as isize, p.name, p.title))
            .collect())
    }

    fn session(&self, app: &AppState, foreground: isize, id: u32) -> Session {
        let front = foreground as u32;
        let ours = front == x::get().wheel();
        let selection = selection(front).filter(|_| !ours);
        let exe = launch::name_of(front).map(|name| name.to_lowercase());
        let config = app.config();
        let context = choose(&config, selection.as_deref(), exe.as_deref());
        if matches!(context, whirl_core::view::Context::App(_)) {
            tracing::info!("context kind=app");
        }
        let mut session = config_session(&config, context, id, Mode::Hotkey);
        session.selection = selection;
        session
    }

    fn launcher(&self) -> &dyn Launch {
        &launch::Apps
    }

    fn place(&self) -> Option<Bounds> {
        window::place()
    }

    fn show_at(&self, bounds: Bounds) -> bool {
        ui::show(bounds)
    }

    fn progress(&self, fraction: f32) {
        ui::progress(fraction);
    }

    fn amount(&self, text: String) {
        ui::amount(text);
    }

    fn downloads(&self) -> Result<PathBuf, String> {
        files::downloads()
    }

    fn pick_files(&self) -> Result<Vec<PathBuf>, String> {
        portal::pick_files()
    }

    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        let x = x::get();
        let bytes = x
            .selection(x.atoms.CLIPBOARD, x.atoms.URI_LIST)
            .unwrap_or_default();
        let list = String::from_utf8_lossy(&bytes);
        Ok(files::addresses(&list)
            .into_iter()
            .filter_map(files::file_path)
            .collect())
    }

    fn recycle_all(&self, paths: &[PathBuf]) -> Result<usize, String> {
        Ok(paths.iter().filter(|path| !files::trash(path)).count())
    }

    fn system(&self) -> &dyn Downloader {
        &files::Linux
    }

    fn tools(&self) -> Result<Tools, Unready> {
        Err(Unready::Why(
            "Downloading from links is not available on Linux yet".to_owned(),
        ))
    }

    fn hold_addon(&self, _id: &str) -> Result<Held, String> {
        Err("Add-ons are not available on Linux yet".to_owned())
    }

    fn language(&self) -> String {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
            .and_then(|value| value.split(['_', '.']).next().map(str::to_owned))
            .filter(|name| name.len() >= 2 && name != "POSIX")
            .unwrap_or_else(|| "en".to_owned())
    }
}
