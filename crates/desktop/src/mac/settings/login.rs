//! Start at login. macOS 13 and newer have a login item of the app's own, which the person sees
//! in System Settings; macOS 11 and 12 get a LaunchAgent file that Whirl marks as its own. What
//! is on is asked of the system each time.

use std::fs;
use std::path::{Path, PathBuf};

use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::AnyClass;

use super::super::sys::Id;

const LABEL: &str = "io.github.akshit-bansal11.whirl";
/// The key by which Whirl knows its own LaunchAgent.
const MARK: &str = "<key>XWhirlAutostart</key>";
/// What `status` of a login item says.
const ENABLED: isize = 1;
const NEEDS_APPROVAL: isize = 2;

const APPROVE: &str = "macOS wants your approval first: open System Settings > General > \
                       Login Items and switch Whirl on";
const REFUSED: &str = "macOS did not change the login item. Move Whirl to the Applications \
                       folder and try again.";
const FAILED: &str = "The start at login could not be changed";
const MOVE_FIRST: &str = "Move Whirl to the Applications folder first";
const IN_THE_WAY: &str = "Another program's LaunchAgent file is in the way";

/// Runs `f` with the app's own login item. `None` before macOS 13, which has none. Loaded here
/// and not linked, so that the program still starts there.
fn with_item<R>(f: impl FnOnce(Id) -> R) -> Option<R> {
    autoreleasepool(|_| {
        // SAFETY: loads a framework of the system, which stays loaded.
        unsafe {
            libc::dlopen(
                c"/System/Library/Frameworks/ServiceManagement.framework/ServiceManagement"
                    .as_ptr(),
                libc::RTLD_LAZY,
            )
        };
        let class = AnyClass::get(c"SMAppService")?;
        // SAFETY: the class method that gives the item of the running app.
        let item: Id = unsafe { msg_send![class, mainAppService] };
        (!item.is_null()).then(|| f(item))
    })
}

fn status(item: Id) -> isize {
    // SAFETY: reads a property of the item.
    unsafe { msg_send![item, status] }
}

fn register(item: Id, on: bool) -> bool {
    let error = std::ptr::null_mut::<Id>();
    // SAFETY: both take a place for an error, which is not asked for.
    unsafe {
        if on {
            msg_send![item, registerAndReturnError: error]
        } else {
            msg_send![item, unregisterAndReturnError: error]
        }
    }
}

fn agent_file() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("No home folder")?;
    Ok(PathBuf::from(home).join(format!("Library/LaunchAgents/{LABEL}.plist")))
}

/// The program as it really lies, without links.
fn program() -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|_| FAILED.to_owned())
}

/// A path as the text of a plist's string. `None` when it cannot be written down.
fn string(path: &Path) -> Option<String> {
    let path = path.to_str().filter(|p| !p.chars().any(char::is_control))?;
    let path = path.replace('&', "&amp;");
    let path = path.replace('<', "&lt;").replace('>', "&gt;");
    Some(format!("<string>{path}</string>"))
}

/// Whether the file at `file` is Whirl's. `None` when there is none.
fn ours(file: &Path) -> Option<bool> {
    fs::symlink_metadata(file).ok()?;
    Some(fs::read_to_string(file).is_ok_and(|text| text.contains(MARK)))
}

/// Whether the file is Whirl's and starts this very program.
fn starts(file: &Path, program: &Path) -> bool {
    let Some(word) = string(program) else {
        return false;
    };
    fs::read_to_string(file).is_ok_and(|text| text.contains(MARK) && text.contains(&word))
}

/// Writes or removes the LaunchAgent. A file that Whirl did not write is left as it is.
fn set_agent(file: &Path, program: &Path, on: bool) -> Result<(), String> {
    let found = ours(file);
    if found == Some(false) {
        return if on {
            Err(IN_THE_WAY.to_owned())
        } else {
            Ok(())
        };
    }
    let failed = |_| FAILED.to_owned();
    if !on {
        return match found {
            Some(_) => fs::remove_file(file).map_err(failed),
            None => Ok(()),
        };
    }
    // macOS runs a downloaded app that was not moved from a folder that does not stay.
    if program
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation")
    {
        return Err(MOVE_FIRST.to_owned());
    }
    let word = string(program).ok_or(FAILED)?;
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>{LABEL}</string>\n\
         <key>ProgramArguments</key><array>{word}</array>\n\
         <key>RunAtLoad</key><true/>\n\
         {MARK}<true/>\n\
         </dict></plist>\n"
    );
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    fs::write(file, text).map_err(failed)
}

pub fn enabled() -> Result<bool, String> {
    let agent = starts(&agent_file()?, &program()?);
    match with_item(status) {
        Some(ENABLED) => Ok(true),
        Some(NEEDS_APPROVAL) => Err(APPROVE.to_owned()),
        // A file written before the system was updated still starts Whirl.
        _ => Ok(agent),
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let (file, program) = (agent_file()?, program()?);
    let item = with_item(|item| {
        let before = status(item);
        let done = match (on, before) {
            (true, ENABLED | NEEDS_APPROVAL) => true,
            (true, _) => register(item, true),
            (false, ENABLED | NEEDS_APPROVAL) => register(item, false),
            (false, _) => true,
        };
        // Registering fails too when it is the person who has to say yes.
        match status(item) {
            NEEDS_APPROVAL if on => Err(APPROVE.to_owned()),
            _ if done => Ok(()),
            _ => Err(REFUSED.to_owned()),
        }
    });
    match item {
        // The login item replaces the file.
        Some(result) => result.and_then(|()| set_agent(&file, &program, false)),
        None => set_agent(&file, &program, on),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_file_is_written_over_or_removed_and_it_names_the_program() {
        let dir = std::env::temp_dir().join(format!("whirl-agent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("LaunchAgents/whirl.plist");
        let program = Path::new("/Applications/A & <B>.app/Contents/MacOS/whirl");
        set_agent(&file, program, true).expect("written");
        assert!(starts(&file, program));
        assert!(!starts(&file, Path::new("/elsewhere/whirl")));
        // The system reads it as a property list with that very path.
        let read = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments.0", "raw", "-o", "-"])
            .arg(&file)
            .output()
            .expect("plutil");
        if read.status.success() {
            let read = String::from_utf8_lossy(&read.stdout);
            assert_eq!(read.trim_end(), program.to_str().expect("text"));
        }
        set_agent(&file, program, false).expect("removed");
        assert!(!file.exists());
        fs::write(&file, "<plist/>").expect("theirs");
        assert!(set_agent(&file, program, true).is_err());
        set_agent(&file, program, false).expect("left alone");
        assert!(file.exists());
        let moved = Path::new("/private/var/AppTranslocation/x/d/A.app/Contents/MacOS/whirl");
        assert_eq!(
            set_agent(&dir.join("new.plist"), moved, true),
            Err(MOVE_FIRST.to_owned())
        );
        assert!(string(Path::new("/a\n")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
