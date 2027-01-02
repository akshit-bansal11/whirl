use super::*;

#[test]
fn escape_and_tab_leave_the_paste_field() {
    let _serial = serial();
    let app = fake("paste");
    let window = open(&app, None);
    add(window, &app, "Text");
    until("the field", || labelled_now(window, "Text to paste"));
    // An empty name cannot be saved.
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());
    let field = labelled(window, "Text to paste");
    focus_on(window, field);
    // Escape closes the window, which asks first here. Escape again goes back to editing.
    key(field, 0x1b);
    until("the question", || named(window, "Keep editing").is_some());
    key(named(window, "Keep editing").expect("keep"), 0x1b);
    until("the question to go", || {
        named(window, "Keep editing").is_none()
    });
    let field = labelled(window, "Text to paste");
    focus_on(window, field);
    key(field, 0x9);
    until("Tab to leave", || focused(window) != field);
    discard();
}

pub(super) fn open_window(window: HWND) -> bool {
    // SAFETY: a stale handle is only asked about.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
}

#[test]
fn escape_closes_from_any_page_and_field_and_keeps_the_edit() {
    let _serial = serial();
    let app = fake("escape");

    // At once after typing: the pending edit is written first.
    let window = open(&app, None);
    let field = labelled(window, "Name");
    focus_on(window, field);
    type_in(field, "AtEscape");
    key(field, 0x1b);
    until("the window to close", || !open_window(window));
    assert_eq!(label_of(&store::load(&app.dir).config), "AtEscape");
    assert!(super::super::close());

    // Another page. In the shortcut field Escape only leaves recording.
    let window = open(&app, None);
    general(window);
    let shortcut = labelled(window, "Open Whirl with");
    focus_on(window, shortcut);
    key(shortcut, 0x1b);
    until("the field to be left", || focused(window) != shortcut);
    sleep(Duration::from_millis(300));
    assert!(open_window(window), "recording: the window closed");
    key(focused(window), 0x1b);
    until("the window to close", || !open_window(window));
    assert!(super::super::close());
}

fn label_of(c: &Config) -> String {
    c.sets[0]
        .slots
        .first()
        .map(|s| s.label.clone())
        .unwrap_or_default()
}

#[test]
fn an_edit_that_cannot_be_saved_is_asked_about() {
    let _serial = serial();
    let app = fake("ask");
    let window = open(&app, None);
    type_in(labelled(window, "Name"), "");
    until("the refusal", || named(window, "Not saved").is_some());

    // Tray Quit: it asks, with "Keep editing" focused, and Quit is called off.
    let quit = std::thread::spawn(super::super::close);
    until("the question", || named(window, "Keep editing").is_some());
    let keep = named(window, "Keep editing").expect("keep");
    assert_eq!(focused(window), keep);
    click(window, "Keep editing");
    assert!(!quit.join().expect("quit"));
    until("the question to go", || {
        named(window, "Keep editing").is_none()
    });

    // Windows shutting down: nothing is asked, and the last valid edit is written.
    type_in(labelled(window, "Name"), "Good");
    // The form is made again when the error under the field goes.
    until("the error to go", || {
        named(window, "must be 1 to 10 characters").is_none()
    });
    type_in(labelled(window, "Name"), "");
    send(window, 0x11, 0, 0);
    assert_eq!(label_of(&store::load(&app.dir).config), "Good");
    assert!(named(window, "Keep editing").is_none());

    post(window, 0x10, 0, 0);
    until("the question", || named(window, "Keep editing").is_some());
    click(window, "Close without saving");
    assert!(super::super::close());
    assert_eq!(label_of(&store::load(&app.dir).config), "Good");
}

pub(super) fn general(window: HWND) {
    click(window, "General");
    until("the General page", || {
        button(window, "Reset wheels...").is_some()
    });
}

pub(super) fn converter(window: HWND) {
    click(window, "Converter");
}

