use super::*;
use crate::wheel::{converting, fake};
use whirl_core::geometry::Hit;
use whirl_core::view::ItemRef;
use whirl_core::wheel_state::hit_at;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

/// The everyday wheel, as the window thread holds it. There is no window.
fn open() -> AppState {
    let app = fake::app();
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
    let model = wheel::sample(&app);
    let _ = with(|ui| ui.view.handle(Input::Model(model), Instant::now()));
    app
}

fn hold() -> ItemRef {
    let item = ItemRef {
        set: "everyday".to_owned(),
        slot: 6,
        child: Some(1),
        sub: None,
    };
    let _ = with(|ui| {
        ui.view.state.holding = Some(item.clone());
        ui.view.hold = ui.view.model_session().zip(Some(item.clone()));
    });
    item
}

fn holding() -> bool {
    with(|ui| ui.view.state.holding.is_some()) == Some(true)
}

fn send(msg: u32, wparam: usize, lparam: isize) -> Option<LRESULT> {
    message(0, msg, WPARAM(wparam), LPARAM(lparam))
}

#[test]
fn quit_during_a_conversion_says_finishing_up() {
    let app = fake::app();
    init(&app).expect("window");
    converting::arm_job(&app);
    let theirs = app.clone();
    std::thread::spawn(move || theirs.post(converting::quit))
        .join()
        .expect("posted");
    let said = || {
        with(|ui| {
            let note = ui.view.state.model.as_ref().and_then(|m| m.note.as_ref());
            note.is_some_and(|n| n.text == "Finishing up")
        }) == Some(true)
    };
    let end = Instant::now() + std::time::Duration::from_secs(2);
    let mut message = MSG::default();
    while !said() && Instant::now() < end {
        // SAFETY: `message` outlives each call.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
    converting::disarm_job(&app);
    assert!(said());
}

/// Puts the pointer on the middle of the first place that is `hit`.
fn point_at(hit: Hit) {
    let found = with(|ui| {
        [118.0, 215.0]
            .into_iter()
            .flat_map(|r| (0..360).map(move |a| whirl_core::geometry::pt(r, f64::from(a))))
            .map(|(x, y)| (x as f32, y as f32))
            .filter(|&(x, y)| hit_at(&ui.view.state, x, y) == hit)
            .nth(10)
    })
    .flatten();
    let (x, y) = found.expect("a place");
    pointer(x, y);
}

#[test]
fn pointing_opens_the_third_level_and_the_right_button_leaves_it() {
    let app = open();
    assert!(converting::loading(&app, 1, "Asking").is_some());
    assert!(converting::loaded(&app, 1, &fake::three_levels()));
    let levels = || with(|ui| (ui.view.state.ring, ui.view.state.sub)).expect("state");
    point_at(Hit::Slot(0));
    tick(DWELL);
    assert_eq!(levels(), (Some(0), None));
    point_at(Hit::Child(1));
    tick(DWELL);
    assert_eq!(levels(), (Some(0), Some(1)));
    send(WM_RBUTTONDOWN, 0, 0);
    assert_eq!(levels(), (Some(0), None));
    close();
}

#[test]
fn a_loading_wheel_waits_through_a_drop_until_escape() {
    let app = open();
    let cancel = converting::loading(&app, 1, "Asking the site...").expect("loading");
    let _ = with(|ui| {
        ui.bounds = Some(Bounds {
            x: 0,
            y: 0,
            size: 520,
        });
    });
    dropped(260.0, 100.0);
    let state = || {
        with(|ui| {
            (
                ui.view.state.dropped,
                ui.view.waits_for_a_pick(),
                ui.view.session,
            )
        })
        .expect("state")
    };
    assert!(fake::is_open(&app));
    // No idle timer while there is nothing to pick.
    let (let_go, waits, seen) = state();
    assert!(let_go && !waits);
    assert!(converting::loaded(&app, 1, &fake::three_levels()));
    let (let_go, waits, after) = state();
    assert!(let_go && waits);
    assert_eq!(after, seen, "the same showing: no new fade");

    let again = converting::loading(&app, 1, "Asking").expect("loading");
    send(WM_KEYDOWN, usize::from(VK_ESCAPE.0), 0);
    assert!(!fake::is_open(&app));
    assert!(again.load(Ordering::SeqCst));
    // The first load ended with its entries.
    assert!(!cancel.load(Ordering::SeqCst));
    close();
}

#[test]
fn a_move_not_yet_heard_of_counts_when_the_shortcut_is_let_go() {
    let _app = open();
    // A point of the wheel over the second slot.
    let (px, py) = with(|ui| {
        (0..520)
            .step_by(10)
            .flat_map(|x| (0..520).step_by(10).map(move |y| (x, y)))
            .find(|&(x, y)| hit_at(&ui.view.state, x as f32, y as f32) == Hit::Slot(1))
    })
    .flatten()
    .expect("slot");
    let _ = with(|ui| {
        ui.bounds = Some(Bounds {
            x: 1000 - px,
            y: 1000 - py,
            size: SIZE as u32,
        });
        ui.view.mouse = Some((1000, 1000));
        ui.view.state.on = Some(3);
    });
    // It rests: a choice by keys stays.
    catch_up((1000, 1000));
    assert_eq!(with(|ui| ui.view.state.on), Some(Some(3)));
    let _ = with(|ui| ui.view.mouse = Some((0, 0)));
    catch_up((1000, 1000));
    assert_eq!(with(|ui| ui.view.state.on), Some(Some(1)));
}

#[test]
fn a_finger_may_hold() {
    assert_eq!(send(0x02CC, 0, 0), Some(LRESULT(1)));
}

#[test]
fn a_release_with_alt_down_ends_a_hold() {
    open();
    hold();
    let answer = send(WM_SYSKEYUP, usize::from(VK_RETURN.0), 0);
    assert_eq!(answer, Some(LRESULT(0)));
    assert!(!holding());
}

#[test]
fn a_fade_is_seen_at_once_and_ends_by_the_clock() {
    assert!(opacity(0.0) >= 150);
    assert_eq!(opacity(1.0), 255);
    let _app = open();
    let _ = with(|ui| {
        let painter = Painter::new().expect("painter");
        ui.surface = Some(painter.surface(520).expect("surface"));
        ui.painter = Some(painter);
        ui.bounds = Some(Bounds {
            x: 0,
            y: 0,
            size: 520,
        });
        ui.view.entered = Instant::now().checked_sub(std::time::Duration::from_secs(1));
    });
    // Any message but the fade's own timer.
    let _ = send(WM_MOUSEMOVE, 0, 0);
    assert_eq!(with(|ui| ui.view.entered.is_none()), Some(true));
}

#[test]
fn closing_stops_the_escape_watch() {
    let _app = open();
    let _ = with(|ui| {
        ui.bounds = Some(Bounds {
            x: 0,
            y: 0,
            size: 520,
        });
    });
    watch_escape(false);
    assert_eq!(with(|ui| ui.watch.is_some()), Some(true));
    watch_escape(true);
    assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
    watch_escape(false);
    close();
    assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
    // Nothing on screen, nothing watched.
    watch_escape(false);
    assert_eq!(with(|ui| ui.watch.is_none()), Some(true));
}

#[test]
fn closing_in_mid_movement_stops_the_clock() {
    let _app = open();
    let _ = with(|ui| ui.clock = Some(Clock::start(screen_refreshed, || true)));
    close();
    assert_eq!(with(|ui| ui.clock.is_none()), Some(true));
}

#[test]
fn a_wheel_that_cannot_be_drawn_closes() {
    let app = open();
    let _ = with(|ui| {
        let painter = Painter::new().expect("painter");
        ui.surface = Some(painter.surface(520).expect("surface"));
        ui.painter = Some(painter);
        ui.bounds = Some(Bounds {
            x: 0,
            y: 0,
            size: 520,
        });
    });
    let painted = || with(|ui| ui.painted).flatten();
    window::FAILS.set(2);
    let _ = with(Ui::draw);
    assert_eq!(painted(), None);
    app.run_queued();
    assert!(!fake::is_open(&app));

    // One failure is mended by a new surface. The wheel is drawn anew for it: the close above
    // empties it only if some other test has made the window by now.
    let _app = open();
    let _ = with(|ui| {
        let painter = ui.painter.take().expect("painter");
        ui.surface = Some(painter.surface(520).expect("surface"));
        ui.painter = Some(painter);
        ui.bounds = Some(Bounds {
            x: 0,
            y: 0,
            size: 520,
        });
    });
    window::FAILS.set(1);
    let _ = with(Ui::draw);
    assert!(painted().is_some());
}

#[test]
fn a_move_to_the_same_place_highlights_nothing() {
    open();
    let _ = with(|ui| {
        ui.bounds = Some(Bounds {
            x: 100,
            y: 100,
            size: 520,
        });
        ui.view.mouse = Some((360, 188));
    });
    let highlighted = || with(|ui| ui.view.state.on).flatten();
    // The first slot, 172 above the centre.
    send(WM_MOUSEMOVE, 0, 260 | (88 << 16));
    assert_eq!(highlighted(), None);
    send(WM_MOUSEMOVE, 0, 260 | (90 << 16));
    assert_eq!(highlighted(), Some(0));
}

#[test]
fn a_hold_timer_with_nothing_down_cancels() {
    open();
    hold();
    tick(HOLD);
    assert!(!holding());
}
