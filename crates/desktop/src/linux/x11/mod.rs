//! Whirl on X11: its events go to the thread of the wheel, and [`Display`] answers for it.

mod drag;
pub(super) mod keys;
pub(super) mod launch;
pub(super) mod window;
pub(super) mod x;

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::thread;

use whirl_app::run::Launch;
use whirl_app::session::{self, AppState, DragStep, quick};
use whirl_core::layout::Bounds;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, NotifyDetail, NotifyMode};

use super::display::Display;
use super::run::{Msg, send};
use super::{files, ui};

struct X11;

/// Connects. None when there is no X display.
pub fn connect() -> Option<&'static dyn Display> {
    x::init().ok()?;
    tracing::info!("backend=x11");
    Some(&X11)
}

/// The selected text, when it is the program in front that holds it. Another program's is left
/// over from earlier.
fn selection(front: u32) -> Option<String> {
    let x = x::get();
    let owner = x.owner(AtomEnum::PRIMARY.into());
    // The high bits of a window's number name the program it belongs to.
    let others = !x.conn.setup().resource_id_mask;
    if owner == 0 || front == 0 || owner & others != front & others {
        return None;
    }
    let bytes = x.selection(AtomEnum::PRIMARY.into(), x.atoms.UTF8_STRING)?;
    let text = String::from_utf8(bytes).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

impl Display for X11 {
    fn start(&self) -> bool {
        if window::create().is_err() {
            return false;
        }
        thread::spawn(|| {
            while let Ok(event) = x::get().conn.wait_for_event() {
                send(Msg::X(event));
            }
            // The display is gone.
            send(Msg::Quit);
        });
        true
    }

    fn pointer(&self) -> (i16, i16) {
        x::get().pointer().0
    }

    fn place(&self) -> Option<Bounds> {
        window::place()
    }

    fn show(&self, bounds: Bounds) -> bool {
        window::show(bounds)
    }

    fn hide(&self) {
        window::hide();
    }

    fn shape(&self, size: u32, ring_open: bool) {
        window::shape(size, ring_open);
    }

    fn present(&self, pixels: &[u8], size: u32, top: u32, height: u32) {
        window::present(pixels, size, top, height);
    }

    fn sync(&self) {
        // A round trip, so that a time holds the server's work.
        let _ = x::get().input_focus();
    }

    fn flush(&self) {
        let _ = x::get().conn.flush();
    }

    fn has_keyboard(&self) -> bool {
        let x = x::get();
        x.input_focus() == x.wheel()
    }

    fn sym(&self, code: u8, state: u16) -> u32 {
        x::get().keymap().sym(code, state)
    }

    fn grabs(&self) -> bool {
        true
    }

    fn registered(&self) -> Option<String> {
        keys::registered()
    }

    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        keys::claim(hotkey)
    }

    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        keys::release(hotkey)
    }

    fn take_escape(&self, mods: u32, on: bool) {
        keys::take_escape(mods, on);
    }

    fn watch_escape(&self, on: bool) {
        keys::watch_escape(on);
    }

    fn is_down(&self, key: u16) -> bool {
        keys::is_down(key)
    }

    fn wheel(&self) -> Option<isize> {
        Some(x::get().wheel() as isize).filter(|&w| w != 0)
    }

    fn foreground(&self) -> isize {
        launch::front() as isize
    }

    fn activate(&self, window: isize) {
        launch::activate(window as u32);
    }

    fn launcher(&self) -> &'static dyn Launch {
        &launch::Apps
    }

    fn windows(&self) -> Result<Vec<(isize, String, String)>, String> {
        Ok(launch::programs()
            .into_iter()
            .map(|p| (p.window as isize, p.name, p.title))
            .collect())
    }

    fn front(&self, front: isize) -> (Option<String>, Option<String>) {
        let front = front as u32;
        let ours = front == x::get().wheel();
        let selection = selection(front).filter(|_| !ours);
        let exe = launch::name_of(front).map(|name| name.to_lowercase());
        (selection, exe)
    }

    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String> {
        let x = x::get();
        let bytes = x
            .selection(x.atoms.CLIPBOARD, x.atoms.URI_LIST)
            .unwrap_or_default();
        let list = String::from_utf8_lossy(&bytes);
        Ok(files::addresses(&list)
            .into_iter()
            .filter_map(files::file_path)
            .collect())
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
}

thread_local! {
    /// The keys that are down, so that a repeat is told apart from a press.
    static DOWN: RefCell<HashSet<u8>> = RefCell::default();
}

pub fn handle(app: &AppState, event: Event) {
    let x = x::get();
    let wheel = x.wheel();
    match event {
        Event::KeyPress(e) => {
            let repeat = !DOWN.with_borrow_mut(|down| down.insert(e.detail));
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
            DOWN.with_borrow_mut(|down| down.remove(&e.detail));
            if e.event == wheel {
                ui::key_up(e.detail, u16::from(e.state));
            }
            app.post(quick::key_up);
        }
        Event::ButtonPress(e) => match e.detail {
            1 => ui::press((e.event_x, e.event_y)),
            3 => ui::secondary(),
            4 | 6 => ui::scroll(-1.0),
            5 | 7 => ui::scroll(1.0),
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
