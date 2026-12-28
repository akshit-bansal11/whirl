//! "Start with Windows" without the autostart plugin: the Run value, and the switch Task Manager
//! keeps next to it.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_ANY, RegDeleteKeyValueW, RegGetValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::autostart::write_quoted;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

fn delete(key: PCWSTR, name: &str) -> Result<(), String> {
    // SAFETY: NUL-terminated strings that live through the call.
    let code = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, &HSTRING::from(name)) };
    match code {
        WIN32_ERROR(0) | ERROR_FILE_NOT_FOUND => Ok(()),
        _ => Err("Could not change Start with Windows".to_owned()),
    }
}

pub fn set(name: &str, exe: &Path, on: bool) -> Result<(), String> {
    if on {
        write_quoted(name, exe)?;
        // Without a value here Windows treats the entry as switched on.
        delete(APPROVED, name)
    } else {
        delete(RUN, name)
    }
}

/// On when the Run value is there and Task Manager has not switched it off.
pub fn enabled(name: &str) -> bool {
    let name = HSTRING::from(name);
    // SAFETY: NUL-terminated strings; no data is asked for.
    let run = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_ANY, None, None, None)
    };
    if run.0 != 0 {
        return false;
    }
    let mut state = [0u8; 64];
    let mut size = state.len() as u32;
    // SAFETY: `state` is writable for `size` bytes, and both outlive the call.
    let approved = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            &name,
            RRF_RT_ANY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // An odd first byte is "off".
    approved.0 != 0 || size == 0 || state[0].is_multiple_of(2)
}
