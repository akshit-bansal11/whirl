//! The session of the settings window: when it saves, closes, asks and reloads, what its buttons
//! and fields do, and the slow things it has threads for. No window code.
//!
//! The window of a system holds one and tells it what happened. Each call answers with
//! [`Effect`]s: what only the window can do. The window does them once it has let go of the
//! session, because a dialog or a focus change runs messages that come back in. Nothing here
//! calls the window, and time and results are handed in.
//!
//! While a dialog blocks its window, the window makes no control again and calls neither
//! `shown_again` nor `close_request`: it closes the dialog first, and then asks.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::editor::{self, Dest, Spot};
use whirl_core::picture_icon::What;
use whirl_core::store::CHANGED;
use whirl_core::validate::{is_program, validate};

use super::addons_page::Addons;
use super::drag::{Carried, Drag};
use super::drop::{self, is_svg, read_icon};
use super::form::{self, Cmd, Field, Item, ItemKey, LookPage, Model, Page, Value};
use super::wheel::Target;
use super::{pages, wheel};
use crate::addons::{claim_change, forget};
use crate::settings::{self, App, AppChoice, Seen};

/// How long an edit waits before it is saved.
pub const AUTOSAVE_MS: u32 = 400;

/// A result of a thread that does a slow thing.
pub enum Work {
    Apps(Result<Vec<AppChoice>, String>),
    Options(Result<Vec<Setting>, String>),
    /// With the load it was asked in: after another one it is dropped.
    Icon(u64, What, String, Result<String, String>),
    /// An own icon was made, or not, for this item, as asked in this load.
    Imported(u64, ItemKey, Result<String, String>),
    /// Bytes so far and in all of the download.
    Progress(u64, u64),
    Downloaded(Result<(), String>),
}

/// Takes a result from any thread to the window's, which hands it to [`Session::work`]. It only
/// queues: it must not wait for the window's thread, which may be waiting for the caller.
pub type Post = Arc<dyn Fn(Work) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timer {
    Save,
}

/// The item a dialog was opened for. A dialog that does not block can be answered when another
/// item is selected, or after the file was read again.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    generation: u64,
    item: ItemKey,
}

/// Where the keyboard is after a field lost it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keyboard {
    /// Not on a control of the window: another program has it, and it comes back.
    Elsewhere,
    /// On a control of the window, which edits this field if it is a text box.
    Ours(Option<Field>),
}

/// What a file or folder dialog was opened for.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// What the item, or one of its steps, opens.
    Target(Asked, Option<usize>),
    /// Where the converter puts new files.
    Folder,
    /// The program of a new wheel.
    Program,
    /// A file for an own icon.
    Icon(Asked),
}

/// What the window has to do, in the order given.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Show [`Session::view`] again, once the present message is done with.
    Refresh,
    /// Only the figures of a download changed: see [`Session::progress_items`].
    Progress,
    /// Starts a timer, or starts it over. Its end goes to [`Session::timer`].
    Start(Timer, u32),
    Stop(Timer),
    /// Shows the file or folder dialog. The answer goes to [`Session::picked`].
    PickPath {
        folder: bool,
        then: Pick,
    },
    /// Reads the clipboard's text for [`Session::pasted`].
    PasteSvg,
    /// Asks for [`App::programs`], for [`Session::programs`].
    ListPrograms,
    /// Calls [`App::remove_icon`] with [`Session::editing`], then [`Session::icon_removed`].
    RemoveIcon(String),
    /// Asks for [`App::downloads`], then [`Session::load`], then shows the view.
    Load,
    /// The panel now shows another section: the window calls [`Session::panel_scrolled`] with
    /// how far this one is scrolled, before it shows the view, and scrolls to the answer.
    PanelLeft(Page),
    /// Shows the view, brings the window to the front and gives "Keep editing" the keyboard.
    FocusKeep,
    FocusWheel,
    /// Whoever waits for the window to close is told that it stays.
    Kept,
    /// Closes without saving, once the present message is done with.
    Discard,
    /// Asks the window to close, as its close button does.
    CloseRequest,
    /// Closes the window now: nothing is left to save.
    Close,
}

