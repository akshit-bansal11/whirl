use super::*;

extern "C-unwind" fn pick_icon_action(_: *mut AnyObject, _: Sel, sender: Id) {
    guard(|| with(|win| wheelview::pick_icon(win, sender)));
}

fn escape() {
    with(|win| {
        if !win.sheet.get() && !wheelview::cancel(win) {
            act(win, Session::escape);
        }
    });
}

/// The window was asked to close: the session saves, or asks first.
pub(super) fn should_close(win: &Rc<Win>) {
    if win.sheet.get() {
        return;
    }
    // Ends a composition and hands over what was typed.
    focus(win, None);
    act(win, Session::close_request);
}

extern "C-unwind" fn pressed_action(_: *mut AnyObject, _: Sel, sender: Id) {
    // SAFETY: the control that sent the action is alive during the call.
    guard(|| {
        if let Some(sender) = unsafe { sender.as_ref() } {
            with(|win| pressed(win, sender));
        }
    });
}

extern "C-unwind" fn text_changed(_: *mut AnyObject, _: Sel, notification: Id) {
    guard(|| {
        // SAFETY: the notification of a text field.
        let control: Id = unsafe { msg_send![notification, object] };
        with(|win| typed(win, control));
    });
}

extern "C-unwind" fn text_ended(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| {
        with(|win| {
            // AppKit leaves a field being edited alone when another program takes over, so
            // one that ends was left.
            act(win, |session| session.field_left(Keyboard::Ours(None)));
            // The field shows what was kept.
            later(refresh);
        });
    });
}

extern "C-unwind" fn text_command(
    _: *mut AnyObject,
    _: Sel,
    control: Id,
    view: Id,
    command: Sel,
) -> Bool {
    Bool::new(guard(|| {
        if command == sel!(cancelOperation:) {
            escape();
            return true;
        }
        if command == sel!(insertNewline:) {
            let mut taken = false;
            with(|win| {
                // SAFETY: our own text field.
                let lines: bool = unsafe {
                    let cell: Id = msg_send![control, cell];
                    msg_send![cell, wraps]
                };
                if lines {
                    // SAFETY: the view the text is edited in.
                    unsafe {
                        let _: () = msg_send![view, insertNewlineIgnoringFieldEditor: control];
                    }
                    taken = true;
                } else {
                    act(win, Session::enter_field);
                }
            });
            return taken;
        }
        false
    }))
}

/// Command+Z in a field is the field's own; anywhere else it is the session's.
fn undo_or_redo(redo: bool) {
    with(|win| {
        if let Some(editor) = editor(win) {
            // SAFETY: the view being edited in and its own undo manager.
            unsafe {
                let manager: Id = msg_send![editor, undoManager];
                if redo {
                    let _: () = msg_send![manager, redo];
                } else {
                    let _: () = msg_send![manager, undo];
                }
            }
        } else if !redo && !win.sheet.get() {
            act(win, Session::undo);
        }
    });
}

extern "C-unwind" fn undo_action(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| undo_or_redo(false));
}

extern "C-unwind" fn redo_action(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| undo_or_redo(true));
}

extern "C-unwind" fn quit_action(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| {
        if let Some(app) = ui::app()
            && !app.quitting()
        {
            app.set_quitting(true);
            app.post(whirl_app::session::converting::quit);
        }
    });
}

extern "C-unwind" fn close_asked(_: *mut AnyObject, _: Sel, _: Id) -> Bool {
    guard(|| with(should_close));
    // The session closes it, once all is saved.
    Bool::NO
}

extern "C-unwind" fn resized(_: *mut AnyObject, _: Sel, _: Id) {
    guard(|| with(|win| lay_out(win)));
}

/// Logging out ends the program without asking the window: the last valid edit is written.
extern "C-unwind" fn terminating(_: *mut AnyObject, _: Sel, _: Id) -> usize {
    guard(|| with(|win| act(win, Session::shutdown)));
    // Terminate now.
    1
}

extern "C-unwind" fn cancel_operation(_: *mut AnyObject, _: Sel, _: Id) {
    guard(escape);
}

extern "C-unwind" fn window_key(this: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        let mut taken = false;
        with(|win| taken = wheel_key(win, event));
        if !taken {
            // SAFETY: hands the event on to the class above.
            unsafe {
                let _: () = msg_send![super(&*this, class!(NSWindow)), keyDown: event];
            }
        }
    });
}

