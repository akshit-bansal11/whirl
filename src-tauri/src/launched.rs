//! Which program a launch was for, so that what a later step types goes to a window of it and to no
//! other that happens to come to the front.

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetWindowThreadProcessId,
};
use windows::core::{HSTRING, PCWSTR, w};

const TERMINAL: &str = "windowsterminal.exe";
/// The window classes of a console: the classic host's and Windows Terminal's.
const CONSOLES: [&str; 2] = ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"];
const FRAME: &str = "ApplicationFrameWindow";

/// What tells the launched program.
#[derive(Debug, PartialEq)]
enum Expected {
    /// The file name of its program, in lower case, and whether it lives in a console.
    Program { name: String, console: bool },
    /// A document, a link or an app of the Store: only a process started since can be it.
    Unknown,
}

/// What a window that came to the front is.
struct Seen<'a> {
    class: &'a str,
    /// The file name of the program behind it.
    exe: &'a str,
    /// That process started after the launch.
    new: bool,
    /// Whirl started it, or something Whirl started did.
    ours: bool,
}

static LAST: Mutex<Option<(u64, Expected)>> = Mutex::new(None);

/// What launching `file` is for. `folder` says it is a directory, `console` whether a program is a
/// console program.
fn classify(file: &str, folder: bool, console: impl FnOnce(&str) -> bool) -> Expected {
    let program = |name: &str, console| Expected::Program {
        name: name.to_owned(),
        console,
    };
    let lower = file.to_lowercase();
    if lower.starts_with("shell:appsfolder") {
        return if lower.contains("windowsterminal") {
            program(TERMINAL, true)
        } else {
            Expected::Unknown
        };
    }
    if folder || lower.starts_with("shell:") {
        return program("explorer.exe", false);
    }
    // A scheme, as in `https:` or `ms-screenclip:`. A drive letter is one letter.
    if lower.find(':').is_some_and(|at| at > 1) {
        return Expected::Unknown;
    }
    let base = lower.rsplit(['\\', '/']).next().unwrap_or_default();
    let name = match base.rsplit_once('.') {
        None => format!("{base}.exe"),
        Some((_, "exe" | "com")) => base.to_owned(),
        Some((_, "bat" | "cmd")) => return program("cmd.exe", true),
        Some(_) => return Expected::Unknown,
    };
    if name == "wt.exe" {
        return program(TERMINAL, true);
    }
    let console = console(file);
    Expected::Program { name, console }
}

/// Whether the launched program is the one behind a window.
fn accepts(expected: &Expected, seen: &Seen) -> bool {
    match expected {
        Expected::Unknown => seen.new,
        Expected::Program { name, console } => {
            seen.exe.eq_ignore_ascii_case(name)
                || (seen.new && (seen.ours || seen.class == FRAME))
                || (*console && CONSOLES.contains(&seen.class))
        }
    }
}

/// Whether the header of a program says it runs in a console (`IMAGE_SUBSYSTEM_WINDOWS_CUI`).
fn console_header(bytes: &[u8]) -> bool {
    let number = |at: usize, len: usize| -> Option<usize> {
        let bytes = bytes.get(at..at.checked_add(len)?)?;
        Some(
            bytes
                .iter()
                .rev()
                .fold(0, |all, &b| all << 8 | usize::from(b)),
        )
    };
    number(0x3C, 4).and_then(|pe| number(pe.checked_add(24 + 68)?, 2)) == Some(3)
}

/// Where Windows finds a program given by name or path.
fn found(file: &str) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    // SAFETY: NUL-terminated strings and a buffer of the length given.
    let length = unsafe {
        SearchPathW(
            PCWSTR::null(),
            &HSTRING::from(file),
            w!(".exe"),
            Some(&mut path),
            None,
        )
    } as usize;
    path.get(..length)
        .filter(|path| !path.is_empty())
        .map(|path| std::ffi::OsString::from_wide(path).into())
}

fn is_console(file: &str) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    found(file)
        .and_then(|path| std::fs::File::open(path).ok())
        .is_some_and(|program| program.take(4096).read_to_end(&mut head).is_ok())
        && console_header(&head)
}

/// `%NAME%` replaced by the variable, as the launch itself does.
fn expand(text: &str) -> String {
    let mut out = [0u16; 2048];
    // SAFETY: a NUL-terminated string and a buffer of the length given.
    let length =
        unsafe { ExpandEnvironmentStringsW(&HSTRING::from(text), Some(&mut out)) } as usize;
    match out.get(..length.saturating_sub(1)) {
        Some(out) if length > 0 => String::from_utf16_lossy(out),
        _ => text.to_owned(),
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// Call right before something is launched. `file` is the program, document or address alone.
pub fn starting(file: &str) {
    let file = expand(file);
    // A network path is never probed: that can stall on an unreachable server.
    let local = !file.starts_with(r"\\") && !file.starts_with("//");
    let folder = local && Path::new(&file).is_absolute() && Path::new(&file).is_dir();
    let expected = classify(&file, folder, |file| local && is_console(file));
    // SAFETY: only reads the clock.
    let now = ticks(unsafe { GetSystemTimeAsFileTime() });
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((now, expected));
}

/// The parent and the file name of every process.
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    // SAFETY: the snapshot is closed here; the structure says its size.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return all;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more {
            let exe = String::from_utf16_lossy(&entry.szExeFile);
            let exe = exe.split('\0').next().unwrap_or_default().to_owned();
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, exe));
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
    }
    all
}