/// Everything the window shows.
pub struct View {
    /// The current wheel or page.
    pub title: String,
    pub status: &'static str,
    /// What is wrong or asked, one line each. Empty: no banner.
    pub banner: String,
    pub reload: bool,
    /// "Close without saving?" is showing.
    pub asking: bool,
    /// `None`: there is nothing to undo on this page. `Some`: whether there is something now.
    pub undo: Option<bool>,
    /// The wheel and the row under it are shown.
    pub wheels: bool,
    pub nav: Vec<Item>,
    pub tray: Vec<Item>,
    pub panel: Vec<Item>,
    /// The places of the wheel, for a screen reader. Empty when nothing is loaded.
    pub rows: Vec<String>,
    pub row: usize,
    pub hint: String,
    /// What a screen reader is to be told now.
    pub announce: Option<String>,
}

/// The download that runs.
struct Download {
    thread: JoinHandle<()>,
    cancelled: Arc<AtomicBool>,
}

pub struct Session {
    app: Arc<dyn App>,
    post: Post,
    model: Option<Model>,
    load_error: String,
    seen: Seen,
    /// What was wrong with the file when it was loaded.
    problem: Option<String>,
    /// An edit is not in the file: it waits for its timer, or its save failed.
    pending: bool,
    /// The last edited config that passed validation, for a shutdown.
    valid: Option<Config>,
    /// "Close without saving?" is showing.
    asking: bool,
    /// What a screen reader was told last.
    said: String,
    saved: bool,
    /// How far each section of the panel was scrolled when it was left, by [`Page`].
    scrolls: [i32; 4],
    /// Counts the loads: an item of an earlier one may share its id with another of this one.
    generation: u64,
    download: Option<Download>,
}

impl Session {
    /// Holds nothing until [`Session::load`].
    pub fn new(app: Arc<dyn App>, post: Post) -> Self {
        Self {
            app,
            post,
            model: None,
            load_error: String::new(),
            seen: None,
            problem: None,
            pending: false,
            valid: None,
            asking: false,
            said: String::new(),
            saved: false,
            scrolls: [0; 4],
            generation: 0,
            download: None,
        }
    }

    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    /// The config being edited.
    pub fn editing(&self) -> Option<Config> {
        self.model.as_ref().map(|m| m.config().clone())
    }

    /// Whether an edited config is kept for a shutdown.
    pub fn holds_valid(&self) -> bool {
        self.valid.is_some()
    }

    /// Reads the file and what else the window shows. `downloads` is [`App::downloads`], asked
    /// before: it is a shell call, which may run messages.
    pub fn load(&mut self, downloads: Option<String>) -> Vec<Effect> {
        let out = vec![Effect::Stop(Timer::Save)];
        self.generation += 1;
        self.pending = false;
        self.valid = None;
        self.asking = false;
        self.saved = false;
        let page = self.model.as_ref().map_or_else(Page::default, |m| m.page);
        // A download goes on over a reload, so what it is for is kept.
        let kept = self.model.as_mut().map(|m| std::mem::take(&mut m.addons));
        match settings::load(&*self.app, &mut self.seen) {
            Ok(view) => {
                let mut model = Model::new(view.config);
                model.page = page;
                model.addons = kept.unwrap_or_else(|| {
                    Addons::new(
                        self.app.addons_page(),
                        self.app.addon_list(),
                        self.app.addon_dir(),
                    )
                });
                model.addons.scan();
                model.look = self.app.fonts().map(|fonts| LookPage { fonts });
                match self.app.autostart() {
                    Ok(on) => model.autostart = on,
                    // Said beside the box: it is not simply off.
                    Err(why) => model.autostart_error = Some(why),
                }
                model.own = self.app.own_icons();
                model.downloads = downloads;
                model.want_websites();
                self.model = Some(model);
                self.ask_icons();
                self.problem = view.problem;
                self.load_error.clear();
                let app = self.app.clone();
                self.slow(move || Work::Apps(app.apps()));
                let app = self.app.clone();
                self.slow(move || Work::Options(app.converter_options()));
            }
            Err(e) => {
                self.model = None;
                self.load_error = e;
                // There is nowhere to show a download now.
                self.stop_download();
            }
        }
        out
    }

    /// Runs `job` on a thread of its own and posts the result.
    fn slow(&self, job: impl FnOnce() -> Work + Send + 'static) {
        let post = self.post.clone();
        std::thread::spawn(move || post(job()));
    }

