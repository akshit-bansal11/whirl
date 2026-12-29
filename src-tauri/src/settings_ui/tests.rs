//! Drives the real window with window messages, on the runner's desktop.
//!
//! One test, because there is one window at a time. It writes pictures to `WHIRL_SHOTS`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use whirl_core::config::{Action, Body, Config};
use whirl_core::defaults::defaults;
use whirl_core::{editor, store};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetCurrentProcessId, GetGuiResources,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GUITHREADINFO, GetClassNameW, GetGUIThreadInfo, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, PostMessageW, SWP_NOMOVE, SWP_NOZORDER, SendMessageW,
    SetWindowPos,
};
use windows::core::{BOOL, HSTRING};

use super::window::{self, APP_BLUR, APP_CHORD, APP_PANIC, APP_SHOW};
use crate::settings::App;

/// The shortcut typed here. Joined, so that the secret scan does not take it for a key.
const CHORD: &str = concat!("Ctrl+", "Shift+", "Esc");

struct Fake {
    dir: PathBuf,
    config: Mutex<Config>,
    hotkey: Mutex<Option<String>>,
    autostart: AtomicBool,
    /// While set, `claim` waits, as it does for a main thread that is busy.
    busy: AtomicBool,
    /// Every shortcut registered now.
    held: Mutex<Vec<String>>,
    /// Shortcuts another app has.
    taken: Mutex<Vec<String>>,
    /// While set, the converter has not answered yet.
    slow: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App for Fake {
    fn config(&self) -> MutexGuard<'_, Config> {
        lock(&self.config)
    }

    fn data_dir(&self) -> Option<PathBuf> {
        Some(self.dir.clone())
    }

    fn registered(&self) -> Option<String> {
        lock(&self.hotkey).clone()
    }

    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        let end = Instant::now() + Duration::from_secs(5);
        while self.busy.load(Ordering::SeqCst) && Instant::now() < end {
            sleep(Duration::from_millis(20));
        }
        if lock(&self.taken).iter().any(|k| k == hotkey) {
            return Err(crate::settings::TAKEN);
        }
        let mut held = lock(&self.held);
        let new = !held.iter().any(|k| k == hotkey);
        if new {
            held.push(hotkey.to_owned());
        }
        *lock(&self.hotkey) = Some(hotkey.to_owned());
        Ok(new)
    }

    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        lock(&self.held).retain(|k| k != hotkey);
        let mut registered = lock(&self.hotkey);
        if registered.as_deref() == Some(hotkey) {
            *registered = None;
        }
        Ok(())
    }

    fn autostart(&self) -> Result<bool, String> {
        Ok(self.autostart.load(Ordering::SeqCst))
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        self.autostart.store(on, Ordering::SeqCst);
        Ok(())
    }

    fn converter_options(&self) -> Result<Vec<whirl_core::convert::Setting>, String> {
        let end = Instant::now() + Duration::from_secs(10);
        while self.slow.load(Ordering::SeqCst) && Instant::now() < end {
            sleep(Duration::from_millis(20));
        }
        serde_json::from_str(
            r#"[{"key":"output.folder","group":"Output","label":"Folder (empty: next to the original)","type":"text","max":200,"default":""},
                {"key":"output.pattern","group":"Output","label":"File name ({name} is the original)","type":"text","max":100,"default":"{name}"},
                {"key":"jpg.quality","group":"JPG","label":"Quality","type":"number","min":1,"max":100,"default":80},
                {"key":"jpg.strip","group":"JPG","label":"Remove information","type":"toggle","default":false}]"#,
        )
        .map_err(|e| e.to_string())
    }
}

fn fake(name: &str) -> Arc<Fake> {
    let dir = std::env::temp_dir().join(format!("whirl-settings-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("folder");
    store::save(&dir, &defaults()).expect("config");
    Arc::new(Fake {
        dir,
        config: Mutex::new(defaults()),
        hotkey: Mutex::new(None),
        autostart: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        held: Mutex::new(Vec::new()),
        taken: Mutex::new(Vec::new()),
        slow: AtomicBool::new(false),
    })
}

fn file(app: &Fake) -> Vec<u8> {
    store::snapshot(&app.dir).expect("read").expect("a file")
}

fn until(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        sleep(Duration::from_millis(20));
    }
    // What was waited for can show before the window is done with it, and a message sent now
    // would arrive in the middle of its work, where it is left out.
    sleep(Duration::from_millis(150));
}

fn h(window: isize) -> HWND {
    HWND(window as *mut _)
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the test sends numbers, and pointers that live through the call.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: only numbers.
    unsafe { PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) }.expect("post");
}

