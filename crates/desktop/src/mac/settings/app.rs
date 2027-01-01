//! What the settings window does to the app on macOS: `whirl_app::settings::App` and the list
//! of installed apps.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::MutexGuard;
use std::sync::atomic::AtomicBool;

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::converter;
use whirl_app::places::Places;
use whirl_app::session::AppState;
use whirl_app::settings::{App, AppChoice, Icon};
use whirl_core::addons::{AddOn, folder, here};
use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::picture_icon::What;

use super::super::sys::{Id, items, ns, text};
use super::super::{files, hotkey, shell};
use super::login;
use crate::icons;

/// The folders inside an applications folder that are looked into, and the entries of all of
/// them. Together they also end a chain of links that runs in a circle.
const MAX_DEPTH: u32 = 2;
const MAX_ENTRIES: usize = 4000;

pub struct MacSettings(pub AppState);

/// Where apps are installed. The `Utilities` folders are inside these.
fn roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    ["/Applications", "/System/Applications"]
        .into_iter()
        .map(PathBuf::from)
        .chain(home)
        .collect()
}

/// The name Finder shows for the app at `path`, in the person's language.
pub(super) fn display_name(path: &str) -> Option<String> {
    autoreleasepool(|_| {
        // SAFETY: asks the file manager for the name of a path.
        let name: Id = unsafe {
            let manager: Id = msg_send![class!(NSFileManager), defaultManager];
            msg_send![manager, displayNameAtPath: &*ns(path)]
        };
        let name = text(name)?;
        let name = name.strip_suffix(".app").unwrap_or(&name);
        (!name.is_empty()).then(|| name.to_owned())
    })
}

/// What an app wheel is compared with: the app's name in lower case.
fn wheel_name(path: &str) -> Option<String> {
    display_name(path).map(|name| name.to_lowercase())
}

/// The font families of the computer, by name, without the system's hidden ones.
fn families() -> Vec<String> {
    autoreleasepool(|_| {
        // SAFETY: reads the list of the shared font manager.
        let all: Id = unsafe {
            let manager: Id = msg_send![class!(NSFontManager), sharedFontManager];
            msg_send![manager, availableFontFamilies]
        };
        let mut names: Vec<String> = items(all)
            .into_iter()
            .filter_map(text)
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        names
    })
}

/// The apps below `roots`, by name. An app's own folder is not looked into.
fn list(roots: &[PathBuf]) -> Vec<AppChoice> {
    let mut left = MAX_ENTRIES;
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    let mut folders: Vec<(PathBuf, u32)> = roots.iter().map(|root| (root.clone(), 0)).collect();
    while let Some((folder, depth)) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if left == 0 {
                break;
            }
            left -= 1;
            let path = entry.path();
            let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
            if hidden || !path.is_dir() {
                continue;
            }
            if path
                .extension()
                .is_none_or(|e| !e.eq_ignore_ascii_case("app"))
            {
                if depth < MAX_DEPTH {
                    folders.push((path, depth + 1));
                }
                continue;
            }
            let Some(target) = path.to_str().map(str::to_owned) else {
                continue;
            };
            if seen.insert(target.clone())
                && let Some(name) = display_name(&target)
            {
                apps.push(AppChoice { name, target });
            }
        }
    }
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

