//! Our own OLE drop target for the wheel. It answers Copy or nothing for files, never Move or Link, so a
//! drag source can never take a drop on the wheel as permission to delete the originals. A link
//! from a source that offers nothing but Link is answered with Link.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use whirl_core::links::{Link, dropped_link, host};
use whirl_core::text::web_address;
use windows::Win32::Globalization::IdnToAscii;
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH,
};
use windows::core::{PCWSTR, implement, w};

use crate::settings_ui::system::dropped_text;
use crate::wheel::AppState;
use crate::{drag, window};

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Whether a file dropped on the wheel would reach us.
pub fn installed() -> bool {
    INSTALLED.load(Ordering::Relaxed)
}

/// Registers our drop target on the wheel window. Main thread only.
pub fn install(app: &AppState) {
    let Some(hwnd) = window::handle() else {
        return;
    };
    let target: IDropTarget = Target {
        app: app.clone(),
        accepted: AtomicBool::new(false),
        held: Mutex::new(Dragged::Nothing),
    }
    .into();
    // SAFETY: plain OLE calls on the thread that owns the window; OLE keeps the target alive.
    let registered = unsafe {
        // Already done when something else on this thread did it first, which is fine.
        let _ = OleInitialize(None);
        RegisterDragDrop(HWND(hwnd as *mut c_void), &target)
    };
    if let Err(e) = &registered {
        tracing::warn!("drop target not installed: {e}");
    }
    let count = u8::from(registered.is_ok());
    INSTALLED.store(registered.is_ok(), Ordering::Relaxed);
    tracing::info!("drop target installed windows={count}");
}

#[implement(IDropTarget)]
struct Target {
    app: AppState,
    accepted: AtomicBool,
    /// What the drag over the window carries, for a wheel that replaces the one it entered.
    held: Mutex<Dragged>,
}

/// Runs `body` so that no panic crosses into OLE.
fn guard<T: Default>(body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_default()
}

/// What a drag over the wheel carries.
#[derive(Clone, Default)]
pub enum Dragged {
    Files(Vec<PathBuf>),
    Link(Link),
    #[default]
    Nothing,
}

/// Files win over a link when a drag carries both. Files are only taken as a copy.
fn read(data: Option<&IDataObject>, copy_allowed: bool) -> Dragged {
    let paths = read_paths(data);
    if !paths.is_empty() {
        return if copy_allowed {
            Dragged::Files(paths)
        } else {
            Dragged::Nothing
        };
    }
    data.and_then(read_link)
        .map_or(Dragged::Nothing, Dragged::Link)
}

/// The one address a drag carries, from the forms browsers and pages offer. Text that is
/// anything else is not a link.
fn read_link(data: &IDataObject) -> Option<Link> {
    let named = |name: PCWSTR| {
        // SAFETY: a constant name. Registering a name again gives the same number.
        let format = unsafe { RegisterClipboardFormatW(name) };
        u16::try_from(format)
            .ok()
            .and_then(|format| dropped_text(data, format))
            .unwrap_or_default()
    };
    let url = named(w!("UniformResourceLocatorW"));
    // The address, then the title on a line of its own.
    let moz = named(w!("text/x-moz-url"));
    let text = dropped_text(data, CF_UNICODETEXT.0).unwrap_or_default();
    let offers = [&url, moz.lines().next().unwrap_or_default(), &text].map(ascii_host);
    dropped_link(&offers.each_ref().map(String::as_str))
}

/// An address whose host has letters outside ASCII gets the `xn--` name Windows makes of it, so
/// that the checks see the host that would be asked.
fn ascii_host(text: &str) -> String {
    let Some(url) = web_address(text) else {
        return text.to_owned();
    };
    let host = host(&url);
    if host.is_ascii() {
        return url;
    }
    let wide: Vec<u16> = host.encode_utf16().collect();
    let mut ascii = [0u16; 256];
    // SAFETY: both buffers are given with their lengths.
    let length = unsafe { IdnToAscii(0, &wide, Some(&mut ascii)) };
    match usize::try_from(length).ok().filter(|n| *n > 0) {
        Some(n) => url.replacen(host, &String::from_utf16_lossy(&ascii[..n]), 1),
        None => url,
    }
}

/// Writes the answer: nothing until `body`, told whether the source allows a copy, accepts and
/// says whether what it took is a link.
fn answer(effect: *mut DROPEFFECT, body: impl FnOnce(bool) -> Option<bool>) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes a valid pointer holding the effects the source allows.
    let allowed = unsafe { *effect };
    // SAFETY: as above.
    unsafe { *effect = DROPEFFECT_NONE };
    let copy_allowed = allowed.0 & DROPEFFECT_COPY.0 != 0;
    let taken = guard(|| body(copy_allowed));
    let chosen = match taken {
        Some(_) if copy_allowed => DROPEFFECT_COPY,
        // A browser offers a link only to be linked.
        Some(true) => DROPEFFECT(allowed.0 & DROPEFFECT_LINK.0),
        _ => return,
    };
    // SAFETY: as above.
    unsafe { *effect = chosen };
}

