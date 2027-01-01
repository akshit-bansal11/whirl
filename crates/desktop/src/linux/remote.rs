//! Typing on a Wayland desktop that allows it: the `RemoteDesktop` portal, which KDE and GNOME
//! have and sway has not. The desktop asks the person, and remembers the answer where it offers
//! that. Where there is no clipboard protocol either (GNOME), text is copied through the same
//! session.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::fd::OwnedFd;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use whirl_core::keys::Chord;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

use super::keys::syms;
use super::shortcuts::{PATH, PORTAL, register, request};
use super::{files, secret};
use whirl_app::run::PASSWORD;

const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
const CLIPBOARD: &str = "org.freedesktop.portal.Clipboard";
const TEXT: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];
const KEYBOARD: u32 = 1;
/// Keep the permission until the person takes it back.
const PERSIST: u32 = 2;
/// For the window in front to get the keyboard back from the desktop's question.
const ASKED: Duration = Duration::from_millis(600);
const BETWEEN: Duration = Duration::from_millis(3);

/// Why nothing was typed.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The desktop has no such portal.
    None,
    /// The person, or the desktop, said no.
    No,
    Password,
}

impl Refused {
    pub fn text(&self) -> &'static str {
        match self {
            Self::None => "This desktop lets no program type",
            Self::No => "Your desktop did not let Whirl type",
            Self::Password => PASSWORD,
        }
    }
}