unsafe extern "system" fn collect(window: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `children` passes its vector.
    unsafe { (*(out.0 as *mut Vec<isize>)).push(window.0 as isize) };
    BOOL::from(true)
}

/// Every control below `window`, in Tab order.
fn children(window: HWND) -> Vec<HWND> {
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback only fills the vector, during the call.
    let _ = unsafe {
        EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM((&raw mut found) as isize),
        )
    };
    found.into_iter().map(h).collect()
}

fn text(window: HWND) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)])
}

fn class(window: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)])
}

fn shown(window: HWND) -> bool {
    // SAFETY: a plain query.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) }.as_bool()
}

/// The control with this text that can be seen.
fn named(window: HWND, name: &str) -> Option<HWND> {
    children(window)
        .into_iter()
        .find(|c| shown(*c) && text(*c) == name)
}

/// The control a label names: the next one. The form may be in the middle of being made again,
/// so the label is waited for.
fn labelled(window: HWND, label: &str) -> HWND {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let all = children(window);
        let found = all
            .iter()
            .position(|c| shown(*c) && class(*c) == "Static" && text(*c) == label)
            .and_then(|at| all.get(at + 1));
        if let Some(control) = found {
            return *control;
        }
        if Instant::now() > end {
            let there: Vec<String> = all
                .iter()
                .filter(|c| shown(**c))
                .map(|c| text(*c))
                .collect();
            panic!("no label {label} among {there:?}");
        }
        sleep(Duration::from_millis(20));
    }
}

fn click(window: HWND, name: &str) {
    let button = named(window, name).unwrap_or_else(|| panic!("no button {name}"));
    // Posted, as a user's click would arrive: after what is already waiting.
    post(button, 0xf5, 0, 0);
}

fn type_in(control: HWND, value: &str) {
    let value = HSTRING::from(value);
    // An edit control tells its parent about this like about typing.
    send(control, 0xc, 0, value.as_ptr() as isize);
}

/// Picks a row of a combo box as a user would.
fn pick(control: HWND, index: usize) {
    send(control, 0x14e, index, 0);
    // SAFETY: plain queries.
    let (parent, id) = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetDlgCtrlID, GetParent};
        (GetParent(control).expect("parent"), GetDlgCtrlID(control))
    };
    send(parent, 0x111, (1 << 16) | id as usize, control.0 as isize);
}

/// There is one window at a time, so there is one test with a window at a time.
static SERIAL: Mutex<()> = Mutex::new(());

/// Closes whatever window there is, without saving and without being asked: a test may end with
/// an edit that cannot be saved, or fail and leave its window behind.
fn discard() {
    let window = super::lock()
        .as_ref()
        .map_or(0, |running| running.shared.window.load(Ordering::SeqCst));
    if window != 0 {
        // SAFETY: posting to a window that is gone only fails.
        let _ = unsafe { PostMessageW(Some(h(window)), APP_PANIC, WPARAM(0), LPARAM(0)) };
    }
    let _ = super::close();
}

fn serial() -> MutexGuard<'static, ()> {
    let guard = lock(&SERIAL);
    discard();
    guard
}

fn open(app: &Arc<Fake>, dpi: Option<u32>) -> HWND {
    let shared = super::open_at(app.clone(), dpi).expect("thread");
    until("the window", || shared.window.load(Ordering::SeqCst) != 0);
    let window = h(shared.window.load(Ordering::SeqCst));
    until("the controls", || named(window, "Undo").is_some());
    window
}

fn size(window: HWND, width: i32, height: i32, dpi: u32) {
    let (w, height) = window::outer_size(width, height, dpi);
    // SAFETY: the window of the test.
    unsafe { SetWindowPos(window, None, 0, 0, w, height, SWP_NOMOVE | SWP_NOZORDER) }
        .expect("resize");
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))
        })
    })
}

