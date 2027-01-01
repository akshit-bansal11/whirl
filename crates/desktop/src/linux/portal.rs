//! The desktop portal: its picture of the screen and its file chooser.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use whirl_app::run::NOT_HERE;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

use super::files;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const NO_CHOOSER: &str = "No file chooser on this desktop. Drag the files onto the wheel.";

/// Asks for the portal's screenshot tool. The desktop keeps the picture as it always does.
pub fn screenshot() -> Result<(), String> {
    let options = HashMap::from([("interactive", Value::from(true))]);
    Connection::session()
        .and_then(|bus| {
            bus.call_method(
                Some(PORTAL),
                PATH,
                Some("org.freedesktop.portal.Screenshot"),
                "Screenshot",
                &("", options),
            )
        })
        .map(drop)
        .map_err(|_| NOT_HERE.to_owned())
}

fn choose(
    bus: &Connection,
    parent: &str,
    title: &str,
    options: &[(&str, bool)],
) -> zbus::Result<HashMap<String, OwnedValue>> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let token = format!("whirl{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let sender = bus.unique_name().map_or_else(String::new, |name| {
        name.trim_start_matches(':').replace('.', "_")
    });
    // The answer comes as a signal of an object whose path is known before the call.
    let request = format!("{PATH}/request/{sender}/{token}");
    let request = Proxy::new(bus, PORTAL, request, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let mut given = HashMap::from([("handle_token", Value::from(token.as_str()))]);
    given.extend(options.iter().map(|&(key, on)| (key, Value::from(on))));
    bus.call_method(
        Some(PORTAL),
        PATH,
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &(parent, title, given),
    )?;
    let Some(answer) = answers.next() else {
        return Err(zbus::Error::Failure("no answer".to_owned()));
    };
    let (response, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    // Anything but 0 is the person saying no.
    Ok(if response == 0 {
        results
    } else {
        HashMap::new()
    })
}

fn chosen(parent: &str, title: &str, options: &[(&str, bool)]) -> zbus::Result<Vec<PathBuf>> {
    let mut results = choose(&Connection::session()?, parent, title, options)?;
    let uris = results
        .remove("uris")
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .unwrap_or_default();
    Ok(uris
        .iter()
        .filter_map(|uri| files::file_path(uri))
        .collect())
}

/// The files chosen; none when the chooser was closed. Blocks until then.
pub fn pick_files() -> Result<Vec<PathBuf>, String> {
    chosen("", "Choose files", &[("multiple", true)]).map_err(|_| NO_CHOOSER.to_owned())
}

/// One file, or one folder, chosen over the window `parent` names. Blocks until then.
pub fn pick_path(parent: &str, folder: bool) -> Option<PathBuf> {
    let title = if folder {
        "Choose a folder"
    } else {
        "Choose a file"
    };
    let found = chosen(parent, title, &[("modal", true), ("directory", folder)]);
    found.ok()?.into_iter().next()
}

/// Whether there is a file chooser to ask. Blocks.
pub fn has_chooser() -> bool {
    let version = Connection::session().and_then(|bus| {
        Proxy::new(&bus, PORTAL, PATH, "org.freedesktop.portal.FileChooser")?
            .get_property::<u32>("version")
    });
    version.is_ok()
}

/// Whether the desktop asks for dark colours; also when it asks for nothing. Blocks.
pub fn prefers_dark() -> bool {
    let read = |method: &str| -> zbus::Result<u32> {
        let bus = Connection::session()?;
        let reply = bus.call_method(
            Some(PORTAL),
            PATH,
            Some("org.freedesktop.portal.Settings"),
            method,
            &("org.freedesktop.appearance", "color-scheme"),
        )?;
        let owned: OwnedValue = reply.body().deserialize()?;
        let mut value: Value<'_> = owned.into();
        // The older method wraps the value once more.
        while let Value::Value(inner) = value {
            value = *inner;
        }
        Ok(u32::try_from(value)?)
    };
    read("ReadOne").or_else(|_| read("Read")).ok() != Some(2)
}
