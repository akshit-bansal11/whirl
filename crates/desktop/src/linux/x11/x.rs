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
        PASSWORD_HINT: b"x-kde-passwordManagerHint",
        TEXT_PLAIN: b"text/plain;charset=utf-8",
        URI_LIST: b"text/uri-list",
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
    /// The text Whirl has put on the clipboard.
    clipboard: Mutex<String>,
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
        text.clone_into(&mut lock(&self.clipboard));
        self.conn
            .set_selection_owner(self.wheel(), self.atoms.CLIPBOARD, CURRENT_TIME)?;
        self.conn.flush()?;
        Ok(())
    }

    /// The text Whirl itself has on the clipboard.
    pub fn own_clipboard(&self) -> String {
        lock(&self.clipboard).clone()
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
        let texts = [a.UTF8_STRING, a.TEXT_PLAIN, AtomEnum::STRING.into()];
        let given = if e.target == a.TARGETS {
            let all = [a.TARGETS, a.UTF8_STRING, a.TEXT_PLAIN];
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    AtomEnum::ATOM,
                    &all,
                )
                .is_ok()
        } else if texts.contains(&e.target) {
            let text = lock(&self.clipboard).clone();
            self.conn
                .change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    e.target,
                    text.as_bytes(),
                )
                .is_ok()
        } else {
            false
        };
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

    /// What another program offers as `selection` in the form `target`. Waits a moment, on a
    /// connection of its own, so that the thread of the wheel can ask too.
    // ponytail: no INCR, so what is larger than one property reads as nothing.
    pub fn selection(&self, selection: Atom, target: Atom) -> Option<Vec<u8>> {
        let owner = self.owner(selection);
        // Whirl's own would wait for the thread that is asking.
        if owner == NONE || owner == self.wheel() {
            return None;
        }
        read(selection, target, self.atoms.WHIRL_DATA)
            .ok()
            .flatten()
    }
}

fn read(selection: Atom, target: Atom, into: Atom) -> R<Option<Vec<u8>>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id()?;
    let none = CreateWindowAux::new();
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
        &none,
    )?;
    conn.convert_selection(window, selection, target, into, CURRENT_TIME)?;
    conn.flush()?;
    let end = Instant::now() + SELECTION_WAIT;
    while Instant::now() < end {
        match conn.poll_for_event()? {
            Some(Event::SelectionNotify(e)) if e.property != NONE => {
                let reply = conn
                    .get_property(false, window, into, AtomEnum::ANY, 0, 1 << 18)?
                    .reply()?;
                return Ok((reply.bytes_after == 0).then_some(reply.value));
            }
            Some(Event::SelectionNotify(_)) => return Ok(None),
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(2)),
        }
    }
    Ok(None)
}