/// The file-system paths in the dragged data. The shell item array comes first because it has no
/// 260 character limit; `CF_HDROP` covers sources the shell reads nothing from.
pub(crate) fn read_paths(data: Option<&IDataObject>) -> Vec<PathBuf> {
    let Some(data) = data else {
        return Vec::new();
    };
    let paths = shell_paths(data);
    if paths.is_empty() {
        hdrop_paths(data)
    } else {
        paths
    }
}

fn shell_paths(data: &IDataObject) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // SAFETY: plain COM calls; each returned string is freed once, after it is copied.
    unsafe {
        let items = match SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) {
            Ok(items) => items,
            Err(e) => {
                // The code only: the message could name a file.
                tracing::info!("no shell items: {:#010x}", e.code().0);
                return paths;
            }
        };
        for i in 0..items.GetCount().unwrap_or(0) {
            // Items with no file path (virtual or device items) fail here and are skipped.
            let Ok(name) = items
                .GetItemAt(i)
                .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            else {
                continue;
            };
            paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.0 as *const c_void));
        }
    }
    paths
}

fn hdrop_paths(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let mut paths = Vec::new();
    // SAFETY: a `CF_HDROP` medium holds an `HDROP`; it is released once, after the reads.
    unsafe {
        let Ok(mut medium) = data.GetData(&raw const format) else {
            return paths;
        };
        let hdrop = HDROP(medium.u.hGlobal.0);
        for i in 0..DragQueryFileW(hdrop, u32::MAX, None) {
            let mut name = vec![0; DragQueryFileW(hdrop, i, None) as usize + 1];
            let length = DragQueryFileW(hdrop, i, Some(&mut name)) as usize;
            paths.push(PathBuf::from(OsString::from_wide(&name[..length])));
        }
        ReleaseStgMedium(&raw mut medium);
    }
    paths
}

impl Target {
    fn hold(&self, dragged: Dragged) {
        if let Ok(mut held) = self.held.lock() {
            *held = dragged;
        }
    }

    /// Screen pixels to pixels inside the wheel window.
    fn client(&self, pt: &POINTL) -> Option<(f64, f64)> {
        let hwnd = window::handle()?;
        let mut point = POINT { x: pt.x, y: pt.y };
        // SAFETY: plain window call with a valid point.
        let ok = unsafe { ScreenToClient(HWND(hwnd as *mut c_void), &raw mut point) };
        ok.as_bool()
            .then(|| (f64::from(point.x), f64::from(point.y)))
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        pdataobj: windows::core::Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.accepted.store(false, Ordering::Relaxed);
        answer(pdweffect, |copy_allowed| {
            let dragged = read(pdataobj.as_ref(), copy_allowed);
            let link = matches!(dragged, Dragged::Link(_));
            self.hold(dragged.clone());
            let taken = drag::enter(&self.app, dragged);
            self.accepted.store(taken, Ordering::Relaxed);
            taken.then_some(link)
        });
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        answer(pdweffect, |_| {
            let held = self
                .held
                .lock()
                .map(|held| held.clone())
                .unwrap_or_default();
            let link = matches!(held, Dragged::Link(_));
            // The window under the pointer was reused for a new drag wheel, so OLE does not
            // enter it again.
            if drag::waiting() && !matches!(held, Dragged::Nothing) {
                let taken = drag::enter(&self.app, held);
                self.accepted.store(taken, Ordering::Relaxed);
            }
            let accepted = self.accepted.load(Ordering::Relaxed) && drag::active();
            if accepted && let Some((x, y)) = self.client(pt) {
                drag::over(x, y);
            }
            accepted.then_some(link)
        });
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.accepted.store(false, Ordering::Relaxed);
        self.hold(Dragged::Nothing);
        guard(|| drag::leave(&self.app));
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: windows::core::Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.hold(Dragged::Nothing);
        let accepted = self.accepted.swap(false, Ordering::Relaxed);
        answer(pdweffect, |copy_allowed| {
            let dragged = if accepted {
                read(pdataobj.as_ref(), copy_allowed)
            } else {
                Dragged::Nothing
            };
            let link = matches!(dragged, Dragged::Link(_));
            drag::dropped(&self.app, dragged, self.client(pt)).then_some(link)
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_international_name_is_checked_and_asked_in_ascii() {
        assert_eq!(
            ascii_host("https://bücher.de/a"),
            "https://xn--bcher-kva.de/a"
        );
        // Circled digits are an address of this PC in another dress.
        let local = ascii_host("http://①②⑦.⓪.⓪.①/");
        assert!(dropped_link(&[&local]) == Some(Link::Local), "{local}");
    }
}
