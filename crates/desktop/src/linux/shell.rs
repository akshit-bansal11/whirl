//! The Linux side of a wheel session. The rules of one are in `whirl_app::session`; here is what
//! only the system can do for them, the display's part asked of [`Display`](super::display).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use whirl_app::addons::Held;
use whirl_app::run::Launch;
use whirl_app::session::{self, AppState, DragStep, Host, Shell, choose};
use whirl_app::video::{self, Downloader, Tools, Unready};
use whirl_core::config::Look;
use whirl_core::layout::Bounds;
use whirl_core::store::Loaded;
use whirl_core::view::{Mode, Session, WheelModel, config_session};

use super::display::get as display;
use super::run::{Msg, send};
use super::settings::window as settings;
use super::x11::x;
use super::{files, portal, tray, ui};

/// A held key makes a desktop run `--open` again and again; those this close together are one.
const REPEATS: Duration = Duration::from_secs(1);
/// Two programs started by a quick tap can arrive the wrong way round.
const CROSSED: Duration = Duration::from_millis(200);

/// What `--open` and `--release` said: the shortcut the desktop holds for Whirl.
struct Words {
    held: bool,
    opened: Option<Instant>,
    released: Option<Instant>,
}

static WORDS: Mutex<Words> = Mutex::new(Words {
    held: false,
    opened: None,
    released: None,
});

fn words<R>(f: impl FnOnce(&mut Words) -> R) -> R {
    f(&mut WORDS.lock().unwrap_or_else(PoisonError::into_inner))
}

impl Words {
    /// `--open` arrived. False when it is only the repeat of a held key.
    fn open(&mut self, now: Instant) -> bool {
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        let repeat = self.held && since(self.opened).is_some_and(|d| d < REPEATS);
        self.opened = Some(now);
        if repeat {
            return false;
        }
        self.held = !since(self.released).is_some_and(|d| d < CROSSED);
        self.released = None;
        true
    }

    fn release(&mut self, now: Instant) {
        if !self.held {
            self.released = Some(now);
        }
        self.held = false;
    }
}

/// `whirl --open`: the shortcut was pressed. On the thread of the wheel.
pub fn open_word(app: &AppState) {
    if words(|w| w.open(Instant::now())) {
        let hotkey = app.config().hotkey.clone();
        session::press(app, Some(&hotkey));
    }
}

/// `whirl --release`: it was let go.
pub fn release_word() {
    words(|w| w.release(Instant::now()));
}

/// A Wayland desktop shows the settings through `XWayland`.
const NO_WINDOW: &str =
    "The settings window needs XWayland, which this desktop does not run. Edit config.json instead";

struct Program {
    tray: tray::Tray,
}

static APP: OnceLock<AppState> = OnceLock::new();

/// Says in a wheel why something is not there, after what is going on now.
fn say(text: &'static str) {
    if let Some(app) = APP.get() {
        app.post(move |app| session::notify(app, text.to_owned()));
    }
}

/// For the run that drives the app: what the settings are told.
#[cfg(feature = "e2e")]
fn report(app: AppState) {
    use super::settings::app::LinuxSettings;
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
            let shown = x::ready();
            tracing::info!("settings display={shown}");
            if shown {
                settings::open(app.clone());
            } else {
                say(NO_WINDOW);
            }
        }
    }

    fn open_addons(&self) {
        match APP.get() {
            Some(app) if x::ready() => settings::open_addons(app.clone()),
            _ => say(NO_WINDOW),
        }
    }

    fn quit(&self) {
        // Not before the settings have saved, or been told what to do with what they cannot.
        settings::close(Box::new(|| send(Msg::Quit)));
    }
}

struct Linux;

/// The state of the program.
pub fn new(loaded: Loaded, tray: tray::Tray) -> AppState {
    let app = AppState::new(loaded, Box::new(Program { tray }), Box::new(Linux));
    let _ = APP.set(app.clone());
    app
}

/// The buttons and Return are only ever read from the display.
fn down(key: u16) -> bool {
    let shortcut = !matches!(key, 0x01 | 0x02 | 0x0D);
    (shortcut && words(|w| w.held)) || display().is_down(key)
}

impl Shell for Linux {
    fn wake(&self) {
        send(Msg::Wake);
    }

    fn set_look(&self, look: &Look) {
        ui::set_look(look);
    }

    fn show(&self) -> bool {
        let Some(bounds) = display().place() else {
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
        display().wheel()
    }

    fn foreground(&self) -> isize {
        display().foreground()
    }

    fn set_foreground(&self, window: isize) {
        display().activate(window);
    }

    fn focus(&self, window: isize) -> bool {
        display().activate(window);
        display().foreground() == window
    }

    fn button_down(&self) -> bool {
        display().is_down(0x01)
    }

    fn takes_drops(&self) -> bool {
        display().takes_drops()
    }

    fn drag(&self, app: &AppState, step: DragStep) {
        display().drag(app, step);
    }

    fn dragging(&self) -> bool {
        display().dragging()
    }

    fn is_down(&self, key: u16) -> bool {
        down(key)
    }

    /// Super in a binding of the desktop's is no reason to close what it opened.
    fn system_down(&self) -> bool {
        !words(|w| w.held) && display().is_down(0x5B)
    }

    fn take_escape(&self, mods: u32, on: bool) {
        display().take_escape(mods, on);
    }

    fn own_desktop(&self) -> bool {
        // ponytail: Linux has no one way to ask a lock screen.
        true
    }

    fn let_go(&self) {
        ui::let_go();
    }

    /// A release of Alt opens no menu in programs for Linux.
    fn mask_release(&self) {}

    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        display().windows()
    }

    fn session(&self, app: &AppState, foreground: isize, id: u32) -> Session {
        let (selection, exe) = display().front(foreground);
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
        display().launcher()
    }

    fn place(&self) -> Option<Bounds> {
        let at = display().place();
        display().drop_unshown();
        at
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
        display().clipboard_files()
    }

    fn recycle_all(&self, paths: &[PathBuf]) -> Result<usize, String> {
        Ok(paths.iter().filter(|path| !files::trash(path)).count())
    }

    fn system(&self) -> &dyn Downloader {
        &files::Linux
    }

    fn tools(&self) -> Result<Tools, Unready> {
        video::tools_here(&files::Linux)
    }

    fn hold_addon(&self, id: &str) -> Result<Held, String> {
        video::hold_here(&files::Linux, id)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_opens_once_and_a_crossed_tap_is_let_go() {
        let at = |ms| Instant::now() + Duration::from_millis(ms);
        let start = at(0);
        let after = |ms| start + Duration::from_millis(ms);
        let mut w = Words {
            held: false,
            opened: None,
            released: None,
        };
        assert!(w.open(after(0)) && w.held);
        assert!(!w.open(after(600)) && !w.open(after(640)));
        w.release(after(700));
        assert!(!w.held);
        assert!(w.open(after(800)) && w.held);
        w.release(after(900));
        // The release of a tap that overtook its press.
        w.release(after(2000));
        assert!(w.open(after(2050)) && !w.held);
        // Without a release bound, a second press much later counts again.
        assert!(w.open(after(5000)) && w.held);
        assert!(w.open(after(7000)));
    }
}
