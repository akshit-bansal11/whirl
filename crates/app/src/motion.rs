//! What moves on the wheel. Every value comes from the time that has passed, never from a count
//! of frames. Nothing here touches the state: hit testing and keys see the final picture at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RING_OPEN_MS: f32 = 130.0;
const RING_CLOSE_MS: f32 = 80.0;
const PAGE_MS: f32 = 150.0;
const LIT_MS: f32 = 80.0;
/// How far a new page turns in, and the old one out, in degrees.
const TURN_DEGREES: f32 = 40.0;
/// Where a new page and a new highlight start: the first frame has to be seen.
const SEEN: f32 = 0.3;
/// The step when there is no screen refresh to wait for.
const FALLBACK: Duration = Duration::from_millis(10);

/// The sector under the highlight.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lit {
    Slot(usize),
    Child(usize),
}

/// The part of the state that can move.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct View {
    pub set: usize,
    pub ring: Option<usize>,
    /// The child whose options have taken the ring's place.
    pub sub: Option<usize>,
    pub lit: Option<Lit>,
}

/// An old page on its way out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Old {
    pub set: usize,
    pub ring: Option<usize>,
    pub angle: f32,
    pub opacity: f32,
}

/// How the moving parts look now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    /// How far the open ring is out of its slot, 0 to 1.
    pub ring: f32,
    /// A ring on its way back: its slot and how far it still is out.
    pub closing: Option<(usize, f32)>,
    /// The turn and opacity of the page on screen.
    pub page: (f32, f32),
    pub old: [Option<Old>; 2],
    /// Highlights coming and going, each with how far it is lit.
    pub lit: [Option<(Lit, f32)>; 2],
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            ring: 1.0,
            closing: None,
            page: (0.0, 1.0),
            old: [None; 2],
            lit: [None; 2],
        }
    }
}

/// From `from` to `to` in `ms`, eased.
#[derive(Clone, Copy)]
struct Tween {
    start: Instant,
    ms: f32,
    from: f32,
    to: f32,
}

impl Tween {
    fn new(start: Instant, ms: f32, from: f32, to: f32) -> Self {
        Self {
            start,
            ms,
            from,
            to,
        }
    }

    fn progress(&self, now: Instant) -> f32 {
        (now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / self.ms).min(1.0)
    }

    fn at(&self, now: Instant) -> f32 {
        let done = self.progress(now);
        if done >= 1.0 {
            return self.to;
        }
        self.from + (self.to - self.from) * ease_out(done)
    }

    fn done(&self, now: Instant) -> bool {
        self.progress(now) >= 1.0
    }
}

/// A page: its turn and its opacity move together.
#[derive(Clone, Copy)]
struct Page {
    set: usize,
    ring: Option<usize>,
    angle: Tween,
    opacity: Tween,
}

#[derive(Default)]
pub struct Motion {
    /// The session and view last seen.
    seen: Option<(u32, View)>,
    ring: Option<Tween>,
    closing: Option<(usize, Tween)>,
    page: Option<Page>,
    old: [Option<Page>; 2],
    hot: Option<(Lit, Tween)>,
    cold: Option<(Lit, Tween)>,
}

impl Motion {
    /// How the wheel looks at `now`, and whether it still moves. `session` is `None` when
    /// nothing may move: animation effects are off, or no plain menu is on screen. `way` is the
    /// way a new page turns, 1 or -1.
    pub fn frame(
        &mut self,
        now: Instant,
        session: Option<u32>,
        view: View,
        way: f32,
    ) -> (Pose, bool) {
        let Some(session) = session else {
            *self = Self::default();
            return (Pose::default(), false);
        };
        match self.seen.replace((session, view)) {
            Some((was, before)) if was == session => self.change(now, before, view, way),
            _ => {
                *self = Self {
                    seen: Some((session, view)),
                    ..Self::default()
                };
            }
        }
        self.sample(now)
    }

    fn change(&mut self, now: Instant, before: View, view: View, way: f32) {
        if view.set != before.set {
            self.turn(now, before, view, way);
            return;
        }
        // The options of a child turn out from it, and back out of the slot, as a ring does.
        // The places of the old ring are gone, and their highlights with them.
        if view.ring == before.ring && view.sub != before.sub {
            self.ring = Some(Tween::new(now, RING_OPEN_MS, 0.0, 1.0));
            (self.closing, self.hot, self.cold) = (None, None, None);
            return;
        }
        if view.ring != before.ring {
            let out = self.ring.map_or(1.0, |t| t.at(now));
            // A ring asked for again while it goes comes back from where it is.
            let back = self
                .closing
                .filter(|&(slot, _)| Some(slot) == view.ring)
                .map_or(0.0, |(_, t)| t.at(now));
            if let Some(slot) = before.ring {
                self.closing = Some((slot, Tween::new(now, RING_CLOSE_MS, out, 0.0)));
            } else if back > 0.0 {
                self.closing = None;
            }
            self.ring = view.ring.map(|_| Tween::new(now, RING_OPEN_MS, back, 1.0));
        }
        if view.lit != before.lit {
            let lit = |held: Option<(Lit, Tween)>, key: Lit| {
                held.filter(|h| h.0 == key).map(|h| h.1.at(now))
            };
            let from = view.lit.and_then(|key| lit(self.cold, key));
            self.cold = before.lit.map(|key| {
                let at = lit(self.hot, key).unwrap_or(1.0);
                (key, Tween::new(now, LIT_MS, at, 0.0))
            });
            self.hot = view
                .lit
                .map(|key| (key, Tween::new(now, LIT_MS, from.unwrap_or(SEEN), 1.0)));
        }
    }

