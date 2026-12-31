//! Brings every control in line with the state, and places it.

use super::super::controls::Ruler;
use super::*;
use whirl_app::settings_ui::layout::{self, Rect};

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
    if let Some(model) = &mut state.model {
        model.settle();
    }
    sync_top(state);
    let look = &win.look;
    let wheels = state.model.as_ref().is_some_and(|m| m.page == Page::Wheels);
    let nav = state.model.as_ref().map(form::nav).unwrap_or_default();
    let tray = if wheels {
        form::tray(state.model.as_ref().is_some_and(|m| m.more))
    } else {
        Vec::new()
    };
    let panel = match &state.model {
        Some(model) => form::items(model),
        None => vec![
            Item::Error("Settings could not be loaded.".to_owned()),
            Item::Hint(state.load_error.clone()),
            form::button(Cmd::Retry, "Retry"),
        ],
    };
    let kept =
        state.nav.sync(look, nav) & state.tray.sync(look, tray) & state.panel.sync(look, panel);
    show(state.tray.panel, wheels);
    for control in [state.top.canvas, state.top.canvas_label, state.top.hint] {
        show(control, wheels);
    }
    say(win, state);
    layout(win, state);
    draw_wheel_again(win, state);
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

/// Tells a screen reader of "Saved", "Not saved", errors and what the last drag did, once each
/// time they change.
fn say(win: &Win, state: &mut State) {
    let mut lines = vec![text_of(state.top.status), text_of(state.top.banner)];
    lines.extend(state.panel.items.iter().filter_map(|item| match item {
        Item::Error(text) => Some(text.clone()),
        _ => None,
    }));
    if let Some(model) = &state.model {
        lines.extend(model.message.clone());
        if model.page == Page::Wheels {
            let (mut rows, selected) = model.rows();
            if selected < rows.len() {
                lines.push(rows.swap_remove(selected));
            }
        }
    }
    if let Some(model) = &state.model
        && model.page == Page::Addons
    {
        lines.push(model.addons.said.clone());
    }
    lines.retain(|line| !line.is_empty());
    let said = lines.join(". ");
    if said != state.said {
        if !said.is_empty() {
            crate::uia::announce(win.window.0 as isize, &said);
            #[cfg(test)]
            SAID.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(said.clone());
        }
        state.said = said;
    }
}

fn sync_top(state: &mut State) {
    let top = &state.top;
    let model = state.model.as_ref();
    set_text(top.title, &model.map_or_else(String::new, title));
    // There is nothing to undo on a page that changes no setting.
    show(top.undo, model.is_some_and(|m| m.page != Page::Addons));
    let errors = model.map_or(&[][..], |m| &m.errors);
    let typed = model.is_some_and(Model::has_typed);
    let status = if !errors.is_empty() || typed {
        "Not saved"
    } else if state.saved {
        "Saved"
    } else {
        ""
    };
    set_text(top.status, status);
    enable(top.undo, model.is_some_and(|m| m.editor.can_undo()));
    let question = state.asking.then_some("Close without saving?");
    let lines: Vec<&str> = question
        .into_iter()
        .chain((state.asking && typed).then_some(form::BAD_ADDRESS))
        .chain(state.problem.iter().chain(errors).map(String::as_str))
        .collect();
    set_text(top.banner, &lines.join("\r\n"));
    show(top.banner, !lines.is_empty());
    show(
        top.reload,
        !state.asking && errors.iter().any(|e| e == CHANGED),
    );
    show(top.keep, state.asking);
    show(top.discard, state.asking);
    let Some(model) = model else {
        set_rows(top.canvas, &[], true);
        return;
    };
    let (rows, selected) = model.rows();
    set_rows(top.canvas, &rows, true);
    set_selected(top.canvas, Some(selected), true);
    set_text(
        top.hint,
        model.message.as_deref().unwrap_or(form::HINT_LINE),
    );
}

/// What the row under the title bar names: the current wheel or page.
fn title(model: &Model) -> String {
    match model.page {
        Page::General => "General".to_owned(),
        Page::Converter => "Converter".to_owned(),
        Page::Addons => "Add-ons".to_owned(),
        Page::Wheels if model.new_wheel.is_some() => "New wheel".to_owned(),
        Page::Wheels => editor::wheel_display_name(model.config(), &model.wheel),
    }
}

fn layout(win: &Win, state: &mut State) {
    let look = &win.look;
    let area = client(win.window);
    let size = (area.right, area.bottom);
    let ruler = Ruler {
        look,
        window: win.window,
    };
    let wheels = state.model.as_ref().is_some_and(|m| m.page == Page::Wheels);
    let banner = text_of(state.top.banner);
    let asking = state.asking;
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
    if let Some(model) = &state.model
        && model.page == Page::Addons
    {
        let items = form::items(model);
        state.panel.sync(&win.look, items);
    }
}
