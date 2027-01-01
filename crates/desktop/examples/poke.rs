//! The hand of the person, for the run that drives the app: posts keys and mouse events, and is
//! "another program" that drags a file. Posting needs Accessibility, which a shell on a runner
//! has and the app does not.
//!
//! `poke move:x:y down:x:y drag:x:y up:x:y kd:code:flags ku:code:flags tap:code:flags sleep:ms`
//! `poke rdown:x:y rup:x:y` is the right button, `cdown`/`cup` a Control click.
//! `poke source <file> <where-to-say-where-it-is> <seconds>`
//! `poke secure <where-to-keep-what-is-typed> <seconds>`, `poke value`, `poke over <program>`
//! `poke type:text` types it. `poke ax <pid> dump|unnamed|menu` and `ax <pid> at <name> [role]`
//! read the app as a screen reader does.

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use objc2::runtime::{AnyObject, Bool, ClassBuilder, Sel};
    use objc2::{class, msg_send, sel};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

    type Id = *mut AnyObject;
    type Ref = *const c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreateKeyboardEvent(source: Ref, code: u16, down: bool) -> Ref;
        fn CGEventCreateMouseEvent(source: Ref, kind: u32, at: NSPoint, button: u32) -> Ref;
        fn CGEventSetFlags(event: Ref, flags: u64);
        fn CGEventPost(tap: u32, event: Ref);
        fn CGEventCreateScrollWheelEvent(
            source: Ref,
            unit: u32,
            wheels: u32,
            first: i32,
            ...
        ) -> Ref;
        fn CGEventKeyboardSetUnicodeString(event: Ref, length: usize, units: *const u16);
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> Ref;
        fn AXUIElementPerformAction(element: Ref, action: Ref) -> i32;
        fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> bool;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: Ref);
    }
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    fn key(code: u16, down: bool, flags: u64) {
        // SAFETY: an event made, posted and released.
        unsafe {
            let event = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
            CGEventSetFlags(event, flags);
            CGEventPost(0, event);
            CFRelease(event);
        }
    }

    fn mouse(kind: u32, x: f64, y: f64) {
        flagged(kind, x, y, 0);
    }

    fn flagged(kind: u32, x: f64, y: f64, flags: u64) {
        // SAFETY: as above.
        unsafe {
            // The right button is 1, the left one 0.
            let button = u32::from(matches!(kind, 3 | 4));
            let event = CGEventCreateMouseEvent(std::ptr::null(), kind, NSPoint::new(x, y), button);
            if flags != 0 {
                CGEventSetFlags(event, flags);
            }
            CGEventPost(0, event);
            CFRelease(event);
        }
    }

    fn type_text(value: &str) {
        for unit in value.encode_utf16() {
            for down in [true, false] {
                // SAFETY: an event made, given one character, posted and released.
                unsafe {
                    let event = CGEventCreateKeyboardEvent(std::ptr::null(), 0, down);
                    CGEventSetFlags(event, 0);
                    CGEventKeyboardSetUnicodeString(event, 1, &unit);
                    CGEventPost(0, event);
                    CFRelease(event);
                }
            }
            sleep(Duration::from_millis(60));
        }
    }

    fn step(step: &str) {
        if let Some(value) = step.strip_prefix("type:") {
            return type_text(value);
        }
        if let Some(lines) = step.strip_prefix("scroll:") {
            // SAFETY: an event made, posted and released; unit 1 is lines, with one wheel.
            unsafe {
                let event = CGEventCreateScrollWheelEvent(
                    std::ptr::null(),
                    1,
                    1,
                    lines.parse().unwrap_or(0),
                );
                CGEventPost(0, event);
                CFRelease(event);
            }
            return sleep(Duration::from_millis(500));
        }
        let mut parts = step.split(':');
        let what = parts.next().unwrap_or_default();
        let n: Vec<f64> = parts.filter_map(|p| p.parse().ok()).collect();
        let at = |i: usize| n.get(i).copied().unwrap_or(0.0);
        let (code, flags) = (at(0) as u16, at(1) as u64);
        match what {
            "move" => mouse(5, at(0), at(1)),
            "down" => mouse(1, at(0), at(1)),
            "drag" => mouse(6, at(0), at(1)),
            "up" => mouse(2, at(0), at(1)),
            "rdown" => mouse(3, at(0), at(1)),
            "rup" => mouse(4, at(0), at(1)),
            // With Control held.
            "cdown" => flagged(1, at(0), at(1), 1 << 18),
            "cup" => flagged(2, at(0), at(1), 1 << 18),
            "kd" => key(code, true, flags),
            "ku" => key(code, false, flags),
            "tap" => {
                key(code, true, flags);
                sleep(Duration::from_millis(40));
                key(code, false, flags);
            }
            "sleep" => {}
            _ => panic!("unknown step {step}"),
        }
        let wait = if what == "sleep" { at(0) as u64 } else { 80 };
        sleep(Duration::from_millis(wait));
    }

    fn ns(text: &str) -> objc2::rc::Retained<NSString> {
        NSString::from_str(text)
    }

    static FILE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

    extern "C-unwind" fn mouse_down(this: *mut AnyObject, _: Sel, event: Id) {
        let Some(file) = FILE.get() else {
            return;
        };
        // SAFETY: a drag of one file URL, started by the view that got the press.
        unsafe {
            let url: Id = msg_send![class!(NSURL), fileURLWithPath: &*ns(file)];
            let item: Id = msg_send![class!(NSDraggingItem), alloc];
            let item: Id = msg_send![item, initWithPasteboardWriter: url];
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(32.0, 32.0));
            let image: Id = msg_send![class!(NSImage), imageNamed: &*ns("NSApplicationIcon")];
            let _: () = msg_send![item, setDraggingFrame: rect, contents: image];
            let items: Id = msg_send![class!(NSArray), arrayWithObject: item];
            let _: Id =
                msg_send![this, beginDraggingSessionWithItems: items, event: event, source: this];
        }
    }

    extern "C-unwind" fn mask(_: *mut AnyObject, _: Sel, _: Id, _: isize) -> usize {
        1
    }

    extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel, _: Id) -> Bool {
        Bool::YES
    }

    fn source(file: &str, at: &str, seconds: f64) {
        let _ = FILE.set(file.to_owned());
        let mut view = ClassBuilder::new(c"SourceView", class!(NSView)).expect("class");
        // SAFETY: each function has the signature of its selector; AppKit objects made on the
        // main thread and kept until the process ends.
        unsafe {
            view.add_method(
                sel!(mouseDown:),
                mouse_down as extern "C-unwind" fn(_, _, _),
            );
            view.add_method(
                sel!(acceptsFirstMouse:),
                yes as extern "C-unwind" fn(_, _, _) -> _,
            );
            view.add_method(
                sel!(draggingSession:sourceOperationMaskForDraggingContext:),
                mask as extern "C-unwind" fn(_, _, _, _) -> _,
            );
            let class = view.register();
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: bool = msg_send![app, setActivationPolicy: 0isize];
            let rect = NSRect::new(NSPoint::new(20.0, 100.0), NSSize::new(200.0, 200.0));
            let window: Id = msg_send![class!(NSWindow), alloc];
            let window: Id = msg_send![window, initWithContentRect: rect, styleMask: 1usize, backing: 2usize, defer: false];
            let view: Id = msg_send![class, alloc];
            let view: Id = msg_send![view, initWithFrame: rect];
            let _: () = msg_send![window, setContentView: view];
            let _: () = msg_send![window, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![app, activateIgnoringOtherApps: true];
            let screen: Id = msg_send![class!(NSScreen), mainScreen];
            let frame: NSRect = msg_send![screen, frame];
            // Where the middle of the window is, from the top left.
            std::fs::write(at, format!("120 {}\n", frame.size.height - 200.0)).expect("write");
            let _: () = msg_send![app, finishLaunching];
            serve(app, seconds, || {});
        }
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateSystemWide() -> Ref;
        fn AXUIElementCopyAttributeValue(element: Ref, attribute: Ref, value: *mut Ref) -> i32;
    }

    fn attribute(element: Ref, name: &str) -> Option<Ref> {
        let name = ns(name);
        let mut value: Ref = std::ptr::null();
        // SAFETY: a live element and a string; the program ends soon after, so nothing is
        // released.
        let status = unsafe {
            AXUIElementCopyAttributeValue(element, std::ptr::from_ref(&*name).cast(), &mut value)
        };
        (status == 0 && !value.is_null()).then_some(value)
    }

    /// Writes what the field with the keyboard holds, as a test reads it.
    fn value() {
        // SAFETY: the element of the whole system.
        let system = unsafe { AXUIElementCreateSystemWide() };
        let held = attribute(system, "AXFocusedUIElement").and_then(|e| attribute(e, "AXValue"));
        if let Some(held) = held {
            // SAFETY: the value of a text field is a string.
            let held = unsafe { &*held.cast::<NSString>() };
            std::io::Write::write_all(&mut std::io::stdout(), held.to_string().as_bytes())
                .expect("write");
        }
    }

    /// A window whose password field takes the keyboard after 12 seconds, so that a shortcut pressed
    /// before still arrives. What it holds is kept in `out`.
    fn secure(out: &str, seconds: f64) {
        // SAFETY: AppKit objects made on the main thread and kept until the process ends.
        unsafe {
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: bool = msg_send![app, setActivationPolicy: 0isize];
            let rect = NSRect::new(NSPoint::new(20.0, 100.0), NSSize::new(200.0, 40.0));
            let window: Id = msg_send![class!(NSWindow), alloc];
            let window: Id = msg_send![window, initWithContentRect: rect, styleMask: 1usize, backing: 2usize, defer: false];
            let field: Id = msg_send![class!(NSSecureTextField), alloc];
            let field: Id = msg_send![field, initWithFrame: rect];
            let content: Id = msg_send![window, contentView];
            let _: () = msg_send![window, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![app, activateIgnoringOtherApps: true];
            let _: () = msg_send![app, finishLaunching];
            let began = Instant::now();
            let mut focused = false;
            serve(app, seconds, || {
                if !focused && began.elapsed() > Duration::from_secs(12) {
                    focused = true;
                    // In the window only now: AppKit gives a field that is there the keyboard at once.
                    let _: () = msg_send![content, addSubview: field];
                    let _: bool = msg_send![window, makeFirstResponder: field];
                }
                let held: Id = msg_send![field, stringValue];
                let held = &*held.cast::<NSString>();
                std::fs::write(out, held.to_string()).expect("write");
            });
        }
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Id;
    }

    /// Says how many of Whirl's windows are on screen, and how many of them lie over a window of
    /// `program`. Items too low to be the wheel, as the one in the menu bar, are not counted.
    fn over(program: &str) {
        // SAFETY: the list of the windows on screen (option 1), front first, as an array of
        // dictionaries of names and numbers. The program ends soon after, so it is not released.
        let windows: Vec<(String, [f64; 4])> = unsafe {
            let list = CGWindowListCopyWindowInfo(1, 0);
            let count: usize = if list.is_null() {
                0
            } else {
                msg_send![list, count]
            };
            (0..count)
                .filter_map(|i| {
                    let window: Id = msg_send![list, objectAtIndex: i];
                    let owner: Id = msg_send![window, objectForKey: &*ns("kCGWindowOwnerName")];
                    let bounds: Id = msg_send![window, objectForKey: &*ns("kCGWindowBounds")];
                    if owner.is_null() || bounds.is_null() {
                        return None;
                    }
                    let of = |key: &str| -> f64 {
                        let number: Id = msg_send![bounds, objectForKey: &*ns(key)];
                        msg_send![number, doubleValue]
                    };
                    let owner = (*owner.cast::<NSString>()).to_string();
                    Some((owner, [of("X"), of("Y"), of("Width"), of("Height")]))
                })
                .collect()
        };
        let meet = |a: &[f64; 4], b: &[f64; 4]| {
            a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
        };
        let (mut found, mut shown, mut covering) = (false, 0, 0);
        for (i, (owner, bounds)) in windows.iter().enumerate() {
            eprintln!("window {owner} {bounds:?}");
            if owner.eq_ignore_ascii_case("whirl") && bounds[3] > 60.0 {
                shown += 1;
                // Front first: what comes after in the list lies under this one.
                if windows[i + 1..]
                    .iter()
                    .any(|(under, at)| under == program && meet(bounds, at))
                {
                    covering += 1;
                }
            }
            found |= owner == program;
        }
        println!("found={found} shown={shown} covering={covering}");
    }

    /// Handles the program's events for `seconds`.
    fn serve(app: Id, seconds: f64, mut each: impl FnMut()) {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            objc2::rc::autoreleasepool(|_| {
                // SAFETY: the loop of the application, on the main thread.
                unsafe {
                    let until: Id =
                        msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.02f64];
                    let event: Id = msg_send![app, nextEventMatchingMask: usize::MAX,
                        untilDate: until, inMode: &*ns("kCFRunLoopDefaultMode"), dequeue: true];
                    if !event.is_null() {
                        let _: () = msg_send![app, sendEvent: event];
                    }
                }
                each();
            });
        }
    }

    fn cf(text: &objc2::rc::Retained<NSString>) -> Ref {
        std::ptr::from_ref::<NSString>(text).cast()
    }

    /// A string or a number as words.
    fn words(value: Ref) -> String {
        let object = value.cast::<AnyObject>().cast_mut();
        // SAFETY: a CoreFoundation string or number is an object with a description, whose
        // bytes are copied at once.
        unsafe {
            let known: bool = msg_send![object, isKindOfClass: class!(NSString)];
            let number: bool = msg_send![object, isKindOfClass: class!(NSNumber)];
            if !known && !number {
                return String::new();
            }
            let text: Id = msg_send![object, description];
            let bytes: *const std::ffi::c_char = msg_send![text, UTF8String];
            std::ffi::CStr::from_ptr(bytes)
                .to_string_lossy()
                .replace('\n', " ")
        }
    }

    fn said(element: Ref, name: &str) -> String {
        attribute(element, name).map(words).unwrap_or_default()
    }

    fn list(element: Ref, name: &str) -> Vec<Ref> {
        let Some(array) = attribute(element, name) else {
            return Vec::new();
        };
        let array = array.cast::<AnyObject>().cast_mut();
        // SAFETY: an array of elements, read within its count.
        unsafe {
            let count: usize = msg_send![array, count];
            (0..count)
                .map(|i| {
                    let item: Id = msg_send![array, objectAtIndex: i];
                    item.cast_const().cast()
                })
                .collect()
        }
    }

    struct Seen {
        element: Ref,
        depth: usize,
        role: String,
        subrole: String,
        name: String,
        value: String,
        at: NSPoint,
        size: NSSize,
    }

    fn walk(element: Ref, depth: usize, out: &mut Vec<Seen>) {
        let role = said(element, "AXRole");
        let value = said(element, "AXValue");
        let name = [said(element, "AXTitle"), said(element, "AXDescription")]
            .into_iter()
            .chain(attribute(element, "AXTitleUIElement").map(|by| said(by, "AXValue")))
            .chain((role == "AXStaticText").then(|| value.clone()))
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        let mut at = NSPoint::new(0.0, 0.0);
        let mut size = NSSize::new(0.0, 0.0);
        // SAFETY: 1 is a point and 2 a size, each written into a value of that kind.
        unsafe {
            if let Some(v) = attribute(element, "AXPosition") {
                AXValueGetValue(v, 1, std::ptr::from_mut(&mut at).cast());
            }
            if let Some(v) = attribute(element, "AXSize") {
                AXValueGetValue(v, 2, std::ptr::from_mut(&mut size).cast());
            }
        }
        // A scroll bar's parts are the system's.
        let bar = role == "AXScrollBar";
        out.push(Seen {
            element,
            depth,
            subrole: said(element, "AXSubrole"),
            role,
            name,
            value,
            at,
            size,
        });
        if !bar && depth < 12 {
            for child in list(element, "AXChildren") {
                walk(child, depth + 1, out);
            }
        }
    }

    fn settings(app: Ref) -> Vec<Seen> {
        let mut out = Vec::new();
        for window in list(app, "AXWindows") {
            if said(window, "AXTitle") == "Whirl Settings" {
                walk(window, 0, &mut out);
            }
        }
        out
    }

    fn press(element: Ref) {
        // SAFETY: a live element.
        unsafe {
            AXUIElementPerformAction(element, cf(&ns("AXPress")));
        }
    }

    /// Ends with 1 when what was asked for is not there.
    fn ax(pid: i32, args: &[String]) {
        // SAFETY: an element for a process, which may be gone.
        let app = unsafe { AXUIElementCreateApplication(pid) };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut out = std::io::stdout().lock();
        use std::io::Write as _;
        match args.as_slice() {
            ["dump"] => {
                for e in settings(app) {
                    let _ = writeln!(
                        out,
                        "{}{} {} name={:?} value={:?} at={},{} {}x{}",
                        "  ".repeat(e.depth),
                        e.role,
                        e.subrole,
                        e.name,
                        e.value,
                        e.at.x,
                        e.at.y,
                        e.size.width,
                        e.size.height
                    );
                }
            }
            // Every control that can be used has a role and a name.
            ["unnamed"] => {
                let all = settings(app);
                let used = |e: &&Seen| {
                    let kind = matches!(
                        e.role.as_str(),
                        "AXButton" | "AXCheckBox" | "AXPopUpButton" | "AXTextField" | "AXTextArea"
                    );
                    // The title bar's own buttons are told apart by what they are.
                    kind && !matches!(
                        e.subrole.as_str(),
                        "AXCloseButton"
                            | "AXMinimizeButton"
                            | "AXZoomButton"
                            | "AXFullScreenButton"
                    )
                };
                let controls: Vec<&Seen> = all.iter().filter(used).collect();
                let _ = writeln!(out, "controls={}", controls.len());
                let mut bad = controls.is_empty();
                for e in controls.iter().filter(|e| e.name.is_empty()) {
                    bad = true;
                    let _ = writeln!(out, "unnamed {} at={},{}", e.role, e.at.x, e.at.y);
                }
                if bad {
                    std::process::exit(1);
                }
            }
            // Where the middle of the first element is whose name starts so.
            ["at", name, rest @ ..] => {
                let role = rest.first().copied();
                let end = Instant::now() + Duration::from_secs(5);
                loop {
                    let found = settings(app).into_iter().find(|e| {
                        e.name.starts_with(name)
                            && role.is_none_or(|r| e.role == r)
                            && e.size.width > 0.0
                    });
                    if let Some(e) = found {
                        let x = e.at.x + e.size.width / 2.0;
                        let y = e.at.y + e.size.height / 2.0;
                        let _ = writeln!(out, "{} {}", x.round(), y.round());
                        return;
                    }
                    if Instant::now() > end {
                        std::process::exit(1);
                    }
                    sleep(Duration::from_millis(250));
                }
            }
            // "Settings" of the item in the menu bar.
            ["menu"] => {
                let Some(bar) = attribute(app, "AXExtrasMenuBar") else {
                    std::process::exit(1);
                };
                let Some(item) = list(bar, "AXChildren").into_iter().next() else {
                    std::process::exit(1);
                };
                press(item);
                sleep(Duration::from_secs(1));
                let mut all = Vec::new();
                walk(item, 0, &mut all);
                let Some(entry) = all.iter().find(|e| e.name == "Settings") else {
                    std::process::exit(1);
                };
                press(entry.element);
            }
            _ => std::process::exit(2),
        }
    }

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.as_slice() {
            [first, file, at, seconds] if first == "source" => {
                source(file, at, seconds.parse().unwrap_or(30.0));
            }
            [first, out, seconds] if first == "secure" => {
                secure(out, seconds.parse().unwrap_or(30.0));
            }
            [first] if first == "value" => value(),
            [first, program] if first == "over" => over(program),
            [first, pid, rest @ ..] if first == "ax" => ax(pid.parse().unwrap_or(0), rest),
            steps => steps.iter().for_each(|s| step(s)),
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
}
