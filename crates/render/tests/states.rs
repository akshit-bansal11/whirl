//! The states both painters are pictured in: the portable one here, and next to Direct2D in the
//! Windows app's tests.

use whirl_core::convert::Menu;
use whirl_core::defaults::defaults;
use whirl_core::geometry::Hit;
use whirl_core::view::{Context, Mode, Note, WheelModel, config_session, convert_session};
use whirl_core::wheel_state::{Event, Key, State, step};

fn after(model: WheelModel, events: &[Event]) -> State {
    let mut state = step(State::default(), Event::Model(model)).0;
    for event in events {
        state = step(state, event.clone()).0;
    }
    state
}

/// The everyday wheel after `keys`.
pub fn wheel(keys: &[Key]) -> State {
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let events: Vec<_> = keys
        .iter()
        .map(|&key| Event::Key { key, repeat: false })
        .collect();
    after(model, &events)
}

fn converting(menu: &str, events: &[Event]) -> State {
    let menu: Menu = serde_json::from_str(menu).expect("menu");
    after(
        convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey).model,
        events,
    )
}

/// The wheel three levels deep.
const THREE_LEVELS: &str = r#"{"pages":[{"title":"Formats","items":[
    {"id":"up","label":"Upscale","icon":"Image","choose":true,"options":[
        {"id":"2x","label":"2x","options":[{"id":"2x:a","label":"Photo"}]},
        {"id":"4x","label":"4x","note":"8000 x 6000 px","options":[
            {"id":"4x:a","label":"Photo"},
            {"id":"4x:b","label":"Anime"},
            {"id":"4x:c","label":"Sharp","off":"Needs 8 GB"}]},
        {"id":"8x","label":"8x","off":"Too large"}]},
    {"id":"png","label":"PNG","icon":"Image"},
    {"id":"crop","label":"Crop","icon":"Image","off":"One file only"}]}]}"#;

fn upscale_menu() -> String {
    let amount = |amount: &str, size: &str, off: Option<&str>| {
        let models = ["Photo", "Drawings", "Fast", "Fidelity"]
            .map(|name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}));
        serde_json::json!({
            "id": amount, "label": amount, "note": size, "off": off, "options": models
        })
    };
    let too_large = Some("Too large: at most 268 MP");
    serde_json::json!({"pages": [{"title": "Tools", "items": [{
        "id": "upscale", "label": "Upscale", "icon": "Sparkles", "choose": true,
        "options": [
            amount("2x", "8000 x 6000", None),
            amount("4x", "16000 x 12000", None),
            amount("8x", "32000 x 24000", too_large),
            amount("16x", "64000 x 48000", too_large),
        ]
    }]}]})
    .to_string()
}

/// The second level of `slot`, or the third with its thin ring, in a wheel whose every slot
/// holds six amounts of four models.
pub fn shaded(slot: usize, third: bool) -> State {
    let amounts = ["1x", "2x", "3x", "4x", "6x", "8x"].map(|amount| {
        let models = ["Photo", "Drawings", "Fast", "Fidelity"]
            .map(|name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}));
        serde_json::json!({"id": amount, "label": amount, "options": models})
    });
    let entries: Vec<_> = (0..8)
        .map(|i| {
            serde_json::json!({
                "id": format!("up{i}"), "label": "Upscale", "icon": "Sparkles",
                "choose": true, "options": amounts.clone()
            })
        })
        .collect();
    let menu = serde_json::json!({"pages": [{"title": "Tools", "items": entries}]}).to_string();
    let open = [
        Event::Hover(Hit::Slot(slot)),
        Event::Dwell(slot),
        Event::DwellChild(1),
    ];
    converting(&menu, &open[..if third { 3 } else { 2 }])
}

