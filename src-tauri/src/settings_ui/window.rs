//! The window itself: its controls, their layout and their messages.
//!
//! The state is behind a `RefCell`. A message that arrives while it is borrowed comes from the
//! code that is changing the controls, so leaving it out is what stops the loop.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock, mpsc};

use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::editor;
use whirl_core::store::CHANGED;
use whirl_core::validate::validate;
use whirl_core::view::{Context, Mode, config_session};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BLENDFUNCTION, BeginPaint, CreatePen, CreateSolidBrush, DRAW_TEXT_FORMAT,
    DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    DeleteObject, DrawFocusRect, DrawTextW, EndPaint, FillRect, FrameRect, GetDC, HDC, HFONT,
    InvalidateRect, LineTo, MapWindowPoints, MoveToEx, PAINTSTRUCT, PS_SOLID, ReleaseDC,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    CDDS_PREPAINT, CDIS_FOCUS, DRAWITEMSTRUCT, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, TCIF_TEXT,
    TCITEMW,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GA_ROOT, GWLP_USERDATA,
    GWLP_WNDPROC, GetAncestor, GetClassNameW, GetClientRect, GetNextDlgTabItem, GetParent,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, IsChild,
    IsIconic, KillTimer, LoadCursorW, LoadIconW, MINMAXINFO, MSG, MoveWindow, PostMessageW,
    PostQuitMessage, RegisterClassExW, SPI_GETWORKAREA, SW_HIDE, SW_RESTORE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    SystemParametersInfoW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEWHEEL, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_QUERYENDSESSION, WM_SIZE, WM_SYSKEYDOWN,
    WM_TIMER, WM_VSCROLL, WNDCLASSEXW, WNDPROC,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use super::Shared;
use super::form::{self, Cmd, Field, Item, Model, Tab, Value};
use super::look::Look;
use crate::paint::{Colours, Painter, Surface};
use crate::settings::{self, App, AppChoice, Seen};

// Messages of our own, from WM_APP.
pub const APP_SHOW: u32 = 0x8001;
const APP_REFRESH: u32 = 0x8002;
const APP_WORK: u32 = 0x8003;
const APP_DRAG: u32 = 0x8004;
/// Takes the keyboard off the controls, as Windows does to a window in the background.
#[cfg(test)]
pub const APP_BLUR: u32 = 0x8006;
/// Makes the window's code fail.
#[cfg(test)]
pub const APP_PANIC: u32 = 0x8007;
/// A chord for the shortcut field, as if it had been pressed: the tests cannot hold keys down.
#[cfg(test)]
pub const APP_CHORD: u32 = 0x8005;

// Control ids. 1 and 2 are what Enter and Escape send.
const ID_ENTER: usize = 1;
const ID_ESCAPE: usize = 2;
const ID_TABS: usize = 100;
const ID_UNDO: usize = 101;
const ID_RELOAD: usize = 102;
const ID_WHEEL: usize = 103;
const ID_NAME: usize = 104;
const ID_ADD_SET: usize = 105;
const ID_REMOVE: usize = 106;
const ID_EXE: usize = 107;
const ID_ADD_APP: usize = 108;
const ID_LIST: usize = 109;
const ID_UP: usize = 110;
const ID_DOWN: usize = 111;
const ID_PANEL: usize = 112;
const ID_KEEP: usize = 113;
const ID_DISCARD: usize = 114;
/// The form's controls are this plus their place in it.
const ID_FORM: usize = 1000;
/// The text beside a check box is this plus the box's place.
const ID_CHECK_TEXT: usize = 2000;

const AUTOSAVE_MS: u32 = 400;
const TIMER: usize = 1;

// Window and control styles.
const CHILD: u32 = 0x4000_0000;
const VISIBLE: u32 = 0x1000_0000;
const CLIPSIBLINGS: u32 = 0x0400_0000;
const CLIPCHILDREN: u32 = 0x0200_0000;
const VSCROLL: u32 = 0x0020_0000;
const BORDER: u32 = 0x0080_0000;
const TABSTOP: u32 = 0x0001_0000;
const OVERLAPPED: u32 = 0x00cf_0000;
const CONTROLPARENT: u32 = 0x0001_0000;
const ES_ONE_LINE: u32 = 0x80;
const ES_PARAGRAPH: u32 = 0x4 | 0x40 | 0x1000;
const ES_READONLY: u32 = 0x800;
const BS_CHECK: u32 = 0x3;
const CBS_LIST: u32 = 0x3 | 0x200;
const LBS_SLOTS: u32 = 0x1 | 0x10 | 0x40 | 0x100;
const SS_PLAIN: u32 = 0x80;
const SS_NOTIFY: u32 = 0x100;
const SS_RIGHT: u32 = 0x2;
const TCS_FIXEDWIDTH: u32 = 0x400;

// Control messages.
const WM_SETFONT: u32 = 0x30;
const EM_GETSEL: u32 = 0xb0;
const EM_SETSEL: u32 = 0xb1;
const EM_SETLIMITTEXT: u32 = 0xc5;
const BM_GETCHECK: u32 = 0xf0;
const BM_SETCHECK: u32 = 0xf1;
const BM_CLICK: u32 = 0xf5;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCOUNT: u32 = 0x146;
const CB_GETCURSEL: u32 = 0x147;
const CB_GETLBTEXT: u32 = 0x148;
const CB_GETLBTEXTLEN: u32 = 0x149;
const CB_RESETCONTENT: u32 = 0x14b;
const CB_SETCURSEL: u32 = 0x14e;
const CB_GETDROPPEDSTATE: u32 = 0x157;
const LB_ADDSTRING: u32 = 0x180;
const LB_RESETCONTENT: u32 = 0x184;
const LB_SETCURSEL: u32 = 0x186;
const LB_GETCURSEL: u32 = 0x188;
const LB_GETTEXT: u32 = 0x189;
const LB_GETTEXTLEN: u32 = 0x18a;
const LB_GETCOUNT: u32 = 0x18b;
const LB_SETITEMHEIGHT: u32 = 0x1a0;
const LB_ITEMFROMPOINT: u32 = 0x1a9;
const TCM_GETITEMRECT: u32 = 0x130a;
const TCM_GETCURSEL: u32 = 0x130b;
const TCM_SETCURSEL: u32 = 0x130c;
const TCM_SETITEMSIZE: u32 = 0x1329;
const TCM_INSERTITEMW: u32 = 0x133e;

// Notifications.
const EN_CHANGE: u32 = 0x300;
const CBN_SELCHANGE: u32 = 1;
const CBN_SELENDOK: u32 = 9;
const CBN_SELENDCANCEL: u32 = 10;
const LBN_SELCHANGE: u32 = 1;
const CLICKED: u32 = 0;
const TCN_SELCHANGE: u32 = -551i32 as u32;

// Kinds of static text, kept in the control.
const PLAIN: isize = 0;
const HINT: isize = 1;
const ERROR: isize = 2;
/// Added to the control and drawn by `tabs_procedure`, so both read this.
const TABS: [&str; 3] = ["Wheels", "General", "Converter"];

/// Results of the threads that do the slow things.
enum Work {
    Apps(Vec<AppChoice>),
    Options(std::result::Result<Vec<Setting>, String>),
}

struct Top {
    title: HWND,
    tabs: HWND,
    status: HWND,
    undo: HWND,
    banner: HWND,
    reload: HWND,
    keep: HWND,
    discard: HWND,
    wheel_label: HWND,
    wheel: HWND,
    name_label: HWND,
    name: HWND,
    add_set: HWND,
    remove: HWND,
    exe_label: HWND,
    exe: HWND,
    add_app: HWND,
    exe_hint: HWND,
    list_label: HWND,
    list: HWND,
    up: HWND,
    down: HWND,
    panel: HWND,
}

impl Top {
    /// The controls of the Wheels tab outside the form.
    fn wheels(&self) -> [HWND; 14] {
        [
            self.wheel_label,
            self.wheel,
            self.name_label,
            self.name,
            self.add_set,
            self.remove,
            self.exe_label,
            self.exe,
            self.add_app,
            self.exe_hint,
            self.list_label,
            self.list,
            self.up,
            self.down,
        ]
    }

    fn all(&self) -> impl Iterator<Item = HWND> {
        [
            self.title,
            self.tabs,
            self.status,
            self.undo,
            self.banner,
            self.reload,
            self.keep,
            self.discard,
            self.panel,
        ]
        .into_iter()
        .chain(self.wheels())
    }
}

struct Control {
    key: (u8, Option<Field>, Option<Cmd>),
    window: HWND,
    /// The text beside a check box.
    text: Option<HWND>,
}

struct State {
    top: Top,
    model: Option<Model>,
    load_error: String,
    seen: Seen,
    /// What was wrong with the file when it was loaded.
    problem: Option<String>,
    /// An edit is not in the file: it waits for its timer, or its save failed.
    pending: bool,
    /// The last edited config that passed validation, for a shutdown.
    valid: Option<Config>,
    /// "Close without saving?" is showing.
    asking: bool,
    /// What a screen reader was told last.
    said: String,
    saved: bool,
    /// What is typed in the app field.
    exe: String,
    form: Vec<Item>,
    controls: Vec<Control>,
    scroll: i32,
    /// The height of the form, to scroll it.
    height: i32,
    focused: HWND,
    /// The button of an item that was moved, to take the keyboard after the form is drawn.
    refocus: Option<Cmd>,
    send: mpsc::Sender<Work>,
    receive: mpsc::Receiver<Work>,
}

