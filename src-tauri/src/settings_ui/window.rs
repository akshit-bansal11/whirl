//! The window itself: its controls, their layout and their messages.
//!
//! The state is behind a `RefCell`. A message that arrives while it is borrowed comes from the
//! code that is changing the controls, so leaving it out is what stops the loop.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};

use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::editor::{self, Spot};
use whirl_core::picture_icon::What;
use whirl_core::store::CHANGED;
use whirl_core::validate::validate;
use whirl_core::wheel_state::State as Wheel;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawFocusRect, EndPaint, FillRect, FrameRect, HDC, InvalidateRect,
    LineTo, MapWindowPoints, MoveToEx, PAINTSTRUCT, PS_SOLID, SRCCOPY, SelectObject, SetBkColor,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::UI::Controls::{
    CDDS_PREPAINT, CDIS_FOCUS, CDIS_HOT, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GA_ROOT, GWLP_USERDATA,
    GetAncestor, GetCursorPos, GetLastActivePopup, GetNextDlgTabItem, GetParent, GetWindowLongPtrW,
    GetWindowRect, HICON, HWND_TOPMOST, IDC_ARROW, IMAGE_ICON, IsChild, IsIconic, IsWindow,
    KillTimer, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO, MSG,
    PostQuitMessage, RegisterClassExW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SYSTEM_METRICS_INDEX, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_QUERYENDSESSION, WM_SIZE,
    WM_SYSKEYDOWN, WM_TIMER, WM_VSCROLL, WNDCLASSEXW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::Shared;
use super::addons_page::Addons;
use super::canvas;
use super::controls::*;
use super::form::{self, Cmd, Field, Item, ItemKey, Model, Page, Tile, Value};
use super::look::Look;
use super::{grid, pages, slide, system};
use whirl_app::settings_ui::wheel::{self, Target};
use crate::paint::{Colours, Frame, Painter, Surface};
use crate::settings::{self, App, AppChoice, Seen};

mod commands;
mod drag;
mod draw;
pub(super) mod faces;
mod save;
mod view;

pub use commands::{before_dialog, follow_focus};
#[cfg(test)]
use commands::{chord, recorder};
use commands::{command, run};
use drag::{cancel_drag, drag_move, dropped, forget, import, import_file, point_of, release, rest};
pub use drag::{press_canvas, press_tile};
use draw::{animate, colours, custom_draw, draw_wheel_again};
pub use draw::{paint_canvas, paint_grid, scaled};

use save::{
    close_dialog, close_window, flush, keep_editing, load, pump, save_what_is_valid, schedule,
    start_timer, stop_download, stop_timer, work,
};
use view::refresh;

// Messages of our own, from WM_APP.
pub const APP_SHOW: u32 = 0x8001;
const APP_REFRESH: u32 = 0x8002;
const APP_WORK: u32 = 0x8003;
/// A step dragged from one place in its list to another.
pub const APP_STEP: u32 = 0x8004;
/// A chord for a recorder field, as if it had been pressed: the tests cannot hold keys down.
#[cfg(test)]
pub const APP_CHORD: u32 = 0x8005;
/// Takes the keyboard off the controls, as Windows does to a window in the background.
#[cfg(test)]
pub const APP_BLUR: u32 = 0x8006;
/// Makes the window's code fail.
#[cfg(test)]
pub const APP_PANIC: u32 = 0x8007;
/// A key on the wheel, and whether Ctrl is held.
pub const APP_PRESS: u32 = 0x8008;
/// An icon picked in a grid.
pub const APP_GRID: u32 = 0x8009;
/// Things dropped on the window.
pub const APP_DROP: u32 = 0x800a;
pub const APP_FORGET: u32 = 0x800b;
/// A field lost the keyboard.
const APP_LEFT: u32 = 0x800c;
/// Show the Add-ons page.
pub const APP_ADDONS: u32 = 0x800d;
/// Closes without saving: asked for by a button, whose own code still runs when it asks.
const APP_DISCARD: u32 = 0x800e;

// Control ids. 1 and 2 are what Enter and Escape send.
const ID_ENTER: usize = 1;
const ID_ESCAPE: usize = 2;
const ID_UNDO: usize = 101;
const ID_RELOAD: usize = 102;
const ID_CANVAS: usize = 103;
const ID_KEEP: usize = 113;
const ID_DISCARD: usize = 114;
const ID_NAV: usize = 120;
const ID_TRAY: usize = 121;
const ID_PANEL: usize = 122;

const AUTOSAVE_MS: u32 = 400;
const TIMER: usize = 1;
/// A drag resting on a submenu opens it.
const REST_TIMER: usize = 2;
const REST_MS: u32 = 350;
const ANIMATION_TIMER: usize = 3;
/// Closes the dialog that is open, so that the window can follow it.
const DIALOG_TIMER: usize = 4;
const ANIMATION_MS: f32 = 150.0;

const OVERLAPPED: u32 = 0x00cf_0000;
const POPUP: u32 = 0x8000_0000;
const BORDER: u32 = 0x0080_0000;
const SS_CENTER: u32 = 0x1;
const SS_RIGHT: u32 = 0x2;
/// How far the pointer goes before a press is a drag, in logical units.
const SLOP: i32 = 6;

// Notifications.
const EN_CHANGE: u32 = 0x300;
const CBN_SELCHANGE: u32 = 1;
const CBN_SELENDOK: u32 = 9;
const CBN_SELENDCANCEL: u32 = 10;
const LBN_SELCHANGE: u32 = 1;
const CLICKED: u32 = 0;

/// Results of the threads that do the slow things.
enum Work {
    Apps(Vec<AppChoice>),
    Options(std::result::Result<Vec<Setting>, String>),
    Icon(What, String, std::result::Result<String, String>),
    /// An own icon was made, or not, for this item.
    Imported(ItemKey, std::result::Result<String, String>),
    /// Bytes so far and in all of the download.
    Progress(u64, u64),
    Downloaded(std::result::Result<(), String>),
}

/// The download that runs.
struct Download {
    thread: std::thread::JoinHandle<()>,
    cancelled: Arc<AtomicBool>,
}

struct Top {
    title: HWND,
    status: HWND,
    undo: HWND,
    banner: HWND,
    reload: HWND,
    keep: HWND,
    discard: HWND,
    canvas_label: HWND,
    canvas: HWND,
    hint: HWND,
}

impl Top {
    fn all(&self) -> [HWND; 10] {
        [
            self.title,
            self.status,
            self.undo,
            self.banner,
            self.reload,
            self.keep,
            self.discard,
            self.canvas_label,
            self.canvas,
            self.hint,
        ]
    }
}

struct State {
    top: Top,
    nav: Column,
    tray: Column,
    panel: Column,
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
    focused: HWND,
    download: Option<Download>,
    send: mpsc::Sender<Work>,
    receive: mpsc::Receiver<Work>,
}

/// What is drawn with Direct2D, as the wheel draws it.
#[derive(Default)]
struct Art {
    painter: Option<Painter>,
    /// The wheel on screen, and what it was drawn from.
    wheel: Option<(Wheel, Surface)>,
    /// Where each item came from, while they slide to their places.
    slide: slide::Shift,
    /// A ring is on its way out of its slot.
    opening: bool,
    since: Option<std::time::Instant>,
}

/// What a drag carries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Carried {
    Item(Spot),
    New(Tile),
}

