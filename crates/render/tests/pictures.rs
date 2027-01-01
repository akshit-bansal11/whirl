//! Pictures of the portable painter for a person to look at, and what can be asserted of them.

mod states;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use states::{pictured, shaded, wheel};
use whirl_core::config::{Action, Body, IconWeight, Slot};
use whirl_core::defaults::defaults;
use whirl_core::view::{Context, Mode, config_session};
use whirl_core::wheel_state::{Key, State};
use whirl_render::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use whirl_render::{Colours, Frame, Order, Rect, Renderer, Surface};

use whirl_app::motion::{Motion, View};

fn out() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures-portable");
    std::fs::create_dir_all(&dir).expect("folder");
    dir
}

/// Saves a surface over mid grey.
fn save(name: &str, surface: &Surface) {
    let mut under = Pixmap::new(surface.size(), surface.size()).expect("picture");
    under.fill(Color::from_rgba8(128, 128, 128, 255));
    let over = surface.pixmap().expect("pixels").as_ref();
    let how = PixmapPaint::default();
    under.draw_pixmap(0, 0, over, &how, Transform::identity(), None);
    under
        .save_png(out().join(format!("{name}.png")))
        .expect("png");
}

fn drawn(renderer: &mut Renderer, state: &State, size: u32) -> Surface {
    let mut surface = Surface::new(size).expect("surface");
    renderer.draw(&mut surface, state, Frame::default(), &Colours::slate());
    surface
}

/// The pixel at `(x, y)` in wheel units as premultiplied `[red, green, blue, alpha]`.
fn at(surface: &Surface, x: f32, y: f32) -> [u8; 4] {
    let k = surface.size() as f32 / 520.0;
    let (x, y) = ((x * k) as usize, (y * k) as usize);
    let i = (y * surface.size() as usize + x) * 4;
    let data = surface.pixmap().expect("pixels").data();
    [data[i], data[i + 1], data[i + 2], data[i + 3]]
}

#[test]
fn draws_the_right_colours_at_each_scale() {
    let mut renderer = Renderer::new();
    let state = wheel(&[]);
    for size in [520u32, 780, 1040] {
        let surface = drawn(&mut renderer, &state, size);
        assert_eq!(at(&surface, 2.0, 2.0), [0; 4], "outside is clear at {size}");
        assert_eq!(at(&surface, 260.0, 260.0 - 174.5)[3], 1, "gap at {size}");
        assert_eq!(
            at(&surface, 260.0, 260.0 - 215.0),
            [0; 4],
            "no ring at {size}"
        );
        assert_eq!(
            at(&surface, 204.0, 260.0),
            [0x06, 0x06, 0x07, 255],
            "hub at {size}"
        );
        let disc = at(&surface, 360.0, 160.0);
        assert_eq!(disc[3], 255);
        assert!(disc[0].abs_diff(0x1d) <= 8, "disc {disc:?} at {size}");
        // The rim of the first slot, in its hue #f2b632.
        let rim = at(&surface, 260.0, 260.0 - 171.0);
        assert!(
            rim[0] > 180 && rim[1] > 130 && rim[2] < 100,
            "rim {rim:?} at {size}"
        );
    }
}

#[test]
fn pictures_of_every_state() {
    let mut renderer = Renderer::new();
    for (name, state, sizes) in pictured() {
        for &size in sizes {
            save(
                &format!("{name}-{size}"),
                &drawn(&mut renderer, &state, size),
            );
        }
    }
    let contrast = Colours::contrasting(
        whirl_app::look::rgb(0x000000),
        whirl_app::look::rgb(0xffffff),
        whirl_app::look::rgb(0x3ff23f),
        whirl_app::look::rgb(0x1aebff),
        whirl_app::look::rgb(0x000000),
    );
    let frame = Frame {
        focused: true,
        ..Frame::default()
    };
    let mut surface = Surface::new(780).expect("surface");
    renderer.draw(
        &mut surface,
        &wheel(&[Key::Right, Key::Up]),
        frame,
        &contrast,
    );
    save("contrast-780", &surface);
    let mut holding = wheel(&[Key::Right]);
    holding.progress = Some(0.7);
    let frame = Frame {
        enter: 0.3,
        ..Frame::default()
    };
    renderer.draw(&mut surface, &holding, frame, &Colours::slate());
    save("opening-780", &surface);
    let glyph = renderer
        .glyph("Folder", 64, Colours::slate().text, false)
        .expect("glyph");
    save("glyph-64", &glyph);
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let preview = renderer
        .preview(model, 0, Some(2), 520, &Colours::slate())
        .expect("preview");
    save("preview-520", &preview);
}