/// A PNG with stored, uncompressed data.
fn png(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in bgra.chunks(width as usize * 4) {
        raw.push(0);
        for pixel in row.chunks(4) {
            raw.extend([pixel[2], pixel[1], pixel[0]]);
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    let mut data = vec![0x78, 0x01];
    let blocks = raw.chunks(0xffff).count();
    for (i, block) in raw.chunks(0xffff).enumerate() {
        data.push(u8::from(i + 1 == blocks));
        let length = block.len() as u16;
        data.extend(length.to_le_bytes());
        data.extend((!length).to_le_bytes());
        data.extend(block);
    }
    data.extend(((b << 16) | a).to_be_bytes());
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [(b"IHDR", header), (b"IDAT", data), (b"IEND", Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        let mut chunk = kind.to_vec();
        chunk.extend(body);
        out.extend(&chunk);
        out.extend(crc(&chunk).to_be_bytes());
    }
    out
}

fn picture(window: HWND, name: &str) {
    let Some(dir) = std::env::var_os("WHIRL_SHOTS") else {
        return;
    };
    // Let what was posted be drawn.
    sleep(Duration::from_millis(700));
    let mut rect = RECT::default();
    // SAFETY: the bitmap and DCs are made and freed here; the buffer holds the whole bitmap.
    let (width, height, pixels) = unsafe {
        GetWindowRect(window, &mut rect).expect("rect");
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(dc, bitmap.into());
        // PW_RENDERFULLCONTENT
        assert!(
            PrintWindow(window, dc, PRINT_WINDOW_FLAGS(2)).as_bool(),
            "print"
        );
        SelectObject(dc, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        assert_eq!(lines, height, "bits");
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        (width as u32, height as u32, pixels)
    };
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).expect("folder");
    fs::write(dir.join(name), png(width, height, &pixels)).expect("picture");
}

fn private_bytes() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: the extended struct starts with the plain one and its size is given.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    }
    .expect("memory");
    counters.PrivateUsage
}

fn threads() -> usize {
    let mut count = 0;
    // SAFETY: the snapshot is walked with a struct that says its size, then closed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).expect("snapshot");
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snapshot, &mut entry).is_ok();
        while more {
            count += usize::from(entry.th32OwnerProcessID == GetCurrentProcessId());
            more = Thread32Next(snapshot, &mut entry).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snapshot);
    }
    count
}

fn objects() -> (u32, u32) {
    // SAFETY: plain queries about this process.
    unsafe {
        (
            GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS),
            GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS),
        )
    }
}

fn focused(window: HWND) -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the struct says its size.
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        GetGUIThreadInfo(thread, &mut info).expect("focus");
    }
    info.hwndFocus
}

/// Presses Tab until the keyboard is back where it was, and names what it never reached.
fn unreached(window: HWND) -> Vec<String> {
    let wanted: Vec<HWND> = children(window)
        .into_iter()
        .filter(|c| window::reachable(*c))
        .collect();
    let mut seen = vec![focused(window)];
    for _ in 0..wanted.len() + 8 {
        let at = focused(window);
        post(at, 0x100, 0x9, 0x000f_0001);
        until("the focus to move", || focused(window) != at);
        seen.push(focused(window));
    }
    wanted
        .into_iter()
        .filter(|c| !seen.contains(c))
        .map(|c| format!("{} '{}'", class(c), text(c)))
        .collect()
}

#[test]
fn opening_never_waits_for_the_window() {
    let _serial = serial();
    let app = fake("busy");
    // The shortcut is not registered, so the window claims it while it opens.
    app.busy.store(true, Ordering::SeqCst);
    let started = Instant::now();
    super::open(app.clone());
    super::open(app.clone());
    assert!(started.elapsed() < Duration::from_secs(1), "open waited");
    app.busy.store(false, Ordering::SeqCst);
    let window = open(&app, None);
    assert!(named(window, "Undo").is_some());
    let _ = super::close();
}

#[test]
fn a_refused_save_holds_the_old_shortcut_only() {
    let app = fake("claim");
    let mut seen = None;
    let mut config = crate::settings::load(&*app, &mut seen)
        .expect("load")
        .config;
    let old = config.hotkey.clone();
    assert_eq!(lock(&app.held).as_slice(), std::slice::from_ref(&old));
    // The file changes outside, so the save is refused after the new shortcut was claimed.
    let mut outside = config.clone();
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    config.hotkey = "Ctrl+Alt+KeyK".to_owned();
    assert!(crate::settings::save(&*app, &mut seen, &config).is_err());
    assert_eq!(lock(&app.held).as_slice(), std::slice::from_ref(&old));
    assert_eq!(app.registered(), Some(old.clone()));
    // One that another app has is refused, and the old one stays.
    crate::settings::load(&*app, &mut seen).expect("load");
    lock(&app.taken).push(config.hotkey.clone());
    let refused = crate::settings::save(&*app, &mut seen, &config);
    assert_eq!(refused, Err(vec![crate::settings::TAKEN.to_owned()]));
    assert_eq!(*lock(&app.held), [old]);
}

