//! Does what the session asks of the window: timers, dialogs, the clipboard, focus and closing.

use super::*;

/// Hands the session what happened, lets go of it, and does what it asks.
pub(super) fn act(win: &Win, f: impl FnOnce(&mut Session) -> Vec<Effect>) {
    let effects = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        f(&mut state.session)
    };
    perform(win, effects);
}

/// The same, with the window brought up to date before it returns.
pub(super) fn now(win: &Win, f: impl FnOnce(&mut Session) -> Vec<Effect>) {
    let effects = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return refresh(win);
        };
        f(&mut state.session)
    };
    draw_now(win, effects);
}

fn draw_now(win: &Win, mut effects: Vec<Effect>) {
    let draw = effects.contains(&Effect::Refresh);
    effects.retain(|e| !matches!(e, Effect::Refresh | Effect::Progress));
    perform(win, effects);
    if draw {
        refresh(win);
    }
}

/// Does each effect. Nothing is borrowed while the window is called: a dialog, a focus change or
/// a shell call runs messages that come back in.
pub(super) fn perform(win: &Win, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::Refresh => post(win.window, APP_REFRESH, 0, 0),
            Effect::Progress => view::progress(win),
            Effect::Start(Timer::Save, ms) => start_timer(win, TIMER, ms),
            Effect::Stop(Timer::Save) => stop_timer(win),
            Effect::PickPath { folder, then } => {
                let path = commands::pick(win, folder);
                act(win, |session| session.picked(then, path));
            }
            Effect::PasteSvg => {
                let text = system::clipboard_text(&win.look, win.window);
                act(win, |session| session.pasted(text));
            }
            Effect::ListPrograms => {
                let programs = win.app.programs();
                act(win, |session| session.programs(programs));
            }
            Effect::RemoveIcon(name) => {
                let editing = win
                    .state
                    .try_borrow()
                    .ok()
                    .and_then(|state| state.session.editing());
                if let Some(editing) = editing {
                    // Recycling is a shell call, which runs messages.
                    let removed = win.app.remove_icon(&name, &editing);
                    act(win, |session| session.icon_removed(removed));
                }
            }
            Effect::Load => {
                load(win);
                post(win.window, APP_REFRESH, 0, 0);
            }
            Effect::PanelLeft(page) => {
                // The old controls are still there: they are made again at the refresh.
                if let Ok(mut state) = win.state.try_borrow_mut() {
                    let left = state.panel.scroll();
                    let to = state.session.panel_scrolled(page, left);
                    state.panel.set_scroll(to);
                }
            }
            Effect::FocusKeep => {
                refresh(win);
                let keep = win.state.try_borrow().ok().map(|state| state.top.keep);
                // SAFETY: our own window and control.
                unsafe {
                    if IsIconic(win.window).as_bool() {
                        let _ = ShowWindow(win.window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(win.window);
                    let _ = SetFocus(keep);
                }
            }
            Effect::FocusWheel => {
                let canvas = win.state.try_borrow().ok().map(|state| state.top.canvas);
                // SAFETY: our own control.
                let _ = unsafe { SetFocus(canvas) };
            }
            Effect::Kept => win.shared.kept.store(true, Ordering::SeqCst),
            // Posted: destroyed here, a button would go while its own click is being handled.
            Effect::Discard => post(win.window, APP_DISCARD, 0, 0),
            // Posted, not called: this may run with the key still in hand.
            Effect::CloseRequest => post(win.window, WM_CLOSE, 0, 0),
            // SAFETY: our own window.
            Effect::Close => {
                let _ = unsafe { DestroyWindow(win.window) };
            }
        }
    }
}

/// Reads the file and what else the window shows.
pub(super) fn load(win: &Win) {
    // A shell call, so made while nothing is borrowed.
    let downloads = win.app.downloads();
    act(win, |session| session.load(downloads));
}

/// Takes in what the threads sent.
pub(super) fn work(win: &Win) {
    let effects: Vec<Effect> = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return refresh(win);
        };
        let state = &mut *state;
        state
            .receive
            .try_iter()
            .flat_map(|done| state.session.work(done))
            .collect()
    };
    // Only the figures of a download moved, unless something asks for more.
    let whole = effects.contains(&Effect::Refresh);
    draw_now(win, effects);
    if !whole {
        view::progress(win);
    }
}

pub(super) fn stop_timer(win: &Win) {
    // SAFETY: fails when there is no timer, which is fine.
    let _ = unsafe { KillTimer(Some(win.window), TIMER) };
}

pub(super) fn start_timer(win: &Win, timer: usize, ms: u32) {
    // SAFETY: the timer belongs to our window.
    unsafe { SetTimer(Some(win.window), timer, ms, None) };
}

/// Asks the dialog on top to close.
pub(super) fn close_dialog(win: &Win) {
    // SAFETY: a plain query.
    let top = unsafe { GetLastActivePopup(win.window) };
    if top != win.window {
        post(top, WM_CLOSE, 0, 0);
    }
}

/// Saves and closes. With an edit that cannot be saved it asks first.
pub(super) fn close_window(win: &Win) {
    cancel_drag(win);
    // Not under a dialog of ours: the window and the button that opened it are still in use
    // until the dialog returns.
    if win.modal.get() {
        win.closing.set(true);
        close_dialog(win);
        // Again until it is gone: it may not be up yet, or have a second one over it.
        start_timer(win, DIALOG_TIMER, 100);
        return;
    }
    act(win, Session::close_request);
}
