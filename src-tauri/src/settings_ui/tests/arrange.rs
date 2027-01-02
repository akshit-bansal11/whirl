use super::*;

#[test]
fn the_selection_follows_a_moved_item() {
    let _serial = serial();
    let app = fake("move");
    let window = open(&app, None);
    let one = shape(&app.config());
    // Ctrl+Right moves the submenu to the second slot, and again from there.
    wheel_key(window, 0x27, true);
    until("the move", || shape(&app.config())[1] == one[0]);
    wheel_key(window, 0x27, true);
    until("the next move", || shape(&app.config())[2] == one[0]);
    wheel_key(window, 0x25, true);
    wheel_key(window, 0x25, true);
    add(window, &app, "Several steps");
    click(window, "Add step");
    until("three steps", || button(window, "Delete step 3").is_some());
    // A step dragged from the third place to the first stays selected.
    post(window, APP_STEP, 2, 0);
    until("the step", || button(window, "Delete step 1").is_some());
    // The new step is empty, so closing would ask.
    discard();
}

#[test]
fn the_mouse_arranges_the_wheel() {
    let _serial = serial();
    let app = fake("mouse");
    let window = open(&app, None);
    free(window, &app, 5);
    let first = shape(&app.config());
    // A place `i` items round a wheel of the seven that are left.
    let at = |i: f64| on_wheel(window, 120.0, i * 360.0 / 7.0);
    // A click selects; on a submenu it opens the ring, again it closes it.
    let rows = || send(canvas(window), 0x18b, 0, 0);
    assert_eq!(rows(), 8);
    click_wheel(window, at(0.0));
    until("the ring", || rows() > 8);
    click_wheel(window, at(0.0));
    until("the ring to close", || rows() == 8);
    // Dragged past the middle of the next one, it goes behind it.
    drag_slot(window, at(2.0), at(3.4));
    until("the move", || {
        let now = shape(&app.config());
        now[2] == first[3] && now[3] == first[2]
    });
    click(window, "Undo");
    until("the undo of a drag", || shape(&app.config()) == first);
    // Onto the bin, it is deleted and the gap closes; Ctrl+Z brings it back.
    let bin = centre(button(window, "Bin").expect("bin"));
    drag_slot(window, at(2.0), bin);
    until("the bin", || shape(&app.config()).len() == 6);
    send(window, APP_CHORD, 1, 0x2c);
    until("Ctrl+Z", || shape(&app.config()) == first);
    // Escape cancels a drag.
    press(canvas(window), at(2.0));
    move_to(window, at(3.4));
    key(canvas(window), 0x1b);
    sleep(Duration::from_millis(300));
    release(window, at(3.4));
    assert_eq!(shape(&app.config()), first);
    assert!(button(window, "Bin").is_some(), "Escape closed the window");
    // A new item from the row, dropped between two, goes there.
    let tile = button(window, "Text").expect("tile");
    drag(window, tile, centre(tile), at(3.6));
    until("the new item", || shape(&app.config())[4] == "Text");
    assert_eq!(shape(&app.config())[5], first[4]);
    click(window, "Undo");
    until("the undo", || shape(&app.config()) == first);
    // Resting on a submenu opens it, and the item can be dropped on its ring.
    click(window, "More");
    let tile = button(window, "Snip").expect("tile");
    press(tile, centre(tile));
    move_to(window, at(0.0));
    until("the ring to open", || rows() > 8);
    let count = usize::try_from(rows() - 8).expect("count");
    let fan = whirl_core::geometry::child_arc(0, 7, count);
    let front = on_wheel(window, 215.0, fan.start - 0.3 * fan.width);
    move_to(window, front);
    release(window, front);
    until("inside", || shape(&app.config())[0].contains("[Snip "));
    // And out again, between two items of the wheel.
    let count = usize::try_from(rows() - 8).expect("count");
    drag_slot(window, child_at(window, 0, count, 0), at(1.6));
    until("out", || shape(&app.config())[2] == "Snip");
    let _ = super::super::close();
}

