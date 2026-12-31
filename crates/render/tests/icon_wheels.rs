//! The wheels whose icons the program chooses, with every ring open, for a person to look at.

use std::path::PathBuf;

use whirl_core::convert::Menu;
use whirl_core::defaults::{System, for_system};
use whirl_core::geometry::Hit;
use whirl_core::links;
use whirl_core::view::{Context, Mode, WheelModel, config_session, convert_session};
use whirl_core::wheel_state::{Event, Key, State, step};
use whirl_render::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use whirl_render::{Colours, Frame, Renderer, Surface};

fn save(renderer: &mut Renderer, state: &State, name: &str) {
    let mut surface = Surface::new(780).expect("surface");
    renderer.draw(&mut surface, state, Frame::default(), &Colours::slate());
    let mut under = Pixmap::new(780, 780).expect("picture");
    under.fill(Color::from_rgba8(128, 128, 128, 255));
    let over = surface.pixmap().expect("pixels").as_ref();
    let how = PixmapPaint::default();
    under.draw_pixmap(0, 0, over, &how, Transform::identity(), None);
    let out =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures-portable/icons");
    std::fs::create_dir_all(&out).expect("folder");
    under
        .save_png(out.join(format!("{name}.png")))
        .expect("png");
}

/// Every page, and every ring of every page.
fn all(renderer: &mut Renderer, model: &WheelModel, name: &str) {
    for (page, set) in model.sets.iter().enumerate() {
        let mut state = step(State::default(), Event::Model(model.clone())).0;
        for _ in 0..page {
            let turn = Event::Key {
                key: Key::PageDown,
                repeat: false,
            };
            state = step(state, turn).0;
        }
        save(renderer, &state, &format!("{name}-{page}"));
        for (slot, item) in set.slots.iter().enumerate() {
            let mut open = step(state.clone(), Event::Hover(Hit::Slot(slot))).0;
            open = step(open, Event::Dwell(slot)).0;
            if open.ring.is_some() {
                save(renderer, &open, &format!("{name}-{page}-ring{slot}"));
                // The turns, which only their icons tell apart.
                let kids = item.as_ref().and_then(|s| s.children.as_ref());
                for (kid, child) in kids.into_iter().flatten().enumerate() {
                    if child.label == "Rotate" {
                        let turns = step(open.clone(), Event::DwellChild(kid)).0;
                        save(renderer, &turns, &format!("{name}-{page}-rotate"));
                    }
                }
            }
        }
    }
}

#[test]
fn the_wheels_of_files_and_links() {
    let mut renderer = Renderer::new();
    for ext in ["jpg", "mp4", "mp3", "pdf", "docx"] {
        let menu: Menu = serde_json::from_str(&whirl_convert::menu(&[ext], 1)).expect("menu");
        let model = convert_session(&menu, format!("a.{ext}"), 1, Mode::Hotkey).model;
        all(&mut renderer, &model, ext);
    }
    let listing = links::parse_listing(
        r#"{"title":"A video","duration":100,"formats":[
            {"format_id":"v","vcodec":"avc1","acodec":"none","ext":"mp4","height":1080,"protocol":"https"},
            {"format_id":"w","vcodec":"vp9","acodec":"none","ext":"webm","height":720,"protocol":"https"},
            {"format_id":"a","vcodec":"none","acodec":"mp4a","ext":"m4a","abr":128,"protocol":"https"}],
            "subtitles":{"en":[{"ext":"vtt"}]}}"#,
    )
    .expect("listing");
    let menu = links::menu(&listing, "en").0;
    let model = convert_session(&menu, "A video".into(), 1, Mode::Hotkey).model;
    all(&mut renderer, &model, "link");
}

#[test]
fn the_wheels_of_the_three_systems() {
    let mut renderer = Renderer::new();
    for (name, system) in [
        ("windows", System::Windows),
        ("mac", System::Mac),
        ("linux", System::Linux),
    ] {
        let config = for_system(system);
        let everyday = config_session(&config, Context::Everyday, 1, Mode::Hotkey).model;
        all(&mut renderer, &everyday, name);
        let text = config_session(&config, Context::Text, 1, Mode::Hotkey).model;
        all(&mut renderer, &text, &format!("{name}-text"));
    }
}
