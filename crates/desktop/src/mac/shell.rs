//! The macOS side of a wheel session. The rules of one are in `whirl_app::session`; here is what
//! only the system can do for them.
//!
//! A "window" of the rules is the panel's number, or another program as its process number below
//! zero: the panel never takes the place of the program in front.

use std::path::PathBuf;

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::addons::Held;
use whirl_app::run::Launch;
use whirl_app::session::{self, AppState, DragStep, Shell};
use whirl_app::video::{Downloader, Tools, Unready};
use whirl_core::config::Look;
use whirl_core::layout::Bounds;
use whirl_core::store::Loaded;
use whirl_core::view::{Context, Mode, Session, WheelModel, config_session};

use super::sys::{Id, items, on_main, text};
use super::{access, ax, drag, files, hotkey, launch, panel, picker, tray, ui};

pub struct Mac;

/// The state of the program as it runs on macOS.
pub fn new(loaded: Loaded) -> AppState {
    AppState::new(loaded, Box::new(tray::Menu), Box::new(Mac))
}

pub(super) fn workspace() -> Id {
    // SAFETY: the shared workspace of the system.
    unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] }
}

/// The program in front: its process number and its bundle's name.
pub(super) fn front() -> (i32, Option<String>) {
    autoreleasepool(|_| {
        // SAFETY: reads two properties; a nil program gives 0 and nil.
        unsafe {
            let program: Id = msg_send![workspace(), frontmostApplication];
            if program.is_null() {
                return (0, None);
            }
            let number: i32 = msg_send![program, processIdentifier];
            let bundle: Id = msg_send![program, bundleIdentifier];
            (number, text(bundle))
        }
    })
}

/// The process numbers of every running program, without Whirl.
pub(super) fn running() -> Vec<i32> {
    // SAFETY: reads the list of running programs and the number of each.
    unsafe {
        let all: Id = msg_send![workspace(), runningApplications];
        items(all)
            .into_iter()
            .map(|program| msg_send![program, processIdentifier])
            .filter(|&number: &i32| number.unsigned_abs() != std::process::id())
            .collect()
    }
}

/// What a program is called: the one name by which the settings list it, Switch finds it and, in
/// lower case, its app wheel is chosen.
fn name_of(program: Id) -> Option<String> {
    // SAFETY: reads a property; a nil program gives nil.
    let name: Id = unsafe { msg_send![program, localizedName] };
    text(name)
}

/// The name of the program with this process number, as app wheels hold it.
fn app_wheel_name(number: i32) -> Option<String> {
    autoreleasepool(|_| {
        // SAFETY: a program that has ended gives nil.
        let program: Id = unsafe {
            msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: number]
        };
        name_of(program).map(|name| name.to_lowercase())
    })
}

/// The programs that have a place in the Dock, without Whirl.
pub(super) fn programs() -> Vec<(i32, String)> {
    // SAFETY: reads the list of running programs and three properties of each.
    unsafe {
        let all: Id = msg_send![workspace(), runningApplications];
        items(all)
            .into_iter()
            .filter_map(|program| {
                let policy: isize = msg_send![program, activationPolicy];
                let number: i32 = msg_send![program, processIdentifier];
                let other = policy == 0 && number.unsigned_abs() != std::process::id();
                other.then(|| Some((number, name_of(program)?))).flatten()
            })
            .collect()
    }
}

/// Brings the program of `window` to the front, and the window itself first when it names one.
/// False when it is gone or refuses.
pub(super) fn activate(window: isize) -> bool {
    let program = if -window >= launch::LISTED {
        match ax::raise((-window - launch::LISTED) as usize) {
            Some(program) => program,
            None => return false,
        }
    } else {
        (-window) as i32
    };
    // SAFETY: a program that has ended gives nil, which takes the message and says false. 2 is
    // "also over other programs".
    unsafe {
        let program: Id = msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: program];
        msg_send![program, activateWithOptions: 2usize]
    }
}

impl Shell for Mac {
    fn wake(&self) {
        on_main(|| {
            if let Some(app) = ui::app() {
                app.run_queued();
            }
        });
    }

    fn set_look(&self, look: &Look) {
        ui::set_look(look);
    }

    fn show(&self) -> bool {
        let Some((bounds, scale)) = panel::place() else {
            tracing::warn!("open failed: no screen");
            return false;
        };
        ui::show(bounds, scale)
    }

    fn hide(&self) {
        ui::close();
    }

    fn set_model(&self, model: WheelModel) {
        ui::set_model(model);
    }

    fn wheel(&self) -> Option<isize> {
        Some(panel::number()).filter(|&number| number > 0)
    }

