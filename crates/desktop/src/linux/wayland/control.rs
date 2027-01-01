//! The clipboard without having the keyboard, by data-control: reading the selected text and
//! putting text on the clipboard. KDE has the standard `ext` protocol, sway the older `wlr` one
//! (newer releases both), GNOME neither.

use std::fs::File;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::fd::{AsFd as _, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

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
/// A password manager's mark: what has it is not read.
const SECRET: &str = "x-kde-passwordManagerHint";
/// More than this is not kept to be put back.
const MOST_KEPT: u64 = 64 << 20;
/// More kinds than this are not kept either.
const MOST_KINDS: usize = 64;
/// For all of the clipboard: a program that is slow, or never closes its end, is given up on.
const WAIT: Duration = Duration::from_secs(2);

/// What was on the clipboard: each kind with its bytes. Empty for nothing.
pub type Kept = Vec<(String, Arc<[u8]>)>;

/// What a clipboard source of Whirl's gives.
pub struct Content {
    kinds: Kept,
    replaced: AtomicBool,
    asked: AtomicBool,
}

impl Content {
    /// A program has asked for what is offered.
    pub fn asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }

    /// Someone else has copied since.
    pub fn replaced(&self) -> bool {
        self.replaced.load(Ordering::Acquire)
    }
}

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

    /// Offers `content` as the clipboard. Nothing in it empties the clipboard.
    fn set(&self, content: &Arc<Content>, queue: &QueueHandle<State>) {
        let kinds = content.kinds.iter().map(|(kind, _)| kind.clone());
        match self {
            Self::Ext(manager, device) => {
                let source = (!content.kinds.is_empty()).then(|| {
                    let source = manager.create_data_source(queue, Arc::clone(content));
                    kinds.for_each(|kind| source.offer(kind));
                    source
                });
                device.set_selection(source.as_ref());
            }
            Self::Wlr(manager, device) => {
                let source = (!content.kinds.is_empty()).then(|| {
                    let source = manager.create_data_source(queue, Arc::clone(content));
                    kinds.for_each(|kind| source.offer(kind));
                    source
                });
                device.set_selection(source.as_ref());
            }
        }
    }
}

impl Wayland {
    /// Puts `text` on the clipboard as its owner. False where the compositor has no way to
    /// without the keyboard.
    pub(super) fn copy(&self, text: &str) -> bool {
        let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
        let kinds = TEXT.iter().map(|kind| ((*kind).to_owned(), bytes.clone()));
        self.offer(kinds.collect()).is_some()
    }

    /// Puts `kinds` on the clipboard. None where that cannot be done.
    pub(super) fn offer(&self, kinds: Kept) -> Option<Arc<Content>> {
        let control = self.control.get()?;
        let content = Arc::new(Content {
            kinds,
            replaced: AtomicBool::new(false),
            asked: AtomicBool::new(false),
        });
        control.set(&content, &self.globals.queue);
        self.conn.flush().ok()?;
        Some(content)
    }

    /// What is on the clipboard, to be put back. Empty where there is nothing or a secret, which
    /// is not read. None where it cannot all be read.
    pub(super) fn keep_clipboard(&self) -> Option<Kept> {
        self.control.get()?;
        self.synced();
        let Some(offer) = self.shared().selection.clone() else {
            return Some(Vec::new());
        };
        let kinds = offer.mimes()?;
        let kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if kinds.iter().any(|kind| kind == SECRET) {
            return Some(Vec::new());
        }
        if kinds.len() > MOST_KINDS {
            return None;
        }
        let end = Instant::now() + WAIT;
        let mut left = MOST_KEPT;
        let mut kept = Vec::new();
        for kind in kinds {
            let (mine, theirs) = UnixStream::pair().ok()?;
            offer.receive(&kind, theirs.as_fd());
            self.conn.flush().ok()?;
            drop(theirs);
            let bytes = read_by(mine, end, left)?;
            left -= bytes.len() as u64;
            kept.push((kind, Arc::from(bytes)));
        }
        Some(kept)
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

/// All that `from` sends, if it ends by `end` and is no more than `most` bytes. Each read gets
/// only the time that is left, so that a trickle does not hold Whirl up.
fn read_by(mut from: UnixStream, end: Instant, most: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut part = vec![0; 1 << 16];
    loop {
        let left = end.checked_duration_since(Instant::now())?;
        // No time at all is not a limit the system takes.
        let left = left.max(Duration::from_millis(1));
        from.set_read_timeout(Some(left)).ok()?;
        match from.read(&mut part) {
            Ok(0) => return Some(bytes),
            Ok(read) => bytes.extend_from_slice(&part[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
        if bytes.len() as u64 > most {
            return None;
        }
    }
}

fn selected(state: &State, offer: Option<Offer>) {
    let old = std::mem::replace(&mut state.wayland.shared().primary, offer);
    if let Some(old) = old {
        old.destroy();
    }
}

fn copied(state: &State, offer: Option<Offer>) {
    let old = std::mem::replace(&mut state.wayland.shared().selection, offer);
    if let Some(old) = old {
        old.destroy();
    }
}

/// A program that reads slowly holds up nothing else.
fn send(fd: OwnedFd, content: &Content, wanted: &str) {
    let Some((_, bytes)) = content.kinds.iter().find(|(kind, _)| kind == wanted) else {
        return;
    };
    content.asked.store(true, Ordering::Release);
    let bytes = Arc::clone(bytes);
    thread::spawn(move || {
        let _ = File::from(fd).write_all(&bytes);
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
                    // Kept to be put back after a paste. The wheel reads the files on the
                    // clipboard through its own data device.
                    $device::Event::Selection { id } => copied(state, id.map(Offer::$kind)),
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

        impl Dispatch<$source::$Source, Arc<Content>> for State {
            fn event(
                _: &mut Self,
                source: &$source::$Source,
                event: $source::Event,
                content: &Arc<Content>,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $source::Event::Send { mime_type, fd } => send(fd, content, &mime_type),
                    $source::Event::Cancelled => {
                        content.replaced.store(true, Ordering::Release);
                        source.destroy();
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clipboard_that_never_ends_is_given_up_in_time() {
        let (mine, mut theirs) = UnixStream::pair().expect("pair");
        // Each byte comes well within any limit of a single read.
        let owner = thread::spawn(move || {
            while theirs.write_all(b"x").is_ok() {
                thread::sleep(Duration::from_millis(20));
            }
        });
        let started = Instant::now();
        let end = started + Duration::from_millis(300);
        assert_eq!(read_by(mine, end, MOST_KEPT), None);
        assert!(started.elapsed() < Duration::from_secs(5));
        owner.join().expect("the owner ends");
    }
}