    /// Asks for the icons that items wait for.
    fn ask_icons(&mut self) {
        let pending = self.pending;
        let Some(model) = &mut self.model else {
            return;
        };
        model.drop_stale_wants();
        let new: Vec<(What, String)> = model
            .wanted
            .iter()
            // A site is asked once the switch is saved as on, which the helper checks too.
            .filter(|(what, _)| !(pending && matches!(what, What::Site(_))))
            .filter(|entry| !model.asked.contains(entry))
            .cloned()
            .collect();
        for (what, old) in new {
            model.asked.push((what.clone(), old.clone()));
            let post = self.post.clone();
            let of = what.clone();
            let generation = self.generation;
            self.app.request_icon(
                what,
                Box::new(move |answer| post(Work::Icon(generation, of, old, answer))),
            );
        }
    }

    /// Runs `change` on the model, and saves later if the config changed.
    pub fn edit(&mut self, change: impl FnOnce(&mut Model)) -> Vec<Effect> {
        let Some(model) = &mut self.model else {
            return Vec::new();
        };
        let before = model.config().clone();
        let waiting = model.wanted.clone();
        let page = model.page;
        change(model);
        model.settle();
        let asks = model.wanted != waiting;
        let mut out = Vec::new();
        if model.page != page {
            out.push(Effect::PanelLeft(page));
        }
        if *model.config() != before {
            self.schedule(&mut out);
        } else if asks {
            out.push(Effect::Start(Timer::Save, AUTOSAVE_MS));
        }
        out.push(Effect::Refresh);
        out
    }

    /// Keeps how far the section `left` was scrolled, and gives how far the one now shown was:
    /// each keeps its own place. The window holds it to the length of what it shows now.
    pub fn panel_scrolled(&mut self, left: Page, at: i32) -> i32 {
        self.scrolls[left as usize] = at;
        let page = self.model.as_ref().map_or(left, |m| m.page);
        self.scrolls[page as usize]
    }

    /// Starts the wait before a save.
    fn schedule(&mut self, out: &mut Vec<Effect>) {
        self.pending = true;
        self.saved = false;
        if let Some(model) = &mut self.model {
            model.errors.clear();
            if validate(model.config()).is_ok() {
                self.valid = Some(model.config().clone());
            }
        }
        out.push(Effect::Start(Timer::Save, AUTOSAVE_MS));
    }

    /// Writes the pending edit, if there is one.
    fn flush(&mut self, out: &mut Vec<Effect>) {
        out.push(Effect::Stop(Timer::Save));
        self.save(out);
        self.ask_icons();
    }

    fn save(&mut self, out: &mut Vec<Effect>) {
        let Some(model) = &mut self.model else {
            return;
        };
        if !self.pending {
            return;
        }
        match settings::save(&*self.app, &mut self.seen, model.config()) {
            Ok(warning) => {
                // The question goes with the edit it was about, and a Quit that waits is called
                // off: unless something refused is still typed, which this save did not write.
                if !model.has_typed() {
                    if self.asking {
                        out.push(Effect::Kept);
                    }
                    self.asking = false;
                }
                self.pending = false;
                // A shutdown must not write an older state over this one.
                self.valid = None;
                self.saved = true;
                self.problem = warning.map(str::to_owned);
                model.errors.clear();
            }
            Err(errors) => model.errors = errors,
        }
    }

    pub fn timer(&mut self, timer: Timer) -> Vec<Effect> {
        match timer {
            Timer::Save => {
                let mut out = Vec::new();
                self.flush(&mut out);
                out.push(Effect::Refresh);
                out
            }
        }
    }

    /// The system is shutting down and nobody can be asked: writes the last edit that is valid.
    pub fn shutdown(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        self.flush(&mut out);
        if self.pending
            && let Some(valid) = &self.valid
            && let Err(errors) = settings::save(&*self.app, &mut self.seen, valid)
        {
            tracing::warn!("not saved at shutdown, errors={}", errors.len());
        }
        out
    }

    /// The window was asked to close, with no dialog open: saves, or asks first about what cannot
    /// be saved. No icon is asked for: the window would not be there for the answer.
    pub fn close_request(&mut self) -> Vec<Effect> {
        let mut out = vec![Effect::Stop(Timer::Save)];
        self.asking = false;
        self.save(&mut out);
        self.asking = self.pending || self.model.as_ref().is_some_and(Model::has_typed);
        out.push(if self.asking {
            Effect::FocusKeep
        } else {
            Effect::Close
        });
        out
    }