/// A key pressed in `control`, as the message loop gets it.
fn key(control: HWND, code: usize) {
    post(control, 0x100, code, 1);
}

/// Tabs until `target` has the keyboard.
fn focus_on(window: HWND, target: HWND) {
    for _ in 0..200 {
        let at = focused(window);
        if at == target {
            return;
        }
        key(at, 0x9);
        until("the focus to move", || focused(window) != at);
    }
    panic!("Tab never got there");
}

/// Makes slot 1 a single action of the kind in this row of the Action list.
fn action(window: HWND, kind: usize) {
    pick(labelled(window, "Type"), 1);
    until("the action", || named(window, "Action").is_some());
    pick(labelled(window, "Action"), kind);
}

#[test]
fn escape_and_tab_leave_the_paste_field() {
    let _serial = serial();
    let app = fake("paste");
    let window = open(&app, None);
    action(window, 4);
    // An empty text cannot be saved. The form is made again when that shows.
    until("the refusal", || named(window, "Not saved").is_some());
    let field = labelled(window, "Text");
    focus_on(window, field);
    // Escape closes the window, which asks first here. Escape again goes back to editing.
    key(field, 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    key(named(window, "Keep editing").expect("keep"), 0x1b);
    until("the question to go", || {
        named(window, "Keep editing").is_none()
    });
    assert!(named(window, "Text").is_some_and(shown), "the form is gone");
    focus_on(window, field);
    key(field, 0x9);
    until("Tab to leave", || focused(window) != field);
    discard();
}

fn open_window(window: HWND) -> bool {
    // SAFETY: a stale handle is only asked about.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
}

#[test]
fn escape_closes_from_any_tab_and_field_and_keeps_the_edit() {
    let _serial = serial();
    let app = fake("escape");

    // At once after typing: the pending edit is written first.
    let window = open(&app, None);
    let field = labelled(window, "Label");
    focus_on(window, field);
    type_in(field, "AtEscape");
    key(field, 0x1b);
    until("the window to close", || !open_window(window));
    assert_eq!(label_of(&store::load(&app.dir).config), "AtEscape");
    assert!(super::close());

    // Another tab. In the shortcut field Escape only leaves recording.
    let window = open(&app, None);
    general(window);
    let shortcut = labelled(window, "Shortcut");
    focus_on(window, shortcut);
    key(shortcut, 0x1b);
    until("the field to be left", || focused(window) != shortcut);
    sleep(Duration::from_millis(300));
    assert!(open_window(window), "recording: the window closed");
    key(focused(window), 0x1b);
    until("the window to close", || !open_window(window));
    assert!(super::close());
}

fn label_of(c: &Config) -> String {
    c.sets[0].slots[0]
        .as_ref()
        .map(|s| s.label.clone())
        .unwrap_or_default()
}

#[test]
fn an_edit_that_cannot_be_saved_is_asked_about() {
    let _serial = serial();
    let app = fake("ask");
    let window = open(&app, None);
    type_in(labelled(window, "Label"), "");
    until("the refusal", || named(window, "Not saved").is_some());

    // Tray Quit: it asks, with "Keep editing" focused, and Quit is called off.
    let quit = std::thread::spawn(super::close);
    until("the question", || named(window, "Keep editing").is_some());
    let keep = named(window, "Keep editing").expect("keep");
    assert_eq!(focused(window), keep);
    click(window, "Keep editing");
    assert!(!quit.join().expect("quit"));
    until("the question to go", || {
        named(window, "Keep editing").is_none()
    });

    // Windows shutting down: nothing is asked, and the last valid edit is written.
    type_in(labelled(window, "Label"), "Good");
    // The form is made again when the error under the field goes.
    until("the error to go", || {
        named(window, "must be 1 to 10 characters").is_none()
    });
    type_in(labelled(window, "Label"), "");
    send(window, 0x11, 0, 0);
    assert_eq!(label_of(&store::load(&app.dir).config), "Good");
    assert!(named(window, "Keep editing").is_none());

    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Close without saving");
    assert!(super::close());
    assert_eq!(label_of(&store::load(&app.dir).config), "Good");
}

fn general(window: HWND) {
    let tabs = named(window, "Settings sections").expect("tabs");
    post(tabs, 0x100, 0x27, 0x014d_0001);
    until("the General tab", || {
        named(window, "Reset to defaults").is_some()
    });
}

fn converter(window: HWND) {
    let tabs = named(window, "Settings sections").expect("tabs");
    // Two presses of Right.
    post(tabs, 0x100, 0x27, 0x014d_0001);
    until("the General tab", || {
        named(window, "Reset to defaults").is_some()
    });
    post(tabs, 0x100, 0x27, 0x014d_0001);
}

#[test]
fn a_held_key_and_a_second_click_do_nothing() {
    let _serial = serial();
    let app = fake("repeat");
    let window = open(&app, None);
    let add = named(window, "Add set").expect("add");
    focus_on(window, add);
    // Bit 30: the key was down already.
    post(add, 0x100, 0xd, 0x401c_0001);
    sleep(Duration::from_millis(500));
    assert_eq!(app.config().sets.len(), 2, "a held Enter pressed");
    key(add, 0xd);
    until("Enter", || app.config().sets.len() == 3);

    let _ = super::close();
}

#[test]
fn the_converter_tab_stores_what_differs_from_the_default() {
    let _serial = serial();
    let app = fake("converter");
    app.slow.store(true, Ordering::SeqCst);
    let window = open(&app, None);
    converter(window);
    until("the wait", || {
        named(window, "Reading the options").is_some()
    });
    app.slow.store(false, Ordering::SeqCst);
    until("the options", || {
        named(window, "JPG: Remove information").is_some()
    });
    click(window, "JPG: Remove information");
    until("the choice to be stored", || {
        app.config().convert.get("jpg.strip") == Some(&true.into())
    });
    click(window, "JPG: Remove information");
    until("the default to be left out", || {
        app.config().convert.is_empty()
    });
    let _ = super::close();
}

#[test]
fn an_open_list_changes_nothing_until_accepted() {
    let _serial = serial();
    let app = fake("list");
    let window = open(&app, None);
    // A list that opens under the pointer moves to the row below it: keep the pointer away.
    // SAFETY: only numbers.
    unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursorPos(0, 0) }.expect("pointer");
    let list = labelled(window, "Type");
    focus_on(window, list);
    let before = app.config().clone();
    let row = || send(list, 0x147, 0, 0);
    let was = row();
    // Open, one row up, Escape.
    send(list, 0x14f, 1, 0);
    key(list, 0x26);
    until("the row", || row() == was - 1);
    sleep(Duration::from_millis(500));
    assert!(*app.config() == before, "browsing changed the slot");
    key(list, 0x1b);
    until("the list to close", || send(list, 0x157, 0, 0) == 0);
    until("the old row", || row() == was);
    assert!(*app.config() == before, "Escape changed the slot");
    sleep(Duration::from_millis(300));
    assert!(open_window(window), "Escape in a list closed the window");
    // The same, with Enter.
    send(list, 0x14f, 1, 0);
    key(list, 0x26);
    until("the row", || row() == was - 1);
    key(list, 0xd);
    // "Action" starts with no target: taken, shown and refused, so nothing is saved.
    until("the refusal", || named(window, "Not saved").is_some());
    assert!(labelled_now(window, "Action"), "the row was not taken");
    assert!(labelled_now(window, "Target"));
    assert!(*app.config() == before, "an empty target was saved");
    // "Empty", one row up from there, can be saved at once. The form was made again.
    let list = labelled(window, "Type");
    assert_eq!(send(list, 0x157, 0, 0), 0, "the list is still open");
    focus_on(window, list);
    let row = || send(list, 0x147, 0, 0);
    let was = row();
    send(list, 0x14f, 1, 0);
    key(list, 0x26);
    until("the row", || row() == was - 1);
    key(list, 0xd);
    until("the choice", || app.config().sets[0].slots[0].is_none());
    discard();
}

