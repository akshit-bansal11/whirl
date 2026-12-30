//! Plain Win32 controls, and the columns of them that the window is made of.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, HFONT, InvalidateRect, MapWindowPoints,
    PAINTSTRUCT, ReleaseDC, SelectObject,
};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DestroyWindow, GWL_EXSTYLE, GWLP_USERDATA, GWLP_WNDPROC,
    GetClassNameW, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HMENU, IsChild, MoveWindow, PostMessageW, SB_VERT, SCROLLINFO, SIF_PAGE,
    SIF_POS, SIF_RANGE, SW_HIDE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SendMessageW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WINDOW_EX_STYLE,
    WINDOW_STYLE, WNDPROC,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::form::{Cmd, Field, Item, Style};
use super::look::{Look, colour};
use super::window::faces;

// Window and control styles.
const CHILD: u32 = 0x4000_0000;
const VISIBLE: u32 = 0x1000_0000;
const CLIPSIBLINGS: u32 = 0x0400_0000;
pub const CLIPCHILDREN: u32 = 0x0200_0000;
pub const VSCROLL: u32 = 0x0020_0000;
const BORDER: u32 = 0x0080_0000;
pub const TABSTOP: u32 = 0x0001_0000;
pub const CONTROLPARENT: u32 = 0x0001_0000;
const ES_ONE_LINE: u32 = 0x80;
const ES_PARAGRAPH: u32 = 0x4 | 0x40 | 0x1000;
const ES_READONLY: u32 = 0x800;
pub const BS_CHECK: u32 = 0x3;
/// A button that stays down while it is current: a check box that looks like a button.
const BS_PUSHLIKE: u32 = 0x2 | 0x1000;
const BS_LEFT: u32 = 0x100;
const BS_MULTILINE: u32 = 0x2000;
const CBS_LIST: u32 = 0x3 | 0x200;
/// A list whose rows we draw: fixed height, with strings, telling its parent.
const LBS_DRAWN: u32 = 0x1 | 0x10 | 0x40 | 0x100;
const SS_PLAIN: u32 = 0x80;
const SS_NOTIFY: u32 = 0x100;

// Control messages.
pub const WM_SETFONT: u32 = 0x30;
pub const EM_GETSEL: u32 = 0xb0;
pub const EM_SETSEL: u32 = 0xb1;
const EM_SETLIMITTEXT: u32 = 0xc5;
pub const BM_GETCHECK: u32 = 0xf0;
pub const BM_SETCHECK: u32 = 0xf1;
pub const BM_CLICK: u32 = 0xf5;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCOUNT: u32 = 0x146;
pub const CB_GETCURSEL: u32 = 0x147;
const CB_GETLBTEXT: u32 = 0x148;
const CB_GETLBTEXTLEN: u32 = 0x149;
const CB_RESETCONTENT: u32 = 0x14b;
const CB_SETCURSEL: u32 = 0x14e;
pub const CB_GETDROPPEDSTATE: u32 = 0x157;
const LB_ADDSTRING: u32 = 0x180;
const LB_RESETCONTENT: u32 = 0x184;
const LB_SETCURSEL: u32 = 0x186;
pub const LB_GETCURSEL: u32 = 0x188;
pub const LB_GETTEXT: u32 = 0x189;
pub const LB_GETTEXTLEN: u32 = 0x18a;
const LB_GETCOUNT: u32 = 0x18b;
pub const LB_SETITEMHEIGHT: u32 = 0x1a0;

const PBM_SETPOS: u32 = 0x402;
const PBM_SETRANGE32: u32 = 0x406;
const PBM_GETPOS: u32 = 0x408;

// Kinds of static text, kept in the control.
pub const PLAIN: isize = 0;
pub const HINT: isize = 1;
pub const ERROR: isize = 2;

/// Each column numbers its controls from a thousand of its own.
pub const COLUMN_IDS: usize = 1000;
/// The text beside a check box is the box's id plus this.
pub const CHECK_TEXT: usize = 5000;

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the messages sent here carry numbers, or pointers that live through the call.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

pub fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: only numbers are posted.
    let _ = unsafe { PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) };
}

