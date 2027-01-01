//! The program's loop. One thread owns the wheel: it takes the display's events, work of other
//! threads and the timers, one after another.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Instant;

use whirl_app::session::{self, AppState, converting};
use whirl_app::{converter, settings, video};
use whirl_core::store::{self, Loaded};

use super::display::{self, Display, get as display};
use super::{files, shell, shortcuts, sys, tray, ui, wayland, x11};
use crate::single::{self, Word};

/// What wakes the thread of the wheel.
pub enum Msg {
    X(x11rb::protocol::Event),
    /// An event of the wheel's surfaces, with the number of the wheel it was for.
    Wayland(u32, wayland::Event),
    /// A second start said a word.
    Word(Word),
    /// Work was posted.
    Wake,
    Tray(tray::Command),
    Quit,
}

static SENDER: OnceLock<Sender<Msg>> = OnceLock::new();

pub fn send(msg: Msg) {
    if let Some(sender) = SENDER.get() {
        // Only fails when the loop has ended, and the program with it.
        let _ = sender.send(msg);
    }
}

/// Wayland where the compositor lets a window lie over the others, else X11, which on such a
/// desktop goes through XWayland. `WHIRL_BACKEND` overrides, for tests.
fn choose() -> Option<&'static dyn Display> {
    match std::env::var("WHIRL_BACKEND").as_deref() {
        Ok("x11") => x11::connect(),
        Ok("wayland") => wayland::connect(),
        _ => wayland::connect().or_else(x11::connect),
    }
}

/// Takes over a config.json that was changed by hand, its shortcut too. A file that cannot be
/// used changes nothing.
fn reload(app: &AppState, dir: &Path) {
    let loaded = store::load(dir);
    if let Some(problem) = loaded.problem {
        tracing::warn!("config problem");
        session::notify(app, problem);
        return;
    }
    if *app.config() == loaded.config {
        return;
    }
    if !display().grabs() {
        *app.config() = loaded.config;
        tracing::info!("config reloaded");
        return;
    }
    let wanted = loaded.config.hotkey.clone();
    let problem = settings::take_over(
        &wanted,
        || display().registered(),
        |hotkey| display().claim(hotkey),
        |hotkey| display().release(hotkey),
    );
    *app.config() = loaded.config;
    let held = display().registered();
    app.host().set_tooltip(&format!(
        "Whirl ({})",
        held.as_deref().unwrap_or("no shortcut")
    ));
    tracing::info!("config reloaded");
    let taken = (held.as_deref() != Some(wanted.as_str())).then(|| {
        tracing::warn!("shortcut not registered");
        format!("The shortcut {wanted} could not be registered. Pick another.")
    });
    if let Some(text) = problem.or(taken) {
        session::notify(app, text);
    }
}

pub fn run(loaded: Loaded, config: PathBuf, socket: PathBuf, settings: bool, open: bool) {
    let (sender, queue) = mpsc::channel();
    let _ = SENDER.set(sender);
    let Some(chosen_display) = choose() else {
        tracing::error!("no display");
        std::process::exit(1);
    };
    display::set(chosen_display);
    let hotkey = loaded.config.hotkey.clone();
    let tray = tray::Tray::default();
    let app = shell::new(loaded, tray.clone());
    ui::init(&app);
    if !display().start() {
        tracing::error!("no wheel window");
        std::process::exit(1);
    }
    if single::listen(&socket, |word| send(Msg::Word(word))).is_err() {
        tracing::warn!("a second start cannot reach this one");
    }
    if settings {
        app.post(|app| app.host().open_settings());
    }
    if open {
        send(Msg::Word(Word::Open));
    }
    let grabs = display().grabs();
    tray.set_tooltip(&if grabs {
        format!("Whirl ({hotkey})")
    } else {
        "Whirl (bind a key to: whirl --open)".to_owned()
    });
    tray.start(|command| send(Msg::Tray(command)));
    if grabs && let Err(why) = display().claim(&hotkey) {
        tracing::warn!("shortcut not registered");
        let text = format!("{why}. Open Whirl from its tray item.");
        app.post(move |app| session::notify(app, text));
    }
    let watching = app.clone();
    sys::watch(&config.clone(), "config.json", move || {
        let dir = config.clone();
        watching.post(move |app| reload(app, &dir));
    });
    if !grabs {
        let asking = app.clone();
        shortcuts::start(
            hotkey,
            |word| send(Msg::Word(word)),
            move || asking.post(say_no_shortcut),
        );
    }
    converter::sweep_leftovers(files::Linux);
    video::sweep_asks();
    // The run that drives the app waits for these words.
    if grabs {
        tracing::info!(target: "whirl::linux::x11", "ready");
    } else {
        tracing::info!(target: "whirl::linux::wayland", "ready");
    }

    loop {
        let msg = match ui::deadline() {
            Some(at) => queue.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Msg::X(event)) => x11::handle(&app, event),
            Ok(Msg::Wayland(wheel, event)) => wayland::handle(&app, wheel, event),
            Ok(Msg::Word(Word::Settings)) => app.post(|app| app.host().open_settings()),
            Ok(Msg::Word(Word::Open)) => shell::open_word(&app),
            Ok(Msg::Word(Word::Release)) => shell::release_word(),
            Ok(Msg::Wake) => app.run_queued(),
            Ok(Msg::Tray(command)) => chosen(&app, command),
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        ui::fire();
        display().flush();
    }
    tracing::info!("quit");
}

/// In a wheel, the first time only: a desktop set up by hand is not told at every start.
fn say_no_shortcut(app: &AppState) {
    let told = files::places().map(|places| places.data.join("shortcut-told"));
    let first = told.is_none_or(|path| std::fs::File::create_new(path).is_ok());
    if first {
        session::notify(app, shortcuts::NO_SHORTCUT.to_owned());
    }
}

fn chosen(app: &AppState, command: tray::Command) {
    match command {
        tray::Command::Open => session::open(app),
        tray::Command::Settings => app.host().open_settings(),
        tray::Command::Undo => converting::undo(app),
        tray::Command::Cancel => converting::cancel(app),
        tray::Command::Quit => {
            if !app.quitting() {
                app.set_quitting(true);
                app.post(converting::quit);
            }
        }
    }
}
