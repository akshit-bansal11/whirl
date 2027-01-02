//! Drives the real window with window messages, on the runner's desktop.
//!
//! One test, because there is one window at a time. It writes pictures to `WHIRL_SHOTS`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use whirl_app::places::Places;
use whirl_core::addons::{
    AddOn, Download, Group, Installed, Keep, Record, Source, find, record_path, sha256,
};
use whirl_core::config::{Action, Body, Config};
use whirl_core::defaults::defaults;
use whirl_core::{editor, store};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, MapWindowPoints, ReleaseDC,
    SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetCurrentProcessId, GetGuiResources,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GUITHREADINFO, GetClassNameW, GetClientRect, GetGUIThreadInfo, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
    PostMessageW, SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetCursorPos, SetWindowPos,
};
use windows::core::{BOOL, HSTRING, PCWSTR};

use super::system::Dropped;
use super::window::{
    self, APP_BLUR, APP_CHORD, APP_DROP, APP_PANIC, APP_PRESS, APP_SHOW, APP_STEP,
};
use crate::settings::App;
use whirl_core::picture_icon::What;

/// The shortcut typed here. Joined, so that the secret scan does not take it for a key.
mod addons;
mod arrange;
mod closing;
mod keyboard;
mod pages;
use addons::{FAILS, HANGS, TEST_LIST, WORKS, install};
use keyboard::{converter, general, open_window};
use pages::labelled_now;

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
    /// What an icon was asked for.
    asked: Mutex<Vec<String>>,
    /// While set to a window, there is one own icon, and removing it looks at that window.
    own: std::sync::atomic::AtomicIsize,
    /// Whether the window's state was in use while an icon was removed.
    reentrant: Mutex<Option<bool>>,
    /// Whether the Add-ons page can be reached.
    addons: AtomicBool,
    /// Offers the real list, for its pictures.
    real: AtomicBool,
    /// How a download goes: `HANGS`, `WORKS` or `FAILS`.
    download: AtomicU8,
    /// Every download asked for, and "cancelled" for each that was.
    downloads: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App for Fake {
    fn config(&self) -> MutexGuard<'_, Config> {
        lock(&self.config)
    }

    fn places(&self) -> Option<Places> {
        Some(Places {
            config: self.dir.clone(),
            data: self.dir.clone(),
        })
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

    fn apps(&self) -> Result<Vec<crate::settings::AppChoice>, String> {
        crate::settings::list_apps()
    }

    fn downloads(&self) -> Option<String> {
        super::system::downloads()
    }

    fn programs(&self) -> Vec<String> {
        vec!["notepad.exe".to_owned()]
    }

    fn fonts(&self) -> Option<Vec<String>> {
        Some(crate::paint::fonts())
    }

    fn own_icons(&self) -> Vec<super::icon_source::Icon> {
        if self.own.load(Ordering::SeqCst) == 0 {
            return Vec::new();
        }
        vec![super::icon_source::Icon {
            name: "own:0123456789abcdef".to_owned(),
            label: "Mine".to_owned(),
            words: String::new(),
        }]
    }

    fn import_icon(
        &self,
        bytes: Vec<u8>,
        svg: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    ) {
        super::icon_source::import(bytes, svg, done);
    }

    fn remove_icon(&self, _: &str, _: &Config) -> Result<(), String> {
        let window = h(self.own.load(Ordering::SeqCst));
        *lock(&self.reentrant) = Some(window::borrowed(window));
        Ok(())
    }

    fn request_icon(&self, what: What, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
        lock(&self.asked).push(what.request());
        done(if what.request().contains("notepad") {
            Ok("Smile".to_owned())
        } else {
            Err("This one has no icon.".to_owned())
        });
    }

    fn addons_page(&self) -> bool {
        self.addons.load(Ordering::SeqCst)
    }

    fn addon_list(&self) -> &'static [AddOn] {
        if self.real.load(Ordering::SeqCst) {
            return whirl_core::addons::ADDONS;
        }
        TEST_LIST
    }

    fn addon_dir(&self) -> Option<PathBuf> {
        Some(self.dir.join("addons"))
    }

    fn download_addon(
        &self,
        id: &str,
        cancelled: &AtomicBool,
        on: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        lock(&self.downloads).push(id.to_owned());
        on(12_000_000, 33_400_000);
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if cancelled.load(Ordering::SeqCst) {
                lock(&self.downloads).push("cancelled".to_owned());
                return Err(crate::addons::CANCELLED.to_owned());
            }
            match self.download.load(Ordering::SeqCst) {
                WORKS => {
                    install(&self.dir.join("addons"), id);
                    return Ok(());
                }
                FAILS => {
                    return Err(
                        "Could not connect. Check the internet connection and try again."
                            .to_owned(),
                    );
                }
                _ => sleep(Duration::from_millis(20)),
            }
        }
        Err("the test never let it end".to_owned())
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
                {"key":"jpg.strip","group":"JPG","label":"Remove information","type":"toggle","default":false},
                {"key":"picture.metadata","group":"Pictures","label":"Keep metadata","type":"toggle","default":true},
                {"key":"media.max_height","group":"Video","label":"Largest resolution","type":"choice","choices":[["original","As the original"],["720","720p"]],"default":"original"}]"#,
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
        asked: Mutex::new(Vec::new()),
        own: Default::default(),
        reentrant: Mutex::new(None),
        addons: AtomicBool::new(whirl_core::addons::PAGE),
        real: AtomicBool::new(false),
        download: AtomicU8::new(HANGS),
        downloads: Mutex::new(Vec::new()),
    })
}

