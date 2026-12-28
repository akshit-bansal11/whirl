//! The Run entry for "Start with Windows". The autostart plugin writes the path without quotes,
//! which breaks on a folder name with a space, so the value is written again here.

use std::path::Path;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::core::{HSTRING, w};

fn quoted(exe: &Path) -> HSTRING {
    let mut value = std::ffi::OsString::from("\"");
    value.push(exe);
    value.push("\"");
    HSTRING::from(value.as_os_str())
}

/// Sets the Run value `name` to the quoted path of `exe`.
pub fn write_quoted(name: &str, exe: &Path) -> Result<(), String> {
    let value = quoted(exe);
    // The size counts the closing NUL, in bytes.
    let size = (value.len() + 1) * size_of::<u16>();
    // SAFETY: the names are NUL-terminated and `value` is readable for `size` bytes.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size as u32,
        )
    };
    code.ok()
        .map_err(|_| "Could not turn on Start with Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_quoted() {
        let exe = Path::new(r"C:\Users\A B\AppData\Local\Whirl\whirl.exe");
        assert_eq!(
            quoted(exe).to_string_lossy(),
            r#""C:\Users\A B\AppData\Local\Whirl\whirl.exe""#
        );
    }

    /// Run by package.yml for the installed app: writes the entry that uninstall has to remove.
    #[test]
    #[ignore = "writes to the registry"]
    fn register_installed() {
        let exe = std::env::var_os("WHIRL_INSTALLED_EXE").expect("WHIRL_INSTALLED_EXE");
        write_quoted("Whirl", Path::new(&exe)).expect("write");
    }
}