pub fn text_of(window: HWND) -> String {
    // SAFETY: the buffer has room for the text and its NUL.
    unsafe {
        let length = usize::try_from(GetWindowTextLengthW(window)).unwrap_or(0);
        let mut buffer = vec![0u16; length + 1];
        let read = usize::try_from(GetWindowTextW(window, &mut buffer)).unwrap_or(0);
        String::from_utf16_lossy(&buffer[..read])
    }
}

pub fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        // SAFETY: the text is copied by the control.
        let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
    }
}

pub fn item_text(window: HWND, index: usize, length: u32, read: u32) -> String {
    let length = usize::try_from(send(window, length, index, 0)).unwrap_or(0);
    let mut buffer = vec![0u16; length + 1];
    let copied = send(window, read, index, buffer.as_mut_ptr() as isize);
    let copied = usize::try_from(copied).unwrap_or(0).min(length);
    String::from_utf16_lossy(&buffer[..copied])
}

/// Fills a combo box or list only when its rows differ, so that nothing flickers.
pub fn set_rows(window: HWND, rows: &[String], list: bool) {
    let (count, length, read, reset, add) = if list {
        (
            LB_GETCOUNT,
            LB_GETTEXTLEN,
            LB_GETTEXT,
            LB_RESETCONTENT,
            LB_ADDSTRING,
        )
    } else {
        (
            CB_GETCOUNT,
            CB_GETLBTEXTLEN,
            CB_GETLBTEXT,
            CB_RESETCONTENT,
            CB_ADDSTRING,
        )
    };
    let same = usize::try_from(send(window, count, 0, 0)) == Ok(rows.len())
        && rows
            .iter()
            .enumerate()
            .all(|(i, row)| item_text(window, i, length, read) == *row);
    if same {
        return;
    }
    send(window, reset, 0, 0);
    for row in rows {
        let row = HSTRING::from(row.as_str());
        send(window, add, 0, row.as_ptr() as isize);
    }
}

pub fn set_selected(window: HWND, selected: Option<usize>, list: bool) {
    let (get, set) = if list {
        (LB_GETCURSEL, LB_SETCURSEL)
    } else {
        (CB_GETCURSEL, CB_SETCURSEL)
    };
    // The row the person is on in an open list is left alone.
    if !list && send(window, CB_GETDROPPEDSTATE, 0, 0) != 0 {
        return;
    }
    let wanted = selected.map_or(-1, |i| i as isize);
    if send(window, get, 0, 0) != wanted {
        send(window, set, wanted as usize, 0);
    }
}

pub fn enable(window: HWND, on: bool) {
    // SAFETY: a plain call on our own control.
    unsafe {
        if IsWindowEnabled(window).as_bool() != on {
            let _ = EnableWindow(window, on);
        }
    }
}

pub fn show(window: HWND, on: bool) {
    // SAFETY: a plain call on our own control.
    unsafe {
        let _ = ShowWindow(window, if on { SW_SHOW } else { SW_HIDE });
    }
}

pub fn place(window: HWND, x: i32, y: i32, width: i32, height: i32) {
    // SAFETY: a plain call on our own control.
    let _ = unsafe { MoveWindow(window, x, y, width, height, true) };
}

pub fn client(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    let _ = unsafe { GetClientRect(window, &mut rect) };
    rect
}

pub fn class_of(window: HWND) -> String {
    let mut class = [0u16; 16];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)])
}

pub fn style_of(window: HWND) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
    // SAFETY: a plain query.
    unsafe { GetWindowLongPtrW(window, GWL_STYLE) }
}