    pub fn keep_editing(&mut self) -> Vec<Effect> {
        self.asking = false;
        // Closing stopped the timer: what was waiting to be saved or asked for still is.
        vec![
            Effect::FocusWheel,
            Effect::Start(Timer::Save, AUTOSAVE_MS),
            Effect::Kept,
            Effect::Refresh,
        ]
    }

    /// Escape, with nothing being dragged: closes what is open, and the window when nothing is.
    pub fn escape(&mut self) -> Vec<Effect> {
        if self.asking {
            // The second Escape gives up what was only half typed.
            if !self.pending && self.model.as_ref().is_some_and(Model::has_typed) {
                return vec![Effect::Discard];
            }
            return self.keep_editing();
        }
        let open = self
            .model
            .as_ref()
            .is_some_and(|m| m.icons || m.new_wheel.is_some() || m.confirm_reset);
        if open {
            return self.edit(|m| {
                m.icons = false;
                m.new_wheel = None;
                m.confirm_reset = false;
            });
        }
        // Closing writes what waits to be saved, and asks about what cannot be.
        vec![Effect::CloseRequest]
    }

    /// The window is asked for again: the file is read once more only when it changed outside,
    /// and never over what is not saved.
    pub fn shown_again(&mut self) -> Vec<Effect> {
        let stale = !self.pending
            && self
                .model
                .as_ref()
                .is_none_or(|m| m.errors.is_empty() && !m.has_typed())
            && (self.model.is_none() || settings::changed(&*self.app, &self.seen));
        if stale {
            vec![Effect::Load]
        } else {
            Vec::new()
        }
    }

    /// The window goes: a download is cancelled and waited for.
    pub fn destroy(&mut self) -> Vec<Effect> {
        self.stop_download();
        vec![Effect::Stop(Timer::Save)]
    }

    /// Starts the download that is first in the queue, or ends the one that was cancelled.
    fn pump(&mut self) {
        let Some(model) = &mut self.model else {
            return;
        };
        if let Some(running) = &self.download {
            if model.addons.stopping {
                running.cancelled.store(true, Ordering::SeqCst);
            }
            return;
        }
        let Some(addon) = model
            .addons
            .queue
            .first()
            .and_then(|i| model.addons.list.get(*i))
        else {
            return;
        };
        let id = addon.id;
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let app = self.app.clone();
        let post = self.post.clone();
        let thread = std::thread::spawn(move || {
            // Not while a feature uses it.
            let result = claim_change(id).and_then(|_change| {
                app.download_addon(id, &flag, &mut |done, total| {
                    post(Work::Progress(done, total));
                })
            });
            post(Work::Downloaded(result));
        });
        self.download = Some(Download { thread, cancelled });
    }

    /// Ends the download and waits until it has cleared up: no half file stays behind.
    fn stop_download(&mut self) {
        if let Some(running) = self.download.take() {
            running.cancelled.store(true, Ordering::SeqCst);
            if running.thread.join().is_err() {
                tracing::warn!("download thread failed");
            }
        }
    }

    /// Takes in what a thread sent. With nothing loaded there is nowhere to put it.
    pub fn work(&mut self, done: Work) -> Vec<Effect> {
        let Some(model) = &mut self.model else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut changed = false;
        let now = self.generation;
        match done {
            Work::Progress(done, total) => {
                model.addons.progress = (done, total);
                return vec![Effect::Progress];
            }
            Work::Downloaded(result) => {
                if let Some(running) = self.download.take() {
                    // It has sent its last word.
                    let _ = running.thread.join();
                }
                model.addons.finished(result);
                self.pump();
            }
            Work::Apps(Ok(apps)) => model.apps = apps,
            Work::Apps(Err(why)) => model.apps_error = Some(why),
            Work::Options(options) => model.options = Some(options),
            Work::Icon(of, ..) if of != now => return out,
            Work::Icon(_, what, old, answer) => {
                let before = model.config().clone();
                model.arrived(&what, &old, answer);
                changed = *model.config() != before;
            }
            // The icon was made all the same, and the grid lists it.
            Work::Imported(of, ..) if of != now => model.own = self.app.own_icons(),
            Work::Imported(_, key, answer) => {
                model.own = self.app.own_icons();
                match answer {
                    Ok(name) => changed = model.give_icon(&key, &name),
                    Err(error) => {
                        model.icon_errors.insert(key, error);
                    }
                }
            }
        }
        if changed {
            self.schedule(&mut out);
        }
        out.push(Effect::Refresh);
        out
    }