/// The states with shades and with the thin ring, which the contrast theme is compared on too.
pub fn ringed_states() -> Vec<(&'static str, State)> {
    [
        ("shades-slot-top", 0, false),
        ("shades-slot-right", 2, false),
        ("thin-top", 0, true),
        ("thin-right", 2, true),
        ("thin-bottom", 4, true),
        ("thin-left", 6, true),
    ]
    .into_iter()
    .map(|(name, slot, third)| (name, shaded(slot, third)))
    .collect()
}

/// A page of the converter with these labels, as the converter has them.
fn page(title: &str, labels: &[&str]) -> State {
    let items: Vec<_> = labels
        .iter()
        .map(|label| serde_json::json!({"id": label, "label": label, "icon": "Image"}))
        .collect();
    let menu = serde_json::json!({"pages": [{"title": title, "items": items}]});
    converting(&menu.to_string(), &[])
}

/// Name, state and the sides it is pictured at.
pub fn pictured() -> Vec<(&'static str, State, &'static [u32])> {
    let ringed = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
    let third = [&ringed[..], &[Event::DwellChild(1)]].concat();
    let off = [&third[..], &[Event::Hover(Hit::Child(3))]].concat();
    let mut loading = converting(THREE_LEVELS, &[]);
    if let Some(model) = loading.model.as_mut() {
        model.sets.clear();
        model.loading = Some("Asking the site...".to_owned());
    }
    let mut note = wheel(&[]);
    if let Some(model) = note.model.as_mut() {
        model.note = Some(Note {
            text: "Moved 3 files to the Recycle Bin. You can bring them back with Undo.".to_owned(),
            undo: true,
        });
    }
    let upscale = upscale_menu();
    let amounts = ringed.to_vec();
    let models = [&amounts[..], &[Event::DwellChild(1)]].concat();
    let grey = [&amounts[..], &[Event::Hover(Hit::Child(2))]].concat();
    let small: &[u32] = &[520, 780];
    let large: &[u32] = &[780];
    let one: &[u32] = &[520];
    let mut all: Vec<(&'static str, State, &'static [u32])> = vec![
        ("wheel-full", wheel(&[]), one),
        ("ring", wheel(&[Key::Right, Key::Up]), one),
        ("second-level", converting(THREE_LEVELS, &ringed), small),
        ("third-level", converting(THREE_LEVELS, &third), small),
        ("unavailable", converting(THREE_LEVELS, &off), small),
        ("loading", loading, small),
        ("note", note, large),
        (
            "upscale-1-entry",
            converting(&upscale, &[Event::Hover(Hit::Slot(0))]),
            large,
        ),
        ("upscale-2-amounts", converting(&upscale, &amounts), large),
        ("upscale-3-models", converting(&upscale, &models), large),
        ("upscale-4-too-large", converting(&upscale, &grey), large),
        (
            "upscale-5-progress",
            converting(&upscale, &[Event::Progress(0.42)]),
            large,
        ),
    ];
    let pages: [(&str, &str, &[&str]); 3] = [
        (
            "labels-mp4-convert-2",
            "Convert 2",
            &["AVI", "WEBP", "Sound as it is", "Pictures", "Subtitles"],
        ),
        (
            "labels-mp3-edit",
            "Edit",
            &["Compress", "Mono", "Even loudness", "Speed"],
        ),
        (
            "labels-pdf-edit",
            "Edit",
            &[
                "Split pages",
                "Compress",
                "Rotate",
                "Keep pages",
                "Remove info",
                "Greyscale",
                "Pages a sheet",
            ],
        ),
    ];
    all.extend(pages.map(|(name, title, labels)| (name, page(title, labels), large)));
    all.extend(
        ringed_states()
            .into_iter()
            .map(|(name, state)| (name, state, large)),
    );
    // The middle shows the whole name of what is pointed at.
    let mut pointed = page(
        "Convert 2",
        &["AVI", "WEBP", "Sound as it is", "Pictures", "Subtitles"],
    );
    pointed = step(pointed, Event::Hover(Hit::Slot(2))).0;
    all.push(("labels-mp4-pointed", pointed, large));
    all
}