/// The height of `text` wrapped to `width`, or its width on one line.
pub fn measure(window: HWND, font: HFONT, text: &str, width: i32) -> (i32, i32) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    // An empty slice has no pointer that can be read, and `DrawTextW` reads it.
    if wide.is_empty() {
        return (0, 0);
    }
    let mut rect = RECT {
        right: width,
        ..Default::default()
    };
    let flags = if width == 0 {
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX
    } else {
        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX
    };
    // SAFETY: the DC is released after use and the font is selected out again.
    unsafe {
        let dc = GetDC(Some(window));
        let old = SelectObject(dc, font.into());
        DrawTextW(dc, &mut wide, &mut rect, flags);
        SelectObject(dc, old);
        ReleaseDC(Some(window), dc);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// A child window. It takes the body font.
pub fn child(
    look: &Look,
    parent: HWND,
    class: PCWSTR,
    text: &str,
    style: u32,
    id: usize,
    extended: u32,
) -> Result<HWND> {
    // SAFETY: a system class or our own, with the id in place of a menu as child windows do.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(extended),
            class,
            &HSTRING::from(text),
            WINDOW_STYLE(CHILD | VISIBLE | CLIPSIBLINGS | style),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as *mut c_void)),
            None,
            None,
        )?
    };
    send(window, WM_SETFONT, look.fonts().body.0 as usize, 1);
    Ok(window)
}

pub fn label(look: &Look, parent: HWND, text: &str, kind: isize, id: usize) -> Result<HWND> {
    let window = child(look, parent, w!("STATIC"), text, SS_PLAIN, id, 0)?;
    // SAFETY: a static control keeps nothing of its own there.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, kind) };
    Ok(window)
}

pub fn button(look: &Look, parent: HWND, text: &str, style: u32, id: usize) -> Result<HWND> {
    let window = child(look, parent, w!("BUTTON"), text, TABSTOP | style, id, 0)?;
    look.dark(window, w!("DarkMode_Explorer"));
    Ok(window)
}

/// A list box whose rows are drawn by its owner.
pub fn drawn_list(look: &Look, parent: HWND, name_id: usize, style: u32) -> Result<HWND> {
    let window = child(
        look,
        parent,
        w!("LISTBOX"),
        "",
        TABSTOP | LBS_DRAWN | style,
        name_id,
        0,
    )?;
    look.dark(window, w!("DarkMode_Explorer"));
    Ok(window)
}

pub type Procedure =
    unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> windows::Win32::Foundation::LRESULT;

/// Puts `procedure` in front of a control's own, which it keeps in the control's user data.
pub fn subclass(control: HWND, procedure: Procedure) {
    // SAFETY: the control is ours and its own procedure is kept to be called.
    unsafe {
        let own = GetWindowLongPtrW(control, GWLP_WNDPROC);
        SetWindowLongPtrW(control, GWLP_USERDATA, own);
        SetWindowLongPtrW(control, GWLP_WNDPROC, procedure as usize as isize);
    }
}

pub fn own_procedure(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: the value is the procedure `subclass` replaced.
    unsafe {
        let own = GetWindowLongPtrW(control, GWLP_USERDATA);
        let own: WNDPROC = std::mem::transmute::<isize, WNDPROC>(own);
        CallWindowProcW(own, control, message, wparam, lparam)
    }
}

type Key = (u8, Option<Field>, Option<Cmd>);

pub struct Control {
    pub key: Key,
    pub window: HWND,
    /// The text beside a check box.
    pub text: Option<HWND>,
}

/// A control and where it goes: x, y, width, height.
type Place = (HWND, i32, i32, i32, i32);

/// One scrolling column of controls.
pub struct Column {
    pub panel: HWND,
    /// Its place among the columns, which numbers its controls.
    index: usize,
    pub items: Vec<Item>,
    pub controls: Vec<Control>,
    scroll: i32,
    /// The height of everything in it, to scroll it.
    height: i32,
}

impl Column {
    pub fn new(panel: HWND, index: usize) -> Self {
        Self {
            panel,
            index,
            items: Vec::new(),
            controls: Vec::new(),
            scroll: 0,
            height: 0,
        }
    }

    pub fn control(&self, id: usize) -> Option<(&Item, &Control)> {
        let at = id.checked_sub(COLUMN_IDS * (self.index + 1))?;
        Some((self.items.get(at)?, self.controls.get(at)?))
    }

    fn destroy(&mut self) {
        self.height = 0;
        for control in self.controls.drain(..) {
            faces::forget(control.window);
            // SAFETY: our own controls.
            unsafe {
                let _ = DestroyWindow(control.window);
                if let Some(text) = control.text {
                    let _ = DestroyWindow(text);
                }
            }
        }
    }

