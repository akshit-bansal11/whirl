//! Brings every control in line with the state, and places it.

use super::super::controls::Ruler;
use super::*;
use whirl_app::settings_ui::layout::{self, Rect};
use whirl_app::settings_ui::session::View;

/// Brings every control in line with the state.
pub(super) fn refresh(win: &Win) {
    // A dialog is opened by a control's own notification, which is still being handled: no
    // control may be made again until it returns.
    if win.modal.get() {
        return;
    }
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    // SAFETY: a plain query.
    let had = unsafe { GetFocus() };
    let view = state.session.view();
    // A static takes CR LF.
    let banner = view.banner.replace('\n', "\r\n");
    sync_top(state, &view, &banner);
    let look = &win.look;
    let wheels = view.wheels;
    let kept = state.nav.sync(look, view.nav)
        & state.tray.sync(look, view.tray)
        & state.panel.sync(look, view.panel);
    show(state.tray.panel, wheels);
    for control in [state.top.canvas, state.top.canvas_label, state.top.hint] {
        show(control, wheels);
    }
    if let Some(said) = view.announce {
        say(win, &said.replace('\n', "\r\n"));
    }
    layout(win, state, wheels, view.asking);
    draw_wheel_again(win, state);
    draw_preview(win, state);
    // A control that went away or was switched off must not keep the keyboard.
    // SAFETY: plain queries and focus changes on our own windows.
    unsafe {
        let focus = GetFocus();
        if !kept || (!had.is_invalid() && (focus.is_invalid() || !IsWindowEnabled(focus).as_bool()))
        {
            let next = if wheels {
                state.top.canvas
            } else {
                GetNextDlgTabItem(win.window, None, false).unwrap_or(state.top.canvas)
            };
            let _ = SetFocus(Some(next));
        }
        let _ = InvalidateRect(Some(win.window), None, true);
        let _ = InvalidateRect(Some(state.top.canvas), None, false);
        let _ = InvalidateRect(Some(state.panel.panel), None, true);
        // The bin and the carried tile look different while something is dragged.
        for control in &state.tray.controls {
            let _ = InvalidateRect(Some(control.window), None, true);
        }
    }
}

/// Tells a screen reader.
fn say(win: &Win, said: &str) {
    crate::uia::announce(win.window.0 as isize, said);
    #[cfg(test)]
    SAID.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(said.to_owned());
}

fn sync_top(state: &State, view: &View, banner: &str) {
    let top = &state.top;
    set_text(top.title, &view.title);
    show(top.undo, view.undo.is_some());
    set_text(top.status, view.status);
    enable(top.undo, view.undo.unwrap_or(false));
    set_text(top.banner, banner);
    show(top.banner, !banner.is_empty());
    show(top.reload, view.reload);
    show(top.keep, view.asking);
    show(top.discard, view.asking);
    // Nothing is loaded.
    if view.rows.is_empty() {
        set_rows(top.canvas, &[], true);
        return;
    }
    set_rows(top.canvas, &view.rows, true);
    set_selected(top.canvas, Some(view.row), true);
    set_text(top.hint, &view.hint);
}

fn layout(win: &Win, state: &mut State, wheels: bool, asking: bool) {
    let look = &win.look;
    let area = client(win.window);
    let size = (area.right, area.bottom);
    let ruler = Ruler {
        look,
        window: win.window,
    };
    let banner = text_of(state.top.banner);
    let frame = |tray| layout::frame(size, wheels, &banner, asking, tray, &ruler);
    let put = |window, at: Rect| place(window, at.x, at.y, at.w, at.h);
    let at = frame(0);
    let top = &state.top;
    put(top.title, at.title);
    put(top.undo, at.undo);
    put(top.status, at.status);
    if !banner.is_empty() {
        put(top.banner, at.banner);
        put(top.reload, at.reload);
        put(top.keep, at.keep);
        put(top.discard, at.discard);
    }
    put(state.nav.panel, at.nav);
    state.nav.layout(look, at.nav.w, at.nav.h);
    put(state.panel.panel, at.panel);
    state.panel.layout(look, at.panel.w, at.panel.h);
    if !wheels {
        return;
    }
    // Lay the row out first: the wheel takes what it leaves.
    state.tray.layout(look, at.tray.w, look.px(400));
    let at = frame(state.tray.height());
    let top = &state.top;
    place(top.canvas_label, at.canvas.x, at.canvas.y, 0, 0);
    put(top.canvas, at.canvas);
    put(top.hint, at.hint);
    put(state.tray.panel, at.tray);
    state.tray.layout(look, at.tray.w, at.tray.h);
}

/// Only the figures of a download changed: the rest of the window is not painted again.
pub(super) fn progress(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    if let Some(items) = state.session.progress_items() {
        state.panel.sync(&win.look, items);
    }
}
