//! The icon of an app, a file or a folder. The target is found the way opening it would find it,
//! but it is never started. The shell is never handed a file, a folder or a shortcut: it would
//! follow what they say about their icon, to a server too. Icons are taken from programs and
//! `.ico` files of this PC only; everything else gets the picture of its type.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HANDLE, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAGS_AND_ATTRIBUTES, GetDriveTypeW, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
    STGM_READ,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SHFILEINFOW,
    SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList, SHIL_JUMBO,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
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
/// Shortcuts and links that are followed, at the most.
const SHORTCUTS: usize = 3;
const LINKS: usize = 8;
/// A Store app's alias, such as those in `%LOCALAPPDATA%\Microsoft\WindowsApps`.
pub(super) const APPEXECLINK: u32 = 0x8000_001B;
/// The most a reparse point holds.
const REPARSE_MAX: usize = 16 << 10;

/// Where an icon is taken from.
#[derive(Debug, PartialEq)]
pub(super) enum Found {
    /// An installed store app, by its shell name.
    Store(String),
    /// A program or `.ico` file of this PC, and which of its icons.
    Icon(PathBuf, i32),
    /// The picture of a type: the file itself is left alone.
    Kind { folder: bool, ext: String },
}

/// What a directory entry says of itself, asked without following it.
pub(super) struct Look {
    pub attributes: u32,
    /// A symbolic link or a junction.
    pub link: bool,
}

/// What a shortcut says, read without resolving it.
pub(super) struct Shortcut {
    pub icon: String,
    pub index: i32,
    pub target: String,
}

/// Every touch of the file system, so that the tests can tell what was opened.
pub(super) trait Disk {
    /// The `GetDriveTypeW` of a root.
    fn drive(&self, root: &str) -> u32;
    fn look(&self, path: &Path) -> Option<Look>;
    /// Where a link points.
    fn link(&self, path: &Path) -> Option<PathBuf>;
    /// The final path of what is there.
    fn real(&self, path: &Path) -> Option<PathBuf>;
    fn shortcut(&self, path: &Path) -> Option<Shortcut>;
    /// The raw data of a reparse point, read without following it.
    fn reparse(&self, path: &Path) -> Option<Vec<u8>>;
}

/// The app user model id an alias starts. Its data: tag, length, two bytes, then version 3 and
/// null-ended UTF-16 strings: package, id, target. The target is never looked at.
pub(super) fn alias_id(data: &[u8]) -> Option<String> {
    if data.get(..4)? != APPEXECLINK.to_le_bytes() {
        return None;
    }
    let length = usize::from(u16::from_le_bytes(data.get(4..6)?.try_into().ok()?));
    let body = data.get(8..8 + length)?;
    if body.get(..4)? != 3u32.to_le_bytes() {
        return None;
    }
    let units: Vec<u16> = body[4..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    let mut strings = units.split_inclusive(|u| *u == 0);
    strings.next()?.strip_suffix(&[0])?;
    let id = String::from_utf16(strings.next()?.strip_suffix(&[0])?).ok()?;
    let (package, app) = id.split_once('!')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    };
    (id.len() <= 130 && plain(package) && plain(app)).then_some(id)
}

pub(super) struct Pc;

impl Disk for Pc {
    fn drive(&self, root: &str) -> u32 {
        // SAFETY: a null-terminated root of a drive.
        unsafe { GetDriveTypeW(&HSTRING::from(root)) }
    }

    fn look(&self, path: &Path) -> Option<Look> {
        let found = std::fs::symlink_metadata(path).ok()?;
        Some(Look {
            attributes: found.file_attributes(),
            link: found.file_type().is_symlink(),
        })
    }

    fn link(&self, path: &Path) -> Option<PathBuf> {
        std::fs::read_link(path).ok()
    }

    fn real(&self, path: &Path) -> Option<PathBuf> {
        // `GetFinalPathNameByHandleW`.
        std::fs::canonicalize(path).ok()
    }