/// What is drawn with Direct2D, as the wheel draws it.
#[derive(Default)]
struct Art {
    painter: Option<Painter>,
    /// The icon of each slot row.
    icons: Vec<Option<Surface>>,
    preview: Option<Surface>,
}

struct Win {
    app: Arc<dyn App>,
    window: HWND,
    look: Look,
    shared: Arc<Shared>,
    /// The control that had the keyboard when another window took over.
    last: Cell<HWND>,
    state: RefCell<State>,
    art: RefCell<Art>,
    /// Where the preview goes; empty when there is none.
    preview: Cell<RECT>,
}

fn win<'a>(window: HWND) -> Option<&'a Win> {
    // SAFETY: the pointer is set by `create`, cleared before it is freed, and only this thread
    // uses it.
    unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Win).as_ref() }
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the messages sent here carry numbers, or pointers that live through the call.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: only numbers are posted.
    let _ = unsafe { PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) };
}

fn text_of(window: HWND) -> String {
    // SAFETY: the buffer has room for the text and its NUL.
    unsafe {
        let length = usize::try_from(GetWindowTextLengthW(window)).unwrap_or(0);
        let mut buffer = vec![0u16; length + 1];
        let read = usize::try_from(GetWindowTextW(window, &mut buffer)).unwrap_or(0);
        String::from_utf16_lossy(&buffer[..read])
    }
}

fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        // SAFETY: the text is copied by the control.
        let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
    }
}

fn item_text(window: HWND, index: usize, length: u32, read: u32) -> String {
    let length = usize::try_from(send(window, length, index, 0)).unwrap_or(0);
    let mut buffer = vec![0u16; length + 1];
    let copied = send(window, read, index, buffer.as_mut_ptr() as isize);
    let copied = usize::try_from(copied).unwrap_or(0).min(length);
    String::from_utf16_lossy(&buffer[..copied])
}

/// Fills a combo box or list only when its rows differ, so that nothing flickers.
fn set_rows(window: HWND, rows: &[String], list: bool) {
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

fn set_selected(window: HWND, selected: Option<usize>, list: bool) {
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

fn enable(window: HWND, on: bool) {
    // SAFETY: a plain call on our own control.
    unsafe {
        if IsWindowEnabled(window).as_bool() != on {
            let _ = EnableWindow(window, on);
        }
    }
}

fn show(window: HWND, on: bool) {
    // SAFETY: a plain call on our own control.
    unsafe {
        let _ = ShowWindow(window, if on { SW_SHOW } else { SW_HIDE });
    }
}

fn place(window: HWND, x: i32, y: i32, width: i32, height: i32) {
    // SAFETY: a plain call on our own control.
    let _ = unsafe { MoveWindow(window, x, y, width, height, true) };
}

fn client(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    let _ = unsafe { GetClientRect(window, &mut rect) };
    rect
}

/// The height of `text` wrapped to `width`, or its width on one line.
fn measure(window: HWND, font: HFONT, text: &str, width: i32) -> (i32, i32) {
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

/// A child window. It takes the body font and, outside a contrast theme, the dark theme.
fn child(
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
            Some(windows::Win32::UI::WindowsAndMessaging::HMENU(
                id as *mut c_void,
            )),
            None,
            None,
        )?
    };
    send(window, WM_SETFONT, look.fonts().body.0 as usize, 1);
    Ok(window)
}

fn label(look: &Look, parent: HWND, text: &str, kind: isize, id: usize) -> Result<HWND> {
    let window = child(look, parent, w!("STATIC"), text, SS_PLAIN, id, 0)?;
    // SAFETY: a static control keeps nothing of its own there.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, kind) };
    Ok(window)
}

fn button(look: &Look, parent: HWND, text: &str, id: usize) -> Result<HWND> {
    let window = child(look, parent, w!("BUTTON"), text, TABSTOP, id, 0)?;
    look.dark(window, w!("DarkMode_Explorer"));
    Ok(window)
}

fn edit(look: &Look, parent: HWND, style: u32, id: usize) -> Result<HWND> {
    let style = TABSTOP | BORDER | style;
    let window = child(look, parent, w!("EDIT"), "", style, id, 0)?;
    look.dark(window, w!("DarkMode_CFD"));
    Ok(window)
}

fn combo(look: &Look, parent: HWND, id: usize) -> Result<HWND> {
    let style = TABSTOP | VSCROLL | CBS_LIST;
    let window = child(look, parent, w!("COMBOBOX"), "", style, id, 0)?;
    look.dark(window, w!("DarkMode_CFD"));
    Ok(window)
}

fn classes() {
    static CLASSES: OnceLock<()> = OnceLock::new();
    CLASSES.get_or_init(|| {
        // SAFETY: the names and the procedure are static.
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            for (name, icon) in [
                (w!("WhirlSettings"), true),
                (w!("WhirlSettingsForm"), false),
            ] {
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(procedure),
                    hInstance: instance.into(),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    // The icon the exe carries, if any.
                    hIcon: if icon {
                        // Resource 1, as `resources/app.rc` numbers it.
                        LoadIconW(
                            Some(instance.into()),
                            PCWSTR(std::ptr::without_provenance(1)),
                        )
                        .unwrap_or_default()
                    } else {
                        Default::default()
                    },
                    lpszClassName: name,
                    ..Default::default()
                };
                RegisterClassExW(&class);
            }
        }
    });
}

/// The window's size for a client area of `width` x `height` logical units.
pub fn outer_size(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width * dpi as i32 / 96,
        bottom: height * dpi as i32 / 96,
    };
    // SAFETY: the rect is ours.
    let _ = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            WINDOW_STYLE(OVERLAPPED),
            false,
            WINDOW_EX_STYLE(0),
            dpi,
        )
    };
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub fn create(app: Arc<dyn App>, forced_dpi: Option<u32>, shared: Arc<Shared>) -> Result<HWND> {
    classes();
    // SAFETY: our own class.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("WhirlSettings"),
            w!("Whirl settings"),
            WINDOW_STYLE(OVERLAPPED | CLIPCHILDREN),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?
    };
    // SAFETY: a plain query.
    let dpi = forced_dpi.unwrap_or_else(|| unsafe { GetDpiForWindow(window) });
    let look = Look::new(dpi);
    let built = build(&look, window);
    let top = match built {
        Ok(top) => top,
        Err(e) => {
            // SAFETY: our window, not yet shown.
            let _ = unsafe { DestroyWindow(window) };
            return Err(e);
        }
    };
    let (send, receive) = mpsc::channel();
    let state = State {
        top,
        model: None,
        load_error: String::new(),
        seen: None,
        problem: None,
        pending: false,
        valid: None,
        asking: false,
        said: String::new(),
        saved: false,
        exe: String::new(),
        form: Vec::new(),
        controls: Vec::new(),
        scroll: 0,
        height: 0,
        focused: HWND::default(),
        refocus: None,
        send,
        receive,
    };
    let data = Box::new(Win {
        app,
        window,
        look,
        shared,
        last: Cell::default(),
        state: RefCell::new(state),
        art: RefCell::default(),
        preview: Cell::default(),
    });
    let pointer = Box::into_raw(data);
    // SAFETY: freed at WM_NCDESTROY.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, pointer as isize) };
    let Some(win) = win(window) else {
        return Ok(window);
    };
    win.look.frame(window);
    let (width, height) = outer_size(960, 640, dpi);
    let mut area = RECT::default();
    // SAFETY: the rect is as large as the call writes.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let x = area.left + ((area.right - area.left - width) / 2).max(0);
        let y = area.top + ((area.bottom - area.top - height) / 2).max(0);
        let _ = SetWindowPos(window, None, x, y, width, height, SWP_NOZORDER);
    }
    load(win);
    refresh(win);
    // SAFETY: our own window and control.
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(win.state.borrow().top.tabs));
    }
    Ok(window)
}

