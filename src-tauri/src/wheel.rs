//! The Windows side of a wheel session. The rules of one are in `whirl_app::session`; here is what
//! only Windows can do for them.

use whirl_app::session::{DragStep, Shell};
use whirl_core::config::ConvertSource;
use whirl_core::convert::ConvertOp;
use whirl_core::store::Loaded;
use whirl_core::view::{Session, SessionAction, WheelModel};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::{context, drag, drop_target, input, run, shell_hotkey, ui, window};

pub mod converting;
pub mod quick;

pub use converting::open_for;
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

    fn convert(&self, app: &AppState, id: u32, op: ConvertOp) -> Result<(), String> {
        converting::start(app, app, id, op)
    }

    fn convert_from(&self, app: &AppState, source: ConvertSource) {
        converting::from_source(app, source);
    }

    fn wind_down(&self, app: &AppState) {
        converting::wind_down(app);
    }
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
        serde_json::from_str(
            r#"{"pages":[{"title":"Formats","items":[
            {"id":"up","label":"Upscale","icon":"Image","choose":true,"options":[
                {"id":"2x","label":"2x","options":[{"id":"2x:a","label":"Photo"}]},
                {"id":"4x","label":"4x","note":"8000 x 6000 px","options":[
                    {"id":"4x:a","label":"Photo"},
                    {"id":"4x:b","label":"Anime"},
                    {"id":"4x:c","label":"Sharp","off":"Needs 8 GB"}]},
                {"id":"8x","label":"8x","off":"Too large"}]},
            {"id":"png","label":"PNG","icon":"Image"},
            {"id":"crop","label":"Crop","icon":"Image","off":"One file only"}]}]}"#,
        )
        .expect("menu")
    }
}
