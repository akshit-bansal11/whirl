//! What the keys, the buttons and the fields do.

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
            Item::Edit {
                field: field @ (Field::Shortcut | Field::Keys | Field::StepKeys(_)),
                ..
            } => Some(*field),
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
        const TAB: u32 = 0x9;
        const ESCAPE: u32 = 0x1b;
        const F4: u32 = 0x73;
        if key == TAB || (key == F4 && alt) {
            return false;
        }
        if key == ESCAPE {
            // SAFETY: moves on from our own control.
            unsafe {
                if let Ok(next) = GetNextDlgTabItem(window, Some(message.hwnd), false) {
                    let _ = SetFocus(Some(next));
                }
            }
            return true;
        }
        let scan = ((message.lParam.0 >> 16) & 0xff) as u8;
        let extended = message.lParam.0 & (1 << 24) != 0;
        if let Some(code) = editor::key_code(scan, extended) {
            chord(win, field, [ctrl, alt, shift, windows], &code);
        }
        return true;
    }
    // A held Enter or Escape presses nothing more. In a field of several lines Enter is a new line.
    let repeated = message.lParam.0 & (1 << 30) != 0;
    if repeated && (key == 0x1b || (key == 0xd && !paragraph(message.hwnd))) {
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
    if mods == [true, false, false, false] && code == "KeyZ" {
        // Left to Undo, as everywhere.
        return undo(win);
    }
    edit_model(win, |model| form::record(model, field, mods, code));
}