/// The button held down on something that can be dragged.
#[derive(Clone, Copy)]
struct Drag {
    what: Carried,
    from: POINT,
    /// The pointer has gone far enough for it to be a drag.
    moving: bool,
    over: Option<Target>,
    ghost: HWND,
}

struct Win {
    app: Arc<dyn App>,
    window: HWND,
    panel: HWND,
    look: Look,
    shared: Arc<Shared>,
    /// The control that had the keyboard when another window took over.
    last: Cell<HWND>,
    state: RefCell<State>,
    art: RefCell<Art>,
    drag: Cell<Option<Drag>>,
    /// A dialog of ours is open.
    modal: Cell<bool>,
    /// A close that waits for the dialog to be gone.
    closing: Cell<bool>,
    /// A new DPI that waits for the dialog to be gone, or 0.
    waiting_dpi: Cell<u32>,
}

fn win<'a>(window: HWND) -> Option<&'a Win> {
    // SAFETY: the pointer is set by `create`, cleared before it is freed, and only this thread
    // uses it.
    unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Win).as_ref() }
}

/// The same, kept alive: a dialog runs messages of its own, and the window can be destroyed
/// while one is open.
fn held(window: HWND) -> Option<Rc<Win>> {
    // SAFETY: as in `win`; the pointer came from `Rc::into_raw`, and the count is raised for the
    // copy that is made of it.
    unsafe {
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Win;
        (!pointer.is_null()).then(|| {
            Rc::increment_strong_count(pointer);
            Rc::from_raw(pointer)
        })
    }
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

/// WM_SETICON with ICON_SMALL and ICON_BIG.
const ICONS: [(usize, SYSTEM_METRICS_INDEX, SYSTEM_METRICS_INDEX); 2] =
    [(0, SM_CXSMICON, SM_CYSMICON), (1, SM_CXICON, SM_CYICON)];
const WM_SETICON: u32 = 0x80;

/// Gives the title bar and the task switcher the program's icon, resource 1, at this scale.
fn set_icons(window: HWND, dpi: u32) {
    for (which, width, height) in ICONS {
        // SAFETY: plain calls; the handle is destroyed once another replaces it, or at the end.
        let loaded = unsafe {
            GetModuleHandleW(None).ok().and_then(|module| {
                LoadImageW(
                    Some(module.into()),
                    PCWSTR(std::ptr::without_provenance(1)),
                    IMAGE_ICON,
                    GetSystemMetricsForDpi(width, dpi),
                    GetSystemMetricsForDpi(height, dpi),
                    LR_DEFAULTCOLOR,
                )
                .ok()
            })
        };
        if let Some(icon) = loaded {
            discard_icon(send(window, WM_SETICON, which, icon.0 as isize));
        }
    }
}

fn drop_icons(window: HWND) {
    for (which, _, _) in ICONS {
        discard_icon(send(window, WM_SETICON, which, 0));
    }
}

fn discard_icon(old: isize) {
    if old != 0 {
        // SAFETY: an icon `set_icons` loaded, which the window no longer holds.
        let _ = unsafe { DestroyIcon(HICON(old as *mut c_void)) };
    }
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
    let (send, receive) = mpsc::channel();
    let state = match build(&look, window) {
        Ok((top, nav, tray, panel)) => State {
            top,
            nav,
            tray,
            panel,
            model: None,
            load_error: String::new(),
            seen: None,
            problem: None,
            pending: false,
            valid: None,
            asking: false,
            said: String::new(),
            saved: false,
            focused: HWND::default(),
            download: None,
            send,
            receive,
        },
        Err(e) => {
            // SAFETY: our window, not yet shown.
            let _ = unsafe { DestroyWindow(window) };
            return Err(e);
        }
    };
    let data = Rc::new(Win {
        app,
        window,
        panel: state.panel.panel,
        look,
        shared,
        last: Cell::default(),
        state: RefCell::new(state),
        art: RefCell::default(),
        drag: Cell::new(None),
        modal: Cell::new(false),
        closing: Cell::new(false),
        waiting_dpi: Cell::new(0),
    });
    let pointer = Rc::into_raw(data);
    // SAFETY: freed at WM_NCDESTROY.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, pointer as isize) };
    let Some(win) = win(window) else {
        return Ok(window);
    };
    win.look.frame(window);
    set_icons(window, dpi);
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
    // Drag and drop, and the file dialogs, need OLE on this thread.
    // SAFETY: the window is ours; OLE keeps the target until it is revoked.
    unsafe {
        let _ = OleInitialize(None);
        let target: IDropTarget = system::Target {
            window: window.0 as isize,
            message: APP_DROP,
            ok: AtomicBool::new(false),
        }
        .into();
        if let Err(e) = RegisterDragDrop(window, &target) {
            tracing::warn!("settings take no drops: {e}");
        }
    }
    load(win);
    refresh(win);
    // SAFETY: our own window and control.
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(win.state.borrow().top.canvas));
    }
    Ok(window)
}