#[test]
fn a_held_key_and_a_second_click_do_nothing() {
    let _serial = serial();
    let app = fake("repeat");
    let window = open(&app, None);
    click(window, "+ New wheel");
    until("the question", || button(window, "Everyday").is_some());
    let add = button(window, "Everyday").expect("add");
    focus_on(window, add);
    // Bit 30: the key was down already.
    post(add, 0x100, 0xd, 0x401c_0001);
    sleep(Duration::from_millis(500));
    assert_eq!(app.config().sets.len(), 2, "a held Enter pressed");
    key(add, 0xd);
    until("Enter", || app.config().sets.len() == 3);
    let _ = super::super::close();
}

#[test]
fn the_converter_page_stores_what_differs_from_the_default() {
    let _serial = serial();
    let app = fake("converter");
    app.slow.store(true, Ordering::SeqCst);
    let window = open(&app, None);
    converter(window);
    until("the wait", || {
        named(window, "Reading the options").is_some()
    });
    app.slow.store(false, Ordering::SeqCst);
    click(window, "All options");
    until("the options", || {
        button(window, "JPG: Remove information").is_some()
    });
    click(window, "JPG: Remove information");
    until("the choice to be stored", || {
        app.config().convert.get("jpg.strip") == Some(&true.into())
    });
    click(window, "JPG: Remove information");
    until("the default to be left out", || {
        app.config().convert.is_empty()
    });
    // The usual four, at the top.
    click(window, "Remove photo location and camera info");
    until("no metadata", || {
        app.config().convert.get("picture.metadata") == Some(&false.into())
    });
    pick(labelled(window, "Picture quality"), 2);
    until("small files", || {
        app.config().convert.get("jpg.quality") == Some(&55.into())
    });
    pick(labelled(window, "Video size"), 1);
    until("720p", || {
        app.config().convert.get("media.max_height") == Some(&"720".into())
    });
    let _ = super::super::close();
}

#[test]
fn an_open_list_changes_nothing_until_accepted() {
    let _serial = serial();
    let app = fake("list");
    let window = open(&app, None);
    add(window, &app, "Windows");
    let list = labelled(window, "Does what?");
    focus_on(window, list);
    let before = app.config().clone();
    let row = || send(list, 0x147, 0, 0);
    let was = row();
    // Open, one row down, Escape.
    send(list, 0x14f, 1, 0);
    key(list, 0x28);
    until("the row", || row() == was + 1);
    sleep(Duration::from_millis(500));
    assert!(*app.config() == before, "browsing changed the slot");
    key(list, 0x1b);
    until("the list to close", || send(list, 0x157, 0, 0) == 0);
    until("the old row", || row() == was);
    assert!(*app.config() == before, "Escape changed the slot");
    sleep(Duration::from_millis(300));
    assert!(open_window(window), "Escape in a list closed the window");
    // The same, with Enter.
    send(list, 0x14f, 1, 0);
    key(list, 0x28);
    until("the row", || row() == was + 1);
    key(list, 0xd);
    until("the choice", || *app.config() != before);
    let _ = super::super::close();
}

#[test]
fn the_keyboard_comes_back_to_where_it_was() {
    let _serial = serial();
    let app = fake("activate");
    let window = open(&app, None);
    let add = button(window, "+ New wheel").expect("add");
    focus_on(window, add);
    // Away and back.
    send(window, 0x6, 0, 0);
    send(window, APP_BLUR, 0, 0);
    send(window, 0x6, 1, 0);
    assert_eq!(focused(window), add);
    let _ = super::super::close();
}

#[test]
fn saved_and_errors_are_announced() {
    let _serial = serial();
    let app = fake("say");
    let window = open(&app, None);
    lock(&window::SAID).clear();
    let said = |part: &str| lock(&window::SAID).iter().any(|s| s.contains(part));
    type_in(labelled(window, "Name"), "Spoken");
    until("Saved", || said("Saved"));
    type_in(labelled(window, "Name"), "");
    until("the error", || {
        said("Not saved") && said("must be 1 to 10 characters")
    });
    type_in(labelled(window, "Name"), "Fixed");
    until("the fix", || label_of(&app.config()) == "Fixed");
    // What is selected is said too.
    wheel_key(window, 0x27, false);
    until("the item", || said("Item 2 of 8, "));
    let _ = super::super::close();
}