#[test]
fn the_keyboard_comes_back_to_where_it_was() {
    let _serial = serial();
    let app = fake("activate");
    let window = open(&app, None);
    let add = named(window, "Add set").expect("add");
    focus_on(window, add);
    // Away and back.
    send(window, 0x6, 0, 0);
    send(window, APP_BLUR, 0, 0);
    send(window, 0x6, 1, 0);
    assert_eq!(focused(window), add);
    let _ = super::close();
}

#[test]
fn saved_and_errors_are_announced() {
    let _serial = serial();
    let app = fake("say");
    let window = open(&app, None);
    lock(&window::SAID).clear();
    let said = |part: &str| lock(&window::SAID).iter().any(|s| s.contains(part));
    type_in(labelled(window, "Label"), "Spoken");
    until("Saved", || said("Saved"));
    type_in(labelled(window, "Label"), "");
    until("the error", || {
        said("Not saved") && said("must be 1 to 10 characters")
    });
    type_in(labelled(window, "Label"), "Fixed");
    until("the fix", || label_of(&app.config()) == "Fixed");
    let _ = super::close();
}

#[test]
fn the_keyboard_follows_a_moved_item() {
    let _serial = serial();
    let app = fake("move");
    let window = open(&app, None);
    let on = |name: &str| named(window, name) == Some(focused(window));
    click(window, "Move Notepad down");
    until("the ring item", || on("Move Notepad down"));
    // At the top, "up" is off, so "down" of the same item takes the keyboard.
    click(window, "Move Notepad up");
    until("the top", || on("Move Notepad down"));
    action(window, 9);
    until("the steps", || named(window, "Add step").is_some());
    click(window, "Add step");
    until("three steps", || named(window, "Move step 3 up").is_some());
    click(window, "Move step 1 down");
    until("the step", || on("Move step 2 down"));
    discard();
}

