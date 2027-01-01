//! The mouse of the person, for the run that drives the app on a Wayland compositor without
//! devices: a virtual pointer that stays as long as its input does.
//!
//! One command a line: `move x y`, `down`, `up`. The screen is 1280 x 800, or as given.
//! `vpointer [width height]`

#[cfg(target_os = "linux")]
mod linux {
    use std::error::Error;
    use std::time::Instant;

    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::{wl_pointer, wl_registry};
    use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
    use wayland_protocols_wlr::virtual_pointer::v1::client::{
        zwlr_virtual_pointer_manager_v1, zwlr_virtual_pointer_v1,
    };

    struct App;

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
    delegate_noop!(App: zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1);
    delegate_noop!(App: zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1);

    pub fn run() -> Result<(), Box<dyn Error>> {
        let mut args = std::env::args().skip(1).filter_map(|a| a.parse().ok());
        let (width, height) = (args.next().unwrap_or(1280), args.next().unwrap_or(800));
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<App>(&conn)?;
        let qh = queue.handle();
        let manager: zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1 =
            globals.bind(&qh, 1..=2, ())?;
        let pointer = manager.create_virtual_pointer(None, &qh, ());
        let start = Instant::now();
        for line in std::io::stdin().lines() {
            let line = line?;
            let mut words = line.split_whitespace();
            let command = words.next();
            let mut number = || words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
            let now = start.elapsed().as_millis() as u32;
            match command {
                Some("move") => {
                    let (x, y) = (number(), number());
                    pointer.motion_absolute(now, x, y, width, height);
                }
                Some("down") => pointer.button(now, 272, wl_pointer::ButtonState::Pressed),
                Some("up") => pointer.button(now, 272, wl_pointer::ButtonState::Released),
                _ => continue,
            }
            pointer.frame();
            queue.roundtrip(&mut App)?;
        }
        Ok(())
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    if linux::run().is_err() {
        std::process::exit(1);
    }
}