    /// A value typed or picked in a field.
    pub fn change(&mut self, field: Field, value: Value) -> Vec<Effect> {
        match (field, value) {
            (Field::Autostart, Value::Index(on)) => {
                let result = self.app.set_autostart(on == 1);
                self.edit(|m| match result {
                    Ok(()) => {
                        m.autostart = on == 1;
                        m.autostart_error = None;
                    }
                    Err(e) => m.autostart_error = Some(e),
                })
            }
            (Field::OutputFolder, Value::Index(2)) => vec![Effect::PickPath {
                folder: true,
                then: Pick::Folder,
            }],
            (field, value) => self.edit(|m| form::change(m, field, value)),
        }
    }

    /// What a button does.
    pub fn press(&mut self, cmd: Cmd) -> Vec<Effect> {
        let pick = |folder, then| vec![Effect::PickPath { folder, then }];
        match cmd {
            Cmd::Retry => vec![Effect::Load],
            Cmd::Wheel(i) => self.edit(|m| {
                if let Some(id) = m.wheel_ids().get(i) {
                    m.new_wheel = None;
                    m.show_wheel(id.clone());
                }
            }),
            Cmd::NewWheel => self.edit(|m| {
                m.page = Page::Wheels;
                m.icons = false;
                m.message = None;
                m.new_wheel = Some(Default::default());
            }),
            Cmd::General | Cmd::Converter | Cmd::Addons => {
                self.edit(|m| {
                    m.page = match cmd {
                        Cmd::General => Page::General,
                        Cmd::Converter => Page::Converter,
                        _ => Page::Addons,
                    };
                    // Something may have changed in the folder since.
                    m.addons.scan();
                    m.confirm_reset = false;
                    m.new_wheel = None;
                })
            }
            Cmd::Add(tile) => self.edit(|m| m.add_at_end(tile)),
            Cmd::AddItem => self.edit(|m| m.add_at_end(form::Tile::App)),
            Cmd::Submenu => self.edit(Model::into_submenu),
            Cmd::Single => self.edit(|m| m.into_item(false)),
            Cmd::SingleYes => self.edit(|m| m.into_item(true)),
            Cmd::SingleNo => self.edit(|m| m.confirm_flat = false),
            Cmd::Bin => self.edit(|m| {
                if m.face().is_some() {
                    m.delete(m.sel);
                } else {
                    m.message = Some("Drag something here to delete it.".to_owned());
                }
            }),
            Cmd::More => self.edit(|m| m.more = !m.more),
            Cmd::Duplicate => self.edit(Model::duplicate),
            Cmd::Delete => self.edit(|m| m.delete(m.sel)),
            Cmd::DeleteWheel => self.edit(Model::delete_wheel),
            Cmd::Icons => self.edit(|m| {
                m.icons = !m.icons;
                m.search.clear();
            }),
            Cmd::Automatic => self.edit(Model::automatic),
            Cmd::ChooseIcon => self.ask_path(false, Pick::Icon),
            Cmd::PasteSvg => vec![Effect::PasteSvg],
            Cmd::BrowseFile(step) => self.ask_path(false, |asked| Pick::Target(asked, step)),
            Cmd::BrowseFolder(step) => self.ask_path(true, |asked| Pick::Target(asked, step)),
            Cmd::AddStep => self.edit(Model::add_step),
            Cmd::RemoveStep => self.edit(Model::remove_step),
            Cmd::NewEveryday => self.edit(|m| {
                m.new_wheel = None;
                m.new_everyday_wheel();
            }),
            Cmd::NewForApp => vec![Effect::ListPrograms],
            Cmd::BrowseProgram => pick(false, Pick::Program),
            Cmd::CreateForApp => self.edit(Model::new_app_wheel),
            Cmd::Cancel => self.edit(|m| m.new_wheel = None),
            Cmd::Reset => self.edit(|m| m.confirm_reset = true),
            Cmd::ResetNo => self.edit(|m| m.confirm_reset = false),
            Cmd::ResetYes => self.edit(|m| {
                m.confirm_reset = false;
                m.editor.apply(None, |c| {
                    let first = whirl_core::defaults::defaults();
                    c.sets = first.sets;
                    c.text = first.text;
                    c.apps = first.apps;
                });
            }),
            Cmd::AllOptions => self.edit(|m| m.all_options = !m.all_options),
            Cmd::ResetLook => self.edit(|m| {
                m.editor.apply(None, |c| c.set_look(Default::default()));
            }),
            Cmd::Addon(i) => {
                let out = self.edit(|m| m.addons.press(i));
                // What was removed is checked again if it comes back.
                forget();
                self.pump();
                out
            }
            Cmd::AddonUpdate(i) => {
                let out = self.edit(|m| m.addons.download(i));
                self.pump();
                out
            }
        }
    }

