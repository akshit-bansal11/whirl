//! The wheel with a made-up clock: inputs in, effects out.

use std::time::Duration;

use whirl_core::geometry::pt;
use whirl_core::view::{Mode, Note, ViewSet};

use super::*;

fn item(label: &str) -> ViewItem {
    ViewItem {
        label: label.to_owned(),
        icon: "Circle".to_owned(),
        hold: false,
        lazy: false,
        children: None,
        default_child: None,
        direct: false,
        detail: None,
        off: None,
    }
}

// Slots: 0 ring, 1 leaf, 2 hold.
fn model() -> WheelModel {
    let apps = ViewItem {
        children: Some(vec![item("Notepad"), item("Calc")]),
        ..item("Apps")
    };
    let restart = ViewItem {
        hold: true,
        ..item("Restart")
    };
    let set = |id: &str, mut slots: Vec<Option<ViewItem>>| {
        slots.resize(8, None);
        ViewSet {
            id: id.to_owned(),
            name: id.to_owned(),
            slots,
        }
    };
    WheelModel {
        session: 1,
        mode: Mode::Hotkey,
        title: "Everything".to_owned(),
        waiting: false,
        sets: vec![
            set("a", vec![Some(apps), Some(item("Snip")), Some(restart)]),
            set("b", vec![Some(item("Next"))]),
        ],
        active_set: 0,
        note: None,
        loading: None,
    }
}

struct Wheel {
    view: View,
    now: Instant,
}

impl Wheel {
    fn open(model: WheelModel) -> Self {
        let mut wheel = Self {
            view: View::default(),
            now: Instant::now(),
        };
        wheel.give(Input::Model(model));
        wheel
    }

    fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
    }

    /// Hands in `input` and every follow-up, as a wheel window does. Returns the rest.
    fn give(&mut self, input: Input) -> Vec<Effect> {
        let mut out = Vec::new();
        for effect in self.view.handle(input, self.now) {
            match effect {
                Effect::Then(after) => out.extend(self.give(Input::Then(after))),
                effect => out.push(effect),
            }
        }
        out
    }

    /// The middle of a place that is `hit`.
    fn place(&self, hit: Hit) -> (f32, f32) {
        if hit == Hit::Hub {
            let middle = (whirl_core::geometry::SIZE / 2.0) as f32;
            return (middle, middle);
        }
        [118.0, 215.0]
            .into_iter()
            .flat_map(|r| (0..360).map(move |a| pt(r, f64::from(a))))
            .map(|(x, y)| (x as f32, y as f32))
            .filter(|&(x, y)| hit_at(&self.view.state, x, y) == hit)
            .nth(10)
            .expect("a place")
    }

    fn point(&mut self, hit: Hit) -> Vec<Effect> {
        let (x, y) = self.place(hit);
        self.give(Input::Pointer { x, y })
    }

    fn press(&mut self, hit: Hit) -> Vec<Effect> {
        let (x, y) = self.place(hit);
        self.give(Input::Press { x, y })
    }

    fn key(&mut self, key: Key) -> Vec<Effect> {
        self.give(Input::Key { key, repeat: false })
    }
}

fn runs(effects: &[Effect]) -> Option<(u8, Option<u8>)> {
    effects.iter().find_map(|effect| match effect {
        Effect::Run { item, .. } => Some((item.slot, item.child)),
        _ => None,
    })
}

const CLOSE: Effect = Effect::Close(Close::Session {
    session: 1,
    idle: false,
});

#[test]
fn opening_fades_in_by_the_clock() {
    let mut wheel = Wheel::open(model());
    let (first, moves) = wheel.view.picture(wheel.now, true).expect("picture");
    assert!(first.enter < 1.0 && moves);
    wheel.wait(90);
    assert!(wheel.view.fade_over(wheel.now));
    let (last, moves) = wheel.view.picture(wheel.now, true).expect("picture");
    assert!(last.enter >= 1.0 && !moves);
    assert!(!wheel.view.fade_over(wheel.now));
    // Without animation effects there is no fade.
    let mut still = Wheel::open(model());
    let (frame, moves) = still.view.picture(still.now, false).expect("picture");
    assert!(frame.enter >= 1.0 && !moves);
}

#[test]
fn resting_on_a_slot_opens_its_ring() {
    let mut wheel = Wheel::open(model());
    let effects = wheel.point(Hit::Slot(0));
    assert!(effects.contains(&Effect::StartTimer(TimerId::Dwell, DWELL_MS)));
    let effects = wheel.give(Input::Timer(TimerId::Dwell));
    assert_eq!(wheel.view.state.ring, Some(0));
    assert!(effects.contains(&Effect::RingOpened(1)));
}

#[test]
fn resting_on_a_page_dot_turns_in_every_mode() {
    let (x, y) = whirl_core::geometry::page_marks(2).nth(1).expect("mark");
    for mode in [Mode::Hotkey, Mode::Drag] {
        let mut wheel_model = model();
        wheel_model.mode = mode;
        let mut wheel = Wheel::open(wheel_model);
        let effects = wheel.give(Input::Pointer {
            x: x as f32,
            y: y as f32,
        });
        assert!(effects.contains(&Effect::StartTimer(TimerId::Dwell, TURN_MS)));
        wheel.give(Input::Timer(TimerId::Dwell));
        assert_eq!(wheel.view.state.set, 1);
    }
}