/// The controls that are always there, in Tab order.
fn build(look: &Look, window: HWND) -> Result<Top> {
    let title = label(look, window, "Whirl settings", PLAIN, 0)?;
    send(title, WM_SETFONT, look.fonts().title.0 as usize, 1);
    let tabs = child(
        look,
        window,
        w!("SysTabControl32"),
        "Settings sections",
        TABSTOP | TCS_FIXEDWIDTH,
        ID_TABS,
        0,
    )?;
    for (i, name) in TABS.into_iter().enumerate() {
        let mut wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(wide.as_mut_ptr()),
            ..Default::default()
        };
        send(tabs, TCM_INSERTITEMW, i, (&raw const item) as isize);
    }
    if !look.contrast {
        subclass(tabs, tabs_procedure);
    }
    let status = label(look, window, "", HINT, 0)?;
    // SAFETY: a style bit on our own static.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
        let style = GetWindowLongPtrW(status, GWL_STYLE);
        SetWindowLongPtrW(status, GWL_STYLE, style | SS_RIGHT as isize);
    }
    let undo = button(look, window, "Undo", ID_UNDO)?;
    let banner = label(look, window, "", ERROR, 0)?;
    let reload = button(look, window, "Reload", ID_RELOAD)?;
    let keep = button(look, window, "Keep editing", ID_KEEP)?;
    let discard = button(look, window, "Close without saving", ID_DISCARD)?;
    let wheel_label = label(look, window, "Wheel", PLAIN, 0)?;
    let wheel = combo(look, window, ID_WHEEL)?;
    let name_label = label(look, window, "Wheel name", PLAIN, 0)?;
    let name = edit(look, window, ES_ONE_LINE, ID_NAME)?;
    let add_set = button(look, window, "Add set", ID_ADD_SET)?;
    let remove = button(look, window, "Remove wheel", ID_REMOVE)?;
    let exe_label = label(look, window, "App", PLAIN, 0)?;
    let exe = edit(look, window, ES_ONE_LINE, ID_EXE)?;
    let add_app = button(look, window, "Add app wheel", ID_ADD_APP)?;
    let exe_hint = label(look, window, "", HINT, 0)?;
    // Not wide enough to be seen: it names the list for screen readers.
    let list_label = label(look, window, "Slots", PLAIN, 0)?;
    let list = child(
        look,
        window,
        w!("LISTBOX"),
        "",
        TABSTOP | LBS_SLOTS,
        ID_LIST,
        0,
    )?;
    look.dark(list, w!("DarkMode_Explorer"));
    send(list, LB_SETITEMHEIGHT, 0, look.px(34) as isize);
    subclass(list, list_procedure);
    let up = button(look, window, "Move up", ID_UP)?;
    let down = button(look, window, "Move down", ID_DOWN)?;
    let panel = child(
        look,
        window,
        w!("WhirlSettingsForm"),
        "",
        VSCROLL | CLIPCHILDREN,
        ID_PANEL,
        CONTROLPARENT,
    )?;
    look.dark(panel, w!("DarkMode_Explorer"));
    Ok(Top {
        title,
        tabs,
        status,
        undo,
        banner,
        reload,
        keep,
        discard,
        wheel_label,
        wheel,
        name_label,
        name,
        add_set,
        remove,
        exe_label,
        exe,
        add_app,
        exe_hint,
        list_label,
        list,
        up,
        down,
        panel,
    })
}

type Procedure = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Puts `procedure` in front of a control's own, which it keeps in the control's user data.
fn subclass(control: HWND, procedure: Procedure) {
    // SAFETY: the control is ours and its own procedure is kept to be called.
    unsafe {
        let own = GetWindowLongPtrW(control, GWLP_WNDPROC);
        SetWindowLongPtrW(control, GWLP_USERDATA, own);
        SetWindowLongPtrW(control, GWLP_WNDPROC, procedure as usize as isize);
    }
}

fn own_procedure(control: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the value is the procedure `subclass` replaced.
    unsafe {
        let own = GetWindowLongPtrW(control, GWLP_USERDATA);
        let own: WNDPROC = std::mem::transmute::<isize, WNDPROC>(own);
        CallWindowProcW(own, control, message, wparam, lparam)
    }
}

/// A row can be dragged onto another to swap them.
unsafe extern "system" fn list_procedure(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    thread_local!(static FROM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });
    let under = || {
        let found = send(list, LB_ITEMFROMPOINT, 0, lparam.0);
        // The high word says the point is outside the rows.
        ((found >> 16) & 0xffff == 0).then_some((found & 0xffff) as usize)
    };
    match message {
        WM_LBUTTONDOWN => FROM.set(under()),
        WM_LBUTTONUP => {
            if let (Some(from), Some(to)) = (FROM.take(), under())
                && from != to
                // SAFETY: a plain query.
                && let Ok(window) = unsafe { GetParent(list) }
            {
                post(window, APP_DRAG, from, to as isize);
            }
        }
        _ => {}
    }
    own_procedure(list, message, wparam, lparam)
}

/// Windows has no dark tab control, so it is painted here. Keys, mouse and names stay its own.
unsafe extern "system" fn tabs_procedure(
    tabs: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: a plain query.
    let parent = unsafe { GetParent(tabs) }.unwrap_or_default();
    let Some(win) = win(parent) else {
        return own_procedure(tabs, message, wparam, lparam);
    };
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: between BeginPaint and EndPaint of our own control.
            unsafe {
                let dc = BeginPaint(tabs, &mut paint);
                FillRect(dc, &client(tabs), win.look.background_brush);
                let old = SelectObject(dc, win.look.fonts().body.into());
                SetBkMode(dc, TRANSPARENT);
                let selected = send(tabs, TCM_GETCURSEL, 0, 0);
                for (i, name) in TABS.into_iter().enumerate() {
                    let mut rect = RECT::default();
                    send(tabs, TCM_GETITEMRECT, i, (&raw mut rect) as isize);
                    let on = selected == i as isize;
                    if on {
                        FillRect(dc, &rect, win.look.card_brush);
                    }
                    SetTextColor(dc, if on { win.look.text } else { win.look.hint });
                    let mut wide: Vec<u16> = name.encode_utf16().collect();
                    DrawTextW(
                        dc,
                        &mut wide,
                        &mut rect,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    if on && GetFocus() == tabs {
                        SetTextColor(dc, win.look.text);
                        let _ = DrawFocusRect(dc, &rect);
                    }
                }
                SelectObject(dc, old);
                let _ = EndPaint(tabs, &paint);
            }
            LRESULT(0)
        }
        _ => {
            let result = own_procedure(tabs, message, wparam, lparam);
            // The control draws some changes by itself: draw over them.
            if matches!(
                message,
                WM_KEYDOWN | WM_LBUTTONDOWN | 0x7 | 0x8 | TCM_SETCURSEL
            ) {
                // SAFETY: our own control.
                let _ = unsafe { InvalidateRect(Some(tabs), None, true) };
            }
            result
        }
    }
}

/// Reads the file and what else the window shows.
fn load(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    stop_timer(win);
    state.pending = false;
    state.valid = None;
    state.asking = false;
    state.saved = false;
    let tab = state.model.as_ref().map_or_else(Tab::default, |m| m.tab);
    match settings::load(&*win.app, &mut state.seen) {
        Ok(view) => {
            let mut model = Model::new(view.config);
            model.tab = tab;
            model.autostart = win.app.autostart().unwrap_or(false);
            state.model = Some(model);
            state.problem = view.problem;
            state.load_error.clear();
            let send = state.send.clone();
            slow(win.window, send.clone(), || {
                Work::Apps(settings::list_apps().unwrap_or_default())
            });
            let app = win.app.clone();
            slow(win.window, send, move || {
                Work::Options(app.converter_options())
            });
        }
        Err(e) => {
            state.model = None;
            state.load_error = e;
        }
    }
}

/// Runs `job` on a thread of its own and hands the result to the window, if it is still there.
fn slow(window: HWND, send: mpsc::Sender<Work>, job: impl FnOnce() -> Work + Send + 'static) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        if send.send(job()).is_ok() {
            post(HWND(window as *mut c_void), APP_WORK, 0, 0);
        }
    });
}

fn stop_timer(win: &Win) {
    // SAFETY: fails when there is no timer, which is fine.
    let _ = unsafe { KillTimer(Some(win.window), TIMER) };
}

/// Starts the wait before a save.
fn schedule(win: &Win, state: &mut State) {
    state.pending = true;
    state.saved = false;
    if let Some(model) = &mut state.model {
        model.errors.clear();
    }
    // SAFETY: the timer belongs to our window.
    unsafe { SetTimer(Some(win.window), TIMER, AUTOSAVE_MS, None) };
}

/// Writes the pending edit, if there is one.
fn flush(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    stop_timer(win);
    let Some(model) = &mut state.model else {
        return;
    };
    if !state.pending {
        return;
    }
    match settings::save(&*win.app, &mut state.seen, model.config()) {
        Ok(warning) => {
            state.pending = false;
            state.asking = false;
            state.saved = true;
            state.problem = warning.map(str::to_owned);
            model.errors.clear();
        }
        Err(errors) => model.errors = errors,
    }
}

/// Windows is shutting down and nobody can be asked: writes the last edit that is valid.
fn save_what_is_valid(win: &Win) {
    flush(win);
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    if state.pending
        && let Some(valid) = &state.valid
        && let Err(errors) = settings::save(&*win.app, &mut state.seen, valid)
    {
        tracing::warn!("not saved at shutdown, errors={}", errors.len());
    }
}

/// Saves and closes. With an edit that cannot be saved it asks first.
fn close_window(win: &Win) {
    flush(win);
    let ask = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        state.asking = state.pending;
        state.asking.then_some(state.top.keep)
    };
    let Some(keep) = ask else {
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(win.window) };
        return;
    };
    refresh(win);
    // SAFETY: our own window and control.
    unsafe {
        if IsIconic(win.window).as_bool() {
            let _ = ShowWindow(win.window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(win.window);
        let _ = SetFocus(Some(keep));
    }
}

fn keep_editing(win: &Win) {
    {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        state.asking = false;
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(state.top.tabs)) };
    }
    win.shared.kept.store(true, Ordering::SeqCst);
    post(win.window, APP_REFRESH, 0, 0);
}

