//! What the keys, the buttons and the fields do.

use super::super::form::{self, Recording};
use super::*;

fn held(key: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetKeyState(key) < 0 }
}

/// Ctrl, Alt, Shift, Windows.
fn modifiers() -> [bool; 4] {
    [held(0x11), held(0x12), held(0x10), held(0x5b) || held(0x5c)]
}

/// Whether it is an edit of several lines.
fn paragraph(window: HWND) -> bool {
    // ES_MULTILINE
    class_of(window) == "Edit" && style_of(window) & 0x4 != 0
}

/// The recorder field this control is, if it is one.
pub(super) fn recorder(state: &State, window: HWND) -> Option<Field> {
    state
        .panel
        .items
        .iter()
        .zip(&state.panel.controls)
        .filter(|(_, control)| control.window == window)
        .find_map(|(item, _)| match item {
            Item::Edit { field, .. } if field.is_recorder() => Some(*field),
            _ => None,
        })
}

/// The keys that are ours before the dialog keys: recording a shortcut, Undo and the wheel.
pub fn before_dialog(window: HWND, message: &MSG) -> bool {
    let Some(win) = win(window) else {
        return false;
    };
    if message.message == WM_MOUSEWHEEL {
        return wheel(win, message);
    }
    if !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    let key = message.wParam.0 as u32;
    // While something is carried, only Escape does anything.
    if win.drag.get().is_some() {
        if key == 0x1b {
            cancel_drag(win);
        }
        return true;
    }
    let [ctrl, alt, shift, windows] = modifiers();
    let recording = win
        .state
        .try_borrow()
        .ok()
        .and_then(|state| recorder(&state, message.hwnd));
    if let Some(field) = recording {
        match form::recording(key, alt) {
            Recording::Pass => return false,
            Recording::Next => {
                // SAFETY: moves on from our own control.
                unsafe {
                    if let Ok(next) = GetNextDlgTabItem(window, Some(message.hwnd), false) {
                        let _ = SetFocus(Some(next));
                    }
                }
                return true;
            }
            Recording::Take => {}
        }
        let scan = ((message.lParam.0 >> 16) & 0xff) as u8;
        let extended = message.lParam.0 & (1 << 24) != 0;
        if let Some(code) = editor::key_code(scan, extended) {
            chord(win, field, [ctrl, alt, shift, windows], &code);
        }
        return true;
    }
    // A held Enter, Escape or Delete presses nothing more. In a field of several lines Enter is
    // a new line, and in any field Delete goes on deleting.
    let repeated = message.lParam.0 & (1 << 30) != 0;
    if repeated
        && (key == 0x1b
            || (key == 0xd && !paragraph(message.hwnd))
            || (key == 0x2e && class_of(message.hwnd) != "Edit"))
    {
        return true;
    }
    // Enter and Escape belong to an open list. The dialog keys would take Enter from it.
    if (key == 0xd || key == 0x1b)
        && class_of(message.hwnd) == "ComboBox"
        && send(message.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0
    {
        send(message.hwnd, WM_KEYDOWN, key as usize, message.lParam.0);
        return true;
    }
    // A multi-line field keeps Tab and Escape to itself. They do here what they do elsewhere.
    if (key == 0x9 || key == 0x1b) && !ctrl && !alt && paragraph(message.hwnd) {
        if key == 0x1b {
            command(win, ID_ESCAPE, CLICKED, HWND::default());
            return true;
        }
        // SAFETY: moves on from our own control.
        unsafe {
            if let Ok(next) = GetNextDlgTabItem(window, Some(message.hwnd), shift) {
                let _ = SetFocus(Some(next));
            }
        }
        return true;
    }
    if key == u32::from(b'Z') && ctrl && !alt && !shift && !windows {
        undo(win);
        return true;
    }
    false
}

/// The mouse wheel scrolls the column under it, and never changes a closed combo box in passing.
fn wheel(win: &Win, message: &MSG) -> bool {
    let at = point_of(message.lParam);
    let class = class_of(message.hwnd);
    let dropped = class == "ComboBox" && send(message.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0;
    // An open list and a list of its own scroll themselves.
    if dropped || class == "ComboLBox" || class == "ListBox" {
        return false;
    }
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return false;
    };
    let state = &mut *state;
    for column in [&mut state.nav, &mut state.panel] {
        let mut frame = RECT::default();
        // SAFETY: the out pointer is valid.
        let _ = unsafe { GetWindowRect(column.panel, &mut frame) };
        if at.x >= frame.left && at.x < frame.right && at.y >= frame.top && at.y < frame.bottom {
            let turned = i32::from(((message.wParam.0 >> 16) & 0xffff) as u16 as i16);
            column.scroll_by(&win.look, -turned * win.look.px(60) / 120);
            return true;
        }
    }
    false
}

/// Scrolls so that the control that just got the keyboard can be seen.
pub fn follow_focus(window: HWND) {
    let Some(win) = win(window) else {
        return;
    };
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    // SAFETY: plain queries.
    let focus = unsafe { GetFocus() };
    if focus == state.focused {
        return;
    }
    state.focused = focus;
    state.nav.reveal(&win.look, focus);
    state.panel.reveal(&win.look, focus);
    // The frame of the field with the keyboard is lit.
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(win.panel), None, true) };
}

/// A shortcut pressed in a recorder field.
pub(super) fn chord(win: &Win, field: Field, mods: [bool; 4], code: &str) {
    act(win, |session| session.record(field, mods, code));
}

