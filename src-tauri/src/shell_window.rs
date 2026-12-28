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
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, MSG,
    PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetTimer, TranslateMessage, UnregisterClassW, WM_CLOSE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_QUERYENDSESSION, WM_QUIT,
    WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};
use windows::core::w;

use crate::shell_instance::{self, CLASS};
use crate::shell_tray::{self, Command};
use crate::{shell_hotkey, shell_tray::CALLBACK};

/// The longest a quit or a shutdown waits for a running conversion.
const QUIT_WAIT: Duration = Duration::from_secs(10);
const QUIT_TIMER: usize = 1;

/// What the shell asks of the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Never `Quit`, which the shell handles itself.
    Command(Command),
    /// A quit or shutdown waits for the conversion that was just cancelled.
    FinishingUp,
}

type Handler = Rc<dyn Fn(Event)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static OPEN: AtomicU32 = AtomicU32::new(0);
static QUIT_BY: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
static ENDING: AtomicBool = AtomicBool::new(false);

pub fn handle() -> Option<HWND> {
    let window = WINDOW.load(Ordering::SeqCst);
    (window != 0).then_some(HWND(window as *mut _))
}

/// Asks for a quit from any thread, as the menu does.
pub fn quit() {
    if let Some(window) = handle() {
        // SAFETY: our own window.
        if let Err(e) = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
            tracing::warn!("quit not posted: {e}");
        }
    }
}

fn emit(event: Event) {
    // Cloned out, because a handler may run a message loop that comes back here.
    let handler = HANDLER.with_borrow(Clone::clone);
    if let Some(handler) = handler {
        handler(event);
    }
}

/// Runs the shell on this thread until it quits. `ready` runs once the icon is there.
pub fn run(on_event: impl Fn(Event) + 'static, ready: impl FnOnce()) -> Result<(), String> {
    // SAFETY: once on this thread, matched by `OleUninitialize` below. Drop targets need it.
    unsafe { OleInitialize(None) }.map_err(|e| format!("OLE: {e}"))?;
    HANDLER.set(Some(Rc::new(on_event)));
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

/// Stops a running conversion and reports it. False when there is none.
fn cancel_for_exit() -> bool {
    if !shell_tray::converting() {
        return false;
    }
    emit(Event::Command(Command::Cancel));
    emit(Event::FinishingUp);
    true
}

fn close(window: HWND) {
    // SAFETY: our own window, on its thread.
    if let Err(e) = unsafe { DestroyWindow(window) } {
        tracing::warn!("window not destroyed: {e}");
    }
}

/// Quit: at once, or after the conversion has tidied up.
fn request_quit(window: HWND) {
    let mut by = QUIT_BY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if by.is_some() {
        return;
    }
    *by = Some(Instant::now() + QUIT_WAIT);
    drop(by);
    if cancel_for_exit() {
        // SAFETY: a timer on our own window, gone with it.
        if unsafe { SetTimer(Some(window), QUIT_TIMER, 100, None) } != 0 {
            return;
        }
        tracing::warn!("quit timer failed");
    }
    close(window);
}

fn quit_due() -> bool {
    let by = *QUIT_BY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    !shell_tray::converting() || by.is_some_and(|by| Instant::now() >= by)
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
        cancel_for_exit();
        let until = Instant::now() + QUIT_WAIT;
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
    let command = |command| match command {
        Command::Quit => request_quit(window),
        other => emit(Event::Command(other)),
    };
    match message {
        CALLBACK => {
            if let Some(chosen) = shell_tray::on_callback(window, wparam, lparam) {
                command(chosen);
            }
        }
        shell_hotkey::REGISTER | shell_hotkey::UNREGISTER => {
            return shell_hotkey::on_message(window, message, wparam, lparam);
        }
        WM_HOTKEY => {
            if shell_hotkey::pressed() {
                command(Command::Open);
            }
        }
        WM_CLOSE => request_quit(window),
        WM_TIMER if wparam.0 == QUIT_TIMER => {
            if quit_due() {
                // SAFETY: the timer set in `request_quit`.
                let _ = unsafe { KillTimer(Some(window), QUIT_TIMER) };
                close(window);
            }
        }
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
            *QUIT_BY
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            ENDING.store(false, Ordering::SeqCst);
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
        }
        other if other == TASKBAR_CREATED.load(Ordering::SeqCst) => {
            if shell_tray::show(window) {
                tracing::info!("tray restored");
            }
        }
        other if other == OPEN.load(Ordering::SeqCst) => command(Command::Open),
        // SAFETY: the arguments are the ones Windows passed.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
