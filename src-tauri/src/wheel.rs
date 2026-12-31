//! The Windows side of a wheel session. The rules of one are in `whirl_app::session`; here is what
//! only Windows can do for them.

use std::path::PathBuf;

use whirl_app::addons::Held;
use whirl_app::session::{DragStep, Shell};
use whirl_app::video::{Downloader, Tools, Unready};
use whirl_core::layout::Bounds;
use whirl_core::store::Loaded;
use whirl_core::view::{Session, SessionAction, WheelModel};
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::{context, drag, drop_target, input, run, shell, shell_hotkey, ui, window};

/// Dropped files and links: `whirl_app::session::converting`.
pub mod converting {
    pub use whirl_app::session::converting::*;

    #[cfg(test)]
    pub(crate) fn arm_undo(app: &super::AppState) {
        *app.last() = Some(super::Last {
            created: Vec::new(),
            sources: Vec::new(),
        });
    }

    #[cfg(test)]
    pub(crate) fn undo_armed(app: &super::AppState) -> bool {
        app.last().is_some()
    }

    /// A conversion that runs until the test drops it.
    #[cfg(test)]
    pub(crate) fn arm_job(app: &super::AppState) {
        *app.job() = Some(super::Job {
            session: 0,
            cancel: Default::default(),
            bounds: None,
            hushed: false,
        });
    }

    #[cfg(test)]
    pub(crate) fn disarm_job(app: &super::AppState) {
        *app.job() = None;
    }
}
pub mod quick;

pub use whirl_app::session::{
    AppState, Handle, Host, Job, Last, OpenLink, activate, ask_for_drop, begin_hold, blur,
    cancel_hold, close, close_wheel, current, drop_kept, notify, on_quit, open, opened_at,
    ring_children, ring_opened, sample, still_held,
};

struct Windows {
    reader: context::Reader,
}

/// The state of the program as it runs on Windows.
pub fn new(loaded: Loaded, host: Box<dyn Host>) -> AppState {
    let shell = Windows {
        reader: context::Reader::start(),
    };
    AppState::new(loaded, host, Box::new(shell))
}

impl Shell for Windows {
    fn wake(&self) {
        window::wake();
    }

    fn show(&self) -> bool {
        let (Some(_), Some(bounds)) = (window::handle(), window::place()) else {
            tracing::warn!("open failed: no window or monitor");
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
        window::handle()
    }

    fn foreground(&self) -> isize {
        window::foreground()
    }

    fn set_foreground(&self, hwnd: isize) {
        window::set_foreground(hwnd);
    }

    fn focus(&self, hwnd: isize) -> bool {
        win::windows::focus(hwnd).is_ok()
    }

    fn button_down(&self) -> bool {
        drag::primary_button_down()
    }

    fn takes_drops(&self) -> bool {
        drop_target::installed()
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
        quick::down(key)
    }

    fn system_down(&self) -> bool {
        // Either Win key.
        quick::down(0x5B) || quick::down(0x5C)
    }

    fn take_escape(&self, mods: u32, on: bool) {
        quick::take_escape(mods, on);
    }

    fn own_desktop(&self) -> bool {
        quick::input_desktop().as_deref() == Some("Default")
    }

    fn let_go(&self) {
        ui::let_go();
    }

    fn mask_release(&self) {
        input::mask();
    }

    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        Ok(win::windows::list_windows()
            .map_err(|_| "Could not list the windows")?
            .into_iter()
            .filter(|w| !w.exe.eq_ignore_ascii_case("whirl.exe"))
            .map(|w| (w.hwnd, w.exe, w.title))
            .collect())
    }

    fn session(&self, app: &AppState, foreground: isize, id: u32) -> Session {
        context::session(&self.reader, app, foreground, id)
    }

    fn kind(&self, action: &SessionAction) -> &'static str {
        run::kind(action)
    }

    fn launches(&self, action: &SessionAction) -> bool {
        run::launches(action)
    }

    fn run(
        &self,
        app: &AppState,
        action: SessionAction,
        taken: Session,
        previous: isize,
    ) -> Result<Option<String>, String> {
        run::run(app, action, taken, previous)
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
        shell::downloads()
    }

    fn pick_files(&self) -> Result<Vec<PathBuf>, String> {
        shell::pick_files()
    }

    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        shell::clipboard_files()
    }

    fn recycle_all(&self, paths: &[PathBuf]) -> Result<usize, String> {
        shell::recycle(paths)
    }

    fn system(&self) -> &dyn Downloader {
        &crate::converter::Windows
    }

    fn tools(&self) -> Result<Tools, Unready> {
        crate::video::tools()
    }

    fn hold_addon(&self, id: &str) -> Result<Held, String> {
        crate::addons::hold(id)
    }

    fn language(&self) -> String {
        language()
    }
}

/// The language Windows is shown in, as "de". "en" if it cannot be said.
fn language() -> String {
    let mut name = [0u16; 85];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(name.get(..length).unwrap_or_default())
        .split('-')
        .next()
        .filter(|l| !l.is_empty())
        .unwrap_or("en")
        .to_owned()
}

/// Makes the wheel window on this thread, which must then run a message loop.
pub fn create(app: &AppState) -> windows::core::Result<HWND> {
    let hwnd = ui::init(app)?;
    drop_target::install(app);
    Ok(hwnd)
}

/// [`open`] by the shortcut, which is then held down.
pub fn press(app: &impl Handle) {
    whirl_app::session::press(app, shell_hotkey::registered().as_deref());
}

/// The left mouse button as the hardware numbers it: the right one when the buttons are swapped.
pub fn mouse_button() -> u16 {
    // SAFETY: only reads a system setting.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 }
}

/// A program around the wheel that does nothing, for tests.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use whirl_core::view::Mode;

    struct NoHost;

    impl Host for NoHost {
        fn set_tooltip(&self, _: &str) {}
        fn set_converting(&self, _: bool) {}
        fn set_undo(&self, _: bool) {}
        fn open_settings(&self) {}
        fn quit(&self) {}
    }

    /// The program with the everyday wheel open as session 1.
    pub fn app() -> AppState {
        let cfg = whirl_core::defaults::defaults();
        let loaded = whirl_core::store::Loaded {
            config: cfg.clone(),
            problem: None,
            bytes: None,
        };
        let app = super::new(loaded, Box::new(NoHost));
        *app.session() = Some(whirl_core::view::config_session(
            &cfg,
            whirl_core::view::Context::Everyday,
            1,
            Mode::Hotkey,
        ));
        app
    }

    pub fn is_open(app: &AppState) -> bool {
        app.session().is_some()
    }

    /// A menu three levels deep with things that cannot be used. No feature offers it.
    pub fn three_levels() -> whirl_core::convert::Menu {
        serde_json::from_str(include_str!(
            "../../crates/app/src/session/three_levels.json"
        ))
        .expect("menu")
    }
}
