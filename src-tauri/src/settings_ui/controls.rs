//! Plain Win32 controls, and the columns of them that the window is made of.

use std::ffi::c_void;

use whirl_app::settings_ui::layout::{self, Font, Kind, Measure};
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

/// How large text is in this window, for the shared layout.
pub(super) struct Ruler<'a> {
    pub look: &'a Look,
    pub window: HWND,
}

impl Measure for Ruler<'_> {
    fn px(&self, v: i32) -> i32 {
        self.look.px(v)
    }

    fn text(&self, font: Font, text: &str, width: i32) -> (i32, i32) {
        let fonts = self.look.fonts();
        let font = match font {
            Font::Body => fonts.body,
            Font::Small => fonts.small,
            Font::Heading => fonts.heading,
        };
        measure(self.window, font, text, width)
    }
}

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

    pub fn scroll(&self) -> i32 {
        self.scroll
    }

    /// For other controls than those there: the next layout holds `to` to their length.
    pub fn set_scroll(&mut self, to: i32) {
        self.scroll = to;
        self.height = 0;
    }

    /// Places the controls, `width` wide with `visible` of them showing.
    pub fn layout(&mut self, look: &Look, width: i32, visible: i32) {
        let kind = match self.index {
            0 => Kind::Nav,
            1 => Kind::Tray,
            _ => Kind::Panel,
        };
        for (at, (item, control)) in self.items.iter().zip(&self.controls).enumerate() {
            let window = control.window;
            match item {
                Item::Button {
                    style: Style::Row(shown),
                    ..
                } => {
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
                }
                Item::Button {
                    style: Style::Tile(shown),
                    ..
                }
                | Item::Progress { shown, .. } => show(window, *shown),
                _ => {}
            }
        }
        let ruler = Ruler {
            look,
            window: self.panel,
        };
        let column = layout::column(kind, &self.items, width, visible, &ruler);
        // On the Add-ons page it does not shrink while the controls stay: a shorter end would
        // pull a button from under the pointer.
        let rows = self
            .items
            .iter()
            .any(|item| matches!(item, Item::Title { .. }));
        self.height = if rows {
            column.height.max(self.height)
        } else {
            column.height
        };
        self.scroll = self.scroll.min(self.height - visible).max(0);
        scroll_bar(self.panel, self.height, visible, self.scroll);
        for placed in column.places {
            let Some(control) = self.controls.get(placed.item) else {
                continue;
            };
            let window = if placed.beside {
                control.text
            } else {
                Some(control.window)
            };
            if let Some(window) = window {
                let at = placed.rect;
                place(window, at.x, at.y - self.scroll, at.w, at.h);
            }
        }
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.panel), None, true) };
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
    field.is_recorder()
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
        Item::Preview => {
            // Its text is its name for a screen reader; the picture is drawn over it.
            let text = "Preview of the wheel";
            let window = child(look, panel, w!("STATIC"), text, SS_PLAIN, id, 0)?;
            subclass(window, super::canvas::preview_procedure);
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
        Item::Preview => {}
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
