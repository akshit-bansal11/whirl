use std::path::{Path, PathBuf};

use whirl_core::defaults::defaults;
use whirl_core::view::{Context, config_session};
use whirl_core::wheel_state::Key;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};

use whirl_core::config::{Action, Body, Slot};
use whirl_core::geometry::Hit;
use whirl_core::wheel_state::label_width;

use super::*;
use crate::motion::{Motion, View};

/// The everyday wheel after `keys`.
fn wheel(keys: &[Key]) -> State {
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let mut state = step(State::default(), Event::Model(model)).0;
    for &key in keys {
        state = step(state, Event::Key { key, repeat: false }).0;
    }
    state
}

fn render(painter: &mut Painter, state: &State, size: u32) -> Surface {
    let surface = painter.surface(size).expect("surface");
    painter
        .draw(&surface, state, Frame::default(), &Colours::slate())
        .expect("draw");
    surface
}

#[test]
fn draws_the_right_colours_at_each_scale() {
    let mut painter = Painter::new().expect("painter");
    let state = wheel(&[]);
    for size in [520u32, 780, 1040] {
        let surface = render(&mut painter, &state, size);
        let at = |x: f32, y: f32| {
            let k = size as f32 / 520.0;
            surface.pixel((x * k) as u32, (y * k) as u32)
        };
        assert_eq!(at(2.0, 2.0), [0; 4], "outside is clear at {size}");
        // Between the disc and the edge of the click area: all but clear.
        assert_eq!(at(260.0, 260.0 - 174.5)[3], 1, "gap at {size}");
        assert_eq!(at(260.0, 260.0 - 215.0), [0; 4], "no ring at {size}");
        assert_eq!(at(204.0, 260.0), [0x07, 0x06, 0x06, 255], "hub at {size}");
        let disc = at(260.0 + 100.0, 260.0 - 100.0);
        assert_eq!(disc[3], 255);
        assert!(disc[2].abs_diff(0x1d) <= 8, "disc {disc:?} at {size}");
        // The rim of the first slot, in its hue #f2b632.
        let rim = at(260.0, 260.0 - 171.0);
        assert!(
            rim[2] > 200 && rim[1] > 140 && rim[0] < 100,
            "rim {rim:?} at {size}"
        );
    }
}

#[test]
fn an_open_ring_is_drawn_and_takes_the_mouse() {
    let mut painter = Painter::new().expect("painter");
    let surface = render(&mut painter, &wheel(&[Key::Right, Key::Up]), 520);
    // The middle of the ring's gap and, far from the ring, the widened click area.
    assert_eq!(surface.pixel(260, 260 - 175)[3], 1);
    assert_eq!(surface.pixel(260, 260 + 220)[3], 1);
    assert_eq!(surface.pixel(2, 2), [0; 4]);
    assert_eq!(surface.pixel(260, 260 - 245)[3], 255);
}

