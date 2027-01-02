use super::*;

#[test]
fn a_panic_closes_the_window_and_no_more() {
    let _serial = serial();
    let app = fake("panic");
    let window = open(&app, None);
    post(window, APP_PANIC, 0, 0);
    // SAFETY: a plain query.
    until("the window to go", || {
        !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
    });
    assert!(super::super::close());
    let window = open(&app, None);
    assert!(named(window, "Undo").is_some());
    let _ = super::super::close();
}

#[test]
fn a_file_that_cannot_be_read_is_shown_with_retry() {
    let _serial = serial();
    let app = fake("unreadable");
    // A folder where the file should be cannot be read.
    let file = app.dir.join("config.json");
    fs::remove_file(&file).expect("remove");
    fs::create_dir(&file).expect("folder");
    let shared = super::super::open_at(app.clone(), None).expect("thread");
    until("the window", || shared.window.load(Ordering::SeqCst) != 0);
    let window = h(shared.window.load(Ordering::SeqCst));
    until("Retry", || named(window, "Retry").is_some());
    assert!(named(window, "Undo").is_none(), "defaults are shown");
    fs::remove_dir(&file).expect("remove");
    let mut config = defaults();
    config.sets[0].name = "Mine".to_owned();
    store::save(&app.dir, &config).expect("config");
    click(window, "Retry");
    until("the file", || named(window, "Undo").is_some());
    assert!(button(window, "Mine").is_some());
    let _ = super::super::close();
}

#[test]
fn fields_and_the_check_box_follow_the_scale() {
    let _serial = serial();
    let app = fake("scale");
    let window = open(&app, Some(144));
    let frame = |control: HWND| {
        let mut rect = RECT::default();
        // SAFETY: the out pointer is valid.
        unsafe { GetWindowRect(control, &mut rect) }.expect("rect");
        (rect.right - rect.left, rect.bottom - rect.top)
    };
    // 20 units at 150 %, inside the 32 of the drawn frame, so the text is in the middle.
    assert_eq!(frame(labelled(window, "Name")).1, 30);
    general(window);
    let check = children(window)
        .into_iter()
        .find(|c| class(*c) == "Button" && text(*c) == "Start with Windows")
        .expect("check box");
    assert_eq!(frame(check), (36, 36));
    let _ = super::super::close();
}

#[test]
fn every_action_is_filled_and_read_back() {
    let _serial = serial();
    let app = fake("actions");
    let window = open(&app, None);
    let saved = || {
        store::load(&app.dir).config.sets[0]
            .slots
            .first()
            .and_then(|slot| match &slot.body {
                Body::Action(action) => Some(action.clone()),
                _ => None,
            })
    };
    // The kind of each item, its field, what is typed, and what must be in the file.
    let typed: [(&str, &str, &str, Action); 7] = [
        (
            "App",
            "Program or shortcut",
            "calc.exe",
            Action::Open {
                target: "calc.exe".into(),
            },
        ),
        (
            "File or folder",
            "Which file or folder?",
            "shell:Desktop",
            Action::Open {
                target: "shell:Desktop".into(),
            },
        ),
        (
            "Website",
            "Address",
            "https://example.org",
            Action::Open {
                target: "https://example.org".into(),
            },
        ),
        (
            "Command",
            "Command line",
            "echo hi",
            Action::Run {
                command: "echo hi".into(),
            },
        ),
        (
            "Switch to app",
            "Program",
            "code.exe",
            Action::Switch {
                exe: "code.exe".into(),
            },
        ),
        (
            "Text",
            "Text to paste",
            "hello",
            Action::Paste {
                text: "hello".into(),
            },
        ),
        (
            "Shortcut",
            "Or type them. Several in a row work too.",
            CHORD,
            Action::Keys { keys: CHORD.into() },
        ),
    ];
    for (tile, field, value, expected) in typed {
        add(window, &app, tile);
        until("the field", || labelled_now(window, field));
        type_in(labelled(window, field), value);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(text(labelled(window, field)), value);
    }
    // Keys can also be pressed.
    focus_on(window, labelled(window, "Keys to press"));
    send(window, APP_CHORD, 5, 0x25);
    until("the recorded keys", || {
        saved()
            == Some(Action::Keys {
                keys: "Ctrl+Shift+K".into(),
            })
    });
    let picked: [(&str, &str, Action); 3] = [
        (
            "Windows",
            "Does what?",
            Action::System {
                command: editor::SYSTEM_COMMANDS[1].0,
            },
        ),
        (
            "Text action",
            "Does what with the text?",
            Action::Text {
                op: editor::TEXT_OPS[1].0,
            },
        ),
        (
            "Convert",
            "Which file?",
            Action::Convert {
                source: editor::CONVERT_SOURCES[1].0,
            },
        ),
    ];
    for (tile, field, expected) in picked {
        add(window, &app, tile);
        until("the list", || labelled_now(window, field));
        pick(labelled(window, field), 1);
        until(field, || saved().as_ref() == Some(&expected));
        assert_eq!(send(labelled(window, field), 0x147, 0, 0), 1);
    }
    add(window, &app, "Snip");
    until("Snip", || saved() == Some(Action::Snip));
    // A new combo has two steps; a step's kind is picked from a list.
    add(window, &app, "Several steps");
    until("the steps", || button(window, "Add step").is_some());
    pick(labelled(window, "Step 1 does"), 1);
    until("the command", || labelled_now(window, "Command line"));
    type_in(labelled(window, "Command line"), "echo one");
    let steps = vec![
        Action::Run {
            command: "echo one".into(),
        },
        Action::Open {
            target: "shell:Downloads".into(),
        },
    ];
    until("Combo", || {
        saved()
            == Some(Action::Combo {
                steps: steps.clone(),
            })
    });
    let _ = super::super::close();
}