    /// The selected item, to ask something for. `None` when the selection is not an item.
    fn asked(&self) -> Option<Asked> {
        let item = self.model.as_ref()?.key()?;
        Some(Asked {
            generation: self.generation,
            item,
        })
    }

    fn ask_path(&self, folder: bool, then: impl FnOnce(Asked) -> Pick) -> Vec<Effect> {
        self.asked()
            .map(|asked| Effect::PickPath {
                folder,
                then: then(asked),
            })
            .into_iter()
            .collect()
    }

    /// The answer of the dialog. `None` when it was cancelled, or the window went meanwhile.
    pub fn picked(&mut self, then: Pick, path: Option<String>) -> Vec<Effect> {
        let Some(path) = path else {
            // The list that asked goes back to the folder it had.
            return if then == Pick::Folder {
                vec![Effect::Refresh]
            } else {
                Vec::new()
            };
        };
        match then {
            Pick::Target(asked, step) => {
                if asked.generation != self.generation {
                    return Vec::new();
                }
                self.edit(|m| m.on_item(&asked.item, |m| m.set_value(step, path, false)))
            }
            Pick::Folder => self.edit(|m| pages::set_folder(m, path)),
            Pick::Program => {
                let name = self.app.program_name(&path);
                let why = match &name {
                    None => "no program name can be read from it",
                    Some(name) if !is_program(name) => "an app wheel needs a file ending in .exe",
                    Some(_) => "",
                };
                let Some(name) = name.filter(|_| why.is_empty()) else {
                    let file = Path::new(&path).file_name().and_then(|f| f.to_str());
                    let said = format!("{} cannot be used: {why}.", file.unwrap_or(&path));
                    return self.edit(|m| m.message = Some(said));
                };
                self.edit(|m| {
                    if !m.programs.contains(&name) {
                        m.programs.push(name.clone());
                    }
                    if let Some(new) = &mut m.new_wheel {
                        new.program = name;
                    }
                })
            }
            Pick::Icon(asked) => {
                if asked.generation == self.generation {
                    self.import_file(asked.item, path);
                }
                Vec::new()
            }
        }
    }

    /// Things dropped on the icon button: the picture of the first becomes the selected item's
    /// icon.
    pub fn drop_on_icon(&mut self, dropped: &[String]) {
        if let (Some(asked), Some(path)) = (self.asked(), dropped.first()) {
            self.import_file(asked.item, path.clone());
        }
    }

    fn import_file(&self, item: ItemKey, path: String) {
        let svg = is_svg(Path::new(&path));
        self.import_from(item, move || read_icon(Path::new(&path)), svg);
    }

    /// The programs that have a window now: a new wheel is for one of them.
    pub fn programs(&mut self, programs: Vec<String>) -> Vec<Effect> {
        self.edit(|m| {
            m.programs = programs;
            if let Some(new) = &mut m.new_wheel {
                new.for_app = true;
            }
        })
    }

    pub fn pasted(&mut self, text: String) -> Vec<Effect> {
        if text.contains("<svg") {
            self.import(text.into_bytes(), true);
            return Vec::new();
        }
        self.edit(|m| m.message = Some("The clipboard holds no SVG.".to_owned()))
    }

    /// Makes an own icon, off this thread, for the item selected now.
    pub fn import(&mut self, bytes: Vec<u8>, svg: bool) {
        if let Some(asked) = self.asked() {
            self.import_from(asked.item, move || Ok(bytes), svg);
        }
    }

