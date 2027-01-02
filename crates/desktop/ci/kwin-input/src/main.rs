//! The mouse and keys of the person on KWin, through its fake input protocol.
//!
//! One command a line on stdin, so that keys and buttons stay held between them:
//! `move x y`, `down`, `up`, `kd key`, `ku key`.

use std::error::Error;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct App;

delegate_noop!(App: ignore OrgKdeKwinFakeInput);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<App>(&conn)?;
    let input: OrgKdeKwinFakeInput = globals.bind(&queue.handle(), 4..=4, ())?;
    input.authenticate("whirl".into(), "test".into());
    for command in std::io::stdin().lines() {
        let command = command?;
        let parts: Vec<&str> = command.split_whitespace().collect();
        let n = |i: usize| parts.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        match parts.first().copied() {
            Some("move") => input.pointer_motion_absolute(f64::from(n(1)), f64::from(n(2))),
            // 272 is the left button.
            Some("down") => input.button(272, 1),
            Some("up") => input.button(272, 0),
            Some("kd") => input.keyboard_key(n(1), 1),
            Some("ku") => input.keyboard_key(n(1), 0),
            _ => println!("unknown: {command}"),
        }
        queue.roundtrip(&mut App)?;
    }
    Ok(())
}