/// The controls that are always there, in Tab order.
fn build(look: &Look, window: HWND) -> Result<(Top, Column, Column, Column)> {
    let styled = |control: HWND, bit: u32| {
        use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
        // SAFETY: a style bit on our own static.
        unsafe { SetWindowLongPtrW(control, GWL_STYLE, style_of(control) | bit as isize) };
    };
    let column = |id: usize, index: usize, scroll: u32| -> Result<Column> {
        let panel = child(
            look,
            window,
            w!("WhirlSettingsForm"),
            "",
            scroll | CLIPCHILDREN,
            id,
            CONTROLPARENT,
        )?;
        look.dark(panel, w!("DarkMode_Explorer"));
        Ok(Column::new(panel, index))
    };
    let title = label(look, window, "Whirl settings", PLAIN, 0)?;
    send(title, WM_SETFONT, look.fonts().heading.0 as usize, 1);
    let status = label(look, window, "", HINT, 0)?;
    styled(status, SS_RIGHT);
    let undo = button(look, window, "Undo", 0, ID_UNDO)?;
    let banner = label(look, window, "", ERROR, 0)?;
    let reload = button(look, window, "Reload", 0, ID_RELOAD)?;
    let keep = button(look, window, "Keep editing", 0, ID_KEEP)?;
    let discard = button(look, window, "Close without saving", 0, ID_DISCARD)?;
    let nav = column(ID_NAV, 0, VSCROLL)?;
    // Not wide enough to be seen: it names the wheel for screen readers.
    let canvas_label = label(look, window, "Wheel", PLAIN, 0)?;
    let canvas = drawn_list(look, window, ID_CANVAS, 0)?;
    subclass(canvas, canvas::procedure);
    let hint = label(look, window, "", HINT, 0)?;
    styled(hint, SS_CENTER);
    let tray = column(ID_TRAY, 1, 0)?;
    let panel = column(ID_PANEL, 2, VSCROLL)?;
    let top = Top {
        title,
        status,
        undo,
        banner,
        reload,
        keep,
        discard,
        canvas_label,
        canvas,
        hint,
    };
    Ok((top, nav, tray, panel))
}