    /// A new turn starts from what is on screen now and ends on the newest page.
    fn turn(&mut self, now: Instant, before: View, view: View, way: f32) {
        let (angle, opacity) = self
            .page
            .map_or((0.0, 1.0), |p| (p.angle.at(now), p.opacity.at(now)));
        let leaving = Page {
            set: before.set,
            ring: before.ring,
            angle: Tween::new(now, PAGE_MS, angle, -way * TURN_DEGREES),
            opacity: Tween::new(now, PAGE_MS, opacity, 0.0),
        };
        let mut from = (way * TURN_DEGREES, SEEN);
        for old in &mut self.old {
            if let Some(page) = old.filter(|p| p.set == view.set) {
                from = (page.angle.at(now), page.opacity.at(now));
                *old = None;
            }
        }
        // The fainter of the two older pages gives up its place.
        let faint = |p: &Option<Page>| p.map_or(-1.0, |p| p.opacity.at(now));
        let slot = usize::from(faint(&self.old[1]) < faint(&self.old[0]));
        self.old[slot] = Some(leaving);
        self.page = Some(Page {
            set: view.set,
            ring: view.ring,
            angle: Tween::new(now, PAGE_MS, from.0, 0.0),
            opacity: Tween::new(now, PAGE_MS, from.1, 1.0),
        });
        // The ring and the highlight left with their page.
        (self.ring, self.closing, self.hot, self.cold) = (None, None, None, None);
    }

    fn sample(&mut self, now: Instant) -> (Pose, bool) {
        self.ring = self.ring.filter(|t| !t.done(now));
        self.closing = self.closing.filter(|c| !c.1.done(now));
        self.page = self.page.filter(|p| !p.angle.done(now));
        self.old = self.old.map(|p| p.filter(|p| !p.angle.done(now)));
        self.hot = self.hot.filter(|h| !h.1.done(now));
        self.cold = self.cold.filter(|c| !c.1.done(now));
        let pose = Pose {
            ring: self.ring.map_or(1.0, |t| t.at(now)),
            closing: self.closing.map(|(slot, t)| (slot, t.at(now))),
            page: self
                .page
                .map_or((0.0, 1.0), |p| (p.angle.at(now), p.opacity.at(now))),
            old: self.old.map(|p| {
                p.map(|p| Old {
                    set: p.set,
                    ring: p.ring,
                    angle: p.angle.at(now),
                    opacity: p.opacity.at(now),
                })
            }),
            lit: [self.hot, self.cold].map(|l| l.map(|(key, t)| (key, t.at(now)))),
        };
        let moving = self.ring.is_some()
            || self.closing.is_some()
            || self.page.is_some()
            || self.old.iter().any(Option::is_some)
            || self.hot.is_some()
            || self.cold.is_some();
        (pose, moving)
    }
}