impl App for MacSettings {
    fn config(&self) -> MutexGuard<'_, Config> {
        self.0.config()
    }

    fn places(&self) -> Option<Places> {
        files::places()
    }

    fn registered(&self) -> Option<String> {
        hotkey::registered()
    }

    fn claim(&self, shortcut: &str) -> Result<bool, &'static str> {
        hotkey::claim(shortcut)
    }

    fn release(&self, shortcut: &str) -> Result<(), &'static str> {
        hotkey::release(shortcut)
    }

    fn autostart(&self) -> Result<bool, String> {
        login::enabled()
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        login::set(on)
    }

    fn converter_options(&self) -> Result<Vec<Setting>, String> {
        let exe = converter::find().ok_or(converter::MISSING)?;
        converter::options(&files::Mac, &exe)
    }

    fn apps(&self) -> Result<Vec<AppChoice>, String> {
        Ok(list(&roots()))
    }

    fn downloads(&self) -> Option<String> {
        let home = std::env::var_os("HOME")?;
        let dir = PathBuf::from(home).join("Downloads");
        dir.into_os_string().into_string().ok()
    }

    fn programs(&self) -> Vec<String> {
        let mut names: Vec<String> = autoreleasepool(|_| shell::programs())
            .into_iter()
            .map(|(_, name)| name.to_lowercase())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    fn program_name(&self, path: &str) -> Option<String> {
        wheel_name(path)
    }

    fn fonts(&self) -> Option<Vec<String>> {
        Some(families())
    }

    fn own_icons(&self) -> Vec<Icon> {
        icons::own(files::icons())
    }

    fn import_icon(
        &self,
        bytes: Vec<u8>,
        svg: bool,
        done: Box<dyn FnOnce(Result<String, String>) + Send>,
    ) {
        icons::import(files::Mac, files::icons(), bytes, svg, done);
    }

    fn remove_icon(&self, name: &str, editing: &Config) -> Result<(), String> {
        icons::remove(files::places(), files::icons(), editing, name, files::trash)
    }

    fn request_icon(&self, what: What, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
        let (app, places, dir) = (self.0.clone(), files::places(), files::icons());
        icons::request(files::Mac, app, places, dir, what, done);
    }

    fn addons_page(&self) -> bool {
        true
    }

    fn addon_list(&self) -> &'static [AddOn] {
        here()
    }

    fn addon_dir(&self) -> Option<PathBuf> {
        folder()
    }

    fn download_addon(
        &self,
        id: &str,
        cancelled: &AtomicBool,
        on: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        let exe = converter::find().ok_or(converter::MISSING)?;
        let dir = folder().ok_or("No home folder")?;
        whirl_app::addons::download(&files::Mac, &exe, &dir, id, cancelled, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_of_the_computer_are_listed() {
        let fonts = families();
        assert!(fonts.iter().any(|name| name == "Helvetica"), "{fonts:?}");
        assert!(!fonts.iter().any(|name| name.starts_with('.')));
    }

    #[test]
    fn an_app_wheel_is_for_the_name_of_the_app() {
        let name = wheel_name("/System/Applications/TextEdit.app").expect("a name");
        assert_eq!(name, name.to_lowercase());
        assert!(!name.ends_with(".app"), "{name}");
    }

    #[test]
    fn apps_are_listed_to_a_depth_and_a_circle_of_links_ends() {
        let dir = std::env::temp_dir().join(format!("whirl-apps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for folder in [
            "Bee.app/Contents/Inner.app",
            "Utilities/ant.app",
            "a/b/c/Deep.app",
            ".Hidden.app",
        ] {
            fs::create_dir_all(dir.join(folder)).expect("folder");
        }
        fs::write(dir.join("File.app"), "x").expect("file");
        std::os::unix::fs::symlink(&dir, dir.join("Utilities/again")).expect("link");
        let names: Vec<String> = list(&[dir.clone(), dir.clone()])
            .into_iter()
            .map(|app| app.name)
            .collect();
        // Through the link the same apps show again by other paths, to the depth and no further.
        assert!(names.starts_with(&["ant".to_owned()]), "{names:?}");
        assert!(names.contains(&"Bee".to_owned()), "{names:?}");
        assert!(
            !names
                .iter()
                .any(|n| ["Inner", "Deep", "File", ".Hidden"].contains(&n.as_str())),
            "{names:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_system_apps_are_found() {
        let apps = list(&[PathBuf::from("/System/Applications")]);
        let targets: Vec<&str> = apps.iter().map(|app| app.target.as_str()).collect();
        assert!(targets.contains(&"/System/Applications/TextEdit.app"));
        assert!(targets.contains(&"/System/Applications/Utilities/Terminal.app"));
    }
}