/// What was announced, for the tests: there is no screen reader to ask.
#[cfg(test)]
pub static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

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
        let waiting = model.wanted.clone();
        change(model);
        model.settle();
        let asks = model.wanted != waiting;
        if *model.config() != before {
            if validate(model.config()).is_ok() {
                state.valid = Some(model.config().clone());
            }
            schedule(win, state);
        } else if asks {
            start_timer(win, TIMER, AUTOSAVE_MS);
        }
    }
    post(win.window, APP_REFRESH, 0, 0);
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
    // SAFETY: a plain query. A column is a child of the window and hands its messages up.
    let parent = unsafe { GetParent(window) }.unwrap_or_default();
    let is_form = !parent.is_invalid();
    let Some(held) = held(if is_form { parent } else { window }) else {
        return default();
    };
    let win: &Win = &held;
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
        WM_PAINT if is_form && !win.look.contrast => {
            faces::frames(win, window);
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            let brush = if window == win.panel {
                win.look.card_brush
            } else {
                win.look.background_brush
            };
            // SAFETY: the DC comes with the message.
            unsafe { FillRect(HDC(wparam.0 as *mut c_void), &client(window), brush) };
            LRESULT(1)
        }
        WM_VSCROLL if is_form => {
            vertical(win, window, (wparam.0 & 0xffff) as u32);
            LRESULT(0)
        }
        // A multi-line field sends this to its parent on Escape, which would destroy the column.
        WM_CLOSE if is_form => LRESULT(0),
        WM_NOTIFY if is_form => {
            // SAFETY: the pointer of this message is its header, and for custom draw the rest.
            let drawn = unsafe {
                (lparam.0 as *const NMHDR)
                    .as_ref()
                    .is_some_and(|header| header.code == NM_CUSTOMDRAW)
                    && (lparam.0 as *const NMCUSTOMDRAW)
                        .as_ref()
                        .is_some_and(|draw| !win.look.contrast && custom_draw(win, draw))
            };
            // CDRF_SKIPDEFAULT
            if drawn { LRESULT(4) } else { default() }
        }
        // The rows of our lists are painted by their own procedures.
        WM_DRAWITEM => LRESULT(1),
        _ if is_form => default(),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: between BeginPaint and EndPaint of our own window.
            unsafe {
                BeginPaint(window, &mut paint);
                let _ = EndPaint(window, &paint);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => default(),
        WM_MOUSEMOVE => {
            drag_move(win, point_of(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            release(win, point_of(lparam));
            LRESULT(0)
        }
        // WM_CAPTURECHANGED: another window took the mouse.
        0x215 => {
            if win.drag.get().is_some() && HWND(lparam.0 as *mut c_void) != window {
                cancel_drag(win);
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
            let _ = unsafe { SetFocus(None) };
            LRESULT(0)
        }
        WM_GETDLGCODE => default(),
        WM_GETMINMAXINFO => {
            let (w, h) = outer_size(860, 600, win.look.dpi());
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
            // It makes the columns again, so not under a dialog: see `refresh`.
            if win.modal.get() {
                win.waiting_dpi.set((wparam.0 & 0xffff) as u32);
            } else {
                rescale(win, (wparam.0 & 0xffff) as u32);
            }
            set_icons(window, (wparam.0 & 0xffff) as u32);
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
            match wparam.0 {
                REST_TIMER => rest(win),
                ANIMATION_TIMER => animate(win),
                DIALOG_TIMER => close_dialog(win),
                _ => {
                    flush(win);
                    refresh(win);
                }
            }
            LRESULT(0)
        }
        APP_WORK => {
            if work(win) {
                view::progress(win);
            } else {
                refresh(win);
            }
            LRESULT(0)
        }
        APP_STEP => {
            edit_model(win, |model| model.move_step(wparam.0, lparam.0 as usize));
            LRESULT(0)
        }
        APP_PRESS => {
            edit_model(win, |model| {
                wheel::key(model, wparam.0 as u32, lparam.0 != 0);
            });
            LRESULT(0)
        }
        APP_LEFT => {
            // Not left when the keyboard is in the same field, made again.
            // SAFETY: a plain query.
            let focus = unsafe { GetFocus() };
            // Nor when another program took the keyboard: it comes back to the field.
            // Nor while "Close without saving?" has it: that is no answer yet.
            let still = focus.is_invalid()
                || win.state.try_borrow().is_ok_and(|state| {
                    state.asking
                        || state.panel.items.iter().zip(&state.panel.controls).any(
                            |(item, control)| {
                                control.window == focus
                                    && matches!(
                                        item,
                                        Item::Edit {
                                            field: Field::Value(_),
                                            ..
                                        }
                                    )
                            },
                        )
                });
            if !still {
                edit_model(win, Model::field_left);
            }
            LRESULT(0)
        }
        APP_FORGET => {
            forget(win, HWND(lparam.0 as *mut c_void), wparam.0);
            LRESULT(0)
        }
        APP_GRID => {
            let list = HWND(lparam.0 as *mut c_void);
            if let Some(name) = grid::icon_at(list, wparam.0) {
                edit_model(win, |model| model.pick_icon(&name));
            }
            LRESULT(0)
        }
        APP_DROP => {
            // SAFETY: sent by our own drop target, with what it holds during the call.
            if let Some(what) = unsafe { (lparam.0 as *const system::Dropped).as_ref() } {
                dropped(win, what);
            }
            LRESULT(0)
        }
        #[cfg(test)]
        APP_CHORD => {
            let mods = [1, 2, 4, 8].map(|bit| wparam.0 & bit != 0);
            // SAFETY: a plain query.
            let focus = unsafe { GetFocus() };
            let field = win
                .state
                .try_borrow()
                .ok()
                .and_then(|state| recorder(&state, focus))
                .unwrap_or(Field::Shortcut);
            if let Some(code) = editor::key_code(lparam.0 as u8, false) {
                chord(win, field, mods, &code);
            }
            LRESULT(0)
        }
        APP_ADDONS => {
            run(win, Cmd::Addons);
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
            // The file is read again only when it changed outside, and never over a dialog or
            // over what is not saved.
            let stale = !win.modal.get()
                && win.state.try_borrow().is_ok_and(|state| {
                    !state.pending
                        && state
                            .model
                            .as_ref()
                            .is_none_or(|m| m.errors.is_empty() && !m.has_typed())
                        && (state.model.is_none() || settings::changed(&*win.app, &state.seen))
                });
            if stale {
                load(win);
                refresh(win);
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            save_what_is_valid(win);
            LRESULT(1)
        }
        APP_DISCARD => {
            // SAFETY: our own window.
            let _ = unsafe { DestroyWindow(window) };
            LRESULT(0)
        }
        WM_CLOSE => {
            close_window(win);
            LRESULT(0)
        }
        WM_DESTROY => {
            stop_timer(win);
            // Closing Settings, and so Quit, cancels a download.
            if let Ok(mut state) = win.state.try_borrow_mut() {
                stop_download(&mut state);
            }
            drop_icons(window);
            // SAFETY: our own window, and the end of this thread's loop.
            unsafe {
                let _ = RevokeDragDrop(window);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // SAFETY: the pointer came from `Rc::into_raw`; it is cleared before this share of
            // it is given up.
            unsafe {
                let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Win;
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Rc::from_raw(pointer));
            }
            default()
        }
        _ => default(),
    }
}

fn vertical(win: &Win, panel: HWND, code: u32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetScrollInfo, SB_VERT, SCROLLINFO, SIF_TRACKPOS,
    };
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    let column = if panel == state.nav.panel {
        &mut state.nav
    } else {
        &mut state.panel
    };
    let line = win.look.px(40);
    let page = column.page();
    match code {
        0 => column.scroll_by(&win.look, -line),
        1 => column.scroll_by(&win.look, line),
        2 => column.scroll_by(&win.look, -page),
        3 => column.scroll_by(&win.look, page),
        5 => {
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..Default::default()
            };
            // SAFETY: the struct says its size.
            let _ = unsafe { GetScrollInfo(panel, SB_VERT, &mut info) };
            column.scroll_to(&win.look, info.nTrackPos);
        }
        _ => {}
    }
}

/// The window moved to a monitor with another scale.
fn rescale(win: &Win, dpi: u32) {
    cancel_drag(win);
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
        win.look.fonts().heading.0 as usize,
        1,
    );
    // The columns are made again with the new fonts.
    state.nav.clear();
    state.tray.clear();
    state.panel.clear();
    if let Ok(mut art) = win.art.try_borrow_mut() {
        art.wheel = None;
        art.since = None;
    }
    Look::discard(old);
}

/// Whether the state is in use, so that a shell call made now would re-enter it.
#[cfg(test)]
pub fn borrowed(window: HWND) -> bool {
    win(window).is_some_and(|win| win.state.try_borrow_mut().is_err())
}

/// Whether an edited config is kept for a shutdown.
#[cfg(test)]
pub fn holds_valid(window: HWND) -> bool {
    win(window).is_some_and(|win| win.state.borrow().valid.is_some())
}

/// Whether a control is on screen as far as its window knows.
#[cfg(test)]
pub fn reachable(window: HWND) -> bool {
    // SAFETY: plain queries.
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window).as_bool()
            && IsWindowEnabled(window).as_bool()
            && style_of(window) & TABSTOP as isize != 0
    }
}
