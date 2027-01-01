//! The thread that owns the event queue. It keeps what the wheel's thread asks about and sends
//! it the rest.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_keyboard, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_subcompositor, wl_subsurface, wl_surface,
};
use wayland_client::{
    Connection, Dispatch, Proxy as _, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use whirl_app::swipe::Swipe;

use super::data::{self, Mimes};
use super::window::Role;
use super::{Event, Wayland};
use crate::linux::run::{Msg, send};

/// The main and the second mouse button, by their evdev numbers.
const LEFT: u32 = 272;
const RIGHT: u32 = 273;
/// Touch pad axis units per notch.
const AXIS_STEP: f64 = 10.0;

pub struct State {
    pub wayland: &'static Wayland,
    pub pointer: Option<wl_pointer::WlPointer>,
    pub keyboard: Option<wl_keyboard::WlKeyboard>,
    /// The pointer and the keyboard are on the wheel that is up now.
    pub over: bool,
    pub focused: bool,
    /// The keyboard left the wheel, and has not come back yet.
    pub lost: bool,
    /// A drag of files or a link is over the wheel.
    pub dragging: bool,
    /// The source of axis events in the current pointer frame.
    pub axis_source: Option<wl_pointer::AxisSource>,
    pub swipe: Swipe,
}

impl State {
    /// Sends `event` for the wheel that is up.
    fn tell(&self, event: Event) {
        let wheel = self.wayland.shared().wheel;
        send(Msg::Wayland(wheel, event));
    }

    fn at(&mut self, x: f64, y: f64) -> (i16, i16) {
        let at = (x.round() as i16, y.round() as i16);
        let mut shared = self.wayland.shared();
        shared.pointer = at;
        shared.entered = true;
        drop(shared);
        self.wayland.changed.notify_all();
        at
    }

    /// After all that arrived together: sway 1.9 takes the keyboard away and gives it straight
    /// back when another keyboard types, which is no loss of the wheel's.
    pub fn settle(&mut self) {
        if std::mem::take(&mut self.lost) {
            self.tell(Event::Focus(false));
        }
    }

    fn is_wheel(&self, surface: &wl_surface::WlSurface) -> bool {
        let shared = self.wayland.shared();
        shared
            .overlay
            .as_ref()
            .is_some_and(|o| o.parent == *surface)
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        // A screen plugged in later.
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
            && interface == wl_output::WlOutput::interface().name
        {
            let _: wl_output::WlOutput = registry.bind(name, version.min(2), queue, ());
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event {
            let mut shared = state.wayland.shared();
            shared.outputs.insert(output.id(), factor);
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        // Asking for a device the seat does not have ends the connection, and a device that
        // goes away and comes back is asked for again.
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        if !has.contains(wl_seat::Capability::Pointer) {
            state.pointer = None;
        } else if state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(queue, ()));
        }
        if !has.contains(wl_seat::Capability::Keyboard) {
            state.keyboard = None;
        } else if state.keyboard.is_none() {
            state.keyboard = Some(seat.get_keyboard(queue, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                state.over = state.is_wheel(&surface);
                if state.over {
                    let at = state.at(surface_x, surface_y);
                    state.tell(Event::Move(at));
                }
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } if state.over => {
                let at = state.at(surface_x, surface_y);
                state.tell(Event::Move(at));
            }
            wl_pointer::Event::Leave { surface, .. } if state.is_wheel(&surface) => {
                state.over = false;
                state.tell(Event::Leave);
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(pressed),
                ..
            } => {
                let down = pressed == wl_pointer::ButtonState::Pressed;
                if button == LEFT {
                    state.wayland.button.store(down, Ordering::Release);
                    if down {
                        state.tell(Event::Press);
                    } else {
                        state.tell(Event::Release);
                    }
                } else if button == RIGHT && down {
                    state.tell(Event::Secondary);
                }
            }
            wl_pointer::Event::AxisSource { axis_source } => {
                state.axis_source = match axis_source {
                    WEnum::Value(source) => Some(source),
                    WEnum::Unknown(_) => None,
                };
            }
            wl_pointer::Event::Axis {
                axis:
                    WEnum::Value(
                        wl_pointer::Axis::VerticalScroll | wl_pointer::Axis::HorizontalScroll,
                    ),
                value,
                ..
            } if value != 0.0 => {
                let touch = matches!(
                    state.axis_source,
                    Some(wl_pointer::AxisSource::Finger | wl_pointer::AxisSource::Continuous)
                );
                let turn = if touch {
                    state.swipe.add(value / AXIS_STEP, Instant::now())
                } else {
                    Some(if value > 0.0 { 1.0 } else { -1.0 })
                };
                if let Some(turn) = turn {
                    state.tell(Event::Scroll(turn));
                }
            }
            wl_pointer::Event::Frame => state.axis_source = None,
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // The keymap is not read: keys are told apart by their places.
            wl_keyboard::Event::Enter { surface, .. } if state.is_wheel(&surface) => {
                state.focused = true;
                state.lost = false;
                state.tell(Event::Focus(true));
            }
            wl_keyboard::Event::Leave { surface, .. } => {
                state.wayland.shared().enter_down = false;
                if state.is_wheel(&surface) {
                    state.focused = false;
                    state.lost = true;
                }
            }
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                state.wayland.shared().mods = mods_depressed as u16;
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(pressed),
                ..
            } => {
                let Ok(code) = u8::try_from(key) else {
                    return;
                };
                let down = pressed == wl_keyboard::KeyState::Pressed;
                let mods = {
                    let mut shared = state.wayland.shared();
                    if code == super::keys::ENTER {
                        shared.enter_down = down;
                    }
                    shared.mods
                };
                if state.focused {
                    state.tell(Event::Key { code, mods, down });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // Not one of an earlier wheel: its serial would end the connection.
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                let wayland = state.wayland;
                if let Some(overlay) = wayland.shared().overlay.as_mut()
                    && matches!(&overlay.role, Role::Layer(own) if own == layer)
                {
                    overlay.configure(&wayland.globals, serial, width, height);
                }
                wayland.changed.notify_all();
            }
            zwlr_layer_surface_v1::Event::Closed => state.tell(Event::Closed),
            _ => {}
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Without the fractional scale, the output's own whole one.
        let wl_surface::Event::Enter { output } = event else {
            return;
        };
        let mut shared = state.wayland.shared();
        let factor = shared.outputs.get(&output.id()).copied().unwrap_or(1);
        if let Some(overlay) = shared.overlay.as_mut()
            && overlay.parent == *surface
            && !overlay.has_fraction()
        {
            overlay.scale = Some(f64::from(factor.max(1)));
        }
        drop(shared);
        state.wayland.changed.notify_all();
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            if let Some(overlay) = state.wayland.shared().overlay.as_mut() {
                overlay.scale = Some(f64::from(scale) / 120.0);
            }
            state.wayland.changed.notify_all();
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for State {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        busy: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            busy.store(false, Ordering::Release);
            let stale = state
                .wayland
                .shared()
                .overlay
                .as_ref()
                .is_some_and(|o| o.stale);
            if stale {
                state.tell(Event::Redraw);
            }
        }
    }
}

delegate_noop!(State: wl_compositor::WlCompositor);
delegate_noop!(State: wl_region::WlRegion);
delegate_noop!(State: wl_subcompositor::WlSubcompositor);
delegate_noop!(State: wl_subsurface::WlSubsurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: wl_shm_pool::WlShmPool);
delegate_noop!(State: zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(State: wp_viewporter::WpViewporter);
delegate_noop!(State: wp_viewport::WpViewport);
delegate_noop!(State: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        window: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                if let Some(overlay) = state.wayland.shared().overlay.as_mut()
                    && matches!(&overlay.role, Role::Window(_, own) if own == window)
                {
                    overlay.told = Some((width as u32, height as u32));
                }
            }
            xdg_toplevel::Event::Close => state.tell(Event::Closed),
            _ => {}
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let xdg_surface::Event::Configure { serial } = event else {
            return;
        };
        let wayland = state.wayland;
        if let Some(overlay) = wayland.shared().overlay.as_mut()
            && matches!(&overlay.role, Role::Window(own, _) if own == surface)
            && let Some((width, height)) = overlay.told
        {
            overlay.configure(&wayland.globals, serial, width, height);
        }
        wayland.changed.notify_all();
    }
}

impl Dispatch<wl_callback::WlCallback, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        asked: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.wayland.shared().synced = *asked;
            state.wayland.changed.notify_all();
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    event_created_child!(State, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, Mimes::default()),
    ]);

    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } if state.is_wheel(&surface) => {
                if !data::offers(&offer, data::URI_LIST) {
                    offer.accept(serial, None);
                    offer.destroy();
                    return;
                }
                offer.accept(serial, Some(data::URI_LIST.to_owned()));
                if offer.version() >= 3 {
                    let copy = wl_data_device_manager::DndAction::Copy;
                    offer.set_actions(copy, copy);
                }
                state.dragging = true;
                let at = (x.round() as i16, y.round() as i16);
                state.tell(Event::Drag(offer.clone(), at));
                let wheel = state.wayland.shared().wheel;
                data::fetch(conn.clone(), offer, wheel);
            }
            wl_data_device::Event::Motion { x, y, .. } if state.dragging => {
                state.tell(Event::DragMove((x.round() as i16, y.round() as i16)));
            }
            wl_data_device::Event::Drop if state.dragging => {
                state.dragging = false;
                state.tell(Event::Drop);
            }
            wl_data_device::Event::Leave if std::mem::take(&mut state.dragging) => {
                state.tell(Event::DragLeave);
            }
            wl_data_device::Event::Selection { id } => {
                let old = std::mem::replace(&mut state.wayland.shared().clipboard, id);
                if let Some(old) = old {
                    old.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_offer::WlDataOffer, Mimes> for State {
    fn event(
        _: &mut Self,
        _: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        kinds: &Mimes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            let mut kinds = kinds
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            kinds.push(mime_type);
        }
    }
}

delegate_noop!(State: wl_data_device_manager::WlDataDeviceManager);

delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);
