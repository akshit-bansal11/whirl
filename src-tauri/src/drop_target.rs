//! Our own OLE drop target for the wheel. It answers Copy or nothing, never Move or Link, so a
//! drag source can never take a drop on the wheel as permission to delete the originals.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tauri::AppHandle;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
use windows::core::{BOOL, implement};

use crate::{drag, window};

/// How many windows carry our target.
static INSTALLED: AtomicUsize = AtomicUsize::new(0);

/// Whether a file dropped on the wheel would reach us.
pub fn installed() -> bool {
    INSTALLED.load(Ordering::Relaxed) > 0
}

unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector `install` passes, alive for the whole enumeration.
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
    true.into()
}

/// Replaces the drop target on every child window of the wheel. Main thread only.
pub fn install(app: &AppHandle) {
    let Some(parent) = window::handle(app) else {
        return;
    };
    let mut children: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call.
    let _ = unsafe {
        EnumChildWindows(
            Some(HWND(parent as *mut c_void)),
            Some(collect),
            LPARAM(&raw mut children as isize),
        )
    };
    let mut count = 0;
    for child in children {
        let target: IDropTarget = Target {
            app: app.clone(),
            accepted: AtomicBool::new(false),
        }
        .into();
        // SAFETY: plain OLE calls on the thread that owns the window; OLE keeps the target alive.
        unsafe {
            // Fails when the window had no target, which is fine.
            let _ = RevokeDragDrop(child);
            if RegisterDragDrop(child, &target).is_ok() {
                count += 1;
            }
        }
    }
    INSTALLED.store(count, Ordering::Relaxed);
    tracing::info!("drop target installed windows={count}");
}

#[implement(IDropTarget)]
struct Target {
    app: AppHandle,
    accepted: AtomicBool,
}

/// Runs `body` so that no panic crosses into OLE.
fn guard<T: Default>(body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_default()
}

/// Writes the answer: nothing until `body`, told whether the source allows a copy, accepts.
fn answer(effect: *mut DROPEFFECT, body: impl FnOnce(bool) -> bool) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes a valid pointer holding the effects the source allows.
    let allowed = unsafe { *effect };
    // SAFETY: as above.
    unsafe { *effect = DROPEFFECT_NONE };
    let copy_allowed = allowed.0 & DROPEFFECT_COPY.0 != 0;
    if guard(|| body(copy_allowed)) && copy_allowed {
        // SAFETY: as above.
        unsafe { *effect = DROPEFFECT_COPY };
    }
}

/// The file-system paths in the dragged data. The shell item array comes first because it has no
/// 260 character limit; `CF_HDROP` covers sources the shell reads nothing from.
fn read_paths(data: Option<&IDataObject>) -> Vec<PathBuf> {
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
    /// Screen pixels to pixels inside the wheel window.
    fn client(&self, pt: &POINTL) -> Option<(f64, f64)> {
        let hwnd = window::handle(&self.app)?;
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
            let paths = if copy_allowed {
                read_paths(pdataobj.as_ref())
            } else {
                Vec::new()
            };
            let taken = drag::enter(&self.app, paths);
            self.accepted.store(taken, Ordering::Relaxed);
            taken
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
            let accepted = self.accepted.load(Ordering::Relaxed) && drag::active();
            if accepted && let Some((x, y)) = self.client(pt) {
                drag::over(&self.app, x, y);
            }
            accepted
        });
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.accepted.store(false, Ordering::Relaxed);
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
        let accepted = self.accepted.swap(false, Ordering::Relaxed);
        answer(pdweffect, |copy_allowed| {
            let paths = if accepted && copy_allowed {
                read_paths(pdataobj.as_ref())
            } else {
                Vec::new()
            };
            drag::dropped(&self.app, paths, self.client(pt))
        });
        Ok(())
    }
}