    fn foreground(&self) -> isize {
        if panel::is_key() {
            panel::number()
        } else {
            -(front().0 as isize)
        }
    }

    fn set_foreground(&self, window: isize) {
        if window == panel::number() {
            panel::make_key();
        } else if window < 0 && front().0 as isize != -window {
            activate(window);
        }
    }

    fn focus(&self, window: isize) -> bool {
        self.set_foreground(window);
        window != panel::number() || panel::is_key()
    }

    fn button_down(&self) -> bool {
        hotkey::buttons() & 1 != 0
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
        hotkey::is_down(key)
    }

    fn system_down(&self) -> bool {
        // Command.
        hotkey::is_down(0x5B)
    }

    fn take_escape(&self, mods: u32, on: bool) {
        hotkey::take_escape(mods, on);
    }

    fn own_desktop(&self) -> bool {
        // The lock screen is this program's.
        front().1.as_deref() != Some("com.apple.loginwindow")
    }

    fn let_go(&self) {
        ui::let_go();
    }

    /// A release of Option opens no menu on macOS.
    fn mask_release(&self) {}

    /// Each window with its title when Accessibility is on, else the programs: titles need it, and
    /// listing them is not worth asking for it.
    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        autoreleasepool(|_| {
            ax::forget();
            let trusted = access::trusted();
            let mut all = Vec::new();
            for (number, name) in programs() {
                let listed = if trusted {
                    ax::windows(number)
                } else {
                    Vec::new()
                };
                if listed.is_empty() {
                    all.push((-(number as isize), name.clone(), name));
                    continue;
                }
                for (at, title) in listed {
                    all.push((-(launch::LISTED + at as isize), name.clone(), title));
                }
            }
            #[cfg(feature = "e2e")]
            tracing::info!(
                "windows={} titled={}",
                all.len(),
                all.iter().filter(|(_, name, title)| name != title).count()
            );
            Ok(all)
        })
    }

    /// Selected text gets the text wheel, when Accessibility is on: opening the wheel never asks.
    fn session(&self, app: &AppState, foreground: isize, id: u32) -> Session {
        let selection = (foreground < 0 && access::trusted())
            .then(|| autoreleasepool(|_| ax::selection()))
            .flatten();
        let program = i32::try_from(-foreground).ok().filter(|&number| number > 0);
        let exe = program.and_then(app_wheel_name);
        let config = app.config();
        let context = session::choose(&config, selection.as_deref(), exe.as_deref());
        let kind = match context {
            Context::Text => "text",
            Context::App(_) => "app",
            Context::Everyday => "everyday",
        };
        tracing::info!("context kind={kind}");
        let mut session = config_session(&config, context, id, Mode::Hotkey);
        session.selection = selection;
        session
    }

    fn launcher(&self) -> &dyn Launch {
        &launch::Apps
    }

    fn place(&self) -> Option<Bounds> {
        panel::place().map(|(bounds, _)| bounds)
    }

    fn show_at(&self, bounds: Bounds) -> bool {
        // The pixels of a point of the screen those bounds are on are those of the pointer's
        // screen in all but a move between screens, where the picture is scaled by the layer.
        let scale = panel::place().map_or(1.0, |(_, scale)| scale);
        ui::show(bounds, scale)
    }

    fn progress(&self, fraction: f32) {
        ui::progress(fraction);
    }

    fn amount(&self, text: String) {
        ui::amount(text);
    }

    fn downloads(&self) -> Result<PathBuf, String> {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Downloads"))
            .ok_or_else(|| "No Downloads folder".to_owned())
    }

    fn pick_files(&self) -> Result<Vec<PathBuf>, String> {
        Ok(picker::pick(tray::ask_for_files))
    }

    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        Ok(files::clipboard())
    }

    fn recycle_all(&self, paths: &[PathBuf]) -> Result<usize, String> {
        Ok(paths.iter().filter(|path| !files::trash(path)).count())
    }

    fn system(&self) -> &dyn Downloader {
        &files::Mac
    }

    fn tools(&self) -> Result<Tools, Unready> {
        Err(Unready::Why(
            "Downloading from links is not available on macOS yet".to_owned(),
        ))
    }

    fn hold_addon(&self, _id: &str) -> Result<Held, String> {
        Err("Add-ons are not available on macOS yet".to_owned())
    }

    fn language(&self) -> String {
        autoreleasepool(|_| {
            // SAFETY: reads the user's list of languages.
            let first: Id = unsafe {
                let all: Id = msg_send![class!(NSLocale), preferredLanguages];
                msg_send![all, firstObject]
            };
            text(first)
                .and_then(|name| name.split('-').next().map(str::to_owned))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "en".to_owned())
        })
    }
}