pub(super) fn undo(win: &Win) {
    edit_model(win, Model::undo);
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
        (ID_KEEP, CLICKED) => return keep_editing(win),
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
            Item::Edit { field, .. }
                if code == EN_CHANGE
                    && !matches!(field, Field::Shortcut | Field::Keys | Field::StepKeys(_)) =>
            {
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
    match (field, value) {
        (Field::Autostart, Value::Index(on)) => {
            let result = win.app.set_autostart(on == 1);
            edit_model(win, |m| match result {
                Ok(()) => {
                    m.autostart = on == 1;
                    m.autostart_error = None;
                }
                Err(e) => m.autostart_error = Some(e),
            });
        }
        (Field::OutputFolder, Value::Index(2)) => {
            // Not borrowed: the dialog runs its own messages.
            match pick(win, true) {
                Some(folder) => edit_model(win, |m| pages::set_folder(m, folder)),
                None => post(win.window, APP_REFRESH, 0, 0),
            }
        }
        (field, value) => edit_model(win, |m| form::change(m, field, value)),
    }
}

/// The file or folder dialog. None also when the window went away while it was open.
fn pick(win: &Win, folder: bool) -> Option<String> {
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

/// Escape closes what is open, and the window when nothing is.
fn escape(win: &Win) {
    if cancel_drag(win) {
        return;
    }
    let (asking, open) = {
        let Ok(state) = win.state.try_borrow() else {
            return;
        };
        let open = state
            .model
            .as_ref()
            .is_some_and(|m| m.icons || m.new_wheel.is_some() || m.confirm_reset);
        (state.asking, open)
    };
    if asking {
        // The second Escape gives up what was only half typed.
        let typed = win
            .state
            .try_borrow()
            .is_ok_and(|s| !s.pending && s.model.as_ref().is_some_and(Model::has_typed));
        if typed {
            return post(win.window, APP_DISCARD, 0, 0);
        }
        return keep_editing(win);
    }
    if open {
        return edit_model(win, |m| {
            m.icons = false;
            m.new_wheel = None;
            m.confirm_reset = false;
        });
    }
    // Posted, not called: this may run with the key still in hand. Closing writes what waits to
    // be saved, and asks about what cannot be.
    post(win.window, WM_CLOSE, 0, 0);
}

/// What a button does.
pub(super) fn run(win: &Win, cmd: Cmd) {
    match cmd {
        Cmd::Retry => {
            load(win);
            post(win.window, APP_REFRESH, 0, 0);
        }
        Cmd::Wheel(i) => edit_model(win, |m| {
            if let Some(id) = m.wheel_ids().get(i) {
                m.new_wheel = None;
                m.show_wheel(id.clone());
            }
        }),
        Cmd::NewWheel => edit_model(win, |m| {
            m.page = Page::Wheels;
            m.icons = false;
            m.message = None;
            m.new_wheel = Some(Default::default());
        }),
        Cmd::General | Cmd::Converter | Cmd::Addons => {
            edit_model(win, |m| {
                m.page = match cmd {
                    Cmd::General => Page::General,
                    Cmd::Converter => Page::Converter,
                    _ => Page::Addons,
                };
                // Something may have changed in the folder since.
                m.addons.scan();
                m.confirm_reset = false;
                m.new_wheel = None;
            });
            if let Ok(mut state) = win.state.try_borrow_mut() {
                state.panel.top();
            }
        }
        Cmd::Add(tile) => edit_model(win, |m| {
            // A click puts it in the selected place, if that is free.
            if !m.hub && m.face().is_none() {
                m.add(tile, m.sel);
            } else {
                m.message =
                    Some("Drag it onto the wheel, or choose an empty slot first.".to_owned());
            }
        }),
        Cmd::Bin => edit_model(win, |m| {
            if m.face().is_some() {
                m.delete(m.sel);
            } else {
                m.message = Some("Drag something here to delete it.".to_owned());
            }
        }),
        Cmd::More => edit_model(win, |m| m.more = !m.more),
        Cmd::Duplicate => edit_model(win, Model::duplicate),
        Cmd::Delete => edit_model(win, |m| m.delete(m.sel)),
        Cmd::DeleteWheel => edit_model(win, |m| {
            let wheel = m.wheel.clone();
            m.editor.apply(None, |c| editor::remove_wheel(c, &wheel));
            m.hub = false;
        }),
        Cmd::Icons => edit_model(win, |m| {
            m.icons = !m.icons;
            m.search.clear();
        }),
        Cmd::Automatic => edit_model(win, Model::automatic),
        Cmd::ChooseIcon => {
            if let Some(path) = pick(win, false) {
                import_file(win, &path);
            }
        }
        Cmd::PasteSvg => {
            let text = system::clipboard_text(&win.look, win.window);
            if text.contains("<svg") {
                import(win, text.into_bytes(), true);
            } else {
                edit_model(win, |m| {
                    m.message = Some("The clipboard holds no SVG.".to_owned());
                });
            }
        }
        Cmd::BrowseFile(step) | Cmd::BrowseFolder(step) => {
            if let Some(path) = pick(win, matches!(cmd, Cmd::BrowseFolder(_))) {
                edit_model(win, |m| m.set_value(step, path, false));
            }
        }
        Cmd::AddStep => edit_model(win, Model::add_step),
        Cmd::RemoveStep => edit_model(win, Model::remove_step),
        Cmd::NewEveryday => edit_model(win, |m| {
            m.new_wheel = None;
            m.new_everyday_wheel();
        }),
        Cmd::NewForApp => {
            let programs = win.app.programs();
            edit_model(win, |m| {
                m.programs = programs;
                if let Some(new) = &mut m.new_wheel {
                    new.for_app = true;
                }
            });
        }
        Cmd::BrowseProgram => {
            let name = pick(win, false).and_then(|path| {
                std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_lowercase)
            });
            if let Some(name) = name {
                edit_model(win, |m| {
                    if !m.programs.contains(&name) {
                        m.programs.push(name.clone());
                    }
                    if let Some(new) = &mut m.new_wheel {
                        new.program = name;
                    }
                });
            }
        }
        Cmd::CreateForApp => edit_model(win, Model::new_app_wheel),
        Cmd::Cancel => edit_model(win, |m| m.new_wheel = None),
        Cmd::Reset => edit_model(win, |m| m.confirm_reset = true),
        Cmd::ResetNo => edit_model(win, |m| m.confirm_reset = false),
        Cmd::ResetYes => edit_model(win, |m| {
            m.confirm_reset = false;
            m.editor.apply(None, |c| {
                let first = whirl_core::defaults::defaults();
                c.sets = first.sets;
                c.text = first.text;
                c.apps = first.apps;
            });
        }),
        Cmd::AllOptions => edit_model(win, |m| m.all_options = !m.all_options),
        Cmd::Addon(i) => {
            edit_model(win, |m| m.addons.press(i));
            // What was removed is checked again if it comes back.
            crate::addons::forget();
            pump(win);
        }
        Cmd::AddonUpdate(i) => {
            edit_model(win, |m| m.addons.download(i));
            pump(win);
        }
    }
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
        return edit_model(win, |m| wheel::key(m, wheel::keys::ENTER, false));
    }
    match class_of(focus).as_str() {
        "Button" => {
            send(focus, BM_CLICK, 0, 0);
        }
        "ListBox" => {
            send(focus, WM_KEYDOWN, 0xd, 0);
        }
        "Edit" => edit_model(win, Model::field_left),
        _ => {}
    }
}
