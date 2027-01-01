//! The states both painters are pictured in: the portable one here, and next to Direct2D in the
//! Windows app's tests.

use whirl_core::config::{Action, Body, Child, Slot};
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

/// The second level of `slot`, or the third with its lower ring, in a wheel whose every slot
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

/// A wheel of the user's own with these slots.
fn own(slots: Vec<Slot>, events: &[Event]) -> State {
    let mut config = defaults();
    config.sets.truncate(1);
    config.sets[0].slots = slots;
    let session = config_session(&config, Context::Everyday, 1, Mode::Hotkey);
    after(session.model, events)
}

fn runs() -> Option<Action> {
    Some(Action::Snip)
}

fn child(id: usize, label: &str) -> Child {
    Child {
        id: format!("c{id}"),
        label: label.to_owned(),
        icon: "Folder".to_owned(),
        action: runs(),
        items: Vec::new(),
    }
}

fn slot(id: usize, label: &str, body: Body) -> Slot {
    Slot {
        id: format!("s{id}"),
        label: label.to_owned(),
        icon: "Sparkles".to_owned(),
        body,
    }
}

const LONG: [&str; 10] = [
    "Calculator",
    "WWWWWWWWWW",
    "Sound only",
    "Downloads",
    "日本語のラベル",
    "Ab cd efgh",
    "Screenshot",
    "Настройки",
    "Clipboard",
    "Terminal 2",
];

/// Every count of items that matters, a full submenu, the third level on four sides, and long
/// labels at ten places.
fn sized() -> Vec<(String, State)> {
    let items = |n: usize| {
        (0..n)
            .map(|i| {
                let label = format!("Item {}", i + 1);
                slot(i, &label, Body::Action(Action::Snip))
            })
            .collect::<Vec<_>>()
    };
    let mut all: Vec<(String, State)> = [1, 2, 3, 5, 7, 8, 9, 10]
        .map(|n| (format!("items-{n:02}"), own(items(n), &[])))
        .into();
    let long = (0..10).map(|i| slot(i, LONG[i], Body::Action(Action::Snip)));
    all.push(("long-labels-10".to_owned(), own(long.collect(), &[])));
    let opened = |at: usize| vec![Event::Hover(Hit::Slot(at)), Event::Dwell(at)];
    let ten = (0..10).map(|i| child(i, LONG[i])).collect();
    let mut with = items(8);
    with[0].body = Body::Ring(ten);
    all.push(("submenu-10".to_owned(), own(with, &opened(0))));
    for (side, at) in [("top", 0), ("right", 2), ("bottom", 4), ("left", 6)] {
        for n in [1, 3, 5] {
            let mut parent = child(1, "Parent");
            parent.action = None;
            parent.items = ["Original", "192 kbps", "1080p", "Calculator", "Sound only"]
                .into_iter()
                .take(n)
                .enumerate()
                .map(|(i, label)| child(i, label))
                .collect();
            let mut with = items(8);
            with[at].body = Body::Ring(vec![child(0, "First"), parent, child(2, "Last")]);
            let mut events = opened(at);
            events.push(Event::DwellChild(1));
            all.push((format!("own-third-{side}-{n}"), own(with, &events)));
        }
    }
    all
}

/// The converter's own pages for a video, a picture and a PDF.
fn converter_wheels() -> Vec<(String, State)> {
    let mut all = Vec::new();
    for ext in ["mp4", "jpg", "pdf"] {
        let menu = whirl_convert::menu(&[ext], 1);
        all.push((format!("converter-{ext}"), converting(&menu, &[])));
        let turn = Event::Key {
            key: Key::PageDown,
            repeat: false,
        };
        all.push((format!("converter-{ext}-next"), converting(&menu, &[turn])));
    }
    all
}

/// The states with shades and with the third level, which the contrast theme is compared on too.
pub fn ringed_states() -> Vec<(String, State)> {
    let shades = [
        ("shades-slot-top", 0, false),
        ("shades-slot-right", 2, false),
        ("third-top", 0, true),
        ("third-right", 2, true),
        ("third-bottom", 4, true),
        ("third-left", 6, true),
    ]
    .map(|(name, slot, third)| (name.to_owned(), shaded(slot, third)));
    shades.into_iter().chain(sized()).collect()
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
pub fn pictured() -> Vec<(String, State, &'static [u32])> {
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
            text: "Moved 3 files to the Recycle Bin. You can bring them back from there."
                .to_owned(),
        });
    }
    let upscale = upscale_menu();
    let amounts = ringed.to_vec();
    let models = [&amounts[..], &[Event::DwellChild(1)]].concat();
    let grey = [&amounts[..], &[Event::Hover(Hit::Child(2))]].concat();
    let small: &[u32] = &[520, 780];
    let large: &[u32] = &[780];
    let one: &[u32] = &[520];
    let all: Vec<(&'static str, State, &'static [u32])> = vec![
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
    let mut all: Vec<(String, State, &'static [u32])> = all
        .into_iter()
        .map(|(name, state, sizes)| (name.to_owned(), state, sizes))
        .collect();
    all.extend(pages.map(|(name, title, labels)| (name.to_owned(), page(title, labels), large)));
    all.extend(converter_wheels().into_iter().map(|(n, s)| (n, s, large)));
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
    all.push(("labels-mp4-pointed".to_owned(), pointed, large));
    all
}