    fn reparse(&self, path: &Path) -> Option<Vec<u8>> {
        // The reparse point itself, with no right to its content.
        let file = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(0x0020_0000)
            .open(path)
            .ok()?;
        let mut data = vec![0; REPARSE_MAX];
        let mut got = 0;
        // SAFETY: an open handle and a buffer of the size given. `FSCTL_GET_REPARSE_POINT`.
        unsafe {
            DeviceIoControl(
                HANDLE(file.as_raw_handle()),
                0x0009_00A8,
                None,
                0,
                Some(data.as_mut_ptr().cast()),
                REPARSE_MAX as u32,
                Some(&mut got),
                None,
            )
        }
        .ok()?;
        data.truncate(got as usize);
        Some(data)
    }

    fn shortcut(&self, path: &Path) -> Option<Shortcut> {
        let mut target = [0u16; 1024];
        let mut icon = [0u16; 1024];
        let mut index = 0;
        // SAFETY: COM calls on an object that lives through this block, with buffers of their
        // length. `Resolve` is never called.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>()
                .and_then(|f| f.Load(&HSTRING::from(path), STGM_READ))
                .ok()?;
            link.GetIconLocation(&mut icon, &mut index).ok()?;
            let mut data = WIN32_FIND_DATAW::default();
            // 4: the path as it is stored. A store app's shortcut has none.
            let _ = link.GetPath(&mut target, &mut data, 4);
        }
        let text = |wide: &[u16]| {
            let text = String::from_utf16_lossy(wide);
            expand(text.split('\0').next().unwrap_or_default())
        };
        Some(Shortcut {
            icon: text(&icon),
            index,
            target: text(&target),
        })
    }
}

/// `\\server\share` in any spelling. `\\?\C:\` is a local path.
pub(super) fn is_unc(text: &str) -> bool {
    let t = text.replace('/', "\\").to_ascii_lowercase();
    if t.starts_with(r"\??\unc\") {
        return true;
    }
    match t.strip_prefix(r"\\?\") {
        Some(rest) => rest.as_bytes().get(1) != Some(&b':'),
        None => t.starts_with(r"\\"),
    }
}

/// A full path on a drive letter with `.` and `..` taken out. Nothing else passes.
fn drive_path(path: &str) -> Result<String, Error> {
    let path = path.replace('/', "\\");
    if is_unc(&path) {
        return Err(Error::new(NETWORK));
    }
    let plain = path
        .strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix(r"\??\"))
        .unwrap_or(&path);
    let bytes = plain.as_bytes();
    if !(bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\") {
        return Err(Error::new(NO_ICON));
    }
    let mut parts = Vec::new();
    for part in plain[3..].split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    Ok(format!("{}{}", &plain[..3], parts.join("\\")))
}

/// What a path leads to on this PC.
enum Local {
    /// A file or folder, and whether it is a folder.
    At(PathBuf, bool),
    /// An alias of a Store app, by its app user model id.
    Alias(String),
}

/// The one local file, folder or app alias `path` leads to. Every step is checked before it is
/// opened, and links are followed here, so nothing off this PC is ever asked.
fn local(disk: &impl Disk, path: &str) -> Result<Local, Error> {
    let fixed = |path: &str| {
        // Removable and fixed.
        if matches!(disk.drive(&path[..3]), 2 | 3) {
            Ok(())
        } else {
            Err(Error::new(NETWORK))
        }
    };
    let look = |at: &Path| {
        let look = disk.look(at).ok_or_else(|| Error::new(NOT_FOUND))?;
        // Offline, recall on open and recall on data access.
        if look.attributes & (0x1000 | 0x4_0000 | 0x40_0000) != 0 {
            return Err(Error::new("The file is not stored on this PC"));
        }
        Ok(look)
    };
    let mut todo = drive_path(path)?;
    'links: for _ in 0..=LINKS {
        fixed(&todo)?;
        let mut at = PathBuf::from(&todo[..3]);
        let (mut folder, mut reparse) = (true, false);
        let parts: Vec<&str> = todo[3..].split('\\').filter(|p| !p.is_empty()).collect();
        for (i, part) in parts.iter().enumerate() {
            at.push(part);
            let found = look(&at)?;
            if found.link {
                let to = disk.link(&at).ok_or_else(|| Error::new(NO_ICON))?;
                let to = to.to_string_lossy().replace('/', "\\");
                let parent = at.parent().unwrap_or(&at).to_string_lossy();
                let to = if to.starts_with(r"\\") || to.starts_with(r"\??\") || to.contains(':') {
                    to
                } else if to.starts_with('\\') {
                    format!("{}{to}", &todo[..2])
                } else {
                    format!("{parent}\\{to}")
                };
                let next = format!("{to}\\{}", parts[i + 1..].join("\\"));
                todo = drive_path(&next)?;
                continue 'links;
            }
            folder = found.attributes & 0x10 != 0;
            reparse = found.attributes & 0x400 != 0;
        }
        if parts.is_empty() {
            look(&at)?;
        }
        // An alias cannot be opened the usual way.
        if reparse
            && !folder
            && let Some(id) = disk.reparse(&at).as_deref().and_then(alias_id)
        {
            return Ok(Local::Alias(id));
        }
        let real = disk.real(&at).ok_or_else(|| Error::new(NOT_FOUND))?;
        let real = drive_path(&real.to_string_lossy())?;
        fixed(&real)?;
        return Ok(Local::At(PathBuf::from(real), folder));
    }
    Err(Error::new(NO_ICON))
}

