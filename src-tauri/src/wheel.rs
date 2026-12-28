//! Wheel sessions. `open` and `close` are the only places one starts and ends.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, State};
use whirl_core::view::{Mode, WheelModel};

use crate::{drag, drop_target, tray, window};

#[derive(Default)]
pub struct AppState {
    session: Mutex<Option<(u32, Mode)>>,
    next: AtomicU32,
    previous: AtomicIsize,
    t0: Mutex<Option<Instant>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn current(state: &AppState) -> Option<u32> {
    lock(&state.session).map(|(n, _)| n)
}

/// Opens the wheel at the cursor, or closes it when it is already open.
pub fn open(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if current(&state).is_some() {
        // A drag wheel stays: the shortcut may repeat while the file is still held.
        if !drag::active() {
            close(app, "toggle");
        }
        return;
    }
    *lock(&state.t0) = Some(Instant::now());
    state
        .previous
        .store(window::foreground(), Ordering::Relaxed);
    let (Some(hwnd), Some(bounds)) = (window::handle(app), window::place(app)) else {
        tracing::warn!("open failed: no window or monitor");
        return;
    };
    let dragging = drag::primary_button_down();
    if dragging && !drop_target::installed() {
        tracing::warn!("drag unavailable: no drop target");
        tray::set_tooltip(app, "Whirl: file drag is unavailable");
        return;
    }
    window::set_region(hwnd, bounds.size, false);
    window::show_noactivate(hwnd, bounds);
    // A drag wheel never takes focus: the drag belongs to the other program.
    if !dragging {
        // Tauri's set_focus does nothing here: it never saw the window being shown.
        window::set_foreground(hwnd);
        if window::foreground() != hwnd {
            tracing::warn!("focus refused");
        }
    }
    let (mode, title) = if dragging {
        (Mode::Drag, "Waiting")
    } else {
        (Mode::Hotkey, "Whirl")
    };
    let session = state.next.fetch_add(1, Ordering::Relaxed) + 1;
    *lock(&state.session) = Some((session, mode));
    let model = WheelModel {
        session,
        mode,
        title: title.to_owned(),
        waiting: dragging,
        sets: Vec::new(),
        active_set: 0,
        note: None,
    };
    if let Err(e) = app.emit_to(window::LABEL, "wheel://model", model) {
        tracing::warn!("emit failed: {e}");
    }
    if dragging {
        tracing::info!("open mode=drag session={session}");
        drag::watch(app, session);
    } else {
        tracing::info!("open mode=hotkey session={session}");
    }
}

/// Ends the session, if any. Focus goes back only when the wheel still holds it.
pub fn close(app: &AppHandle, reason: &str) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let taken = lock(&state.session).take();
    if taken.is_none() {
        return;
    }
    drag::end();
    if let Some(hwnd) = window::handle(app) {
        let had_focus = window::foreground() == hwnd;
        window::hide(hwnd);
        let previous = state.previous.load(Ordering::Relaxed);
        if had_focus && previous != 0 {
            window::set_foreground(previous);
        }
    }
    if let Err(e) = app.emit_to(window::LABEL, "wheel://closed", serde_json::json!({})) {
        tracing::warn!("emit failed: {e}");
    }
    tracing::info!("close reason={reason}");
}

#[tauri::command]
pub fn wheel_mounted(app: AppHandle) {
    tracing::info!("ready");
    // Here, not at startup: a reloaded page has new child windows.
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || drop_target::install(&handle)) {
        tracing::warn!("drop target not installed: {e}");
    }
}

#[tauri::command]
pub fn painted(state: State<'_, AppState>, session: u32) {
    if current(&state) != Some(session) {
        return;
    }
    let t0 = *lock(&state.t0);
    if let Some(t0) = t0 {
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        tracing::info!("painted session={session} ms={ms:.1}");
    }
}

#[tauri::command]
pub fn close_wheel(app: AppHandle, state: State<'_, AppState>, session: u32) {
    if current(&state) == Some(session) {
        close(&app, "esc");
    }
}
