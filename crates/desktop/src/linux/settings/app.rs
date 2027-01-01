//! What the settings window will do to the app on Linux: `whirl_app::settings::App`, the list of
//! installed programs and the start at sign-in. The window is not written yet, so only the build
//! that the run drives (`e2e`) has this.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::sync::atomic::AtomicBool;

use whirl_app::converter;
use whirl_app::places::Places;
use whirl_app::session::AppState;
use whirl_app::settings::{App, AppChoice, Icon};
use whirl_core::addons::{AddOn, folder, here};
use whirl_core::config::Config;
use whirl_core::convert::Setting;
use whirl_core::picture_icon::What;

use super::super::display::get as display;
use super::super::{desktop, files};
use crate::icons;

/// The folders below `applications` that are looked into, and the files of all of them. Together
/// they also end a chain of links that runs in a circle.
const MAX_DEPTH: u32 = 4;
const MAX_FILES: usize = 4000;
/// The line by which Whirl knows its own autostart file.
const MARK: &str = "X-Whirl-Autostart=true";

/// The window class of the program at `path`: what a `.desktop` file says, else its own name.
/// Another file is named by itself.
fn window_class(path: &Path) -> Option<String> {
    let name = if path.extension().is_some_and(|e| e == "desktop") {
        let text = desktop::text(path);
        match text
            .as_deref()
            .and_then(|t| desktop::value(t, "StartupWMClass"))
        {
            Some(class) => return Some(class.to_lowercase()),
            None => path.file_stem()?,
        }
    } else {
        path.file_name()?
    };
    name.to_str().map(str::to_lowercase)
}

pub struct LinuxSettings(pub AppState);

/// The installed programs a person would pick from: of files with one name, the first counts.
fn list(data_dirs: &[PathBuf], locale: &str) -> Vec<AppChoice> {
    let mut seen = HashSet::new();
    let mut left = MAX_FILES;
    let mut apps = Vec::new();
    for dir in data_dirs {
        let root = dir.join("applications");
        let mut folders = vec![(root.clone(), 0)];
        while let Some((folder, depth)) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                if left == 0 {
                    break;
                }
                left -= 1;
                let path = entry.path();
                if path.is_dir() {
                    if depth < MAX_DEPTH {
                        folders.push((path, depth + 1));
                    }
                    continue;
                }
                let Some(id) = path
                    .strip_prefix(&root)
                    .ok()
                    .and_then(Path::to_str)
                    .filter(|id| id.ends_with(".desktop"))
                else {
                    continue;
                };
                if !seen.insert(id.replace('/', "-")) {
                    continue;
                }
                let choice = desktop::text(&path).and_then(|text| {
                    let name = shown(&text, locale)?;
                    let target = path.to_str()?.to_owned();
                    Some(AppChoice { name, target })
                });
                apps.extend(choice);
            }
        }
    }
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

/// The name of a program that is to be offered.
fn shown(text: &str, locale: &str) -> Option<String> {
    if desktop::value(text, "NoDisplay") == Some("true") || desktop::launchable(text).is_none() {
        return None;
    }
    let name = localized(text, "Name", locale)?;
    Some(desktop::unescape(name)).filter(|name| !name.is_empty())
}

/// `key[lang_COUNTRY@MODIFIER]` and its shorter forms for a locale such as `de_DE.UTF-8@euro`,
/// else `key`.
fn localized<'a>(text: &'a str, key: &str, locale: &str) -> Option<&'a str> {
    let (locale, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let full = locale.split('.').next().unwrap_or_default();
    let language = full.split('_').next().unwrap_or_default();
    let with = |base: &str| (!modifier.is_empty()).then(|| format!("{base}@{modifier}"));
    [
        with(full),
        Some(full.to_owned()),
        with(language),
        Some(language.to_owned()),
    ]
    .into_iter()
    .flatten()
    .filter(|tag| !tag.is_empty())
    .find_map(|tag| desktop::value(text, &format!("{key}[{tag}]")))
    .or_else(|| desktop::value(text, key))
}

