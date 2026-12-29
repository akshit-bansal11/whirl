//! Icons an app or a website has of its own. `whirl-convert.exe` reads the files and the network;
//! here its PNG is checked, kept in `%APPDATA%\Whirl\icons` under its content hash, and its name
//! handed back for the item's `icon` field. Nothing here logs a name or an address.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, SystemTime};

use whirl_core::config::Config;
use whirl_core::picture_icon::{self, What};
use whirl_core::store;

use crate::wheel::AppState;
use crate::{converter, data_dir, paint, settings_ui};

/// The largest PNG the helper may give.
const MAX_PNG: usize = 64 * 1024;
/// How long after the start the shipped items get their app's icon.
const UPGRADE_AFTER: Duration = Duration::from_secs(10);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const OFF: &str = "Website icons are switched off";
const BROKEN: &str = "The icon could not be made";

/// One helper at a time.
static QUEUE: Mutex<()> = Mutex::new(());

pub(crate) fn dir() -> Option<PathBuf> {
    Some(data_dir()?.join("icons"))
}

/// Gets the icon of `what` in the background and calls `done` on the main thread with its
/// `auto:` name or one sentence. The caller gives the name only to items that still target
/// `what`: `picture_icon::set_icon` does.
pub(crate) fn request(
    app: &AppState,
    what: What,
    done: impl FnOnce(&AppState, Result<String, String>) + Send + 'static,
) {
    let app = app.clone();
    thread::spawn(move || {
        let name = {
            let _one = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
            // The switch is read when the request is made to the helper, not when it was queued.
            let allowed = app.config().site_icons;
            fetch(
                converter::find().as_deref(),
                dir().as_deref(),
                &what,
                allowed,
            )
        };
        app.post(move |app| done(app, name));
    });
}

/// A PNG, JPG, ICO or WEBP the user picked, as a `pic:` name. Waits for the helper, a few
/// seconds at the most.
pub fn import_picture(bytes: &[u8]) -> Result<String, String> {
    let _one = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
    import(converter::find().as_deref(), dir().as_deref(), bytes)
}

fn import(exe: Option<&Path>, dir: Option<&Path>, bytes: &[u8]) -> Result<String, String> {
    let mut input = b"{\"picture\":null}\n".to_vec();
    input.extend_from_slice(bytes);
    make(exe, dir, input).map(|id| format!("pic:{id}"))
}

/// The switch off means no website request at all.
fn fetch(
    exe: Option<&Path>,
    dir: Option<&Path>,
    what: &What,
    site_icons: bool,
) -> Result<String, String> {
    if matches!(what, What::Site(_)) && !site_icons {
        return Err(OFF.to_owned());
    }
    let mut input = what.request().to_string().into_bytes();
    input.push(b'\n');
    make(exe, dir, input).map(|id| format!("auto:{id}"))
}

fn make(exe: Option<&Path>, dir: Option<&Path>, input: Vec<u8>) -> Result<String, String> {
    let exe = exe.ok_or(converter::MISSING)?;
    let dir = dir.ok_or("No settings folder")?;
    let out = converter::item_icon(exe, input)?;
    if !out.starts_with(b"\x89PNG") {
        let said = String::from_utf8_lossy(&out);
        let plain = !said.is_empty() && said.len() <= 100 && !said.contains(char::is_control);
        return Err(if plain {
            said.into_owned()
        } else {
            BROKEN.to_owned()
        });
    }
    keep(dir, &out)
}

/// A real PNG of the one size, within the limit.
fn sound(png: &[u8]) -> bool {
    const SIZE: [u8; 8] = [0, 0, 0, 96, 0, 0, 0, 96];
    png.len() <= MAX_PNG
        && png.starts_with(b"\x89PNG\r\n\x1a\n")
        && png.get(16..24) == Some(SIZE.as_slice())
        && paint::is_picture(png)
}

