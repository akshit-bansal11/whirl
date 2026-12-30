//! What a painter is told to draw, besides the wheel's state (`whirl_core::wheel_state::State`).

use crate::motion::Pose;

/// What changes a picture besides the wheel's state. All numbers are 0..1.
#[derive(Clone, Copy)]
pub struct Frame {
    /// How far the opening fade and growth are. 1 is done.
    pub enter: f32,
    /// The ring, the pages and the highlight in movement. `Pose::default()` is all at rest.
    pub pose: Pose,
    /// How far the hold ring has filled. 0 draws none.
    pub hold: f32,
    /// The Undo button has the keyboard.
    pub undo_focused: bool,
    /// The wheel has the keyboard.
    pub focused: bool,
}

impl Default for Frame {
    /// The finished picture, at rest.
    fn default() -> Self {
        Self {
            enter: 1.0,
            pose: Pose::default(),
            hold: 0.0,
            undo_focused: false,
            focused: false,
        }
    }
}
