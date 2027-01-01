//! The item in the menu bar and its menu, and what the wheel asks of the program around it.

use std::cell::RefCell;

use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};

use objc2::runtime::{AnyObject, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use whirl_app::session::{self, AppState, Host, converting};

use super::sys::{Id, guard, ns, on_main};
use super::{access, hotkey, launch, picker, ui};

const NO_SETTINGS: &str = "The settings window is not on macOS yet";

#[derive(Clone, Copy)]
struct Items {
    button: Id,
    cancel: Id,
    undo: Id,
}

thread_local! {
    static ITEMS: RefCell<Option<Items>> = const { RefCell::new(None) };
}

pub struct Menu;

/// What the menu entries and the picker are sent to.
static TARGET: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";

/// Has the main thread show the file picker. From any other thread.
pub fn ask_for_files() {
    let target = TARGET.load(Ordering::Relaxed);
    if !target.is_null() {
        // SAFETY: our own target, never released, which has this action.
        unsafe {
            let _: () = msg_send![target, performSelectorOnMainThread: sel!(pickFiles:), withObject: std::ptr::null_mut::<AnyObject>(), waitUntilDone: false];
        }
    }
}

/// The licences of what the program is made of, in the bundle or beside the program.
fn notices() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let beside = program.parent()?;
    [
        beside.join(NOTICES),
        beside.join("../Resources").join(NOTICES),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn set_hidden(pick: fn(Items) -> Id, hidden: bool) {
    if let Some(items) = ITEMS.with_borrow(|items| *items) {
        // SAFETY: a menu item that is never released.
        unsafe {
            let _: () = msg_send![pick(items), setHidden: hidden];
        }
    }
}

/// Says in a wheel why something is not there, after what is going on now.
fn say(text: &'static str) {
    if let Some(app) = ui::app() {
        app.post(move |app| session::notify(app, text.to_owned()));
    }
}

/// For the run that drives the app, until a window shows these: what the settings would be told.
#[cfg(feature = "e2e")]
fn report(app: AppState) {
    use super::settings::app::MacSettings;
    use whirl_app::settings::App as _;

    std::thread::spawn(move || {
        let settings = MacSettings(app);
        if let Ok(on) = std::env::var("WHIRL_E2E_AUTOSTART")
            && let Err(why) = settings.set_autostart(on == "on")
        {
            tracing::warn!("autostart not changed: {why}");
        }
        tracing::info!(
            "settings apps={} programs={} autostart={}",
            settings.apps().map_or(0, |apps| apps.len()),
            settings.programs().len(),
            settings.autostart() == Ok(true),
        );
    });
}

impl Host for Menu {
    fn set_tooltip(&self, text: &str) {
        if let Some(items) = ITEMS.with_borrow(|items| *items) {
            // SAFETY: the button of our own status item.
            unsafe {
                let _: () = msg_send![items.button, setToolTip: &*ns(text)];
            }
        }
    }

    fn set_converting(&self, converting: bool) {
        set_hidden(|items| items.cancel, !converting);
    }

    fn set_undo(&self, available: bool) {
        set_hidden(|items| items.undo, !available);
    }

    fn open_settings(&self) {
        tracing::info!("settings asked");
        #[cfg(feature = "e2e")]
        if let Some(app) = ui::app() {
            report(app);
        }
        say(NO_SETTINGS);
    }

    fn open_addons(&self) {
        say("The settings window with the Add-ons page is not on macOS yet");
    }

    fn quit(&self) {
        on_main(|| {
            if let Some(shortcut) = hotkey::registered() {
                let _ = hotkey::release(&shortcut);
            }
            tracing::info!("quit");
            std::process::exit(0);
        });
    }
}

fn act(command: impl FnOnce(&AppState)) {
    if let Some(app) = ui::app() {
        command(&app);
    }
}

extern "C-unwind" fn open(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| act(session::open));
}

extern "C-unwind" fn undo(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| act(converting::undo));
}

extern "C-unwind" fn cancel(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| act(converting::cancel));
}

extern "C-unwind" fn accessibility(_: *mut AnyObject, _: Sel, _: Id) {
    guard(access::open_settings);
}

extern "C-unwind" fn licences(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| {
        let opened = notices().is_some_and(|path| launch::open(&path.to_string_lossy()).is_ok());
        if !opened {
            tracing::warn!("licences did not open");
        }
    });
}

extern "C-unwind" fn quit(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| {
        act(|app| {
            if !app.quitting() {
                app.set_quitting(true);
                app.post(converting::quit);
            }
        });
    });
}

/// Puts the item into the menu bar. Once, on the main thread.
pub fn create(app: &AppState) {
    let Some(mut class) = ClassBuilder::new(c"WhirlMenu", class!(NSObject)) else {
        return;
    };
    type Action = extern "C-unwind" fn(*mut AnyObject, Sel, Id);
    let actions: [(Sel, Action); 7] = [
        (sel!(openWhirl:), open),
        (sel!(undoLast:), undo),
        (sel!(cancelRun:), cancel),
        (sel!(quitWhirl:), quit),
        (sel!(openAccessibility:), accessibility),
        (sel!(openLicences:), licences),
        (sel!(pickFiles:), picker::show),
    ];
    // SAFETY: each takes the menu item that sent it, as an action does.
    unsafe {
        for (selector, function) in actions {
            class.add_method(selector, function);
        }
    }
    let class = class.register();
    // SAFETY: AppKit objects made on the main thread. The item, its menu and the target are never
    // released.
    unsafe {
        let target: Id = msg_send![class, new];
        TARGET.store(target, Ordering::Relaxed);
        let bar: Id = msg_send![class!(NSStatusBar), systemStatusBar];
        // -1 is as wide as its title.
        let item: Id = msg_send![bar, statusItemWithLength: -1.0f64];
        let item: Id = msg_send![item, retain];
        let button: Id = msg_send![item, button];
        let _: () = msg_send![button, setTitle: &*ns("Whirl")];
        let menu: Id = msg_send![class!(NSMenu), new];
        let _: () = msg_send![menu, setAutoenablesItems: false];
        let add = |title: &str, action: Option<Sel>| {
            let entry: Id = msg_send![class!(NSMenuItem), new];
            let _: () = msg_send![entry, setTitle: &*ns(title)];
            if let Some(action) = action {
                let _: () = msg_send![entry, setTarget: target];
                let _: () = msg_send![entry, setAction: action];
            } else {
                let _: () = msg_send![entry, setEnabled: false];
            }
            let _: () = msg_send![menu, addItem: entry];
            entry
        };
        add("Open Whirl", Some(sel!(openWhirl:)));
        let undo = add("Undo last conversion", Some(sel!(undoLast:)));
        let cancel = add("Cancel conversion", Some(sel!(cancelRun:)));
        let _: () = msg_send![undo, setHidden: true];
        let _: () = msg_send![cancel, setHidden: true];
        add("Settings", None);
        add(NO_SETTINGS, None);
        add("Accessibility settings", Some(sel!(openAccessibility:)));
        if notices().is_some() {
            add("Licences", Some(sel!(openLicences:)));
        }
        add("Quit", Some(sel!(quitWhirl:)));
        let _: () = msg_send![item, setMenu: menu];
        ITEMS.with_borrow_mut(|items| {
            *items = Some(Items {
                button,
                cancel,
                undo,
            });
        });
    }
    let shortcut = app.config().hotkey.clone();
    Menu.set_tooltip(&format!("Whirl ({shortcut})"));
}
