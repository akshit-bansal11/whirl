//! A wheel opened while a file is being dragged. Every change to the drag session happens on the
//! main thread; the poll thread only ticks the state machine and asks the main thread to close.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::drag::{DragEffect, DragEvent, DragState, step};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::ui;
use crate::wheel::{self, AppState};

const POLL: Duration = Duration::from_millis(30);

struct Active {
    session: u32,
    state: DragState,
    opened: Instant,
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

/// Whether Escape is down now, or was pressed since the last call. During a drag the keyboard
/// stays with the source, so this is the only way to see it. The key is not swallowed: the source
/// still cancels its own drag.
fn escape_pressed() -> bool {
    // SAFETY: only reads the keyboard state.
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) != 0 }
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
    });
    let app = app.clone();
    // Forgets a press from before this drag.
    escape_pressed();
    thread::spawn(move || {
        loop {
            thread::sleep(POLL);
            // Read every time, so that "since the last call" stays recent.
            let escape = escape_pressed();
            if wheel::current(&app) != Some(session) {
                return;
            }
            let down = primary_button_down();
            let effect = match lock(&ACTIVE).as_mut().filter(|d| d.session == session) {
                Some(drag) if drag.state != DragState::Done => {
                    let now = u64::try_from(drag.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
                    // ButtonUp is ignored once released, so the grace period starts only once.
                    if !down {
                        drag.state = step(drag.state, DragEvent::ButtonUp(now)).0;
                    }
                    let (next, effect) = step(drag.state, DragEvent::Tick(now));
                    drag.state = next;
                    effect
                }
                // A note of this drag may still be up, and the source still has the keyboard.
                _ if down => DragEffect::None,
                _ => return,
            };
            if escape {
                app.post(move |app| {
                    if wheel::current(app) == Some(session) {
                        wheel::close(app, "esc");
                    }
                });
                return;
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

/// A drag came over the wheel. `paths` is empty when a copy is not possible. True when taken.
pub fn enter(app: &AppState, paths: Vec<PathBuf>) -> bool {
    // Fed even for a refused drag: the wheel stays under it until the button is released.
    let Some((session, _)) = feed(DragEvent::Enter) else {
        return false;
    };
    let count = paths.len();
    if count == 0 {
        tracing::info!("drag refused");
        return false;
    }
    tracing::info!("drag enter files={count}");
    wheel::converting::drag_enter(app, session, paths)
}

/// The drag moved over the wheel, in window pixels.
pub fn over(x: f64, y: f64) {
    if let Some((x, y)) = ui::units(x, y) {
        ui::pointer(x, y);
    }
}

/// The files were released on the wheel. With no `paths` the drop is ignored and the wheel
/// closes; so does a drop before the formats are known. True when the files were taken.
pub fn dropped(app: &AppState, paths: Vec<PathBuf>, at: Option<(f64, f64)>) -> bool {
    if feed(DragEvent::Drop).is_none() {
        return false;
    }
    if paths.is_empty() {
        wheel::close(app, "drag");
        return false;
    }
    tracing::info!("drag drop files={}", paths.len());
    let at = at.and_then(|(x, y)| ui::units(x, y));
    match at {
        Some((x, y)) if wheel::converting::mark_dropped(app, &paths) => {
            // The drag is over: the wheel now waits for the page to pick.
            end();
            ui::dropped(x, y);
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
