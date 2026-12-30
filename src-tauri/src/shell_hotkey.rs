//! The global shortcut, through `RegisterHotKey`. Windows ties it to the thread that registers,
//! so other threads ask the shell window's thread, and never wait longer than [`ANSWER`].
//! At most one shortcut is held: a new one replaces it, and one that fails leaves it in place.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use whirl_core::keys::accelerator;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_APP};

use crate::{shell_tray, shell_window};

/// The longest another thread waits for the window's thread.
const ANSWER: Duration = Duration::from_secs(2);
pub const REQUEST: u32 = WM_APP + 2;

/// Why a shortcut was not taken or given back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failed {
    /// Windows refused it, or it cannot be written.
    Taken,
    /// The main thread did not answer in time.
    Late,
}

/// A shortcut as written, and the flags and key behind it.
#[derive(Clone)]
struct Shortcut {
    text: String,
    chord: (u32, u16),
}

struct State {
    held: Option<Shortcut>,
    /// What `held` replaced, until the replacement is kept or given back.
    previous: Option<Shortcut>,
    queue: Vec<Request>,
}

static STATE: Mutex<State> = Mutex::new(State {
    held: None,
    previous: None,
    queue: Vec::new(),
});

/// There is one shortcut, so one id.
const ID: i32 = 1;

enum Op {
    Claim(Shortcut),
    Release((u32, u16)),
}

#[derive(Clone, Copy)]
enum Answer {
    Waiting,
    /// The asker gave up: the request must not be carried out.
    Abandoned,
    Done(Result<bool, Failed>),
}

type Reply = Arc<(Mutex<Answer>, Condvar)>;