fn started(pid: u32) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the handle is closed here, and the four times outlive the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = GetProcessTimes(process, created, exited, kernel, user);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some(ticks(times[0]))
}

/// Whether `pid` comes from `ancestor`. A parent younger than its child is another process that was
/// given the same number.
fn descends(
    mut pid: u32,
    ancestor: u32,
    parent: impl Fn(u32) -> Option<u32>,
    born: impl Fn(u32) -> Option<u64>,
) -> bool {
    for _ in 0..16 {
        let Some(above) = parent(pid) else {
            return false;
        };
        let (Some(child), Some(older)) = (born(pid), born(above)) else {
            return false;
        };
        if older > child {
            return false;
        }
        if above == ancestor {
            return true;
        }
        pid = above;
    }
    false
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: any handle value is accepted, and the buffer outlives the call.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(name.get(..length.max(0) as usize).unwrap_or_default())
}

fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: any handle value is accepted, and `pid` outlives the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// Whether `window` belongs to what was last launched.
pub fn is(window: isize) -> bool {
    let window = HWND(window as *mut _);
    let class = class_of(window);
    let mut pid = process_of(window);
    if class == FRAME {
        // The frame is Windows'; the app of the Store is the process of the window inside it.
        // SAFETY: a plain search among the children of a window.
        let inside = unsafe {
            FindWindowExW(
                Some(window),
                None,
                w!("Windows.UI.Core.CoreWindow"),
                PCWSTR::null(),
            )
        };
        let Ok(inside) = inside else {
            return false;
        };
        pid = process_of(inside);
    }
    let all = processes();
    let of = |pid| all.iter().find(|(id, ..)| *id == pid);
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((at, expected)) = last.as_ref() else {
        return false;
    };
    let seen = Seen {
        class: &class,
        exe: of(pid).map_or("", |(.., exe)| exe),
        new: started(pid).is_some_and(|born| born >= *at),
        ours: descends(pid, std::process::id(), |pid| of(pid).map(|p| p.1), started),
    };
    accepts(expected, &seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, console: bool) -> Expected {
        Expected::Program {
            name: name.to_owned(),
            console,
        }
    }

    #[test]
    fn a_launch_tells_which_program_to_wait_for() {
        for (file, want) in [
            (r"C:\Apps\Editor.EXE", program("editor.exe", false)),
            ("notepad", program("notepad.exe", false)),
            ("wt", program(TERMINAL, true)),
            ("build.bat", program("cmd.exe", true)),
            ("shell:Downloads", program("explorer.exe", false)),
            (
                r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
                program(TERMINAL, true),
            ),
            (r"shell:AppsFolder\Some.App!App", Expected::Unknown),
            ("https://example.com/a", Expected::Unknown),
            ("ms-screenclip:", Expected::Unknown),
            (r"C:\Docs\a.pdf", Expected::Unknown),
            (r"C:\Menu\Terminal.lnk", Expected::Unknown),
        ] {
            assert_eq!(classify(file, false, |_| false), want, "{file}");
        }
        assert_eq!(classify("cmd", false, |_| true), program("cmd.exe", true));
        assert_eq!(
            classify(r"C:\a.b", true, |_| false),
            program("explorer.exe", false)
        );
    }

    #[test]
    fn only_the_launched_program_is_accepted() {
        let seen = |class, exe, new, ours| Seen {
            class,
            exe,
            new,
            ours,
        };
        let editor = program("editor.exe", false);
        assert!(accepts(&editor, &seen("W", "Editor.exe", false, false)));
        assert!(accepts(&editor, &seen("W", "helper.exe", true, true)));
        assert!(accepts(&editor, &seen(FRAME, "app.exe", true, false)));
        assert!(!accepts(&editor, &seen("W", "other.exe", true, false)));
        assert!(!accepts(&editor, &seen("W", "other.exe", false, true)));
        assert!(!accepts(
            &editor,
            &seen(CONSOLES[1], TERMINAL, false, false)
        ));
        let cmd = program("cmd.exe", true);
        for class in CONSOLES {
            assert!(accepts(&cmd, &seen(class, TERMINAL, false, false)));
        }
        assert!(!accepts(&cmd, &seen("W", "other.exe", false, false)));
        assert!(accepts(
            &Expected::Unknown,
            &seen("W", "x.exe", true, false)
        ));
        assert!(!accepts(
            &Expected::Unknown,
            &seen("W", "x.exe", false, true)
        ));
    }

    #[test]
    fn a_parent_given_the_number_of_a_dead_one_is_not_one() {
        let parent = |pid| match pid {
            30 => Some(20),
            20 => Some(10),
            _ => None,
        };
        assert!(descends(30, 10, parent, |pid| Some(u64::from(pid))));
        assert!(!descends(30, 99, parent, |pid| Some(u64::from(pid))));
        assert!(!descends(30, 10, parent, |pid| Some(u64::from(100 - pid))));
    }

    #[test]
    fn the_shell_is_a_console_program_and_notepad_is_not() {
        assert!(is_console("cmd"));
        assert!(!is_console("notepad.exe"));
    }
}