#[test]
fn pictures_of_items_are_drawn_and_a_missing_one_has_a_stand_in() {
    let dir = out().join("icons-in");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut picture = Pixmap::new(96, 96).expect("picture");
    picture.fill(Color::from_rgba8(220, 40, 40, 255));
    picture
        .save_png(dir.join("0123456789abcdef.png"))
        .expect("png");
    let mut config = defaults();
    for (i, icon) in [
        "pic:0123456789abcdef|Globe",
        "auto:ffffffffffffffff|Globe",
        "no such icon",
    ]
    .into_iter()
    .enumerate()
    {
        config.sets[0].slots[i] = Slot {
            id: format!("p{i}"),
            label: format!("Picture {i}"),
            icon: icon.to_owned(),
            body: Body::Action(Action::Open {
                target: "x".to_owned(),
            }),
        };
    }
    let mut renderer = Renderer::new();
    renderer.pictures_dir = Some(dir);
    let model = config_session(&config, Context::Everyday, 1, Mode::Hotkey).model;
    let surface = renderer
        .preview(model, 0, None, 780, &Colours::slate())
        .expect("preview");
    save("app-icons-780", &surface);
    // The first slot's icon is the red picture.
    let red = surface
        .pixmap()
        .expect("pixels")
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 60 && p[2] < 60)
        .count();
    assert!(red > 400, "{red}");
}

fn view(s: &State) -> View {
    View {
        set: s.set,
        ring: s.ring,
        sub: s.sub,
        lit: None,
    }
}

/// The frames of a movement from `before` to `after`, `ms` after its start.
fn moving(before: &State, after: &State, ms: &[u64]) -> Vec<Frame> {
    let start = Instant::now();
    let mut motion = Motion::default();
    motion.frame(start, Some(1), view(before), 1.0);
    motion.frame(start, Some(1), view(after), 1.0);
    ms.iter()
        .map(|&ms| {
            let now = start + Duration::from_millis(ms);
            Frame {
                pose: motion.frame(now, Some(1), view(after), 1.0).0,
                ..Frame::default()
            }
        })
        .collect()
}

/// How many pixels have a channel further off than `limit`.
fn differing(a: &Surface, b: &Surface, limit: u8) -> usize {
    let (a, b) = (a.pixmap().expect("a").data(), b.pixmap().expect("b").data());
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > limit))
        .count()
}

