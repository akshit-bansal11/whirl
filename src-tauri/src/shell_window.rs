//! The hidden top-level window that owns the tray icon and the shortcut, and the main message
//! loop. It is not message-only: those get no `TaskbarCreated` and no shutdown messages.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    TranslateMessage, UnregisterClassW, WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_QUERYENDSESSION, WM_QUIT, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};
use windows::core::w;

use crate::shell_instance::{self, CLASS};
use crate::shell_tray::{self, Command};
use crate::{shell_hotkey, shell_tray::CALLBACK};

/// The longest a shutdown waits for a running conversion.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(10);
const EXIT: u32 = WM_APP + 4;

type Handler = Rc<dyn Fn(Command)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static OPEN: AtomicU32 = AtomicU32::new(0);
static ENDING: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn handle() -> Option<HWND> {
    let window = WINDOW.load(Ordering::SeqCst);
    (window != 0).then_some(HWND(window as *mut _))
}

/// A second start is told this, so that it waits and then takes over.
pub fn set_quitting(quitting: bool) {
    QUITTING.store(quitting, Ordering::SeqCst);
}

/// Ends the message loop, from any thread. Whoever calls this has finished what was running.
pub fn exit() {
    if let Some(window) = handle() {
        // SAFETY: our own window.
        if let Err(e) = unsafe { PostMessageW(Some(window), EXIT, WPARAM(0), LPARAM(0)) } {
            tracing::warn!("exit not posted: {e}");
        }
    }
}

fn emit(command: Command) {
    // Cloned out, because a handler may run a message loop that comes back here.
    let handler = HANDLER.with_borrow(Clone::clone);
    if let Some(handler) = handler {
        handler(command);
    }
}

/// Runs the shell on this thread until it quits. `ready` runs once the icon is there.
pub fn run(on_command: impl Fn(Command) + 'static, ready: impl FnOnce()) -> Result<(), String> {
    // SAFETY: once on this thread, matched by `OleUninitialize` below. Drop targets need it.
    unsafe { OleInitialize(None) }.map_err(|e| format!("OLE: {e}"))?;
    HANDLER.set(Some(Rc::new(on_command)));
    let done = create().map(|window| {
        shell_tray::show(window);
        ready();
        pump();
    });
    HANDLER.set(None);
    // SAFETY: matches the call above.
    unsafe { OleUninitialize() };
    done
}

fn create() -> Result<HWND, String> {
    // SAFETY: the class name and procedure live as long as the program.
    unsafe {
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::SeqCst,
        );
        OPEN.store(shell_instance::open_message(), Ordering::SeqCst);
        let module = GetModuleHandleW(None).map_err(|e| format!("module: {e}"))?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err("window class".to_owned());
        }
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("Whirl"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
        .map_err(|e| format!("window: {e}"))?;
        WINDOW.store(window.0 as isize, Ordering::SeqCst);
        Ok(window)
    }
}

fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` outlives each call. `GetMessageW` returns -1 on error, which ends too.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let module = GetModuleHandleW(None).ok().map(Into::into);
        if let Err(e) = UnregisterClassW(CLASS, module) {
            tracing::warn!("window class not released: {e}");
        }
    }
}

fn close(window: HWND) {
    // SAFETY: our own window, on its thread.
    if let Err(e) = unsafe { DestroyWindow(window) } {
        tracing::warn!("window not destroyed: {e}");
    }
}

/// Windows ends the session when this returns, so the wait is here, with messages still served.
fn end_session(window: HWND) {
    if ENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    if shell_tray::converting() {
        // SAFETY: our own window, on its thread.
        if let Err(e) = unsafe { ShutdownBlockReasonCreate(window, w!("Finishing up")) } {
            tracing::warn!("shutdown reason: {e}");
        }
        emit(Command::Cancel);
        let until = Instant::now() + SHUTDOWN_WAIT;
        let mut message = MSG::default();
        while shell_tray::converting() && Instant::now() < until {
            // SAFETY: `message` outlives each call.
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message != WM_QUIT {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // SAFETY: as above.
        let _ = unsafe { ShutdownBlockReasonDestroy(window) };
    }
    tracing::info!("session ends");
    close(window);
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        CALLBACK => {
            if let Some(chosen) = shell_tray::on_callback(window, wparam, lparam) {
                emit(chosen);
            }
        }
        shell_hotkey::REQUEST => shell_hotkey::serve(window),
        WM_HOTKEY => {
            if shell_hotkey::pressed() {
                emit(Command::Hotkey);
            }
        }
        // The installer asks this way; it is the same as the menu's Quit.
        WM_CLOSE => emit(Command::Quit),
        EXIT => close(window),
        // Yes at once; the work is done when the end is certain.
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                end_session(window);
            }
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            shell_tray::show(window);
        }
        WM_DESTROY => {
            shell_tray::remove(window);
            shell_hotkey::forget();
            WINDOW.store(0, Ordering::SeqCst);
            ENDING.store(false, Ordering::SeqCst);
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
        }
        other if other == TASKBAR_CREATED.load(Ordering::SeqCst) => {
            if shell_tray::show(window) {
                tracing::info!("tray restored");
            }
        }
        other if other == OPEN.load(Ordering::SeqCst) => {
            if QUITTING.load(Ordering::SeqCst) {
                return LRESULT(shell_instance::QUITTING);
            }
            emit(Command::Open);
            return LRESULT(shell_instance::OPENED);
        }
        // SAFETY: the arguments are the ones Windows passed.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
