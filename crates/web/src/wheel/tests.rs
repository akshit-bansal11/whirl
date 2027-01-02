use std::time::{Duration, Instant};

use serde_json::{Value, json};
use whirl_app::look::Colours;
use whirl_core::config::Look;
use whirl_core::defaults::defaults;
use whirl_core::view::{Context, Mode, config_session};
use whirl_render::Renderer;

use super::{Kind, Wheel};

const MONO: &[u8] = include_bytes!("../../../../site/fonts/CascadiaMono.ttf");
const UI: &[u8] = include_bytes!("../../../../site/fonts/selawk.ttf");
const SIDE: u32 = 520;

fn wheel(kind: Kind, now: Instant) -> Wheel {
    Wheel::new(kind, MONO.to_vec(), UI.to_vec(), now)
}

/// The picture once everything has come to rest.
fn resting(wheel: &mut Wheel, now: &mut Instant) -> Vec<u8> {
    for _ in 0..100 {
        *now += Duration::from_millis(16);
        wheel.tick(*now);
        wheel.draw(SIDE, *now);
    }
    wheel.pixels.clone()
}

fn send(wheel: &mut Wheel, command: Value, now: Instant) -> bool {
    wheel.command(&command, now)
}

fn state(wheel: &mut Wheel) -> Value {
    serde_json::from_str(&wheel.state()).expect("state")
}

#[test]
fn the_picture_is_that_of_the_renderer() {
    let mut now = Instant::now();
    let web = resting(&mut wheel(Kind::Everyday, now), &mut now);
    let mut renderer = Renderer::with_font_data(MONO.to_vec(), UI.to_vec());
    let look: Look = defaults().look();
    renderer.set_look(&look);
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let native = renderer
        .preview(model, 0, None, SIDE, &Colours::slate())
        .expect("picture");
    let native: Vec<u8> = native
        .pixmap()
        .expect("pixels")
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    assert_eq!(web.len(), native.len());
    let differ = web.iter().zip(&native).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "bytes that differ");
}

#[test]
fn hovering_changes_the_picture_and_a_press_picks() {
    let mut now = Instant::now();
    let mut wheel = wheel(Kind::Everyday, now);
    let before = resting(&mut wheel, &mut now);
    // Snip, the fifth of eight slots: straight down.
    assert!(send(
        &mut wheel,
        json!({"t": "pointer", "x": 260, "y": 378}),
        now,
    ));
    assert_ne!(resting(&mut wheel, &mut now), before);
    assert_eq!(state(&mut wheel)["selected"]["label"], "Snip");
    send(&mut wheel, json!({"t": "press", "x": 260, "y": 378}), now);
    let picked = state(&mut wheel);
    assert_eq!(picked["pick"]["label"], "Snip");
    assert_eq!(picked["pick"]["id"], "snip");
    assert_eq!(picked["open"], false);
    assert!(resting(&mut wheel, &mut now).iter().all(|&b| b == 0));
}

#[test]
fn pages_rings_and_keys() {
    let mut now = Instant::now();
    let mut wheel = wheel(Kind::Everyday, now);
    assert!(send(&mut wheel, json!({"t": "page", "index": 1}), now));
    assert_eq!(state(&mut wheel)["page"], 1);
    assert!(send(&mut wheel, json!({"t": "page", "index": 0}), now));
    assert!(send(&mut wheel, json!({"t": "open", "index": 1}), now));
    assert_eq!(state(&mut wheel)["page"], 1);
    assert!(send(&mut wheel, json!({"t": "open", "index": 0}), now));
    assert!(!send(&mut wheel, json!({"t": "open", "index": 2}), now));
    // The first slot, straight up, is a ring: it opens under a pointer that rests on it.
    send(&mut wheel, json!({"t": "pointer", "x": 260, "y": 142}), now);
    now += Duration::from_secs(1);
    wheel.tick(now);
    assert_eq!(state(&mut wheel)["level"], 1);
    send(&mut wheel, json!({"t": "reset"}), now);
    send(&mut wheel, json!({"t": "key", "key": "ArrowRight"}), now);
    assert!(state(&mut wheel)["selected"].is_object());
}

#[test]
fn a_swipe_is_taken_only_on_the_wheel() {
    let now = Instant::now();
    let mut wheel = wheel(Kind::Everyday, now);
    let swipe = |x| json!({"t": "swipe", "x": x, "y": 260, "notches": 1.0});
    assert!(!send(&mut wheel, swipe(2), now));
    assert!(send(&mut wheel, swipe(260), now));
    assert_eq!(state(&mut wheel)["page"], 1);
}

#[test]
fn dropped_files_show_converter_items() {
    let now = Instant::now();
    let mut wheel = wheel(Kind::Files, now);
    assert_eq!(state(&mut wheel)["pages"], 0);
    let photo = json!({"t": "files", "files": [{"name": "Photo.JPEG", "size": 1}]});
    send(&mut wheel, photo, now);
    assert!(state(&mut wheel)["pages"].as_u64() > Some(0));
    send(&mut wheel, json!({"t": "key", "key": "ArrowRight"}), now);
    assert!(state(&mut wheel)["selected"].is_object());
}

/// `menus.json` is what the converter says on Windows. When this fails, the line it prints is the
/// new file.
#[cfg(windows)]
#[test]
fn the_kept_menus_are_the_converters() {
    use std::collections::BTreeMap;
    const KINDS: [&str; 4] = ["jpg", "mp4", "pdf", "png"];
    let mut real = BTreeMap::new();
    for set in 1..1u32 << KINDS.len() {
        let kinds: Vec<&str> = KINDS
            .iter()
            .enumerate()
            .filter(|(i, _)| set & (1 << i) != 0)
            .map(|(_, kind)| *kind)
            .collect();
        for many in [false, true] {
            if kinds.len() > 1 && !many {
                continue;
            }
            let count = if many { kinds.len().max(2) } else { 1 };
            let menu: Value =
                serde_json::from_str(&whirl_convert::menu(&kinds, count)).expect("menu");
            let star = if many { "*" } else { "" };
            real.insert(format!("{}{star}", kinds.join("+")), menu);
        }
    }
    let kept: BTreeMap<String, Value> = serde_json::from_str(super::MENUS).expect("menus.json");
    if kept != real {
        println!("MENUS={}", serde_json::to_string(&real).expect("json"));
        panic!("crates/web/src/menus.json is not what the converter says");
    }
}

#[test]
fn the_page_chooses_how_many_places() {
    let now = Instant::now();
    let mut wheel = wheel(Kind::Everyday, now);
    for places in [2, 10] {
        assert!(wheel.command(&json!({"t": "look", "places": places}), now));
        let items = wheel
            .view
            .state
            .model
            .as_ref()
            .map(|m| m.sets[0].slots.len());
        assert_eq!(items, Some(places));
    }
}