#[derive(Clone)]
struct Session {
    bus: Connection,
    path: OwnedObjectPath,
    clipboard: bool,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// What is served as the clipboard.
static COPIED: Mutex<String> = Mutex::new(String::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn token_file() -> Option<PathBuf> {
    files::places().map(|places| places.data.join("typing-permission"))
}

/// Only for this person to read: it saves asking again.
fn keep(token: &str) {
    let Some(path) = token_file() else {
        return;
    };
    let written = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut file| file.write_all(token.as_bytes()));
    if written.is_err() {
        tracing::warn!("typing permission not kept");
    }
}

/// Writes the copied text to each program that pastes it.
fn serve(bus: Connection) -> zbus::Result<()> {
    let portal = Proxy::new(&bus, PORTAL, PATH, CLIPBOARD)?;
    let asked = portal.receive_signal("SelectionTransfer")?;
    thread::spawn(move || {
        for message in asked {
            let body = message.body();
            let Ok((session, _, serial)) = body.deserialize::<(ObjectPath<'_>, &str, u32)>() else {
                continue;
            };
            let fd = bus
                .call_method(
                    Some(PORTAL),
                    PATH,
                    Some(CLIPBOARD),
                    "SelectionWrite",
                    &(&session, serial),
                )
                .and_then(|reply| reply.body().deserialize::<zbus::zvariant::OwnedFd>());
            let done = fd.is_ok_and(|fd| {
                let text = lock(&COPIED).clone();
                File::from(OwnedFd::from(fd))
                    .write_all(text.as_bytes())
                    .is_ok()
            });
            let _ = bus.call_method(
                Some(PORTAL),
                PATH,
                Some(CLIPBOARD),
                "SelectionWriteDone",
                &(&session, serial, done),
            );
        }
    });
    Ok(())
}

fn open(clipboard: bool) -> zbus::Result<Session> {
    let bus = Connection::session()?;
    register(&bus);
    let options = HashMap::from([
        ("handle_token", Value::from("whirl_remote")),
        ("session_handle_token", Value::from("whirl_remote")),
    ]);
    let mut made = request(&bus, REMOTE, "whirl_remote", "CreateSession", &(options,))?;
    let path = made
        .remove("session_handle")
        .ok_or_else(|| zbus::Error::Failure("no session".to_owned()))?;
    let path = OwnedObjectPath::try_from(String::try_from(path)?)?;
    let mut options = HashMap::from([
        ("handle_token", Value::from("whirl_devices")),
        ("types", Value::from(KEYBOARD)),
        ("persist_mode", Value::from(PERSIST)),
    ]);
    if let Some(token) = token_file().and_then(|path| fs::read_to_string(path).ok()) {
        options.insert("restore_token", Value::from(token));
    }
    let body = (&path, options);
    request(&bus, REMOTE, "whirl_devices", "SelectDevices", &body)?;
    // Asked for before the start, so that one question covers both.
    let none: HashMap<&str, Value<'_>> = HashMap::new();
    let clipboard = clipboard
        && serve(bus.clone()).is_ok()
        && bus
            .call_method(
                Some(PORTAL),
                PATH,
                Some(CLIPBOARD),
                "RequestClipboard",
                &(&path, none),
            )
            .is_ok();
    let options = HashMap::from([("handle_token", Value::from("whirl_start"))]);
    let body = (&path, "", options);
    let mut started = request(&bus, REMOTE, "whirl_start", "Start", &body)?;
    if let Some(token) = started.remove("restore_token") {
        keep(&String::try_from(token)?);
    }
    Ok(Session {
        bus,
        path,
        clipboard,
    })
}

/// The session there is, or a new one. `clipboard` asks for that too.
fn session(clipboard: bool) -> Result<Session, Refused> {
    // Held while the desktop asks, so that it asks once.
    let mut held = lock(&SESSION);
    if let Some(session) = held.as_ref() {
        return Ok(session.clone());
    }
    let session = open(clipboard).map_err(|why| {
        tracing::warn!("typing not allowed: {why}");
        match why {
            zbus::Error::MethodError(..) => Refused::None,
            _ => Refused::No,
        }
    })?;
    *held = Some(session.clone());
    thread::sleep(ASKED);
    Ok(session)
}

/// A session the desktop has ended is forgotten, and the next use asks again.
fn forget() {
    *lock(&SESSION) = None;
}

/// Presses and releases keysyms, in order.
fn press(session: &Session, events: &[(u32, bool)]) -> Result<(), Refused> {
    for &(sym, down) in events {
        let none: HashMap<&str, Value<'_>> = HashMap::new();
        let body = (&session.path, none, sym as i32, u32::from(down));
        session
            .bus
            .call_method(
                Some(PORTAL),
                PATH,
                Some(REMOTE),
                "NotifyKeyboardKeysym",
                &body,
            )
            .map_err(|_| {
                forget();
                Refused::No
            })?;
        thread::sleep(BETWEEN);
    }
    Ok(())
}

/// The keysym that types `c`.
fn keysym(c: char) -> u32 {
    match c {
        '\n' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => u32::from(c),
        other => 0x0100_0000 | u32::from(other),
    }
}

/// Where the desktop tells which field has the keyboard, a password field is left alone.
fn ready(clipboard: bool) -> Result<Session, Refused> {
    let session = session(clipboard)?;
    if secret::password(None) {
        return Err(Refused::Password);
    }
    Ok(session)
}

pub fn type_text(text: &str, clipboard: bool) -> Result<(), Refused> {
    let events: Vec<(u32, bool)> = text
        .chars()
        .filter(|c| *c != '\r')
        .flat_map(|c| [(keysym(c), true), (keysym(c), false)])
        .collect();
    press(&ready(clipboard)?, &events)
}

pub fn send_keys(chords: &[Chord], clipboard: bool) -> Result<(), Refused> {
    let session = ready(clipboard)?;
    for chord in chords {
        let keys: Vec<u32> = chord
            .mods
            .iter()
            .chain([&chord.key])
            .filter_map(|&key| syms(key).first().copied())
            .collect();
        let downs = keys.iter().map(|&key| (key, true));
        let ups = keys.iter().rev().map(|&key| (key, false));
        press(&session, &downs.chain(ups).collect::<Vec<_>>())?;
    }
    Ok(())
}

/// Copies `text` through the portal, where the desktop has no clipboard protocol.
pub fn copy(text: &str) -> bool {
    let Ok(session) = session(true) else {
        return false;
    };
    if !session.clipboard {
        return false;
    }
    text.clone_into(&mut lock(&COPIED));
    let options = HashMap::from([("mime_types", Value::from(TEXT.to_vec()))]);
    session
        .bus
        .call_method(
            Some(PORTAL),
            PATH,
            Some(CLIPBOARD),
            "SetSelection",
            &(&session.path, options),
        )
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_as_keysyms() {
        assert_eq!(keysym('a'), 0x61);
        assert_eq!(keysym('\u{e9}'), 0xe9);
        assert_eq!(keysym('\n'), 0xff0d);
        assert_eq!(keysym('\u{2713}'), 0x0100_2713);
    }
}
