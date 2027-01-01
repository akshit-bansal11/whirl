//! Whether the keyboard is in a password field. No display system can say; programs that take part
//! in the desktop's accessibility tree (AT-SPI) can. Without it nothing is known.

use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::zvariant::OwnedObjectPath;

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
/// `ATSPI_ROLE_PASSWORD_TEXT`.
const PASSWORD: u32 = 40;
/// Bits of the first word of an accessible's states.
const FOCUSED: u32 = 12;
const SHOWING: u32 = 25;
const MOST_NODES: usize = 400;
const WAIT: Duration = Duration::from_millis(500);

type Node = (String, OwnedObjectPath);

fn bus() -> Option<Connection> {
    let session = Connection::session().ok()?;
    let reply = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .ok()?;
    let address: String = reply.body().deserialize().ok()?;
    Builder::address(address.as_str())
        .ok()?
        .method_timeout(WAIT)
        .build()
        .ok()
}

fn ask(bus: &Connection, node: &Node, method: &str) -> Option<zbus::message::Body> {
    let reply = bus
        .call_method(
            Some(node.0.as_str()),
            node.1.as_str(),
            Some(ACCESSIBLE),
            method,
            &(),
        )
        .ok()?;
    Some(reply.body())
}

fn nodes(bus: &Connection, node: &Node) -> Vec<Node> {
    ask(bus, node, "GetChildren")
        .and_then(|body| body.deserialize().ok())
        .unwrap_or_default()
}

fn pid_of(bus: &Connection, name: &str) -> Option<u32> {
    let reply = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetConnectionUnixProcessID",
            &(name,),
        )
        .ok()?;
    reply.body().deserialize().ok()
}

/// True when the program `pid`, or where that is not known any program, says that its focused
/// field takes a password.
// ponytail: looks at the first few hundred things shown; a field beyond them is not seen.
pub fn password(pid: Option<u32>) -> bool {
    let Some(bus) = bus() else {
        return false;
    };
    let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root");
    let Ok(root) = root else {
        return false;
    };
    let registry = ("org.a11y.atspi.Registry".to_owned(), root);
    let mut todo: Vec<Node> = nodes(&bus, &registry)
        .into_iter()
        .filter(|app| pid.is_none_or(|pid| pid_of(&bus, &app.0) == Some(pid)))
        .collect();
    let end = Instant::now() + 4 * WAIT;
    let mut seen = 0;
    while let Some(node) = todo.pop() {
        seen += 1;
        if seen > MOST_NODES || Instant::now() > end {
            break;
        }
        let states: Vec<u32> = ask(&bus, &node, "GetState")
            .and_then(|body| body.deserialize().ok())
            .unwrap_or_default();
        let has = |bit: u32| states.first().is_some_and(|word| word & (1 << bit) != 0);
        let role = || ask(&bus, &node, "GetRole")?.deserialize::<u32>().ok();
        if has(FOCUSED) && role() == Some(PASSWORD) {
            return true;
        }
        // Programs and their windows are not all marked as shown.
        if seen <= 3 || has(SHOWING) {
            todo.extend(nodes(&bus, &node));
        }
    }
    false
}