/// Whether a shown label has this text.
pub(super) fn labelled_now(window: HWND, label: &str) -> bool {
    children(window)
        .into_iter()
        .any(|c| shown(c) && class(c) == "Static" && text(c) == label)
}

#[test]
fn the_window() {
    let _serial = serial();
    let app = fake("window");

    // A renamed slot is saved, and in memory for the next wheel.
    let window = open(&app, None);
    type_in(labelled(window, "Name"), "Renamed");
    let renamed = |c: &Config| {
        c.sets[0]
            .slots
            .first()
            .is_some_and(|s| s.label == "Renamed")
    };
    until("the rename", || renamed(&app.config()));
    assert!(renamed(&store::load(&app.dir).config));
    until("Saved", || named(window, "Saved").is_some());

    // An invalid value is refused and the file stays byte for byte.
    let saved = file(&app);
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    assert_eq!(file(&app), saved);
    assert!(named(window, "must be 1 to 10 characters").is_some());
    type_in(labelled(window, "Name"), "Back");
    until("the fix", || file(&app) != saved);

    // Closing at once keeps the edit.
    type_in(labelled(window, "Name"), "AtClose");
    assert!(!String::from_utf8_lossy(&file(&app)).contains("AtClose"));
    let _ = super::super::close();
    assert!(String::from_utf8_lossy(&file(&app)).contains("AtClose"));

    // A change from outside is not overwritten.
    let window = open(&app, None);
    let mut outside = store::load(&app.dir).config;
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    let saved = file(&app);
    type_in(labelled(window, "Name"), "Mine");
    until("Reload", || named(window, "Reload").is_some());
    assert_eq!(file(&app), saved);
    click(window, "Reload");
    until("the reload", || button(window, "Outside").is_some());

    // A second open brings the same window, which reads the file again.
    outside.sets[0].name = "Again".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    assert_eq!(open(&app, None), window);
    send(window, APP_SHOW, 0, 0);
    until("the second reload", || button(window, "Again").is_some());

    // Wheels: add a set and an app wheel, move a slot, undo.
    click(window, "+ New wheel");
    click(window, "Everyday");
    until("the new set", || app.config().sets.len() == 3);
    click(window, "+ New wheel");
    click(window, "For one app");
    until("the programs", || labelled_now(window, "Which app?"));
    pick(labelled(window, "Which app?"), 1);
    click(window, "Create wheel");
    // The defaults already have one, for VS Code.
    until("the app wheel", || app.config().apps.len() == 2);
    // The middle of the wheel has its name and Delete wheel.
    click_wheel(window, on_wheel(window, 0.0, 0.0));
    click(window, "Delete wheel");
    until("the removal", || app.config().apps.len() == 1);
    click(window, "Again");
    let first = |i: usize| app.config().sets[0].slots.get(i).map(|s| s.id.clone());
    let one = first(0);
    wheel_key(window, 0x27, true);
    until("the move", || first(1) == one);
    click(window, "Undo");
    until("the undo", || first(0) == one);

    assert_eq!(unreached(window), Vec::<String>::new(), "Wheels");

    // The General page: shortcut, autostart and reset.
    general(window);
    sleep(Duration::from_millis(600));
    let saved = file(&app);
    // Ctrl+C: modifiers 1 is Ctrl, scan 0x2e is C.
    send(window, APP_CHORD, 1, 0x2e);
    until("the refusal", || {
        named(window, whirl_core::validate::EDITING).is_some()
    });
    sleep(Duration::from_millis(700));
    assert_eq!(file(&app), saved);
    // Ctrl+Shift+K, then Ctrl+Z, which is Undo.
    let before = app.config().hotkey.clone();
    send(window, APP_CHORD, 5, 0x25);
    until("the shortcut", || app.config().hotkey == "Ctrl+Shift+KeyK");
    assert_eq!(text(labelled(window, "Open Whirl with")), "Ctrl+Shift+K");
    send(window, APP_CHORD, 1, 0x2c);
    until("Undo", || app.config().hotkey == before);

    let check = children(window)
        .into_iter()
        .find(|c| class(*c) == "Button" && text(*c) == "Start with Windows")
        .expect("check box");
    post(check, 0xf5, 0, 0);
    until("autostart", || app.autostart.load(Ordering::SeqCst));

    click(window, "Get website icons from the site");
    until("no website icons", || !app.config().site_icons);
    click(window, "Reset wheels...");
    until("the question", || button(window, "Cancel").is_some());
    click(window, "Reset");
    until("the reset", || app.config().sets.len() == 2);
    click(window, "Undo");
    until("the undo of Reset", || app.config().sets.len() == 3);

    assert_eq!(unreached(window), Vec::<String>::new(), "General");

    pictures(&app);
    wheel_pictures(&app);
    opens_and_closes(&app);
}