    fn import_from(
        &self,
        key: ItemKey,
        source: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        svg: bool,
    ) {
        let post = self.post.clone();
        let app = self.app.clone();
        let generation = self.generation;
        std::thread::spawn(move || {
            let done = move |answer| post(Work::Imported(generation, key, answer));
            match source() {
                Ok(bytes) => app.import_icon(bytes, svg, Box::new(done)),
                Err(e) => done(Err(e)),
            }
        });
    }

    /// Removes an own icon, unless an item has it or Undo could bring one back.
    pub fn forget_icon(&mut self, name: &str) -> Vec<Effect> {
        let Some(model) = &self.model else {
            return Vec::new();
        };
        if !name.starts_with("own:") {
            return Vec::new();
        }
        if model.editor.any(|c| crate::own_icons::used(c, name)) {
            return self
                .said_of_an_icon("An item uses this icon, or Undo can bring one back.".to_owned());
        }
        vec![Effect::RemoveIcon(name.to_owned())]
    }

    pub fn icon_removed(&mut self, result: Result<(), String>) -> Vec<Effect> {
        self.said_of_an_icon(match result {
            Ok(()) => "The icon is deleted.".to_owned(),
            Err(e) => e,
        })
    }

    fn said_of_an_icon(&mut self, said: String) -> Vec<Effect> {
        let app = self.app.clone();
        self.edit(|model| {
            model.message = Some(said);
            model.own = app.own_icons();
        })
    }

    /// A key on the wheel: see [`wheel::keys`].
    pub fn key(&mut self, key: u32, ctrl: bool) -> Vec<Effect> {
        self.edit(|model| wheel::key(model, key, ctrl))
    }

    /// Things dropped on a place of the wheel.
    pub fn drop_items(&mut self, dropped: &[String], to: Dest) -> Vec<Effect> {
        self.edit(|model| drop::drop_items(model, dropped, to))
    }

    /// A shortcut pressed in a recorder field: Ctrl, Alt, Shift, Windows, and the key.
    pub fn record(&mut self, field: Field, mods: [bool; 4], code: &str) -> Vec<Effect> {
        if mods == [true, false, false, false] && code == "KeyZ" {
            // Left to Undo, as everywhere.
            return self.undo();
        }
        self.edit(|model| form::record(model, field, mods, code))
    }

    pub fn undo(&mut self) -> Vec<Effect> {
        self.edit(Model::undo)
    }

    /// Enter pressed in a field: what it names may be asked for.
    pub fn enter_field(&mut self) -> Vec<Effect> {
        self.edit(Model::field_left)
    }

    /// A field lost the keyboard. That is no sign it was left when another program took the
    /// keyboard, when it is in the same field made again, or while "Close without saving?" has
    /// it, which is no answer yet.
    pub fn field_left(&mut self, keyboard: Keyboard) -> Vec<Effect> {
        match keyboard {
            Keyboard::Elsewhere | Keyboard::Ours(Some(Field::Value(_))) => Vec::new(),
            Keyboard::Ours(_) if self.asking => Vec::new(),
            Keyboard::Ours(_) => self.enter_field(),
        }
    }

    /// The button went down on the wheel, over `target`, at `at` in the window. An item may be
    /// dragged from there; the middle is selected at once.
    pub fn press_wheel(
        &mut self,
        target: Option<Target>,
        at: (i32, i32),
    ) -> (Option<Drag>, Vec<Effect>) {
        match target {
            Some(Target::Spot(spot)) => (Some(Drag::new(Carried::Item(spot), at)), Vec::new()),
            Some(Target::Hub) => {
                let out = self.edit(|m| {
                    m.select(m.sel, false);
                    m.hub = true;
                });
                (None, out)
            }
            _ => (None, Vec::new()),
        }
    }

    /// A drag rested on a submenu, which opens.
    pub fn rest(&mut self, drag: &Drag) -> Vec<Effect> {
        if let (true, Some(Target::Spot(at)), Some(model)) =
            (drag.moving, drag.over, &mut self.model)
            && model.opens(at)
        {
            model.open(at, true);
        }
        vec![Effect::Refresh]
    }

