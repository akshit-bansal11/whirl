//! The connection to the X server, its names and the few things asked of it from any thread.

use std::error::Error;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

pub type R<T> = Result<T, Box<dyn Error>>;

/// How long another program gets to hand over a selection.
const SELECTION_WAIT: Duration = Duration::from_millis(100);
/// How long it gets for each form that is kept around a paste: a picture takes longer.
const KEPT_WAIT: Duration = Duration::from_secs(1);
/// The most of one form that is kept. It goes back in one request, which the server takes up to
/// twice this.
const KEPT_LIMIT: usize = 8 << 20;

/// One form of what is on the clipboard: its name and its bytes.
pub type Entry = (Atom, Vec<u8>);

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WORKAREA,
        CLIPBOARD,
        TARGETS,
        UTF8_STRING,
        XdndActionCopy,
        XdndAware,
        XdndDrop,
        XdndEnter,
        XdndFinished,
        XdndLeave,
        XdndPosition,
        XdndSelection,
        XdndStatus,
        PASSWORD_HINT: b"x-kde-passwordManagerHint",
        TEXT_PLAIN: b"text/plain;charset=utf-8",
        URI_LIST: b"text/uri-list",
        TEXT_HTML: b"text/html",
        IMAGE_PNG: b"image/png",
        GNOME_FILES: b"x-special/gnome-copied-files",
        MATE_FILES: b"x-special/mate-copied-files",
        KDE_CUT: b"application/x-kde-cutselection",
        INCR,
        WHIRL_DATA,
    }
}

pub struct Keymap {
    min: u8,
    per: usize,
    syms: Vec<u32>,
}

impl Keymap {
    fn of(&self, code: u8) -> &[u32] {
        let at = usize::from(code.saturating_sub(self.min)) * self.per;
        self.syms.get(at..at + self.per).unwrap_or_default()
    }

    /// What the key `code` types: its group and whether Shift is down are in `state`.
    pub fn sym(&self, code: u8, state: u16) -> u32 {
        let all = self.of(code);
        let group = usize::from((state >> 13) & 1) * 2;
        let at = |i: usize| all.get(i).copied().filter(|&s| s != 0);
        at(group + usize::from(state & 1))
            .or_else(|| at(group))
            .or_else(|| at(0))
            .unwrap_or(0)
    }

    /// The keys that carry one of `syms`, those that have it unshifted first.
    pub fn codes(&self, syms: &[u32]) -> Vec<u8> {
        let mut found = Vec::new();
        for column in 0..self.per.min(2) {
            for (i, row) in self.syms.chunks(self.per.max(1)).enumerate() {
                let code = self.min.saturating_add(u8::try_from(i).unwrap_or(u8::MAX));
                if row.get(column).is_some_and(|s| syms.contains(s)) && !found.contains(&code) {
                    found.push(code);
                }
            }
        }
        found
    }
}

pub struct X {
    pub conn: RustConnection,
    pub screen: usize,
    pub root: Window,
    pub atoms: Atoms,
    wheel: OnceLock<Window>,
    keymap: Mutex<Keymap>,
    /// What Whirl has on the clipboard.
    clipboard: Mutex<Vec<Entry>>,
}

static X_SERVER: OnceLock<X> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keymap(conn: &RustConnection) -> R<Keymap> {
    let (min, max) = (conn.setup().min_keycode, conn.setup().max_keycode);
    let map = conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
    Ok(Keymap {
        min,
        per: usize::from(map.keysyms_per_keycode),
        syms: map.keysyms,
    })
}

/// Connects. Once, before [`get`].
pub fn init() -> R<()> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atoms = Atoms::new(&conn)?.reply()?;
    // A held key then repeats without releases, which is how a repeat is told from a press.
    conn.xkb_use_extension(1, 0)?.reply()?;
    let flag = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
    conn.xkb_per_client_flags(0x100, flag, flag, 0u32.into(), 0u32.into(), 0u32.into())?
        .reply()?;
    let keymap = Mutex::new(keymap(&conn)?);
    let _ = X_SERVER.set(X {
        conn,
        screen,
        root,
        atoms,
        wheel: OnceLock::new(),
        keymap,
        clipboard: Mutex::default(),
    });
    Ok(())
}

/// Connects if nothing has yet: the settings window needs the clipboard and the program list.
pub fn ready() -> bool {
    X_SERVER.get().is_some()
        || init()
            .inspect_err(|e| tracing::warn!("no X display: {e}"))
            .is_ok()
}

pub fn get() -> &'static X {
    X_SERVER.get().expect("connected at start")
}

impl X {
    /// The wheel's window; 0 before it is made.
    pub fn wheel(&self) -> Window {
        self.wheel.get().copied().unwrap_or(NONE)
    }

    pub fn set_wheel(&self, window: Window) {
        let _ = self.wheel.set(window);
    }

