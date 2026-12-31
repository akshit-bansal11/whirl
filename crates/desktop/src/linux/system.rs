//! The system commands, by what desktops have on the bus: the players by MPRIS, the screen lock
//! by the screen saver or logind, sleep and power by logind.

use whirl_app::run::NOT_HERE;
use whirl_core::config::SystemCommand;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const PLAYERS: &str = "org.mpris.MediaPlayer2.";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const LOGIN: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

fn failed<E>(_: E) -> String {
    NOT_HERE.to_owned()
}

fn playing(bus: &Connection, name: &str) -> bool {
    let status = bus
        .call_method(
            Some(name),
            PLAYER_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(PLAYER, "PlaybackStatus"),
        )
        .ok()
        .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
        .and_then(|value| String::try_from(value).ok());
    status.as_deref() == Some("Playing")
}

/// Tells the player that plays, else the first one there is.
fn player(method: &str) -> Result<(), String> {
    let bus = Connection::session().map_err(failed)?;
    let reply = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        )
        .map_err(failed)?;
    let mut names: Vec<String> = reply.body().deserialize().map_err(failed)?;
    names.retain(|name| name.starts_with(PLAYERS));
    names.sort();
    let name = names
        .iter()
        .find(|name| playing(&bus, name))
        .or_else(|| names.first())
        .ok_or(NOT_HERE)?;
    bus.call_method(
        Some(name.as_str()),
        PLAYER_PATH,
        Some(PLAYER),
        method,
        &(),
    )
    .map(drop)
    .map_err(failed)
}

// ponytail: logind only passes the wish on, so a desktop without a screen locker does nothing.
fn lock() -> Result<(), String> {
    let saver = "org.freedesktop.ScreenSaver";
    let path = "/org/freedesktop/ScreenSaver";
    let session = Connection::session().map_err(failed)?;
    if session
        .call_method(Some(saver), path, Some(saver), "Lock", &())
        .is_ok()
    {
        return Ok(());
    }
    Connection::system()
        .map_err(failed)?
        .call_method(
            Some(LOGIN),
            "/org/freedesktop/login1/session/auto",
            Some("org.freedesktop.login1.Session"),
            "Lock",
            &(),
        )
        .map(drop)
        .map_err(failed)
}

/// `Suspend`, `Reboot` or `PowerOff` of logind, when it says the person may.
fn power(method: &str) -> Result<(), String> {
    let bus = Connection::system().map_err(failed)?;
    let can = format!("Can{method}");
    let answer: String = bus
        .call_method(
            Some(LOGIN),
            MANAGER_PATH,
            Some(MANAGER),
            can.as_str(),
            &(),
        )
        .map_err(failed)?
        .body()
        .deserialize()
        .map_err(failed)?;
    // "challenge" asks for a password, which the call allows.
    if answer != "yes" && answer != "challenge" {
        return Err(NOT_HERE.to_owned());
    }
    bus.call_method(Some(LOGIN), MANAGER_PATH, Some(MANAGER), method, &(true,))
        .map(drop)
        .map_err(failed)
}

/// All but the volume, which is a key.
pub fn run(command: SystemCommand) -> Result<(), String> {
    match command {
        SystemCommand::PlayPause => player("PlayPause"),
        SystemCommand::NextTrack => player("Next"),
        SystemCommand::PreviousTrack => player("Previous"),
        SystemCommand::Lock => lock(),
        SystemCommand::Sleep => power("Suspend"),
        SystemCommand::Restart => power("Reboot"),
        SystemCommand::ShutDown => power("PowerOff"),
        _ => Err(NOT_HERE.to_owned()),
    }
}
