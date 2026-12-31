//! Whirl on X11. One thread owns the wheel: it takes X events, work of other threads and the
//! timers, one after another.

mod drag;
pub(super) mod keys;
pub(super) mod launch;
mod launched;
mod secret;
mod shell;
mod ui;
pub(super) mod window;
pub(super) mod x;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Instant;

use whirl_app::session::{self, AppState, converting, quick};
use whirl_app::{converter, settings, video};
use whirl_core::store::{self, Loaded};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{NotifyDetail, NotifyMode};

use super::{files, sys, tray};
use crate::single;

/// What wakes the thread of the wheel.
enum Msg {
    Event(Event),
    /// Work was posted.
    Wake,
    Tray(tray::Command),
    Quit,
}

static SENDER: OnceLock<Sender<Msg>> = OnceLock::new();

fn send(msg: Msg) {
    if let Some(sender) = SENDER.get() {
        // Only fails when the loop has ended, and the program with it.
        let _ = sender.send(msg);
    }
}

/// Takes over a config.json that was changed by hand, its shortcut too. A file that cannot be
/// used changes nothing.
fn reload(app: &AppState, dir: &std::path::Path) {
    let loaded = store::load(dir);
    if let Some(problem) = loaded.problem {
        tracing::warn!("config problem");
        session::notify(app, problem);
        return;
    }
    if *app.config() == loaded.config {
        return;
    }
    let wanted = loaded.config.hotkey.clone();
    let problem = settings::take_over(&wanted, keys::registered, keys::claim, keys::release);
    *app.config() = loaded.config;
    let held = keys::registered();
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

pub fn run(loaded: Loaded, config: PathBuf, socket: PathBuf, settings: bool) {
    if x::init().is_err() {
        tracing::error!("no X display");
        std::process::exit(1);
    }
    let (sender, queue) = mpsc::channel();
    let _ = SENDER.set(sender);
    let hotkey = loaded.config.hotkey.clone();
    let tray = tray::Tray::default();
    let app = shell::new(loaded, tray.clone());
    if window::create().is_err() {
        tracing::error!("no wheel window");
        std::process::exit(1);
    }
    ui::init(&app);
    let asking = app.clone();
    let asked = move || asking.post(|app| app.host().open_settings());
    if single::listen(&socket, asked).is_err() {
        tracing::warn!("a second start cannot open the settings");
    }
    if settings {
        app.post(|app| app.host().open_settings());
    }
    tray.set_tooltip(&format!("Whirl ({hotkey})"));
    tray.start(|command| send(Msg::Tray(command)));
    thread::spawn(|| {
        while let Ok(event) = x::get().conn.wait_for_event() {
            send(Msg::Event(event));
        }
        // The display is gone.
        send(Msg::Quit);
    });
    if let Err(why) = keys::claim(&hotkey) {
        tracing::warn!("shortcut not registered");
        let text = format!("{why}. Open Whirl from its tray item.");
        app.post(move |app| session::notify(app, text));
    }
    let watching = app.clone();
    sys::watch(&config.clone(), "config.json", move || {
        let dir = config.clone();
        watching.post(move |app| reload(app, &dir));
    });
    converter::sweep_leftovers(files::Linux);
    video::sweep_asks();
    tracing::info!("ready");

    // The keys that are down, so that a repeat is told apart from a press.
    let mut down = HashSet::new();
    loop {
        let msg = match ui::deadline() {
            Some(at) => queue.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Msg::Event(event)) => handle(&app, event, &mut down),
            Ok(Msg::Wake) => app.run_queued(),
            Ok(Msg::Tray(command)) => chosen(&app, command),
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        ui::fire();
        let _ = x::get().conn.flush();
    }
    tracing::info!("quit");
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

fn handle(app: &AppState, event: Event, down: &mut HashSet<u8>) {
    let x = x::get();
    let wheel = x.wheel();
    match event {
        Event::KeyPress(e) => {
            let repeat = !down.insert(e.detail);
            let state = u16::from(e.state);
            if keys::is_shortcut(e.detail, state) {
                if !repeat {
                    session::press(app, keys::registered().as_deref());
                }
            } else if e.event == x.root && keys::is_escape(e.detail) {
                tracing::info!("escape by grab");
                ui::escape();
            } else if e.event == wheel {
                ui::key_down(e.detail, state, repeat);
            }
        }
        Event::KeyRelease(e) => {
            down.remove(&e.detail);
            if e.event == wheel {
                ui::key_up(e.detail, u16::from(e.state));
            }
            app.post(quick::key_up);
        }
        Event::ButtonPress(e) => match e.detail {
            1 => ui::press((e.event_x, e.event_y)),
            3 => ui::secondary(),
            4 => ui::scroll(-1.0),
            5 => ui::scroll(1.0),
            _ => {}
        },
        Event::ButtonRelease(e) => {
            if e.detail == 1 {
                ui::release();
            }
        }
        Event::MotionNotify(e) => ui::moved((e.event_x, e.event_y), (e.root_x, e.root_y)),
        Event::LeaveNotify(e) => {
            if e.mode == NotifyMode::NORMAL {
                ui::leave();
            }
        }
        Event::FocusIn(e) | Event::FocusOut(e) => {
            // A grab of the shortcut moves no focus, and neither does the pointer.
            let grab = e.mode == NotifyMode::GRAB || e.mode == NotifyMode::UNGRAB;
            if e.event == wheel && !grab && e.detail != NotifyDetail::POINTER {
                // What is true now, not what was when the event was sent.
                ui::focus(x.input_focus() == wheel);
            }
        }
        Event::Expose(e) => {
            if e.window == wheel && e.count == 0 {
                ui::expose();
            }
        }
        Event::ClientMessage(e) => drag::message(app, &e),
        Event::SelectionNotify(e) => drag::data(app, &e),
        Event::SelectionRequest(e) => x.give_clipboard(&e),
        Event::SelectionClear(e) => x.clipboard_lost(e.selection),
        Event::MappingNotify(_) => x.read_keymap(),
        _ => {}
    }
}