/// What gives the icon of the file at `path`, following shortcuts.
fn follow(disk: &impl Disk, path: &str, index: i32, shortcuts: usize) -> Result<Found, Error> {
    let (file, folder) = match local(disk, path)? {
        Local::At(file, folder) => (file, folder),
        Local::Alias(id) => return Ok(Found::Store(format!("shell:AppsFolder\\{id}"))),
    };
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    Ok(match ext.as_str() {
        _ if folder => Found::Kind {
            folder,
            ext: String::new(),
        },
        "exe" | "dll" | "ico" => Found::Icon(file, index),
        "lnk" => {
            if shortcuts == SHORTCUTS {
                return Err(Error::new(NO_ICON));
            }
            let link = disk.shortcut(&file).ok_or_else(|| Error::new(NO_ICON))?;
            let (next, index) = if link.icon.is_empty() {
                (link.target, 0)
            } else {
                (link.icon, link.index)
            };
            return follow(disk, &next, index, shortcuts + 1);
        }
        _ => Found::Kind {
            folder,
            ext: ext.clone(),
        },
    })
}

pub(super) fn resolve(disk: &impl Disk, target: &str) -> Result<Found, Error> {
    let target = target.trim().trim_matches('"').trim();
    if target.is_empty() {
        return Err(Error::new(NOT_FOUND));
    }
    if is_unc(target) {
        return Err(Error::new(NETWORK));
    }
    let lower = target.to_ascii_lowercase();
    if let Some(shell) = lower.strip_prefix("shell:") {
        // A store app's id has a `!` and no path in it. No other shell name is given to the
        // shell: a known folder may have been moved to a server.
        return match shell.strip_prefix("appsfolder") {
            None => Ok(Found::Kind {
                folder: true,
                ext: String::new(),
            }),
            Some(id)
                if id.starts_with('\\') && id.contains('!') && !id[1..].contains(['\\', '/']) =>
            {
                Ok(Found::Store(target.to_owned()))
            }
            Some(_) => Err(Error::new(NO_ICON)),
        };
    }
    if lower.starts_with("ms-settings:") {
        return Ok(Found::Store(SETTINGS_APP.to_owned()));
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
        app_path(disk, target)
            .or_else(|| on_search_path(disk, target))
            .or_else(|| running(target))
            .ok_or_else(|| Error::new(NOT_FOUND))?
    };
    follow(disk, &file.to_string_lossy(), 0, 0)
}

/// Whether there is something here that may be looked at.
fn there(disk: &impl Disk, path: &Path) -> bool {
    local(disk, &path.to_string_lossy()).is_ok()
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
fn app_path(disk: &impl Disk, name: &str) -> Option<PathBuf> {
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
            if there(disk, &path) {
                return Some(path);
            }
        }
    }
    None
}