    /// Makes the controls be `items`. They are kept when only values differ. Returns false when
    /// the one that had the keyboard is gone.
    pub fn sync(&mut self, look: &Look, items: Vec<Item>) -> bool {
        let same = items.len() == self.controls.len()
            && items
                .iter()
                .zip(&self.controls)
                .all(|(item, control)| item.key() == control.key);
        if same {
            for (item, control) in items.iter().zip(&self.controls) {
                update(item, control);
            }
            self.items = items;
            return true;
        }
        // SAFETY: a plain query.
        let focus = unsafe { GetFocus() };
        let had = self
            .controls
            .iter()
            .find(|c| c.window == focus)
            .map(|c| c.key);
        let selection = had.map(|_| send(focus, EM_GETSEL, 0, 0));
        self.destroy();
        for (i, item) in items.iter().enumerate() {
            let id = COLUMN_IDS * (self.index + 1) + i;
            match create(look, self.panel, item, id) {
                Ok(control) => {
                    // The group names of the left list are small.
                    if self.index == 0 && matches!(item, Item::Label(_)) {
                        send(control.window, WM_SETFONT, look.fonts().small.0 as usize, 1);
                    }
                    update(item, &control);
                    self.controls.push(control);
                }
                Err(e) => tracing::warn!("settings control failed: {e}"),
            }
        }
        self.items = items;
        let Some(had) = had else {
            return true;
        };
        let Some(control) = self.controls.iter().find(|c| c.key == had) else {
            return false;
        };
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(control.window)) };
        if let (Some(selection), 2) = (selection, control.key.0) {
            let (from, to) = (selection & 0xffff, (selection >> 16) & 0xffff);
            send(control.window, EM_SETSEL, from as usize, to);
        }
        true
    }

    /// Makes the controls again, with new fonts.
    pub fn clear(&mut self) {
        self.destroy();
        self.items.clear();
        self.scroll = 0;
    }

    pub fn top(&mut self) {
        self.scroll = 0;
    }

    /// Places the controls, `width` wide with `visible` of them showing.
    pub fn layout(&mut self, look: &Look, width: i32, visible: i32) {
        let px = |v| look.px(v);
        let (nav, tray) = (self.index == 0, self.index == 1);
        let pad = px(if nav { 8 } else { 10 });
        // The scroll bar's room is kept in the panel, so that nothing jumps when it appears.
        let inner = width - 2 * pad - if nav { 0 } else { px(14) };
        let fonts = look.fonts();
        let mut places: Vec<Place> = Vec::new();
        // Where the status line of the current row is, and the width of its buttons.
        let (mut line, row_button) = (0, px(86));
        let (mut x, mut y, mut row) = (pad, pad, 0);
        if tray {
            (places, y) = self.tray_places(look, width);
        }
        let items = if tray { &[][..] } else { &self.items[..] };
        for (at, (item, control)) in items.iter().zip(&self.controls).enumerate() {
            let hint_next = matches!(items.get(at + 1), Some(Item::Hint(_)));
            let window = control.window;
            if let Item::Button {
                style: Style::Row(shown),
                cmd,
                ..
            } = item
            {
                // Update is left of Download, Cancel and Remove, which keep their place.
                let slot = if matches!(cmd, Cmd::AddonUpdate(_)) {
                    2
                } else {
                    1
                };
                let left = pad + inner - slot * row_button - (slot - 1) * px(6);
                places.push((window, left, line, row_button, px(30)));
                // One that goes away does not keep the keyboard: the next one is its row's.
                // SAFETY: plain queries and a focus change on our own controls.
                unsafe {
                    if !shown
                        && GetFocus() == window
                        && let Some(next) = self.controls.get(at + 1)
                    {
                        let _ = SetFocus(Some(next.window));
                    }
                }
                show(window, *shown);
                continue;
            }
            if let Item::Button { text, style, .. } = item {
                let (w, h) = match style {
                    Style::Push => (
                        (measure(self.panel, fonts.body, text, 0).0 + px(24))
                            .max(px(64))
                            .min(inner),
                        px(30),
                    ),
                    Style::Nav(_) => (inner, px(32)),
                    Style::Tile(_) => (px(70), px(52)),
                    Style::Icon => (px(48), px(48)),
                    // Placed above.
                    Style::Row(_) => continue,
                };
                if x > pad && x + w > pad + inner {
                    x = pad;
                    y += std::mem::take(&mut row);
                }
                places.push((window, x, y, w, h));
                if matches!(style, Style::Nav(_)) {
                    y += h + px(2);
                    row = 0;
                } else {
                    x += w + px(6);
                    // A row is as high as its highest button.
                    row = row.max(h + px(6));
                }
                continue;
            }
            x = pad;
            y += std::mem::take(&mut row);
            match item {
                Item::Heading(value) => {
                    let h = measure(self.panel, fonts.heading, value, inner).1;
                    y += if y > pad { px(8) } else { 0 };
                    places.push((window, pad, y, inner, h));
                    y += h + px(6);
                }
                // It only names the bar after it.
                Item::Label(_) if matches!(items.get(at + 1), Some(Item::Progress { .. })) => {
                    places.push((window, pad, y, 0, 0));
                }
                // The grid below is named by it for screen readers; the heading says it to the eye.
                Item::Label(value)
                    if value == "Icons" && matches!(items.get(at + 1), Some(Item::Grid { .. })) =>
                {
                    places.push((window, pad, y, 0, 0));
                }
                Item::Label(value) => {
                    let h = measure(self.panel, fonts.body, value, inner).1.max(px(20));
                    if nav {
                        y += if y > pad { px(14) } else { 0 };
                        places.push((window, pad + px(12), y, inner - px(12), h));
                    } else {
                        places.push((window, pad, y, inner, h));
                    }
                    y += h + px(2);
                }
                Item::Hint(value) | Item::Error(value) => {
                    let h = measure(self.panel, fonts.body, value, inner).1;
                    // What is said of a whole group stands apart from its last row.
                    if at > 0 && matches!(items[at - 1], Item::Progress { .. }) {
                        y += px(10);
                    }
                    places.push((window, pad, y, inner, h));
                    // A row's state is close under its help.
                    let close = matches!(items.get(at + 1), Some(Item::Status { .. }));
                    y += h + px(if close { 3 } else { 8 });
                }
                Item::Edit { lines, .. } => {
                    // The frame around it is drawn by the panel; the field sits inside.
                    let (h, line) = if *lines > 1 {
                        (px(76), px(64))
                    } else {
                        (px(32), px(20))
                    };
                    let inset = px(8);
                    places.push((
                        window,
                        pad + inset,
                        y + (h - line) / 2,
                        inner - 2 * inset,
                        line,
                    ));
                    y += h + if hint_next { px(4) } else { px(10) };
                }
                Item::Choice { .. } => {
                    // The height is that of the open list.
                    places.push((window, pad, y, inner, px(320)));
                    y += px(42);
                }
                Item::Check { text, .. } => {
                    // Only as wide as the box and its focus frame: the text is beside it.
                    places.push((window, pad, y, px(18), px(22)));
                    let h = measure(self.panel, fonts.body, text, inner - px(26))
                        .1
                        .max(px(22));
                    if let Some(beside) = control.text {
                        places.push((beside, pad + px(26), y + px(1), inner - px(26), h));
                    }
                    y += h + if hint_next { px(2) } else { px(10) };
                }
                Item::Steps { names, .. } => {
                    let h = px(28) * i32::try_from(names.len()).unwrap_or(0) + px(4);
                    places.push((window, pad, y, inner, h));
                    y += h + px(8);
                }
                Item::Grid { icons, .. } => {
                    let cell = px(super::grid::CELL);
                    let columns = (inner / cell).max(1);
                    let rows = (i32::try_from(icons.len()).unwrap_or(0) + columns - 1) / columns;
                    // A long one scrolls by itself, and shows half a row more, so that this is
                    // seen. The last one takes the height that is left.
                    let half = cell / 2;
                    let room = if at + 1 == items.len() {
                        (visible - y - pad).max(3 * cell + half)
                    } else {
                        4 * cell + half
                    };
                    let all = cell * rows.max(1) + px(4);
                    let h = if all <= room {
                        all
                    } else {
                        (room - half) / cell * cell + half
                    };
                    places.push((window, pad, y, inner, h));
                    y += h + px(10);
                }
                Item::Button { .. } => {}
                Item::Title { name, size } => {
                    y += px(6);
                    line = y;
                    let (w, h) = measure(self.panel, fonts.body, name, 0);
                    let top = y + (px(30) - h) / 2;
                    places.push((window, pad, top, w + px(2), h));
                    if let Some(beside) = control.text {
                        let w_size = measure(self.panel, fonts.body, size, 0).0 + px(2);
                        places.push((beside, pad + w + px(10), top, w_size, h));
                    }
                    y += px(32);
                }
                Item::Status { text, .. } => {
                    let h = if text.is_empty() {
                        0
                    } else {
                        measure(self.panel, fonts.body, text, inner).1
                    };
                    places.push((window, pad, y, inner, h));
                    y += if h == 0 { 0 } else { h + px(4) };
                }
                Item::Progress { shown, .. } => {
                    places.push((window, pad, y + px(2), inner, px(4)));
                    show(window, *shown);
                    y += if *shown { px(10) } else { 0 };
                }
            }
        }
        let height = y + row + pad;
        // On the Add-ons page it does not shrink while the controls stay: a shorter end would
        // pull a button from under the pointer.
        let rows = items.iter().any(|item| matches!(item, Item::Title { .. }));
        self.height = if rows {
            height.max(self.height)
        } else {
            height
        };
        self.scroll = self.scroll.min(self.height - visible).max(0);
        scroll_bar(self.panel, self.height, visible, self.scroll);
        for (window, x, y, w, h) in places {
            place(window, x, y - self.scroll, w, h);
        }
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.panel), None, true) };
    }

    /// The row of new items: as many to a line as fit, each line in the middle, and the bin
    /// alone at the right end. Returns the places and where the last line ends.
    fn tray_places(&self, look: &Look, width: i32) -> (Vec<Place>, i32) {
        let px = |v| look.px(v);
        let (pad, gap, h, bin) = (px(8), px(6), px(52), px(84));
        let small = look.fonts().small;
        let room = width - 2 * pad - bin - px(12);
        let mut lines: Vec<(i32, Vec<(HWND, i32)>)> = vec![(0, Vec::new())];
        let mut places = Vec::new();
        for (item, control) in self.items.iter().zip(&self.controls) {
            let Item::Button {
                text,
                style: Style::Tile(shown),
                cmd,
                ..
            } = item
            else {
                continue;
            };
            show(control.window, *shown);
            if *cmd == Cmd::Bin {
                places.push((control.window, width - pad - bin, pad, bin, h));
                continue;
            }
            if !shown {
                continue;
            }
            let w = (measure(self.panel, small, text, 0).0 + px(14)).max(px(58));
            let Some(line) = lines.last_mut() else {
                continue;
            };
            if !line.1.is_empty() && line.0 + gap + w > room {
                lines.push((w, vec![(control.window, w)]));
            } else {
                line.0 += w + if line.1.is_empty() { 0 } else { gap };
                line.1.push((control.window, w));
            }
        }
        let mut y = pad;
        for (length, line) in lines {
            let mut x = pad + ((room - length) / 2).max(0);
            for (window, w) in line {
                places.push((window, x, y, w, h));
                x += w + gap;
            }
            y += h + gap;
        }
        (places, y - gap)
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn scroll_to(&mut self, look: &Look, at: i32) {
        let visible = client(self.panel).bottom;
        let at = at.min(self.height - visible).max(0);
        if at != self.scroll {
            self.scroll = at;
            let mut frame = RECT::default();
            // SAFETY: the out pointer is valid.
            let _ = unsafe { GetWindowRect(self.panel, &mut frame) };
            self.layout(look, frame.right - frame.left, frame.bottom - frame.top);
        }
    }

    pub fn scroll_by(&mut self, look: &Look, by: i32) {
        self.scroll_to(look, self.scroll + by);
    }

    pub fn page(&self) -> i32 {
        client(self.panel).bottom
    }

    /// Scrolls so that `focus`, one of its controls, can be seen.
    pub fn reveal(&mut self, look: &Look, focus: HWND) {
        // SAFETY: plain query.
        if !unsafe { IsChild(self.panel, focus) }.as_bool() {
            return;
        }
        let mut frame = RECT::default();
        // SAFETY: the out pointers are valid. A rect is two points.
        let top = unsafe {
            let _ = GetWindowRect(focus, &mut frame);
            let mut corner = [POINT {
                x: frame.left,
                y: frame.top,
            }];
            MapWindowPoints(None, Some(self.panel), &mut corner);
            corner[0].y
        };
        // A combo box's rect is only its closed part.
        let bottom = top + frame.bottom - frame.top;
        let visible = self.page();
        let pad = look.px(32);
        if top < 0 {
            self.scroll_to(look, self.scroll + top - pad);
        } else if bottom > visible {
            self.scroll_to(look, self.scroll + bottom - visible + pad.min(visible / 4));
        }
    }
}

