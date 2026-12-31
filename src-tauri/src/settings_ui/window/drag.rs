//! What is dragged: from the wheel, from the row under it, and from other programs.

use super::*;

pub(super) fn point_of(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from((lparam.0 & 0xffff) as u16 as i16),
        y: i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16),
    }
}

fn mapped(from: Option<HWND>, to: Option<HWND>, point: POINT) -> POINT {
    let mut points = [point];
    // SAFETY: the slice is ours.
    unsafe { MapWindowPoints(from, to, &mut points) };
    points[0]
}

/// The button went down on something that may be dragged. The window takes the mouse.
fn press(win: &Win, drag: Drag) {
    win.drag.set(Some(drag));
    // SAFETY: our own window.
    unsafe { SetCapture(win.window) };
}

pub fn press_canvas(window: HWND, lparam: LPARAM) {
    let Some(win) = win(window) else {
        return;
    };
    let (drag, effects) = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        let Some(model) = state.session.model() else {
            return;
        };
        let at = point_of(lparam);
        let side = client(state.top.canvas).right;
        let from = mapped(Some(state.top.canvas), Some(win.window), at);
        let target = wheel::hit(model, at.x, at.y, side);
        state.session.press_wheel(target, (from.x, from.y))
    };
    if let Some(drag) = drag {
        press(win, drag);
    }
    perform(win, effects);
}

/// What is under the pointer, `at` in the window.
fn under(win: &Win, state: &State, at: POINT, carried: Option<Carried>) -> Option<Target> {
    // Nothing of the wheel is on screen elsewhere.
    let model = state.session.model().filter(|m| m.page == Page::Wheels)?;
    let bin = state
        .tray
        .items
        .iter()
        .zip(&state.tray.controls)
        .find(|(item, _)| matches!(item, Item::Button { cmd: Cmd::Bin, .. }))
        .map(|(_, control)| control.window);
    if let Some(bin) = bin {
        let p = mapped(Some(win.window), Some(bin), at);
        let area = client(bin);
        if p.x >= 0 && p.y >= 0 && p.x < area.right && p.y < area.bottom {
            return Some(Target::Bin);
        }
    }
    let p = mapped(Some(win.window), Some(state.top.canvas), at);
    let side = client(state.top.canvas).right;
    if p.x < 0 || p.y < 0 || p.x >= side || p.y >= side {
        return None;
    }
    let carried = match carried {
        Some(Carried::Item(spot)) => Some(spot),
        _ => None,
    };
    wheel::aim(model, p.x, p.y, side, carried)
}

/// The label that follows the pointer.
fn ghost(win: &Win, text: &str) -> HWND {
    const TOOL_TOPMOST_CLICK_THROUGH: u32 = 0x80 | 0x8 | 0x20 | 0x0800_0000;
    let (w, _) = measure(win.window, win.look.fonts().body, text, 0);
    // SAFETY: a popup of a system class, owned by our window.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(TOOL_TOPMOST_CLICK_THROUGH),
            w!("STATIC"),
            &HSTRING::from(text),
            WINDOW_STYLE(POPUP | BORDER | SS_CENTER),
            0,
            0,
            w + win.look.px(24),
            win.look.px(28),
            Some(win.window),
            None,
            None,
            None,
        )
    };
    let window = window.unwrap_or_default();
    send(window, WM_SETFONT, win.look.fonts().body.0 as usize, 1);
    window
}

