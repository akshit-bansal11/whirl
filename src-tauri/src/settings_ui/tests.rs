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

#[test]
fn escape_and_tab_leave_the_paste_field() {
    let _serial = serial();
    let app = fake("paste");
    let window = open(&app, None);
    add(window, &app, "Text");
    until("the field", || labelled_now(window, "Text to paste"));
    // An empty name cannot be saved.
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    let field = labelled(window, "Text to paste");
    focus_on(window, field);
    // Escape closes the window, which asks first here. Escape again goes back to editing.
    key(field, 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    key(named(window, "Keep editing").expect("keep"), 0x1b);
    until("the question to go", || {
        named(window, "Keep editing").is_none()
    });
    let field = labelled(window, "Text to paste");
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
fn escape_closes_from_any_page_and_field_and_keeps_the_edit() {
    let _serial = serial();
    let app = fake("escape");

    // At once after typing: the pending edit is written first.
    let window = open(&app, None);
    let field = labelled(window, "Name");
    focus_on(window, field);
    type_in(field, "AtEscape");
    key(field, 0x1b);
    until("the window to close", || !open_window(window));
    assert_eq!(label_of(&store::load(&app.dir).config), "AtEscape");
    assert!(super::close());

    // Another page. In the shortcut field Escape only leaves recording.
    let window = open(&app, None);
    general(window);
    let shortcut = labelled(window, "Open Whirl with");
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
    c.sets[0]
        .slots
        .first()
        .map(|s| s.label.clone())
        .unwrap_or_default()
}

#[test]
fn an_edit_that_cannot_be_saved_is_asked_about() {
    let _serial = serial();
    let app = fake("ask");
    let window = open(&app, None);
    type_in(labelled(window, "Name"), "");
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
    type_in(labelled(window, "Name"), "Good");
    // The form is made again when the error under the field goes.
    until("the error to go", || {
        named(window, "must be 1 to 10 characters").is_none()
    });
    type_in(labelled(window, "Name"), "");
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
    click(window, "General");
    until("the General page", || {
        button(window, "Reset wheels...").is_some()
    });
}

fn converter(window: HWND) {
    click(window, "Converter");
}

#[test]
fn a_held_key_and_a_second_click_do_nothing() {
    let _serial = serial();
    let app = fake("repeat");
    let window = open(&app, None);
    click(window, "+ New wheel");
    until("the question", || button(window, "Everyday").is_some());
    let add = button(window, "Everyday").expect("add");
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
fn the_converter_page_stores_what_differs_from_the_default() {
    let _serial = serial();
    let app = fake("converter");
    app.slow.store(true, Ordering::SeqCst);
    let window = open(&app, None);
    converter(window);
    until("the wait", || {
        named(window, "Reading the options").is_some()
    });
    app.slow.store(false, Ordering::SeqCst);
    click(window, "All options");
    until("the options", || {
        button(window, "JPG: Remove information").is_some()
    });
    click(window, "JPG: Remove information");
    until("the choice to be stored", || {
        app.config().convert.get("jpg.strip") == Some(&true.into())
    });
    click(window, "JPG: Remove information");
    until("the default to be left out", || {
        app.config().convert.is_empty()
    });
    // The usual four, at the top.
    click(window, "Remove photo location and camera info");
    until("no metadata", || {
        app.config().convert.get("picture.metadata") == Some(&false.into())
    });
    pick(labelled(window, "Picture quality"), 2);
    until("small files", || {
        app.config().convert.get("jpg.quality") == Some(&55.into())
    });
    pick(labelled(window, "Video size"), 1);
    until("720p", || {
        app.config().convert.get("media.max_height") == Some(&"720".into())
    });
    let _ = super::close();
}

#[test]
fn an_open_list_changes_nothing_until_accepted() {
    let _serial = serial();
    let app = fake("list");
    let window = open(&app, None);
    add(window, &app, "Windows");
    let list = labelled(window, "Does what?");
    focus_on(window, list);
    let before = app.config().clone();
    let row = || send(list, 0x147, 0, 0);
    let was = row();
    // Open, one row down, Escape.
    send(list, 0x14f, 1, 0);
    key(list, 0x28);
    until("the row", || row() == was + 1);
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
    key(list, 0x28);
    until("the row", || row() == was + 1);
    key(list, 0xd);
    until("the choice", || *app.config() != before);
    let _ = super::close();
}

#[test]
fn the_keyboard_comes_back_to_where_it_was() {
    let _serial = serial();
    let app = fake("activate");
    let window = open(&app, None);
    let add = button(window, "+ New wheel").expect("add");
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
    type_in(labelled(window, "Name"), "Spoken");
    until("Saved", || said("Saved"));
    type_in(labelled(window, "Name"), "");
    until("the error", || {
        said("Not saved") && said("must be 1 to 10 characters")
    });
    type_in(labelled(window, "Name"), "Fixed");
    until("the fix", || label_of(&app.config()) == "Fixed");
    // What is selected is said too.
    wheel_key(window, 0x27, false);
    until("the item", || said("Item 2 of 8, "));
    let _ = super::close();
}

#[test]
fn the_selection_follows_a_moved_item() {
    let _serial = serial();
    let app = fake("move");
    let window = open(&app, None);
    let one = shape(&app.config());
    // Ctrl+Right moves the submenu to the second slot, and again from there.
    wheel_key(window, 0x27, true);
    until("the move", || shape(&app.config())[1] == one[0]);
    wheel_key(window, 0x27, true);
    until("the next move", || shape(&app.config())[2] == one[0]);
    wheel_key(window, 0x25, true);
    wheel_key(window, 0x25, true);
    add(window, &app, "Several steps");
    click(window, "Add step");
    until("three steps", || button(window, "Delete step 3").is_some());
    // A step dragged from the third place to the first stays selected.
    post(window, APP_STEP, 2, 0);
    until("the step", || button(window, "Delete step 1").is_some());
    // The new step is empty, so closing would ask.
    discard();
}

#[test]
fn the_mouse_arranges_the_wheel() {
    let _serial = serial();
    let app = fake("mouse");
    let window = open(&app, None);
    free(window, &app, 5);
    let first = shape(&app.config());
    // A place `i` items round a wheel of the seven that are left.
    let at = |i: f64| on_wheel(window, 120.0, i * 360.0 / 7.0);
    // A click selects; on a submenu it opens the ring, again it closes it.
    let rows = || send(canvas(window), 0x18b, 0, 0);
    assert_eq!(rows(), 8);
    click_wheel(window, at(0.0));
    until("the ring", || rows() > 8);
    click_wheel(window, at(0.0));
    until("the ring to close", || rows() == 8);
    // Dragged past the middle of the next one, it goes behind it.
    drag_slot(window, at(2.0), at(3.4));
    until("the move", || {
        let now = shape(&app.config());
        now[2] == first[3] && now[3] == first[2]
    });
    click(window, "Undo");
    until("the undo of a drag", || shape(&app.config()) == first);
    // Onto the bin, it is deleted and the gap closes; Ctrl+Z brings it back.
    let bin = centre(button(window, "Bin").expect("bin"));
    drag_slot(window, at(2.0), bin);
    until("the bin", || shape(&app.config()).len() == 6);
    send(window, APP_CHORD, 1, 0x2c);
    until("Ctrl+Z", || shape(&app.config()) == first);
    // Escape cancels a drag.
    press(canvas(window), at(2.0));
    move_to(window, at(3.4));
    key(canvas(window), 0x1b);
    sleep(Duration::from_millis(300));
    release(window, at(3.4));
    assert_eq!(shape(&app.config()), first);
    assert!(button(window, "Bin").is_some(), "Escape closed the window");
    // A new item from the row, dropped between two, goes there.
    let tile = button(window, "Text").expect("tile");
    drag(window, tile, centre(tile), at(3.6));
    until("the new item", || shape(&app.config())[4] == "Text");
    assert_eq!(shape(&app.config())[5], first[4]);
    click(window, "Undo");
    until("the undo", || shape(&app.config()) == first);
    // Resting on a submenu opens it, and the item can be dropped on its ring.
    click(window, "More");
    let tile = button(window, "Snip").expect("tile");
    press(tile, centre(tile));
    move_to(window, at(0.0));
    until("the ring to open", || rows() > 8);
    let count = usize::try_from(rows() - 8).expect("count");
    let fan = whirl_core::geometry::child_arc(0, 7, count);
    let front = on_wheel(window, 215.0, fan.start - 0.3 * fan.width);
    move_to(window, front);
    release(window, front);
    until("inside", || shape(&app.config())[0].contains("[Snip "));
    // And out again, between two items of the wheel.
    let count = usize::try_from(rows() - 8).expect("count");
    drag_slot(window, child_at(window, 0, count, 0), at(1.6));
    until("out", || shape(&app.config())[2] == "Snip");
    let _ = super::close();
}

#[test]
fn the_keyboard_arranges_the_wheel() {
    let _serial = serial();
    let app = fake("keys");
    let window = open(&app, None);
    free(window, &app, 5);
    for _ in 0..5 {
        wheel_key(window, 0x25, false);
    }
    focus_on(window, canvas(window));
    let rows = || send(canvas(window), 0x18b, 0, 0);
    let selected = || send(canvas(window), 0x188, 0, 0);
    // Enter opens the ring, Down closes it, Up opens it again.
    key(canvas(window), 0xd);
    until("Enter", || rows() > 8 && selected() == 8);
    wheel_key(window, 0x28, false);
    until("Down", || rows() == 8 && selected() == 1);
    wheel_key(window, 0x26, false);
    until("Up", || rows() > 8);
    wheel_key(window, 0x28, false);
    wheel_key(window, 0x27, false);
    until("Right", || selected() == 2);
    let before = shape(&app.config());
    // Delete, then Ctrl+D.
    key(canvas(window), 0x2e);
    until("Delete", || shape(&app.config()).len() == 6);
    // A held Delete removes no more.
    post(canvas(window), 0x100, 0x2e, 1 << 30);
    sleep(Duration::from_millis(1000));
    assert_eq!(shape(&app.config()).len(), 6);
    click(window, "Undo");
    until("Undo", || shape(&app.config()) == before);
    wheel_key(window, 0x44, true);
    until("Ctrl+D", || {
        shape(&app.config())
            .iter()
            .filter(|s| **s == before[1])
            .count()
            == 2
    });
    // Enter on an item of the row adds it at the end.
    key(canvas(window), 0x2e);
    until("one less", || shape(&app.config()).len() == 7);
    sleep(Duration::from_millis(500));
    click(window, "More");
    let tile = button(window, "Snip").expect("tile");
    focus_on(window, tile);
    key(tile, 0xd);
    until("the item", || {
        let now = shape(&app.config());
        now.len() == 8 && now.last().is_some_and(|s| s == "Snip")
    });
    // Escape closes the icon grid first, then the window, writing what is pending.
    click(window, "Change icon");
    until("the grid", || named(window, "Search icons").is_some());
    key(focused(window), 0x1b);
    until("the grid to close", || {
        named(window, "Search icons").is_none()
    });
    type_in(labelled(window, "Name"), "AtEsc");
    let name = labelled(window, "Name");
    focus_on(window, name);
    key(name, 0x1b);
    until("the window to go", || {
        // SAFETY: a plain query.
        !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
    });
    assert!(String::from_utf8_lossy(&file(&app)).contains("AtEsc"));
    let _ = super::close();
}

#[test]
fn a_dropped_file_and_picked_icons() {
    let _serial = serial();
    let app = fake("drop");
    let window = open(&app, None);
    free(window, &app, 5);
    let before = shape(&app.config());
    let dropped = Dropped {
        items: vec![r"C:\Menu\Sketcher.lnk".to_owned()],
        at: on_wheel(window, 120.0, 3.6 * 360.0 / 7.0),
    };
    send(window, APP_DROP, 0, (&raw const dropped) as isize);
    until("the dropped item", || shape(&app.config())[4] == "Sketcher");
    click(window, "Undo");
    until("the undo", || shape(&app.config()) == before);

    // A new app gets its own icon, in the same step.
    click(window, "Delete");
    until("one less", || app.config().sets[0].slots.len() == 6);
    click(window, "App");
    let icon = |app: &Arc<Fake>| {
        app.config().sets[0]
            .slots
            .last()
            .map(|s| s.icon.clone())
            .unwrap_or_default()
    };
    until("its icon", || icon(&app) == "Smile");
    click(window, "Undo");
    until("one step", || app.config().sets[0].slots.len() == 6);

    // One that has none says so.
    click(window, "Website");
    // A new website item asks nothing until it has an address of its own.
    send(window, 0x6, 1, 0);
    focus_on(window, labelled(window, "Address"));
    type_in(labelled(window, "Address"), "https://example.org");
    key(labelled(window, "Address"), 0x9);
    until("the reason", || {
        named(window, "This one has no icon.").is_some()
    });

    // The grid: search, and pick with the keyboard.
    click(window, "Change icon");
    until("the grid", || named(window, "Search icons").is_some());
    assert!(button(window, "Automatic").is_some());
    assert!(button(window, "Choose file...").is_some());
    assert!(button(window, "Paste SVG").is_some());
    type_in(labelled(window, "Search icons"), "moon");
    sleep(Duration::from_millis(500));
    let grid = children(window)
        .into_iter()
        .find(|c| shown(*c) && class(*c) == "ListBox" && *c != canvas(window))
        .expect("grid");
    assert_eq!(send(grid, 0x18b, 0, 0), 1);
    // Enter goes to whatever has the keyboard, as in any dialog.
    focus_on(window, grid);
    send(grid, 0x186, 0, 0);
    key(grid, 0xd);
    until("the icon", || icon(&app) == "lib:moon");
    let _ = super::close();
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
    assert!(button(window, "Mine").is_some());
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
    // 20 units at 150 %, inside the 32 of the drawn frame, so the text is in the middle.
    assert_eq!(frame(labelled(window, "Name")).1, 30);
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
    let saved = || {
        store::load(&app.dir).config.sets[0]
            .slots
            .first()
            .and_then(|slot| match &slot.body {
                Body::Action(action) => Some(action.clone()),
                _ => None,
            })
    };
    // The kind of each item, its field, what is typed, and what must be in the file.
    let typed: [(&str, &str, &str, Action); 7] = [
        (
            "App",
            "Program or shortcut",
            "calc.exe",
            Action::Open {
                target: "calc.exe".into(),
            },
        ),
        (
            "File or folder",
            "Which file or folder?",
            "shell:Desktop",
            Action::Open {
                target: "shell:Desktop".into(),
            },
        ),
        (
            "Website",
            "Address",
            "https://example.org",
            Action::Open {
                target: "https://example.org".into(),
            },
        ),
        (
            "Command",
            "Command line",
            "echo hi",
            Action::Run {
                command: "echo hi".into(),
            },
        ),
        (
            "Switch to app",
            "Program",
            "code.exe",
            Action::Switch {
                exe: "code.exe".into(),
            },
        ),
        (
            "Text",
            "Text to paste",
            "hello",
            Action::Paste {
                text: "hello".into(),
            },
        ),
        (
            "Shortcut",
            "Or type them. Several in a row work too.",
            CHORD,
            Action::Keys { keys: CHORD.into() },
        ),
    ];
    for (tile, field, value, expected) in typed {
        add(window, &app, tile);
        until("the field", || labelled_now(window, field));
        type_in(labelled(window, field), value);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(text(labelled(window, field)), value);
    }
    // Keys can also be pressed.
    focus_on(window, labelled(window, "Keys to press"));
    send(window, APP_CHORD, 5, 0x25);
    until("the recorded keys", || {
        saved()
            == Some(Action::Keys {
                keys: "Ctrl+Shift+K".into(),
            })
    });
    let picked: [(&str, &str, Action); 3] = [
        (
            "Windows",
            "Does what?",
            Action::System {
                command: editor::SYSTEM_COMMANDS[1].0,
            },
        ),
        (
            "Text action",
            "Does what with the text?",
            Action::Text {
                op: editor::TEXT_OPS[1].0,
            },
        ),
        (
            "Convert",
            "Which file?",
            Action::Convert {
                source: editor::CONVERT_SOURCES[1].0,
            },
        ),
    ];
    for (tile, field, expected) in picked {
        add(window, &app, tile);
        until("the list", || labelled_now(window, field));
        pick(labelled(window, field), 1);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(send(labelled(window, field), 0x147, 0, 0), 1);
    }
    add(window, &app, "Snip");
    until("Snip", || saved() == Some(Action::Snip));
    // A new combo has two steps; a step's kind is picked from a list.
    add(window, &app, "Several steps");
    until("the steps", || button(window, "Add step").is_some());
    pick(labelled(window, "Step 1 does"), 1);
    until("the command", || labelled_now(window, "Command line"));
    type_in(labelled(window, "Command line"), "echo one");
    let steps = vec![
        Action::Run {
            command: "echo one".into(),
        },
        Action::Open {
            target: "shell:Downloads".into(),
        },
    ];
    until("Combo", || {
        saved()
            == Some(Action::Combo {
                steps: steps.clone(),
            })
    });
    let _ = super::close();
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
    type_in(labelled(window, "Name"), "Renamed");
    let renamed = |c: &Config| {
        c.sets[0]
            .slots
            .first()
            .is_some_and(|s| s.label == "Renamed")
    };
    until("the rename", || renamed(&app.config()));
    assert!(renamed(&store::load(&app.dir).config));
    until("Saved", || named(window, "Saved").is_some());

    // An invalid value is refused and the file stays byte for byte.
    let saved = file(&app);
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    assert_eq!(file(&app), saved);
    assert!(named(window, "must be 1 to 10 characters").is_some());
    type_in(labelled(window, "Name"), "Back");
    until("the fix", || file(&app) != saved);

    // Closing at once keeps the edit.
    type_in(labelled(window, "Name"), "AtClose");
    assert!(!String::from_utf8_lossy(&file(&app)).contains("AtClose"));
    let _ = super::close();
    assert!(String::from_utf8_lossy(&file(&app)).contains("AtClose"));

    // A change from outside is not overwritten.
    let window = open(&app, None);
    let mut outside = store::load(&app.dir).config;
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    let saved = file(&app);
    type_in(labelled(window, "Name"), "Mine");
    until("Reload", || named(window, "Reload").is_some());
    assert_eq!(file(&app), saved);
    click(window, "Reload");
    until("the reload", || button(window, "Outside").is_some());

    // A second open brings the same window, which reads the file again.
    outside.sets[0].name = "Again".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    assert_eq!(open(&app, None), window);
    send(window, APP_SHOW, 0, 0);
    until("the second reload", || button(window, "Again").is_some());

    // Wheels: add a set and an app wheel, move a slot, undo.
    click(window, "+ New wheel");
    click(window, "Everyday");
    until("the new set", || app.config().sets.len() == 3);
    click(window, "+ New wheel");
    click(window, "For one app");
    until("the programs", || labelled_now(window, "Which app?"));
    pick(labelled(window, "Which app?"), 1);
    click(window, "Create wheel");
    // The defaults already have one, for VS Code.
    until("the app wheel", || app.config().apps.len() == 2);
    // The middle of the wheel has its name and Delete wheel.
    click_wheel(window, on_wheel(window, 0.0, 0.0));
    click(window, "Delete wheel");
    until("the removal", || app.config().apps.len() == 1);
    click(window, "Again");
    let first = |i: usize| app.config().sets[0].slots.get(i).map(|s| s.id.clone());
    let one = first(0);
    wheel_key(window, 0x27, true);
    until("the move", || first(1) == one);
    click(window, "Undo");
    until("the undo", || first(0) == one);

    assert_eq!(unreached(window), Vec::<String>::new(), "Wheels");

    // The General page: shortcut, autostart and reset.
    general(window);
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
    assert_eq!(text(labelled(window, "Open Whirl with")), "Ctrl+Shift+K");
    send(window, APP_CHORD, 1, 0x2c);
    until("Undo", || app.config().hotkey == before);

    let check = children(window)
        .into_iter()
        .find(|c| class(*c) == "Button" && text(*c) == "Start with Windows")
        .expect("check box");
    post(check, 0xf5, 0, 0);
    until("autostart", || app.autostart.load(Ordering::SeqCst));

    click(window, "Get website icons from the site");
    until("no website icons", || !app.config().site_icons);
    click(window, "Reset wheels...");
    until("the question", || button(window, "Cancel").is_some());
    click(window, "Reset");
    until("the reset", || app.config().sets.len() == 2);
    click(window, "Undo");
    until("the undo of Reset", || app.config().sets.len() == 3);

    assert_eq!(unreached(window), Vec::<String>::new(), "General");

    pictures(&app);
    wheel_pictures(&app);
    opens_and_closes(&app);
}

fn pictures(app: &Arc<Fake>) {
    let _ = super::close();
    for (width, height) in [(860, 600), (960, 640), (1280, 800)] {
        for dpi in [96, 144] {
            store::save(&app.dir, &defaults()).expect("defaults");
            let window = open(app, Some(dpi));
            size(window, width, height, dpi);
            sleep(Duration::from_millis(500));
            let percent = dpi * 100 / 96;
            let shot = |name: &str| {
                picture(window, &format!("{name}-{width}x{height}-{percent}.png"));
            };
            shot("wheel");
            click_wheel(window, slot_at(window, 3));
            click(window, "Delete");
            shot("deleted");
            send(window, APP_CHORD, 1, 0x2c);
            sleep(Duration::from_millis(300));
            click(window, "More");
            shot("more");
            click(window, "More");
            click_wheel(window, slot_at(window, 0));
            shot("ring");
            press(canvas(window), slot_at(window, 2));
            move_to(window, on_wheel(window, 120.0, 153.0));
            shot("dragging");
            key(canvas(window), 0x1b);
            sleep(Duration::from_millis(300));
            park();
            click_wheel(window, slot_at(window, 2));
            wheel_key(window, 0x25, false);
            wheel_key(window, 0x25, false);
            // An app item, so that the grid has its "Automatic" section.
            add(window, app, "App");
            click(window, "Change icon");
            shot("icons");
            click(window, "Change icon");
            add(window, app, "Shortcut");
            shot("keys");
            click(window, "+ New wheel");
            shot("new-wheel");
            click(window, "For one app");
            shot("new-wheel-app");
            general(window);
            shot("general");
            if let Some(panel) = button(window, "Reset look")
                // SAFETY: a plain query.
                .and_then(|reset| {
                    unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(reset) }.ok()
                })
            {
                // WM_VSCROLL: some lines down to the group's heading, then a page to its end.
                for _ in 0..9 {
                    send(panel, 0x115, 1, 0);
                }
                shot("general-look");
                send(panel, 0x115, 3, 0);
                shot("general-look-end");
            }
            converter(window);
            until("the options", || button(window, "All options").is_some());
            shot("converter");
            click(window, "All options");
            shot("converter-all");
            let _ = super::close();
        }
    }
}

/// The wheel editor itself: none, one, six and ten items, a full submenu, the third level, the
/// mark of a drag and the message of a full level.
fn wheel_pictures(app: &Arc<Fake>) {
    let _ = super::close();
    let item = |i: usize| {
        let mut slot = super::form::Tile::Text.slot();
        slot.label = format!("Item {}", i + 1);
        slot
    };
    let with = |n: usize| {
        let mut config = defaults();
        config.sets[0].slots = (0..n).map(item).collect();
        config
    };
    let mut full = with(4);
    full.sets[0].slots[0] = super::form::Tile::Submenu.slot();
    if let Body::Ring(children) = &mut full.sets[0].slots[0].body {
        let one = children[0].clone();
        *children = (0..10)
            .map(|i| {
                let mut child = one.clone();
                child.id = format!("c{i}");
                child.label = format!("Sub {}", i + 1);
                child
            })
            .collect();
        let under = children[..5].to_vec();
        children[2].action = None;
        children[2].items = under;
    }
    for dpi in [96, 144] {
        let percent = dpi * 100 / 96;
        let look = |name: &str, config: Config, then: &dyn Fn(HWND)| {
            store::save(&app.dir, &config).expect("config");
            *lock(&app.config) = config;
            let window = open(app, Some(dpi));
            size(window, 960, 640, dpi);
            sleep(Duration::from_millis(500));
            then(window);
            sleep(Duration::from_millis(500));
            picture(window, &format!("{name}-{percent}.png"));
            // Ends a drag, if one is left.
            key(canvas(window), 0x1b);
            sleep(Duration::from_millis(200));
            park();
            let _ = super::close();
        };
        look("items-0", with(0), &|_| {});
        look("items-1", with(1), &|_| {});
        look("items-6", with(6), &|_| {});
        look("items-10", with(10), &|_| {});
        look("full-message", with(10), &|window| click(window, "Text"));
        look("drag-mark", with(6), &|window| {
            press(canvas(window), on_wheel(window, 120.0, 0.0));
            move_to(window, on_wheel(window, 120.0, 150.0));
        });
        look("submenu-10", full.clone(), &|window| {
            click_wheel(window, on_wheel(window, 120.0, 0.0));
        });
        look("level-3", full.clone(), &|window| {
            click_wheel(window, on_wheel(window, 120.0, 0.0));
            click_wheel(window, child_at(window, 0, 10, 2));
        });
    }
    store::save(&app.dir, &defaults()).expect("defaults");
    *lock(&app.config) = defaults();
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

#[test]
fn a_site_is_asked_for_only_when_its_field_is_left() {
    let _serial = serial();
    let app = fake("typing");
    let window = open(&app, None);
    add(window, &app, "Website");
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    let field = labelled(window, "Address");
    // SAFETY: the window of the test.
    send(window, 0x6, 1, 0);
    focus_on(window, field);
    for typed in ["https://e", "https://ex", "https://example.org"] {
        type_in(labelled(window, "Address"), typed);
    }
    sleep(Duration::from_millis(1000));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    key(labelled(window, "Address"), 0x9);
    until("the request", || !lock(&app.asked).is_empty());
    assert_eq!(lock(&app.asked).len(), 1);
    assert!(lock(&app.asked)[0].contains("example.org"));
    until("nothing for a shutdown", || !window::holds_valid(window));
    let _ = super::close();
}

#[test]
fn no_site_is_asked_while_the_save_is_refused() {
    let _serial = serial();
    let app = fake("unsaved");
    let window = open(&app, None);
    free(window, &app, 5);
    lock(&app.asked).clear();
    // The file changes outside, so the save is refused.
    let mut outside = lock(&app.config).clone();
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    drop_at(window, "https://example.org", slot_at(window, 5));
    until("the refusal", || named(window, "Not saved").is_some());
    sleep(Duration::from_millis(700));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Close without saving");
    assert!(super::close());
}

#[test]
fn a_second_escape_discards_a_refused_address() {
    let _serial = serial();
    let app = fake("refused");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    key(labelled(window, "Address"), 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    key(focused(window), 0x1b);
    until("the window to close", || !open_window(window));
    assert!(super::close());
}

#[test]
fn settings_asked_for_again_reads_a_file_changed_outside() {
    let _serial = serial();
    let app = fake("changed");
    let window = open(&app, None);
    let mut outside = lock(&app.config).clone();
    outside.sets[0].slots[0].label = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    open(&app, None);
    until("the new name", || {
        text(labelled(window, "Name")) == "Outside"
    });
    let _ = super::close();
}

#[test]
fn settings_asked_for_again_keeps_what_can_be_undone() {
    let _serial = serial();
    let app = fake("again");
    let window = open(&app, None);
    let first = shape(&app.config());
    add(window, &app, "Text");
    sleep(Duration::from_millis(700));
    open(&app, None);
    sleep(Duration::from_millis(500));
    click(window, "Undo");
    click(window, "Undo");
    // Deleting, adding and moving are a step each.
    click(window, "Undo");
    until("both undone", || shape(&app.config()) == first);
    let _ = super::close();
}

#[test]
fn quit_while_a_folder_dialog_is_open() {
    let _serial = serial();
    let app = fake("dialog");
    let window = open(&app, None);
    add(window, &app, "File or folder");
    click(window, "Browse folder...");
    until("the dialog", || dialog_of(window).is_some());
    // WM_CLOSE. The window stays until its dialog is gone, and then follows.
    send(window, 0x10, 0, 0);
    assert!(open_window(window));
    until("the window to close", || !open_window(window));
    assert!(super::close());
    let window = open(&app, None);
    add(window, &app, "File or folder");
    click(window, "Browse folder...");
    until("the dialog", || dialog_of(window).is_some());
    assert!(super::close());
    let again = open(&app, None);
    assert!(named(again, "Undo").is_some());
    let _ = super::close();
}

#[test]
fn a_drop_on_another_page_changes_nothing() {
    let _serial = serial();
    let app = fake("elsewhere");
    let window = open(&app, None);
    free(window, &app, 5);
    let before = shape(&app.config());
    let at = slot_at(window, 5);
    general(window);
    drop_at(window, r"C:\Menu\Sketcher.lnk", at);
    sleep(Duration::from_millis(700));
    assert_eq!(shape(&app.config()), before);
    let _ = super::close();
}

#[test]
fn a_drag_takes_only_escape_and_deletes_only_on_the_bin() {
    let _serial = serial();
    let app = fake("carried");
    let window = open(&app, None);
    let before = shape(&app.config());
    press(canvas(window), slot_at(window, 2));
    move_to(window, slot_at(window, 3));
    key(canvas(window), 0x2e);
    sleep(Duration::from_millis(300));
    assert_eq!(shape(&app.config()), before);
    let off = centre(named(window, "Undo").expect("Undo"));
    move_to(window, off);
    release(window, off);
    sleep(Duration::from_millis(500));
    assert_eq!(shape(&app.config()), before);
    let _ = super::close();
}

#[test]
fn an_own_icon_is_removed_with_nothing_borrowed() {
    let _serial = serial();
    let app = fake("forget");
    // The list of own icons is read as the window opens.
    app.own.store(1, Ordering::SeqCst);
    let window = open(&app, None);
    app.own.store(window.0 as isize, Ordering::SeqCst);
    add(window, &app, "App");
    click(window, "Change icon");
    let grid = labelled(window, "Your own icons");
    send(grid, 0x186, 0, 0);
    key(grid, 0x2e);
    until("removed", || lock(&app.reentrant).is_some());
    assert_eq!(*lock(&app.reentrant), Some(false));
    let _ = super::close();
}

/// GDI and USER handles stay flat. Private bytes may grow: the heap and the folder dialog keep what
/// they loaded, and measured over 60 rounds the growth levels off. 30 rounds grew by 1 to 4 MB.
#[test]
fn thirty_rounds_of_drop_dialog_and_import_leak_nothing() {
    let _serial = serial();
    let app = fake("rounds");
    let art = app.dir.join("art.svg");
    fs::write(&art, r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).expect("art");
    let art = art.to_string_lossy().into_owned();
    let folder = app.dir.to_string_lossy().into_owned();
    let round = || {
        store::save(&app.dir, &defaults()).expect("defaults");
        *lock(&app.config) = defaults();
        let window = open(&app, None);
        free(window, &app, 5);
        drop_at(window, &folder, slot_at(window, 5));
        click(window, "Browse folder...");
        until("the dialog", || dialog_of(window).is_some());
        post(dialog_of(window).expect("dialog"), 0x10, 0, 0);
        until("no dialog", || dialog_of(window).is_none());
        let button = button(window, "Change icon").expect("icon button");
        drop_at(window, &art, centre(button));
        sleep(Duration::from_millis(200));
        assert!(super::close());
    };
    for _ in 0..3 {
        round();
    }
    sleep(Duration::from_secs(3));
    let (start, bytes) = (objects(), private_bytes());
    println!(
        "rounds start: gdi={} user={} private={bytes}",
        start.0, start.1
    );
    for _ in 0..30 {
        round();
    }
    sleep(Duration::from_secs(3));
    let (end, after) = (objects(), private_bytes());
    println!("rounds end: gdi={} user={} private={after}", end.0, end.1);
    assert!(
        after <= bytes + 10_000_000,
        "private bytes {bytes} -> {after}"
    );
    assert!(
        end.0 <= start.0 + 20 && end.1 <= start.1 + 20,
        "{start:?} to {end:?}"
    );
}

#[test]
fn a_half_typed_site_is_not_asked_when_the_window_is_left_or_closed() {
    let _serial = serial();
    let app = fake("away");
    let window = open(&app, None);
    add(window, &app, "Website");
    lock(&app.asked).clear();
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://exa");
    // Another program takes the keyboard.
    send(window, 0x6, 0, 0);
    send(window, APP_BLUR, 0, 0);
    sleep(Duration::from_millis(700));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    // Back, and the field is left: now it is asked.
    send(window, 0x6, 1, 0);
    until("the field again", || focused(window) == field);
    key(field, 0x9);
    until("the request", || !lock(&app.asked).is_empty());
    lock(&app.asked).clear();
    // The reason for no icon makes the form again, and the field with it.
    until("the reason", || {
        named(window, "This one has no icon.").is_some()
    });
    let field = labelled(window, "Address");
    // Closed while typing: nothing is asked, and the text is saved.
    focus_on(window, field);
    type_in(field, "https://exam");
    post(window, 0x10, 0, 0);
    until("the window to close", || !open_window(window));
    assert!(super::close());
    sleep(Duration::from_millis(500));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    assert!(String::from_utf8_lossy(&file(&app)).contains("https://exam"));
}

#[test]
fn quit_is_called_off_when_the_edit_it_asked_about_is_saved() {
    let _serial = serial();
    let app = fake("halfway");
    let window = open(&app, None);
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    let quit = std::thread::spawn(super::close);
    until("the question", || named(window, "Keep editing").is_some());
    type_in(labelled(window, "Name"), "Good");
    until("Quit to be called off", || quit.is_finished());
    assert!(!quit.join().expect("quit"));
    assert!(open_window(window));
    let _ = super::close();
}

#[test]
fn a_half_typed_site_is_not_asked_while_closing_is_in_question() {
    let _serial = serial();
    let app = fake("asked");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    free(window, &app, 5);
    click_wheel(window, slot_at(window, 5));
    click(window, "Website");
    until("the second site", || app.config().sets[0].slots.len() == 8);
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://exa");
    key(field, 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    sleep(Duration::from_millis(1000));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    discard();
}

#[test]
fn what_waits_for_its_icon_is_asked_after_keep_editing() {
    let _serial = serial();
    let app = fake("kept");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    free(window, &app, 5);
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    // Closed before the save that would ask.
    drop_at(window, "https://example.org", slot_at(window, 5));
    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Keep editing");
    until("the request", || !lock(&app.asked).is_empty());
    discard();
}

#[test]
fn quit_waits_when_a_save_leaves_the_refused_text() {
    let _serial = serial();
    let app = fake("still");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    let quit = std::thread::spawn(super::close);
    until("the question", || named(window, "Keep editing").is_some());
    // Another edit is saved; the refused address is still not.
    type_in(labelled(window, "Name"), "Other");
    until("the save", || {
        String::from_utf8_lossy(&file(&app)).contains("Other")
    });
    sleep(Duration::from_millis(500));
    assert!(named(window, "Keep editing").is_some());
    assert!(!quit.is_finished());
    click(window, "Close without saving");
    assert!(quit.join().expect("quit"));
}

#[test]
fn a_host_changed_and_closed_at_once_saves_no_old_site_icon() {
    let _serial = serial();
    let app = fake("oldsite");
    let mut config = defaults();
    let mut item = super::form::Tile::Website.slot();
    item.icon = "auto:0123456789abcdef".to_owned();
    config.sets[0].slots[0] = item;
    store::save(&app.dir, &config).expect("config");
    *lock(&app.config) = config;
    let window = open(&app, None);
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://other.example");
    post(window, 0x10, 0, 0);
    until("the window to close", || !open_window(window));
    assert!(super::close());
    let saved = String::from_utf8_lossy(&file(&app)).into_owned();
    assert!(saved.contains("https://other.example"));
    assert!(!saved.contains("auto:0123456789abcdef"));
}

#[test]
fn every_icon_of_the_grid_is_reached_by_wheel_and_keys() {
    let _serial = serial();
    let app = fake("grid");
    let window = open(&app, Some(96));
    add(window, &app, "App");
    click(window, "Change icon");
    let grid = labelled(window, "Icons");
    let count = send(grid, 0x18b, 0, 0);
    // The keys: End and Home.
    send(grid, 0x100, 0x23, 0);
    assert_eq!(send(grid, 0x188, 0, 0), count - 1);
    send(grid, 0x100, 0x24, 0);
    assert_eq!(send(grid, 0x188, 0, 0), 0);
    // The wheel, to the end, then a click on the last cell.
    for _ in 0..200 {
        send(grid, 0x20a, 0xff88_0000, 0);
    }
    let mut area = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetClientRect(grid, &mut area) }.expect("area");
    let cell = 42;
    let (columns, rows) = (area.right as isize / cell, area.bottom as isize / cell);
    let top = (count + columns - 1) / columns - rows;
    let x = (count - 1) % columns * (area.right as isize / columns) + 5;
    let y = ((count - 1) / columns - top) * cell + 5;
    send(grid, 0x201, 1, (y << 16) | x);
    let last = whirl_app::settings_ui::builtin_icons()
        .last()
        .map(|i| i.name.clone())
        .unwrap_or_default();
    until("the last icon", || {
        app.config().sets[0]
            .slots
            .first()
            .is_some_and(|s| s.icon == last)
    });
    let _ = super::close();
}

/// WM_GETICON answers only what the window was given itself, from resource 1 of the program.
/// A test binary has no resources; the installed program is checked by `e2e/package-check.ps1`.
#[test]
fn the_window_carries_the_icon_of_the_program_if_there_is_one() {
    let _serial = serial();
    let app = fake("icon");
    let window = open(&app, None);
    // SAFETY: resource 1 of this program, if it has one.
    let own = unsafe {
        LoadImageW(
            Some(GetModuleHandleW(None).expect("module").into()),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTCOLOR,
        )
    }
    .is_ok();
    println!("icon resource in the test binary: {own}");
    for which in [0, 1] {
        assert_eq!(send(window, 0x7f, which, 0) != 0, own, "{which}");
    }
    let _ = super::close();
}

const HANGS: u8 = 0;
const WORKS: u8 = 1;
const FAILS: u8 = 2;

/// TEST ENTRIES. No real address, size or checksum.
const NONE: [u8; 32] = sha256("0000000000000000000000000000000000000000000000000000000000000000");

macro_rules! test_entry {
    ($id:literal, $group:ident, $name:literal, $size:literal, $needs:expr) => {
        AddOn {
            id: $id,
            group: Group::$group,
            name: $name,
            help: "A line of help, for the tests.",
            credit: "Test licence, test author.",
            needs: $needs,
            files: &[Download {
                source: Source::Pinned {
                    url: "https://github.com/test-only",
                    size: $size,
                    sha256: NONE,
                },
                keep: Keep::File($id),
            }],
        }
    };
}

const TEST_LIST: &[AddOn] = &[
    test_entry!("engine", Shared, "Engine", 2_000_000, None),
    test_entry!(
        "photo",
        Upscaling,
        "Photo (Real-ESRGAN)",
        33_400_000,
        Some("engine")
    ),
    test_entry!(
        "anime",
        Upscaling,
        "Drawings and anime",
        9_000_000,
        Some("engine")
    ),
    test_entry!("fast", Upscaling, "Fast", 2_400_000, Some("engine")),
    test_entry!(
        "hifi",
        Upscaling,
        "High Fidelity",
        33_000_000,
        Some("engine")
    ),
    AddOn {
        id: "tools",
        group: Group::Video,
        name: "Download tools",
        help: "A line of help, for the tests.",
        credit: "Test licence, test author.",
        needs: None,
        files: &[Download {
            source: Source::Latest {
                releases: "https://github.com/test-only/releases",
                asset: "test.exe",
                most: 100_000_000,
                about: 26_000_000,
            },
            keep: Keep::File("tools"),
        }],
    },
];

/// Puts files of the right sizes and a record there, as a download of `id` does.
fn install(dir: &Path, id: &str) {
    fs::create_dir_all(dir).expect("folder");
    let addon = find(TEST_LIST, id).expect("entry");
    if let Some(needed) = addon.needs {
        install(dir, needed);
    }
    let size = if addon.updates() { 3 } else { addon.size() };
    fs::File::create(dir.join(addon.id))
        .and_then(|f| f.set_len(size))
        .expect("file");
    let record = Record {
        version: if addon.updates() { "2026.01.02" } else { "" }.to_owned(),
        files: vec![Installed {
            name: addon.id.to_owned(),
            size,
            sha256: NONE,
        }],
    };
    let text = serde_json::to_vec(&record).expect("json");
    fs::write(record_path(dir, id), text).expect("record");
}

/// How many controls that can be seen have this text.
fn count(window: HWND, name: &str) -> usize {
    children(window)
        .into_iter()
        .filter(|c| shown(*c) && text(*c) == name)
        .count()
}

fn top_of(window: HWND, name: &str) -> i32 {
    let control = named(window, name).expect(name);
    let mut rect = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetWindowRect(control, &mut rect) }.expect("rect");
    rect.top
}

fn add_ons(app: &Arc<Fake>, dpi: Option<u32>) -> HWND {
    let window = open(app, dpi);
    click(window, "Add-ons");
    until("the page", || {
        named(window, "Download Photo (Real-ESRGAN)").is_some()
            || named(window, "Remove Photo (Real-ESRGAN)").is_some()
    });
    window
}

#[test]
fn the_add_ons_page_can_be_hidden() {
    let _serial = serial();
    let app = fake("hidden");
    app.addons.store(false, Ordering::SeqCst);
    let window = open(&app, None);
    assert!(named(window, "Converter").is_some());
    assert!(named(window, "Add-ons").is_none());
    general(window);
    assert!(named(window, "Whirl goes online only for this.").is_some());
    let _ = super::close();
}

#[test]
fn add_ons_are_downloaded_one_after_the_other_and_removed() {
    let _serial = serial();
    let app = fake("addons");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    let window = add_ons(&app, None);
    assert!(lock(&app.downloads).is_empty(), "nothing before a button");
    assert_eq!(unreached(window), Vec::<String>::new(), "Add-ons");
    let pressed = top_of(window, "Download Photo (Real-ESRGAN)");

    click(window, "Download Photo (Real-ESRGAN)");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    click(window, "Download Fast");
    until("the queue", || named(window, "Waiting").is_some());
    assert_eq!(
        top_of(window, "Cancel Photo (Real-ESRGAN)"),
        pressed,
        "it moved"
    );
    click(window, "Cancel Fast");
    until("no more waiting", || named(window, "Waiting").is_none());
    click(window, "Download Fast");
    app.download.store(WORKS, Ordering::SeqCst);
    until("both installed", || count(window, "Installed") == 2);
    assert_eq!(*lock(&app.downloads), ["photo", "fast"]);
    assert_eq!(
        top_of(window, "Remove Photo (Real-ESRGAN)"),
        pressed,
        "it moved"
    );
    until("it to be said", || {
        lock(&window::SAID)
            .iter()
            .any(|said| said.contains("Fast: installed"))
    });

    click(window, "Remove Photo (Real-ESRGAN)");
    until("one left", || count(window, "Installed") == 1);
    assert!(dir.join("engine").exists(), "Fast still needs it");
    click(window, "Remove Fast");
    until("none left", || count(window, "Installed") == 0);
    assert!(!dir.join("engine").exists());

    // An update is offered only where a newer one can come out.
    click(window, "Download Download tools");
    until("the version", || {
        named(window, "Installed, version 2026.01.02").is_some()
    });
    app.download.store(HANGS, Ordering::SeqCst);
    click(window, "Update Download tools");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    click(window, "Cancel Download tools");
    until("the cancel", || {
        named(window, "Installed, version 2026.01.02").is_some()
    });

    app.download.store(FAILS, Ordering::SeqCst);
    click(window, "Download Fast");
    until("the error", || {
        named(
            window,
            "Could not connect. Check the internet connection and try again.",
        )
        .is_some()
    });

    // Closing ends what loads, and waits for it.
    app.download.store(HANGS, Ordering::SeqCst);
    click(window, "Download Fast");
    until("the progress", || named(window, "12 of 33 MB").is_some());
    let before = lock(&app.downloads).len();
    assert!(super::close());
    assert_eq!(
        lock(&app.downloads).get(before).map(String::as_str),
        Some("cancelled")
    );
}

#[test]
fn pictures_of_the_add_ons_page() {
    let _serial = serial();
    if std::env::var_os("WHIRL_SHOTS").is_none() {
        return;
    }
    for (width, height) in [(860, 600), (1280, 800)] {
        for dpi in [96, 144] {
            let app = fake("addon-shots");
            app.addons.store(true, Ordering::SeqCst);
            let _ = fs::remove_dir_all(app.dir.join("addons"));
            let window = add_ons(&app, Some(dpi));
            size(window, width, height, dpi);
            sleep(Duration::from_millis(500));
            let percent = dpi * 100 / 96;
            let shot = |name: &str| {
                picture(
                    window,
                    &format!("addons-{name}-{width}x{height}-{percent}.png"),
                );
            };
            shot("none");
            click(window, "Download Photo (Real-ESRGAN)");
            click(window, "Download Drawings and anime");
            until("the queue", || named(window, "Waiting").is_some());
            shot("loading");
            app.download.store(WORKS, Ordering::SeqCst);
            until("installed", || count(window, "Installed") == 2);
            shot("installed");
            app.download.store(FAILS, Ordering::SeqCst);
            click(window, "Download Fast");
            sleep(Duration::from_millis(500));
            shot("error");
            let _ = super::close();
        }
    }
    // The entries Whirl really offers.
    for (width, height) in [(860, 600), (1280, 800)] {
        let app = fake("addon-real");
        app.addons.store(true, Ordering::SeqCst);
        app.real.store(true, Ordering::SeqCst);
        let _ = fs::remove_dir_all(app.dir.join("addons"));
        let window = open(&app, Some(96));
        click(window, "Add-ons");
        until("the page", || {
            named(window, "Download Photo and drawings").is_some()
        });
        size(window, width, height, 96);
        sleep(Duration::from_millis(500));
        picture(window, &format!("addons-real-{width}x{height}.png"));
        let _ = super::close();
    }
}

#[test]
fn a_stranger_library_is_said_in_the_row() {
    let _serial = serial();
    let app = fake("stray");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    install(&dir, "photo");
    fs::write(dir.join("odd.dll"), b"x").expect("stranger");
    let window = add_ons(&app, None);
    let why = "The add-ons folder holds a file Whirl did not put there: odd.dll. Delete it.";
    // The engine is not a row: only the photo model says it.
    assert_eq!(count(window, why), 1);
    assert!(named(window, "Remove Photo (Real-ESRGAN)").is_some());
    let _ = super::close();
}

#[test]
fn an_add_on_in_use_is_neither_removed_nor_updated() {
    let _serial = serial();
    let app = fake("held");
    app.addons.store(true, Ordering::SeqCst);
    let dir = app.dir.join("addons");
    install(&dir, "photo");
    install(&dir, "tools");
    let window = add_ons(&app, None);
    let used = crate::addons::claim_use(&["photo", "engine", "tools"]).expect("use");
    click(window, "Remove Photo (Real-ESRGAN)");
    until("the refusal", || count(window, crate::addons::IN_USE) == 1);
    assert!(dir.join("photo").exists() && dir.join("engine").exists());
    click(window, "Update Download tools");
    until("the second refusal", || {
        count(window, crate::addons::IN_USE) == 2
    });
    assert!(lock(&app.downloads).is_empty(), "nothing was downloaded");
    drop(used);
    click(window, "Remove Photo (Real-ESRGAN)");
    until("the removal", || !dir.join("photo").exists());
    let _ = super::close();
}
