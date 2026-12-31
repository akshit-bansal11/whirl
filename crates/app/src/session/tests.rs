use std::sync::atomic::Ordering::SeqCst;

use whirl_core::defaults::defaults;
use std::path::Path;
use std::process::Child;


use super::*;
use crate::converter::{Files, Processes, Tree};

/// What the fake system was asked, and what it answers.
#[derive(Default)]
pub(super) struct Fake {
    calls: Mutex<Vec<&'static str>>,
    front: AtomicIsize,
    refuses: AtomicBool,
    dragging: AtomicBool,
}

const WHEEL: isize = 9;
const DOCUMENT: isize = 4;

impl Fake {
    fn note(&self, call: &'static str) {
        lock(&self.calls).push(call);
    }

    /// The calls since the last time this was asked.
    fn calls(&self) -> Vec<&'static str> {
        std::mem::take(&mut *lock(&self.calls))
    }
}

/// A system that can do nothing with programs and files.
struct System;

impl Processes for System {
    fn hold(&self, _: &Child, _: u64) -> Option<Box<dyn Tree>> {
        None
    }
    fn physical_memory(&self) -> u64 {
        0
    }
    fn running(&self, _: u32) -> bool {
        false
    }
}

impl Files for System {
    fn move_new(&self, _: &Path, _: &Path, _: &str) -> Result<PathBuf, String> {
        Err("No files".to_owned())
    }
    fn recycle(&self, _: &Path) -> bool {
        false
    }
    fn records(&self) -> Option<PathBuf> {
        None
    }
}

impl Downloader for System {
    fn programs(&self) -> PathBuf {
        PathBuf::new()
    }
    fn mark_downloaded(&self, _: &Path) {}
}

struct FakeShell(Arc<Fake>);

impl Shell for FakeShell {
    fn wake(&self) {}
    fn show(&self) -> bool {
        self.0.note("show");
        true
    }
    fn hide(&self) {
        self.0.note("hide");
    }
    fn set_model(&self, _: WheelModel) {}
    fn wheel(&self) -> Option<isize> {
        Some(WHEEL)
    }
    fn foreground(&self) -> isize {
        self.0.front.load(SeqCst)
    }
    fn set_foreground(&self, window: isize) {
        self.0.note("set_foreground");
        if !self.0.refuses.load(SeqCst) {
            self.0.front.store(window, SeqCst);
        }
    }
    fn focus(&self, _: isize) -> bool {
        self.0.note("focus");
        !self.0.refuses.load(SeqCst)
    }
    fn button_down(&self) -> bool {
        self.0.dragging.load(SeqCst)
    }
    fn takes_drops(&self) -> bool {
        true
    }
    fn drag(&self, _: &AppState, _: DragStep) {}
    fn dragging(&self) -> bool {
        self.0.dragging.load(SeqCst)
    }
    fn is_down(&self, _: u16) -> bool {
        false
    }
    fn system_down(&self) -> bool {
        false
    }
    fn take_escape(&self, _: u32, _: bool) {}
    fn own_desktop(&self) -> bool {
        true
    }
    fn let_go(&self) {}
    fn mask_release(&self) {
        self.0.note("mask_release");
    }
    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        Ok(Vec::new())
    }
    fn session(&self, app: &AppState, _: isize, id: u32) -> Session {
        self.0.note("session");
        config_session(&app.config(), Context::Everyday, id, Mode::Hotkey)
    }
    fn kind(&self, _: &SessionAction) -> &'static str {
        "test"
    }
    fn launches(&self, _: &SessionAction) -> bool {
        false
    }
    fn run(
        &self,
        _: &AppState,
        _: SessionAction,
        _: Session,
        _: isize,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn place(&self) -> Option<Bounds> {
        None
    }
    fn show_at(&self, _: Bounds) -> bool {
        self.0.note("show_at");
        true
    }
    fn progress(&self, _: f32) {}
    fn amount(&self, _: String) {}
    fn downloads(&self) -> Result<PathBuf, String> {
        Err("No folder".to_owned())
    }
    fn pick_files(&self) -> Result<Vec<PathBuf>, String> {
        Ok(Vec::new())
    }
    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        Ok(Vec::new())
    }
    fn recycle_all(&self, _: &[PathBuf]) -> Result<usize, String> {
        Ok(0)
    }
    fn system(&self) -> &dyn Downloader {
        &System
    }
    fn tools(&self) -> Result<Tools, Unready> {
        Err(Unready::Missing)
    }
    fn hold_addon(&self, _: &str) -> Result<Held, String> {
        Err("No add-on".to_owned())
    }
    fn language(&self) -> String {
        "en".to_owned()
    }
}

pub(super) struct NoHost;

impl Host for NoHost {
    fn set_tooltip(&self, _: &str) {}
    fn set_converting(&self, _: bool) {}
    fn set_undo(&self, _: bool) {}
    fn open_settings(&self) {}
    fn quit(&self) {}
}

/// The program with nothing open and a document in front.
pub(super) fn closed_with(host: Box<dyn Host>) -> (AppState, Arc<Fake>) {
    let loaded = Loaded {
        config: defaults(),
        problem: None,
        bytes: None,
    };
    let fake = Arc::new(Fake::default());
    fake.front.store(DOCUMENT, SeqCst);
    let shell = Box::new(FakeShell(Arc::clone(&fake)));
    (AppState::new(loaded, host, shell), fake)
}

