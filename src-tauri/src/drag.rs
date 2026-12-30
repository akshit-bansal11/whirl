//! A wheel opened while a file is being dragged. Every change to the drag session happens on the
//! main thread; the poll thread only ticks the state machine and asks the main thread to close.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::drag::{DragEffect, DragEvent, DragState, step};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::drop_target::Dragged;
use crate::wheel::{self, AppState};
use crate::{input, ui, window};

const POLL: Duration = Duration::from_millis(30);
/// How long the drag, then the drop, get to arrive before the wheel asks for a drop by hand.
const OWN_DROP: Duration = Duration::from_millis(300);
/// How long the pointer is moved, a pixel there and back, for the drag to be noticed.
const NUDGE_MS: u64 = 600;

struct Active {
    session: u32,
    state: DragState,
    opened: Instant,
    /// The wheel has tried to end this drag itself.
    tried: bool,
    /// The button-up was sent: the drop that follows is ours.
    sent: bool,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the primary mouse button is held right now.
pub fn primary_button_down() -> bool {
    // SAFETY: both calls only read system state.
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(i32::from(key.0)) < 0
    }
}

/// Whether the open wheel is a drag wheel.
pub fn active() -> bool {
    lock(&ACTIVE).is_some()
}

/// Whether the drag wheel still waits for the drag to come over it.
pub fn waiting() -> bool {
    lock(&ACTIVE)
        .as_ref()
        .is_some_and(|d| matches!(d.state, DragState::Waiting { .. }))
}

/// Forgets the drag session. The poll thread then ends.
pub fn end() {
    *lock(&ACTIVE) = None;
}

/// Starts the drag session and the thread that watches the button and the time limits.
pub fn watch(app: &AppState, session: u32) {
    *lock(&ACTIVE) = Some(Active {
        session,
        state: DragState::Waiting { since: 0 },
        opened: Instant::now(),
        tried: false,
        sent: false,
    });
    let app = app.clone();
    thread::spawn(move || {
        let mut back = false;
        loop {
            thread::sleep(POLL);
            let (effect, unseen) = {
                let mut guard = lock(&ACTIVE);
                let Some(drag) = guard.as_mut().filter(|d| d.session == session) else {
                    return;
                };
                if drag.state == DragState::Done {
                    return;
                }
                let now = u64::try_from(drag.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
                // ButtonUp is ignored once released, so the grace period starts only once.
                if !primary_button_down() {
                    drag.state = step(drag.state, DragEvent::ButtonUp(now)).0;
                }
                let (next, effect) = step(drag.state, DragEvent::Tick(now));
                drag.state = next;
                (
                    effect,
                    matches!(next, DragState::Waiting { .. }) && now < NUDGE_MS,
                )
            };
            // Windows tells a drop target of a drag only when the pointer moves.
            if unseen {
                let back_now = back;
                back = !back;
                app.post(move |_| {
                    if waiting()
                        && let Some(hwnd) = window::handle()
                    {
                        input::nudge(hwnd, back_now);
                    }
                });
            }
            if effect == DragEffect::Close {
                app.post(move |app| {
                    if lock(&ACTIVE).as_ref().is_some_and(|d| d.session == session) {
                        wheel::close(app, "drag");
                    }
                });
                return;
            }
        }
    });
}

/// Feeds the state machine. `None` when the open wheel is not a drag wheel.
fn feed(event: DragEvent) -> Option<(u32, DragEffect)> {
    let mut guard = lock(&ACTIVE);
    let drag = guard.as_mut()?;
    let (next, effect) = step(drag.state, event);
    drag.state = next;
    Some((drag.session, effect))
}

/// Whether the drag of `session` is still waiting for something.
fn open(session: u32) -> bool {
    lock(&ACTIVE)
        .as_ref()
        .is_some_and(|d| d.session == session && d.state != DragState::Done)
}

/// Runs `task` on the wheel's thread after [`OWN_DROP`], if the drag of `session` is still on.
fn later(app: &AppState, session: u32, task: impl FnOnce(&AppState) + Send + 'static) {
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(OWN_DROP);
        app.post(move |app| {
            if open(session) {
                task(app);
            }
        });
    });
}

