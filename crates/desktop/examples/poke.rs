//! The hand of the person, for the run that drives the app: posts keys and mouse events, and is
//! "another program" that drags a file. Posting needs Accessibility, which a shell on a runner
//! has and the app does not.
//!
//! `poke move:x:y down:x:y drag:x:y up:x:y kd:code:flags ku:code:flags tap:code:flags sleep:ms`
//! `poke source <file> <where-to-say-where-it-is> <seconds>`
//! `poke secure <where-to-keep-what-is-typed> <seconds>`, `poke value`, `poke over <program>`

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
        // SAFETY: as above.
        unsafe {
            let event = CGEventCreateMouseEvent(std::ptr::null(), kind, NSPoint::new(x, y), 0);
            CGEventPost(0, event);
            CFRelease(event);
        }
    }

    fn step(step: &str) {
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
            steps => steps.iter().for_each(|s| step(s)),
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
}