#[test]
fn every_label_of_the_default_menu_fits_its_slot() {
    let mut painter = Painter::new().expect("painter");
    let cfg = defaults();
    let mut bad = Vec::new();
    let contexts = [Context::Everyday, Context::Text, Context::App("code.exe")];
    for context in contexts {
        let model = config_session(&cfg, context, 1, Mode::Hotkey).model;
        for set in 0..model.sets.len() {
            for ring in 0..model.sets[set].slots.len() {
                let mut state = step(State::default(), Event::Model(model.clone())).0;
                state.set = set;
                state.ring = Some(ring);
                let (slots, kids) = places(&state);
                let outer = kids.iter().map(|place| (place, true));
                for (place, outer) in slots.iter().flatten().map(|p| (p, false)).chain(outer) {
                    let layout = painter
                        .layout(&place.label, false, place.font, false, 1000.0)
                        .expect("layout");
                    let width = measure(&layout).expect("metrics").0;
                    let c = C as f32;
                    let fits = if outer {
                        // The place was chosen for this width.
                        width <= label_width(&place.label) as f32 * 0.6 * place.font + 1.0
                    } else {
                        [-0.5, 0.5].iter().all(|side| {
                            let (x, y) = (place.x + width * side, place.text_y);
                            let r = (x - c).hypot(y - c);
                            r > HUB as f32 && r < R as f32
                        })
                    };
                    if !fits {
                        bad.push(format!("{}: {width}", place.label));
                    }
                }
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}

#[test]
fn text_with_breaks_and_overrides_is_drawn_plain() {
    assert_eq!(
        plain("a\r\nb\u{2028}\u{2029}\u{202e}c\u{2066}"),
        "a  b   c "
    );
    let mut state = wheel(&[]);
    let model = state.model.as_mut().expect("model");
    let item = model.sets[0].slots[0].as_mut().expect("slot");
    item.label = "two\nlines".to_owned();
    render(&mut Painter::new().expect("painter"), &state, 520);
}

#[test]
fn every_icon_of_the_default_menu_is_in_the_table() {
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    for item in model.sets.iter().flat_map(|s| s.slots.iter().flatten()) {
        for item in std::iter::once(item).chain(item.children.iter().flatten()) {
            assert!(
                matches!(
                    whirl_core::icon_name::parse(&item.icon),
                    Some(whirl_core::icon_name::IconName::Library(_))
                ),
                "{}",
                item.icon
            );
        }
    }
}

fn imaging() -> IWICImagingFactory {
    // SAFETY: plain COM calls on this test's thread.
    unsafe {
        // Already done on a reused thread, which is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC")
    }
}

/// The premultiplied pixels of a 520 x 520 picture.
fn read(path: &Path) -> Vec<u8> {
    let mut pixels = vec![0; 520 * 520 * 4];
    // SAFETY: the buffer holds the whole picture.
    unsafe {
        let factory = imaging();
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .expect("decoder");
        let converter = factory.CreateFormatConverter().expect("converter");
        converter
            .Initialize(
                &decoder.GetFrame(0).expect("frame"),
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .expect("convert");
        converter
            .CopyPixels(std::ptr::null(), 520 * 4, &mut pixels)
            .expect("pixels");
    }
    pixels
}

/// Writes pictures next to each other, over mid grey.
fn write_row(path: &Path, pictures: &[&[u8]]) {
    let (width, height) = (520 * pictures.len() as u32, 520u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..520usize {
        for picture in pictures {
            for pixel in picture[y * 520 * 4..(y + 1) * 520 * 4].as_chunks::<4>().0 {
                let under = 255 - u16::from(pixel[3]);
                for &channel in &pixel[..3] {
                    pixels.push((u16::from(channel) + under * 128 / 255).min(255) as u8);
                }
                pixels.push(255);
            }
        }
    }
    write_png(path, width, height, &pixels);
}

fn write_png(path: &Path, width: u32, height: u32, pixels: &[u8]) {
    // SAFETY: the buffer holds `height` rows of `width` pixels.
    unsafe {
        let factory = imaging();
        let stream = factory.CreateStream().expect("stream");
        stream
            .InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)
            .expect("file");
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .expect("encoder");
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .expect("start");
        let (mut frame, mut options) = (None, None);
        encoder
            .CreateNewFrame(&mut frame, &mut options)
            .expect("frame");
        let frame = frame.expect("frame");
        frame.Initialize(options.as_ref()).expect("start frame");
        frame.SetSize(width, height).expect("size");
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format).expect("format");
        frame.WritePixels(height, width * 4, pixels).expect("write");
        frame.Commit().expect("end frame");
        encoder.Commit().expect("end");
    }
}

/// The test wheel three levels deep, after `events`.
fn three_levels(events: &[Event]) -> State {
    let menu = crate::wheel::fake::three_levels();
    let model = whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
    let mut state = step(State::default(), Event::Model(model.model)).0;
    for event in events {
        state = step(state, event.clone()).0;
    }
    state
}

fn contrast(a: D2D1_COLOR_F, b: D2D1_COLOR_F) -> f32 {
    let light = |c: D2D1_COLOR_F| {
        let linear = |v: f32| {
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A drawing time in milliseconds, measured up to three times with a rest between, so that a
/// busy shared machine does not fail a test: other work only ever adds time. The smallest is
/// returned. Drawing that really got slower is over the limit every time.
fn timed(name: &str, limit: f64, mut measure: impl FnMut() -> f64) -> f64 {
    let mut best = f64::MAX;
    for attempt in 1..=3 {
        let took = measure();
        println!("{name}: try {attempt}: {took:.2} ms, limit {limit} ms");
        best = best.min(took);
        if best < limit {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    best
}

#[test]
fn a_slow_moment_passes_and_slow_drawing_does_not() {
    let mut busy = [9.0, 2.0].into_iter();
    let once = timed("busy once", 6.0, || busy.next().expect("two tries"));
    assert!(once < 6.0);
    let mut tries = 0;
    let steady = timed("steadily slow", 6.0, || {
        tries += 1;
        7.0
    });
    assert!(steady > 6.0 && tries == 3);
}

#[test]
fn a_dimmed_entry_keeps_three_to_one() {
    let colours = Colours::slate();
    assert!(contrast(colours.dim, colours.disc) >= 3.0);
}

#[test]
fn the_third_level_and_loading_are_drawn() {
    let ringed = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
    let second = three_levels(&ringed);
    let third = [&ringed[..], &[Event::DwellChild(1)]].concat();
    let third = three_levels(&third);
    let off = [
        &ringed[..],
        &[Event::DwellChild(1), Event::Hover(Hit::Child(3))],
    ]
    .concat();
    let off = three_levels(&off);
    let after = places(&third).1;
    assert_eq!(
        after.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
        ["4x", "Photo", "Anime", "Sharp"]
    );
    // The child stays at its angle, and its options are lower.
    let (was, is) = (sectors(&second).1, sectors(&third).1);
    assert!((is[0].a.0 - was[1].a.0).abs() < 1e-9);
    assert_eq!((was[1].r.1, is[0].r.1), (OUTER, OUTER));
    assert_eq!(is[1].r.1, OPTION_OUTER);

    let mut loading = three_levels(&[]);
    if let Some(model) = loading.model.as_mut() {
        model.sets.clear();
        model.loading = Some("Asking the site...".to_owned());
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    for (name, state) in [
        ("second-level", &second),
        ("third-level", &third),
        ("unavailable", &off),
        ("loading", &loading),
    ] {
        for size in [520u32, 780] {
            let surface = render(&mut painter, state, size);
            write_png(
                &out.join(format!("{name}-{size}.png")),
                size,
                size,
                surface.pixels(),
            );
        }
    }
    // As many frames as a fan takes to open, the best of five rounds, after one to warm up.
    let surface = painter.surface(520).expect("surface");
    let mut round = || {
        let mut times: Vec<_> = (0..30)
            .map(|_| {
                let began = std::time::Instant::now();
                painter
                    .draw(&surface, &off, Frame::default(), &Colours::slate())
                    .expect("draw");
                began.elapsed()
            })
            .collect();
        times.sort();
        times[times.len() / 2].as_secs_f64() * 1000.0
    };
    round();
    let median = timed("third level, median", 6.0, || {
        (0..5).map(|_| round()).fold(f64::MAX, f64::min)
    });
    assert!(median < 6.0, "{median:.2} ms");
}

/// The upscale rings with the real names, a grey amount and a run.
#[test]
fn the_upscale_rings_are_drawn() {
    let amount = |amount: &str, size: &str, off: Option<&str>| {
        let models = ["Photo", "Drawings", "Fast", "Fidelity"]
            .map(|name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}));
        serde_json::json!({
            "id": amount, "label": amount, "note": size, "off": off, "options": models
        })
    };
    let too_large = Some("Too large: at most 268 MP");
    let menu = serde_json::json!({"pages": [{"title": "Tools", "items": [{
        "id": "upscale", "label": "Upscale", "icon": "Sparkles", "choose": true,
        "options": [
            amount("2x", "8000 x 6000", None),
            amount("4x", "16000 x 12000", None),
            amount("8x", "32000 x 24000", too_large),
            amount("16x", "64000 x 48000", too_large),
        ]
    }]}]});
    let menu: whirl_core::convert::Menu = serde_json::from_value(menu).expect("menu");
    let drawn = |events: &[Event]| {
        let model =
            whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
        let mut state = step(State::default(), Event::Model(model.model)).0;
        for event in events {
            state = step(state, event.clone()).0;
        }
        state
    };
    let amounts = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
    let models = [&amounts[..], &[Event::DwellChild(1)]].concat();
    let grey = [&amounts[..], &[Event::Hover(Hit::Child(2))]].concat();
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    for (name, state) in [
        ("upscale-1-entry", drawn(&[Event::Hover(Hit::Slot(0))])),
        ("upscale-2-amounts", drawn(&amounts)),
        ("upscale-3-models", drawn(&models)),
        ("upscale-4-too-large", drawn(&grey)),
        ("upscale-5-progress", drawn(&[Event::Progress(0.42)])),
    ] {
        let surface = render(&mut painter, &state, 780);
        write_png(&out.join(format!("{name}.png")), 780, 780, surface.pixels());
    }
}

/// The second level of two slots and the third from the top, right, bottom and left, dark
/// and light, for a person to look at.
#[test]
fn the_shades_and_the_third_level_are_drawn() {
    let entry = |slot: usize| {
        let amounts = ["1x", "2x", "3x", "4x", "6x", "8x"].map(|amount| {
            let models = ["Photo", "Drawings", "Fast", "Fidelity"].map(
                |name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}),
            );
            serde_json::json!({"id": amount, "label": amount, "options": models})
        });
        serde_json::json!({
            "id": format!("up{slot}"), "label": "Upscale", "icon": "Sparkles",
            "choose": true, "options": amounts
        })
    };
    let entries: Vec<_> = (0..8).map(entry).collect();
    let menu = serde_json::json!({"pages": [{"title": "Tools", "items": entries}]});
    let menu: whirl_core::convert::Menu = serde_json::from_value(menu).expect("menu");
    // The app has no light theme of its own: Windows' light contrast theme stands for one.
    let light = Colours {
        disc: rgb(0xffffff),
        hub: rgb(0xffffff),
        text: rgb(0x000000),
        sub: rgb(0x000000),
        groove: D2D1_COLOR_F::default(),
        rim: rgb(0x000000),
        dim: rgb(0x600000),
        contrast: Some((rgb(0x37006e), rgb(0xffffff))),
    };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    for (theme, colours) in [("dark", Colours::slate()), ("light", light)] {
        for (name, slot, third) in [
            ("shades-slot-top", 0, false),
            ("shades-slot-right", 2, false),
            ("third-top", 0, true),
            ("third-right", 2, true),
            ("third-bottom", 4, true),
            ("third-left", 6, true),
        ] {
            let model =
                whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
            let mut state = step(State::default(), Event::Model(model.model)).0;
            state = step(state, Event::Hover(Hit::Slot(slot))).0;
            state = step(state, Event::Dwell(slot)).0;
            if third {
                state = step(state, Event::DwellChild(1)).0;
            }
            assert_eq!(state.sub.is_some(), third, "{name}");
            let surface = painter.surface(780).expect("surface");
            painter
                .draw(&surface, &state, Frame::default(), &colours)
                .expect("draw");
            write_png(
                &out.join(format!("{name}-{theme}.png")),
                780,
                780,
                surface.pixels(),
            );
        }
    }
}

/// Six moments of a ring opening and of a page turning, for a person to look at.
#[test]
fn motion_pictures() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/motion");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    let start = std::time::Instant::now();
    for (name, keys, times) in [
        ("ring", &[Key::Char('1')][..], [0, 20, 40, 65, 95, 130]),
        ("page", &[Key::PageDown][..], [0, 25, 50, 75, 110, 150]),
    ] {
        let (before, after) = (wheel(&[]), wheel(keys));
        let view = |s: &State| View {
            set: s.set,
            ring: s.ring,
            sub: None,
            lit: None,
        };
        let mut motion = Motion::default();
        motion.frame(start, Some(1), view(&before), 1.0);
        motion.frame(start, Some(1), view(&after), 1.0);
        for ms in times {
            let now = start + std::time::Duration::from_millis(ms);
            let (pose, _) = motion.frame(now, Some(1), view(&after), 1.0);
            let surface = painter.surface(520).expect("surface");
            let frame = Frame {
                pose,
                ..Frame::default()
            };
            painter
                .draw(&surface, &after, frame, &Colours::slate())
                .expect("draw");
            let picture = surface.pixels();
            write_row(&out.join(format!("{name}-{ms:03}.png")), &[picture]);
        }
    }
}

/// Eight own icons of the largest size that may be stored, through a page turn.
#[test]
fn a_page_turn_of_heavy_own_icons_takes_under_6_ms_a_frame() {
    let dir = crate::converter::tests::Temp::new("paint-heavy");
    let names: Vec<String> = (0..8)
        .map(|icon| {
            // A wavy ring of as many curves as 64 KB hold.
            let at = |i: f32| {
                let angle = i / 2400.0 * std::f32::consts::TAU;
                let r = 8.0 + 3.0 * (angle * (20 + icon) as f32).sin();
                format!("{:.2} {:.2}", 12.0 + r * angle.cos(), 12.0 + r * angle.sin())
            };
            let mut d = format!("M{}", at(0.0));
            let mut i = 0.0;
            while d.len() < 63_000 {
                d += &format!("C{} {} {}", at(i + 0.33), at(i + 0.66), at(i + 1.0));
                i += 1.0;
            }
            let id = format!("{icon:016x}");
            let json = format!(
                r##"{{"v":1,"own":false,"paths":[{{"d":"{d}Z","rule":"nonzero","color":"#000000","alpha":1}}]}}"##
            );
            dir.file(&format!("{id}.json"), json.as_bytes());
            format!("own:{id}")
        })
        .collect();
    let heavy = |keys: &[Key]| {
        let mut state = wheel(keys);
        let model = state.model.as_mut().expect("model");
        for set in &mut model.sets {
            for (item, name) in set.slots.iter_mut().flatten().zip(names.iter().cycle()) {
                item.icon.clone_from(name);
            }
        }
        state
    };
    let (before, after) = (heavy(&[]), heavy(&[Key::PageDown]));
    let view = |s: &State| View {
        set: s.set,
        ring: s.ring,
        sub: None,
        lit: None,
    };
    let mut painter = Painter::new().expect("painter");
    painter.own_dir = Some(dir.path().to_path_buf());
    let surface = render(&mut painter, &before, 520);
    let mut turn = || {
        let start = std::time::Instant::now();
        let mut motion = Motion::default();
        motion.frame(start, Some(1), view(&before), 1.0);
        motion.frame(start, Some(1), view(&after), 1.0);
        let mut times: Vec<std::time::Duration> = (0..=30)
            .map(|step| {
                let now = start + std::time::Duration::from_millis(step * 5);
                let (pose, _) = motion.frame(now, Some(1), view(&after), 1.0);
                let frame = Frame {
                    pose,
                    ..Frame::default()
                };
                let began = std::time::Instant::now();
                painter
                    .draw(&surface, &after, frame, &Colours::slate())
                    .expect("draw");
                began.elapsed()
            })
            .collect();
        times.sort();
        (times[times.len() / 2], times[times.len() - 1])
    };
    // The best of five, after one to warm up.
    turn();
    let median = timed("heavy page turn, median", 6.0, || {
        let (median, worst) = (0..5).map(|_| turn()).min().expect("rounds");
        println!("heavy page turn: median {median:?}, worst {worst:?}");
        median.as_secs_f64() * 1000.0
    });
    assert!(median < 6.0, "{median:.2} ms");
}

/// Ten items on each level, in the given look.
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
    let model = whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
    let mut state = step(State::default(), Event::Model(model.model)).0;
    for event in events {
        state = step(state, event.clone()).0;
    }
    state
}

fn three_items() -> State {
    let mut cfg = defaults();
    cfg.sets[0].slots.truncate(3);
    let model = config_session(&cfg, Context::Everyday, 1, Mode::Hotkey).model;
    step(State::default(), Event::Model(model)).0
}

/// The smallest, the usual and the largest look, and two other fonts, one of them wide: each
/// with 3 and 10 items and with the third level open, for a person to look at.
#[test]
fn the_looks_are_drawn() {
    let look = |font: &str, font_size, icon_size| Look {
        font: font.to_owned(),
        font_size,
        icon_size,
        ..Look::default()
    };
    let weighed = |icon_weight| Look {
        icon_weight,
        ..Look::default()
    };
    let second = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
    let third = [&second[..], &[Event::DwellChild(1)]].concat();
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    let installed = fonts();
    assert!(installed.iter().any(|f| f == "Arial"), "{installed:?}");
    for (name, look, size) in [
        ("smallest", look("", 80, 75), 416u32),
        ("default", Look::default(), 520),
        ("largest", look("", 140, 150), 780),
        ("arial", look("Arial", 100, 100), 520),
        ("wide", look("Verdana", 140, 100), 520),
        ("thin", weighed(IconWeight::Thin), 520),
        ("bold", weighed(IconWeight::Bold), 520),
    ] {
        painter.set_look(&look);
        for (kind, state) in [
            ("3", three_items()),
            ("10", full_wheel(&[])),
            ("third", full_wheel(&third)),
        ] {
            let surface = render(&mut painter, &state, size);
            let path = out.join(format!("look-{name}-{kind}.png"));
            write_png(&path, size, size, surface.pixels());
        }
    }
}

#[test]
fn a_font_that_is_gone_draws_as_whirls_own() {
    let mut painter = Painter::new().expect("painter");
    let state = wheel(&[]);
    let own = render(&mut painter, &state, 520);
    painter.set_look(&Look {
        font: "No Such Family 1234".to_owned(),
        ..Look::default()
    });
    let gone = render(&mut painter, &state, 520);
    assert_eq!(own.pixels(), gone.pixels());
}

/// The largest look against the usual one on the same number of pixels: what the look costs,
/// apart from what a larger wheel costs.
#[test]
fn the_largest_look_costs_little_more_than_the_usual_one() {
    let state = full_wheel(&[Event::Hover(Hit::Slot(0)), Event::Dwell(0)]);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    // Kept beside the pictures: what a passing test prints is not shown.
    let mut said = String::new();
    let mut frame = |name: &str, look: Look, size: u32| {
        let mut painter = Painter::new().expect("painter");
        painter.set_look(&look);
        let surface = painter.surface(size).expect("surface");
        let mut draw = || {
            let start = std::time::Instant::now();
            painter
                .draw(&surface, &state, Frame::default(), &Colours::slate())
                .expect("draw");
            start.elapsed().as_secs_f64() * 1000.0
        };
        let first = draw();
        let mut took: Vec<f64> = (0..21).map(|_| draw()).collect();
        took.sort_by(f64::total_cmp);
        let median = took[took.len() / 2];
        said += &format!("{name} at {size}: first {first:.2} ms, frame {median:.2} ms\n");
        median
    };
    let largest = Look {
        font: "Verdana".to_owned(),
        font_size: 140,
        icon_size: 150,
        ..Look::default()
    };
    frame("usual", Look::default(), 520);
    let usual = frame("usual", Look::default(), 780);
    let large = frame("largest", largest, 780);
    std::fs::write(out.join("look-speed.txt"), said).expect("written");
    assert!(large < (1.5 * usual).max(6.0), "{large} against {usual}");
}

/// Real app icons on a wheel at 100 and 150 %, and what eight pictures add to opening it.
#[test]
fn real_app_icons_are_drawn_on_the_wheel() {
    let Some(exe) = crate::auto_icons::tests::helper() else {
        eprintln!("no helper built: this runs in CI");
        return;
    };
    let dir = crate::converter::tests::Temp::new("icons-wheel");
    let apps = [
        ("Notepad", "notepad.exe"),
        ("Calc", "calc.exe"),
        ("Explorer", "explorer.exe"),
        ("Terminal", "powershell.exe"),
        ("Edge", "msedge.exe"),
        ("Tasks", "taskmgr.exe"),
        ("Paint", "mspaint.exe"),
        ("Command", "cmd.exe"),
    ];
    let mut built_in = defaults();
    let mut pictures = defaults();
    for (i, (label, target)) in apps.into_iter().enumerate() {
        // A Windows Server has no Paint: its place shows the stand-in of a missing file.
        let icon = if target == "mspaint.exe" {
            "auto:0000000000000000".to_owned()
        } else {
            crate::auto_icons::tests::app_icon(&exe, dir.path(), target)
        };
        let slot = |icon: String| Slot {
            id: label.to_ascii_lowercase(),
            label: label.to_owned(),
            icon,
            body: Body::Action(Action::Open {
                target: target.to_owned(),
            }),
        };
        built_in.sets[0].slots[i] = slot("AppWindow".to_owned());
        pictures.sets[0].slots[i] = slot(icon);
    }
    let model = |config| config_session(config, Context::Everyday, 1, Mode::Hotkey).model;
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    painter.pictures_dir = Some(dir.path().to_owned());
    for (percent, size) in [(100, 520u32), (150, 780)] {
        let surface = painter
            .preview(model(&pictures), 0, None, size, &Colours::slate())
            .expect("draw");
        let mut grey = surface.pixels().to_vec();
        for pixel in grey.as_chunks_mut::<4>().0 {
            let under = 255 - u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = (u16::from(*channel) + under * 128 / 255).min(255) as u8;
            }
            pixel[3] = 255;
        }
        write_png(
            &out.join(format!("app-icons-{percent}.png")),
            size,
            size,
            &grey,
        );
    }
    // Each drawing gets a surface of its own, so the pictures are loaded every time.
    let mut time = |config| {
        let started = std::time::Instant::now();
        painter
            .preview(model(config), 0, None, 780, &Colours::slate())
            .expect("draw");
        started.elapsed().as_secs_f64() * 1000.0
    };
    // In turn, so that a slow moment of the machine hits both.
    // The best of five rounds: other work on the machine only ever adds time.
    let mut round = || {
        let (mut plain, mut with): (Vec<f64>, Vec<f64>) =
            (0..41).map(|_| (time(&built_in), time(&pictures))).unzip();
        plain.sort_by(f64::total_cmp);
        with.sort_by(f64::total_cmp);
        (plain[20], with[20])
    };
    round();
    let added = timed("what 8 pictures add", 3.0, || {
        let (plain, with) = (0..5)
            .map(|_| round())
            .fold((f64::MAX, f64::MAX), |best, next| {
                (best.0.min(next.0), best.1.min(next.1))
            });
        println!("wheel with 8 pictures: {with:.2} ms, without: {plain:.2} ms");
        with - plain
    });
    assert!(added <= 3.0, "{added:.2} ms");
}

/// The pictures in `assets` were taken of the web wheel. Text is smoothed differently by the
/// two, so a few pixels may differ.
#[test]
fn matches_the_web_wheel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = root.join("target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    let mut painter = Painter::new().expect("painter");
    let mut bad = Vec::new();
    for (name, keys) in [
        ("wheel-full", &[][..]),
        ("ring", &[Key::Right, Key::Up][..]),
    ] {
        let old = read(&root.join(PathBuf::from("assets").join(format!("{name}.png"))));
        let surface = render(&mut painter, &wheel(keys), 520);
        write_row(&out.join(format!("{name}.png")), &[&old, surface.pixels()]);
        let differences = old
            .as_chunks::<4>()
            .0
            .iter()
            .zip(surface.pixels().as_chunks::<4>().0)
            .map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max());
        let (mut sum, mut far) = (0u64, 0u32);
        for worst in differences.flatten() {
            sum += u64::from(worst);
            far += u32::from(worst > 48);
        }
        let mean = sum as f64 / (520.0 * 520.0);
        let share = f64::from(far) / (520.0 * 520.0);
        println!(
            "{name}: mean difference {mean:.2}, far pixels {:.2} %",
            share * 100.0
        );
        if mean > 4.0 || share > 0.025 {
            bad.push(format!("{name}: {mean:.2} {share:.4}"));
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}
