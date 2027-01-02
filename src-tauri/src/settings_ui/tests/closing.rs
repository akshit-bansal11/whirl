use super::*;

#[test]
fn a_site_is_asked_for_only_when_its_field_is_left() {
    let _serial = serial();
    let app = fake("typing");
    let window = open(&app, None);
    add(window, &app, "Website");
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    let field = labelled(window, "Address");
    // SAFETY: the window of the test.
    send(window, 0x6, 1, 0);
    focus_on(window, field);
    for typed in ["https://e", "https://ex", "https://example.org"] {
        type_in(labelled(window, "Address"), typed);
    }
    sleep(Duration::from_millis(1000));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    key(labelled(window, "Address"), 0x9);
    until("the request", || !lock(&app.asked).is_empty());
    assert_eq!(lock(&app.asked).len(), 1);
    assert!(lock(&app.asked)[0].contains("example.org"));
    until("nothing for a shutdown", || !window::holds_valid(window));
    let _ = super::super::close();
}

#[test]
fn no_site_is_asked_while_the_save_is_refused() {
    let _serial = serial();
    let app = fake("unsaved");
    let window = open(&app, None);
    free(window, &app, 5);
    lock(&app.asked).clear();
    // The file changes outside, so the save is refused.
    let mut outside = lock(&app.config).clone();
    outside.sets[0].name = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    drop_at(window, "https://example.org", slot_at(window, 5));
    until("the refusal", || named(window, "Not saved").is_some());
    sleep(Duration::from_millis(700));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Close without saving");
    assert!(super::super::close());
}