fn scroll_bar(panel: HWND, height: i32, visible: i32, at: i32) {
    let info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: height - 1,
        nPage: u32::try_from(visible).unwrap_or(0),
        nPos: at,
        ..Default::default()
    };
    // SAFETY: the struct is complete.
    unsafe { SetScrollInfo(panel, SB_VERT, &info, true) };
}

/// Keys are pressed into these, not typed.
fn read_only(field: Field) -> bool {
    matches!(field, Field::Shortcut | Field::Keys | Field::StepKeys(_))
}

fn create(look: &Look, panel: HWND, item: &Item, id: usize) -> Result<Control> {
    let mut text = None;
    let window = match item {
        Item::Heading(value) => {
            let window = label(look, panel, value, PLAIN, id)?;
            send(window, WM_SETFONT, look.fonts().heading.0 as usize, 1);
            window
        }
        Item::Label(value) => label(look, panel, value, HINT, id)?,
        Item::Hint(value) => label(look, panel, value, HINT, id)?,
        Item::Error(value) => label(look, panel, value, ERROR, id)?,
        Item::Edit {
            field,
            limit,
            lines,
            ..
        } => {
            let style = if *lines > 1 {
                ES_PARAGRAPH | VSCROLL
            } else if read_only(*field) {
                ES_ONE_LINE | ES_READONLY
            } else {
                ES_ONE_LINE
            };
            let border = if look.contrast { BORDER } else { 0 };
            let window = child(look, panel, w!("EDIT"), "", TABSTOP | border | style, id, 0)?;
            look.dark(window, w!("DarkMode_CFD"));
            if *limit > 0 {
                send(window, EM_SETLIMITTEXT, *limit, 0);
            }
            window
        }
        Item::Choice { .. } => {
            let style = TABSTOP | VSCROLL | CBS_LIST;
            let window = child(look, panel, w!("COMBOBOX"), "", style, id, 0)?;
            look.dark(window, w!("DarkMode_CFD"));
            // CB_SETITEMHEIGHT of the closed field: 32 high in all.
            send(window, 0x153, usize::MAX, look.px(26) as isize);
            window
        }
        Item::Check { text: value, .. } => {
            // The box keeps the text as its name; only the box itself is wide enough to see.
            let window = button(look, panel, value, BS_CHECK, id)?;
            let style = SS_PLAIN | SS_NOTIFY;
            let beside = child(look, panel, w!("STATIC"), value, style, id + CHECK_TEXT, 0)?;
            text = Some(beside);
            window
        }
        Item::Button {
            text: value, style, ..
        } => {
            let style = match style {
                Style::Push => 0,
                Style::Nav(_) => BS_PUSHLIKE | BS_LEFT,
                Style::Tile(_) => 0,
                Style::Icon => BS_MULTILINE,
                Style::Row(_) => 0,
            };
            let tile = matches!(
                item,
                Item::Button {
                    cmd: Cmd::Add(_),
                    ..
                }
            );
            let window = button(look, panel, value, style, id)?;
            if tile {
                // It can be dragged onto the wheel.
                subclass(window, super::canvas::tile_procedure);
            }
            window
        }
        Item::Steps { .. } => {
            let window = drawn_list(look, panel, id, 0)?;
            send(window, LB_SETITEMHEIGHT, 0, look.px(28) as isize);
            subclass(window, super::canvas::steps_procedure);
            window
        }
        Item::Grid { .. } => super::grid::create(look, panel, id)?,
        Item::Status { text, .. } => label(look, panel, text, PLAIN, id)?,
        Item::Title { name, size } => {
            let window = label(look, panel, name, PLAIN, id)?;
            text = Some(label(look, panel, size, HINT, id + CHECK_TEXT)?);
            window
        }
        Item::Progress { .. } => {
            // PBS_SMOOTH
            let window = child(look, panel, w!("msctls_progress32"), "", 1, id, 0)?;
            send(window, PBM_SETRANGE32, 0, 1000);
            if !look.contrast {
                // Drawn by us: Windows' own has a light edge that no style takes away whole.
                // It stays a progress bar, so a screen reader reads its value.
                // SAFETY: our own control.
                unsafe {
                    SetWindowLongPtrW(window, GWL_EXSTYLE, 0);
                    let _ = SetWindowPos(
                        window,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
                    );
                }
                subclass(window, bar_procedure);
            }
            window
        }
    };
    Ok(Control {
        key: item.key(),
        window,
        text,
    })
}

