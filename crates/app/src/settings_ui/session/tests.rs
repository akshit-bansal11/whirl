//! The rules of the settings window, against a stand-in for the app. No test waits for a length
//! of time: a timer's end is a call, and a thread's result is taken as it arrives.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use whirl_core::config::{Action, Body, Config};
use whirl_core::convert::Setting;
use whirl_core::defaults::defaults;
use whirl_core::picture_icon::What;
use whirl_core::store;

use super::*;
use crate::places::Places;
use crate::settings::{Icon, TAKEN};
use crate::settings_ui::drag::{Moved, REST_MS, Rest, SLOP};
use crate::settings_ui::form::DELETED;
use crate::settings_ui::form::Tile;
use crate::testing::Temp;

const SAVE: Effect = Effect::Start(Timer::Save, AUTOSAVE_MS);
const STOP: Effect = Effect::Stop(Timer::Save);
const ADDRESS: &str = "https://one.example";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Fake {
    dir: PathBuf,
    config: Mutex<Config>,
    registered: Mutex<Option<String>>,
    /// A shortcut another app has.
    taken: Mutex<String>,
    /// What an icon was asked for.
    asked: Mutex<Vec<What>>,
    removed: Mutex<Vec<String>>,
    /// Why "Start with Windows" cannot be read.
    unread: Mutex<Option<String>>,
    /// Ends a download with what is sent.
    end: Mutex<Receiver<Result<(), String>>>,
    cancelled: AtomicBool,
}

impl App for Fake {
    fn config(&self) -> MutexGuard<'_, Config> {
        lock(&self.config)
    }
    fn places(&self) -> Option<Places> {
        Some(Places {
            config: self.dir.clone(),
            data: self.dir.clone(),
        })
    }
    fn registered(&self) -> Option<String> {
        lock(&self.registered).clone()
    }
    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        if *lock(&self.taken) == hotkey {
            return Err(TAKEN);
        }
        let new = self.registered().as_deref() != Some(hotkey);
        *lock(&self.registered) = Some(hotkey.to_owned());
        Ok(new)
    }
    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        lock(&self.registered).take_if(|held| held == hotkey);
        Ok(())
    }
    fn autostart(&self) -> Result<bool, String> {
        lock(&self.unread).clone().map_or(Ok(false), Err)
    }
    fn set_autostart(&self, _: bool) -> Result<(), String> {
        Err("Not allowed".to_owned())
    }
    fn converter_options(&self) -> Result<Vec<Setting>, String> {
        Ok(Vec::new())
    }
    fn apps(&self) -> Result<Vec<AppChoice>, String> {
        Ok(Vec::new())
    }
    fn downloads(&self) -> Option<String> {
        None
    }
    fn programs(&self) -> Vec<String> {
        Vec::new()
    }
    fn own_icons(&self) -> Vec<Icon> {
        Vec::new()
    }
    fn import_icon(
        &self,
        _: Vec<u8>,
        _: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    ) {
        done(Ok("own:0123456789abcdef".to_owned()));
    }
    fn remove_icon(&self, name: &str, _: &Config) -> Result<(), String> {
        lock(&self.removed).push(name.to_owned());
        Ok(())
    }
    fn request_icon(&self, what: What, _: Box<dyn FnOnce(Result<String, String>) + Send>) {
        lock(&self.asked).push(what);
    }
    fn addon_dir(&self) -> Option<PathBuf> {
        Some(self.dir.join("addons"))
    }
    fn download_addon(
        &self,
        _: &str,
        cancelled: &AtomicBool,
        on: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        on(12, 33);
        let end = lock(&self.end);
        loop {
            if cancelled.load(Ordering::SeqCst) {
                self.cancelled.store(true, Ordering::SeqCst);
                return Err(crate::addons::CANCELLED.to_owned());
            }
            match end.recv_timeout(Duration::from_millis(10)) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("The test ended".to_owned()),
            }
        }
    }
}

struct Window {
    session: Session,
    app: Arc<Fake>,
    results: Receiver<Work>,
    end: mpsc::Sender<Result<(), String>>,
    // Last: removed once the session is gone.
    _dir: Temp,
}

impl Window {
    fn name(&mut self, name: &str) -> Vec<Effect> {
        self.session
            .change(Field::Name, Value::Text(name.to_owned()))
    }

    fn address(&mut self, address: &str) -> Vec<Effect> {
        self.session
            .change(Field::Value(None), Value::Text(address.to_owned()))
    }

