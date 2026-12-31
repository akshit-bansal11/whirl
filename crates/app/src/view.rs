//! What the open wheel does with the mouse, the keys and the timers. No system is called: the
//! wheel window of each system hands in what happened and carries out what comes back.
//!
//! [`View::handle`] takes one [`Input`] and returns [`Effect`]s, to be carried out in order. An
//! effect may hand in further inputs while it is carried out, so the caller must not hold on to
//! the view meanwhile.

use std::time::Instant;

use whirl_core::geometry::Hit;
use whirl_core::view::{ItemRef, ViewItem, WheelModel};
use whirl_core::wheel_state::{
    Event, Intent, Key, State, announcement, expires, hit_at, note_of, opens, ring_items, shown,
    step,
};

use crate::frame::Frame;
use crate::motion::{self, Lit, Motion, ease_out};

const ENTER_MS: f32 = 90.0;
pub const DWELL_MS: u32 = 70;
/// The options of a child take the ring's place, so resting on one takes longer than on a slot.
const CHILD_DWELL_MS: u32 = 250;
const HOLD_MS: u32 = 1600;
const NOTE_MS: u32 = 5000;
const UNDO_NOTE_MS: u32 = 10_000;
/// A dropped file waits this long for a choice, counted from the last hover or key press.
const IDLE_MS: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerId {
    /// The pointer rests on something that opens.
    Dwell,
    /// An item is being held to confirm it.
    Hold,
    /// A dropped file waits for a pick.
    Idle,
    /// A note closes by itself.
    Note,
}

/// What happened to the wheel. Points are in wheel units.
#[derive(Debug)]
pub enum Input {
    /// What the wheel is to show.
    Model(WheelModel),
    /// The pointer, or a file being dragged, moved.
    Pointer {
        x: f32,
        y: f32,
    },
    /// The pointer left the window.
    Left,
    /// The main button went down. `on_undo`: on the Undo button, whose place only the painter
    /// knows.
    Press {
        x: f32,
        y: f32,
        on_undo: bool,
    },
    /// The main button came up, or the pointer was taken away (`on_undo` false).
    Release {
        on_undo: bool,
    },
    /// The other button.
    Secondary,
    /// Below zero is the set before.
    Scroll(f32),
    Key {
        key: Key,
        repeat: bool,
    },
    KeyUp(Key),
    Typed {
        char: char,
        repeat: bool,
    },
    Timer(TimerId),
    Focus(bool),
    /// Time for a next picture.
    Tick,
    Progress(f32),
    /// What stands under "Working", as "12 of 240 MB".
    Amount(String),
    /// The Quick shortcut was let go.
    LetGo,
    /// Files were let go here.
    Dropped {
        x: f32,
        y: f32,
    },
    /// The wheel ended a drag itself, and has the files or the link.
    Took,
    /// Escape, read while the wheel does not have the keyboard.
    Escape,
    /// The answer to [`Effect::Children`].
    Children {
        session: u32,
        item_ref: ItemRef,
        items: Vec<ViewItem>,
    },
    /// The answer to [`Effect::Then`].
    Then(After),
}

/// What is left to do once the effects before it have been carried out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    /// Arm and stop timers for the state as it now is, and draw it.
    Sync,
    /// Count the wait for a pick from now.
    Idle,
    /// [`After::Idle`], and rest the pointer on what is under it.
    Pointed(Hit),
    /// A drop was taken. `quiet`: nothing had to be done for it.
    Dropped { quiet: bool },
}

/// How to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// The shortcut was let go with nothing to pick.
    Released,
    /// Escape.
    Escape,
    /// The wheel of this session, by a click or a key, or because it waited too long (`idle`).
    Session { session: u32, idle: bool },
}

/// What the wheel window is to do.
#[derive(Debug, PartialEq)]
pub enum Effect {
    Draw,
    StartTimer(TimerId, u32),
    StopTimer(TimerId),
    /// Hand this back as [`Input::Then`].
    Then(After),
    Close(Close),
    /// Run the item.
    Run {
        session: u32,
        item: ItemRef,
    },
    /// An item that needs a hold was taken: by a button of the pointer, or by Enter.
    Hold {
        session: u32,
        item: ItemRef,
        by_pointer: bool,
    },
    CancelHold,
    /// The hold lasted: run the item if what started it is still down, else hand in a release.
    Held {
        session: u32,
        item: ItemRef,
    },
    CancelConvert,
    /// A running conversion's result is to stay away unless it failed.
    Hush,
    Undo,
    RingOpened(u32),
    /// A drop went straight to a run or a page, and the wheel stays.
    DropKept(u32),
    /// Ask for the children of the item, and hand them in as [`Input::Children`].
    Children {
        session: u32,
        item: ItemRef,
    },
    /// Say this to a screen reader.
    Announce(String),
    /// The keyboard went elsewhere.
    Blur,
    /// Whether the Escape key is to be read, because the wheel does not have the keyboard.
    WatchEscape(bool),
}