/// FNV-1a: only to name a file by what is in it.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Stores a checked picture and gives its 16 hex digits.
fn keep(dir: &Path, png: &[u8]) -> Result<String, String> {
    if !sound(png) {
        return Err(BROKEN.to_owned());
    }
    let id = format!("{:016x}", hash(png));
    let file = dir.join(format!("{id}.png"));
    if fs::read(&file).is_ok_and(|held| held == png) {
        return Ok(id);
    }
    let temp = dir.join(format!("{id}.tmp"));
    fs::create_dir_all(dir)
        .and_then(|()| fs::write(&temp, png))
        .and_then(|()| fs::rename(&temp, &file))
        .map_err(|_| "The icon could not be saved".to_owned())?;
    Ok(id)
}

/// The files of this module's own naming that nothing uses.
fn unused(dir: &Path, used: &HashSet<&str>) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| {
            let name = entry.file_name();
            name.to_str()
                .and_then(|name| name.strip_suffix(".png"))
                .is_some_and(|id| {
                    picture_icon::id(&format!("pic:{id}")).is_some() && !used.contains(id)
                })
        })
        .map(|entry| entry.path())
        .collect()
}

/// Recycles unused icons, at most once a day. Never with a config that could not be read: its
/// pictures would all look unused.
fn sweep(data: &Path) {
    let mark = data.join("icons").join("swept");
    let recent = fs::metadata(&mark)
        .and_then(|m| m.modified())
        .is_ok_and(|at| {
            SystemTime::now()
                .duration_since(at)
                .is_ok_and(|age| age < DAY)
        });
    let loaded = store::load(data);
    if recent || loaded.problem.is_some() || loaded.bytes.is_none() {
        return;
    }
    let used: HashSet<&str> = picture_icon::used(&loaded.config).into_iter().collect();
    let files = unused(&data.join("icons"), &used);
    for file in &files {
        if converter::recycle(file).is_err() {
            tracing::warn!("an unused icon stays");
        }
    }
    if mark.parent().is_some_and(Path::is_dir) && fs::write(&mark, []).is_err() {
        tracing::warn!("sweep not noted");
    }
}

/// Writes `found` into the saved config, unless it is being edited or was changed by hand. True
/// when there is nothing left to do.
fn apply(current: &mut Config, data: &Path, found: &[(What, String, String)]) -> bool {
    let loaded = store::load(data);
    let Some(Some(seen)) = loaded.bytes else {
        return false;
    };
    if loaded.problem.is_some() || loaded.config != *current {
        return false;
    }
    let mut config = loaded.config;
    let mut changed = false;
    for (what, old, new) in found {
        changed |= picture_icon::set_icon(&mut config, what, old, new);
    }
    if changed {
        if store::save_unchanged(data, &config, &Some(seen)).is_err() {
            return false;
        }
        *current = config;
    }
    true
}

/// Once ever: the shipped items that open an app get that app's icon. On this PC only.
fn upgrade(app: &AppState, data: &Path) {
    let mark = data.join("icons").join("upgraded");
    if mark.exists() || converter::find().is_none() {
        return;
    }
    let wanted = picture_icon::shipped_apps(&app.config());
    let mut found = Vec::new();
    for (what, old) in wanted {
        let (send, got) = mpsc::channel();
        request(app, what.clone(), move |_, name| {
            let _ = send.send(name);
        });
        // The wheel's thread is gone: try again at the next start.
        let Ok(name) = got.recv() else {
            return;
        };
        if let Ok(name) = name {
            found.push((what, old, name));
        }
    }
    let data = data.to_owned();
    app.post(move |app| {
        // The settings window holds a copy of its own, which this would make stale.
        if settings_ui::is_open() || !apply(&mut app.config(), &data, &found) {
            return;
        }
        let written = fs::create_dir_all(data.join("icons")).and_then(|()| fs::write(mark, []));
        if written.is_err() {
            tracing::warn!("upgrade not noted");
        }
    });
}