    fn save(&mut self) -> Vec<Effect> {
        self.session.timer(Timer::Save)
    }

    fn file(&self) -> Config {
        store::load(&self.app.dir).config
    }

    /// Changes the file behind the window's back.
    fn outside(&self) -> Config {
        let mut config = self.file();
        config.sets[0].name = "Outside".to_owned();
        store::save(&self.app.dir, &config).expect("outside");
        config
    }

    /// The answer to the icon asked for at the last load.
    fn arrival(&self) -> Work {
        Work::Icon(
            self.session.generation,
            site(ADDRESS),
            "lib:globe".to_owned(),
            Ok("auto:0123456789abcdef".to_owned()),
        )
    }

    /// The next result of this kind that a thread sends.
    fn next(&self, wanted: fn(&Work) -> bool) -> Work {
        loop {
            let work = self
                .results
                .recv_timeout(Duration::from_secs(30))
                .expect("a result");
            if wanted(&work) {
                return work;
            }
        }
    }
}

fn label(config: &Config) -> &str {
    &config.sets[0].slots[0].label
}

fn icon(config: &Config) -> &str {
    &config.sets[0].slots[0].icon
}

fn open_with(name: &str, config: Config) -> Window {
    let dir = Temp::new(&format!("session-{name}"));
    store::save(dir.path(), &config).expect("config");
    let (end, ended) = mpsc::channel();
    let app = Arc::new(Fake {
        dir: dir.path().to_owned(),
        config: Mutex::new(config),
        registered: Mutex::new(None),
        taken: Mutex::default(),
        asked: Mutex::default(),
        removed: Mutex::default(),
        unread: Mutex::default(),
        end: Mutex::new(ended),
        cancelled: AtomicBool::new(false),
    });
    let (send, results) = mpsc::channel();
    let send = Mutex::new(send);
    let post: Post = Arc::new(move |work| {
        let _ = lock(&send).send(work);
    });
    let mut session = Session::new(app.clone(), post);
    assert_eq!(session.load(None), [STOP]);
    Window {
        session,
        app,
        results,
        end,
        _dir: dir,
    }
}

fn open(name: &str) -> Window {
    open_with(name, defaults())
}

/// With a website item in the first place.
fn website(name: &str) -> Window {
    let mut config = defaults();
    let mut item = Tile::Website.slot();
    item.body = Body::Action(Action::Open {
        target: ADDRESS.to_owned(),
    });
    config.sets[0].slots[0] = item;
    open_with(name, config)
}

fn site(address: &str) -> What {
    What::of(&Action::Open {
        target: address.to_owned(),
    })
    .expect("a site")
}

#[test]
fn an_edit_waits_for_its_timer_and_each_edit_starts_the_wait_over() {
    let mut w = open("autosave");
    let before = w.file();
    assert_eq!(w.name("One"), [SAVE, Effect::Refresh]);
    assert_eq!(w.name("Two"), [SAVE, Effect::Refresh]);
    assert_eq!(w.file(), before);
    assert_eq!(w.session.view().status, "");
    assert_eq!(w.save(), [STOP, Effect::Refresh]);
    assert_eq!(label(&w.file()), "Two");
    assert_eq!(w.session.view().status, "Saved");
    // What changes nothing starts no wait.
    assert_eq!(w.name("Two"), [Effect::Refresh]);
}

#[test]
fn an_invalid_field_is_not_saved_and_the_file_stays() {
    let mut w = open("invalid");
    let before = w.file();
    w.name("");
    w.save();
    assert_eq!(w.file(), before);
    let view = w.session.view();
    assert_eq!(view.status, "Not saved");
    assert!(!view.banner.is_empty());
    assert!(view.announce.expect("said").contains("Not saved"));
    // Said once.
    assert_eq!(w.session.view().announce, None);
}

#[test]
fn closing_saves_what_waits_and_stops_the_timer() {
    let mut w = open("close");
    w.name("Closed");
    assert_eq!(w.session.close_request(), [STOP, Effect::Close]);
    assert_eq!(label(&w.file()), "Closed");
}

