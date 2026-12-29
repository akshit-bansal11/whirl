//! The icon the shell shows for an app, a file or a folder. The target is found the way opening it
//! would find it, but it is never started, and nothing on the network is touched.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileAttributesW, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    IPersistFile, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY, ShellLink,
};
use windows::core::{HSTRING, Interface, PWSTR};

use crate::Error;
use crate::picture::img::Img;

const NOT_FOUND: &str = "The app was not found";
const NETWORK: &str = "Files on the network are not looked at";
const NO_ICON: &str = "This has no icon";
/// Where `ms-settings:` addresses go.
const SETTINGS_APP: &str = "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!\
                            microsoft.windows.immersivecontrolpanel";
/// The largest size the shell keeps.
const ASK: i32 = 256;

/// What the shell is asked about.
#[derive(Debug, PartialEq)]
pub(super) enum Found {
    /// A shell parsing name, such as a store app or a known folder.
    Named(String),
    /// A file or folder on this PC.
    File(PathBuf),
}

/// `\\server\share` in any spelling. `\\?\C:\` is a local path.
pub(super) fn is_unc(text: &str) -> bool {
    let t = text.replace('/', "\\").to_ascii_lowercase();
    match t.strip_prefix(r"\\?\") {
        Some(rest) => rest.as_bytes().get(1) != Some(&b':'),
        None => t.starts_with(r"\\"),
    }
}

/// Refuses whatever would make Windows go to the network or fetch a file from the cloud.
fn on_this_pc(path: &Path) -> Result<(), Error> {
    let text = path.to_string_lossy();
    if is_unc(&text) {
        return Err(Error::new(NETWORK));
    }
    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if let Some(drive) = plain.get(..2).filter(|d| d.ends_with(':')) {
        const DRIVE_REMOTE: u32 = 4;
        // SAFETY: a null-terminated root of a drive.
        if unsafe { GetDriveTypeW(&HSTRING::from(format!("{drive}\\"))) } == DRIVE_REMOTE {
            return Err(Error::new(NETWORK));
        }
    }
    // SAFETY: a null-terminated path.
    let attributes = unsafe { GetFileAttributesW(&HSTRING::from(path)) };
    if attributes == u32::MAX {
        return Err(Error::new(NOT_FOUND));
    }
    // Offline, recall on open and recall on data access.
    if attributes & (0x1000 | 0x4_0000 | 0x40_0000) != 0 {
        return Err(Error::new("The file is not stored on this PC"));
    }
    Ok(())
}

pub(super) fn resolve(target: &str) -> Result<Found, Error> {
    let target = target.trim().trim_matches('"').trim();
    if target.is_empty() {
        return Err(Error::new(NOT_FOUND));
    }
    if is_unc(target) {
        return Err(Error::new(NETWORK));
    }
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("shell:") {
        // A shell location may not smuggle a server name in.
        if lower.contains(r"\\") {
            return Err(Error::new(NETWORK));
        }
        return Ok(Found::Named(target.to_owned()));
    }
    if lower.starts_with("ms-settings:") {
        return Ok(Found::Named(SETTINGS_APP.to_owned()));
    }
    // A colon after one letter is a drive; after more it is some other kind of address.
    if target.find(':').is_some_and(|at| at != 1) && !lower.starts_with(r"\\?\") {
        return Err(Error::new(NO_ICON));
    }
    let path = Path::new(target);
    let file = if path.is_absolute() {
        path.to_owned()
    } else if target.contains(['\\', '/']) {
        return Err(Error::new(NOT_FOUND));
    } else {
        app_path(target)
            .or_else(|| on_search_path(target))
            .or_else(|| running(target))
            .ok_or_else(|| Error::new(NOT_FOUND))?
    };
    on_this_pc(&file)?;
    check_kind(&file)?;
    Ok(Found::File(file))
}

/// The names Windows gives a program typed without its extension.
fn spellings(name: &str) -> Vec<String> {
    if Path::new(name).extension().is_some() {
        vec![name.to_owned()]
    } else {
        ["exe", "com", "bat", "cmd"]
            .iter()
            .map(|ext| format!("{name}.{ext}"))
            .collect()
    }
}

/// The registered App Paths, the user's first.
fn app_path(name: &str) -> Option<PathBuf> {
    for name in spellings(name) {
        let key = HSTRING::from(format!(
            "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{name}"
        ));
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut value = [0u16; 1024];
            let mut bytes = size_of_val(&value) as u32;
            // SAFETY: the buffer and its size in bytes. An expandable value comes back expanded.
            let read = unsafe {
                RegGetValueW(
                    root,
                    &key,
                    None,
                    RRF_RT_REG_SZ,
                    None,
                    Some(value.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
            };
            if read.0 != 0 {
                continue;
            }
            let text = String::from_utf16_lossy(&value);
            let path = PathBuf::from(text.split('\0').next()?.trim_matches('"'));
            if on_this_pc(&path).is_ok() {
                return Some(path);
            }
        }
    }
    None
}

/// The system folders and `PATH`. Network folders are skipped, they can stall.
fn on_search_path(name: &str) -> Option<PathBuf> {
    let windows = PathBuf::from(std::env::var_os("SystemRoot")?);
    let first = [windows.join("System32"), windows];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = first
        .into_iter()
        .chain(std::env::split_paths(&path))
        .filter(|d| d.is_absolute() && !is_unc(&d.to_string_lossy()))
        .collect();
    let names = spellings(name);
    dirs.iter()
        .flat_map(|dir| names.iter().map(|name| dir.join(name)))
        .find(|file| on_this_pc(file).is_ok())
}

/// The program of this name that runs now, which is what "switch to" looks for.
fn running(name: &str) -> Option<PathBuf> {
    // SAFETY: the snapshot and each process handle are closed here; the structure says its size.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        let mut found = None;
        while more && found.is_none() {
            let exe = String::from_utf16_lossy(&entry.szExeFile);
            if exe
                .split('\0')
                .next()
                .is_some_and(|exe| exe.eq_ignore_ascii_case(name))
                && let Ok(process) = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    entry.th32ProcessID,
                )
            {
                let mut path = [0u16; 1024];
                let mut length = path.len() as u32;
                if QueryFullProcessImageNameW(
                    process,
                    PROCESS_NAME_WIN32,
                    PWSTR(path.as_mut_ptr()),
                    &mut length,
                )
                .is_ok()
                {
                    found = path
                        .get(..length as usize)
                        .map(|p| PathBuf::from(String::from_utf16_lossy(p)));
                }
                let _ = CloseHandle(process);
            }
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}

/// Files that can name an icon somewhere else are looked into or refused.
fn check_kind(file: &Path) -> Result<(), Error> {
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "url" | "scf" | "library-ms" | "searchconnector-ms" | "appref-ms" | "website" => {
            Err(Error::new(NO_ICON))
        }
        "lnk" => check_shortcut(file),
        _ => Ok(()),
    }
}