fn closed() -> (AppState, Arc<Fake>) {
    closed_with(Box::new(NoHost))
}

/// The program with the everyday wheel open as session 1.
pub(super) fn app() -> (AppState, Arc<Fake>) {
    let (app, fake) = closed();
    let session = config_session(&app.config(), Context::Everyday, 1, Mode::Hotkey);
    *app.session() = Some(session);
    (app, fake)
}

pub(super) fn is_open(app: &AppState) -> bool {
    app.session().is_some()
}

/// A menu three levels deep with things that cannot be used. No feature offers it.
pub(super) fn three_levels() -> whirl_core::convert::Menu {
    serde_json::from_str(include_str!("three_levels.json")).expect("menu")
}

fn item(slot: u8, child: Option<u8>) -> ItemRef {
    ItemRef {
        set: "everyday".to_owned(),
        slot,
        child,
        sub: None,
    }
}

#[test]
fn a_blur_leaves_a_wheel_that_got_the_keyboard_after_a_drop() {
    let (app, fake) = app();
    drop_kept(&app, 1);
    assert_eq!(fake.calls(), ["focus"]);
    blur(&app);
    assert!(is_open(&app));
    // A ring opened since: a click elsewhere closes it, as before.
    app.kept.store(0, Ordering::Relaxed);
    blur(&app);
    assert!(!is_open(&app));
}

#[test]
fn only_a_wheel_with_a_note_survives_a_blur() {
    let mut model = WheelModel {
        session: 1,
        mode: Mode::Hotkey,
        title: String::new(),
        waiting: true,
        sets: Vec::new(),
        active_set: 0,
        note: None,
        loading: None,
    };
    assert!(!is_notice(&model));
    model.note = Some(Note {
        text: String::new(),
        undo: false,
    });
    assert!(is_notice(&model));
}

#[test]
fn a_refused_focus_is_tried_once_more() {
    let front = std::cell::Cell::new(1);
    assert!(take_keyboard(
        5,
        || front.set(5),
        || panic!("retried"),
        || front.get()
    ));
    front.set(1);
    assert!(take_keyboard(5, || {}, || front.set(5), || front.get()));
    front.set(1);
    assert!(!take_keyboard(5, || {}, || {}, || front.get()));
}

#[test]
fn a_refused_keyboard_closes_the_wheel() {
    let (app, fake) = closed();
    fake.refuses.store(true, SeqCst);
    toggle(&app, None);
    assert!(!is_open(&app));
    // The context is read before the wheel is shown and asks for the keyboard.
    assert_eq!(
        fake.calls(),
        ["session", "show", "set_foreground", "focus", "hide"]
    );
}

#[test]
fn a_toggle_during_a_drag_keeps_the_wheel() {
    let (app, fake) = app();
    fake.dragging.store(true, SeqCst);
    toggle(&app, None);
    assert_eq!(current(&app), Some(1));
    assert!(fake.calls().is_empty());
}

#[test]
fn focus_returns_before_the_release_of_alt_is_masked() {
    let (app, fake) = closed();
    toggle(&app, Some((1, 0x51)));
    fake.calls();
    close(&app, "test");
    assert_eq!(fake.calls(), ["hide", "set_foreground", "mask_release"]);
    assert_eq!(fake.front.load(SeqCst), DOCUMENT);
}

#[test]
fn a_hold_whose_key_is_up_does_not_run() {
    let (app, _) = app();
    // Clear the clipboard history.
    let item = item(6, Some(1));
    begin_hold(&app, 1, item.clone(), 0x0D).expect("held");
    std::thread::sleep(std::time::Duration::from_millis(1600));
    assert!(activate(&app, 1, &item).is_err());
    assert!(is_open(&app));
}

#[test]
fn nothing_opens_or_runs_while_quitting() {
    let (app, _) = app();
    app.set_quitting(true);
    // An item that does not exist: only the gate makes this succeed.
    let item = item(99, None);
    assert!(activate(&app, 1, &item).is_ok());
    app.session().take();
    toggle(&app, None);
    assert!(!is_open(&app));
    app.set_quitting(false);
    assert!(activate(&app, 1, &item).is_err());
}

#[test]
fn only_one_action_runs_at_a_time() {
    let flag = Arc::default();
    let first = Running::claim(&flag);
    assert!(first.is_some());
    assert!(Running::claim(&flag).is_none());
    drop(first);
    assert!(Running::claim(&flag).is_some());
}

#[test]
fn only_the_open_wheel_is_held_by_the_shortcut() {
    let (app, _) = app();
    *lock(&app.quick) = Some(crate::quick::Quick {
        session: 2,
        chord: (1, 0x51),
    });
    assert_eq!(quick::chord(&app), None);
    *lock(&app.quick) = Some(crate::quick::Quick {
        session: 1,
        chord: (1, 0x51),
    });
    assert_eq!(quick::chord(&app), Some((1, 0x51)));
    close(&app, "test");
    assert!(lock(&app.quick).is_none());
}