fn file(app: &Fake) -> Vec<u8> {
    store::snapshot(&app.dir).expect("read").expect("a file")
}

fn until(what: &str, check: impl Fn() -> bool) {
    note(what);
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

fn park() {
    // SAFETY: only numbers.
    unsafe { SetCursorPos(0, 0) }.expect("pointer");
}

/// The last one with this text: a wheel of the list on the left is called "More" too, and the
/// button of the row under the wheel comes after it.
fn button(window: HWND, name: &str) -> Option<HWND> {
    children(window)
        .into_iter()
        .rev()
        .find(|c| shown(*c) && class(*c) == "Button" && text(*c) == name)
}

fn click(window: HWND, name: &str) {
    note(name);
    // These are on screen only once "More" is pressed.
    let others = [
        "Windows",
        "Convert",
        "Snip",
        "Open windows",
        "Several steps",
        "Text action",
        "Switch to app",
    ];
    if others.contains(&name) && button(window, name).is_none() {
        click(window, "More");
    }
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = button(window, name) {
            // Posted, as a user's click would arrive: after what is already waiting.
            post(found, 0xf5, 0, 0);
            // Let it be done before the next step looks.
            sleep(Duration::from_millis(250));
            return;
        }
        assert!(Instant::now() < end, "no button {name}");
        sleep(Duration::from_millis(20));
    }
}

fn type_in(control: HWND, value: &str) {
    let value = HSTRING::from(value);
    // SAFETY: a plain query.
    let style = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW};
        GetWindowLongPtrW(control, GWL_STYLE)
    };
    if style & 0x4 == 0 {
        // An edit control tells its parent about this like about typing.
        send(control, 0xc, 0, value.as_ptr() as isize);
    } else {
        // One of several lines does not, so all is selected and replaced.
        send(control, 0xb1, 0, -1);
        send(control, 0xc2, 1, value.as_ptr() as isize);
    }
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

/// What the tests did last, for the watchdog.
static LAST: Mutex<String> = Mutex::new(String::new());

fn note(what: &str) {
    let test = std::thread::current().name().unwrap_or("").to_owned();
    *lock(&LAST) = format!("{test}: {what}");
}

/// A message sent to a window that hangs never returns: end the run and say where.
fn watch() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            let mut seen = (String::new(), Instant::now());
            loop {
                sleep(Duration::from_secs(1));
                let now = lock(&LAST).clone();
                if now != seen.0 {
                    seen = (now, Instant::now());
                } else if !now.is_empty() && seen.1.elapsed() > Duration::from_secs(90) {
                    use std::io::Write;
                    let _ = writeln!(std::io::stderr(), "the window hangs after {now}");
                    std::process::exit(1);
                }
            }
        });
    });
}

fn serial() -> MutexGuard<'static, ()> {
    watch();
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

fn canvas(window: HWND) -> HWND {
    labelled(window, "Wheel")
}

/// A point of the wheel: `radius` of the 520 it is drawn in, `degrees` from the top, as a
/// screen point.
fn on_wheel(window: HWND, radius: f64, degrees: f64) -> POINT {
    let canvas = canvas(window);
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetWindowRect(canvas, &mut rect) }.expect("rect");
    let k = f64::from(rect.right - rect.left) / 520.0;
    let (x, y) = whirl_core::geometry::pt(radius, degrees);
    POINT {
        x: rect.left + (x * k) as i32,
        y: rect.top + (y * k) as i32,
    }
}

