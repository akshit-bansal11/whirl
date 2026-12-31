//! What is dragged on the wheel editor, from the press to where it is let go. Holding the
//! pointer, the label that follows it and the timers are the window's.

use whirl_core::editor::Spot;

use super::form::{Model, Tile};
use super::wheel::Target;

/// How far the pointer goes before a press is a drag, in logical units.
pub const SLOP: i32 = 6;
/// How long a drag rests on a submenu before it opens.
pub const REST_MS: u32 = 350;

/// What a drag carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Carried {
    Item(Spot),
    New(Tile),
}

/// The button held down on something that can be dragged.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub what: Carried,
    from: (i32, i32),
    /// The pointer has gone far enough for it to be a drag.
    pub moving: bool,
    pub over: Option<Target>,
}

/// What to do with the timer that opens a submenu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rest {
    Keep,
    Stop,
    /// Starts it over. Its end goes to `Session::rest`.
    Start(u32),
}

/// The pointer moved with something carried.
#[derive(Debug, PartialEq)]
pub struct Moved {
    /// The words that follow the pointer.
    pub ghost: String,
    pub rest: Rest,
}

impl Drag {
    pub fn new(what: Carried, at: (i32, i32)) -> Self {
        Self {
            what,
            from: at,
            moving: false,
            over: None,
        }
    }

    /// The pointer is at `at`, over `over`. `slop` is [`SLOP`] in the units of `at`. `None`
    /// while this is still a click, and when there is nothing to carry: an empty place.
    pub fn moved(
        &mut self,
        at: (i32, i32),
        over: Option<Target>,
        slop: i32,
        model: &Model,
    ) -> Option<Moved> {
        let began = !self.moving;
        if began && (at.0 - self.from.0).abs() < slop && (at.1 - self.from.1).abs() < slop {
            return None;
        }
        let ghost = match self.what {
            Carried::New(tile) => tile.name().to_owned(),
            Carried::Item(spot) => model.face_at(spot)?.label.to_owned(),
        };
        let mut rest = Rest::Keep;
        if over != self.over || began {
            rest = Rest::Stop;
            // Resting on the middle of a submenu opens it.
            if let Some(Target::Spot(at)) = over
                && model.opens(at)
                && self.what != Carried::Item(at)
                && match at {
                    Spot::Slot(slot) => model.ring != Some(slot),
                    Spot::Child(_, child) => model.sub != Some(child),
                    Spot::Sub(..) => false,
                }
            {
                rest = Rest::Start(REST_MS);
            }
        }
        self.over = over;
        self.moving = true;
        Some(Moved { ghost, rest })
    }
}
