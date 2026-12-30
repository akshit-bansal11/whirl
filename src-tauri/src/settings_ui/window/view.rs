//! Brings every control in line with the state, and places it.

use super::*;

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
    let px = |v| look.px(v);
    let area = client(win.window);
    let (width, height) = (area.right, area.bottom);
    let top = &state.top;
    let margin = px(12);
    place(top.title, px(20), px(12), px(420), px(26));
    place(top.undo, width - margin - px(72), px(8), px(72), px(30));
    place(
        top.status,
        width - margin - px(72 + 12 + 160),
        px(14),
        px(160),
        px(22),
    );

    let mut y = px(46);
    let banner = text_of(top.banner);
    if !banner.is_empty() {
        let room = width - 2 * margin - px(if state.asking { 300 } else { 100 });
        let (_, h) = measure(win.window, look.fonts().body, &banner, room);
        let h = h.min(px(64));
        place(top.banner, margin, y + px(4), room, h);
        place(top.reload, width - margin - px(88), y, px(88), px(28));
        place(top.keep, width - margin - px(288), y, px(108), px(28));
        place(top.discard, width - margin - px(172), y, px(172), px(28));
        y += h.max(px(28)) + px(8);
    }

    let body = height - y;
    let nav = px(if width >= px(960) { 190 } else { 170 });
    place(state.nav.panel, 0, y, nav, body);
    state.nav.layout(look, nav, body);

    let wheels = state.model.as_ref().is_some_and(|m| m.page == Page::Wheels);
    if !wheels {
        let w = (width - nav - margin).min(px(560));
        place(state.panel.panel, nav + margin / 2, y, w, body);
        state.panel.layout(look, w, body);
        return;
    }
    let side = (px(260) + (width - px(960)) / 6).clamp(px(240), px(320));
    place(state.panel.panel, width - side, y, side, body);
    state.panel.layout(look, side, body);

    let middle = width - nav - side;
    // Lay the row out first: the wheel takes what it leaves.
    state.tray.layout(look, middle, px(400));
    let tray = state.tray.height().min(body / 2);
    let hint = px(22);
    let wheel = middle.min(body - tray - hint - px(6)).max(px(200));
    let left = nav + (middle - wheel) / 2;
    place(top.canvas_label, left, y, 0, 0);
    place(top.canvas, left, y, wheel, wheel);
    place(top.hint, nav, y + wheel + px(2), middle, hint);
    place(
        state.tray.panel,
        nav,
        y + wheel + hint + px(4),
        middle,
        tray,
    );
    state.tray.layout(look, middle, tray);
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
