//! The icons of the settings window, as macOS and Linux both make, list and remove them. Each
//! system says how it runs a program and how it bins a file.

use std::path::{Path, PathBuf};
use std::thread;

use whirl_app::converter::{self, Processes};
use whirl_app::places::Places;
use whirl_app::session::AppState;
use whirl_app::settings::Icon;
use whirl_app::{auto_icons, own_icons};
use whirl_core::config::Config;
use whirl_core::editor;
use whirl_core::picture_icon::What;
use whirl_render::tiny_skia::Pixmap;

type Done = Box<dyn FnOnce(Result<String, String>) + Send>;

fn picture(png: &[u8]) -> bool {
    Pixmap::decode_png(png).is_ok()
}

pub fn own(dir: Option<PathBuf>) -> Vec<Icon> {
    let names = dir.map_or_else(Vec::new, |dir| own_icons::list(&dir));
    names
        .into_iter()
        .map(|name| Icon {
            label: editor::icon_label(&name),
            words: String::new(),
            name,
        })
        .collect()
}

pub fn import(
    system: impl Processes + Send + 'static,
    dir: Option<PathBuf>,
    bytes: Vec<u8>,
    svg: bool,
    done: Done,
) {
    thread::spawn(move || {
        let helper = converter::find();
        done(dir.ok_or_else(no_folder).and_then(|dir| {
            if svg {
                let helper = helper.ok_or(converter::MISSING)?;
                own_icons::import(&system, &helper, &dir, &bytes)
            } else {
                let _one = auto_icons::queue();
                let helper = helper.as_deref();
                auto_icons::import(&system, helper, Some(&dir), &bytes, picture)
            }
        }));
    });
}

fn no_folder() -> String {
    "No settings folder".to_owned()
}

pub fn remove(
    places: Option<Places>,
    dir: Option<PathBuf>,
    editing: &Config,
    name: &str,
    trash: fn(&Path) -> bool,
) -> Result<(), String> {
    let places = places.ok_or_else(no_folder)?;
    let dir = dir.ok_or_else(no_folder)?;
    own_icons::remove(&places.config, &dir, editing, name, |paths| {
        Ok(paths.iter().filter(|path| !trash(path)).count())
    })
}

pub fn request(
    system: impl Processes + Send + 'static,
    app: AppState,
    places: Option<Places>,
    dir: Option<PathBuf>,
    what: What,
    done: Done,
) {
    thread::spawn(move || {
        let _one = auto_icons::queue();
        // The switch is read when the helper is asked, not when the request was made.
        let allowed = app.config().site_icons;
        let readable = places.is_some_and(|p| auto_icons::readable(&p.config));
        if matches!(what, What::Site(_)) && !readable {
            done(Err(auto_icons::UNREAD.to_owned()));
            return;
        }
        done(auto_icons::fetch(
            &system,
            converter::find().as_deref(),
            dir.as_deref(),
            &what,
            allowed,
            picture,
        ));
    });
}