pub(super) fn drag_move(win: &Win, at: POINT) {
    let Some(mut drag) = win.drag.get() else {
        return;
    };
    let began = !drag.moving;
    let moved = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        let Some(model) = state.session.model() else {
            return;
        };
        let over = under(win, &state, at, Some(drag.what));
        drag.moved((at.x, at.y), over, win.look.px(SLOP), model)
    };
    let Some(moved) = moved else {
        return;
    };
    if moved.rest != Rest::Keep {
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(win.window), REST_TIMER) };
    }
    if let Rest::Start(ms) = moved.rest {
        start_timer(win, REST_TIMER, ms);
    }
    if began {
        win.ghost.set(ghost(win, &moved.ghost));
    }
    let mut pointer = POINT::default();
    // SAFETY: the out pointer is valid; the ghost is ours.
    unsafe {
        let _ = GetCursorPos(&mut pointer);
        let _ = SetWindowPos(
            win.ghost.get(),
            Some(HWND_TOPMOST),
            pointer.x + win.look.px(12),
            pointer.y + win.look.px(12),
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    win.drag.set(Some(drag));
    post(win.window, APP_REFRESH, 0, 0);
}

/// The drag rested on a submenu.
pub(super) fn rest(win: &Win) {
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(win.window), REST_TIMER) };
    if let Some(drag) = win.drag.get() {
        act(win, |session| session.rest(&drag));
    }
}

/// Ends a drag without doing anything.
pub(super) fn cancel_drag(win: &Win) -> bool {
    if win.drag.take().is_none() {
        return false;
    }
    let ghost = win.ghost.take();
    // SAFETY: our own timer, window and capture.
    unsafe {
        let _ = KillTimer(Some(win.window), REST_TIMER);
        if !ghost.is_invalid() {
            let _ = DestroyWindow(ghost);
        }
        if GetCapture() == win.window {
            let _ = ReleaseCapture();
        }
    }
    post(win.window, APP_REFRESH, 0, 0);
    true
}

pub(super) fn release(win: &Win, at: POINT) {
    let Some(drag) = win.drag.get() else {
        return;
    };
    let target = win
        .state
        .try_borrow()
        .ok()
        .and_then(|state| under(win, &state, at, Some(drag.what)));
    cancel_drag(win);
    act(win, |session| session.released(drag, target));
}

/// Things from File Explorer or a browser, on a place of the wheel.
pub(super) fn dropped(win: &Win, dropped: &system::Dropped) {
    let target = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        under(
            win,
            &state,
            mapped(None, Some(win.window), dropped.at),
            None,
        )
    };
    let to = match target {
        Some(Target::Spot(spot)) => Some(Dest::Into(spot)),
        Some(Target::Gap(spot)) => Some(Dest::Before(spot)),
        _ => None,
    };
    if let Some(to) = to {
        act(win, |session| session.drop_items(&dropped.items, to));
        return;
    }
    // On the icon button, a picture or SVG file becomes the item's icon.
    let on_icon = win.state.try_borrow().is_ok_and(|state| {
        state
            .panel
            .items
            .iter()
            .zip(&state.panel.controls)
            .any(|(item, control)| {
                let p = mapped(None, Some(control.window), dropped.at);
                let area = client(control.window);
                matches!(
                    item,
                    Item::Button {
                        cmd: Cmd::Icons,
                        ..
                    }
                ) && p.x >= 0
                    && p.y >= 0
                    && p.x < area.right
                    && p.y < area.bottom
            })
    });
    if on_icon {
        act(win, |session| {
            session.drop_on_icon(&dropped.items);
            Vec::new()
        });
    }
}

/// Removes the own icon at `index` of the grid, unless an item has it or Undo could bring one back.
pub(super) fn forget(win: &Win, list: HWND, index: usize) {
    if let Some(name) = grid::icon_at(list, index) {
        act(win, |session| session.forget_icon(&name));
    }
}

pub fn press_tile(window: HWND, button: HWND, lparam: LPARAM) {
    let Some(win) = win(window) else {
        return;
    };
    let tile = win.state.try_borrow().ok().and_then(|state| {
        state
            .tray
            .items
            .iter()
            .zip(&state.tray.controls)
            .find(|(_, control)| control.window == button)
            .and_then(|(item, _)| match item {
                Item::Button {
                    cmd: Cmd::Add(tile),
                    ..
                } => Some(*tile),
                _ => None,
            })
    });
    if let Some(tile) = tile {
        let from = mapped(Some(button), Some(window), point_of(lparam));
        press(win, Drag::new(Carried::New(tile), (from.x, from.y)));
    }
}