/// Brings every control in line with the state.
fn refresh(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    if let Some(model) = &mut state.model {
        model.settle();
    }
    sync_top(state);
    let items = match &state.model {
        Some(model) => form::items(model),
        None => vec![
            Item::Error("Settings could not be loaded.".to_owned()),
            Item::Hint(state.load_error.clone()),
            Item::Button {
                cmd: Cmd::Retry,
                text: "Retry".to_owned(),
                enabled: true,
            },
        ],
    };
    sync_form(win, state, items);
    follow_move(state);
    say(win, state);
    layout(win, state);
    pictures(win, state);
    // A control that went away or was switched off must not keep the keyboard.
    // SAFETY: plain queries and focus changes on our own windows.
    unsafe {
        let focus = GetFocus();
        if !focus.is_invalid() && !IsWindowEnabled(focus).as_bool() {
            let next = if focus == state.top.up {
                state.top.down
            } else if focus == state.top.down {
                state.top.up
            } else {
                GetNextDlgTabItem(win.window, Some(focus), false).unwrap_or(state.top.tabs)
            };
            let _ = SetFocus(Some(next));
        }
        let _ = InvalidateRect(Some(win.window), None, true);
        let _ = InvalidateRect(Some(state.top.list), None, true);
    }
}

/// Where the button just pressed is now that its item moved, and the one to take when that item
/// is at an end.
fn after_move(cmd: Cmd) -> Option<(Cmd, Cmd)> {
    let at = |at: editor::ActionAt, step: usize| editor::ActionAt {
        step: Some(step),
        ..at
    };
    Some(match cmd {
        Cmd::ChildUp(i) => (Cmd::ChildUp(i.checked_sub(1)?), Cmd::ChildDown(i - 1)),
        Cmd::ChildDown(i) => (Cmd::ChildDown(i + 1), Cmd::ChildUp(i + 1)),
        Cmd::StepUp(here) => {
            let step = here.step?.checked_sub(1)?;
            (Cmd::StepUp(at(here, step)), Cmd::StepDown(at(here, step)))
        }
        Cmd::StepDown(here) => {
            let step = here.step? + 1;
            (Cmd::StepDown(at(here, step)), Cmd::StepUp(at(here, step)))
        }
        _ => return None,
    })
}

fn follow_move(state: &mut State) {
    let Some((wanted, other)) = state.refocus.take().and_then(after_move) else {
        return;
    };
    let target = [wanted, other].into_iter().find_map(|cmd| {
        state
            .controls
            .iter()
            .map(|c| (c.key, c.window))
            // SAFETY: a plain query.
            .find(|(key, window)| {
                key.2 == Some(cmd) && unsafe { IsWindowEnabled(*window) }.as_bool()
            })
            .map(|(_, window)| window)
    });
    if let Some(window) = target {
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(window)) };
    }
}

/// Tells a screen reader of "Saved", "Not saved" and errors, once each time they change.
fn say(win: &Win, state: &mut State) {
    let mut lines = vec![text_of(state.top.status), text_of(state.top.banner)];
    lines.extend(state.form.iter().filter_map(|item| match item {
        Item::Error(text) => Some(text.clone()),
        _ => None,
    }));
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

/// What was announced, for the tests: there is no screen reader to ask.
#[cfg(test)]
pub static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn sync_top(state: &mut State) {
    let top = &state.top;
    let model = state.model.as_ref();
    let wheels = model.is_some_and(|m| m.tab == Tab::Wheels);
    for control in top.wheels() {
        show(control, wheels);
    }
    show(top.tabs, model.is_some());
    show(top.undo, model.is_some());
    let errors = model.map_or(&[][..], |m| &m.errors);
    let status = if !errors.is_empty() {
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
        return;
    };
    let current = match model.tab {
        Tab::Wheels => 0,
        Tab::General => 1,
        Tab::Converter => 2,
    };
    if send(top.tabs, TCM_GETCURSEL, 0, 0) != current as isize {
        send(top.tabs, TCM_SETCURSEL, current as usize, 0);
    }
    if !wheels {
        return;
    }
    let config = model.config();
    let (names, ids) = wheel_rows(model);
    set_rows(top.wheel, &names, false);
    set_selected(
        top.wheel,
        ids.iter().position(|id| *id == model.wheel),
        false,
    );
    let wheel = editor::find_wheel(config, &model.wheel);
    set_text(top.name, wheel.map_or("", |w| &w.name));
    enable(top.add_set, config.sets.len() < editor::MAX_SETS);
    enable(top.remove, editor::can_remove_wheel(config, &model.wheel));
    set_text(top.exe, &state.exe);
    enable(
        top.add_app,
        editor::new_app_exe(config, &state.exe).is_some(),
    );
    let name_error = model.name_error();
    let (hint, kind) = match &name_error {
        Some(error) => (format!("Wheel name: {error}"), ERROR),
        None => ("Program name, for example notepad.exe".to_owned(), HINT),
    };
    // SAFETY: a static control keeps nothing of its own there.
    unsafe { SetWindowLongPtrW(top.exe_hint, GWLP_USERDATA, kind) };
    set_text(top.exe_hint, &hint);
    let slot = |i: usize| wheel.and_then(|w| w.slots.get(i)).and_then(Option::as_ref);
    let rows: Vec<String> = (0..8)
        .map(|i| {
            let label = slot(i).map_or("Empty", |s| &s.label);
            format!("{}. {label}", i + 1)
        })
        .collect();
    set_rows(top.list, &rows, true);
    set_selected(top.list, Some(model.slot), true);
    let moved = slot(model.slot)
        .map(|s| s.label.clone())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| format!("slot {}", model.slot + 1));
    set_text(top.up, &format!("Move {moved} up"));
    set_text(top.down, &format!("Move {moved} down"));
    enable(top.up, model.slot > 0);
    enable(top.down, model.slot < 7);
}

/// The preview of the selected wheel and the icons of its slots.
fn pictures(win: &Win, state: &State) {
    let Ok(mut art) = win.art.try_borrow_mut() else {
        return;
    };
    let art = &mut *art;
    art.icons.clear();
    art.preview = None;
    let Some(model) = state.model.as_ref().filter(|m| m.tab == Tab::Wheels) else {
        return;
    };
    if art.painter.is_none() {
        art.painter = Painter::new()
            .map_err(|e| tracing::warn!("no painter: {e}"))
            .ok();
    }
    let Some(painter) = &mut art.painter else {
        return;
    };
    let colours = if win.look.contrast {
        Colours::system()
    } else {
        Colours::slate()
    };
    let config = model.config();
    let side = u32::try_from(win.look.px(18)).unwrap_or(18);
    art.icons = (0..8)
        .map(|i| {
            let slot = editor::slot(config, &model.wheel, i)?;
            let (_, fore, bar) = win.look.row(i, i == model.slot);
            let ink = if win.look.contrast { fore } else { bar };
            // GDI keeps red low, `rgb` wants it high.
            let ink = ((ink.0 & 0xff) << 16) | (ink.0 & 0xff00) | ((ink.0 >> 16) & 0xff);
            painter.glyph(&slot.icon, side, crate::paint::rgb(ink)).ok()
        })
        .collect();
    let area = win.preview.get();
    let fit = (area.right - area.left).min(area.bottom - area.top);
    // The picture has a margin around the disc, which is cut off when it is shown.
    let size = u32::try_from(fit * 520 / 352).unwrap_or(0);
    if size > 0 {
        art.preview = draw_wheel(painter, config, model, size, &colours);
    }
}

fn draw_wheel(
    painter: &mut Painter,
    config: &Config,
    model: &Model,
    size: u32,
    colours: &Colours,
) -> Option<Surface> {
    let app = config.apps.iter().find(|a| a.set.id == model.wheel);
    let (context, set) = if config.text.id == model.wheel {
        (Context::Text, 0)
    } else if let Some(app) = app {
        (Context::App(&app.exe), 0)
    } else {
        let at = config.sets.iter().position(|s| s.id == model.wheel)?;
        (Context::Everyday, at)
    };
    let view = config_session(config, context, 0, Mode::Hotkey).model;
    painter
        .preview(view, set, Some(model.slot), size, colours)
        .map_err(|e| tracing::warn!("no preview: {e}"))
        .ok()
}

/// Puts a premultiplied picture on `dc`, `side` pixels of it starting `skip` pixels in.
fn blend(dc: HDC, picture: &Surface, x: i32, y: i32, side: i32, skip: i32) {
    let function = BLENDFUNCTION {
        BlendOp: 0, // AC_SRC_OVER
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1, // AC_SRC_ALPHA
    };
    // SAFETY: both DCs live through the call, and the source holds `skip + side` pixels.
    let _ = unsafe {
        AlphaBlend(
            dc, x, y, side, side, picture.dc, skip, skip, side, side, function,
        )
    };
}