#[test]
fn closing_asks_about_what_cannot_be_saved_and_a_fix_calls_it_off() {
    let mut w = open("ask");
    let before = w.file();
    w.name("");
    assert_eq!(w.session.close_request(), [STOP, Effect::FocusKeep]);
    let view = w.session.view();
    assert!(view.asking && view.banner.starts_with("Close without saving?"));
    assert_eq!(w.file(), before);
    w.name("Good");
    assert_eq!(w.save(), [STOP, Effect::Kept, Effect::Refresh]);
    assert!(!w.session.view().asking);
}

#[test]
fn keeping_on_editing_starts_the_wait_again_and_tells_who_waits() {
    let mut w = open("keep");
    w.name("");
    w.session.close_request();
    let kept = [Effect::FocusWheel, SAVE, Effect::Kept, Effect::Refresh];
    assert_eq!(w.session.keep_editing(), kept);
    assert!(!w.session.view().asking);
    // Escape while asked, with an edit that was refused, keeps editing too.
    w.session.close_request();
    assert_eq!(w.session.escape(), kept);
}

#[test]
fn a_second_escape_discards_only_what_is_half_typed() {
    let mut w = website("typed");
    let before = w.file();
    assert_eq!(w.address("https:/"), [Effect::Refresh]);
    assert_eq!(w.session.view().status, "Not saved");
    assert_eq!(w.session.escape(), [Effect::CloseRequest]);
    assert_eq!(w.session.close_request(), [STOP, Effect::FocusKeep]);
    assert_eq!(w.session.escape(), [Effect::Discard]);
    assert_eq!(w.file(), before);
}

#[test]
fn a_save_that_leaves_half_typed_text_does_not_answer_the_question() {
    let mut w = website("still");
    w.address("https:/");
    w.session.close_request();
    w.name("Other");
    assert_eq!(w.save(), [STOP, Effect::Refresh]);
    assert_eq!(label(&w.file()), "Other");
    assert!(w.session.view().asking);
}

#[test]
fn escape_closes_what_is_open_first() {
    let mut w = open("escape");
    w.session.press(Cmd::NewWheel);
    assert_eq!(w.session.escape(), [Effect::Refresh]);
    assert!(w.session.model().expect("model").new_wheel.is_none());
    assert_eq!(w.session.escape(), [Effect::CloseRequest]);
}

#[test]
fn a_shutdown_writes_the_last_valid_edit() {
    let mut w = open("shutdown");
    w.name("Good");
    w.name("");
    assert!(w.session.holds_valid());
    assert_eq!(w.session.shutdown(), [STOP]);
    assert_eq!(label(&w.file()), "Good");
    // Once saved, there is nothing older to write over it.
    w.name("Later");
    w.save();
    assert!(!w.session.holds_valid());
}

#[test]
fn a_file_changed_outside_is_not_written_over_until_reload() {
    let mut w = open("outside");
    w.name("Mine");
    let theirs = w.outside();
    w.save();
    assert_eq!(w.file(), theirs);
    let view = w.session.view();
    assert!(view.reload && view.banner.contains(CHANGED));
    // Not read again by itself while an edit is not saved.
    assert_eq!(w.session.shown_again(), []);
    assert_eq!(w.session.load(None), [STOP]);
    assert_eq!(w.session.editing(), Some(theirs));
    assert!(!w.session.view().reload);
}

#[test]
fn asked_for_again_the_file_is_read_only_when_it_changed() {
    let mut w = open("again");
    w.name("One");
    w.save();
    assert_eq!(w.session.shown_again(), []);
    w.outside();
    assert_eq!(w.session.shown_again(), [Effect::Load]);
}

#[test]
fn a_file_that_cannot_be_read_offers_retry() {
    let mut w = open("unread");
    let file = w.app.dir.join("config.json");
    fs::remove_file(&file).expect("remove");
    fs::create_dir(&file).expect("a folder in its place");
    w.session.load(None);
    assert!(w.session.model().is_none());
    let view = w.session.view();
    assert!(view.rows.is_empty() && view.undo.is_none());
    assert!(matches!(
        view.panel.last(),
        Some(Item::Button {
            cmd: Cmd::Retry,
            ..
        })
    ));
    assert_eq!(w.session.press(Cmd::Retry), [Effect::Load]);
    // With nothing loaded there is nothing to edit or save.
    assert_eq!(w.name("x"), []);
    assert_eq!(w.session.close_request(), [STOP, Effect::Close]);
}