pub(super) fn undo(win: &Win) {
    act(win, Session::undo);
}

/// Whether this tells of a row that was chosen, not only passed over in an open list.
fn chosen(code: u32, control: HWND) -> bool {
    code == CBN_SELENDOK || (code == CBN_SELCHANGE && send(control, CB_GETDROPPEDSTATE, 0, 0) == 0)
}

pub(super) fn command(win: &Win, id: usize, code: u32, control: HWND) {
    // A list left without a choice goes back to the value it had.
    if code == CBN_SELENDCANCEL && class_of(control) == "ComboBox" {
        return post(win.window, APP_REFRESH, 0, 0);
    }
    // EN_KILLFOCUS. Posted: the field may be losing the keyboard because it is being made again.
    if code == 0x200 && class_of(control) == "Edit" {
        return post(win.window, APP_LEFT, 0, 0);
    }
    match (id, code) {
        (ID_ENTER, CLICKED) => return enter(win),
        (ID_KEEP, CLICKED) => return act(win, Session::keep_editing),
        // Posted: destroyed here, the button would go while its own click is being handled.
        (ID_DISCARD, CLICKED) => return post(win.window, APP_DISCARD, 0, 0),
        (ID_ESCAPE, CLICKED) => return escape(win),
        (ID_UNDO, CLICKED) => return undo(win),
        (ID_RELOAD, CLICKED) => {
            load(win);
            return post(win.window, APP_REFRESH, 0, 0);
        }
        (ID_CANVAS, _) => return,
        _ => {}
    }
    if id >= CHECK_TEXT {
        // A click on the text of a check box clicks the box.
        let target = win.state.try_borrow().ok().and_then(|state| {
            state
                .panel
                .control(id - CHECK_TEXT)
                .map(|(_, control)| control.window)
        });
        if let Some(target) = target {
            send(target, BM_CLICK, 0, 0);
        }
        return;
    }
    enum Told {
        Press(Cmd),
        Field(Field),
    }
    let told = win.state.try_borrow().ok().and_then(|state| {
        let (item, _) = [&state.nav, &state.tray, &state.panel]
            .into_iter()
            .find_map(|column| column.control(id))?;
        match item {
            Item::Button { cmd, .. } if code == CLICKED => Some(Told::Press(*cmd)),
            Item::Edit { field, .. } if code == EN_CHANGE && !field.is_recorder() => {
                Some(Told::Field(*field))
            }
            Item::Choice { field, .. } if chosen(code, control) => Some(Told::Field(*field)),
            Item::Check { field, .. } if code == CLICKED => Some(Told::Field(*field)),
            Item::Steps { .. } if code == LBN_SELCHANGE => Some(Told::Field(Field::Steps)),
            _ => None,
        }
    });
    let field = match told {
        Some(Told::Press(cmd)) => return run(win, cmd),
        Some(Told::Field(field)) => field,
        None => return,
    };
    let value = match class_of(control).as_str() {
        "Edit" => Value::Text(text_of(control).replace("\r\n", "\n")),
        "ComboBox" => match usize::try_from(send(control, CB_GETCURSEL, 0, 0)) {
            Ok(i) => Value::Index(i),
            Err(_) => return,
        },
        "ListBox" => match usize::try_from(send(control, LB_GETCURSEL, 0, 0)) {
            Ok(i) => Value::Index(i),
            Err(_) => return,
        },
        _ => Value::Index(usize::from(send(control, BM_GETCHECK, 0, 0) == 1)),
    };
    act(win, |session| session.change(field, value));
}

/// The file or folder dialog. None also when the window went away while it was open.
pub(super) fn pick(win: &Win, folder: bool) -> Option<String> {
    let window = win.window;
    win.modal.set(true);
    let picked = system::pick(window, folder);
    win.modal.set(false);
    // What was left out while the dialog was open.
    post(window, APP_REFRESH, 0, 0);
    // Posted: the click that opened the dialog is still being handled.
    let dpi = win.waiting_dpi.replace(0);
    if dpi != 0 {
        post(window, WM_DPICHANGED, dpi as usize, 0);
    }
    if win.closing.replace(false) {
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(window), DIALOG_TIMER) };
        post(window, WM_CLOSE, 0, 0);
    }
    // SAFETY: only asks whether the handle is still a window.
    picked.filter(|_| unsafe { IsWindow(Some(window)) }.as_bool())
}

/// Escape ends a drag first, then closes what is open, and the window when nothing is.
fn escape(win: &Win) {
    if cancel_drag(win) {
        return;
    }
    act(win, Session::escape);
}

/// What a button does.
pub(super) fn run(win: &Win, cmd: Cmd) {
    act(win, |session| session.press(cmd));
}

/// Enter on the wheel opens a submenu, on an icon picks it, on a button presses it.
fn enter(win: &Win) {
    // SAFETY: a plain query.
    let focus = unsafe { GetFocus() };
    let canvas = win
        .state
        .try_borrow()
        .is_ok_and(|state| state.top.canvas == focus);
    if canvas {
        return act(win, |session| session.key(wheel::keys::ENTER, false));
    }
    match class_of(focus).as_str() {
        "Button" => {
            send(focus, BM_CLICK, 0, 0);
        }
        "ListBox" => {
            send(focus, WM_KEYDOWN, 0xd, 0);
        }
        "Edit" => act(win, Session::enter_field),
        _ => {}
    }
}
