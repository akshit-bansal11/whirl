//! Escape for a wheel or note that is on screen without the keyboard: a drag wheel, a note that
//! opened by itself, a wheel left open by a click elsewhere. The key is only read, never taken:
//! the program in front still gets it. No hook and no hotkey.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

const POLL: Duration = Duration::from_millis(30);

/// Whether Escape is down now, and whether it was pressed since the last call.
pub fn key() -> (bool, bool) {
    // SAFETY: only reads the keyboard state.
    let state = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) };
    (state < 0, state & 1 != 0)
}

/// Whether this reading is a new press. A key that was down already is not one.
fn fresh(was_down: &mut bool, (down, since): (bool, bool)) -> bool {
    let new = !*was_down && (down || since);
    *was_down = down;
    new
}

/// A thread that reports each new press of Escape, for as long as this is kept.
pub struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// `press` gets a flag that is set once the watch is dropped: a report still on its way then
    /// means nothing.
    pub fn start(
        read: impl Fn() -> (bool, bool) + Send + 'static,
        press: impl Fn(Arc<AtomicBool>) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        // Read here: what was pressed before the window was there does not count.
        let mut was_down = read().0;
        let thread = thread::spawn(move || {
            loop {
                thread::sleep(POLL);
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let now = read();
                if fresh(&mut was_down, now) {
                    // Tells a held key from one only reported as pressed since the last look.
                    tracing::info!("escape read down={} since={}", now.0, now.1);
                    press(Arc::clone(&stopped));
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Ends the thread and waits for it.
    #[cfg(test)]
    fn join(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("watch");
        }
    }
}

impl Drop for Watch {
    /// Does not wait: the thread ends within one poll.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        drop(self.thread.take());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn only_a_new_press_counts() {
        let mut was_down = true;
        // Held since before, then repeating.
        assert!(!fresh(&mut was_down, (true, false)));
        assert!(!fresh(&mut was_down, (true, true)));
        assert!(!fresh(&mut was_down, (false, false)));
        assert!(fresh(&mut was_down, (true, true)));
        assert!(!fresh(&mut was_down, (true, false)));
        assert!(!fresh(&mut was_down, (false, false)));
        // Down and up again between two polls.
        assert!(fresh(&mut was_down, (false, true)));
    }

    #[test]
    fn a_dropped_watch_leaves_no_thread() {
        let presses = Arc::new(AtomicUsize::new(0));
        let theirs = Arc::clone(&presses);
        let down = Arc::new(AtomicBool::new(true));
        let key = Arc::clone(&down);
        let watch = Watch::start(
            move || (key.load(Ordering::SeqCst), false),
            move |_| {
                theirs.fetch_add(1, Ordering::SeqCst);
            },
        );
        // Held all along, let go, pressed anew.
        thread::sleep(Duration::from_millis(100));
        assert_eq!(presses.load(Ordering::SeqCst), 0);
        down.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(100));
        down.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(presses.load(Ordering::SeqCst), 1);
        watch.join();
        // The thread held the other handle.
        assert_eq!(Arc::strong_count(&presses), 1);
    }
}
