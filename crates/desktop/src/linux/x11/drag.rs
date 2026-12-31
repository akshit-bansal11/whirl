//! A wheel opened while a file or a link is being dragged, taken by XDND. The rules of one are in
//! `whirl_app::drag`. A source tells a window of a drag only when the pointer moves, so a wheel
//! that opens under a resting pointer moves it a pixel there and back.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use whirl_app::drag::Drag;
use whirl_app::session::{self, AppState, converting, quick};
use whirl_core::drag::{DragEffect, DragEvent};
use whirl_core::links::{Link, dropped_link, host};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::super::files;
use super::x;
use super::keys;
use crate::linux::ui;

const POLL: Duration = Duration::from_millis(30);
/// How long the drag gets to arrive before the wheel asks for a drop.
const OWN_DROP: Duration = Duration::from_millis(300);

struct Active {
    drag: Drag,
    opened: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

/// What a drag carries.
#[derive(Clone)]
enum Dragged {
    Files(Vec<PathBuf>),
    Link(Link),
    Nothing,
}

/// The drag that is over the window.
#[derive(Default)]
struct Over {
    source: Window,
    /// What it carries was asked for.
    asked: bool,
    carried: Option<Dragged>,
    /// A drop would be taken. Until what it carries has arrived, yes.
    refused: bool,
    /// Released before what it carries arrived.
    released: bool,
    /// Where it is, in the window.
    at: (i16, i16),
}

thread_local! {
    static OVER: RefCell<Over> = RefCell::default();
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn active() -> bool {
    lock(&ACTIVE).is_some()
}

fn waiting() -> bool {
    lock(&ACTIVE).as_ref().is_some_and(|a| a.drag.waiting())
}

pub fn end() {
    *lock(&ACTIVE) = None;
}

/// Moves the pointer a pixel there and back.
fn nudge() {
    let x = x::get();
    for step in [1, -1] {
        // 6 is a motion, and 1 says it is relative.
        let _ = x
            .conn
            .xtest_fake_input(6, 1, CURRENT_TIME, NONE, step, 0, 0);
    }
    let _ = x.conn.flush();
}

/// Starts the drag session and the thread that watches the button and the time limits.
pub fn watch(app: &AppState, session: u32) {
    *lock(&ACTIVE) = Some(Active {
        drag: Drag::new(session),
        opened: Instant::now(),
    });
    let app = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(POLL);
            let tick = {
                let mut guard = lock(&ACTIVE);
                let Some(active) = guard.as_mut().filter(|a| a.drag.session == session) else {
                    return;
                };
                let now = u64::try_from(active.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
                active.drag.tick(now, keys::is_down(0x01))
            };
            let Some(tick) = tick else {
                return;
            };
            if tick.nudge {
                nudge();
            }
            if tick.close {
                app.post(move |app| {
                    if lock(&ACTIVE)
                        .as_ref()
                        .is_some_and(|a| a.drag.session == session)
                    {
                        session::close(app, "drag");
                    }
                });
                return;
            }
        }
    });
}

/// Asks for a drop when the drag has not come over the wheel by itself.
pub fn expect(app: &AppState, session: u32) {
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(OWN_DROP);
        app.post(move |app| {
            if waiting() {
                session::ask_for_drop(app, session);
            }
        });
    });
}

/// Feeds the state machine. `None` when the open wheel is not a drag wheel.
fn feed(event: DragEvent) -> Option<(u32, DragEffect)> {
    let mut guard = lock(&ACTIVE);
    let drag = &mut guard.as_mut()?.drag;
    let effect = drag.feed(event);
    Some((drag.session, effect))
}

fn read(list: &str) -> Dragged {
    let all = files::addresses(list);
    let paths: Vec<PathBuf> = all.iter().filter_map(|a| files::file_path(a)).collect();
    if !paths.is_empty() {
        return Dragged::Files(paths);
    }
    match dropped_link(&all) {
        // A host in other letters can hide an address of this computer, so it is not asked for.
        Some(Link::Web(url)) if !host(&url).is_ascii() => Dragged::Nothing,
        Some(link) => Dragged::Link(link),
        None => Dragged::Nothing,
    }
}

/// Sends the source of the drag an answer.
fn answer(to: Window, kind: Atom, data: [u32; 5]) {
    let x = x::get();
    let message = ClientMessageEvent::new(32, to, kind, data);
    let _ = x.conn.send_event(false, to, EventMask::NO_EVENT, message);
    let _ = x.conn.flush();
}