/// The card behind the preview, and the preview.
fn paint_window(win: &Win) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: between BeginPaint and EndPaint of our own window.
    unsafe {
        let dc = BeginPaint(win.window, &mut paint);
        let area = win.preview.get();
        if area.right > area.left {
            FillRect(dc, &area, win.look.card_brush);
            if let Ok(art) = win.art.try_borrow()
                && let Some(picture) = &art.preview
            {
                let fit = (area.right - area.left).min(area.bottom - area.top);
                let skip = (picture.size as i32 - fit) / 2;
                let x = area.left + (area.right - area.left - fit) / 2;
                let y = area.top + (area.bottom - area.top - fit) / 2;
                blend(dc, picture, x, y, fit, skip);
            }
        }
        let _ = EndPaint(win.window, &paint);
    }
}

/// The wheel list's rows and the wheel of each.
fn wheel_rows(model: &Model) -> (Vec<String>, Vec<String>) {
    let config = model.config();
    let sets = config.sets.iter().map(|set| {
        let name = if set.name.is_empty() {
            "Untitled set"
        } else {
            &set.name
        };
        (name.to_owned(), set.id.clone())
    });
    let text = [("Selected text".to_owned(), config.text.id.clone())];
    let apps = config
        .apps
        .iter()
        .map(|app| (format!("App: {}", app.exe), app.set.id.clone()));
    sets.chain(text).chain(apps).unzip()
}

fn sync_form(win: &Win, state: &mut State, items: Vec<Item>) {
    let same = items.len() == state.controls.len()
        && items
            .iter()
            .zip(&state.controls)
            .all(|(item, control)| item.key() == control.key);
    if same {
        for (item, control) in items.iter().zip(&state.controls) {
            update(item, control);
        }
        state.form = items;
        return;
    }
    let look = &win.look;
    // SAFETY: a plain query.
    let focus = unsafe { GetFocus() };
    let had = state
        .controls
        .iter()
        .find(|c| c.window == focus)
        .map(|c| c.key);
    let selection = had.map(|_| send(focus, EM_GETSEL, 0, 0));
    let opened_confirm = items.iter().any(|i| i.key().2 == Some(Cmd::ResetNo))
        && !state.controls.iter().any(|c| c.key.2 == Some(Cmd::ResetNo));
    for control in state.controls.drain(..) {
        // SAFETY: our own controls.
        unsafe {
            let _ = DestroyWindow(control.window);
            if let Some(text) = control.text {
                let _ = DestroyWindow(text);
            }
        }
    }
    for (i, item) in items.iter().enumerate() {
        match create_control(look, state.top.panel, item, i) {
            Ok(control) => {
                update(item, &control);
                state.controls.push(control);
            }
            Err(e) => tracing::warn!("settings control failed: {e}"),
        }
    }
    state.form = items;
    let wanted = if opened_confirm {
        state
            .controls
            .iter()
            .find(|c| c.key.2 == Some(Cmd::ResetNo))
    } else {
        had.and_then(|key| state.controls.iter().find(|c| c.key == key))
    };
    if let Some(control) = wanted {
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(control.window)) };
        if let (Some(selection), 2) = (selection, control.key.0) {
            let (from, to) = (selection & 0xffff, (selection >> 16) & 0xffff);
            send(control.window, EM_SETSEL, from as usize, to);
        }
    } else if had.is_some() || opened_confirm {
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(state.top.tabs)) };
    }
}

fn create_control(look: &Look, panel: HWND, item: &Item, index: usize) -> Result<Control> {
    let id = ID_FORM + index;
    let mut text = None;
    let window = match item {
        Item::Heading(value) => {
            let window = label(look, panel, value, PLAIN, id)?;
            send(window, WM_SETFONT, look.fonts().heading.0 as usize, 1);
            window
        }
        Item::Label(value) => label(look, panel, value, PLAIN, id)?,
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
            } else if *field == Field::Shortcut {
                ES_ONE_LINE | ES_READONLY
            } else {
                ES_ONE_LINE
            };
            let window = edit(look, panel, style, id)?;
            if *limit > 0 {
                send(window, EM_SETLIMITTEXT, *limit, 0);
            }
            window
        }
        Item::Choice { .. } => combo(look, panel, id)?,
        Item::Check { text: value, .. } => {
            // The box keeps the text as its name; only the box itself is wide enough to see.
            let window = child(look, panel, w!("BUTTON"), value, TABSTOP | BS_CHECK, id, 0)?;
            look.dark(window, w!("DarkMode_Explorer"));
            let id = ID_CHECK_TEXT + index;
            let beside = child(
                look,
                panel,
                w!("STATIC"),
                value,
                SS_PLAIN | SS_NOTIFY,
                id,
                0,
            )?;
            text = Some(beside);
            window
        }
        Item::Button { text, .. } => button(look, panel, text, id)?,
    };
    Ok(Control {
        key: item.key(),
        window,
        text,
    })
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
        Item::Button { text, enabled, .. } => {
            set_text(window, text);
            enable(window, *enabled);
        }
    }
}

fn layout(win: &Win, state: &mut State) {
    let look = &win.look;
    let px = |v| look.px(v);
    let area = client(win.window);
    let (width, height) = (area.right, area.bottom);
    let top = &state.top;
    let margin = px(16);
    place(top.title, margin, px(12), px(170), px(32));
    send(
        top.tabs,
        TCM_SETITEMSIZE,
        0,
        (px(90) | (px(26) << 16)) as isize,
    );
    place(top.tabs, px(196), px(12), px(278), px(32));
    place(top.undo, width - margin - px(72), px(12), px(72), px(30));
    place(
        top.status,
        width - margin - px(72 + 12 + 160),
        px(17),
        px(160),
        px(22),
    );

    let mut y = px(52);
    let banner = text_of(top.banner);
    if !banner.is_empty() {
        let room = width - 2 * margin - px(100);
        let asking = state.asking;
        let room = if asking {
            width - 2 * margin - px(300)
        } else {
            room
        };
        let (_, h) = measure(win.window, look.fonts().body, &banner, room);
        let h = h.min(px(64));
        place(top.banner, margin, y + px(4), room, h);
        place(top.reload, width - margin - px(88), y, px(88), px(28));
        place(top.keep, width - margin - px(288), y, px(108), px(28));
        place(top.discard, width - margin - px(172), y, px(172), px(28));
        y += h.max(px(28)) + px(8);
    }

    let form_only = state.model.as_ref().is_some_and(|m| m.tab != Tab::Wheels);
    win.preview.set(RECT::default());
    let panel = if state.model.is_none() || form_only {
        RECT {
            left: margin,
            top: y + px(4),
            right: width - margin,
            bottom: height - margin,
        }
    } else {
        let row = y + px(4);
        place(top.wheel_label, margin, row + px(4), px(44), px(22));
        place(top.wheel, px(64), row, px(160), px(320));
        place(top.name_label, px(236), row + px(4), px(84), px(22));
        place(top.name, px(324), row + px(2), px(160), px(24));
        place(top.add_set, px(496), row, px(80), px(28));
        place(top.remove, px(584), row, px(120), px(28));
        let row = row + px(36);
        place(top.exe_label, margin, row + px(4), px(44), px(22));
        place(top.exe, px(64), row + px(2), px(160), px(24));
        place(top.add_app, px(236), row, px(124), px(28));
        place(
            top.exe_hint,
            px(372),
            row + px(4),
            width - margin - px(372),
            px(22),
        );

        let columns = row + px(40);
        // The list and the preview grow a little with the window.
        let side = (px(200) + (width - px(760)) / 5).clamp(px(200), px(280));
        place(top.list_label, margin, columns, 0, 0);
        let list = px(34) * 8 + px(4);
        place(top.list, margin, columns, side, list);
        place(top.up, margin, columns + list + px(6), side, px(28));
        place(top.down, margin, columns + list + px(38), side, px(28));
        win.preview.set(RECT {
            left: width - margin - side,
            top: columns,
            right: width - margin,
            bottom: height - margin,
        });
        RECT {
            left: margin + side + px(12),
            top: columns,
            right: width - margin - side - px(12),
            bottom: height - margin,
        }
    };
    let (w, h) = (panel.right - panel.left, panel.bottom - panel.top);
    place(top.panel, panel.left, panel.top, w, h);
    layout_form(win, state, w, h);
}