/// The program a sign-in starts: inside an AppImage the image, not what it has unpacked.
fn program(exe: PathBuf, image: Option<OsString>, mounted: Option<OsString>) -> PathBuf {
    // Linux calls the file of a running program that an update replaced "<path> (deleted)".
    let replaced = exe
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"));
    let exe = replaced.map(PathBuf::from).unwrap_or(exe);
    let inside = mounted
        .map(PathBuf::from)
        .is_some_and(|dir| dir.has_root() && exe.starts_with(dir));
    match image.map(PathBuf::from) {
        // An image that started another program leaves its variables to it.
        Some(image) if inside && image.has_root() => image,
        _ => exe,
    }
}

/// A path as the one word of an `Exec` line, by the two rounds of escaping the standard has.
fn exec_word(path: &Path) -> Option<String> {
    let path = path.to_str().filter(|p| !p.chars().any(char::is_control))?;
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.push('\\'),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(c);
    }
    Some(format!("\"{}\"", quoted.replace('\\', "\\\\")))
}

fn ours(file: &Path) -> Option<bool> {
    let text = desktop::text(file)?;
    Some(text.lines().any(|line| line == MARK))
}

fn starts(file: &Path) -> bool {
    ours(file) == Some(true)
        && desktop::text(file).is_some_and(|text| desktop::value(&text, "Hidden") != Some("true"))
}

/// Writes or removes the autostart file. A file that Whirl did not write is left as it is.
fn set_start(file: &Path, program: &Path, on: bool) -> Result<(), String> {
    let there = fs::symlink_metadata(file).is_ok();
    if there && ours(file) != Some(true) {
        return if on {
            Err("Another program's autostart file is in the way".to_owned())
        } else {
            Ok(())
        };
    }
    let failed = |_| "The start at sign-in could not be changed".to_owned();
    if !on {
        return if there {
            fs::remove_file(file).map_err(failed)
        } else {
            Ok(())
        };
    }
    let word = exec_word(program).ok_or("The program's path cannot be written down")?;
    let text = format!("[Desktop Entry]\nType=Application\nName=Whirl\nExec={word}\n{MARK}\n");
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    fs::write(file, text).map_err(failed)
}

fn autostart_file() -> Result<PathBuf, String> {
    let dir = desktop::config_home().ok_or("No home folder")?;
    Ok(dir.join("autostart/whirl.desktop"))
}

