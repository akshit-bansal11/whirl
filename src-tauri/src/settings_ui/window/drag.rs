//! What is dragged: from the wheel, from the row under it, and from other programs.

use std::io::Read;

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
fn press(win: &Win, what: Carried, from: POINT) {
    win.drag.set(Some(Drag {
        what,
        from,
        moving: false,
        over: None,
        ghost: HWND::default(),
    }));
    // SAFETY: our own window.
    unsafe { SetCapture(win.window) };
}

pub fn press_canvas(window: HWND, lparam: LPARAM) {
    let Some(win) = win(window) else {
        return;
    };
    let (target, from) = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        let Some(model) = &state.model else {
            return;
        };
        let at = point_of(lparam);
        let side = client(state.top.canvas).right;
        let from = mapped(Some(state.top.canvas), Some(win.window), at);
        (canvas::hit(model, at.x, at.y, side), from)
    };
    match target {
        Some(Target::Spot(spot)) => press(win, Carried::Item(spot), from),
        Some(Target::Hub) => edit_model(win, |m| {
            m.select(m.sel, false);
            m.hub = true;
        }),
        _ => {}
    }
}

/// What is under the pointer, `at` in the window.
fn under(win: &Win, state: &State, at: POINT) -> Option<Target> {
    // Nothing of the wheel is on screen elsewhere.
    let model = state.model.as_ref().filter(|m| m.page == Page::Wheels)?;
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
    canvas::hit(model, p.x, p.y, side)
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
    let slop = win.look.px(SLOP);
    let began = !drag.moving;
    if began && (at.x - drag.from.x).abs() < slop && (at.y - drag.from.y).abs() < slop {
        return;
    }
    let text = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        let text = match drag.what {
            Carried::New(tile) => Some(tile.name().to_owned()),
            Carried::Item(spot) => state
                .model
                .as_ref()
                .and_then(|m| m.face_at(spot))
                .map(|f| f.label.to_owned()),
        };
        let over = under(win, &state, at);
        let rest = over != drag.over || began;
        drag.over = over;
        // Resting on a submenu opens it.
        if rest {
            // SAFETY: our own timer.
            let _ = unsafe { KillTimer(Some(win.window), REST_TIMER) };
            if let (Some(Target::Spot(Spot::Slot(slot))), Some(model)) = (over, &state.model)
                && model.ring != Some(slot)
                && !matches!(drag.what, Carried::Item(Spot::Child(..)))
                && drag.what != Carried::Item(Spot::Slot(slot))
                && editor::ring(model.config(), &model.wheel, slot).is_some()
            {
                start_timer(win, REST_TIMER, REST_MS);
            }
        }
        text
    };
    // Nothing to carry: an empty place.
    let Some(text) = text else {
        return;
    };
    if began {
        drag.moving = true;
        drag.ghost = ghost(win, &text);
    }
    let mut pointer = POINT::default();
    // SAFETY: the out pointer is valid; the ghost is ours.
    unsafe {
        let _ = GetCursorPos(&mut pointer);
        let _ = SetWindowPos(
            drag.ghost,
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
    if let Some(Drag {
        over: Some(Target::Spot(Spot::Slot(slot))),
        moving: true,
        ..
    }) = win.drag.get()
        && let Ok(mut state) = win.state.try_borrow_mut()
        && let Some(model) = &mut state.model
    {
        model.ring = Some(slot);
    }
    post(win.window, APP_REFRESH, 0, 0);
}

/// Ends a drag without doing anything.
pub(super) fn cancel_drag(win: &Win) -> bool {
    let Some(drag) = win.drag.take() else {
        return false;
    };
    // SAFETY: our own timer, window and capture.
    unsafe {
        let _ = KillTimer(Some(win.window), REST_TIMER);
        if !drag.ghost.is_invalid() {
            let _ = DestroyWindow(drag.ghost);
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
        .and_then(|state| under(win, &state, at));
    cancel_drag(win);
    if !drag.moving {
        // A click.
        return match drag.what {
            Carried::Item(spot) => edit_model(win, |m| m.select(spot, true)),
            Carried::New(tile) => run(win, Cmd::Add(tile)),
        };
    }
    edit_model(win, |model| match (drag.what, target) {
        (Carried::New(tile), Some(Target::Spot(to))) => model.add(tile, to),
        (Carried::Item(from), Some(Target::Spot(to))) => model.move_item(from, to),
        (Carried::Item(from), Some(Target::Bin)) => model.delete(from),
        _ => {}
    });
}

/// Things from File Explorer or a browser, on a place of the wheel.
pub(super) fn dropped(win: &Win, dropped: &system::Dropped) {
    let target = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        under(win, &state, mapped(None, Some(win.window), dropped.at))
    };
    if let Some(Target::Spot(at)) = target {
        let items: Vec<_> = dropped
            .items
            .iter()
            .filter_map(|i| system::item_for(i))
            .collect();
        let mut at = at;
        let refused = items.len() < dropped.items.len();
        edit_model(win, |model| {
            for item in items {
                model.add_item(item, at);
                at = model.sel;
                // The next one goes after it.
                if let Spot::Slot(i) = at {
                    at = Spot::Slot((i + 1) % 8);
                }
            }
            if refused {
                model.message = Some(form::BAD_ADDRESS.to_owned());
            }
        });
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
    if on_icon && let Some(path) = dropped.items.first() {
        import_file(win, path);
    }
}

/// Makes an own icon of a file and gives it to the selected item.
pub(super) fn import_file(win: &Win, path: &str) {
    let svg = path.to_lowercase().ends_with(".svg");
    let path = path.to_owned();
    import_from(win, move || read_icon(&path), svg);
}

/// The most of a file that is taken for an icon.
const ICON_BYTES: u64 = 8 * 1024 * 1024;

fn read_icon(path: &str) -> std::result::Result<Vec<u8>, String> {
    let unread = |_| "The file could not be read.".to_owned();
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unread)?
        .take(ICON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    if bytes.len() as u64 > ICON_BYTES {
        return Err("The file is over 8 MB.".to_owned());
    }
    Ok(bytes)
}

/// Makes an own icon, off this thread, for the item selected now.
pub(super) fn import(win: &Win, bytes: Vec<u8>, svg: bool) {
    import_from(win, move || Ok(bytes), svg);
}

fn import_from(
    win: &Win,
    source: impl FnOnce() -> std::result::Result<Vec<u8>, String> + Send + 'static,
    svg: bool,
) {
    let Ok(state) = win.state.try_borrow() else {
        return;
    };
    let Some(key) = state.model.as_ref().and_then(Model::key) else {
        return;
    };
    let send = state.send.clone();
    drop(state);
    let window = win.window.0 as isize;
    let app = win.app.clone();
    std::thread::spawn(move || {
        let done = move |answer| {
            if send.send(Work::Imported(key, answer)).is_ok() {
                post(HWND(window as *mut c_void), APP_WORK, 0, 0);
            }
        };
        match source() {
            Ok(bytes) => app.import_icon(bytes, svg, Box::new(done)),
            Err(e) => done(Err(e)),
        }
    });
}

/// Removes the own icon at `index` of the grid, unless an item has it or Undo could bring one back.
pub(super) fn forget(win: &Win, list: HWND, index: usize) {
    let Some(name) = grid::icon_at(list, index) else {
        return;
    };
    if !name.starts_with("own:") {
        return;
    }
    let asked = win.state.try_borrow().ok().and_then(|state| {
        let model = state.model.as_ref()?;
        let used = model.editor.any(|c| crate::own_icons::used(c, &name));
        Some((used, model.config().clone()))
    });
    let Some((used, editing)) = asked else {
        return;
    };
    // Recycling is a shell call, which runs messages: nothing is borrowed during it.
    let said = if used {
        "An item uses this icon, or Undo can bring one back.".to_owned()
    } else {
        match win.app.remove_icon(&name, &editing) {
            Ok(()) => "The icon is removed.".to_owned(),
            Err(e) => e,
        }
    };
    edit_model(win, |model| {
        model.message = Some(said);
        model.own = win.app.own_icons();
    });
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
        press(win, Carried::New(tile), from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_limit_is_not_taken_for_an_icon() {
        let path = std::env::temp_dir().join(format!("whirl-big-icon-{}", std::process::id()));
        let file = std::fs::File::create(&path).expect("file");
        file.set_len(ICON_BYTES).expect("size");
        let path = path.to_string_lossy().into_owned();
        assert!(read_icon(&path).is_ok());
        file.set_len(ICON_BYTES + 1).expect("size");
        assert_eq!(read_icon(&path), Err("The file is over 8 MB.".to_owned()));
    }
}