fn layout_form(win: &Win, state: &mut State, width: i32, visible: i32) {
    let look = &win.look;
    let px = |v| look.px(v);
    let pad = px(12);
    // The scroll bar's room is always kept, so that nothing jumps when it appears.
    let inner = width - 2 * pad - px(18);
    let fonts = look.fonts();
    let mut places: Vec<(HWND, i32, i32, i32, i32)> = Vec::new();
    let (mut x, mut y, mut row) = (pad, pad, 0);
    for (item, control) in state.form.iter().zip(&state.controls) {
        let window = control.window;
        if let Item::Button { text, .. } = item {
            let w = (measure(win.window, fonts.body, text, 0).0 + px(28))
                .max(px(72))
                .min(inner);
            if x > pad && x + w > pad + inner {
                x = pad;
                y += px(34);
            }
            places.push((window, x, y, w, px(28)));
            x += w + px(8);
            row = px(36);
            continue;
        }
        x = pad;
        y += std::mem::take(&mut row);
        match item {
            Item::Heading(value) => {
                let h = measure(win.window, fonts.heading, value, inner).1;
                y += if y > pad { px(8) } else { 0 };
                places.push((window, pad, y, inner, h));
                y += h + px(8);
            }
            Item::Label(_) => {
                places.push((window, pad, y, inner, px(20)));
                y += px(22);
            }
            Item::Hint(value) | Item::Error(value) => {
                let h = measure(win.window, fonts.body, value, inner).1;
                places.push((window, pad, y, inner, h));
                y += h + px(8);
            }
            Item::Edit { lines, .. } => {
                let (above, h) = if *lines > 1 {
                    (0, px(72))
                } else {
                    (px(2), px(24))
                };
                places.push((window, pad, y + above, inner, h));
                y += above + h + above + px(10);
            }
            Item::Choice { .. } => {
                // The height is that of the open list.
                places.push((window, pad, y, inner, px(320)));
                y += px(38);
            }
            Item::Check { .. } => {
                // Only as wide as the box and its focus frame: the text is beside it.
                places.push((window, pad, y, px(18), px(22)));
                if let Some(text) = control.text {
                    places.push((text, pad + px(26), y + px(1), inner - px(26), px(22)));
                }
                y += px(32);
            }
            Item::Button { .. } => {}
        }
    }
    state.height = y + row + pad;
    state.scroll = state.scroll.min(state.height - visible).max(0);
    scroll_bar(state.top.panel, state.height, visible, state.scroll);
    for (window, x, y, w, h) in places {
        place(window, x, y - state.scroll, w, h);
    }
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(state.top.panel), None, true) };
}

fn scroll_bar(panel: HWND, height: i32, visible: i32, at: i32) {
    use windows::Win32::UI::Controls::SetScrollInfo;
    use windows::Win32::UI::WindowsAndMessaging::{
        SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE,
    };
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

fn scroll_to(win: &Win, state: &mut State, at: i32) {
    let area = client(state.top.panel);
    let at = at.min(state.height - area.bottom).max(0);
    if at != state.scroll {
        state.scroll = at;
        let mut frame = RECT::default();
        // SAFETY: the out pointer is valid.
        let _ = unsafe { GetWindowRect(state.top.panel, &mut frame) };
        layout_form(
            win,
            state,
            frame.right - frame.left,
            frame.bottom - frame.top,
        );
    }
}

/// Scrolls the form so that the control that just got the keyboard can be seen.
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
    // SAFETY: plain query.
    if !unsafe { IsChild(state.top.panel, focus) }.as_bool() {
        return;
    }
    let mut frame = RECT::default();
    // SAFETY: the out pointers are valid. A rect is two points.
    unsafe {
        let _ = GetWindowRect(focus, &mut frame);
        let mut corner = [POINT {
            x: frame.left,
            y: frame.top,
        }];
        MapWindowPoints(None, Some(state.top.panel), &mut corner);
        let top = corner[0].y;
        // A combo box's rect is only its closed part.
        let bottom = top + frame.bottom - frame.top;
        let visible = client(state.top.panel).bottom;
        let pad = win.look.px(32);
        if top < 0 {
            scroll_to(win, state, state.scroll + top - pad);
        } else if bottom > visible {
            scroll_to(
                win,
                state,
                state.scroll + bottom - visible + pad.min(visible / 4),
            );
        }
    }
}

fn held(key: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetKeyState(key) < 0 }
}

/// Ctrl, Alt, Shift, Windows.
fn modifiers() -> [bool; 4] {
    [held(0x11), held(0x12), held(0x10), held(0x5b) || held(0x5c)]
}

fn class_of(window: HWND) -> String {
    let mut class = [0u16; 16];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)])
}