    pub fn keymap(&self) -> MutexGuard<'_, Keymap> {
        lock(&self.keymap)
    }

    pub fn read_keymap(&self) {
        if let Ok(new) = keymap(&self.conn) {
            *self.keymap() = new;
        }
    }

    /// A property as 32-bit numbers; empty when it is not there.
    pub fn numbers(&self, window: Window, property: Atom) -> Vec<u32> {
        let reply = self
            .conn
            .get_property(false, window, property, AtomEnum::ANY, 0, 1 << 16)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        reply
            .and_then(|r| r.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    pub fn bytes(&self, window: Window, property: impl Into<Atom>) -> Vec<u8> {
        let reply = self
            .conn
            .get_property(false, window, property.into(), AtomEnum::ANY, 0, 1 << 18)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        reply.map(|r| r.value).unwrap_or_default()
    }

    pub fn input_focus(&self) -> Window {
        let reply = self
            .conn
            .get_input_focus()
            .ok()
            .and_then(|c| c.reply().ok());
        reply.map_or(NONE, |r| r.focus)
    }

    /// The window the window manager calls active.
    pub fn active(&self) -> Window {
        let active = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW);
        active.first().copied().unwrap_or(NONE)
    }

    /// The pointer on the screen, and the buttons and modifiers that are down.
    pub fn pointer(&self) -> ((i16, i16), u16) {
        let reply = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|c| c.reply().ok());
        reply.map_or(((0, 0), 0), |r| ((r.root_x, r.root_y), u16::from(r.mask)))
    }

    /// Puts `text` on the clipboard. It stays as long as Whirl runs.
    pub fn set_clipboard(&self, text: &str) -> R<()> {
        self.own(self.text_entries(text.as_bytes()))
    }

    fn text_entries(&self, text: &[u8]) -> Vec<Entry> {
        let forms = [
            self.atoms.UTF8_STRING,
            self.atoms.TEXT_PLAIN,
            AtomEnum::STRING.into(),
        ];
        forms.map(|form| (form, text.to_vec())).into()
    }

    fn own(&self, entries: Vec<Entry>) -> R<()> {
        *lock(&self.clipboard) = entries;
        self.conn
            .set_selection_owner(self.wheel(), self.atoms.CLIPBOARD, CURRENT_TIME)?;
        self.conn.flush()?;
        Ok(())
    }

    /// What Whirl itself has on the clipboard.
    pub fn own_clipboard(&self) -> Vec<Entry> {
        lock(&self.clipboard).clone()
    }

    /// Puts back what [`X::keep_clipboard`] or [`X::own_clipboard`] gave; nothing empties it.
    pub fn restore_clipboard(&self, entries: Vec<Entry>) -> R<()> {
        if entries.is_empty() {
            self.empty_clipboard()
        } else {
            self.own(entries)
        }
    }

    /// Another program copied: what Whirl held is not needed any more.
    pub fn clipboard_lost(&self, selection: Atom) {
        if selection == self.atoms.CLIPBOARD && self.owner(selection) != self.wheel() {
            *lock(&self.clipboard) = Vec::new();
        }
    }

    /// What a paste puts back afterwards: the forms of a fixed list that another program offers.
    /// `None` when it offers none of them, or one cannot be had within the limits: half of what
    /// was there is not given back as if it were all of it.
    pub fn keep_clipboard(&self) -> Option<Vec<Entry>> {
        let a = &self.atoms;
        let string = Atom::from(AtomEnum::STRING);
        // A program too old to say what it has is asked for its text.
        let offered = match self.selection(a.CLIPBOARD, a.TARGETS) {
            Some(bytes) => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&atom| u32::from_ne_bytes(atom))
                .collect(),
            None => vec![a.UTF8_STRING],
        };
        let (text, others) = wanted(
            &offered,
            [a.UTF8_STRING, a.TEXT_PLAIN, string],
            &[
                a.TEXT_HTML,
                a.URI_LIST,
                a.GNOME_FILES,
                a.MATE_FILES,
                a.KDE_CUT,
                a.IMAGE_PNG,
            ],
        );
        let get = |form| {
            read(a.CLIPBOARD, form, KEPT_WAIT, KEPT_LIMIT)
                .ok()
                .flatten()
        };
        let mut kept = Vec::new();
        if let Some(form) = text {
            let mut bytes = get(form)?;
            if form == string {
                // STRING is Latin-1, and what is given back is UTF-8.
                let text: String = bytes.iter().map(|&b| char::from(b)).collect();
                bytes = text.into_bytes();
            }
            kept = self.text_entries(&bytes);
        }
        for form in others {
            kept.push((form, get(form)?));
        }
        (!kept.is_empty()).then_some(kept)
    }

    pub fn empty_clipboard(&self) -> R<()> {
        lock(&self.clipboard).clear();
        self.conn
            .set_selection_owner(NONE, self.atoms.CLIPBOARD, CURRENT_TIME)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Whether a password manager says that what is on the clipboard is a secret.
    pub fn clipboard_is_secret(&self) -> bool {
        let a = &self.atoms;
        let targets = self.selection(a.CLIPBOARD, a.TARGETS).unwrap_or_default();
        let marked = targets
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&atom| u32::from_ne_bytes(atom) == a.PASSWORD_HINT);
        let hint = || self.selection(a.CLIPBOARD, a.PASSWORD_HINT);
        marked && hint().as_deref() == Some(b"secret".as_slice())
    }

    /// Answers a program that asks for what is on Whirl's clipboard.
    pub fn give_clipboard(&self, e: &SelectionRequestEvent) {
        let a = &self.atoms;
        let property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        let entries = lock(&self.clipboard);
        let given = if e.target == a.TARGETS {
            let forms = entries.iter().map(|entry| entry.0);
            let all: Vec<Atom> = [a.TARGETS].into_iter().chain(forms).collect();
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    AtomEnum::ATOM,
                    &all,
                )
                .is_ok()
        } else if let Some((_, bytes)) = entries.iter().find(|entry| entry.0 == e.target) {
            self.conn
                .change_property8(PropMode::REPLACE, e.requestor, property, e.target, bytes)
                .is_ok()
        } else {
            false
        };
        drop(entries);
        let note = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: if given { property } else { NONE },
        };
        let _ = self
            .conn
            .send_event(false, e.requestor, EventMask::NO_EVENT, note);
        let _ = self.conn.flush();
    }

    pub fn owner(&self, selection: Atom) -> Window {
        let reply = self
            .conn
            .get_selection_owner(selection)
            .ok()
            .and_then(|c| c.reply().ok());
        reply.map_or(NONE, |r| r.owner)
    }

    /// What is offered as `selection` in the form `target`. Another program is waited for a
    /// moment, on a connection of its own, so that the thread of the wheel can ask too.
    pub fn selection(&self, selection: Atom, target: Atom) -> Option<Vec<u8>> {
        let owner = self.owner(selection);
        if owner == NONE {
            return None;
        }
        // Asking Whirl itself would wait for the thread that is asking.
        if owner == self.wheel() {
            let entries = lock(&self.clipboard);
            let own = entries.iter().find(|entry| entry.0 == target);
            return own
                .filter(|_| selection == self.atoms.CLIPBOARD)
                .map(|entry| entry.1.clone());
        }
        read(selection, target, SELECTION_WAIT, KEPT_LIMIT)
            .ok()
            .flatten()
    }
}

