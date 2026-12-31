//! Icons an app or a website has of its own. `whirl-convert.exe` reads the files and the network;
//! here its PNG is checked, kept in `%APPDATA%\Whirl\icons` under its content hash, and its name
//! handed back for the item's `icon` field. Nothing here logs a name or an address.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use whirl_app::auto_icons::{self as app, UNREAD, apply, readable, upgraded, wanted};
use whirl_core::picture_icon::What;

use crate::converter::Windows;
use crate::wheel::AppState;
use crate::{converter, data_dir, paint, settings_ui};

/// How long after the start the shipped items get their app's icon.
const UPGRADE_AFTER: Duration = Duration::from_secs(10);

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
            let _one = app::queue();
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
    let _one = app::queue();
    import(converter::find().as_deref(), dir().as_deref(), bytes)
}

fn import(exe: Option<&Path>, dir: Option<&Path>, bytes: &[u8]) -> Result<String, String> {
    app::import(&Windows, exe, dir, bytes, paint::is_picture)
}

fn fetch(
    exe: Option<&Path>,
    dir: Option<&Path>,
    what: &What,
    site_icons: bool,
) -> Result<String, String> {
    app::fetch(&Windows, exe, dir, what, site_icons, paint::is_picture)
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
        app::sweep(&data, created, settings_ui::is_open, |file| {
            let _ = converter::recycle(file);
        });
        thread::sleep(UPGRADE_AFTER);
        upgrade(&app, &data);
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use whirl_app::auto_icons::{BROKEN, keep, sound};
    use whirl_core::picture_icon;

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
            let kept = keep(dir.path(), bad, paint::is_picture);
            assert_eq!(kept, Err(BROKEN.to_owned()));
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
        assert!(sound(&held, paint::is_picture));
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
}