/// Reads a shortcut without resolving it, and refuses one that points off this PC.
fn check_shortcut(file: &Path) -> Result<(), Error> {
    let failed = |_| Error::new(NO_ICON);
    let mut target = [0u16; 1024];
    let mut icon = [0u16; 1024];
    // SAFETY: COM calls on an object that lives through this block, with buffers of their length.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        link.cast::<IPersistFile>()
            .and_then(|f| f.Load(&HSTRING::from(file), STGM_READ))
            .map_err(failed)?;
        let mut data = WIN32_FIND_DATAW::default();
        // 4: the path as it is stored.
        let _ = link.GetPath(&mut target, &mut data, 4);
        let mut index = 0;
        let _ = link.GetIconLocation(&mut icon, &mut index);
    }
    for text in [&target, &icon] {
        let text = String::from_utf16_lossy(text);
        let text = expand(text.split('\0').next().unwrap_or_default());
        if is_unc(&text) {
            return Err(Error::new(NETWORK));
        }
        // What is gone or has no path is left to the shell; what is remote or offline is not.
        if !text.is_empty()
            && let Err(error) = on_this_pc(Path::new(&text))
            && error.0 != NOT_FOUND
        {
            return Err(error);
        }
    }
    Ok(())
}

/// `%NAME%` replaced by the variable, as the shell does with a stored path.
fn expand(text: &str) -> String {
    let parts: Vec<&str> = text.split('%').collect();
    let mut out = parts[0].to_owned();
    let mut i = 1;
    while i < parts.len() {
        match std::env::var(parts[i]) {
            Ok(value) if i + 1 < parts.len() => {
                out.push_str(&value);
                out.push_str(parts[i + 1]);
                i += 2;
            }
            _ => {
                out.push('%');
                out.push_str(parts[i]);
                i += 1;
            }
        }
    }
    out
}

pub(super) fn icon(target: &str) -> Result<Img, Error> {
    let name = match resolve(target)? {
        Found::Named(name) => HSTRING::from(name),
        Found::File(path) => HSTRING::from(path.as_path()),
    };
    let failed = |_| Error::new(NO_ICON);
    // SAFETY: COM calls on an object that lives through this block; the bitmap is ours to free.
    let img = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&name, None).map_err(|_| Error::new(NOT_FOUND))?;
        let bitmap = item
            .GetImage(
                SIZE { cx: ASK, cy: ASK },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .map_err(failed)?;
        let img = pixels(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        img?
    };
    Ok(trimmed(&img))
}

/// The bitmap as RGBA with straight alpha.
fn pixels(bitmap: HBITMAP) -> Result<Img, Error> {
    let failed = || Error::new(NO_ICON);
    let mut info = BITMAP::default();
    // SAFETY: a BITMAP and its size.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        )
    };
    let (w, h) = (info.bmWidth, info.bmHeight);
    if got == 0 || !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
        return Err(failed());
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative: the first row is the top one.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut img = Img::new(w as u32, h as u32, [0; 4]);
    // SAFETY: the buffer holds `h` rows of `w` pixels of 4 bytes, as the header says.
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(img.px.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    if lines == 0 {
        return Err(failed());
    }
    let pixels = img.px.as_chunks_mut::<4>().0;
    // A bitmap without any alpha is solid.
    let solid = pixels.iter().all(|p| p[3] == 0);
    for p in pixels {
        p.swap(0, 2);
        if solid {
            p[3] = 255;
        } else if p[3] != 0 && p[3] != 255 {
            let alpha = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = (u32::from(*c) * 255 / alpha).min(255) as u8;
            }
        }
    }
    Ok(img)
}

/// The part with something in it, made square. An app with only a small icon comes in the middle
/// of a large clear bitmap.
fn trimmed(img: &Img) -> Img {
    let (mut left, mut top, mut right, mut bottom) = (img.w, img.h, 0, 0);
    for y in 0..img.h {
        for x in 0..img.w {
            if img.get(x, y)[3] > 8 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right <= left {
        return img.clone();
    }
    let mut out = Img::new(right - left, bottom - top, [0; 4]);
    for y in top..bottom {
        for x in left..right {
            out.put(x - left, y - top, img.get(x, y));
        }
    }
    out
}