#[test]
fn a_shortcut_that_is_taken_keeps_the_old_one_and_the_old_file() {
    let mut w = open("taken");
    let before = w.file();
    "Ctrl+Alt+KeyK".clone_into(&mut lock(&w.app.taken));
    w.session
        .record(Field::Shortcut, [true, true, false, false], "KeyK");
    w.save();
    assert_eq!(w.file(), before);
    assert_eq!(w.app.registered(), Some(before.hotkey));
    assert!(w.session.view().banner.contains(TAKEN));
}

#[test]
fn a_refused_write_gives_the_new_shortcut_back() {
    let mut w = open("refused");
    let old = w.file().hotkey;
    w.session
        .record(Field::Shortcut, [true, true, false, false], "KeyK");
    w.outside();
    w.save();
    assert_eq!(w.app.registered(), Some(old.clone()));
    assert_eq!(w.file().hotkey, old);
}

#[test]
fn undo_gives_back_exactly_the_earlier_config() {
    let mut w = open("undo");
    let first = w.session.editing().expect("config");
    w.name("One");
    let second = w.session.editing().expect("config");
    w.session.press(Cmd::Delete);
    assert_eq!(w.session.undo(), [SAVE, Effect::Refresh]);
    assert_eq!(w.session.editing(), Some(second));
    // Ctrl+Z in a recorder is Undo, not a shortcut.
    w.session
        .record(Field::Shortcut, [true, false, false, false], "KeyZ");
    assert_eq!(w.session.editing(), Some(first));
}

#[test]
fn a_site_is_asked_once_its_field_is_left_and_the_save_is_written() {
    let mut w = website("ask-site");
    assert_eq!(*lock(&w.app.asked), [site(ADDRESS)]);
    w.address("https://two.example");
    assert_eq!(
        w.session.field_left(Keyboard::Ours(None)),
        [SAVE, Effect::Refresh]
    );
    // Not before the file says website icons are on for this.
    assert_eq!(lock(&w.app.asked).len(), 1);
    w.save();
    assert_eq!(
        *lock(&w.app.asked),
        [site(ADDRESS), site("https://two.example")]
    );
}

#[test]
fn a_field_left_while_closing_is_in_question_is_no_answer() {
    let mut w = website("left");
    w.name("");
    w.address("https://two.example");
    w.session.close_request();
    assert_eq!(w.session.field_left(Keyboard::Ours(None)), []);
    // Enter in the field is one.
    assert!(!w.session.enter_field().is_empty());
}

#[test]
fn a_late_icon_does_not_land_on_what_changed_meanwhile() {
    let mut w = website("late");
    w.address("https://two.example");
    let edited = w.session.editing();
    assert_eq!(w.session.work(w.arrival()), [Effect::Refresh]);
    assert_eq!(w.session.editing(), edited);
}

#[test]
fn what_was_asked_before_a_reload_is_dropped() {
    let mut w = website("generation");
    let old = w.arrival();
    w.session.import(b"<svg/>".to_vec(), true);
    let imported = w.next(|w| matches!(w, Work::Imported(..)));
    w.session.load(None);
    let read = w.session.editing();
    assert_eq!(w.session.work(old), []);
    assert_eq!(w.session.work(imported), [Effect::Refresh]);
    assert_eq!(w.session.editing(), read);
}

#[test]
fn an_icon_that_arrives_is_saved() {
    let mut w = website("arrived");
    let done = w.session.work(w.arrival());
    assert_eq!(done, [SAVE, Effect::Refresh]);
    w.save();
    assert_eq!(icon(&w.file()), "auto:0123456789abcdef");
}

#[test]
fn an_imported_icon_goes_to_the_item_it_was_made_for() {
    let mut w = open("import");
    w.session.import(b"<svg/>".to_vec(), true);
    // Another place is selected before it is done.
    w.session.key(wheel::keys::RIGHT, false);
    let done = w.next(|w| matches!(w, Work::Imported(..)));
    assert_eq!(w.session.work(done), [SAVE, Effect::Refresh]);
    let config = w.session.editing().expect("config");
    assert_eq!(icon(&config), "own:0123456789abcdef");
}

