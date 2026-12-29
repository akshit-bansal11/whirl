//! State of a wheel opened while a file is being dragged.

pub const ENTER_TIMEOUT_MS: u64 = 1500;
pub const DROP_GRACE_MS: u64 = 400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragState {
    Waiting { since: u64 },
    Armed,
    Released { at: u64 },
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragEvent {
    Enter,
    Leave,
    Drop,
    ButtonUp(u64),
    Tick(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragEffect {
    None,
    Close,
}

pub fn step(state: DragState, event: DragEvent) -> (DragState, DragEffect) {
    use DragEvent as E;
    use DragState as S;
    match (state, event) {
        (S::Done, _) => (S::Done, DragEffect::None),
        (S::Waiting { .. }, E::Enter) => (S::Armed, DragEffect::None),
        (S::Waiting { since }, E::Tick(now)) if now.saturating_sub(since) >= ENTER_TIMEOUT_MS => {
            (S::Done, DragEffect::Close)
        }
        (S::Waiting { .. } | S::Armed, E::ButtonUp(at)) => (S::Released { at }, DragEffect::None),
        (_, E::Drop) => (S::Done, DragEffect::None),
        (S::Released { at }, E::Tick(now)) if now.saturating_sub(at) >= DROP_GRACE_MS => {
            (S::Done, DragEffect::Close)
        }
        (S::Released { .. }, E::Leave) => (S::Done, DragEffect::Close),
        _ => (state, DragEffect::None),
    }
}

#[cfg(test)]
mod tests {
    use super::DragEffect::{Close, None};
    use super::DragEvent::{ButtonUp, Drop, Enter, Leave, Tick};
    use super::DragState::{Armed, Done, Released, Waiting};
    use super::*;

    const WAITING: DragState = Waiting { since: 100 };
    const RELEASED: DragState = Released { at: 100 };

    #[test]
    fn waiting_enter_arms() {
        assert_eq!(step(WAITING, Enter), (Armed, None));
    }

    #[test]
    fn waiting_times_out() {
        assert_eq!(step(WAITING, Tick(1600)), (Done, Close));
    }

    #[test]
    fn waiting_button_up_releases() {
        assert_eq!(step(WAITING, ButtonUp(500)), (Released { at: 500 }, None));
    }

    #[test]
    fn armed_button_up_releases() {
        assert_eq!(step(Armed, ButtonUp(500)), (Released { at: 500 }, None));
    }

    #[test]
    fn drop_finishes() {
        for state in [WAITING, Armed, RELEASED] {
            assert_eq!(step(state, Drop), (Done, None));
        }
    }

    #[test]
    fn released_grace_expires() {
        assert_eq!(step(RELEASED, Tick(500)), (Done, Close));
    }

    #[test]
    fn released_leave_closes() {
        assert_eq!(step(RELEASED, Leave), (Done, Close));
    }

    #[test]
    fn done_ignores_everything() {
        for event in [Enter, Leave, Drop, ButtonUp(1), Tick(9999)] {
            assert_eq!(step(Done, event), (Done, None));
        }
    }

    #[test]
    fn other_pairs_change_nothing() {
        let pairs = [
            (WAITING, Leave),
            (WAITING, Tick(1599)),
            (Armed, Enter),
            (Armed, Leave),
            (Armed, Tick(9999)),
            (RELEASED, Enter),
            (RELEASED, ButtonUp(9999)),
            (RELEASED, Tick(499)),
        ];
        for (state, event) in pairs {
            assert_eq!(step(state, event), (state, None), "{state:?} {event:?}");
        }
    }
}
