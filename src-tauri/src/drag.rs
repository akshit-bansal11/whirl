//! A wheel opened while a file is being dragged. Every change to the drag session happens on the
//! main thread; the poll thread only ticks the state machine and asks the main thread to close.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, DragDropEvent, Emitter, Manager};
use whirl_core::drag::{DragEffect, DragEvent, DragState, step};
use whirl_core::view::{Mode, WheelModel};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

use crate::{wheel, window};

const POLL: Duration = Duration::from_millis(30);
/// Width of the wheel in the units the page draws in.
const UNITS: f64 = 520.0;

struct Active {
    session: u32,
    state: DragState,
    opened: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
/// The dragged files. They never go to the page or the log.
static FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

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

/// Forgets the drag session. The poll thread then ends.
pub fn end() {
    *lock(&ACTIVE) = None;
    lock(&FILES).clear();
}

/// Starts the drag session and the thread that watches the button and the time limits.
pub fn watch(app: &AppHandle, session: u32) {
    *lock(&ACTIVE) = Some(Active {
        session,
        state: DragState::Waiting { since: 0 },
        opened: Instant::now(),
    });
    let app = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(POLL);
            let effect = {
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
                effect
            };
            if effect == DragEffect::Close {
                let handle = app.clone();
                let closed = app.run_on_main_thread(move || {
                    if lock(&ACTIVE).as_ref().is_some_and(|d| d.session == session) {
                        wheel::close(&handle, "drag");
                    }
                });
                if let Err(e) = closed {
                    tracing::warn!("drag close failed: {e}");
                }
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

fn emit<T: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(e) = app.emit_to(window::LABEL, event, payload) {
        tracing::warn!("emit failed: {e}");
    }
}

/// Window pixels to wheel units.
fn point(app: &AppHandle, x: f64, y: f64) -> Option<serde_json::Value> {
    let width = app
        .get_webview_window(window::LABEL)?
        .inner_size()
        .ok()?
        .width;
    let scale = UNITS / f64::from(width.max(1));
    Some(serde_json::json!({ "x": x * scale, "y": y * scale }))
}

/// Handles a file drag over the wheel window.
pub fn on_event(app: &AppHandle, event: &DragDropEvent) {
    match event {
        DragDropEvent::Enter { paths, .. } => {
            if !active() {
                return;
            }
            if paths.is_empty() {
                wheel::close(app, "drag");
                return;
            }
            let Some((session, _)) = feed(DragEvent::Enter) else {
                return;
            };
            lock(&FILES).clone_from(paths);
            let count = paths.len();
            tracing::info!("drag enter files={count}");
            let noun = if count == 1 { "file" } else { "files" };
            let model = WheelModel {
                session,
                mode: Mode::Drag,
                title: format!("{count} {noun}"),
                waiting: false,
                sets: Vec::new(),
                active_set: 0,
                note: None,
            };
            emit(app, "wheel://model", model);
        }
        DragDropEvent::Over { position } => {
            if !active() {
                return;
            }
            if let Some(at) = point(app, position.x, position.y) {
                emit(app, "wheel://drag", at);
            }
        }
        DragDropEvent::Drop { paths, position } => {
            if feed(DragEvent::Drop).is_none() {
                return;
            }
            tracing::info!("drag drop files={}", paths.len());
            if let Some(at) = point(app, position.x, position.y) {
                emit(app, "wheel://drop", at);
            }
            wheel::close(app, "drop");
        }
        DragDropEvent::Leave => {
            let Some((_, effect)) = feed(DragEvent::Leave) else {
                return;
            };
            emit(app, "wheel://leave", serde_json::json!({}));
            if effect == DragEffect::Close {
                wheel::close(app, "drag");
            }
        }
        _ => {}
    }
}
