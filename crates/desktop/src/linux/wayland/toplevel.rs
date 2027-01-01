//! The open windows and switching to one, by `wlr-foreign-toplevel-management`, which sway has.
//! KDE and GNOME offer no program a list of windows.

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1 as handle, zwlr_foreign_toplevel_manager_v1 as manager,
};

use super::reader::State;

/// The windows of the rules start after the wheel's and "some other".
const FIRST: isize = 3;

pub struct Window {
    pub id: isize,
    handle: handle::ZwlrForeignToplevelHandleV1,
    pub program: String,
    pub title: String,
    /// It has the focus.
    pub active: bool,
}

#[derive(Default)]
pub struct Windows {
    pub open: Vec<Window>,
    /// For activating one.
    pub seat: Option<WlSeat>,
    /// The compositor keeps the list.
    pub known: bool,
    given: isize,
}

impl Windows {
    /// False when there is no such window.
    pub fn activate(&self, id: isize) -> bool {
        let window = self.open.iter().find(|w| w.id == id);
        let (Some(window), Some(seat)) = (window, &self.seat) else {
            return false;
        };
        window.handle.activate(seat);
        true
    }

    fn of(&mut self, handle: &handle::ZwlrForeignToplevelHandleV1) -> Option<&mut Window> {
        self.open.iter_mut().find(|w| w.handle == *handle)
    }
}

impl Dispatch<manager::ZwlrForeignToplevelManagerV1, ()> for State {
    event_created_child!(State, manager::ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (handle::ZwlrForeignToplevelHandleV1, ()),
    ]);

    fn event(
        state: &mut Self,
        _: &manager::ZwlrForeignToplevelManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            let mut shared = state.wayland.shared();
            let windows = &mut shared.windows;
            let id = FIRST + windows.given;
            windows.given += 1;
            windows.open.push(Window {
                id,
                handle: toplevel,
                program: String::new(),
                title: String::new(),
                active: false,
            });
        }
    }
}

impl Dispatch<handle::ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        toplevel: &handle::ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut shared = state.wayland.shared();
        match event {
            handle::Event::Title { title } => {
                if let Some(window) = shared.windows.of(toplevel) {
                    window.title = title;
                }
            }
            handle::Event::AppId { app_id } => {
                if let Some(window) = shared.windows.of(toplevel) {
                    window.program = app_id;
                }
            }
            handle::Event::State { state } => {
                // Numbers of four bytes; 2 is "activated".
                let active = state.chunks(4).any(|one| one == 2u32.to_ne_bytes());
                if let Some(window) = shared.windows.of(toplevel) {
                    window.active = active;
                }
            }
            handle::Event::Closed => {
                shared.windows.open.retain(|w| w.handle != *toplevel);
                toplevel.destroy();
            }
            _ => {}
        }
    }
}