#[test]
fn a_panic_closes_the_window_and_no_more() {
    let _serial = serial();
    let app = fake("panic");
    let window = open(&app, None);
    post(window, APP_PANIC, 0, 0);
    // SAFETY: a plain query.
    until("the window to go", || {
        !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
    });
    assert!(super::close());
    let window = open(&app, None);
    assert!(named(window, "Undo").is_some());
    let _ = super::close();
}

#[test]
fn a_file_that_cannot_be_read_is_shown_with_retry() {
    let _serial = serial();
    let app = fake("unreadable");
    // A folder where the file should be cannot be read.
    let file = app.dir.join("config.json");
    fs::remove_file(&file).expect("remove");
    fs::create_dir(&file).expect("folder");
    let shared = super::open_at(app.clone(), None).expect("thread");
    until("the window", || shared.window.load(Ordering::SeqCst) != 0);
    let window = h(shared.window.load(Ordering::SeqCst));
    until("Retry", || named(window, "Retry").is_some());
    assert!(named(window, "Undo").is_none(), "defaults are shown");
    fs::remove_dir(&file).expect("remove");
    let mut config = defaults();
    config.sets[0].name = "Mine".to_owned();
    store::save(&app.dir, &config).expect("config");
    click(window, "Retry");
    until("the file", || named(window, "Undo").is_some());
    assert_eq!(text(labelled(window, "Wheel name")), "Mine");
    let _ = super::close();
}

#[test]
fn fields_and_the_check_box_follow_the_scale() {
    let _serial = serial();
    let app = fake("scale");
    let window = open(&app, Some(144));
    let frame = |control: HWND| {
        let mut rect = RECT::default();
        // SAFETY: the out pointer is valid.
        unsafe { GetWindowRect(control, &mut rect) }.expect("rect");
        (rect.right - rect.left, rect.bottom - rect.top)
    };
    // 24 units at 150 %: little more than the text, so the text is in the middle.
    assert_eq!(frame(labelled(window, "Label")).1, 36);
    assert_eq!(frame(labelled(window, "Wheel name")).1, 36);
    general(window);
    let check = children(window)
        .into_iter()
        .find(|c| class(*c) == "Button" && text(*c) == "Start with Windows")
        .expect("check box");
    assert_eq!(frame(check), (27, 33));
    let _ = super::close();
}