/// The XDND messages.
pub fn message(app: &AppState, e: &ClientMessageEvent) {
    let x = x::get();
    let a = &x.atoms;
    if e.window != x.wheel() || e.format != 32 {
        return;
    }
    let data = e.data.as_data32();
    let source = data[0];
    if e.type_ == a.XdndEnter {
        tracing::info!("drag over the window");
        OVER.set(Over {
            source,
            ..Over::default()
        });
    } else if e.type_ == a.XdndPosition {
        let root = ((data[2] >> 16) as i16, data[2] as i16);
        let at = ui::local(root);
        let first = OVER.with_borrow_mut(|over| {
            over.source = source;
            over.at = at;
            !std::mem::replace(&mut over.asked, true)
        });
        // Fed even for a refused drag: the wheel stays under it until the button is released.
        if first && feed(DragEvent::Enter).is_some() {
            let _ = x.conn.convert_selection(
                x.wheel(),
                a.XdndSelection,
                a.URI_LIST,
                a.WHIRL_DATA,
                data[3],
            );
        }
        ui::drag_over(at);
        let yes = u32::from(active() && !OVER.with_borrow(|over| over.refused));
        // Bit 1: positions are wanted everywhere in the window.
        let reply = [x.wheel(), yes | 2, 0, 0, yes * a.XdndActionCopy];
        answer(source, a.XdndStatus, reply);
    } else if e.type_ == a.XdndLeave {
        leave(app);
    } else if e.type_ == a.XdndDrop {
        if OVER.with_borrow(|over| over.carried.is_some()) {
            dropped(app);
        } else {
            OVER.with_borrow_mut(|over| over.released = true);
        }
    }
}

/// What the drag carries has arrived.
pub fn data(app: &AppState, e: &SelectionNotifyEvent) {
    let x = x::get();
    if e.requestor != x.wheel() || e.selection != x.atoms.XdndSelection {
        return;
    }
    let carried = if e.property == NONE {
        Dragged::Nothing
    } else {
        let bytes = x.bytes(x.wheel(), x.atoms.WHIRL_DATA);
        let _ = x.conn.delete_property(x.wheel(), x.atoms.WHIRL_DATA);
        read(&String::from_utf8_lossy(&bytes))
    };
    let Some(session) = lock(&ACTIVE).as_ref().map(|a| a.drag.session) else {
        return;
    };
    let taken = match &carried {
        Dragged::Files(paths) => {
            tracing::info!("drag enter files={}", paths.len());
            converting::drag_enter(app, session, paths.clone())
        }
        Dragged::Link(link) => {
            tracing::info!("drag enter link");
            converting::link_enter(app, session, link.clone())
        }
        Dragged::Nothing => {
            tracing::info!("drag refused");
            session::ask_for_drop(app, session);
            false
        }
    };
    let released = OVER.with_borrow_mut(|over| {
        over.carried = Some(carried);
        over.refused = !taken;
        over.released
    });
    if released {
        dropped(app);
    }
}

/// What was dragged was released on the wheel.
fn dropped(app: &AppState) {
    let x = x::get();
    let (source, carried, at) =
        OVER.with_borrow(|over| (over.source, over.carried.clone(), over.at));
    let taken =
        feed(DragEvent::Drop).is_some() && !matches!(carried, None | Some(Dragged::Nothing));
    let reply = [
        x.wheel(),
        u32::from(taken),
        u32::from(taken) * x.atoms.XdndActionCopy,
        0,
        0,
    ];
    answer(source, x.atoms.XdndFinished, reply);
    let stays = match &carried {
        Some(Dragged::Files(paths)) => {
            tracing::info!("drag drop files={}", paths.len());
            converting::mark_dropped(app, paths)
        }
        Some(Dragged::Link(link)) => {
            tracing::info!("drag drop link");
            converting::link_dropped(app, link)
        }
        Some(Dragged::Nothing) | None => {
            session::close(app, "drag");
            return;
        }
    };
    if stays {
        // The drag is over: the wheel now waits for the pick. Nothing has to be held.
        end();
        quick::disarm(app);
        ui::dropped(at);
    } else {
        session::close(app, "drop");
    }
}

/// The drag left the wheel, or was released there after a refusal.
fn leave(app: &AppState) {
    OVER.set(Over::default());
    let Some((_, effect)) = feed(DragEvent::Leave) else {
        return;
    };
    ui::leave();
    if effect == DragEffect::Close {
        session::close(app, "drag");
    }
}