#[test]
fn a_second_escape_discards_a_refused_address() {
    let _serial = serial();
    let app = fake("refused");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    key(labelled(window, "Address"), 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    key(focused(window), 0x1b);
    until("the window to close", || !open_window(window));
    assert!(super::super::close());
}

#[test]
fn settings_asked_for_again_reads_a_file_changed_outside() {
    let _serial = serial();
    let app = fake("changed");
    let window = open(&app, None);
    let mut outside = lock(&app.config).clone();
    outside.sets[0].slots[0].label = "Outside".to_owned();
    store::save(&app.dir, &outside).expect("outside");
    open(&app, None);
    until("the new name", || {
        text(labelled(window, "Name")) == "Outside"
    });
    let _ = super::super::close();
}

#[test]
fn settings_asked_for_again_keeps_what_can_be_undone() {
    let _serial = serial();
    let app = fake("again");
    let window = open(&app, None);
    let first = shape(&app.config());
    add(window, &app, "Text");
    sleep(Duration::from_millis(700));
    open(&app, None);
    sleep(Duration::from_millis(500));
    click(window, "Undo");
    click(window, "Undo");
    // Deleting, adding and moving are a step each.
    click(window, "Undo");
    until("both undone", || shape(&app.config()) == first);
    let _ = super::super::close();
}

#[test]
fn quit_while_a_folder_dialog_is_open() {
    let _serial = serial();
    let app = fake("dialog");
    let window = open(&app, None);
    add(window, &app, "File or folder");
    click(window, "Browse folder...");
    until("the dialog", || dialog_of(window).is_some());
    // WM_CLOSE. The window stays until its dialog is gone, and then follows.
    send(window, 0x10, 0, 0);
    assert!(open_window(window));
    until("the window to close", || !open_window(window));
    assert!(super::super::close());
    let window = open(&app, None);
    add(window, &app, "File or folder");
    click(window, "Browse folder...");
    until("the dialog", || dialog_of(window).is_some());
    assert!(super::super::close());
    let again = open(&app, None);
    assert!(named(again, "Undo").is_some());
    let _ = super::super::close();
}

#[test]
fn a_drop_on_another_page_changes_nothing() {
    let _serial = serial();
    let app = fake("elsewhere");
    let window = open(&app, None);
    free(window, &app, 5);
    let before = shape(&app.config());
    let at = slot_at(window, 5);
    general(window);
    drop_at(window, r"C:\Menu\Sketcher.lnk", at);
    sleep(Duration::from_millis(700));
    assert_eq!(shape(&app.config()), before);
    let _ = super::super::close();
}

#[test]
fn a_drag_takes_only_escape_and_deletes_only_on_the_bin() {
    let _serial = serial();
    let app = fake("carried");
    let window = open(&app, None);
    let before = shape(&app.config());
    press(canvas(window), slot_at(window, 2));
    move_to(window, slot_at(window, 3));
    key(canvas(window), 0x2e);
    sleep(Duration::from_millis(300));
    assert_eq!(shape(&app.config()), before);
    let off = centre(named(window, "Undo").expect("Undo"));
    move_to(window, off);
    release(window, off);
    sleep(Duration::from_millis(500));
    assert_eq!(shape(&app.config()), before);
    let _ = super::super::close();
}

#[test]
fn an_own_icon_is_removed_with_nothing_borrowed() {
    let _serial = serial();
    let app = fake("forget");
    // The list of own icons is read as the window opens.
    app.own.store(1, Ordering::SeqCst);
    let window = open(&app, None);
    app.own.store(window.0 as isize, Ordering::SeqCst);
    add(window, &app, "App");
    click(window, "Change icon");
    let grid = labelled(window, "Your own icons");
    send(grid, 0x186, 0, 0);
    key(grid, 0x2e);
    until("removed", || lock(&app.reentrant).is_some());
    assert_eq!(*lock(&app.reentrant), Some(false));
    let _ = super::super::close();
}

/// GDI and USER handles stay flat. Private bytes may grow: the heap and the folder dialog keep what
/// they loaded, and measured over 60 rounds the growth levels off. 30 rounds grew by 1 to 4 MB.
#[test]
fn thirty_rounds_of_drop_dialog_and_import_leak_nothing() {
    let _serial = serial();
    let app = fake("rounds");
    let art = app.dir.join("art.svg");
    fs::write(&art, r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#).expect("art");
    let art = art.to_string_lossy().into_owned();
    let folder = app.dir.to_string_lossy().into_owned();
    let round = || {
        store::save(&app.dir, &defaults()).expect("defaults");
        *lock(&app.config) = defaults();
        let window = open(&app, None);
        free(window, &app, 5);
        drop_at(window, &folder, slot_at(window, 5));
        click(window, "Browse folder...");
        until("the dialog", || dialog_of(window).is_some());
        post(dialog_of(window).expect("dialog"), 0x10, 0, 0);
        until("no dialog", || dialog_of(window).is_none());
        let button = button(window, "Change icon").expect("icon button");
        drop_at(window, &art, centre(button));
        sleep(Duration::from_millis(200));
        assert!(super::super::close());
    };
    for _ in 0..3 {
        round();
    }
    sleep(Duration::from_secs(3));
    let (start, bytes) = (objects(), private_bytes());
    println!(
        "rounds start: gdi={} user={} private={bytes}",
        start.0, start.1
    );
    for _ in 0..30 {
        round();
    }
    sleep(Duration::from_secs(3));
    let (end, after) = (objects(), private_bytes());
    println!("rounds end: gdi={} user={} private={after}", end.0, end.1);
    assert!(
        after <= bytes + 10_000_000,
        "private bytes {bytes} -> {after}"
    );
    assert!(
        end.0 <= start.0 + 20 && end.1 <= start.1 + 20,
        "{start:?} to {end:?}"
    );
}

#[test]
fn a_half_typed_site_is_not_asked_when_the_window_is_left_or_closed() {
    let _serial = serial();
    let app = fake("away");
    let window = open(&app, None);
    add(window, &app, "Website");
    lock(&app.asked).clear();
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://exa");
    // Another program takes the keyboard.
    send(window, 0x6, 0, 0);
    send(window, APP_BLUR, 0, 0);
    sleep(Duration::from_millis(700));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    // Back, and the field is left: now it is asked.
    send(window, 0x6, 1, 0);
    until("the field again", || focused(window) == field);
    key(field, 0x9);
    until("the request", || !lock(&app.asked).is_empty());
    lock(&app.asked).clear();
    // The reason for no icon makes the form again, and the field with it.
    until("the reason", || {
        named(window, "This one has no icon.").is_some()
    });
    let field = labelled(window, "Address");
    // Closed while typing: nothing is asked, and the text is saved.
    focus_on(window, field);
    type_in(field, "https://exam");
    post(window, 0x10, 0, 0);
    until("the window to close", || !open_window(window));
    assert!(super::super::close());
    sleep(Duration::from_millis(500));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    assert!(String::from_utf8_lossy(&file(&app)).contains("https://exam"));
}

#[test]
fn quit_is_called_off_when_the_edit_it_asked_about_is_saved() {
    let _serial = serial();
    let app = fake("halfway");
    let window = open(&app, None);
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    let quit = std::thread::spawn(super::super::close);
    until("the question", || named(window, "Keep editing").is_some());
    type_in(labelled(window, "Name"), "Good");
    until("Quit to be called off", || quit.is_finished());
    assert!(!quit.join().expect("quit"));
    assert!(open_window(window));
    let _ = super::super::close();
}

#[test]
fn a_half_typed_site_is_not_asked_while_closing_is_in_question() {
    let _serial = serial();
    let app = fake("asked");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    free(window, &app, 5);
    click_wheel(window, slot_at(window, 5));
    click(window, "Website");
    until("the second site", || app.config().sets[0].slots.len() == 8);
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://exa");
    key(field, 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    sleep(Duration::from_millis(1000));
    assert_eq!(*lock(&app.asked), Vec::<String>::new());
    discard();
}

#[test]
fn what_waits_for_its_icon_is_asked_after_keep_editing() {
    let _serial = serial();
    let app = fake("kept");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    free(window, &app, 5);
    sleep(Duration::from_millis(700));
    lock(&app.asked).clear();
    // Closed before the save that would ask.
    drop_at(window, "https://example.org", slot_at(window, 5));
    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Keep editing");
    until("the request", || !lock(&app.asked).is_empty());
    discard();
}

#[test]
fn quit_waits_when_a_save_leaves_the_refused_text() {
    let _serial = serial();
    let app = fake("still");
    let window = open(&app, None);
    add(window, &app, "Website");
    type_in(labelled(window, "Address"), "https:/");
    let quit = std::thread::spawn(super::super::close);
    until("the question", || named(window, "Keep editing").is_some());
    // Another edit is saved; the refused address is still not.
    type_in(labelled(window, "Name"), "Other");
    until("the save", || {
        String::from_utf8_lossy(&file(&app)).contains("Other")
    });
    sleep(Duration::from_millis(500));
    assert!(named(window, "Keep editing").is_some());
    assert!(!quit.is_finished());
    click(window, "Close without saving");
    assert!(quit.join().expect("quit"));
}

#[test]
fn a_host_changed_and_closed_at_once_saves_no_old_site_icon() {
    let _serial = serial();
    let app = fake("oldsite");
    let mut config = defaults();
    let mut item = super::super::form::Tile::Website.slot();
    item.icon = "auto:0123456789abcdef".to_owned();
    config.sets[0].slots[0] = item;
    store::save(&app.dir, &config).expect("config");
    *lock(&app.config) = config;
    let window = open(&app, None);
    send(window, 0x6, 1, 0);
    let field = labelled(window, "Address");
    focus_on(window, field);
    type_in(field, "https://other.example");
    post(window, 0x10, 0, 0);
    until("the window to close", || !open_window(window));
    assert!(super::super::close());
    let saved = String::from_utf8_lossy(&file(&app)).into_owned();
    assert!(saved.contains("https://other.example"));
    assert!(!saved.contains("auto:0123456789abcdef"));
}

#[test]
fn every_icon_of_the_grid_is_reached_by_wheel_and_keys() {
    let _serial = serial();
    let app = fake("grid");
    let window = open(&app, Some(96));
    add(window, &app, "App");
    click(window, "Change icon");
    let grid = labelled(window, "Icons");
    let count = send(grid, 0x18b, 0, 0);
    // The keys: End and Home.
    send(grid, 0x100, 0x23, 0);
    assert_eq!(send(grid, 0x188, 0, 0), count - 1);
    send(grid, 0x100, 0x24, 0);
    assert_eq!(send(grid, 0x188, 0, 0), 0);
    // The wheel, to the end, then a click on the last cell.
    for _ in 0..200 {
        send(grid, 0x20a, 0xff88_0000, 0);
    }
    let mut area = RECT::default();
    // SAFETY: the out pointer is valid.
    unsafe { GetClientRect(grid, &mut area) }.expect("area");
    let cell = 42;
    let (columns, rows) = (area.right as isize / cell, area.bottom as isize / cell);
    let top = (count + columns - 1) / columns - rows;
    let x = (count - 1) % columns * (area.right as isize / columns) + 5;
    let y = ((count - 1) / columns - top) * cell + 5;
    send(grid, 0x201, 1, (y << 16) | x);
    let last = whirl_app::settings_ui::builtin_icons()
        .last()
        .map(|i| i.name.clone())
        .unwrap_or_default();
    until("the last icon", || {
        app.config().sets[0]
            .slots
            .first()
            .is_some_and(|s| s.icon == last)
    });
    let _ = super::super::close();
}

/// WM_GETICON answers only what the window was given itself, from resource 1 of the program.
/// A test binary has no resources; the installed program is checked by `e2e/package-check.ps1`.
#[test]
fn the_window_carries_the_icon_of_the_program_if_there_is_one() {
    let _serial = serial();
    let app = fake("icon");
    let window = open(&app, None);
    // SAFETY: resource 1 of this program, if it has one.
    let own = unsafe {
        LoadImageW(
            Some(GetModuleHandleW(None).expect("module").into()),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTCOLOR,
        )
    }
    .is_ok();
    println!("icon resource in the test binary: {own}");
    for which in [0, 1] {
        assert_eq!(send(window, 0x7f, which, 0) != 0, own, "{which}");
    }
    let _ = super::super::close();
}