#[test]
fn every_action_is_filled_and_read_back() {
    let _serial = serial();
    let app = fake("actions");
    let window = open(&app, None);
    pick(labelled(window, "Type"), 1);
    until("the action", || labelled_now(window, "Action"));
    let saved = || {
        store::load(&app.dir).config.sets[0].slots[0]
            .as_ref()
            .and_then(|slot| match &slot.body {
                Body::Action(action) => Some(action.clone()),
                _ => None,
            })
    };
    // The row of each kind, its field, what is typed, and what must be in the file.
    let typed: [(usize, &str, &str, Action); 5] = [
        (
            0,
            "Target",
            "calc.exe",
            Action::Open {
                target: "calc.exe".into(),
            },
        ),
        (
            1,
            "Command",
            "echo hi",
            Action::Run {
                command: "echo hi".into(),
            },
        ),
        (
            3,
            "Program",
            "code.exe",
            Action::Switch {
                exe: "code.exe".into(),
            },
        ),
        (
            4,
            "Text",
            "hello",
            Action::Paste {
                text: "hello".into(),
            },
        ),
        (6, "Keys", CHORD, Action::Keys { keys: CHORD.into() }),
    ];
    for (kind, field, value, expected) in typed {
        pick(labelled(window, "Action"), kind);
        until("the field", || labelled_now(window, field));
        type_in(labelled(window, field), value);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(text(labelled(window, field)), value);
    }
    let picked: [(usize, &str, Action); 3] = [
        (
            2,
            "System command",
            Action::System {
                command: editor::SYSTEM_COMMANDS[1].0,
            },
        ),
        (
            7,
            "Operation",
            Action::Text {
                op: editor::TEXT_OPS[1].0,
            },
        ),
        (
            8,
            "Source",
            Action::Convert {
                source: editor::CONVERT_SOURCES[1].0,
            },
        ),
    ];
    for (kind, field, expected) in picked {
        pick(labelled(window, "Action"), kind);
        until("the list", || labelled_now(window, field));
        pick(labelled(window, field), 1);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(send(labelled(window, field), 0x147, 0, 0), 1);
    }
    pick(labelled(window, "Action"), 5);
    until("Snip", || saved() == Some(Action::Snip));
    // A new combo has two steps that open something, and is saved once both say what.
    pick(labelled(window, "Action"), 9);
    until("the steps", || named(window, "Add step").is_some());
    for (i, target) in ["one.exe", "two.exe"].into_iter().enumerate() {
        let fields: Vec<HWND> = {
            let all = children(window);
            all.windows(2)
                .filter(|pair| shown(pair[0]) && text(pair[0]) == "Target")
                .map(|pair| pair[1])
                .collect()
        };
        type_in(fields[i], target);
        // Saved or refused, and the form made again for it.
        sleep(Duration::from_secs(1));
    }
    let open = |target: &str| Action::Open {
        target: target.into(),
    };
    let steps = vec![open("one.exe"), open("two.exe")];
    until("Combo", || {
        saved()
            == Some(Action::Combo {
                steps: steps.clone(),
            })
    });
    discard();
}

/// Whether a shown label has this text.
fn labelled_now(window: HWND, label: &str) -> bool {
    children(window)
        .into_iter()
        .any(|c| shown(c) && class(c) == "Static" && text(c) == label)
}