#[test]
fn drawing_only_what_changed_gives_the_same_picture() {
    let mut renderer = Renderer::new();
    let colours = Colours::slate();
    let mut kept = Surface::new(780).expect("surface");
    for (name, before, after, times) in [
        (
            "ring",
            wheel(&[]),
            wheel(&[Key::Char('1')]),
            [0, 20, 40, 65, 95, 130],
        ),
        (
            "page",
            wheel(&[]),
            wheel(&[Key::PageDown]),
            [0, 25, 50, 75, 110, 150],
        ),
    ] {
        for (ms, frame) in times.iter().zip(moving(&before, &after, &times)) {
            renderer.draw(&mut kept, &after, frame, &colours);
            let mut fresh = Surface::new(780).expect("surface");
            renderer.draw(&mut fresh, &after, frame, &colours);
            // Smoothed edges cut by the tile may round another way: by a step, and on few pixels.
            let (off, far) = (differing(&kept, &fresh, 3), differing(&kept, &fresh, 70));
            println!("{name} at {ms} ms: {off} pixels differ, {far} by much");
            assert!(off < 1000 && far == 0, "{name} at {ms} ms: {off}, {far}");
            save(&format!("motion-{name}-{ms:03}"), &kept);
        }
    }
    // A moved highlight touches two sectors, not the whole wheel.
    renderer.draw(&mut kept, &wheel(&[Key::Right]), Frame::default(), &colours);
    let rect = renderer
        .draw(&mut kept, &wheel(&[Key::Down]), Frame::default(), &colours)
        .expect("changed");
    assert!(rect.width < 780 && rect.height <= 780, "{rect:?}");
    let same = renderer.draw(&mut kept, &wheel(&[Key::Down]), Frame::default(), &colours);
    assert_eq!(same, None);
}

#[test]
fn the_bytes_are_handed_over_in_either_order() {
    let mut renderer = Renderer::without_fonts();
    let surface = drawn(&mut renderer, &wheel(&[]), 100);
    let row = 100 * 4 + 16;
    let mut bgra = vec![7u8; row * 100];
    let rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    assert!(surface.copy_to(&mut bgra, row, Order::Bgra, rect));
    let rgba = surface.pixmap().expect("pixels").data();
    let middle = 50 * row + 50 * 4;
    let from = (50 * 100 + 50) * 4;
    assert_eq!(
        bgra[middle..middle + 4],
        [rgba[from + 2], rgba[from + 1], rgba[from], rgba[from + 3]]
    );
    assert_eq!(bgra[400], 7, "the padding of a row is left alone");
    assert!(!surface.copy_to(&mut bgra[..50], row, Order::Rgba, rect));
    assert!(Surface::new(0).is_none());
    assert!(Surface::new(100_000).is_none());
}

/// With no font at all the wheel still opens: shapes and icons, no words.
#[test]
fn opens_without_any_font() {
    let mut renderer = Renderer::without_fonts();
    for (name, state, sizes) in pictured() {
        let surface = drawn(&mut renderer, &state, sizes[0]);
        assert!(at(&surface, 360.0, 160.0)[3] == 255, "{name}");
    }
    save("no-font-520", &drawn(&mut renderer, &wheel(&[]), 520));
}

#[test]
fn many_languages_are_drawn() {
    let mut renderer = Renderer::new();
    let mut state = wheel(&[]);
    let words = [
        "Files",
        "Файлы",
        "ملفات",
        "फ़ाइलें",
        "文件",
        "ファイル",
        "파일",
        "Ça 🙂",
    ];
    let model = state.model.as_mut().expect("model");
    for (slot, word) in model.sets[0].slots.iter_mut().flatten().zip(words) {
        slot.label = word.to_owned();
    }
    save("languages-780", &drawn(&mut renderer, &state, 780));
    // Each word puts ink on a note of its own.
    let mut blank = wheel(&[]);
    let note = |text: &str| whirl_core::view::Note {
        text: text.to_owned(),
    };
    blank.model.as_mut().expect("model").note = Some(note(" "));
    let empty = drawn(&mut renderer, &blank, 520);
    for word in &words[..7] {
        let mut state = blank.clone();
        state.model.as_mut().expect("model").note = Some(note(word));
        let with = drawn(&mut renderer, &state, 520);
        assert!(differing(&empty, &with, 40) > 20, "{word}");
    }
    let long = "A very long note with a-word-far-wider-than-the-note-itself-goes-here-and-on and 中文中文中文中文中文中文中文中文中文中文中文";
    let mut state = blank.clone();
    state.model.as_mut().expect("model").note = Some(note(long));
    save("long-note-520", &drawn(&mut renderer, &state, 520));
}

/// The memory of this process in kB, where Linux tells it.
fn resident() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

