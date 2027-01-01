//! The clipboard without having the keyboard, by `wlr-data-control`, which KDE and sway have and
//! GNOME has not: reading the selected text and putting text on the clipboard.

use std::fs::File;
use std::io::Write as _;
use std::sync::{Arc, PoisonError};
use std::thread;

use wayland_client::{
    Connection, Dispatch, Proxy as _, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1 as device, zwlr_data_control_manager_v1 as manager,
    zwlr_data_control_offer_v1 as offer, zwlr_data_control_source_v1 as source,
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

impl Wayland {
    /// Puts `text` on the clipboard as its owner. False where the compositor has no way to
    /// without the keyboard.
    pub(super) fn copy(&self, text: &str) -> bool {
        let (Some(manager), Some(device)) = (&self.globals.control, self.control.get()) else {
            return false;
        };
        let source = manager.create_data_source(&self.globals.queue, Arc::<str>::from(text));
        for kind in TEXT {
            source.offer(kind.to_owned());
        }
        device.set_selection(Some(&source));
        self.conn.flush().is_ok()
    }

    /// The text that is selected, in whatever program.
    pub(super) fn selected(&self) -> Option<String> {
        let offer = self.shared().primary.clone()?;
        let kind = offer.data::<Mimes>()?;
        let kind = kind.lock().unwrap_or_else(PoisonError::into_inner);
        let kind = TEXT.iter().find(|text| kind.iter().any(|k| k == **text))?;
        data::receive(&self.conn, |fd| offer.receive((*kind).to_owned(), fd))
            .filter(|text| !text.trim().is_empty())
    }
}

impl Dispatch<device::ZwlrDataControlDeviceV1, ()> for State {
    event_created_child!(State, device::ZwlrDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (offer::ZwlrDataControlOfferV1, Mimes::default()),
    ]);

    fn event(
        state: &mut Self,
        _: &device::ZwlrDataControlDeviceV1,
        event: device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // The clipboard is read through the wheel's own data device.
            device::Event::Selection { id: Some(id) } => id.destroy(),
            device::Event::PrimarySelection { id } => {
                let old = std::mem::replace(&mut state.wayland.shared().primary, id);
                if let Some(old) = old {
                    old.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<offer::ZwlrDataControlOfferV1, Mimes> for State {
    fn event(
        _: &mut Self,
        _: &offer::ZwlrDataControlOfferV1,
        event: offer::Event,
        kinds: &Mimes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offer::Event::Offer { mime_type } = event {
            let mut kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);
            kinds.push(mime_type);
        }
    }
}

impl Dispatch<source::ZwlrDataControlSourceV1, Arc<str>> for State {
    fn event(
        _: &mut Self,
        source: &source::ZwlrDataControlSourceV1,
        event: source::Event,
        text: &Arc<str>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source::Event::Send { fd, .. } => {
                let text = Arc::clone(text);
                // A program that reads slowly holds up nothing else.
                thread::spawn(move || {
                    let _ = File::from(fd).write_all(text.as_bytes());
                });
            }
            source::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

delegate_noop!(State: manager::ZwlrDataControlManagerV1);