#[test]
fn dialogs_the_clipboard_and_shell_calls_are_left_to_the_window() {
    let mut w = open("effects");
    let pick = |folder, then| vec![Effect::PickPath { folder, then }];
    let asked = w.session.asked().expect("an item");
    let icon = Pick::Icon(asked);
    assert_eq!(w.session.press(Cmd::ChooseIcon), pick(false, icon.clone()));
    let folder = w.session.change(Field::OutputFolder, Value::Index(2));
    assert_eq!(folder, pick(true, Pick::Folder));
    assert_eq!(w.session.picked(Pick::Folder, None), [Effect::Refresh]);
    assert_eq!(w.session.picked(icon, None), []);
    assert_eq!(w.session.press(Cmd::PasteSvg), [Effect::PasteSvg]);
    w.session.pasted("words".to_owned());
    assert!(w.session.view().hint.contains("no SVG"));
    assert_eq!(w.session.press(Cmd::NewForApp), [Effect::ListPrograms]);
    assert_eq!(
        w.session.forget_icon("own:0123456789abcdef"),
        [Effect::RemoveIcon("own:0123456789abcdef".to_owned())]
    );
    assert!(lock(&w.app.removed).is_empty());
    w.session.change(Field::Autostart, Value::Index(1));
    assert!(!w.session.model().expect("model").autostart);
}

#[test]
fn a_download_goes_on_over_a_reload_and_is_waited_for_at_the_end() {
    let mut w = open("kept-download");
    w.session.press(Cmd::Addon(0));
    w.next(|w| matches!(w, Work::Progress(..)));
    w.session.load(None);
    assert_eq!(w.session.model().expect("model").addons.queue, [0]);
    assert!(!w.app.cancelled.load(Ordering::SeqCst));
    assert_eq!(w.session.destroy(), [STOP]);
    // Already so when `destroy` returns: the thread was joined.
    assert!(w.app.cancelled.load(Ordering::SeqCst));
}

#[test]
fn a_download_shows_how_far_it_is_and_ends() {
    let mut w = open("download");
    w.session.press(Cmd::General);
    w.session.press(Cmd::Addons);
    w.session.press(Cmd::Addon(1));
    let moved = w.next(|w| matches!(w, Work::Progress(..)));
    assert_eq!(w.session.work(moved), [Effect::Progress]);
    assert!(w.session.progress_items().is_some());
    w.end.send(Ok(())).expect("end");
    let done = w.next(|w| matches!(w, Work::Downloaded(..)));
    assert_eq!(w.session.work(done), [Effect::Refresh]);
    assert!(w.session.model().expect("model").addons.queue.is_empty());
}

#[test]
fn a_second_escape_keeps_a_refused_edit_beside_half_typed_text() {
    let mut w = website("both");
    w.name("");
    w.address("https:/");
    w.session.close_request();
    let kept = [Effect::FocusWheel, SAVE, Effect::Kept, Effect::Refresh];
    assert_eq!(w.session.escape(), kept);
}

#[test]
fn a_shutdown_after_reload_writes_nothing_from_before_it() {
    let mut w = open("reloaded");
    w.name("Mine");
    let theirs = w.outside();
    w.session.load(None);
    w.name("");
    w.session.shutdown();
    assert_eq!(w.file(), theirs);
}

#[test]
fn a_reload_forgets_the_question_and_half_typed_text() {
    let mut w = website("forgets");
    w.address("https:/");
    w.session.close_request();
    w.session.load(None);
    assert!(!w.session.view().asking);
    assert!(!w.session.model().expect("model").has_typed());
}

#[test]
fn a_file_that_cannot_be_read_stops_the_download() {
    let mut w = open("unread-download");
    w.session.press(Cmd::Addon(2));
    w.next(|w| matches!(w, Work::Progress(..)));
    let file = w.app.dir.join("config.json");
    fs::remove_file(&file).expect("remove");
    fs::create_dir(&file).expect("a folder in its place");
    w.session.load(None);
    assert!(w.app.cancelled.load(Ordering::SeqCst));
}

#[test]
fn a_shutdown_writes_an_icon_that_had_just_arrived() {
    let mut w = website("icon-shutdown");
    w.session.work(w.arrival());
    w.name("");
    w.session.shutdown();
    assert_eq!(icon(&w.file()), "auto:0123456789abcdef");
}

fn browse(w: &mut Window) -> Pick {
    match w.session.press(Cmd::BrowseFile(None)).pop() {
        Some(Effect::PickPath { then, .. }) => then,
        other => panic!("no dialog: {other:?}"),
    }
}