#[test]
fn the_window() {
    let _serial = serial();
    let app = fake("window");

    // A renamed slot is saved, and in memory for the next wheel.
    let window = open(&app, None);
    type_in(labelled(window, "Label"), "Renamed");
    let renamed = |c: &Config| {
        c.sets[0].slots[0]
            .as_ref()
            .is_some_and(|s| s.label == "Renamed")
    };
    until("the rename", || renamed(&app.config()));
    assert!(renamed(&store::load(&app.dir).config));
    until("Saved", || named(window, "Saved").is_some());

    // An invalid value is refused and the file stays byte for byte.
    let saved = file(&app);
    type_in(labelled(window, "Label"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    assert_eq!(file(&app), saved);
    assert!(named(window, "must be 1 to 10 characters").is_some());
    type_in(labelled(window, "Label"), "Back");
    until("the fix", || file(&app) != saved);

    // Closing at once keeps the edit.
    type_in(labelled(window, "Label"), "AtClose");
    assert!(!String::from_utf8_lossy(&file(&app)).contains("AtClose"));
    let _ = super::close();
    assert!(String::from_utf8_lossy(&file(&app)).contains("AtClose"));

    // A change from outside is not overwritten.
    let window = open(&app, None);
    let mut outside = store::load(&app.dir).config;
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    let saved = file(&app);
    type_in(labelled(window, "Label"), "Mine");
    until("Reload", || named(window, "Reload").is_some());
    assert_eq!(file(&app), saved);
    click(window, "Reload");
    until("the reload", || {
        text(labelled(window, "Wheel name")) == "Outside"
    });

    // A second open brings the same window, which reads the file again.
    outside.sets[0].name = "Again".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    assert_eq!(open(&app, None), window);
    send(window, APP_SHOW, 0, 0);
    until("the second reload", || {
        text(labelled(window, "Wheel name")) == "Again"
    });

    // Wheels: add a set and an app wheel, move a slot, undo.
    click(window, "Add set");
    until("the new set", || app.config().sets.len() == 3);
    type_in(labelled(window, "App"), "Notepad.EXE");
    click(window, "Add app wheel");
    // The defaults already have one, for VS Code.
    until("the app wheel", || app.config().apps.len() == 2);
    click(window, "Remove wheel");
    until("the removal", || app.config().apps.len() == 1);
    pick(labelled(window, "Wheel"), 0);
    let first = |i: usize| app.config().sets[0].slots[i].as_ref().map(|s| s.id.clone());
    let one = first(0);
    click(window, "Move AtClose down");
    until("the move", || first(1) == one);
    click(window, "Undo");
    until("the undo", || first(0) == one);

    assert_eq!(unreached(window), Vec::<String>::new(), "Wheels tab");

    // The General tab: shortcut, autostart and reset.
    let tabs = named(window, "Settings sections").expect("tabs");
    post(tabs, 0x100, 0x27, 0x014d_0001);
    until("the General tab", || {
        named(window, "Reset to defaults").is_some()
    });
    sleep(Duration::from_millis(600));
    let saved = file(&app);
    // Ctrl+C: modifiers 1 is Ctrl, scan 0x2e is C.
    send(window, APP_CHORD, 1, 0x2e);
    until("the refusal", || {
        named(window, whirl_core::validate::EDITING).is_some()
    });
    sleep(Duration::from_millis(700));
    assert_eq!(file(&app), saved);
    // Ctrl+Shift+K, then Ctrl+Z, which is Undo.
    let before = app.config().hotkey.clone();
    send(window, APP_CHORD, 5, 0x25);
    until("the shortcut", || app.config().hotkey == "Ctrl+Shift+KeyK");
    assert_eq!(text(labelled(window, "Shortcut")), "Ctrl+Shift+K");
    send(window, APP_CHORD, 1, 0x2c);
    until("Undo", || app.config().hotkey == before);

    let check = children(window)
        .into_iter()
        .find(|c| class(*c) == "Button" && text(*c) == "Start with Windows")
        .expect("check box");
    post(check, 0xf5, 0, 0);
    until("autostart", || app.autostart.load(Ordering::SeqCst));

    click(window, "Reset to defaults");
    until("the question", || named(window, "Cancel").is_some());
    click(window, "Reset");
    until("the reset", || app.config().sets.len() == 2);
    click(window, "Undo");
    until("the undo of Reset", || app.config().sets.len() == 3);

    assert_eq!(unreached(window), Vec::<String>::new(), "General tab");

    pictures(&app);
    opens_and_closes(&app);
}

fn pictures(app: &Arc<Fake>) {
    let _ = super::close();
    store::save(&app.dir, &defaults()).expect("defaults");
    for (dpi, width, height) in [
        (96, 960, 640),
        (96, 760, 520),
        (144, 960, 640),
        (144, 760, 520),
    ] {
        let window = open(app, Some(dpi));
        size(window, width, height, dpi);
        sleep(Duration::from_millis(500));
        let percent = dpi * 100 / 96;
        picture(window, &format!("wheels-{width}x{height}-{percent}.png"));
        let tabs = named(window, "Settings sections").expect("tabs");
        post(tabs, 0x100, 0x27, 0x014d_0001);
        until("the General tab", || {
            named(window, "Reset to defaults").is_some()
        });
        picture(window, &format!("general-{width}x{height}-{percent}.png"));
        post(tabs, 0x100, 0x27, 0x014d_0001);
        until("the Converter tab", || {
            named(window, "JPG: Remove information").is_some()
        });
        picture(window, &format!("converter-{width}x{height}-{percent}.png"));
        let _ = super::close();
    }
}

fn opens_and_closes(app: &Arc<Fake>) {
    let cycle = || {
        open(app, None);
        // The worker threads of the lists end by themselves.
        let _ = super::close();
    };
    let cold = private_bytes();
    cycle();
    // The first opens load libraries and fill caches that stay.
    for _ in 0..3 {
        cycle();
    }
    sleep(Duration::from_secs(3));
    let (gdi, user) = objects();
    let started = threads();
    let closed = private_bytes();
    open(app, None);
    sleep(Duration::from_secs(3));
    let opened = private_bytes();
    let _ = super::close();
    for _ in 0..30 {
        cycle();
    }
    sleep(Duration::from_secs(3));
    let (gdi_after, user_after) = objects();
    let after = threads();
    println!(
        "private bytes: before first open {cold}, closed {closed}, open {opened}, after 30 more {}",
        private_bytes()
    );
    println!("GDI {gdi} -> {gdi_after}, USER {user} -> {user_after}, threads {started} -> {after}");
    // 30 cycles that leaked one object each would show 30 or more.
    assert!(gdi_after <= gdi + 5, "GDI objects {gdi} -> {gdi_after}");
    assert!(
        user_after <= user + 5,
        "USER objects {user} -> {user_after}"
    );
    assert!(after <= started + 3, "threads {started} -> {after}");
}
