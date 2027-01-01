//! The pictures of the looks, the same as the Windows app draws, to be seen side by side.

use std::path::PathBuf;
use std::time::Instant;

use whirl_core::config::{IconWeight, Look};
use whirl_core::defaults::defaults;
use whirl_core::geometry::Hit;
use whirl_core::view::{Context, Mode, config_session, convert_session};
use whirl_core::wheel_state::{Event, State, step};
use whirl_render::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use whirl_render::{Colours, Frame, Renderer, Surface, font_families};

fn out() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures-portable");
    std::fs::create_dir_all(&dir).expect("folder");
    dir
}

fn full_wheel(events: &[Event]) -> State {
    let names = [
        "Screenshot",
        "Terminal",
        "Sound as it is",
        "Go",
        "Calculator",
        "Downloads folder",
        "Pneumonoultramicroscopic",
        "Music",
        "Clipboard",
        "Lock",
    ];
    let entry = |id: String, name: &str, options: Vec<serde_json::Value>| {
        serde_json::json!({
            "id": id, "label": name, "icon": "lib:search",
            "choose": !options.is_empty(), "options": options
        })
    };
    let entries: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let kids = names
                .iter()
                .enumerate()
                .map(|(j, name)| {
                    let third = names[..5]
                        .iter()
                        .enumerate()
                        .map(|(k, name)| entry(format!("{i}-{j}-{k}"), name, Vec::new()))
                        .collect();
                    entry(format!("{i}-{j}"), name, third)
                })
                .collect();
            entry(format!("{i}"), name, kids)
        })
        .collect();
    let menu = serde_json::json!({"pages": [{"title": "Tools", "items": entries}]});
    let menu: whirl_core::convert::Menu = serde_json::from_value(menu).expect("menu");
    let model = convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
    let mut state = step(State::default(), Event::Model(model.model)).0;
    for event in events {
        state = step(state, event.clone()).0;
    }
    state
}

fn three_items() -> State {
    let mut config = defaults();
    config.sets[0].slots.truncate(3);
    let model = config_session(&config, Context::Everyday, 1, Mode::Hotkey).model;
    step(State::default(), Event::Model(model)).0
}

fn render(renderer: &mut Renderer, state: &State, size: u32) -> Surface {
    let mut surface = Surface::new(size).expect("surface");
    renderer.draw(&mut surface, state, Frame::default(), &Colours::slate());
    surface
}

/// Over white, as the Windows pictures are seen.
fn save(name: &str, surface: &Surface) {
    let mut under = Pixmap::new(surface.size(), surface.size()).expect("picture");
    under.fill(Color::WHITE);
    let over = surface.pixmap().expect("pixels").as_ref();
    let how = PixmapPaint::default();
    under.draw_pixmap(0, 0, over, &how, Transform::identity(), None);
    under
        .save_png(out().join(format!("{name}.png")))
        .expect("png");
}

/// The first of `names` that is installed, else the first: a gone font draws as the usual one.
fn installed<'a>(names: &[&'a str]) -> &'a str {
    let all = font_families();
    let found = names.iter().find(|&&name| all.iter().any(|f| f == name));
    found.copied().unwrap_or(names[0])
}

#[test]
fn the_looks_are_drawn() {
    assert!(!font_families().is_empty());
    let look = |font: &str, font_size, wheel_size, icon_size| Look {
        font: font.to_owned(),
        font_size,
        wheel_size,
        icon_size,
        ..Look::default()
    };
    let weighed = |icon_weight| Look {
        icon_weight,
        ..Look::default()
    };
    let arial = installed(&["Arial", "Liberation Sans", "DejaVu Serif"]);
    let wide = installed(&["Verdana", "DejaVu Sans"]);
    let second = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
    let third = [&second[..], &[Event::DwellChild(1)]].concat();
    for (name, look) in [
        ("smallest", look("", 80, 80, 75)),
        ("default", Look::default()),
        ("largest", look("", 140, 150, 150)),
        ("arial", look(arial, 100, 100, 100)),
        ("wide", look(wide, 140, 100, 100)),
        ("thin", weighed(IconWeight::Thin)),
        ("bold", weighed(IconWeight::Bold)),
    ] {
        let mut renderer = Renderer::new();
        renderer.set_look(&look);
        let size = 520 * u32::from(look.wheel_size) / 100;
        for (kind, state) in [
            ("3", three_items()),
            ("10", full_wheel(&[])),
            ("third", full_wheel(&third)),
        ] {
            let surface = render(&mut renderer, &state, size);
            save(&format!("look-{name}-{kind}"), &surface);
        }
    }
}

#[test]
fn a_font_that_is_gone_draws_as_whirls_own() {
    let state = full_wheel(&[]);
    let mut renderer = Renderer::new();
    let own = render(&mut renderer, &state, 520);
    renderer.set_look(&Look {
        font: "No Such Family 1234".to_owned(),
        ..Look::default()
    });
    let gone = render(&mut renderer, &state, 520);
    let bytes = |surface: &Surface| surface.pixmap().expect("pixels").data().to_vec();
    assert_eq!(bytes(&own), bytes(&gone));
}

#[test]
fn the_preview_is_as_large_as_the_wheel_size_says() {
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let mut renderer = Renderer::new();
    for (wheel_size, side) in [(80, 240), (100, 300), (150, 450)] {
        let look = Look {
            wheel_size,
            ..Look::default()
        };
        let picture = renderer
            .look_preview(model.clone(), &look, 300, &Colours::slate())
            .expect("preview");
        assert_eq!(picture.size(), side);
    }
}

/// The largest look against the usual one on the same number of pixels.
#[test]
fn the_largest_look_costs_little_more_than_the_usual_one() {
    let state = full_wheel(&[Event::Hover(Hit::Slot(0)), Event::Dwell(0)]);
    // Kept beside the pictures: what a passing test prints is not shown.
    let mut said = String::new();
    let mut frame = |name: &str, look: Look, size: u32| {
        let mut renderer = Renderer::new();
        renderer.set_look(&look);
        let mut draw = || {
            let start = Instant::now();
            render(&mut renderer, &state, size);
            start.elapsed().as_secs_f64() * 1000.0
        };
        let first = draw();
        let mut took: Vec<f64> = (0..21).map(|_| draw()).collect();
        took.sort_by(f64::total_cmp);
        let median = took[took.len() / 2];
        let held = renderer.held_bytes();
        said += &format!(
            "{name} at {size}: first {first:.2} ms, frame {median:.2} ms, held {held} bytes, \
             pixels {} bytes\n",
            size * size * 4
        );
        median
    };
    let usual = frame("usual", Look::default(), 780);
    let large = Look {
        font_size: 140,
        wheel_size: 150,
        icon_size: 150,
        ..Look::default()
    };
    let largest = frame("largest", large, 780);
    frame("usual", Look::default(), 520);
    std::fs::write(out().join("look-speed.txt"), said).expect("file");
    assert!(largest < usual * 2.0, "{largest} against {usual}");
}