struct Request {
    op: Op,
    reply: Reply,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The shortcut Windows really holds for Whirl. It differs from the config's after a failure.
pub fn registered() -> Option<String> {
    lock(&STATE).held.as_ref().map(|h| h.text.clone())
}

/// What a save has to do about the shortcut.
#[derive(Debug, PartialEq)]
pub enum Claim {
    /// It is registered already.
    Keep,
    /// A new one: the save fails without it.
    Must,
    /// The stored one that failed before: tried again, and other edits are saved either way.
    Try,
}

pub fn needed(registered: Option<&str>, stored: &str, new: &str) -> Claim {
    if registered == Some(new) {
        Claim::Keep
    } else if new != stored {
        Claim::Must
    } else {
        Claim::Try
    }
}

fn add(window: HWND, chord: (u32, u16)) -> bool {
    let mods = HOT_KEY_MODIFIERS(chord.0) | MOD_NOREPEAT;
    // SAFETY: only called on the thread that owns `window`.
    let done = unsafe { RegisterHotKey(Some(window), ID, mods, u32::from(chord.1)) };
    if let Err(e) = &done {
        tracing::warn!("hotkey unavailable: {e}");
    }
    done.is_ok()
}

fn remove(window: HWND) {
    // SAFETY: as above.
    if let Err(e) = unsafe { UnregisterHotKey(Some(window), ID) } {
        tracing::warn!("hotkey not released: {e}");
    }
}

/// On the window's thread.
fn apply(window: HWND, op: Op) -> Result<bool, Failed> {
    let mut state = lock(&STATE);
    match op {
        Op::Claim(new) => {
            if state.held.as_ref().is_some_and(|h| h.chord == new.chord) {
                return Ok(false);
            }
            let old = state.held.take();
            if old.is_some() {
                remove(window);
            }
            if add(window, new.chord) {
                state.held = Some(new);
                state.previous = old;
                Ok(true)
            } else {
                state.held = old.filter(|old| add(window, old.chord));
                Err(Failed::Taken)
            }
        }
        Op::Release(chord) => {
            if state.held.as_ref().is_some_and(|h| h.chord == chord) {
                remove(window);
                let previous = state.previous.take();
                state.held = previous.filter(|p| add(window, p.chord));
            } else if state.previous.as_ref().is_some_and(|p| p.chord == chord) {
                // The replacement is kept.
                state.previous = None;
            }
            Ok(true)
        }
    }
}

fn ask(op: Op) -> Result<bool, Failed> {
    let window = shell_window::handle().ok_or(Failed::Late)?;
    // SAFETY: plain queries.
    if unsafe { GetWindowThreadProcessId(window, None) == GetCurrentThreadId() } {
        return apply(window, op);
    }
    let reply: Reply = Arc::new((Mutex::new(Answer::Waiting), Condvar::new()));
    lock(&STATE).queue.push(Request {
        op,
        reply: Arc::clone(&reply),
    });
    // SAFETY: our own window; the message carries nothing.
    if let Err(e) = unsafe { PostMessageW(Some(window), REQUEST, WPARAM(0), LPARAM(0)) } {
        tracing::warn!("hotkey request not sent: {e}");
    }
    let (answer, arrived) = &*reply;
    let (mut answer, _) = arrived
        .wait_timeout_while(lock(answer), ANSWER, |a| matches!(a, Answer::Waiting))
        .unwrap_or_else(PoisonError::into_inner);
    match *answer {
        Answer::Done(done) => done,
        _ => {
            *answer = Answer::Abandoned;
            tracing::warn!("hotkey request timed out");
            Err(Failed::Late)
        }
    }
}

/// The window's side of [`ask`].
pub fn serve(window: HWND) {
    let queue = std::mem::take(&mut lock(&STATE).queue);
    for Request { op, reply } in queue {
        let (answer, arrived) = &*reply;
        // Held while applying, so that the asker cannot give up half way.
        let mut answer = lock(answer);
        if matches!(*answer, Answer::Waiting) {
            *answer = Answer::Done(apply(window, op));
            arrived.notify_one();
        }
    }
}

fn shortcut(hotkey: &str) -> Result<Shortcut, Failed> {
    let chord = accelerator(hotkey).map_err(|e| {
        tracing::warn!("hotkey unavailable: {e}");
        Failed::Taken
    })?;
    Ok(Shortcut {
        text: hotkey.to_owned(),
        chord,
    })
}

/// Holds `hotkey` in place of the current one. `Ok(true)` means this call registered it.
pub fn claim(hotkey: &str) -> Result<bool, Failed> {
    let done = ask(Op::Claim(shortcut(hotkey)?))?;
    if done {
        // A failure at startup may have left its message on the tray.
        shell_tray::set_tooltip("Whirl");
    }
    Ok(done)
}

/// Gives `hotkey` back. The one it replaced, if not released since, is held again.
pub fn release(hotkey: &str) -> Result<(), Failed> {
    ask(Op::Release(shortcut(hotkey)?.chord)).map(drop)
}

/// The shortcut at startup: a failure is told on the tray.
pub fn register(hotkey: &str) {
    if claim(hotkey).is_err() {
        let name = hotkey.replace("Key", "").replace("Digit", "");
        shell_tray::set_tooltip(&format!("Whirl: shortcut {name} is not available"));
    }
}

/// The main key has not been up since the last press that counted.
static STILL_DOWN: AtomicBool = AtomicBool::new(false);
/// How often the key is looked at until it is up.
const UP_POLL: Duration = Duration::from_millis(10);

/// Whether `WM_HOTKEY` is a new press. A held key sends more of them: `MOD_NOREPEAT` stops
/// that only until something else changes what the keyboard reports, so the key is watched here.
pub fn pressed() -> bool {
    let Some(vk) = lock(&STATE).held.as_ref().map(|held| held.chord.1) else {
        return true;
    };
    if STILL_DOWN.swap(true, Ordering::SeqCst) {
        tracing::info!("hotkey repeat ignored");
        return false;
    }
    thread::spawn(move || {
        // SAFETY: only reads the keyboard state.
        while unsafe { GetAsyncKeyState(i32::from(vk)) } < 0 {
            thread::sleep(UP_POLL);
        }
        STILL_DOWN.store(false, Ordering::SeqCst);
    });
    true
}

/// Forgets everything when the window goes, which takes its shortcut with it.
pub fn forget() {
    let mut state = lock(&STATE);
    state.held = None;
    state.previous = None;
    state.queue.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claim_of_the_held_shortcut_keeps_it_recorded() {
        let held = shortcut("Alt+KeyJ").expect("a shortcut");
        lock(&STATE).held = Some(held.clone());
        // Nothing is registered anew, so no window is needed.
        assert_eq!(apply(HWND::default(), Op::Claim(held)), Ok(false));
        assert_eq!(registered().as_deref(), Some("Alt+KeyJ"));
        forget();
    }

    #[test]
    fn a_save_compares_with_what_is_really_registered() {
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyQ"),
            Claim::Keep
        );
        assert_eq!(
            needed(Some("Alt+KeyQ"), "Alt+KeyQ", "Alt+KeyW"),
            Claim::Must
        );
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyQ"), Claim::Try);
        assert_eq!(needed(None, "Alt+KeyQ", "Alt+KeyW"), Claim::Must);
    }
}