#[derive(Default)]
pub struct View {
    pub state: State,
    /// The session on screen, for the opening motion.
    pub session: Option<u32>,
    pub entered: Option<Instant>,
    motion: Motion,
    /// The way the last set turned in: 1 or -1.
    way: f32,
    /// The slot, or the child with options, that the pointer rests on.
    dwell: Option<Hit>,
    ring_sent: (Option<u32>, bool),
    pub hold: Option<(u32, ItemRef)>,
    lazy: Option<(u32, usize)>,
    dropped: Option<u32>,
    note: Option<(u32, bool, bool)>,
    held_since: Option<Instant>,
    pub undo_focused: bool,
    undo_pressed: bool,
    /// Where the mouse was last, on the screen.
    pub mouse: Option<(i32, i32)>,
    pub focused: bool,
    said: String,
}

fn since(now: Instant, start: Instant, ms: f32) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() * 1000.0 / ms).min(1.0)
}

impl View {
    pub fn model_session(&self) -> Option<u32> {
        self.state.model.as_ref().map(|m| m.session)
    }

    /// A file was dropped and there is something to pick. While loading there is not, and the
    /// wheel does not close by itself.
    pub fn waits_for_a_pick(&self) -> bool {
        let loaded = self
            .state
            .model
            .as_ref()
            .is_some_and(|m| m.loading.is_none());
        loaded && self.state.dropped
    }

    /// The mouse is at `at` on the screen. True when that is new: a choice made by keys stays
    /// while the mouse rests.
    pub fn moved(&mut self, at: (i32, i32)) -> bool {
        self.mouse.replace(at) != Some(at)
    }

