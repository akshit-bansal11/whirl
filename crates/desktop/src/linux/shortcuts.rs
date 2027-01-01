//! The shortcut of a Wayland desktop: the `GlobalShortcuts` portal, which KDE and GNOME 48 have.
//! The desktop asks the person, and may give another key than the one asked for. Where there is
//! none, the person adds a command to the keyboard settings, and the app says so.

use std::collections::HashMap;
use std::thread;

use whirl_core::keys::accelerator;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::single::Word;

pub(super) const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub(super) const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
/// As the packages name the desktop file.
const APP: &str = "io.github.akshit-bansal11.whirl";
const ID: &str = "open";

/// What is said where the desktop gives no shortcut.
pub const NO_SHORTCUT: &str = "Your desktop gave Whirl no shortcut. In its keyboard settings, \
                               add one that runs: whirl --open";

/// The saved shortcut as the portals write one, if they have a name for its key.
fn trigger(hotkey: &str) -> Option<String> {
    let (mods, key) = accelerator(hotkey).ok()?;
    let key = match u8::try_from(key).ok()? {
        k @ (b'A'..=b'Z' | b'0'..=b'9') => char::from(k).to_ascii_lowercase().to_string(),
        0x20 => "space".to_owned(),
        k @ 0x70..=0x87 => format!("F{}", k - 0x6F),
        _ => return None,
    };
    let names = [(0x8, "LOGO"), (0x2, "CTRL"), (0x1, "ALT"), (0x4, "SHIFT")];
    let mut words: Vec<String> = names
        .into_iter()
        .filter(|(flag, _)| mods & flag != 0)
        .map(|(_, name)| name.to_owned())
        .collect();
    words.push(key);
    Some(words.join("+"))
}

fn refused(why: &str) -> zbus::Error {
    zbus::Error::Failure(why.to_owned())
}

/// Calls a portal method that answers through a Request object. Waits as long as the person
/// takes.
/// Says who this is, for a program outside a sandbox. Older portals cannot be told.
pub(super) fn register(bus: &Connection) {
    let none: HashMap<&str, Value<'_>> = HashMap::new();
    let registry = "org.freedesktop.host.portal.Registry";
    if bus
        .call_method(Some(PORTAL), PATH, Some(registry), "Register", &(APP, none))
        .is_err()
    {
        tracing::info!("portal not told who asks");
    }
}

pub(super) fn request<B>(
    bus: &Connection,
    interface: &str,
    token: &str,
    method: &str,
    body: &B,
) -> zbus::Result<HashMap<String, OwnedValue>>
where
    B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
{
    let me = bus
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"));
    let me = me.ok_or_else(|| refused("no name on the bus"))?;
    let path = format!("{PATH}/request/{me}/{token}");
    let answer = Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request")?;
    let mut answers = answer.receive_signal("Response")?;
    bus.call_method(Some(PORTAL), PATH, Some(interface), method, body)?;
    let answer = answers.next().ok_or_else(|| refused("no answer"))?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    if code != 0 {
        return Err(refused(&format!("{method} answered {code}")));
    }
    Ok(results)
}

/// Binds the shortcut and tells `said` of each press and release, for as long as the desktop
/// does. None when there is no shortcut to be had.
fn listen(hotkey: &str, said: &(impl Fn(Word) + Send + Clone + 'static)) -> zbus::Result<()> {
    let bus = Connection::session()?;
    register(&bus);
    let options = HashMap::from([
        ("handle_token", Value::from("whirl_create")),
        ("session_handle_token", Value::from("whirl")),
    ]);
    let mut made = request(
        &bus,
        SHORTCUTS,
        "whirl_create",
        "CreateSession",
        &(options,),
    )?;
    let session = made
        .remove("session_handle")
        .ok_or_else(|| refused("no session"))?;
    let session = String::try_from(session)?;
    let session = ObjectPath::try_from(session)?;
    let portal = Proxy::new(&bus, PORTAL, PATH, "org.freedesktop.portal.GlobalShortcuts")?;
    let pressed = portal.receive_signal("Activated")?;
    let released = portal.receive_signal("Deactivated")?;
    let mut info = HashMap::from([("description", Value::from("Open the wheel"))]);
    if let Some(trigger) = trigger(hotkey) {
        info.insert("preferred_trigger", Value::from(trigger));
    }
    let options = HashMap::from([("handle_token", Value::from("whirl_bind"))]);
    let shortcuts = vec![(ID, info)];
    let body = (&session, shortcuts, "", options);
    let bound = request(&bus, SHORTCUTS, "whirl_bind", "BindShortcuts", &body)?;
    tracing::info!(shortcuts = ?bound.get("shortcuts"), "shortcut bound by the portal");
    let release = said.clone();
    thread::spawn(move || {
        for _ in released {
            release(Word::Release);
        }
    });
    for _ in pressed {
        said(Word::Open);
    }
    Ok(())
}

/// [`listen`] on a thread of its own; `none` is called when there is no shortcut.
pub fn start(
    hotkey: String,
    said: impl Fn(Word) + Send + Clone + 'static,
    none: impl FnOnce() + Send + 'static,
) {
    thread::spawn(move || {
        if let Err(why) = listen(&hotkey, &said) {
            tracing::warn!("no shortcut from the portal: {why}");
            none();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_shortcut_in_the_portals_words() {
        assert_eq!(trigger("Alt+KeyQ").as_deref(), Some("ALT+q"));
        assert_eq!(
            trigger("Ctrl+Super+Space").as_deref(),
            Some("LOGO+CTRL+space")
        );
        assert_eq!(trigger("Shift+F5").as_deref(), Some("SHIFT+F5"));
        assert_eq!(trigger("Alt+Period"), None);
    }
}