#[test]
fn the_keyboard_arranges_the_wheel() {
    let _serial = serial();
    let app = fake("keys");
    let window = open(&app, None);
    free(window, &app, 5);
    for _ in 0..5 {
        wheel_key(window, 0x25, false);
    }
    focus_on(window, canvas(window));
    let rows = || send(canvas(window), 0x18b, 0, 0);
    let selected = || send(canvas(window), 0x188, 0, 0);
    // Enter opens the ring, Down closes it, Up opens it again.
    key(canvas(window), 0xd);
    until("Enter", || rows() > 8 && selected() == 8);
    wheel_key(window, 0x28, false);
    until("Down", || rows() == 8 && selected() == 1);
    wheel_key(window, 0x26, false);
    until("Up", || rows() > 8);
    wheel_key(window, 0x28, false);
    wheel_key(window, 0x27, false);
    until("Right", || selected() == 2);
    let before = shape(&app.config());
    // Delete, then Ctrl+D.
    key(canvas(window), 0x2e);
    until("Delete", || shape(&app.config()).len() == 6);
    // A held Delete removes no more.
    post(canvas(window), 0x100, 0x2e, 1 << 30);
    sleep(Duration::from_millis(1000));
    assert_eq!(shape(&app.config()).len(), 6);
    click(window, "Undo");
    until("Undo", || shape(&app.config()) == before);
    wheel_key(window, 0x44, true);
    until("Ctrl+D", || {
        shape(&app.config())
            .iter()
            .filter(|s| **s == before[1])
            .count()
            == 2
    });
    // Enter on an item of the row adds it at the end.
    key(canvas(window), 0x2e);
    until("one less", || shape(&app.config()).len() == 7);
    sleep(Duration::from_millis(500));
    click(window, "More");
    let tile = button(window, "Snip").expect("tile");
    focus_on(window, tile);
    key(tile, 0xd);
    until("the item", || {
        let now = shape(&app.config());
        now.len() == 8 && now.last().is_some_and(|s| s == "Snip")
    });
    // Escape closes the icon grid first, then the window, writing what is pending.
    click(window, "Change icon");
    until("the grid", || named(window, "Search icons").is_some());
    key(focused(window), 0x1b);
    until("the grid to close", || {
        named(window, "Search icons").is_none()
    });
    type_in(labelled(window, "Name"), "AtEsc");
    let name = labelled(window, "Name");
    focus_on(window, name);
    key(name, 0x1b);
    until("the window to go", || {
        // SAFETY: a plain query.
        !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
    });
    assert!(String::from_utf8_lossy(&file(&app)).contains("AtEsc"));
    let _ = super::super::close();
}

#[test]
fn a_dropped_file_and_picked_icons() {
    let _serial = serial();
    let app = fake("drop");
    let window = open(&app, None);
    free(window, &app, 5);
    let before = shape(&app.config());
    let dropped = Dropped {
        items: vec![r"C:\Menu\Sketcher.lnk".to_owned()],
        at: on_wheel(window, 120.0, 3.6 * 360.0 / 7.0),
    };
    send(window, APP_DROP, 0, (&raw const dropped) as isize);
    until("the dropped item", || shape(&app.config())[4] == "Sketcher");
    click(window, "Undo");
    until("the undo", || shape(&app.config()) == before);

    // A new app gets its own icon, in the same step.
    click(window, "Delete");
    until("one less", || app.config().sets[0].slots.len() == 6);
    click(window, "App");
    let icon = |app: &Arc<Fake>| {
        app.config().sets[0]
            .slots
            .last()
            .map(|s| s.icon.clone())
            .unwrap_or_default()
    };
    until("its icon", || icon(&app) == "Smile");
    click(window, "Undo");
    until("one step", || app.config().sets[0].slots.len() == 6);

    // One that has none says so.
    click(window, "Website");
    // A new website item asks nothing until it has an address of its own.
    send(window, 0x6, 1, 0);
    focus_on(window, labelled(window, "Address"));
    type_in(labelled(window, "Address"), "https://example.org");
    key(labelled(window, "Address"), 0x9);
    until("the reason", || {
        named(window, "This one has no icon.").is_some()
    });

    // The grid: search, and pick with the keyboard.
    click(window, "Change icon");
    until("the grid", || named(window, "Search icons").is_some());
    assert!(button(window, "Automatic").is_some());
    assert!(button(window, "Choose file...").is_some());
    assert!(button(window, "Paste SVG").is_some());
    type_in(labelled(window, "Search icons"), "moon");
    sleep(Duration::from_millis(500));
    let grid = children(window)
        .into_iter()
        .find(|c| shown(*c) && class(*c) == "ListBox" && *c != canvas(window))
        .expect("grid");
    assert_eq!(send(grid, 0x18b, 0, 0), 1);
    // Enter goes to whatever has the keyboard, as in any dialog.
    focus_on(window, grid);
    send(grid, 0x186, 0, 0);
    key(grid, 0xd);
    until("the icon", || icon(&app) == "lib:moon");
    let _ = super::super::close();
}