    /// An opening fade is over by the clock and not yet drawn as over.
    pub fn fade_over(&self, now: Instant) -> bool {
        self.entered
            .is_some_and(|at| since(now, at, ENTER_MS) >= 1.0)
    }

    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        match input {
            Input::Model(model) => {
                let mut effects = self.stop_dwell();
                effects.extend(self.step(Event::Model(model), now));
                effects
            }
            Input::Pointer { x, y } => {
                let under = hit_at(&self.state, x, y);
                let mut effects = self.step(Event::Hover(under), now);
                effects.push(Effect::Then(After::Pointed(under)));
                effects
            }
            Input::Left => {
                let mut effects = self.stop_dwell();
                effects.extend(self.step(Event::Hover(Hit::None), now));
                effects
            }
            Input::Press { x, y, on_undo } => {
                self.undo_pressed = on_undo;
                if on_undo {
                    return Vec::new();
                }
                let mut effects = self.stop_dwell();
                let under = hit_at(&self.state, x, y);
                effects.extend(self.step(Event::Press(under), now));
                effects
            }
            Input::Release { on_undo } => {
                // A release elsewhere leaves the flag: the next press sets it anew.
                if on_undo && std::mem::take(&mut self.undo_pressed) {
                    vec![Effect::Undo]
                } else {
                    self.step(Event::Release, now)
                }
            }
            Input::Secondary => self.step(Event::Back, now),
            Input::Scroll(delta) => self.step(Event::Spin(delta), now),
            Input::Key { key, repeat } => self.key(key, repeat, now),
            Input::Typed { char, repeat } => self.key(Key::Char(char), repeat, now),
            Input::KeyUp(key) => self.step(Event::Keyup(key), now),
            Input::Timer(id) => self.timer(id, now),
            Input::Focus(focused) => {
                self.focused = focused;
                let mut effects = vec![Effect::Draw];
                if !focused {
                    effects.push(Effect::Blur);
                }
                effects.push(Effect::WatchEscape(!focused));
                effects
            }
            Input::Tick => vec![Effect::Draw],
            Input::Progress(fraction) => {
                let mut effects = self.stop_dwell();
                effects.extend(self.step(Event::Progress(fraction), now));
                effects
            }
            Input::Amount(text) => self.step(Event::Amount(text), now),
            Input::LetGo => {
                let mut effects = self.stop_dwell();
                effects.extend(self.step(Event::LetGo, now));
                effects
            }
            Input::Dropped { x, y } => {
                let mut effects = self.stop_dwell();
                let under = hit_at(&self.state, x, y);
                let stepped = self.step(Event::Drop(under), now);
                // Nothing before the sync: nothing had to be done for the drop.
                let quiet = matches!(stepped.first(), None | Some(Effect::Then(_)));
                effects.extend(stepped);
                effects.push(Effect::Then(After::Dropped { quiet }));
                effects
            }
            Input::Took => {
                let mut effects = self.stop_dwell();
                effects.extend(self.step(Event::Took, now));
                effects.push(Effect::Then(After::Idle));
                effects
            }
            // A conversion goes on.
            Input::Escape => vec![Effect::Hush, Effect::Close(Close::Escape)],
            Input::Children {
                session,
                item_ref,
                items,
            } => self.step(
                Event::Children {
                    session,
                    item_ref,
                    items,
                },
                now,
            ),
            Input::Then(after) => self.then(after, now),
        }
    }

    fn then(&mut self, after: After, now: Instant) -> Vec<Effect> {
        match after {
            After::Sync => self.sync(now),
            After::Idle => self.restart_idle(),
            After::Pointed(under) => {
                let mut effects = self.restart_idle();
                match under {
                    Hit::Slot(_) | Hit::Child(_) if self.dwell == Some(under) => {}
                    Hit::Child(i)
                        if self.state.sub.is_none()
                            && ring_items(&self.state)
                                .get(i)
                                .is_some_and(|s| opens(s.item)) =>
                    {
                        self.dwell = Some(under);
                        effects.push(Effect::StartTimer(TimerId::Dwell, CHILD_DWELL_MS));
                    }
                    Hit::Slot(_) => {
                        self.dwell = Some(under);
                        effects.push(Effect::StartTimer(TimerId::Dwell, DWELL_MS));
                    }
                    _ => effects.extend(self.stop_dwell()),
                }
                effects
            }
            After::Dropped { quiet } => {
                let mut effects = self.restart_idle();
                // The drag is over and the wheel stays: it takes the keyboard, so that Escape
                // reaches it. Even if the ring was already open: after a drop the wheel takes
                // focus on this call.
                if let Some(session) = self.model_session() {
                    effects.push(if self.state.ring.is_some() && quiet {
                        Effect::RingOpened(session)
                    } else {
                        Effect::DropKept(session)
                    });
                }
                effects
            }
        }
    }

    fn key(&mut self, key: Key, repeat: bool, now: Instant) -> Vec<Effect> {
        if self.state.model.is_none() {
            return Vec::new();
        }
        // The Undo button takes its own keys.
        if self.undo_focused && matches!(key, Key::Enter | Key::Char(' ')) {
            return if repeat {
                Vec::new()
            } else {
                vec![Effect::Undo]
            };
        }
        let mut effects = Vec::new();
        if key == Key::Escape {
            effects.push(Effect::Hush);
        }
        effects.extend(self.step(Event::Key { key, repeat }, now));
        effects.push(Effect::Then(After::Idle));
        effects
    }

    fn timer(&mut self, id: TimerId, now: Instant) -> Vec<Effect> {
        let mut effects = vec![Effect::StopTimer(id)];
        match id {
            TimerId::Dwell => match self.dwell {
                Some(Hit::Slot(slot)) => effects.extend(self.step(Event::Dwell(slot), now)),
                Some(Hit::Child(child)) => {
                    effects.extend(self.step(Event::DwellChild(child), now));
                }
                _ => {}
            },
            TimerId::Hold => {
                if let Some((session, item)) = self.hold.clone() {
                    effects.push(Effect::Held { session, item });
                }
            }
            TimerId::Idle => {
                if let Some(session) = self.model_session() {
                    effects.push(Effect::Close(Close::Session {
                        session,
                        idle: true,
                    }));
                }
            }
            TimerId::Note => effects.extend(self.step(Event::Expire, now)),
        }
        effects
    }

    /// Runs one event through the state and says what it means. The sync comes after that.
    fn step(&mut self, event: Event, now: Instant) -> Vec<Effect> {
        let pressed = matches!(event, Event::Press(_));
        let (before, was) = (self.state.set, self.model_session());
        let new_model = matches!(event, Event::Model(_));
        let back = matches!(event, Event::Spin(delta) if delta < 0.0)
            || matches!(
                event,
                Event::Key {
                    key: Key::PageUp,
                    ..
                }
            );
        let (next, intent) = step(std::mem::take(&mut self.state), event);
        self.state = next;
        let session = self.model_session();
        if new_model {
            self.motion = Motion::default();
            // A new session fades and grows in. A change within one does not.
            if session != was || session != self.session {
                self.entered = Some(now);
                self.session = session;
            }
        } else if self.state.set != before && session.is_some() {
            self.way = if back { -1.0 } else { 1.0 };
        }
        // A refusal means the session changed in the meantime: the new one is drawn already.
        let meant = was.and_then(|session| match intent {
            Intent::None => None,
            Intent::Activate(item) => Some(Effect::Run { session, item }),
            Intent::Hold(item) => Some(Effect::Hold {
                session,
                item,
                by_pointer: pressed,
            }),
            Intent::LetGo => Some(Effect::Close(Close::Released)),
            Intent::CancelHold => Some(Effect::CancelHold),
            Intent::CancelConvert => Some(Effect::CancelConvert),
            Intent::Close => Some(Effect::Close(Close::Session {
                session,
                idle: false,
            })),
        });
        meant
            .into_iter()
            .chain([Effect::Then(After::Sync)])
            .collect()
    }

    fn stop_dwell(&mut self) -> Vec<Effect> {
        self.dwell = None;
        vec![Effect::StopTimer(TimerId::Dwell)]
    }

    fn restart_idle(&self) -> Vec<Effect> {
        let mut effects = vec![Effect::StopTimer(TimerId::Idle)];
        if self.waits_for_a_pick() {
            effects.push(Effect::StartTimer(TimerId::Idle, IDLE_MS));
        }
        effects
    }

    fn sync(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        // These follow the draw.
        let mut after = Vec::new();
        let session = self.model_session();
        let ring = self.state.ring;

        let open = ring.is_some();
        if self.ring_sent.0 != session {
            self.ring_sent = (session, false);
        }
        if let Some(id) = session
            && self.ring_sent.1 != open
        {
            self.ring_sent.1 = open;
            if open {
                after.push(Effect::RingOpened(id));
            }
        }

        let hold = session.zip(self.state.holding.clone());
        if hold != self.hold {
            effects.push(Effect::StopTimer(TimerId::Hold));
            if hold.is_some() {
                effects.push(Effect::StartTimer(TimerId::Hold, HOLD_MS));
            }
            self.held_since = hold.is_some().then_some(now);
            self.hold = hold;
        }

        // A lazy ring is asked for each time it opens, so the list is current.
        let lazy = session.zip(ring).filter(|&(_, slot)| {
            shown(&self.state)
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|s| s.item.lazy)
        });
        if lazy != self.lazy {
            self.lazy = lazy;
            if let Some((session, slot)) = lazy
                && let Some(Some(entry)) = shown(&self.state).get(slot)
            {
                after.push(Effect::Children {
                    session,
                    item: entry.item_ref.clone(),
                });
            }
        }

        let dropped = session.filter(|_| self.waits_for_a_pick());
        if dropped != self.dropped {
            self.dropped = dropped;
            effects.extend(self.restart_idle());
        }

        let undoable = note_of(&self.state).is_some_and(|note| note.undo);
        let note = session.map(|id| (id, expires(&self.state), undoable));
        if note != self.note {
            self.note = note;
            effects.push(Effect::StopTimer(TimerId::Note));
            if let Some((_, true, undo)) = note {
                let ms = if undo { UNDO_NOTE_MS } else { NOTE_MS };
                effects.push(Effect::StartTimer(TimerId::Note, ms));
            }
            // Enter or Space then undoes, without a mouse.
            self.undo_focused = undoable;
        }

        effects.push(Effect::Draw);

        let said = match note_of(&self.state) {
            Some(note) => note.text.clone(),
            None => announcement(&self.state).unwrap_or_default(),
        };
        if said != self.said {
            self.said.clone_from(&said);
            if !said.is_empty() {
                after.push(Effect::Announce(said));
            }
        }
        effects.extend(after);
        effects
    }

    /// The picture to draw at `now`, and whether it still moves. `animate` is the system's
    /// setting for animation effects. `None` when there is no wheel.
    pub fn picture(&mut self, now: Instant, animate: bool) -> Option<(Frame, bool)> {
        let session = self.model_session()?;
        let enter = match self.entered {
            Some(at) if animate => since(now, at, ENTER_MS),
            _ => 1.0,
        };
        let note = note_of(&self.state);
        let plain = self.state.query.is_empty()
            && note.is_none()
            && self.state.model.as_ref().is_some_and(|m| !m.waiting);
        let view = motion::View {
            set: self.state.set,
            ring: self.state.ring,
            sub: self.state.sub,
            lit: self
                .state
                .kid
                .map(Lit::Child)
                .or(self.state.on.map(Lit::Slot)),
        };
        let (pose, shifting) =
            self.motion
                .frame(now, (animate && plain).then_some(session), view, self.way);
        // It fills even without animation effects: it is information.
        let hold = self
            .held_since
            .map_or(0.0, |at| since(now, at, HOLD_MS as f32));
        let frame = Frame {
            enter: if enter < 1.0 { ease_out(enter) } else { 1.0 },
            pose,
            hold,
            undo_focused: self.undo_focused,
            focused: self.focused,
        };
        let moves = enter < 1.0 || shifting || (self.held_since.is_some() && hold < 1.0);
        if enter >= 1.0 {
            self.entered = None;
        }
        Some((frame, moves))
    }
}

#[cfg(test)]
mod tests;
