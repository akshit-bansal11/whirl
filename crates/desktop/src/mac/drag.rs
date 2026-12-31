//! A wheel opened while a file or a link is being dragged. The rules of one are in
//! `whirl_app::drag`. macOS tells a panel of a drag only once the pointer moves, and Whirl cannot
//! end a drag by itself without a permission: the person lets go.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use objc2::{class, msg_send};
use whirl_app::drag::Drag;
use whirl_app::session::{self, AppState, converting, quick};
use whirl_core::drag::{DragEffect, DragEvent};
use whirl_core::links::{Link, dropped_link, host};

use super::sys::{Id, items, ns, text};
use super::{files, hotkey, ui};

const POLL: Duration = Duration::from_millis(30);
/// How long the drag gets to arrive before the wheel asks for a drop.
const OWN_DROP: Duration = Duration::from_millis(300);
/// The drag operation "copy".
const COPY: usize = 1;

struct Active {
    drag: Drag,
    opened: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

thread_local! {
    /// What the drag over the wheel was answered.
    static ANSWER: Cell<usize> = const { Cell::new(0) };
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
                active.drag.tick(now, hotkey::buttons() & 1 != 0)
            };
            let Some(tick) = tick else {
                return;
            };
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

/// What a drag carries.
enum Dragged {
    Files(Vec<PathBuf>),
    Link(Link),
    Nothing,
}

fn read(info: Id) -> Dragged {
    // SAFETY: `info` is the drag this call is about.
    let all: Id = unsafe {
        let board: Id = msg_send![info, draggingPasteboard];
        msg_send![board, pasteboardItems]
    };
    let paths = files::paths(all);
    if !paths.is_empty() {
        return Dragged::Files(paths);
    }
    let address = items(all).into_iter().find_map(|item| {
        // SAFETY: a pasteboard item.
        let found: Id = unsafe { msg_send![item, stringForType: &*ns("public.url")] };
        text(found)
    });
    match address.and_then(|address| dropped_link(&[&address])) {
        // A host in other letters can hide an address of this Mac, so it is not asked for.
        Some(Link::Web(url)) if !host(&url).is_ascii() => Dragged::Nothing,
        Some(link) => Dragged::Link(link),
        None => Dragged::Nothing,
    }
}

/// A drag came over the wheel. The operation it is answered with: 0 is refused.
pub fn entered(info: Id) -> usize {
    ANSWER.set(0);
    // Fed even for a refused drag: the wheel stays under it until the button is released.
    let (Some(app), Some((session, _))) = (ui::app(), feed(DragEvent::Enter)) else {
        return 0;
    };
    let taken = match read(info) {
        Dragged::Files(paths) => {
            tracing::info!("drag enter files={}", paths.len());
            converting::drag_enter(&app, session, paths)
        }
        Dragged::Link(link) => {
            tracing::info!("drag enter link");
            converting::link_enter(&app, session, link)
        }
        Dragged::Nothing => {
            tracing::info!("drag refused");
            session::ask_for_drop(&app, session);
            false
        }
    };
    if taken {
        // SAFETY: as above.
        let allowed: usize = unsafe { msg_send![info, draggingSourceOperationMask] };
        // Copy where the source allows it, else the lowest it does.
        let lowest = allowed & allowed.wrapping_neg();
        ANSWER.set(if allowed & COPY != 0 { COPY } else { lowest });
    }
    ANSWER.get()
}

pub fn operation() -> usize {
    ANSWER.get()
}

/// What was dragged was released on the wheel. True when it was taken.
pub fn dropped(info: Id, at: (f64, f64)) -> bool {
    let (Some(app), Some((_, _))) = (ui::app(), feed(DragEvent::Drop)) else {
        return false;
    };
    let stays = match &read(info) {
        Dragged::Files(paths) => {
            tracing::info!("drag drop files={}", paths.len());
            converting::mark_dropped(&app, paths)
        }
        Dragged::Link(link) => {
            tracing::info!("drag drop link");
            converting::link_dropped(&app, link)
        }
        Dragged::Nothing => {
            session::close(&app, "drag");
            return false;
        }
    };
    if stays {
        // The drag is over: the wheel now waits for the pick. Nothing has to be held.
        end();
        quick::disarm(&app);
        ui::dropped(at);
    } else {
        session::close(&app, "drop");
    }
    true
}

/// The drag left the wheel, or was released there after a refusal.
pub fn leave() {
    let (Some(app), Some((_, effect))) = (ui::app(), feed(DragEvent::Leave)) else {
        return;
    };
    ui::leave();
    if effect == DragEffect::Close {
        session::close(&app, "drag");
    }
}
