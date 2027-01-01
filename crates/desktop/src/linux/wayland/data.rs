//! The data device: files and links dragged onto the wheel, and files copied in a file manager.
//! A compositor tells the wheel of a drag that is over it, and of the clipboard while it has the
//! keyboard. A wheel opened by the shortcut during a drag turns into a drag wheel when the drag
//! arrives, which can take a move of the mouse.

use std::cell::RefCell;
use std::io::Read as _;
use std::os::fd::{AsFd as _, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use wayland_client::protocol::wl_data_offer::WlDataOffer;
use wayland_client::{Connection, Proxy as _};
use whirl_app::session::{self, AppState, converting, quick};

use super::{Event, on_wheel, send_event};
use crate::linux::files::{self, Dragged};
use crate::linux::ui;

pub const URI_LIST: &str = "text/uri-list";
/// A source that never closes its end is given up on.
const WAIT: Duration = Duration::from_secs(2);
/// More than any list of files that the converter takes.
const LIMIT: u64 = 1 << 20;

/// The kinds an offer has, filled as the compositor names them.
pub type Mimes = Mutex<Vec<String>>;

pub fn offers(offer: &WlDataOffer, kind: &str) -> bool {
    offer.data::<Mimes>().is_some_and(|all| {
        let all = all.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().any(|one| one == kind)
    })
}

/// What an offer holds, asked for by `ask`. Blocks until the program that has it has written it.
pub fn receive(conn: &Connection, ask: impl FnOnce(BorrowedFd<'_>)) -> Option<String> {
    let (mine, theirs) = UnixStream::pair().ok()?;
    ask(theirs.as_fd());
    conn.flush().ok()?;
    drop(theirs);
    mine.set_read_timeout(Some(WAIT)).ok()?;
    let mut bytes = Vec::new();
    mine.take(LIMIT).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The paths of the files the offer of the clipboard names.
pub fn copied_files(conn: &Connection, offer: &WlDataOffer) -> Vec<PathBuf> {
    let list = [URI_LIST, "x-special/gnome-copied-files"]
        .into_iter()
        .find(|kind| offers(offer, kind))
        .and_then(|kind| receive(conn, |fd| offer.receive(kind.to_owned(), fd)))
        .unwrap_or_default();
    tracing::info!("clipboard list bytes={}", list.len());
    files::addresses(&list)
        .into_iter()
        .filter_map(files::file_path)
        .collect()
}

/// Reads what is dragged on a thread of its own: the source may be slow.
pub fn fetch(conn: Connection, offer: WlDataOffer, wheel: u32) {
    thread::spawn(move || {
        let ask = |fd: BorrowedFd<'_>| offer.receive(URI_LIST.to_owned(), fd);
        let list = receive(&conn, ask).unwrap_or_default();
        send_event(wheel, Event::Carried(list));
    });
}

/// The drag over the wheel.
#[derive(Default)]
struct Over {
    offer: Option<WlDataOffer>,
    carried: Option<Dragged>,
    /// A drop would be taken.
    taken: bool,
    dropped: bool,
    at: (i16, i16),
}

thread_local! {
    static OVER: RefCell<Over> = RefCell::default();
}

pub fn active() -> bool {
    OVER.with_borrow(|over| over.offer.is_some() && !over.dropped)
}

/// On the thread of the wheel.
pub fn enter(app: &AppState, offer: WlDataOffer, at: (i16, i16)) {
    tracing::info!("drag over the window");
    // Letting the shortcut go picks nothing now.
    quick::disarm(app);
    OVER.set(Over {
        offer: Some(offer),
        at,
        ..Over::default()
    });
}

pub fn moved(at: (i16, i16)) {
    OVER.with_borrow_mut(|over| over.at = at);
    if active() {
        ui::drag_over(ui::local(at));
    }
}

/// What the drag carries has arrived.
pub fn carried(app: &AppState, list: &str) {
    let open = OVER.with_borrow(|over| over.offer.is_some());
    let Some(session) = session::current(app).filter(|_| open) else {
        return;
    };
    let carried = files::dragged(list);
    let taken = match &carried {
        Dragged::Files(paths) => {
            tracing::info!("drag enter files={}", paths.len());
            converting::drag_enter(app, session, paths.clone())
        }
        Dragged::Link(link) => {
            tracing::info!("drag enter link");
            converting::link_enter(app, session, link.clone())
        }
        Dragged::Nothing => {
            tracing::info!("drag refused");
            false
        }
    };
    let dropped = OVER.with_borrow_mut(|over| {
        over.carried = Some(carried);
        over.taken = taken;
        over.dropped
    });
    if dropped {
        finish(app);
    }
}

pub fn drop_here(app: &AppState) {
    let arrived = OVER.with_borrow_mut(|over| {
        over.dropped = true;
        over.carried.is_some()
    });
    if arrived {
        finish(app);
    }
}

/// What was dragged was released on the window.
fn finish(app: &AppState) {
    let over = OVER.take();
    let Some(bounds) = super::bounds() else {
        return;
    };
    let on = over.taken && on_wheel(over.at, bounds, true);
    let stays = match &over.carried {
        Some(Dragged::Files(paths)) if on => {
            tracing::info!("drag drop files={}", paths.len());
            converting::mark_dropped(app, paths)
        }
        Some(Dragged::Link(link)) if on => {
            tracing::info!("drag drop link");
            converting::link_dropped(app, link)
        }
        _ => false,
    };
    if let Some(offer) = over.offer {
        if stays && offer.version() >= 3 {
            offer.finish();
        }
        offer.destroy();
    }
    if stays {
        ui::dropped(ui::local(over.at));
    } else {
        session::close(app, "drop");
    }
}

/// The drag left the screen, or was given up.
pub fn leave(app: &AppState) {
    if !active() {
        return;
    }
    if let Some(offer) = OVER.take().offer {
        offer.destroy();
    }
    ui::leave();
    session::close(app, "drag");
}