impl App for LinuxSettings {
    fn config(&self) -> MutexGuard<'_, Config> {
        self.0.config()
    }

    fn places(&self) -> Option<Places> {
        files::places()
    }

    fn fonts(&self) -> Option<Vec<String>> {
        Some(whirl_render::font_families())
    }

    fn registered(&self) -> Option<String> {
        display().registered()
    }

    fn claim(&self, hotkey: &str) -> Result<bool, &'static str> {
        display().claim(hotkey)
    }

    fn release(&self, hotkey: &str) -> Result<(), &'static str> {
        display().release(hotkey)
    }

    fn autostart(&self) -> Result<bool, String> {
        Ok(starts(&autostart_file()?))
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let var = std::env::var_os;
        let program = program(exe, var("APPIMAGE"), var("APPDIR"));
        set_start(&autostart_file()?, &program, on)
    }

    fn converter_options(&self) -> Result<Vec<Setting>, String> {
        let exe = converter::find().ok_or(converter::MISSING)?;
        converter::options(&files::Linux, &exe)
    }

    fn apps(&self) -> Result<Vec<AppChoice>, String> {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
            .unwrap_or_default();
        Ok(list(&desktop::data_dirs(), &locale))
    }

    fn downloads(&self) -> Option<String> {
        let dir = files::downloads().ok()?;
        dir.into_os_string().into_string().ok()
    }

    fn programs(&self) -> Vec<String> {
        let mut names: Vec<String> = display()
            .windows()
            .unwrap_or_default()
            .into_iter()
            .map(|(_, name, _)| name.to_lowercase())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    fn program_name(&self, path: &str) -> Option<String> {
        window_class(Path::new(path))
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
        icons::import(files::Linux, files::icons(), bytes, svg, done);
    }

    fn remove_icon(&self, name: &str, editing: &Config) -> Result<(), String> {
        icons::remove(files::places(), files::icons(), editing, name, files::trash)
    }

    fn request_icon(&self, what: What, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
        let (app, places, dir) = (self.0.clone(), files::places(), files::icons());
        icons::request(files::Linux, app, places, dir, what, done);
    }

    fn addons_page(&self) -> bool {
        !here().is_empty()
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
        whirl_app::addons::download(&files::Linux, &exe, &dir, id, cancelled, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("whirl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("applications/sub")).expect("folder");
        dir
    }

    #[test]
    fn an_app_wheel_is_for_the_window_class() {
        let dir = folder("class");
        let file = dir.join("org.Example.Editor.desktop");
        fs::write(&file, "[Desktop Entry]\nStartupWMClass=MyEditor\n").expect("file");
        assert_eq!(window_class(&file).as_deref(), Some("myeditor"));
        fs::write(&file, "[Desktop Entry]\nName=Editor\n").expect("file");
        assert_eq!(window_class(&file).as_deref(), Some("org.example.editor"));
        let binary = Path::new("/usr/bin/Foo");
        assert_eq!(window_class(binary).as_deref(), Some("foo"));
    }

    #[test]
    fn the_apps_that_are_to_be_seen_are_listed_by_their_names() {
        let (mine, shared) = (folder("mine"), folder("shared"));
        let write = |dir: &Path, id: &str, rest: &str| {
            let text = format!("[Desktop Entry]\nType=Application\nExec=true\n{rest}\n");
            fs::write(dir.join("applications").join(id), text).expect("file");
        };
        write(
            &shared,
            "b.desktop",
            "Name=Bee\nName[de]=Biene\nName[de_AT]=Imme",
        );
        write(&shared, "sub/a.desktop", "Name=ant");
        write(&shared, "none.desktop", "Name=N\nNoDisplay=true");
        write(&shared, "gone.desktop", "Name=G");
        write(&mine, "gone.desktop", "Name=G\nHidden=true");
        write(
            &shared,
            "try.desktop",
            "Name=T\nTryExec=no-such-program-here",
        );
        // A link back to where it lies does not run in a circle.
        let sub = shared.join("applications/sub");
        std::os::unix::fs::symlink(&sub, sub.join("again")).expect("link");
        let dirs = [mine.clone(), shared.clone()];
        let names = |locale: &str| -> Vec<String> {
            list(&dirs, locale).into_iter().map(|a| a.name).collect()
        };
        assert!(names("C").starts_with(&["ant".to_owned()]));
        assert!(names("de_DE.UTF-8").contains(&"Biene".to_owned()));
        assert!(names("de_AT.UTF-8").contains(&"Imme".to_owned()));
        assert!(
            !names("C")
                .iter()
                .any(|n| ["N", "G", "T"].contains(&n.as_str()))
        );
        let _ = fs::remove_dir_all(&mine);
        let _ = fs::remove_dir_all(&shared);
    }

    #[test]
    fn a_hostile_path_stays_one_word_and_only_our_file_is_removed() {
        let dir = folder("start");
        let file = dir.join("autostart/whirl.desktop");
        let path = Path::new("/opt/a \"b\" $c `d` \\e 100%f;/whirl");
        set_start(&file, path, true).expect("written");
        assert!(starts(&file));
        let text = desktop::text(&file).expect("read");
        let entry = desktop::launchable(&text).expect("a program");
        assert_eq!(entry.exec, [path.to_str().expect("text")]);
        set_start(&file, path, false).expect("removed");
        assert!(!file.exists());
        fs::write(&file, "[Desktop Entry]\nExec=other\n").expect("theirs");
        assert!(set_start(&file, path, true).is_err());
        set_start(&file, path, false).expect("left alone");
        assert!(file.exists() && !starts(&file));
        assert!(exec_word(Path::new("/a\nExec=x")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_appimage_is_started_as_the_image() {
        let inside = || PathBuf::from("/tmp/.mount_x/usr/bin/whirl");
        let image = || Some(OsString::from("/home/a/Whirl.AppImage"));
        let mounted = Some(OsString::from("/tmp/.mount_x"));
        assert_eq!(
            program(inside(), image(), mounted),
            Path::new("/home/a/Whirl.AppImage")
        );
        // Another image's variables are not ours.
        let other = Some(OsString::from("/tmp/.mount_y"));
        assert_eq!(program(inside(), image(), other), inside());
        assert_eq!(program(inside(), None, None), inside());
        let replaced = PathBuf::from("/usr/lib/whirl/whirl (deleted)");
        assert_eq!(
            program(replaced, None, None),
            Path::new("/usr/lib/whirl/whirl")
        );
    }
}