/// Tab can reach what is scrolled out of sight: it is brought into it.
extern "C-unwind" fn first_changed(this: *mut AnyObject, _: Sel, responder: Id) -> Bool {
    // SAFETY: the class above does the change; a view can be scrolled to.
    unsafe {
        let changed: bool =
            msg_send![super(&*this, class!(NSWindow)), makeFirstResponder: responder];
        if changed && !responder.is_null() {
            let view: bool = msg_send![responder, isKindOfClass: class!(NSView)];
            if view {
                let bounds: NSRect = msg_send![responder, bounds];
                let _: bool = msg_send![responder, scrollRectToVisible: bounds];
            }
        }
        Bool::new(changed)
    }
}

type Action = extern "C-unwind" fn(*mut AnyObject, Sel, Id);
type Answer = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> Bool;

pub(super) fn window_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    controls::subclass(&CLASS, c"WhirlSettingsWindow", class!(NSWindow), |class| {
        // SAFETY: each has the arguments and the result of the method it takes the place of.
        unsafe {
            class.add_method(sel!(cancelOperation:), cancel_operation as Action);
            class.add_method(sel!(keyDown:), window_key as Action);
            class.add_method(sel!(makeFirstResponder:), first_changed as Answer);
        }
    })
}

/// What the controls, the menu and the window report to.
pub(super) fn target_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    controls::subclass(&CLASS, c"WhirlSettingsTarget", class!(NSObject), |class| {
        type Command = extern "C-unwind" fn(*mut AnyObject, Sel, Id, Id, Sel) -> Bool;
        type Terminate = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> usize;
        // SAFETY: the signatures AppKit calls an action and these delegate methods with.
        unsafe {
            class.add_method(sel!(act:), pressed_action as Action);
            class.add_method(sel!(pickIcon:), pick_icon_action as Action);
            class.add_method(sel!(undoAny:), undo_action as Action);
            class.add_method(sel!(redoAny:), redo_action as Action);
            class.add_method(sel!(quitSettings:), quit_action as Action);
            class.add_method(sel!(controlTextDidChange:), text_changed as Action);
            class.add_method(sel!(controlTextDidEndEditing:), text_ended as Action);
            class.add_method(
                sel!(control:textView:doCommandBySelector:),
                text_command as Command,
            );
            class.add_method(sel!(windowShouldClose:), close_asked as Answer);
            class.add_method(sel!(windowDidResize:), resized as Action);
            class.add_method(sel!(applicationShouldTerminate:), terminating as Terminate);
        }
    })
}

/// The menu bar while the window is open. Without an Edit menu a field has no copy and paste.
pub(super) fn menu(target: &AnyObject) -> Obj {
    // SAFETY: new menus and their items, on the main thread.
    unsafe {
        let bar: Obj = msg_send![class!(NSMenu), new];
        let submenu = |title: &str, entries: &[(&str, Sel, &str, bool)]| {
            let menu: Obj = msg_send![class!(NSMenu), new];
            let _: () = msg_send![&*menu, setTitle: &*ns(title)];
            for &(title, action, key, ours) in entries {
                let item: Obj = msg_send![class!(NSMenuItem), new];
                let _: () = msg_send![&*item, setTitle: &*ns(title)];
                let _: () = msg_send![&*item, setAction: action];
                let _: () = msg_send![&*item, setKeyEquivalent: &*ns(key)];
                // Without one it goes to what has the keyboard.
                if ours {
                    let _: () = msg_send![&*item, setTarget: target];
                }
                let _: () = msg_send![&*menu, addItem: &*item];
            }
            let holder: Obj = msg_send![class!(NSMenuItem), new];
            let _: () = msg_send![&*holder, setSubmenu: &*menu];
            let _: () = msg_send![&*bar, addItem: &*holder];
        };
        submenu("Whirl", &[("Quit Whirl", sel!(quitSettings:), "q", true)]);
        submenu("File", &[("Close Window", sel!(performClose:), "w", false)]);
        submenu(
            "Edit",
            &[
                ("Undo", sel!(undoAny:), "z", true),
                ("Redo", sel!(redoAny:), "Z", true),
                ("Cut", sel!(cut:), "x", false),
                ("Copy", sel!(copy:), "c", false),
                ("Paste", sel!(paste:), "v", false),
                ("Select All", sel!(selectAll:), "a", false),
            ],
        );
        bar
    }
}

/// With `regular` the app has a Dock icon and a menu bar, and its window gets the keyboard.
pub(super) fn set_regular(regular: bool, menu: Option<&AnyObject>, delegate: Option<&AnyObject>) {
    let pointer = |o: Option<&AnyObject>| o.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: the shared application. 0 is a regular app, 1 one of the menu bar only.
    unsafe {
        let application: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![application, setMainMenu: pointer(menu)];
        let _: () = msg_send![application, setDelegate: pointer(delegate)];
        let _: bool = msg_send![application, setActivationPolicy: isize::from(!regular)];
    }
}