/// Whether it is an edit of several lines.
fn paragraph(window: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
    // SAFETY: a plain query.
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) };
    // ES_MULTILINE
    class_of(window) == "Edit" && style & 0x4 != 0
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
    let [ctrl, alt, shift, windows] = modifiers();
    let recording = win.state.try_borrow().is_ok_and(|state| {
        state
            .controls
            .iter()
            .any(|c| c.key.1 == Some(Field::Shortcut) && c.window == message.hwnd)
    });
    if recording {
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
            chord(win, [ctrl, alt, shift, windows], &code);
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

/// The mouse wheel scrolls the form, and never changes a closed combo box in passing.
fn wheel(win: &Win, message: &MSG) -> bool {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return false;
    };
    let state = &mut *state;
    let mut frame = RECT::default();
    // SAFETY: the out pointer is valid.
    let _ = unsafe { GetWindowRect(state.top.panel, &mut frame) };
    let x = i32::from((message.lParam.0 & 0xffff) as u16 as i16);
    let y = i32::from(((message.lParam.0 >> 16) & 0xffff) as u16 as i16);
    let over = x >= frame.left && x < frame.right && y >= frame.top && y < frame.bottom;
    let class = class_of(message.hwnd);
    let dropped = class == "ComboBox" && send(message.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0;
    // An open list and a list of its own scroll themselves.
    if !over || dropped || class == "ComboLBox" {
        return false;
    }
    let turned = i32::from(((message.wParam.0 >> 16) & 0xffff) as u16 as i16);
    let by = turned * win.look.px(60) / 120;
    scroll_to(win, state, state.scroll - by);
    true
}

/// A shortcut pressed in its field.
fn chord(win: &Win, mods: [bool; 4], code: &str) {
    if mods == [true, false, false, false] && code == "KeyZ" {
        // Left to Undo, as everywhere.
        return undo(win);
    }
    edit_model(win, |model| form::record_shortcut(model, mods, code));
}

fn undo(win: &Win) {
    edit_model(win, |model| {
        model.editor.undo();
    });
}

/// Runs `change` on the model, saves later if the config changed, and redraws.
fn edit_model(win: &Win, change: impl FnOnce(&mut Model)) {
    {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        let state = &mut *state;
        let Some(model) = &mut state.model else {
            return;
        };
        let before = model.config().clone();
        change(model);
        model.settle();
        if *model.config() != before {
            if validate(model.config()).is_ok() {
                state.valid = Some(model.config().clone());
            }
            schedule(win, state);
        }
    }
    post(win.window, APP_REFRESH, 0, 0);
}

/// Whether this tells of a row that was chosen, not only passed over in an open list.
fn chosen(code: u32, control: HWND) -> bool {
    code == CBN_SELENDOK || (code == CBN_SELCHANGE && send(control, CB_GETDROPPEDSTATE, 0, 0) == 0)
}

fn command(win: &Win, id: usize, code: u32, control: HWND) {
    // A list left without a choice goes back to the value it had.
    if code == CBN_SELENDCANCEL && class_of(control) == "ComboBox" {
        return post(win.window, APP_REFRESH, 0, 0);
    }
    match (id, code) {
        (ID_ENTER, CLICKED) => return enter(win),
        (ID_KEEP, CLICKED) => return keep_editing(win),
        (ID_DISCARD, CLICKED) => {
            // SAFETY: our own window.
            let _ = unsafe { DestroyWindow(win.window) };
            return;
        }
        (ID_ESCAPE, CLICKED) => {
            if win.state.try_borrow().is_ok_and(|state| state.asking) {
                return keep_editing(win);
            }
            // Posted, not called: this may run with the key still in hand. Closing writes what
            // waits to be saved, and asks about what cannot be.
            return post(win.window, WM_CLOSE, 0, 0);
        }
        (ID_UNDO, CLICKED) => return undo(win),
        (ID_RELOAD, CLICKED) => {
            load(win);
            return post(win.window, APP_REFRESH, 0, 0);
        }
        (ID_EXE, EN_CHANGE) => {
            if let Ok(mut state) = win.state.try_borrow_mut() {
                state.exe = text_of(control);
            } else {
                return;
            }
            return post(win.window, APP_REFRESH, 0, 0);
        }
        (ID_ADD_APP, CLICKED) => return add_app(win),
        (ID_NAME, EN_CHANGE) => {
            let name = text_of(control);
            return edit_model(win, |model| {
                let wheel = model.wheel.clone();
                let tag = format!("wheel-name:{wheel}");
                model
                    .editor
                    .apply(Some(&tag), |c| editor::rename_wheel(c, &wheel, &name));
            });
        }
        (ID_ADD_SET, CLICKED) => {
            return edit_model(win, |model| {
                let mut added = None;
                model.editor.apply(None, |c| added = editor::add_set(c));
                if let Some(id) = added {
                    model.wheel = id;
                }
            });
        }
        (ID_REMOVE, CLICKED) => {
            return edit_model(win, |model| {
                let wheel = model.wheel.clone();
                model
                    .editor
                    .apply(None, |c| editor::remove_wheel(c, &wheel));
            });
        }
        (ID_WHEEL, _) if chosen(code, control) => {
            let index = send(control, CB_GETCURSEL, 0, 0);
            return edit_model(win, |model| {
                let ids = wheel_rows(model).1;
                if let Some(id) = usize::try_from(index).ok().and_then(|i| ids.get(i)) {
                    model.wheel.clone_from(id);
                }
            });
        }
        (ID_LIST, LBN_SELCHANGE) => {
            let index = send(control, LB_GETCURSEL, 0, 0);
            return edit_model(win, |model| {
                if let Ok(index) = usize::try_from(index) {
                    model.slot = index;
                }
            });
        }
        (ID_UP | ID_DOWN, CLICKED) => {
            return edit_model(win, |model| {
                let from = model.slot;
                let to = if id == ID_UP {
                    from.checked_sub(1)
                } else {
                    Some(from + 1).filter(|to| *to < 8)
                };
                if let Some(to) = to {
                    move_slot(model, from, to);
                }
            });
        }
        _ => {}
    }
    if id >= ID_CHECK_TEXT {
        // A click on the text of a check box clicks the box.
        let target = win
            .state
            .try_borrow()
            .ok()
            .and_then(|state| state.controls.get(id - ID_CHECK_TEXT).map(|c| c.window));
        if let Some(target) = target {
            send(target, BM_CLICK, 0, 0);
        }
    } else if id >= ID_FORM {
        form_command(win, id - ID_FORM, code, control);
    }
}

/// Swaps two slots; the selection stays on the slot it was on.
fn move_slot(model: &mut Model, from: usize, to: usize) {
    let wheel = model.wheel.clone();
    model
        .editor
        .apply(None, |c| editor::move_slot(c, &wheel, from, to));
    if model.slot == from {
        model.slot = to;
    } else if model.slot == to {
        model.slot = from;
    }
}

fn form_command(win: &Win, index: usize, code: u32, control: HWND) {
    let key = win
        .state
        .try_borrow()
        .ok()
        .and_then(|state| state.controls.get(index).map(|c| c.key));
    match key {
        Some((2, Some(field), _)) if code == EN_CHANGE && field != Field::Shortcut => {
            let text = text_of(control).replace("\r\n", "\n");
            edit_model(win, |m| form::change(m, field, Value::Text(text)));
        }
        Some((3, Some(field), _)) if chosen(code, control) => {
            if let Ok(i) = usize::try_from(send(control, CB_GETCURSEL, 0, 0)) {
                edit_model(win, |m| form::change(m, field, Value::Index(i)));
            }
        }
        Some((4, Some(Field::Autostart), _)) if code == CLICKED => {
            let on = send(control, BM_GETCHECK, 0, 0) == 1;
            let result = win.app.set_autostart(on);
            edit_model(win, |m| match result {
                Ok(()) => {
                    m.autostart = on;
                    m.autostart_error = None;
                }
                Err(e) => m.autostart_error = Some(e),
            });
        }
        Some((4, Some(field @ Field::Convert(_)), _)) if code == CLICKED => {
            let on = usize::from(send(control, BM_GETCHECK, 0, 0) == 1);
            edit_model(win, |m| form::change(m, field, Value::Index(on)));
        }
        Some((5, _, Some(cmd))) if code == CLICKED => press(win, cmd),
        _ => {}
    }
}

fn press(win: &Win, cmd: Cmd) {
    match cmd {
        Cmd::Retry => {
            load(win);
            post(win.window, APP_REFRESH, 0, 0);
        }
        Cmd::Reset => edit_model(win, |m| m.confirm_reset = true),
        Cmd::ResetNo => edit_model(win, |m| m.confirm_reset = false),
        Cmd::ResetYes => edit_model(win, |m| {
            m.confirm_reset = false;
            m.editor
                .apply(None, |c| *c = whirl_core::defaults::defaults());
        }),
        _ => {
            if after_move(cmd).is_some()
                && let Ok(mut state) = win.state.try_borrow_mut()
            {
                state.refocus = Some(cmd);
            }
            edit_model(win, |m| form::command(m, cmd));
        }
    }
}

/// Enter in the app field adds the wheel; on a button it presses it.
fn enter(win: &Win) {
    // SAFETY: a plain query.
    let focus = unsafe { GetFocus() };
    let exe = win
        .state
        .try_borrow()
        .is_ok_and(|state| state.top.exe == focus);
    if exe {
        return add_app(win);
    }
    if class_of(focus) == "Button" {
        send(focus, BM_CLICK, 0, 0);
    }
}

fn add_app(win: &Win) {
    let Ok(typed) = win.state.try_borrow().map(|state| state.exe.clone()) else {
        return;
    };
    let mut added = false;
    edit_model(win, |model| {
        let mut id = None;
        model
            .editor
            .apply(None, |c| id = editor::add_app_wheel(c, &typed));
        if let Some(id) = id {
            model.wheel = id;
            added = true;
        }
    });
    if added && let Ok(mut state) = win.state.try_borrow_mut() {
        state.exe.clear();
    }
}

fn notify(win: &Win, header: &NMHDR) {
    if header.idFrom == ID_TABS && header.code == TCN_SELCHANGE {
        let index = send(header.hwndFrom, TCM_GETCURSEL, 0, 0);
        edit_model(win, |model| {
            model.tab = match index {
                1 => Tab::General,
                2 => Tab::Converter,
                _ => Tab::Wheels,
            };
            model.confirm_reset = false;
        });
        if let Ok(mut state) = win.state.try_borrow_mut() {
            state.scroll = 0;
        }
    }
}

fn draw_row(win: &Win, item: &DRAWITEMSTRUCT) {
    let Ok(index) = usize::try_from(item.itemID as i32) else {
        return;
    };
    let selected = item.itemState.0 & 0x1 != 0;
    let focused = item.itemState.0 & 0x10 != 0;
    let text = item_text(item.hwndItem, index, LB_GETTEXTLEN, LB_GETTEXT);
    let (back, fore, bar) = win.look.row(index, selected);
    let px = |v| win.look.px(v);
    let dc = item.hDC;
    let mut rect = item.rcItem;
    // SAFETY: GDI calls on the DC we were given; the brushes are deleted here.
    unsafe {
        FillRect(dc, &rect, win.look.card_brush);
        rect.top += px(1);
        rect.bottom -= px(1);
        let brush = CreateSolidBrush(back);
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(brush.into());
        let brush = CreateSolidBrush(bar);
        let strip = RECT {
            right: rect.left + px(4),
            ..rect
        };
        FillRect(dc, &strip, brush);
        let _ = DeleteObject(brush.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, fore);
        let old = SelectObject(dc, win.look.fonts().body.into());
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let icon = win.art.try_borrow().ok().and_then(|art| {
            let icon = art.icons.get(index)?.as_ref()?;
            let side = icon.size as i32;
            let y = rect.top + (rect.bottom - rect.top - side) / 2;
            blend(dc, icon, rect.left + px(12), y, side, 0);
            Some(side)
        });
        let mut inside = RECT {
            left: rect.left + px(if icon.is_some() { 38 } else { 14 }),
            ..rect
        };
        let flags: DRAW_TEXT_FORMAT = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        DrawTextW(dc, &mut wide, &mut inside, flags);
        SelectObject(dc, old);
        if focused {
            let _ = DrawFocusRect(dc, &rect);
        }
    }
}

/// The box of a check box at the window's own scale: Windows draws it at the monitor's.
fn draw_check(win: &Win, draw: &NMCUSTOMDRAW) -> bool {
    // Only a check box, and before anything of it is drawn.
    let style = send_style(draw.hdr.hwndFrom);
    if draw.dwDrawStage != CDDS_PREPAINT
        || class_of(draw.hdr.hwndFrom) != "Button"
        || style & 0xf != BS_CHECK as isize
    {
        return false;
    }
    let look = &win.look;
    let (dc, area) = (draw.hdc, draw.rc);
    let side = look.px(15);
    let top = area.top + (area.bottom - area.top - side) / 2;
    let square = RECT {
        left: area.left + look.px(1),
        top,
        right: area.left + look.px(1) + side,
        bottom: top + side,
    };
    let on = send(draw.hdr.hwndFrom, BM_GETCHECK, 0, 0) == 1;
    // SAFETY: GDI calls on the DC we were given; what is made here is deleted here.
    unsafe {
        FillRect(dc, &area, look.card_brush);
        if on {
            // Blue, as 0x00bbggrr.
            let fill = CreateSolidBrush(COLORREF(0x00ff_cd60));
            FillRect(dc, &square, fill);
            let _ = DeleteObject(fill.into());
            let pen = CreatePen(PS_SOLID, look.px(2), look.background);
            let old = SelectObject(dc, pen.into());
            let at = |x: i32, y: i32| (square.left + side * x / 15, square.top + side * y / 15);
            let (x, y) = at(3, 7);
            let _ = MoveToEx(dc, x, y, None);
            for (x, y) in [at(6, 10), at(12, 4)] {
                let _ = LineTo(dc, x, y);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(pen.into());
        } else {
            let edge = CreateSolidBrush(look.hint);
            FrameRect(dc, &square, edge);
            let _ = DeleteObject(edge.into());
        }
        if draw.uItemState.0 & CDIS_FOCUS.0 != 0 {
            SetTextColor(dc, look.text);
            SetBkColor(dc, look.card);
            let _ = DrawFocusRect(dc, &area);
        }
    }
    true
}

fn send_style(window: HWND) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
    // SAFETY: a plain query.
    unsafe { GetWindowLongPtrW(window, GWL_STYLE) }
}

/// The colours of the controls, for the form and the window alike.
fn colours(win: &Win, parent: HWND, message: u32, dc: HDC, control: HWND) -> LRESULT {
    let look = &win.look;
    let in_form = parent != win.window;
    let mut class = [0u16; 16];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetClassNameW(control, &mut class) };
    let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]);
    // A read-only edit asks as if it were text.
    let field = message == WM_CTLCOLOREDIT || message == WM_CTLCOLORLISTBOX || class == "Edit";
    let card = field || in_form;
    let text = if class == "Static" {
        // SAFETY: statics keep their kind there.
        match unsafe { GetWindowLongPtrW(control, GWLP_USERDATA) } {
            HINT => look.hint,
            ERROR => look.error,
            _ => look.text,
        }
    } else {
        look.text
    };
    // SAFETY: GDI calls on the DC we were given.
    unsafe {
        SetTextColor(dc, text);
        SetBkColor(dc, if card { look.card } else { look.background });
    }
    let brush = if card {
        look.card_brush
    } else {
        look.background_brush
    };
    LRESULT(brush.0 as isize)
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A panic must not cross into Windows. It closes the settings and nothing else.
    std::panic::catch_unwind(|| handle(window, message, wparam, lparam)).unwrap_or_else(|_| {
        tracing::warn!("settings window failed");
        // SAFETY: the window at the top of this one, on its own thread.
        let _ = unsafe { DestroyWindow(GetAncestor(window, GA_ROOT)) };
        LRESULT(0)
    })
}

fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the default for what is not handled.
    let default = || unsafe { DefWindowProcW(window, message, wparam, lparam) };
    // SAFETY: a plain query. The form is a child of the window and hands its messages up.
    let parent = unsafe { GetParent(window) }.unwrap_or_default();
    let is_form = !parent.is_invalid();
    let Some(win) = win(if is_form { parent } else { window }) else {
        return default();
    };
    match message {
        WM_COMMAND => {
            command(
                win,
                wparam.0 & 0xffff,
                ((wparam.0 >> 16) & 0xffff) as u32,
                HWND(lparam.0 as *mut c_void),
            );
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN
            if !win.look.contrast =>
        {
            colours(
                win,
                window,
                message,
                HDC(wparam.0 as *mut c_void),
                HWND(lparam.0 as *mut c_void),
            )
        }
        WM_ERASEBKGND => {
            let brush = if is_form {
                win.look.card_brush
            } else {
                win.look.background_brush
            };
            // SAFETY: the DC comes with the message.
            unsafe { FillRect(HDC(wparam.0 as *mut c_void), &client(window), brush) };
            LRESULT(1)
        }
        WM_VSCROLL if is_form => {
            vertical(win, (wparam.0 & 0xffff) as u32);
            LRESULT(0)
        }
        // A multi-line field sends this to its parent on Escape, which would destroy the form.
        WM_CLOSE if is_form => LRESULT(0),
        WM_NOTIFY if is_form && !win.look.contrast => {
            // SAFETY: the pointer of this message is its header, and for custom draw the rest.
            let drawn = unsafe {
                (lparam.0 as *const NMHDR)
                    .as_ref()
                    .is_some_and(|header| header.code == NM_CUSTOMDRAW)
                    && (lparam.0 as *const NMCUSTOMDRAW)
                        .as_ref()
                        .is_some_and(|draw| draw_check(win, draw))
            };
            // CDRF_SKIPDEFAULT
            if drawn { LRESULT(4) } else { default() }
        }
        _ if is_form => default(),
        WM_PAINT => {
            paint_window(win);
            LRESULT(0)
        }
        WM_DRAWITEM => {
            // SAFETY: the pointer of this message is the item to draw.
            if let Some(item) = unsafe { (lparam.0 as *const DRAWITEMSTRUCT).as_ref() } {
                draw_row(win, item);
            }
            LRESULT(1)
        }
        WM_NOTIFY => {
            // SAFETY: the pointer of this message is its header.
            if let Some(header) = unsafe { (lparam.0 as *const NMHDR).as_ref() } {
                notify(win, header);
            }
            LRESULT(0)
        }
        // WM_ACTIVATE. The default gives the keyboard to the window, not to where it was.
        0x6 => {
            // SAFETY: our own windows.
            unsafe {
                if wparam.0 & 0xffff == 0 {
                    let focus = GetFocus();
                    if IsChild(window, focus).as_bool() {
                        win.last.set(focus);
                    }
                } else if IsChild(window, win.last.get()).as_bool() {
                    let _ = SetFocus(Some(win.last.get()));
                } else {
                    return default();
                }
            }
            LRESULT(0)
        }
        #[cfg(test)]
        APP_PANIC => panic!("asked to by a test"),
        #[cfg(test)]
        APP_BLUR => {
            // SAFETY: our own window.
            let _ = unsafe { SetFocus(Some(window)) };
            LRESULT(0)
        }
        WM_GETDLGCODE => default(),
        WM_GETMINMAXINFO => {
            let (w, h) = outer_size(760, 520, win.look.dpi());
            // SAFETY: the pointer of this message is the struct to fill.
            if let Some(info) = unsafe { (lparam.0 as *mut MINMAXINFO).as_mut() } {
                info.ptMinTrackSize = POINT { x: w, y: h };
                // A scaled minimum can be larger than a small screen.
                info.ptMaxTrackSize = POINT {
                    x: info.ptMaxTrackSize.x.max(w * 2),
                    y: info.ptMaxTrackSize.y.max(h * 2),
                };
            }
            LRESULT(0)
        }
        WM_SIZE | APP_REFRESH => {
            refresh(win);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            rescale(win, (wparam.0 & 0xffff) as u32);
            // SAFETY: the pointer of this message is the suggested place.
            if let Some(rect) = unsafe { (lparam.0 as *const RECT).as_ref() } {
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        window,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
            }
            post(window, APP_REFRESH, 0, 0);
            LRESULT(0)
        }
        WM_TIMER => {
            flush(win);
            refresh(win);
            LRESULT(0)
        }
        APP_WORK => {
            work(win);
            refresh(win);
            LRESULT(0)
        }
        APP_DRAG => {
            let (from, to) = (wparam.0, lparam.0 as usize);
            edit_model(win, |model| move_slot(model, from, to));
            LRESULT(0)
        }
        #[cfg(test)]
        APP_CHORD => {
            let mods = [1, 2, 4, 8].map(|bit| wparam.0 & bit != 0);
            if let Some(code) = editor::key_code(lparam.0 as u8, false) {
                chord(win, mods, &code);
            }
            LRESULT(0)
        }
        APP_SHOW => {
            // SAFETY: our own window.
            unsafe {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            }
            // What is unsaved must not be replaced by the file.
            let clean = win.state.try_borrow().is_ok_and(|state| {
                !state.pending && state.model.as_ref().is_none_or(|m| m.errors.is_empty())
            });
            if clean {
                load(win);
                refresh(win);
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            save_what_is_valid(win);
            LRESULT(1)
        }
        WM_CLOSE => {
            close_window(win);
            LRESULT(0)
        }
        WM_DESTROY => {
            stop_timer(win);
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // SAFETY: the pointer came from `Box::into_raw`; it is cleared before it is freed,
            // and nothing uses `win` after this.
            unsafe {
                let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Win;
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Box::from_raw(pointer));
            }
            default()
        }
        _ => default(),
    }
}

fn vertical(win: &Win, code: u32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetScrollInfo, SB_VERT, SCROLLINFO, SIF_TRACKPOS,
    };
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    let page = client(state.top.panel).bottom;
    let line = win.look.px(40);
    let at = match code {
        0 => state.scroll - line,
        1 => state.scroll + line,
        2 => state.scroll - page,
        3 => state.scroll + page,
        5 => {
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..Default::default()
            };
            // SAFETY: the struct says its size.
            let _ = unsafe { GetScrollInfo(state.top.panel, SB_VERT, &mut info) };
            info.nTrackPos
        }
        _ => return,
    };
    scroll_to(win, state, at);
}

fn work(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    while let Ok(done) = state.receive.try_recv() {
        if let Some(model) = &mut state.model {
            match done {
                Work::Apps(apps) => model.apps = apps,
                Work::Options(options) => model.options = Some(options),
            }
        }
    }
}

/// The window moved to a monitor with another scale.
fn rescale(win: &Win, dpi: u32) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    let old = win.look.rescale(dpi);
    let body = win.look.fonts().body.0 as usize;
    for window in state.top.all() {
        send(window, WM_SETFONT, body, 1);
    }
    send(
        state.top.title,
        WM_SETFONT,
        win.look.fonts().title.0 as usize,
        1,
    );
    send(
        state.top.list,
        LB_SETITEMHEIGHT,
        0,
        win.look.px(34) as isize,
    );
    // The form is made again with the new fonts.
    for control in state.controls.drain(..) {
        // SAFETY: our own controls.
        unsafe {
            let _ = DestroyWindow(control.window);
            if let Some(text) = control.text {
                let _ = DestroyWindow(text);
            }
        }
    }
    Look::discard(old);
}

/// Whether a control is on screen as far as its window knows.
#[cfg(test)]
pub fn reachable(window: HWND) -> bool {
    // SAFETY: plain queries.
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window).as_bool()
            && IsWindowEnabled(window).as_bool()
            && GetWindowLongPtrW(window, windows::Win32::UI::WindowsAndMessaging::GWL_STYLE)
                & TABSTOP as isize
                != 0
    }
}