/// `cubic-bezier(0.23, 1, 0.32, 1)` at time `x`.
pub fn ease_out(x: f32) -> f32 {
    let curve = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (low + high) / 2.0;
        if curve(0.23, 0.32, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(1.0, 1.0, low)
}

/// A thread that asks for one frame per screen refresh, for as long as this is kept.
pub struct Clock {
    stop: Arc<AtomicBool>,
    /// A frame was asked for and is not drawn yet: no second one is asked for.
    pending: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Clock {
    /// `wait` blocks until the screen has refreshed, and returns false when it cannot. `post`
    /// asks for a frame, and returns false when there is nobody to ask.
    pub fn start(
        wait: impl Fn() -> bool + Send + 'static,
        post: impl Fn() -> bool + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let pending = Arc::new(AtomicBool::new(false));
        let (stopped, waiting) = (Arc::clone(&stop), Arc::clone(&pending));
        let thread = thread::spawn(move || {
            loop {
                let begun = Instant::now();
                let flushed = wait();
                // Without a screen to wait for, the call fails or returns at once.
                if !flushed || begun.elapsed() < Duration::from_millis(2) {
                    thread::sleep(FALLBACK);
                }
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                if !waiting.swap(true, Ordering::SeqCst) && !post() {
                    return;
                }
            }
        });
        Self {
            stop,
            pending,
            thread: Some(thread),
        }
    }

    /// The frame asked for is being drawn.
    pub fn taken(&self) {
        self.pending.store(false, Ordering::SeqCst);
    }

    /// Ends the thread and waits for it.
    #[cfg(test)]
    fn join(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("clock");
        }
    }
}

impl Drop for Clock {
    /// Does not wait: the thread ends within one refresh.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        drop(self.thread.take());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    fn view(set: usize, ring: Option<usize>) -> View {
        View {
            set,
            ring,
            sub: None,
            lit: None,
        }
    }

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_ring_opens_and_closes_by_the_clock() {
        let t = Instant::now();
        let mut motion = Motion::default();
        assert!(!motion.frame(t, Some(1), view(0, None), 1.0).1);
        let (first, moving) = motion.frame(t, Some(1), view(0, Some(2)), 1.0);
        assert_eq!((first.ring, moving), (0.0, true));
        let (half, _) = motion.frame(after(t, 65), Some(1), view(0, Some(2)), 1.0);
        assert!(half.ring > 0.5 && half.ring < 1.0, "{}", half.ring);
        let (open, moving) = motion.frame(after(t, 130), Some(1), view(0, Some(2)), 1.0);
        assert_eq!((open.ring, moving), (1.0, false));
        let (closing, _) = motion.frame(after(t, 200), Some(1), view(0, None), 1.0);
        assert_eq!(closing.closing, Some((2, 1.0)));
        let (gone, moving) = motion.frame(after(t, 280), Some(1), view(0, None), 1.0);
        assert_eq!((gone.closing, moving), (None, false));
    }

    #[test]
    fn an_interrupted_ring_ends_on_the_newest() {
        let t = Instant::now();
        let mut motion = Motion::default();
        motion.frame(t, Some(1), view(0, None), 1.0);
        motion.frame(t, Some(1), view(0, Some(2)), 1.0);
        // To another one halfway: the old one goes from where it is while the new one comes.
        let (both, _) = motion.frame(after(t, 40), Some(1), view(0, Some(5)), 1.0);
        let (slot, out) = both.closing.expect("the old ring");
        assert!(slot == 2 && out > 0.0 && out < 1.0 && both.ring == 0.0);
        // And back again before it is gone.
        let (back, _) = motion.frame(after(t, 60), Some(1), view(0, Some(2)), 1.0);
        assert!(back.ring > 0.0);
        assert_eq!(back.closing.map(|c| c.0), Some(5));
        let (end, moving) = motion.frame(after(t, 500), Some(1), view(0, Some(2)), 1.0);
        assert_eq!((end, moving), (Pose::default(), false));
    }

    #[test]
    fn fast_turns_do_not_queue_up() {
        let t = Instant::now();
        let mut motion = Motion::default();
        motion.frame(t, Some(1), view(0, None), 1.0);
        let (first, _) = motion.frame(t, Some(1), view(1, None), 1.0);
        assert_eq!(first.page, (TURN_DEGREES, SEEN));
        let (mid, _) = motion.frame(after(t, 50), Some(1), view(1, None), 1.0);
        // The page that was coming in leaves from where it is.
        let (next, _) = motion.frame(after(t, 50), Some(1), view(2, None), 1.0);
        assert!(
            next.old.iter().flatten().any(|old| {
                old.set == 1 && old.angle == mid.page.0 && old.opacity == mid.page.1
            })
        );
        for (ms, set) in [(60, 0), (70, 1), (80, 2)] {
            motion.frame(after(t, ms), Some(1), view(set, None), 1.0);
        }
        let (end, moving) = motion.frame(after(t, 230), Some(1), view(2, None), 1.0);
        assert_eq!((end, moving), (Pose::default(), false));
    }

    #[test]
    fn nothing_moves_without_animation_effects() {
        let t = Instant::now();
        let mut motion = Motion::default();
        motion.frame(t, None, view(0, None), 1.0);
        let changed = View {
            set: 1,
            ring: Some(3),
            sub: None,
            lit: Some(Lit::Slot(3)),
        };
        assert_eq!(
            motion.frame(t, None, changed, 1.0),
            (Pose::default(), false)
        );
    }

    #[test]
    fn the_clock_asks_once_until_taken_and_leaves_no_thread() {
        let asked = Arc::new(AtomicUsize::new(0));
        let theirs = Arc::clone(&asked);
        // No screen to wait for here.
        let clock = Clock::start(
            || false,
            move || {
                theirs.fetch_add(1, Ordering::SeqCst);
                true
            },
        );
        thread::sleep(Duration::from_millis(100));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        clock.taken();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        clock.join();
        // The thread held the other handle.
        assert_eq!(Arc::strong_count(&asked), 1);
    }
}
