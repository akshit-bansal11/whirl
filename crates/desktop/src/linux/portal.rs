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

fn choose(bus: &Connection) -> zbus::Result<HashMap<String, OwnedValue>> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let token = format!("whirl{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let sender = bus.unique_name().map_or_else(String::new, |name| {
        name.trim_start_matches(':').replace('.', "_")
    });
    // The answer comes as a signal of an object whose path is known before the call.
    let request = format!("{PATH}/request/{sender}/{token}");
    let request = Proxy::new(bus, PORTAL, request, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let options = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("multiple", Value::from(true)),
    ]);
    bus.call_method(
        Some(PORTAL),
        PATH,
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &("", "Choose files", options),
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

/// The files chosen; none when the chooser was closed. Blocks until then.
pub fn pick_files() -> Result<Vec<PathBuf>, String> {
    let mut results = Connection::session()
        .and_then(|bus| choose(&bus))
        .map_err(|_| NO_CHOOSER.to_owned())?;
    let uris = results
        .remove("uris")
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .unwrap_or_default();
    Ok(uris
        .iter()
        .filter_map(|uri| files::file_path(uri))
        .collect())
}