/// Asks for a drop by hand when the drag has not come over the wheel by itself.
pub fn expect(app: &AppState, session: u32) {
    later(app, session, move |app| {
        if waiting() {
            wheel::ask_for_drop(app, session);
        }
    });
}

/// Ends the accepted drag with a drop on our own wheel, so that the user does not have to.
fn take(app: &AppState, session: u32) {
    let armed = lock(&ACTIVE)
        .as_ref()
        .is_some_and(|d| d.session == session && d.state == DragState::Armed);
    // Let go already: the drop is the user's own.
    if !armed || !primary_button_down() {
        return;
    }
    // The end-to-end tests of dropping by hand switch this off.
    if cfg!(feature = "e2e") && std::env::var_os("WHIRL_E2E_BY_HAND").is_some() {
        give_up(app, session);
        return;
    }
    if let Some(d) = lock(&ACTIVE).as_mut() {
        d.sent = true;
    }
    if !window::handle().is_some_and(input::release_drag_on) {
        give_up(app, session);
        return;
    }
    later(app, session, move |app| give_up(app, session));
}

/// The drop did not come about: it is left to the user.
fn give_up(app: &AppState, session: u32) {
    tracing::info!("drag not taken");
    if let Some(d) = lock(&ACTIVE).as_mut() {
        d.sent = false;
    }
    wheel::ask_for_drop(app, session);
}

/// A drag came over the wheel. True when taken.
pub fn enter(app: &AppState, dragged: Dragged) -> bool {
    // Fed even for a refused drag: the wheel stays under it until the button is released.
    let Some((session, _)) = feed(DragEvent::Enter) else {
        return false;
    };
    let taken = match dragged {
        Dragged::Files(paths) => {
            tracing::info!("drag enter files={}", paths.len());
            wheel::converting::drag_enter(app, session, paths)
        }
        Dragged::Link(link) => {
            tracing::info!("drag enter link");
            wheel::converting::link_enter(app, session, link)
        }
        Dragged::Nothing => {
            tracing::info!("drag refused");
            wheel::ask_for_drop(app, session);
            false
        }
    };
    let first = taken
        && lock(&ACTIVE)
            .as_mut()
            .filter(|d| d.session == session)
            .is_some_and(|d| !std::mem::replace(&mut d.tried, true));
    if first {
        // After the answer to this call: the source has to get it first.
        app.post(move |app| take(app, session));
    }
    taken
}

/// The drag moved over the wheel, in window pixels.
pub fn over(x: f64, y: f64) {
    if let Some((x, y)) = ui::units(x, y) {
        ui::pointer(x, y);
    }
}

/// What was dragged was released on the wheel. When it carries nothing the drop is ignored and
/// the wheel closes; so does a drop before the formats are known. True when it was taken.
pub fn dropped(app: &AppState, dragged: Dragged, at: Option<(f64, f64)>) -> bool {
    let ours = lock(&ACTIVE).as_ref().is_some_and(|d| d.sent);
    let Some((session, _)) = feed(DragEvent::Drop) else {
        return false;
    };
    let at = at.and_then(|(x, y)| ui::units(x, y));
    let stays = match &dragged {
        Dragged::Files(paths) => {
            tracing::info!("drag drop files={}", paths.len());
            at.is_some() && wheel::converting::mark_dropped(app, paths)
        }
        Dragged::Link(link) => {
            tracing::info!("drag drop link");
            at.is_some() && wheel::converting::link_dropped(app, link)
        }
        Dragged::Nothing => {
            wheel::close(app, "drag");
            return false;
        }
    };
    match at {
        Some((x, y)) if stays => {
            // The drag is over: the wheel now waits for the page to pick.
            end();
            if ours {
                // Nothing is picked yet: a held Quick shortcut still picks when it is let go.
                ui::took();
                wheel::ring_opened(app, session);
            } else {
                // From the drop on nothing has to be held.
                wheel::quick::disarm(app);
                ui::dropped(x, y);
            }
        }
        _ => wheel::close(app, "drop"),
    }
    true
}

/// The drag left the wheel, or was released there after a refusal.
pub fn leave(app: &AppState) {
    let Some((_, effect)) = feed(DragEvent::Leave) else {
        return;
    };
    ui::leave();
    if effect == DragEffect::Close {
        wheel::close(app, "drag");
    }
}