fn pictures(app: &Arc<Fake>) {
    let _ = super::super::close();
    for (width, height) in [(860, 600), (960, 640), (1280, 800)] {
        for dpi in [96, 144] {
            store::save(&app.dir, &defaults()).expect("defaults");
            let window = open(app, Some(dpi));
            size(window, width, height, dpi);
            sleep(Duration::from_millis(500));
            let percent = dpi * 100 / 96;
            let shot = |name: &str| {
                picture(window, &format!("{name}-{width}x{height}-{percent}.png"));
            };
            shot("wheel");
            click_wheel(window, slot_at(window, 3));
            click(window, "Delete");
            shot("deleted");
            send(window, APP_CHORD, 1, 0x2c);
            sleep(Duration::from_millis(300));
            click(window, "More");
            shot("more");
            click(window, "More");
            click_wheel(window, slot_at(window, 0));
            shot("ring");
            press(canvas(window), slot_at(window, 2));
            move_to(window, on_wheel(window, 120.0, 153.0));
            shot("dragging");
            key(canvas(window), 0x1b);
            sleep(Duration::from_millis(300));
            park();
            click_wheel(window, slot_at(window, 2));
            wheel_key(window, 0x25, false);
            wheel_key(window, 0x25, false);
            // An app item, so that the grid has its "Automatic" section.
            add(window, app, "App");
            click(window, "Change icon");
            shot("icons");
            click(window, "Change icon");
            add(window, app, "Shortcut");
            shot("keys");
            click(window, "+ New wheel");
            shot("new-wheel");
            click(window, "For one app");
            shot("new-wheel-app");
            general(window);
            shot("general");
            if let Some(panel) = button(window, "Reset look")
                // SAFETY: a plain query.
                .and_then(|reset| {
                    unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(reset) }.ok()
                })
            {
                // WM_VSCROLL: some lines down to the group's heading, then a page to its end.
                for _ in 0..9 {
                    send(panel, 0x115, 1, 0);
                }
                shot("general-look");
                send(panel, 0x115, 3, 0);
                shot("general-look-end");
            }
            converter(window);
            until("the options", || button(window, "All options").is_some());
            shot("converter");
            click(window, "All options");
            shot("converter-all");
            let _ = super::super::close();
        }
    }
}