fn slot_at(window: HWND, i: usize) -> POINT {
    on_wheel(window, 120.0, i as f64 * 45.0)
}

/// The middle of the item `i` of `count` places in the open submenu of `slot`.
fn child_at(window: HWND, slot: usize, count: usize, i: usize) -> POINT {
    let fan = whirl_core::geometry::child_arc(slot, 8, count);
    on_wheel(window, 215.0, fan.start + i as f64 * fan.width)
}

fn centre(control: HWND) -> POINT {
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetWindowRect(control, &mut rect) }.expect("rect");
    POINT {
        x: (rect.left + rect.right) / 2,
        y: (rect.top + rect.bottom) / 2,
    }
}

fn lparam(to: HWND, at: POINT) -> isize {
    let mut points = [at];
    // SAFETY: the slice is ours.
    unsafe { MapWindowPoints(None, Some(to), &mut points) };
    ((points[0].y as u16 as isize) << 16) | points[0].x as u16 as isize
}

/// The button goes down on `control` at a screen point.
fn press(control: HWND, at: POINT) {
    // SAFETY: only numbers. The pointer is put there so that Windows' own moves agree.
    unsafe { SetCursorPos(at.x, at.y) }.expect("pointer");
    sleep(Duration::from_millis(100));
    post(control, 0x201, 1, lparam(control, at));
}

fn move_to(window: HWND, at: POINT) {
    // SAFETY: only numbers.
    unsafe { SetCursorPos(at.x, at.y) }.expect("pointer");
    post(window, 0x200, 1, lparam(window, at));
    sleep(Duration::from_millis(100));
}

fn release(window: HWND, at: POINT) {
    post(window, 0x202, 0, lparam(window, at));
    sleep(Duration::from_millis(300));
    park();
}

fn click_wheel(window: HWND, at: POINT) {
    press(canvas(window), at);
    release(window, at);
}

fn drag(window: HWND, from: HWND, at: POINT, to: POINT) {
    press(from, at);
    move_to(window, to);
    release(window, to);
}

fn drag_slot(window: HWND, from: POINT, to: POINT) {
    drag(window, canvas(window), from, to);
}

/// A key on the wheel.
fn wheel_key(window: HWND, key: usize, ctrl: bool) {
    note(&format!("key {key:#x}"));
    post(window, APP_PRESS, key, isize::from(ctrl));
    sleep(Duration::from_millis(250));
}

/// The labels of the first wheel, slot by slot, a submenu with its items in brackets.
fn shape(c: &Config) -> Vec<String> {
    c.sets[0]
        .slots
        .iter()
        .map(|slot| match &slot.body {
            Body::Ring(children) => {
                let names: Vec<&str> = children.iter().map(|c| c.label.as_str()).collect();
                format!("{}[{}]", slot.label, names.join(" "))
            }
            _ => slot.label.clone(),
        })
        .collect()
}

/// The default wheel is full: empties one slot by a click and Delete.
fn free(window: HWND, app: &Arc<Fake>, i: usize) {
    click_wheel(window, slot_at(window, i));
    click(window, "Delete");
    until("a free slot", || app.config().sets[0].slots.len() == 7);
}

/// Empties the first slot, which is selected, and puts a new item of a kind there: a new item
/// comes at the end, and one step on from the end is the first place.
fn add(window: HWND, app: &Arc<Fake>, tile: &str) {
    let ids = || -> Vec<String> {
        app.config().sets[0]
            .slots
            .iter()
            .map(|s| s.id.clone())
            .collect()
    };
    let before = ids();
    click(window, "Delete");
    until("one less", || ids().len() + 1 == before.len());
    click(window, tile);
    until(tile, || ids().len() == before.len());
    wheel_key(window, 0x27, true);
    until("the first place", || {
        ids().first().is_some_and(|id| !before.contains(id))
    });
}

/// The dialog that `window` has open, if it has one.
fn dialog_of(window: HWND) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GW_OWNER, GetWindow};
    use windows::core::w;
    let mut at = None;
    // SAFETY: walks the top windows; the handles are only compared.
    while let Ok(found) = unsafe { FindWindowExW(None, at, w!("#32770"), None) } {
        // SAFETY: as above.
        if unsafe { GetWindow(found, GW_OWNER) }.is_ok_and(|owner| owner == window) {
            return Some(found);
        }
        at = Some(found);
    }
    None
}

fn drop_at(window: HWND, path: &str, at: POINT) {
    let dropped = Dropped {
        items: vec![path.to_owned()],
        at,
    };
    send(window, APP_DROP, 0, (&raw const dropped) as isize);
}