#[test]
fn the_answer_of_a_dialog_goes_to_the_item_it_was_asked_for() {
    let mut w = website("asked-item");
    let then = browse(&mut w);
    // Another place is selected before the answer.
    w.session.key(wheel::keys::RIGHT, false);
    let selected = w.session.model().expect("model").sel;
    w.session
        .picked(then, Some("https://two.example".to_owned()));
    let config = w.session.editing().expect("config");
    let target = &config.sets[0].slots[0].body;
    assert!(matches!(
        target,
        Body::Action(Action::Open { target }) if target == "https://two.example"
    ));
    assert_eq!(config.sets[0].slots[1], w.file().sets[0].slots[1]);
    assert_eq!(w.session.model().expect("model").sel, selected);
}

#[test]
fn the_answer_of_a_dialog_for_something_gone_is_dropped() {
    let mut w = website("asked-gone");
    let answer = || Some("https://two.example".to_owned());
    let then = browse(&mut w);
    w.session.press(Cmd::Delete);
    let deleted = w.session.editing();
    w.session.picked(then, answer());
    assert_eq!(w.session.editing(), deleted);
    w.session.undo();
    let then = browse(&mut w);
    w.session.load(None);
    let read = w.session.editing();
    assert_eq!(w.session.picked(then, answer()), []);
    assert_eq!(w.session.editing(), read);
}

#[test]
fn why_autostart_cannot_be_read_is_shown_beside_the_box() {
    let mut w = open("autostart");
    *lock(&w.app.unread) = Some("Approve it first".to_owned());
    w.session.load(None);
    w.session.press(Cmd::General);
    let said = |item: &Item| matches!(item, Item::Error(text) if text == "Approve it first");
    assert!(w.session.view().panel.iter().any(said));
}

#[test]
fn a_program_picked_as_a_file_is_named_as_the_app_says() {
    let mut w = open("program");
    w.session.press(Cmd::NewWheel);
    w.session.programs(Vec::new());
    w.session
        .picked(Pick::Program, Some("/apps/Editor.EXE".to_owned()));
    let model = w.session.model().expect("model");
    assert_eq!(model.new_wheel.as_ref().expect("new").program, "editor.exe");
}

#[test]
fn a_field_is_not_left_while_the_keyboard_is_away_or_in_it() {
    let mut w = website("leaving");
    w.address("https://two.example");
    assert_eq!(w.session.field_left(Keyboard::Elsewhere), []);
    let same = Keyboard::Ours(Some(Field::Value(None)));
    assert_eq!(w.session.field_left(same), []);
    let name = Keyboard::Ours(Some(Field::Name));
    assert_eq!(w.session.field_left(name), [SAVE, Effect::Refresh]);
}

#[test]
fn the_first_thing_dropped_on_the_icon_button_is_its_picture() {
    let mut w = open("icon-drop");
    let file = w.app.dir.join("picture.svg");
    fs::write(&file, "<svg/>").expect("file");
    let file = file.to_string_lossy().into_owned();
    w.session.drop_on_icon(&[file, "second".to_owned()]);
    let done = w.next(|w| matches!(w, Work::Imported(..)));
    w.session.work(done);
    let config = w.session.editing().expect("config");
    assert_eq!(icon(&config), "own:0123456789abcdef");
}

/// A submenu in the second place, an item in the first, and nothing in the third.
fn arranged(name: &str) -> Window {
    let mut config = defaults();
    config.sets[0].slots = vec![Tile::Website.slot(), Tile::Submenu.slot()];
    open_with(name, config)
}

fn spot(i: usize) -> Option<Target> {
    Some(Target::Spot(Spot::Slot(i)))
}

/// Past the last item of the two.
const END: Option<Target> = Some(Target::Gap(Spot::Slot(2)));

/// Picks up the first item and takes it over `over`.
fn carry(w: &mut Window, over: Option<Target>) -> (Drag, Moved) {
    let (drag, _) = w.session.press_wheel(spot(0), (100, 100));
    let mut drag = drag.expect("a drag");
    let model = w.session.model().expect("model");
    let moved = drag.moved((140, 100), over, SLOP, model).expect("moving");
    (drag, moved)
}

fn places(w: &Window) -> Vec<String> {
    let config = w.session.editing().expect("config");
    config.sets[0]
        .slots
        .iter()
        .map(|slot| slot.label.clone())
        .collect()
}