/// Called once, when Whirl has started.
pub(crate) fn start(app: &AppState) {
    let Some(data) = data_dir() else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        sweep(&data);
        thread::sleep(UPGRADE_AFTER);
        upgrade(&app, &data);
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use whirl_core::defaults::defaults;

    use super::*;
    use crate::converter::tests::Temp;

    /// The helper built beside the tests. CI names it; without it these tests have no helper.
    pub(crate) fn helper() -> Option<PathBuf> {
        if let Some(named) = std::env::var_os("WHIRL_CONVERT").filter(|v| !v.is_empty()) {
            let named = PathBuf::from(named);
            assert!(named.is_file(), "WHIRL_CONVERT names no file");
            return Some(named);
        }
        let exe = std::env::current_exe().ok()?;
        Some(exe.parent()?.parent()?.join("whirl-convert.exe")).filter(|p| p.is_file())
    }

    /// The `auto:` name of an app's real icon, kept in `dir`.
    pub(crate) fn app_icon(exe: &Path, dir: &Path, target: &str) -> String {
        let what = What::App(target.to_owned());
        fetch(Some(exe), Some(dir), &what, true).expect(target)
    }

    #[test]
    fn only_a_sound_png_is_stored_and_under_its_content() {
        let dir = Temp::new("icons-keep");
        for bad in [
            &b"not a picture"[..],
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x60\0\0\0\x60",
        ] {
            assert_eq!(keep(dir.path(), bad), Err(BROKEN.to_owned()));
        }
        let Some(exe) = helper() else {
            eprintln!("no helper built: the rest runs in CI");
            return;
        };
        let source = include_bytes!("../../assets/ring.png");
        let name = import(Some(&exe), Some(dir.path()), source).unwrap();
        let id = picture_icon::id(&name).unwrap();
        assert!(name.starts_with("pic:"));
        let held = fs::read(dir.path().join(format!("{id}.png"))).unwrap();
        assert!(sound(&held));
        assert_eq!(
            import(Some(&exe), Some(dir.path()), source),
            Ok(name.clone())
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(
            import(Some(&exe), Some(dir.path()), b"<svg/>"),
            Err("Pick a PNG, JPG, ICO or WEBP picture".to_owned())
        );
    }

    #[test]
    fn the_switch_off_means_no_request() {
        let site = What::Site("http://127.0.0.1:9".into());
        // No helper is even looked at.
        let never = Path::new("no-such-helper.exe");
        assert_eq!(
            fetch(Some(never), Some(never), &site, false),
            Err(OFF.to_owned())
        );
        let app = What::App("notepad.exe".into());
        assert_ne!(
            fetch(Some(never), Some(never), &app, false),
            Err(OFF.to_owned())
        );
    }

    #[test]
    fn only_unused_files_of_its_own_names_are_unused() {
        let dir = Temp::new("icons-sweep");
        for name in [
            "0123456789abcdef.png",
            "fedcba9876543210.png",
            "0123456789ABCDEF.png",
            "0123456789abcde.png",
            "0123456789abcdef.svg",
            "holiday.png",
        ] {
            dir.file(name, b"x");
        }
        let used = HashSet::from(["0123456789abcdef"]);
        assert_eq!(
            unused(dir.path(), &used),
            [dir.path().join("fedcba9876543210.png")]
        );
    }

    #[test]
    fn the_upgrade_is_saved_only_over_an_untouched_config() {
        let dir = Temp::new("icons-upgrade");
        let mut current = defaults();
        store::save(dir.path(), &current).unwrap();
        let found = vec![(
            What::App("calc.exe".into()),
            "Calculator".to_owned(),
            "auto:0123456789abcdef".to_owned(),
        )];
        // Changed in memory and not yet on disk: left alone.
        let mut edited = current.clone();
        edited.hotkey = "Ctrl+Space".into();
        assert!(!apply(&mut edited, dir.path(), &found));
        assert!(apply(&mut current, dir.path(), &found));
        assert_eq!(store::load(dir.path()).config, current);
        assert_eq!(picture_icon::used(&current), ["0123456789abcdef"]);
    }
}