/// The system folders and `PATH`. Network folders are skipped, they can stall.
fn on_search_path(disk: &impl Disk, name: &str) -> Option<PathBuf> {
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
        .find(|file| there(disk, file))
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
    let found = resolve(&Pc, target)?;
    // SAFETY: the matching uninitialise is left to the end of this short-lived process.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let img = match found {
        Found::Store(name) => store_app(&name)?,
        Found::Icon(file, index) => of_file(&file, index)?,
        Found::Kind { folder, ext } => of_type(folder, &ext)?,
    };
    Ok(trimmed(&img))
}

fn store_app(name: &str) -> Result<Img, Error> {
    let failed = |_| Error::new(NO_ICON);
    // SAFETY: COM calls on an object that lives through this block; the bitmap is ours to free.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None)
            .map_err(|_| Error::new(NOT_FOUND))?;
        let bitmap = item
            .GetImage(
                SIZE { cx: ASK, cy: ASK },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .map_err(failed)?;
        let img = pixels(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let mut img = img?;
        unmultiply(&mut img);
        Ok(img)
    }
}

/// An icon of a program or an `.ico` file, read from its resources.
fn of_file(file: &Path, index: i32) -> Result<Img, Error> {
    let mut name = [0u16; 260];
    let wide: Vec<u16> = file.as_os_str().encode_wide().collect();
    name.get_mut(..wide.len())
        .filter(|_| wide.len() < 260)
        .ok_or_else(|| Error::new(NO_ICON))?
        .copy_from_slice(&wide);
    let mut icon = [HICON::default()];
    // SAFETY: a null-terminated name and room for one icon.
    unsafe { PrivateExtractIconsW(&name, index, ASK, ASK, Some(&mut icon), None, 0) };
    of_icon(icon[0])
}

/// The picture Windows has for a type, asked with a made-up name.
fn of_type(folder: bool, ext: &str) -> Result<Img, Error> {
    let failed = |_| Error::new(NO_ICON);
    let name = if ext.is_empty() {
        "x".to_owned()
    } else {
        format!("x.{ext}")
    };
    // A directory, or a normal file.
    let attributes = FILE_FLAGS_AND_ATTRIBUTES(if folder { 0x10 } else { 0x80 });
    let mut info = SHFILEINFOW::default();
    // SAFETY: a null-terminated name and a structure of the size given; the file is not opened.
    let icon = unsafe {
        let found = SHGetFileInfoW(
            &HSTRING::from(name),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES,
        );
        if found == 0 {
            return Err(Error::new(NO_ICON));
        }
        let list: IImageList = SHGetImageList(SHIL_JUMBO as i32).map_err(failed)?;
        list.GetIcon(info.iIcon, ILD_TRANSPARENT.0)
            .map_err(failed)?
    };
    of_icon(icon)
}

/// The icon as RGBA. It is destroyed here.
fn of_icon(icon: HICON) -> Result<Img, Error> {
    if icon.is_invalid() {
        return Err(Error::new(NO_ICON));
    }
    let mut info = ICONINFO::default();
    // SAFETY: the icon is ours; the two bitmaps given back are ours to free.
    let (colour, mask) = unsafe {
        let got = GetIconInfo(icon, &mut info);
        let _ = DestroyIcon(icon);
        got.map_err(|_| Error::new(NO_ICON))?;
        let both = (pixels(info.hbmColor), pixels(info.hbmMask));
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        both
    };
    let mut img = colour?;
    // Without any alpha, the mask says what is clear: white.
    if img.px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        let mask = mask?;
        let under = mask.px.as_chunks::<4>().0;
        for (p, m) in img.px.as_chunks_mut::<4>().0.iter_mut().zip(under) {
            p[3] = if m[0] > 127 { 0 } else { 255 };
        }
    }
    Ok(img)
}

/// The bitmap as RGBA.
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
    for p in img.px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Ok(img)
}

/// The shell gives its pictures with the colours multiplied by the alpha.
fn unmultiply(img: &mut Img) {
    let pixels = img.px.as_chunks_mut::<4>().0;
    // A bitmap without any alpha is solid.
    let solid = pixels.iter().all(|p| p[3] == 0);
    for p in pixels {
        if solid {
            p[3] = 255;
        } else if p[3] != 0 && p[3] != 255 {
            let alpha = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = (u32::from(*c) * 255 / alpha).min(255) as u8;
            }
        }
    }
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