#[test]
fn a_press_that_stays_near_is_a_click() {
    let mut w = arranged("click");
    let (drag, _) = w.session.press_wheel(spot(1), (100, 100));
    let mut drag = drag.expect("a drag");
    let model = w.session.model().expect("model");
    assert_eq!(drag.moved((105, 95), spot(0), SLOP, model), None);
    assert_eq!(w.session.released(drag, spot(0)), [Effect::Refresh]);
    assert_eq!(places(&w), ["Website", "Submenu"]);
    // A click on a submenu selects it and opens its ring.
    let model = w.session.model().expect("model");
    assert_eq!((model.sel, model.ring), (Spot::Slot(1), Some(1)));
}

#[test]
fn a_drag_moves_an_item_and_the_bin_deletes_it() {
    let mut w = arranged("move");
    let (drag, moved) = carry(&mut w, END);
    assert_eq!(moved.rest, Rest::Stop);
    assert_eq!(w.session.released(drag, END), [SAVE, Effect::Refresh]);
    assert_eq!(places(&w), ["Submenu", "Website"]);
    w.session.undo();
    let (drag, _) = carry(&mut w, Some(Target::Bin));
    w.session.released(drag, Some(Target::Bin));
    assert_eq!(places(&w), ["Submenu"]);
}

#[test]
fn letting_go_outside_changes_nothing() {
    let mut w = arranged("outside-drag");
    let before = w.session.editing();
    let (drag, _) = carry(&mut w, None);
    assert_eq!(w.session.released(drag, None), [Effect::Refresh]);
    assert_eq!(w.session.editing(), before);
}

#[test]
fn a_drag_that_rests_on_a_submenu_opens_it() {
    let mut w = arranged("rest");
    let (mut drag, moved) = carry(&mut w, spot(1));
    assert_eq!(moved.rest, Rest::Start(REST_MS));
    let model = w.session.model().expect("model");
    let still = drag
        .moved((141, 100), spot(1), SLOP, model)
        .expect("moving");
    assert_eq!(still.rest, Rest::Keep);
    assert_eq!(model.ring, None);
    assert_eq!(w.session.rest(&drag), [Effect::Refresh]);
    assert_eq!(w.session.model().expect("model").ring, Some(1));
}

#[test]
fn a_place_with_nothing_carries_nothing_and_a_tile_is_added_at_the_end() {
    let mut w = arranged("tile");
    let (drag, _) = w.session.press_wheel(spot(5), (0, 0));
    let mut drag = drag.expect("a drag");
    let model = w.session.model().expect("model");
    assert_eq!(drag.moved((50, 0), spot(0), SLOP, model), None);
    w.session.released(drag, spot(5));
    let tile = Drag::new(Carried::New(Tile::Text), (0, 0));
    w.session.released(tile, None);
    assert_eq!(places(&w), ["Website", "Submenu", "Text"]);
}

#[test]
fn a_list_of_apps_that_cannot_be_read_is_said_with_its_reason() {
    let mut w = open("no-apps");
    w.session.work(Work::Apps(Err("Not allowed".to_owned())));
    let model = w.session.model().expect("model");
    assert_eq!(model.apps_error.as_deref(), Some("Not allowed"));
}

#[test]
fn a_chosen_program_that_cannot_be_used_is_said() {
    let mut w = open("bad-program");
    w.session.picked(Pick::Program, Some("/".to_owned()));
    assert_eq!(
        w.session.view().hint,
        "/ cannot be used: no program name can be read from it."
    );
}

#[test]
fn a_deleted_item_and_wheel_say_how_to_get_them_back() {
    let mut w = open("deleted");
    w.session.press(Cmd::Delete);
    assert_eq!(w.session.view().hint, DELETED);
    w.session.undo();
    assert_ne!(w.session.view().hint, DELETED);
    w.session.press(Cmd::DeleteWheel);
    assert_eq!(w.session.view().hint, DELETED);
}

#[test]
fn each_section_keeps_how_far_it_was_scrolled() {
    let mut w = open("scroll");
    let left = Effect::PanelLeft(Page::Wheels);
    assert_eq!(w.session.press(Cmd::General), [left, Effect::Refresh]);
    assert_eq!(w.session.panel_scrolled(Page::Wheels, 40), 0);
    w.session.press(Cmd::Converter);
    assert_eq!(w.session.panel_scrolled(Page::General, 70), 0);
    w.session.press(Cmd::General);
    assert_eq!(w.session.panel_scrolled(Page::Converter, 0), 70);
    // The same section again is not left.
    assert_eq!(w.session.press(Cmd::General), [Effect::Refresh]);
}