/// The wheel editor itself: none, one, six and ten items, a full submenu, the third level, the
/// mark of a drag and the message of a full level.
fn wheel_pictures(app: &Arc<Fake>) {
    let _ = super::super::close();
    let item = |i: usize| {
        let mut slot = super::super::form::Tile::Text.slot();
        slot.label = format!("Item {}", i + 1);
        slot
    };
    let with = |n: usize| {
        let mut config = defaults();
        config.sets[0].slots = (0..n).map(item).collect();
        config
    };
    let mut full = with(4);
    full.sets[0].slots[0] = super::super::form::Tile::Submenu.slot();
    if let Body::Ring(children) = &mut full.sets[0].slots[0].body {
        let one = children[0].clone();
        *children = (0..10)
            .map(|i| {
                let mut child = one.clone();
                child.id = format!("c{i}");
                child.label = format!("Sub {}", i + 1);
                child
            })
            .collect();
        let under = children[..5].to_vec();
        children[2].action = None;
        children[2].items = under;
    }
    for dpi in [96, 144] {
        let percent = dpi * 100 / 96;
        let look = |name: &str, config: Config, then: &dyn Fn(HWND)| {
            store::save(&app.dir, &config).expect("config");
            *lock(&app.config) = config;
            let window = open(app, Some(dpi));
            size(window, 960, 640, dpi);
            sleep(Duration::from_millis(500));
            then(window);
            sleep(Duration::from_millis(500));
            picture(window, &format!("{name}-{percent}.png"));
            // Ends a drag, if one is left.
            key(canvas(window), 0x1b);
            sleep(Duration::from_millis(200));
            park();
            let _ = super::super::close();
        };
        look("items-0", with(0), &|_| {});
        look("items-1", with(1), &|_| {});
        look("items-6", with(6), &|_| {});
        look("items-10", with(10), &|_| {});
        look("full-message", with(10), &|window| click(window, "Text"));
        look("drag-mark", with(6), &|window| {
            press(canvas(window), on_wheel(window, 120.0, 0.0));
            move_to(window, on_wheel(window, 120.0, 150.0));
        });
        look("submenu-10", full.clone(), &|window| {
            click_wheel(window, on_wheel(window, 120.0, 0.0));
        });
        look("level-3", full.clone(), &|window| {
            click_wheel(window, on_wheel(window, 120.0, 0.0));
            click_wheel(window, child_at(window, 0, 10, 2));
        });
    }
    store::save(&app.dir, &defaults()).expect("defaults");
    *lock(&app.config) = defaults();
}

fn opens_and_closes(app: &Arc<Fake>) {
    let cycle = || {
        open(app, None);
        // The worker threads of the lists end by themselves.
        let _ = super::super::close();
    };
    let cold = private_bytes();
    cycle();
    // The first opens load libraries and fill caches that stay.
    for _ in 0..3 {
        cycle();
    }
    sleep(Duration::from_secs(3));
    let (gdi, user) = objects();
    let started = threads();
    let closed = private_bytes();
    open(app, None);
    sleep(Duration::from_secs(3));
    let opened = private_bytes();
    let _ = super::super::close();
    for _ in 0..30 {
        cycle();
    }
    sleep(Duration::from_secs(3));
    let (gdi_after, user_after) = objects();
    let after = threads();
    println!(
        "private bytes: before first open {cold}, closed {closed}, open {opened}, after 30 more {}",
        private_bytes()
    );
    println!("GDI {gdi} -> {gdi_after}, USER {user} -> {user_after}, threads {started} -> {after}");
    // 30 cycles that leaked one object each would show 30 or more.
    assert!(gdi_after <= gdi + 5, "GDI objects {gdi} -> {gdi_after}");
    assert!(
        user_after <= user + 5,
        "USER objects {user} -> {user_after}"
    );
    assert!(after <= started + 3, "threads {started} -> {after}");
}
