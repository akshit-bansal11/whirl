//! The clipboard without having the keyboard, by data-control: reading the selected text and
//! putting text on the clipboard. KDE has the standard `ext` protocol, sway the older `wlr` one
//! (newer releases both), GNOME neither.

use std::fs::File;
use std::io::Write as _;
use std::os::fd::{BorrowedFd, OwnedFd};
use std::sync::{Arc, PoisonError};
use std::thread;

use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{
    Connection, Dispatch, Proxy as _, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1, ext_data_control_manager_v1, ext_data_control_offer_v1,
    ext_data_control_source_v1,
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1, zwlr_data_control_manager_v1, zwlr_data_control_offer_v1,
    zwlr_data_control_source_v1,
};

use super::Wayland;
use super::data::{self, Mimes};
use super::reader::State;

const TEXT: [&str; 4] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
];

/// The manager and the device of one of the two protocols.
pub enum Control {
    Ext(
        ext_data_control_manager_v1::ExtDataControlManagerV1,
        ext_data_control_device_v1::ExtDataControlDeviceV1,
    ),
    Wlr(
        zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
        zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    ),
}

/// An offer of the selected text, of either.
#[derive(Clone)]
pub enum Offer {
    Ext(ext_data_control_offer_v1::ExtDataControlOfferV1),
    Wlr(zwlr_data_control_offer_v1::ZwlrDataControlOfferV1),
}

impl Offer {
    fn mimes(&self) -> Option<&Mimes> {
        match self {
            Self::Ext(offer) => offer.data(),
            Self::Wlr(offer) => offer.data(),
        }
    }

    fn receive(&self, kind: &str, fd: BorrowedFd<'_>) {
        match self {
            Self::Ext(offer) => offer.receive(kind.to_owned(), fd),
            Self::Wlr(offer) => offer.receive(kind.to_owned(), fd),
        }
    }

    fn destroy(&self) {
        match self {
            Self::Ext(offer) => offer.destroy(),
            Self::Wlr(offer) => offer.destroy(),
        }
    }
}

impl Control {
    /// None where the compositor has neither.
    pub fn bind(list: &GlobalList, seat: &WlSeat, queue: &QueueHandle<State>) -> Option<Self> {
        if let Ok(manager) = list
            .bind::<ext_data_control_manager_v1::ExtDataControlManagerV1, _, _>(queue, 1..=1, ())
        {
            let device = manager.get_data_device(seat, queue, ());
            return Some(Self::Ext(manager, device));
        }
        let manager: zwlr_data_control_manager_v1::ZwlrDataControlManagerV1 =
            list.bind(queue, 2..=2, ()).ok()?;
        let device = manager.get_data_device(seat, queue, ());
        Some(Self::Wlr(manager, device))
    }

    fn set(&self, text: &str, queue: &QueueHandle<State>) {
        let text = Arc::<str>::from(text);
        match self {
            Self::Ext(manager, device) => {
                let source = manager.create_data_source(queue, text);
                TEXT.iter()
                    .for_each(|kind| source.offer((*kind).to_owned()));
                device.set_selection(Some(&source));
            }
            Self::Wlr(manager, device) => {
                let source = manager.create_data_source(queue, text);
                TEXT.iter()
                    .for_each(|kind| source.offer((*kind).to_owned()));
                device.set_selection(Some(&source));
            }
        }
    }
}

impl Wayland {
    /// Puts `text` on the clipboard as its owner. False where the compositor has no way to
    /// without the keyboard.
    pub(super) fn copy(&self, text: &str) -> bool {
        let Some(control) = self.control.get() else {
            return false;
        };
        control.set(text, &self.globals.queue);
        self.conn.flush().is_ok()
    }

    /// The text that is selected, in whatever program.
    pub(super) fn selected(&self) -> Option<String> {
        let offer = self.shared().primary.clone()?;
        let kinds = offer.mimes()?;
        let kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);
        let kind = TEXT.iter().find(|text| kinds.iter().any(|k| k == **text))?;
        data::receive(&self.conn, |fd| offer.receive(kind, fd))
            .filter(|text| !text.trim().is_empty())
    }
}

fn selected(state: &State, offer: Option<Offer>) {
    let old = std::mem::replace(&mut state.wayland.shared().primary, offer);
    if let Some(old) = old {
        old.destroy();
    }
}

/// A program that reads slowly holds up nothing else.
fn send(fd: OwnedFd, text: &Arc<str>) {
    let text = Arc::clone(text);
    thread::spawn(move || {
        let _ = File::from(fd).write_all(text.as_bytes());
    });
}

/// The events of one of the two protocols, which differ only in their names.
macro_rules! protocol {
    ($kind:ident, $device:ident, $Device:ident, $offer:ident, $Offer:ident, $source:ident, $Source:ident) => {
        impl Dispatch<$device::$Device, ()> for State {
            event_created_child!(State, $device::$Device, [
                $device::EVT_DATA_OFFER_OPCODE => ($offer::$Offer, Mimes::default()),
            ]);

            fn event(
                state: &mut Self,
                _: &$device::$Device,
                event: $device::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    // The clipboard is read through the wheel's own data device.
                    $device::Event::Selection { id: Some(id) } => id.destroy(),
                    $device::Event::PrimarySelection { id } => {
                        selected(state, id.map(Offer::$kind));
                    }
                    _ => {}
                }
            }
        }

        impl Dispatch<$offer::$Offer, Mimes> for State {
            fn event(
                _: &mut Self,
                _: &$offer::$Offer,
                event: $offer::Event,
                kinds: &Mimes,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let $offer::Event::Offer { mime_type } = event {
                    let mut kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);
                    kinds.push(mime_type);
                }
            }
        }

        impl Dispatch<$source::$Source, Arc<str>> for State {
            fn event(
                _: &mut Self,
                source: &$source::$Source,
                event: $source::Event,
                text: &Arc<str>,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $source::Event::Send { fd, .. } => send(fd, text),
                    $source::Event::Cancelled => source.destroy(),
                    _ => {}
                }
            }
        }
    };
}

protocol!(
    Ext,
    ext_data_control_device_v1,
    ExtDataControlDeviceV1,
    ext_data_control_offer_v1,
    ExtDataControlOfferV1,
    ext_data_control_source_v1,
    ExtDataControlSourceV1
);
protocol!(
    Wlr,
    zwlr_data_control_device_v1,
    ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1,
    ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1,
    ZwlrDataControlSourceV1
);

delegate_noop!(State: ext_data_control_manager_v1::ExtDataControlManagerV1);
delegate_noop!(State: zwlr_data_control_manager_v1::ZwlrDataControlManagerV1);
