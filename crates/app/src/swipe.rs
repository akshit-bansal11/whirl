//! Turns a touchpad swipe into at most one page turn per gesture.

use std::time::{Duration, Instant};

/// A pause this long starts a new swipe.
const PAUSE: Duration = Duration::from_millis(200);

/// Collects scroll deltas in mouse-wheel notches so one swipe turns one page.
#[derive(Debug, Default)]
pub struct Swipe {
    sum: f64,
    last: Option<Instant>,
    /// The direction already turned to in this swipe: 1, -1, or 0 for none.
    turned: i8,
}

impl Swipe {
    /// Adds `notches` (positive is the next page) and returns `Some(1.0)` or `Some(-1.0)` once
    /// a full notch is reached in the current swipe.
    pub fn add(&mut self, notches: f64, now: Instant) -> Option<f32> {
        if !notches.is_finite() || notches == 0.0 {
            return None;
        }
        let paused = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= PAUSE);
        let reversed = (self.sum > 0.0 && notches < 0.0) || (self.sum < 0.0 && notches > 0.0);
        if paused || reversed {
            self.sum = 0.0;
        }
        if paused {
            self.turned = 0;
        }
        self.last = Some(now);
        self.sum += notches;
        let way: i8 = if self.sum > 0.0 { 1 } else { -1 };
        if self.turned != way && self.sum.abs() >= 1.0 {
            self.turned = way;
            Some(f32::from(way))
        } else {
            None
        }
    }

    /// Whether the last step arrived less than 200 ms before `now`.
    #[must_use]
    pub fn running(&self, now: Instant) -> bool {
        self.last
            .is_some_and(|last| now.saturating_duration_since(last) < PAUSE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_small_steps_turn_once() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        let turns: Vec<_> = (0..20)
            .filter_map(|i| swipe.add(0.1, start + Duration::from_millis(i * 10)))
            .collect();
        assert_eq!(turns, [1.0]);
        assert!(swipe.running(start + Duration::from_millis(200)));
    }

    #[test]
    fn turns_again_after_a_pause() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        assert_eq!(swipe.add(1.0, start), Some(1.0));
        assert_eq!(swipe.add(1.0, start + Duration::from_millis(50)), None);
        let later = start + Duration::from_millis(250);
        assert!(!swipe.running(later));
        assert_eq!(swipe.add(1.0, later), Some(1.0));
    }

    #[test]
    fn reversal_turns_back_at_once_when_a_notch_is_reached() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        assert_eq!(swipe.add(1.2, start), Some(1.0));
        assert_eq!(
            swipe.add(-1.0, start + Duration::from_millis(20)),
            Some(-1.0)
        );
        assert_eq!(swipe.add(-1.0, start + Duration::from_millis(40)), None);
    }

    #[test]
    fn a_wobble_does_not_turn_twice() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        assert_eq!(swipe.add(1.2, start), Some(1.0));
        assert_eq!(swipe.add(-0.1, start + Duration::from_millis(20)), None);
        assert_eq!(swipe.add(1.5, start + Duration::from_millis(40)), None);
    }

    #[test]
    fn below_a_notch_turns_nothing() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        for i in 0..9 {
            assert_eq!(swipe.add(0.1, start + Duration::from_millis(i * 10)), None);
        }
        assert_eq!(swipe.add(f64::NAN, start + Duration::from_millis(90)), None);
        assert_eq!(
            swipe.add(f64::INFINITY, start + Duration::from_millis(100)),
            None
        );
    }
}