    /// The button came up, over `over`: a click, or the end of a drag.
    pub fn released(&mut self, drag: Drag, over: Option<Target>) -> Vec<Effect> {
        if !drag.moving {
            return match drag.what {
                Carried::Item(spot) => self.edit(|m| m.select(spot, true)),
                Carried::New(tile) => self.press(Cmd::Add(tile)),
            };
        }
        self.edit(|model| {
            let to = over.and_then(Target::dest);
            match (drag.what, to) {
                (Carried::New(tile), Some(to)) => model.add(tile, to),
                (Carried::Item(from), Some(to)) => model.move_item(from, to),
                (Carried::Item(from), None) if over == Some(Target::Bin) => model.delete(from),
                _ => {}
            }
        })
    }

    /// The lines of the Add-ons page, when it is showing: a download moved.
    pub fn progress_items(&self) -> Option<Vec<Item>> {
        self.model
            .as_ref()
            .filter(|m| m.page == Page::Addons)
            .map(form::items)
    }

    pub fn view(&mut self) -> View {
        if let Some(model) = &mut self.model {
            model.settle();
        }
        let model = self.model.as_ref();
        let wheels = model.is_some_and(|m| m.page == Page::Wheels);
        let errors = model.map_or(&[][..], |m| &m.errors);
        let typed = model.is_some_and(Model::has_typed);
        let status = if !errors.is_empty() || typed {
            "Not saved"
        } else if self.saved {
            "Saved"
        } else {
            ""
        };
        let question = self.asking.then_some("Close without saving?");
        let banner = question
            .into_iter()
            .chain((self.asking && typed).then_some(form::BAD_ADDRESS))
            .chain(self.problem.iter().chain(errors).map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        let panel = match model {
            Some(model) => form::items(model),
            None => vec![
                Item::Error("Settings could not be loaded.".to_owned()),
                Item::Hint(self.load_error.clone()),
                form::button(Cmd::Retry, "Retry"),
            ],
        };
        let (rows, row) = model.map(Model::rows).unwrap_or_default();

        // "Saved", "Not saved", errors and what the last drag did, once each time they change.
        let mut lines = vec![status.to_owned(), banner.clone()];
        lines.extend(panel.iter().filter_map(|item| match item {
            Item::Error(text) => Some(text.clone()),
            _ => None,
        }));
        if let Some(model) = model {
            lines.extend(model.message.clone());
            if model.page == Page::Wheels {
                lines.extend(rows.get(row).cloned());
            }
            if model.page == Page::Addons {
                lines.push(model.addons.said.clone());
            }
        }
        lines.retain(|line| !line.is_empty());
        let said = lines.join(". ");
        let announce = (said != self.said && !said.is_empty()).then(|| said.clone());

        let mut tray = match model {
            Some(model) if wheels => form::tray(model.more),
            _ => Vec::new(),
        };
        // "Add" is off while the level it would add to is full.
        for item in &mut tray {
            if let Item::Button {
                cmd: Cmd::AddItem,
                enabled,
                ..
            } = item
            {
                *enabled = model.is_some_and(|m| m.level_full().is_none());
            }
        }

        let view = View {
            title: model.map_or_else(String::new, title),
            status,
            banner,
            reload: !self.asking && errors.iter().any(|e| e == CHANGED),
            asking: self.asking,
            undo: model
                .filter(|m| m.page != Page::Addons)
                .map(|m| m.editor.can_undo()),
            wheels,
            nav: model.map(form::nav).unwrap_or_default(),
            tray,
            panel,
            rows,
            row,
            hint: model.map_or_else(String::new, |m| {
                let full = m.full_line().map(|full| full.text());
                let empty = m.level_end() == Spot::Slot(0);
                m.message
                    .as_deref()
                    .or(full)
                    .or(empty.then_some(form::EMPTY_LINE))
                    .unwrap_or(form::HINT_LINE)
                    .to_owned()
            }),
            announce,
        };
        self.said = said;
        view
    }
}

/// For a window that goes without [`Session::destroy`].
impl Drop for Session {
    fn drop(&mut self) {
        self.stop_download();
    }
}

/// What the row under the title bar names: the current wheel or page.
fn title(model: &Model) -> String {
    match model.page {
        Page::General => "General".to_owned(),
        Page::Converter => "Converter".to_owned(),
        Page::Addons => "Add-ons".to_owned(),
        Page::Wheels if model.new_wheel.is_some() => "New wheel".to_owned(),
        Page::Wheels => editor::wheel_display_name(model.config(), &model.wheel),
    }
}

#[cfg(test)]
mod tests;