#[test]
fn a_frame_is_fast_enough_and_its_memory_is_given_back() {
    let began = Instant::now();
    let mut renderer = Renderer::new();
    println!("fonts read in {:?}", began.elapsed());
    let colours = Colours::slate();
    // The limits are generous: the goal is 8 and 16 ms. They hold as the apps are built: an
    // unoptimised build only prints its times.
    for (size, limit) in [(780u32, 30), (1560, 60)] {
        let before = resident();
        let mut surface = Surface::new(size).expect("surface");
        let first = Instant::now();
        renderer.draw(&mut surface, &wheel(&[]), Frame::default(), &colours);
        println!("{size}: first frame {:?}", first.elapsed());
        let steps: Vec<u64> = (0..=30).map(|i| i * 5).collect();
        for (name, before, after) in [
            ("page turn", wheel(&[]), wheel(&[Key::PageDown])),
            ("ring", wheel(&[]), wheel(&[Key::Char('1')])),
            ("highlight", wheel(&[]), wheel(&[Key::Right])),
            ("third level", shaded(2, false), shaded(2, true)),
        ] {
            // The best of three: other work on the machine only ever adds time.
            let (median, worst) = (0..3)
                .map(|_| {
                    let mut times: Vec<Duration> = moving(&before, &after, &steps)
                        .into_iter()
                        .map(|frame| {
                            let began = Instant::now();
                            renderer.draw(&mut surface, &after, frame, &colours);
                            began.elapsed()
                        })
                        .collect();
                    times.sort();
                    (times[times.len() / 2], times[times.len() - 1])
                })
                .min()
                .expect("rounds");
            println!("{size}: {name}: median {median:?}, worst {worst:?}");
            if !cfg!(debug_assertions) {
                assert!(median < Duration::from_millis(limit), "{name}: {median:?}");
            }
        }
        println!(
            "{size}: pixels {} bytes, fonts and icons {} bytes",
            surface.held_bytes(),
            renderer.held_bytes()
        );
        if let (Some(before), Some(with)) = (before, resident()) {
            surface.trim();
            renderer.trim();
            let after = resident().unwrap_or(0);
            println!("{size}: resident {before} kB, with the wheel {with} kB, trimmed {after} kB");
        }
        surface.trim();
        renderer.trim();
        assert_eq!(surface.held_bytes() + renderer.held_bytes(), 0);
    }
}

#[test]
fn every_icon_of_the_set_is_drawn() {
    let mut renderer = Renderer::without_fonts();
    for (name, _) in whirl_core::library_names::LIBRARY {
        let name = &format!("lib:{name}");
        let glyph = renderer
            .glyph(name, 48, Colours::slate().text, false)
            .expect("glyph");
        let data = glyph.pixmap().expect("pixels").data();
        assert!(data.iter().any(|&byte| byte != 0), "{name} has no ink");
    }
}

/// Each icon weight with 3 and 10 items, and each draws something else.
#[test]
fn each_icon_weight_draws_its_own_icons() {
    for count in [3usize, 10] {
        let mut config = defaults();
        let slots = config.sets[0].slots.clone();
        config.sets[0].slots = slots.into_iter().cycle().take(count).collect();
        let model = config_session(&config, Context::Everyday, 1, Mode::Hotkey).model;
        let mut seen: Vec<Vec<u8>> = Vec::new();
        for (name, weight) in [
            ("thin", IconWeight::Thin),
            ("normal", IconWeight::Normal),
            ("bold", IconWeight::Bold),
        ] {
            let mut renderer = Renderer::new();
            renderer.weight = Some(weight);
            let preview = renderer
                .preview(model.clone(), 0, None, 520, &Colours::slate())
                .expect("preview");
            save(&format!("weight-{name}-{count}"), &preview);
            let data = preview.pixmap().expect("pixels").data().to_vec();
            assert!(!seen.contains(&data), "{name} {count}");
            seen.push(data);
        }
    }
}
