//! The rules of one drag wheel, over `whirl_core::drag`. Each system watches the button, the clock
//! and the drag itself.

use whirl_core::drag::{DragEffect, DragEvent, DragState, step};

/// How long the pointer is moved, a pixel there and back, for the drag to be noticed.
const NUDGE_MS: u64 = 600;

/// A wheel opened while a file is being dragged.
pub struct Drag {
    pub session: u32,
    state: DragState,
    /// The wheel has tried to end this drag itself.
    tried: bool,
    /// The button-up was sent: the drop that follows is ours.
    pub sent: bool,
}

/// What a look at the clock and the button asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Tick {
    /// Move the pointer: a drop target hears of a drag only then.
    pub nudge: bool,
    pub close: bool,
}

impl Drag {
    pub fn new(session: u32) -> Self {
        Self {
            session,
            state: DragState::Waiting { since: 0 },
            tried: false,
            sent: false,
        }
    }

    /// `now` is in milliseconds since the wheel opened. `None` once there is nothing to watch.
    pub fn tick(&mut self, now: u64, button_down: bool) -> Option<Tick> {
        if self.state == DragState::Done {
            return None;
        }
        // ButtonUp is ignored once released, so the grace period starts only once.
        if !button_down {
            self.feed(DragEvent::ButtonUp(now));
        }
        let effect = self.feed(DragEvent::Tick(now));
        Some(Tick {
            nudge: self.waiting() && now < NUDGE_MS,
            close: effect == DragEffect::Close,
        })
    }

    pub fn feed(&mut self, event: DragEvent) -> DragEffect {
        let (next, effect) = step(self.state, event);
        self.state = next;
        effect
    }

    /// The drag has not come over the wheel yet.
    pub fn waiting(&self) -> bool {
        matches!(self.state, DragState::Waiting { .. })
    }

    /// The wheel still waits for something.
    pub fn open(&self) -> bool {
        self.state != DragState::Done
    }

    /// The drag is over the wheel and was accepted.
    pub fn armed(&self) -> bool {
        self.state == DragState::Armed
    }

    /// True the first time only: the wheel tries once to end a drag itself.
    pub fn first_try(&mut self) -> bool {
        !std::mem::replace(&mut self.tried, true)
    }
}

#[cfg(test)]
mod tests {
    use whirl_core::drag::DROP_GRACE_MS;

    use super::*;

    #[test]
    fn the_pointer_is_nudged_only_while_the_drag_is_awaited() {
        let mut drag = Drag::new(1);
        let nudge = |drag: &mut Drag, now| drag.tick(now, true).map(|t| t.nudge);
        assert_eq!(nudge(&mut drag, 30), Some(true));
        assert_eq!(nudge(&mut drag, NUDGE_MS), Some(false));
        let mut entered = Drag::new(1);
        entered.feed(DragEvent::Enter);
        assert!(entered.armed() && !entered.waiting());
        assert_eq!(nudge(&mut entered, 30), Some(false));
    }

    #[test]
    fn a_button_let_go_elsewhere_closes_after_the_grace_time() {
        let mut drag = Drag::new(1);
        assert!(!drag.tick(30, false).expect("tick").close);
        assert!(drag.tick(30 + DROP_GRACE_MS, false).expect("tick").close);
        assert!(!drag.open());
        assert_eq!(drag.tick(2000, false), None);
    }

    #[test]
    fn the_wheel_tries_once() {
        let mut drag = Drag::new(1);
        assert!(drag.first_try());
        assert!(!drag.first_try());
    }
}