#[test]
fn a_hold_runs_only_after_its_time() {
    let mut wheel = Wheel::open(model());
    let effects = wheel.press(Hit::Slot(2));
    assert!(matches!(
        effects.first(),
        Some(Effect::StopTimer(TimerId::Dwell))
    ));
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::Hold {
            by_pointer: true,
            ..
        }
    )));
    assert!(effects.contains(&Effect::StartTimer(TimerId::Hold, HOLD_MS)));
    wheel.wait(800);
    let (frame, moves) = wheel.view.picture(wheel.now, false).expect("picture");
    assert!(moves && (frame.hold - 0.5).abs() < 0.01);
    wheel.wait(800);
    let effects = wheel.give(Input::Timer(TimerId::Hold));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Held { session: 1, .. }))
    );
    // Let go before the time: nothing runs.
    let effects = wheel.give(Input::Release);
    assert!(effects.contains(&Effect::CancelHold));
    assert!(effects.contains(&Effect::StopTimer(TimerId::Hold)));
    assert_eq!(runs(&effects), None);
}

#[test]
fn letting_the_shortcut_go_picks_what_is_lit() {
    let mut wheel = Wheel::open(model());
    wheel.point(Hit::Slot(1));
    assert_eq!(runs(&wheel.give(Input::LetGo)), Some((1, None)));

    let mut wheel = Wheel::open(model());
    wheel.point(Hit::Hub);
    let effects = wheel.give(Input::LetGo);
    assert!(effects.contains(&Effect::Close(Close::Released)));

    // On an item with a ring there is nothing to pick.
    let mut wheel = Wheel::open(model());
    wheel.point(Hit::Slot(0));
    let effects = wheel.give(Input::LetGo);
    assert!(effects.contains(&Effect::Close(Close::Released)));
    assert_eq!(runs(&effects), None);
}

#[test]
fn a_note_closes_by_its_timer() {
    let mut wheel = Wheel::open(model());
    let mut noted = model();
    noted.sets.clear();
    noted.note = Some(Note {
        text: "Done".to_owned(),
    });
    let effects = wheel.give(Input::Model(noted));
    assert!(effects.contains(&Effect::Announce("Done".to_owned())));
    assert!(effects.contains(&Effect::StartTimer(TimerId::Note, NOTE_MS)));
}

#[test]
fn ctrl_z_undoes_from_an_open_wheel_only() {
    let mut wheel = Wheel::open(model());
    assert_eq!(wheel.give(Input::Undo), [Effect::Undo]);
    assert_eq!(View::default().handle(Input::Undo, Instant::now()), []);
}

#[test]
fn scrolling_turns_the_sets() {
    let mut wheel = Wheel::open(model());
    wheel.give(Input::Scroll(120.0));
    assert_eq!(wheel.view.state.set, 1);
    wheel.give(Input::Scroll(-120.0));
    assert_eq!(wheel.view.state.set, 0);
}

#[test]
fn typing_searches() {
    let mut wheel = Wheel::open(model());
    let effects = wheel.give(Input::Typed {
        char: 's',
        repeat: false,
    });
    assert_eq!(wheel.view.state.query, "s");
    assert!(effects.contains(&Effect::StopTimer(TimerId::Idle)));
}

#[test]
fn escape_closes_from_every_level() {
    for level in 0..3 {
        let mut wheel = Wheel::open(model());
        if level == 1 {
            wheel.point(Hit::Slot(0));
            wheel.give(Input::Timer(TimerId::Dwell));
            assert_eq!(wheel.view.state.ring, Some(0));
        }
        if level == 2 {
            wheel.key(Key::Char('s'));
        }
        let effects = wheel.key(Key::Escape);
        assert!(effects.contains(&Effect::Hush));
        assert!(effects.contains(&CLOSE));
    }
}

#[test]
fn escape_closes_a_wheel_without_the_keyboard_and_focus_is_followed() {
    let mut wheel = Wheel::open(model());
    assert_eq!(
        wheel.give(Input::Focus(false)),
        [Effect::Draw, Effect::Blur, Effect::WatchEscape(true)]
    );
    assert_eq!(
        wheel.give(Input::Escape),
        [Effect::Hush, Effect::Close(Close::Escape)]
    );
}

#[test]
fn a_dropped_file_waits_for_a_pick_and_then_no_longer() {
    // Only a wheel of converter pages waits for a pick after a drop in the middle.
    let mut pages = model();
    for (set, id) in pages.sets.iter_mut().zip(["convert", "more"]) {
        id.clone_into(&mut set.id);
    }
    let mut wheel = Wheel::open(pages);
    let (x, y) = wheel.place(Hit::Hub);
    let effects = wheel.give(Input::Dropped { x, y });
    assert!(effects.contains(&Effect::DropKept(1)));
    assert!(wheel.view.waits_for_a_pick());
    assert!(effects.contains(&Effect::StartTimer(TimerId::Idle, IDLE_MS)));
    let effects = wheel.give(Input::Timer(TimerId::Idle));
    assert!(effects.contains(&Effect::Close(Close::Session {
        session: 1,
        idle: true,
    })));
}
