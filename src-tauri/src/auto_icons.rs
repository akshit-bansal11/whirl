//! Icons an app or a website has of its own. `whirl-convert.exe` reads the files and the network;
//! here its PNG is checked, kept in `%APPDATA%\Whirl\icons` under its content hash, and its name
//! handed back for the item's `icon` field. Nothing here logs a name or an address.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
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
const UNREAD: &str = "Your config.json could not be read, so no website is asked";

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
            // A config that cannot be read says nothing about the switch.
            let unread = matches!(what, What::Site(_)) && !data_dir().is_some_and(|d| readable(&d));
            if unread {
                Err(UNREAD.to_owned())
            } else {
                fetch(
                    converter::find().as_deref(),
                    dir().as_deref(),
                    &what,
                    allowed,
                )
            }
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
    make(exe, dir, what.request().into_bytes()).map(|id| format!("auto:{id}"))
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
fn unused(dir: &Path, used: &[&str]) -> Vec<PathBuf> {
    let mut unused = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".png")) else {
            continue;
        };
        let ours = picture_icon::id(&format!("pic:{id}")).is_some();
        if ours && !used.contains(&id) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            unused.push(entry.path());
        }
    }
    unused
}

/// Whether the saved config is there and is read without a problem. Never writes one.
fn readable(data: &Path) -> bool {
    store::read_existing(data).is_some()
}

/// The config whose unused icons may be recycled. None when this start made it, when it cannot be
/// read, or when an unreadable one was set aside: their pictures would all look unused.
fn sweepable(data: &Path, created: bool) -> Option<Config> {
    let set_aside = fs::read_dir(data).into_iter().flatten().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("config.broken-")
    });
    if created || set_aside {
        return None;
    }
    store::read_existing(data)
}

/// Recycles unused icons, at most once a day.
fn sweep(data: &Path, created: bool) {
    let mark = data.join("icons").join("swept");
    let recent = fs::metadata(&mark)
        .and_then(|m| m.modified())
        .is_ok_and(|at| {
            SystemTime::now()
                .duration_since(at)
                .is_ok_and(|age| age < DAY)
        });
    // No icon is made meanwhile, and the settings window may hold names that are not saved yet.
    let _one = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
    if recent || settings_ui::is_open() {
        return;
    }
    let Some(config) = sweepable(data, created) else {
        return;
    };
    for file in unused(&data.join("icons"), &picture_icon::used(&config)) {
        // One that stays is tried again another day.
        let _ = converter::recycle(&file);
    }
    // Without the folder there is nothing to note.
    let _ = fs::write(&mark, []);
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

/// Notes that the upgrade is done, so it never runs again.
fn upgraded(data: &Path) {
    let folder = data.join("icons");
    let _ = fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("upgraded"), []));
}

/// The apps to upgrade. With none, that is noted at once.
fn wanted(config: &Config, data: &Path) -> Vec<(What, String)> {
    if data.join("icons").join("upgraded").exists() {
        return Vec::new();
    }
    let wanted = picture_icon::shipped_apps(config);
    if wanted.is_empty() {
        upgraded(data);
    }
    wanted
}

/// Once ever: the shipped items that open an app get that app's icon. On this PC only.
fn upgrade(app: &AppState, data: &Path) {
    if converter::find().is_none() {
        return;
    }
    let wanted = wanted(&app.config(), data);
    // How many are still to come, and those that came. The last one saves.
    let all = Arc::new(Mutex::new((wanted.len(), Vec::new())));
    for (what, old) in wanted {
        let (all, data) = (all.clone(), data.to_owned());
        request(app, what.clone(), move |app, name| {
            let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
            if let Ok(name) = name {
                all.1.push((what, old, name));
            }
            all.0 -= 1;
            // The settings window holds a copy of its own, which a save would make stale.
            if all.0 > 0 || settings_ui::is_open() || !apply(&mut app.config(), &data, &all.1) {
                return;
            }
            upgraded(&data);
        });
    }
}

/// Called once, when Whirl has started. `created`: this start made the config.
pub(crate) fn start(app: &AppState, created: bool) {
    let Some(data) = data_dir() else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        sweep(&data, created);
        thread::sleep(UPGRADE_AFTER);
        upgrade(&app, &data);
    });
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn reading_the_switch_never_writes_a_config() {
        let dir = std::env::temp_dir().join(format!("whirl-no-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        assert!(!super::readable(&dir));
        assert!(super::sweepable(&dir, false).is_none());
        assert_eq!(std::fs::read_dir(&dir).expect("folder").count(), 0);
    }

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
        let used = ["0123456789abcdef"];
        assert_eq!(
            unused(dir.path(), &used),
            [dir.path().join("fedcba9876543210.png")]
        );
    }

    #[test]
    fn the_clean_up_leaves_a_created_or_broken_config_alone() {
        let dir = Temp::new("icons-sweepable");
        store::save(dir.path(), &defaults()).unwrap();
        assert!(sweepable(dir.path(), false).is_some());
        assert!(sweepable(dir.path(), true).is_none());
        dir.file("config.broken-1.json", b"{");
        assert!(sweepable(dir.path(), false).is_none());
    }

    #[test]
    fn no_website_is_asked_while_the_config_is_unreadable() {
        let dir = Temp::new("icons-unread");
        store::save(dir.path(), &defaults()).unwrap();
        assert!(readable(dir.path()));
        dir.file("config.json", b"{");
        assert!(!readable(dir.path()));
    }

    #[test]
    fn an_upgrade_with_nothing_to_do_is_noted() {
        let dir = Temp::new("icons-nothing");
        let mut config = defaults();
        config.sets.clear();
        config.apps.clear();
        config.text.slots.clear();
        assert!(wanted(&config, dir.path()).is_empty());
        assert!(dir.path().join("icons").join("upgraded").is_file());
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