/// Of the forms `offered`: the first of `text`, and those of `others`.
fn wanted(offered: &[Atom], text: [Atom; 3], others: &[Atom]) -> (Option<Atom>, Vec<Atom>) {
    let has = |form: &Atom| offered.contains(form);
    (
        text.into_iter().find(has),
        others.iter().copied().filter(has).collect(),
    )
}

/// Asks the owner of `selection` for it, in pieces if it says so (INCR). `None` when it does not
/// answer within `wait` or holds more than `limit`.
fn read(selection: Atom, target: Atom, wait: Duration, limit: usize) -> R<Option<Vec<u8>>> {
    let (conn, screen) = x11rb::connect(None)?;
    let atoms = Atoms::new(&conn)?.reply()?;
    let into = atoms.WHIRL_DATA;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id()?;
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &aux,
    )?;
    conn.convert_selection(window, selection, target, into, CURRENT_TIME)?;
    conn.flush()?;
    let words = u32::try_from(limit / 4 + 1)?;
    // Deleting what was read asks for the next piece.
    let take = || -> R<GetPropertyReply> {
        let cookie = conn.get_property(true, window, into, AtomEnum::ANY, 0, words)?;
        Ok(cookie.reply()?)
    };
    let fits = |bytes: &[u8], left: u32| left == 0 && bytes.len() <= limit;
    let mut pieces: Option<Vec<u8>> = None;
    let end = Instant::now() + wait;
    while Instant::now() < end {
        match conn.poll_for_event()? {
            Some(Event::SelectionNotify(e)) if pieces.is_none() => {
                if e.property == NONE {
                    return Ok(None);
                }
                let reply = take()?;
                if reply.type_ != atoms.INCR {
                    let ok = fits(&reply.value, reply.bytes_after);
                    return Ok(ok.then_some(reply.value));
                }
                pieces = Some(Vec::new());
            }
            Some(Event::PropertyNotify(e))
                if pieces.is_some() && e.atom == into && e.state == Property::NEW_VALUE =>
            {
                let reply = take()?;
                // An empty piece is the last one.
                if reply.value.is_empty() {
                    return Ok(pieces);
                }
                let all = pieces.get_or_insert_default();
                all.extend(reply.value);
                if !fits(all, reply.bytes_after) {
                    return Ok(None);
                }
            }
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(2)),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_form_of_text_and_the_listed_ones_are_kept() {
        let offered = [90, 3, 2, 11, 12];
        assert_eq!(
            wanted(&offered, [1, 2, 3], &[10, 11, 12]),
            (Some(2), vec![11, 12])
        );
        assert_eq!(wanted(&[90], [1, 2, 3], &[10]), (None, vec![]));
    }
}