/// The bar of a download: a quiet track, and the part done in the accent colour.
unsafe extern "system" fn bar_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // WM_ERASEBKGND: all of it is painted below.
        0x14 => LRESULT(1),
        // WM_PAINT
        0xf => {
            let done = i32::try_from(send(window, PBM_GETPOS, 0, 0)).unwrap_or(0);
            let track = client(window);
            let mut part = track;
            part.right = track.right * done / 1000;
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: between BeginPaint and EndPaint of our own control; the brushes are made
            // and deleted here.
            unsafe {
                let dc = BeginPaint(window, &mut paint);
                for (area, rgb) in [(track, 0x3a3a41), (part, 0xf0b429)] {
                    let brush = CreateSolidBrush(colour(rgb));
                    FillRect(dc, &area, brush);
                    let _ = DeleteObject(brush.into());
                }
                let _ = EndPaint(window, &paint);
            }
            LRESULT(0)
        }
        _ => own_procedure(window, message, wparam, lparam),
    }
}

fn update(item: &Item, control: &Control) {
    let window = control.window;
    match item {
        Item::Heading(value) | Item::Hint(value) | Item::Error(value) => set_text(window, value),
        Item::Label(value) => set_text(window, value),
        Item::Edit { value, .. } => {
            if text_of(window).replace("\r\n", "\n") != *value {
                set_text(window, &value.replace('\n', "\r\n"));
            }
        }
        Item::Choice {
            names, selected, ..
        } => {
            set_rows(window, names, false);
            set_selected(window, *selected, false);
        }
        Item::Check { on, .. } => {
            send(window, BM_SETCHECK, usize::from(*on), 0);
        }
        Item::Button {
            text,
            enabled,
            checked,
            style,
            cmd,
        } => {
            faces::set(window, faces::face(*cmd, *style, *checked));
            set_text(window, text);
            enable(window, *enabled);
            if matches!(style, Style::Nav(_)) {
                send(window, BM_SETCHECK, usize::from(*checked), 0);
            }
        }
        Item::Steps { names, selected } => {
            set_rows(window, names, true);
            set_selected(window, *selected, true);
        }
        Item::Grid {
            icons, selected, ..
        } => super::grid::update(window, icons, *selected),
        Item::Status { text, error } => {
            let kind = if *error { ERROR } else { PLAIN };
            // SAFETY: a static control keeps nothing of its own there.
            let was = unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, kind) };
            set_text(window, text);
            if was != kind {
                // SAFETY: our own control.
                let _ = unsafe { InvalidateRect(Some(window), None, true) };
            }
        }
        Item::Title { name, size } => {
            set_text(window, name);
            if let Some(beside) = control.text {
                set_text(beside, size);
            }
        }
        Item::Progress { permille, .. } => {
            send(window, PBM_SETPOS, usize::from(*permille), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recorder_is_read_only() {
        for field in [Field::Shortcut, Field::Keys, Field::StepKeys(1)] {
            assert!(read_only(field));
        }
        assert!(!read_only(Field::Value(None)));
    }
}
