//! AppKit's controls as the window makes them, and how large their text is. Nothing here knows
//! what a control is for.

use std::sync::OnceLock;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use whirl_app::settings_ui::layout::{Font, Measure, Rect};

use super::super::sys::{Id, guard, ns, text};
use super::window;

pub type Obj = Retained<AnyObject>;

pub fn frame(at: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(f64::from(at.x), f64::from(at.y)),
        NSSize::new(f64::from(at.w), f64::from(at.h)),
    )
}

pub fn place(view: &AnyObject, at: Rect) {
    // SAFETY: every view takes a frame.
    unsafe {
        let _: () = msg_send![view, setFrame: frame(at)];
    }
}

pub fn hide(view: &AnyObject, hidden: bool) {
    // SAFETY: every view can be hidden.
    unsafe {
        let _: () = msg_send![view, setHidden: hidden];
    }
}

pub fn add(parent: &AnyObject, view: &AnyObject) {
    // SAFETY: both are views.
    unsafe {
        let _: () = msg_send![parent, addSubview: view];
    }
}

pub fn set_text(control: &AnyObject, value: &str) {
    // SAFETY: a control; its text is only set when it differs, so that nothing is redrawn.
    unsafe {
        let now: Id = msg_send![control, stringValue];
        if text(now).as_deref() != Some(value) {
            let _: () = msg_send![control, setStringValue: &*ns(value)];
        }
    }
}

/// The name a screen reader says for a control that has none of its own.
pub fn name(control: &AnyObject, label: &str) {
    // SAFETY: a control and its cell, which is what some of them show to a screen reader.
    unsafe {
        let _: () = msg_send![control, setAccessibilityLabel: &*ns(label)];
        let cell: Id = msg_send![control, cell];
        if !cell.is_null() {
            let _: () = msg_send![cell, setAccessibilityLabel: &*ns(label)];
        }
    }
}

pub extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool {
    Bool::YES
}

/// A class of our own below one of AppKit's, made once.
pub fn subclass(
    slot: &OnceLock<&'static AnyClass>,
    name: &std::ffi::CStr,
    parent: &AnyClass,
    methods: impl FnOnce(&mut ClassBuilder),
) -> &'static AnyClass {
    slot.get_or_init(|| match ClassBuilder::new(name, parent) {
        Some(mut class) => {
            methods(&mut class);
            class.register()
        }
        // The name is taken, which only our own class can have done.
        None => AnyClass::get(name).unwrap_or(class!(NSView)),
    })
}

type Query = extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool;

/// A view that counts from the top, as the shared layout does.
pub fn flipped() -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlFlipped", class!(NSView), |class| {
        // SAFETY: `isFlipped` takes nothing and answers with a BOOL.
        unsafe { class.add_method(sel!(isFlipped), yes as Query) };
    });
    // SAFETY: a new view.
    unsafe { msg_send![class, new] }
}

/// A view that shows a picture, which a screen reader has nothing to say about.
pub fn picture() -> Obj {
    // SAFETY: a new image view.
    unsafe {
        let view: Obj = msg_send![class!(NSImageView), new];
        // NSImageScaleNone.
        let _: () = msg_send![&*view, setImageScaling: 2usize];
        let _: () = msg_send![&*view, setAccessibilityElement: false];
        view
    }
}

/// A column that scrolls: the scroll view and the view its controls are in.
pub fn scroller() -> (Obj, Obj) {
    let document = flipped();
    // SAFETY: a new scroll view, set up before anything sees it.
    unsafe {
        let scroll: Obj = msg_send![class!(NSScrollView), new];
        let _: () = msg_send![&*scroll, setHasVerticalScroller: true];
        let _: () = msg_send![&*scroll, setAutohidesScrollers: true];
        let _: () = msg_send![&*scroll, setDrawsBackground: false];
        let _: () = msg_send![&*scroll, setDocumentView: &*document];
        (scroll, document)
    }
}

/// The classes of the buttons: Tab reaches them whatever "Keyboard navigation" is set to.
fn focusable(class: &mut ClassBuilder) {
    // SAFETY: `canBecomeKeyView` takes nothing and answers with a BOOL.
    unsafe { class.add_method(sel!(canBecomeKeyView), yes as Query) };
}

fn button_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    subclass(&CLASS, c"WhirlButton", class!(NSButton), focusable)
}

type Mouse = extern "C-unwind" fn(*mut AnyObject, Sel, Id);

extern "C-unwind" fn wheel_down(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| window::mouse_down(event));
}

extern "C-unwind" fn wheel_dragged(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| window::mouse_dragged(event));
}

extern "C-unwind" fn wheel_up(_: *mut AnyObject, _: Sel, event: Id) {
    guard(|| window::mouse_up(event));
}

/// A new item of the row may be dragged; the other buttons of the row are only pressed.
extern "C-unwind" fn tile_down(this: *mut AnyObject, _: Sel, event: Id) {
    if !guard(|| window::tile_down(this, event)) {
        // SAFETY: hands the event on to the class above.
        unsafe {
            let _: () = msg_send![super(&*this, class!(NSButton)), mouseDown: event];
        }
    }
}

fn tile_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    subclass(&CLASS, c"WhirlTile", class!(NSButton), |class| {
        // SAFETY: each takes an event, as the method it takes the place of.
        unsafe {
            class.add_method(sel!(mouseDown:), tile_down as Mouse);
            class.add_method(sel!(mouseDragged:), wheel_dragged as Mouse);
            class.add_method(sel!(mouseUp:), wheel_up as Mouse);
        }
        focusable(class);
    })
}

/// A right click on an icon of the grid.
extern "C-unwind" fn icon_other(this: *mut AnyObject, _: Sel, _: Id) {
    guard(|| window::forget_icon(this));
}

/// With Control a click is a right click.
extern "C-unwind" fn icon_down(this: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        // SAFETY: a mouse event.
        let flags: usize = unsafe { msg_send![event, modifierFlags] };
        if flags & (1 << 18) != 0 {
            window::forget_icon(this);
        } else {
            // SAFETY: hands the event on to the class above.
            unsafe {
                let _: () = msg_send![super(&*this, class!(NSButton)), mouseDown: event];
            }
        }
    });
}

extern "C-unwind" fn icon_key(this: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        if !window::icon_key(this, event) {
            // SAFETY: hands the event on to the class above.
            unsafe {
                let _: () = msg_send![super(&*this, class!(NSButton)), keyDown: event];
            }
        }
    });
}

/// A button of the grid of icons, which can also remove an icon of one's own.
fn icon_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    subclass(&CLASS, c"WhirlIcon", class!(NSButton), |class| {
        // SAFETY: each takes an event, as the method it takes the place of.
        unsafe {
            class.add_method(sel!(rightMouseDown:), icon_other as Mouse);
            class.add_method(sel!(mouseDown:), icon_down as Mouse);
            class.add_method(sel!(keyDown:), icon_key as Mouse);
        }
        focusable(class);
    })
}

/// The wheel takes the mouse itself: the buttons on it are for keys and screen readers.
extern "C-unwind" fn whole(this: *mut AnyObject, _: Sel, at: NSPoint) -> Id {
    // SAFETY: asks the class above whether the point is on this view at all.
    let hit: Id = unsafe { msg_send![super(&*this, class!(NSView)), hitTest: at] };
    if hit.is_null() { hit } else { this }
}

extern "C-unwind" fn first(_: *mut AnyObject, _: Sel, _: Id) -> Bool {
    Bool::YES
}

pub fn wheel_view() -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlWheelEditor", class!(NSView), |class| {
        type Hit = extern "C-unwind" fn(*mut AnyObject, Sel, NSPoint) -> Id;
        type First = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> Bool;
        // SAFETY: each has the arguments and the result of the method it takes the place of.
        unsafe {
            class.add_method(sel!(isFlipped), yes as Query);
            class.add_method(sel!(hitTest:), whole as Hit);
            class.add_method(sel!(acceptsFirstMouse:), first as First);
            class.add_method(sel!(mouseDown:), wheel_down as Mouse);
            class.add_method(sel!(mouseDragged:), wheel_dragged as Mouse);
            class.add_method(sel!(mouseUp:), wheel_up as Mouse);
        }
    });
    // SAFETY: a new view.
    unsafe { msg_send![class, new] }
}

type Dragging = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> usize;

extern "C-unwind" fn dragged_over(_: *mut AnyObject, _: Sel, info: Id) -> usize {
    guard(|| window::drag_over(info))
}

extern "C-unwind" fn dropped(_: *mut AnyObject, _: Sel, info: Id) -> Bool {
    Bool::new(guard(|| window::drag_dropped(info)))
}

/// The content of the window: counts from the top and takes what other programs drag.
pub fn dropping() -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlDrop", class!(NSView), |class| {
        type Dropped = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> Bool;
        // SAFETY: the signatures of `NSDraggingDestination`.
        unsafe {
            class.add_method(sel!(isFlipped), yes as Query);
            class.add_method(sel!(draggingEntered:), dragged_over as Dragging);
            class.add_method(sel!(draggingUpdated:), dragged_over as Dragging);
            class.add_method(sel!(performDragOperation:), dropped as Dropped);
        }
    });
    // SAFETY: a new view, told which kinds it takes.
    unsafe {
        let view: Obj = msg_send![class, new];
        let kinds = ["public.file-url", "public.url", "public.utf8-plain-text"];
        let list: Obj = msg_send![class!(NSMutableArray), new];
        for kind in kinds {
            let _: () = msg_send![&*list, addObject: &*ns(kind)];
        }
        let _: () = msg_send![&*view, registerForDraggedTypes: &*list];
        view
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Push,
    /// A row of a list: flat until it is the selected one.
    Row,
    /// One of the grid of icons, which looks as a row does.
    Icon,
    /// A tall button of the row of new items.
    Tile,
    /// The box that shows the icon of an item.
    Square,
    /// Not seen: a place of the wheel, for the keyboard and a screen reader.
    Spot,
    Check,
}

pub fn button(look: Look, target: &AnyObject) -> Obj {
    let class = match look {
        Look::Tile => tile_class(),
        Look::Icon => icon_class(),
        _ => button_class(),
    };
    // SAFETY: a new button, sent its action on the main thread to a target the window keeps.
    unsafe {
        let button: Obj = msg_send![class, new];
        let (kind, bezel): (usize, usize) = match look {
            // Momentary push in, rounded.
            Look::Push => (7, 1),
            // Push on push off, recessed.
            Look::Row | Look::Icon => (1, 13),
            // Momentary push in, regular square.
            Look::Tile | Look::Square => (7, 2),
            // Momentary push in, without a bezel.
            Look::Spot => (7, 0),
            // A switch, which has no bezel.
            Look::Check => (3, 0),
        };
        let _: () = msg_send![&*button, setButtonType: kind];
        if look == Look::Spot {
            let _: () = msg_send![&*button, setTransparent: true];
            // NSFocusRingTypeNone: the wheel marks the slice itself, a square over it would not.
            let _: () = msg_send![&*button, setFocusRingType: 1usize];
        }
        if bezel != 0 {
            let _: () = msg_send![&*button, setBezelStyle: bezel];
        }
        if matches!(look, Look::Row | Look::Icon) {
            // Left.
            let _: () = msg_send![&*button, setAlignment: 0isize];
            let _: () = msg_send![&*button, setShowsBorderOnlyWhileMouseInside: true];
            // The words of a row are as dark as any text. The property is new in macOS 10.14.
            let colour: Id = msg_send![class!(NSColor), labelColor];
            let _: () = msg_send![&*button, setContentTintColor: colour];
        }
        if look == Look::Tile {
            let _: () = msg_send![&*button, setFont: font(Font::Small)];
        }
        if look == Look::Check {
            let cell: Id = msg_send![&*button, cell];
            let _: () = msg_send![cell, setWraps: true];
        }
        let _: () = msg_send![&*button, setTarget: target];
        let _: () = msg_send![&*button, setAction: sel!(act:)];
        button
    }
}

pub fn popup(target: &AnyObject) -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlPopup", class!(NSPopUpButton), focusable);
    popup_of(class, target)
}

extern "C-unwind" fn steps_down(this: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        if !window::steps_key(this, event) {
            // SAFETY: hands the event on to the class above, as not overriding would.
            unsafe {
                let _: () = msg_send![super(&*this, class!(NSPopUpButton)), keyDown: event];
            }
        }
    });
}

/// The list of the steps of an item: Option and an arrow move the chosen one.
pub fn steps(target: &AnyObject) -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlSteps", class!(NSPopUpButton), |class| {
        // SAFETY: takes an event, as the method it takes the place of.
        unsafe { class.add_method(sel!(keyDown:), steps_down as Mouse) };
        focusable(class);
    });
    popup_of(class, target)
}

fn popup_of(class: &AnyClass, target: &AnyObject) -> Obj {
    // SAFETY: as for a button.
    unsafe {
        let popup: Obj = msg_send![class, new];
        let _: () = msg_send![&*popup, setTarget: target];
        let _: () = msg_send![&*popup, setAction: sel!(act:)];
        popup
    }
}

/// Puts `names` into a pop-up list. Through its menu, which keeps two of the same name.
pub fn choices(popup: &AnyObject, names: &[String], selected: Option<usize>) {
    // SAFETY: a pop-up button and its own menu.
    unsafe {
        let menu: Id = msg_send![popup, menu];
        let count: isize = msg_send![popup, numberOfItems];
        let same = usize::try_from(count) == Ok(names.len())
            && names.iter().enumerate().all(|(i, name)| {
                let title: Id = msg_send![popup, itemTitleAtIndex: i as isize];
                text(title).as_ref() == Some(name)
            });
        if !same {
            let _: () = msg_send![menu, removeAllItems];
            for name in names {
                let item: Obj = msg_send![class!(NSMenuItem), new];
                let _: () = msg_send![&*item, setTitle: &*ns(name)];
                let _: () = msg_send![menu, addItem: &*item];
            }
        }
        let at = selected.map_or(-1, |i| i as isize);
        let _: () = msg_send![popup, selectItemAtIndex: at];
    }
}

pub fn font(of: Font) -> Id {
    // SAFETY: the system's fonts.
    unsafe {
        match of {
            Font::Body => msg_send![class!(NSFont), systemFontOfSize: 13.0f64],
            Font::Small => msg_send![class!(NSFont), systemFontOfSize: 11.0f64],
            Font::Heading => msg_send![class!(NSFont), boldSystemFontOfSize: 14.0f64],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Plain,
    Quiet,
    Error,
}

pub fn ink(label: &AnyObject, ink: Ink) {
    // SAFETY: the system's colours, which follow light and dark, on a text field.
    unsafe {
        let colour: Id = match ink {
            Ink::Plain => msg_send![class!(NSColor), labelColor],
            Ink::Quiet => msg_send![class!(NSColor), secondaryLabelColor],
            Ink::Error => msg_send![class!(NSColor), systemRedColor],
        };
        let _: () = msg_send![label, setTextColor: colour];
    }
}

pub fn label(of: Font, colour: Ink) -> Obj {
    // SAFETY: a new label.
    let label: Obj = unsafe { msg_send![class!(NSTextField), wrappingLabelWithString: &*ns("")] };
    // SAFETY: it is a text field.
    unsafe {
        let _: () = msg_send![&*label, setSelectable: false];
        let _: () = msg_send![&*label, setFont: font(of)];
    }
    ink(&label, colour);
    label
}

/// A field to type in. `target` hears what is typed.
pub fn field(lines: u32, target: &AnyObject) -> Obj {
    // SAFETY: a new text field, whose delegate the window keeps as long as the field.
    unsafe {
        let field: Obj = msg_send![class!(NSTextField), new];
        let cell: Id = msg_send![&*field, cell];
        if lines > 1 {
            let _: () = msg_send![cell, setWraps: true];
            let _: () = msg_send![cell, setScrollable: false];
        } else {
            let _: () = msg_send![cell, setUsesSingleLineMode: true];
            let _: () = msg_send![cell, setScrollable: true];
        }
        let _: () = msg_send![&*field, setDelegate: target];
        field
    }
}

extern "C-unwind" fn key_down(this: *mut AnyObject, _: Sel, event: Id) {
    guard(|| {
        if !window::chord(this, event) {
            // SAFETY: hands the event on to the class above, as not overriding would.
            unsafe {
                let _: () = msg_send![super(&*this, class!(NSTextField)), keyDown: event];
            }
        }
    });
}

extern "C-unwind" fn key_equivalent(this: *mut AnyObject, _: Sel, event: Id) -> Bool {
    // SAFETY: asks the window of this view who has the keyboard.
    let mine = unsafe {
        let window: Id = msg_send![this, window];
        let first: Id = msg_send![window, firstResponder];
        first == this
    };
    Bool::new(mine && guard(|| window::chord(this, event)))
}

extern "C-unwind" fn mouse_down(this: *mut AnyObject, _: Sel, _: Id) {
    // SAFETY: takes the keyboard in the window of this view.
    unsafe {
        let window: Id = msg_send![this, window];
        let _: bool = msg_send![window, makeFirstResponder: this];
    }
}

/// A field that keys are pressed into, not typed.
pub fn recorder() -> Obj {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = subclass(&CLASS, c"WhirlKeys", class!(NSTextField), |class| {
        type Press = extern "C-unwind" fn(*mut AnyObject, Sel, Id);
        type Equivalent = extern "C-unwind" fn(*mut AnyObject, Sel, Id) -> Bool;
        // SAFETY: each has the arguments and the result of the method it takes the place of.
        unsafe {
            class.add_method(sel!(acceptsFirstResponder), yes as Query);
            class.add_method(sel!(keyDown:), key_down as Press);
            class.add_method(sel!(mouseDown:), mouse_down as Press);
            class.add_method(sel!(performKeyEquivalent:), key_equivalent as Equivalent);
        }
        focusable(class);
    });
    // SAFETY: a new text field that is read, not edited.
    unsafe {
        let field: Obj = msg_send![class, new];
        let _: () = msg_send![&*field, setEditable: false];
        let _: () = msg_send![&*field, setSelectable: false];
        let _: () = msg_send![&*field, setBezeled: true];
        let _: () = msg_send![&*field, setDrawsBackground: true];
        // A screen reader takes it for what it looks like: a field.
        let cell: Id = msg_send![&*field, cell];
        let _: () = msg_send![cell, setAccessibilityRole: &*ns("AXTextField")];
        field
    }
}

/// A bar of a thousand steps.
pub fn progress() -> Obj {
    // SAFETY: a new indicator, set up before it is shown.
    unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class!(NSProgressIndicator), alloc];
        let bar: Obj = msg_send![allocated, init];
        let _: () = msg_send![&*bar, setIndeterminate: false];
        let _: () = msg_send![&*bar, setMaxValue: 1000.0f64];
        bar
    }
}

/// Measures with a label that is never shown.
pub struct Ruler {
    label: Obj,
}

impl Ruler {
    pub fn new() -> Self {
        Self {
            label: label(Font::Body, Ink::Plain),
        }
    }
}

impl Measure for Ruler {
    /// AppKit counts in points, which follow the screen's scale by themselves.
    fn px(&self, v: i32) -> i32 {
        v
    }

    fn text(&self, of: Font, value: &str, width: i32) -> (i32, i32) {
        if value.is_empty() {
            return (0, 0);
        }
        let room = if width == 0 { 10_000 } else { width };
        let bounds = frame(Rect {
            x: 0,
            y: 0,
            w: room,
            h: 10_000,
        });
        // SAFETY: our own label and its cell.
        let size: NSSize = unsafe {
            let _: () = msg_send![&*self.label, setFont: font(of)];
            let _: () = msg_send![&*self.label, setStringValue: &*ns(value)];
            let cell: Id = msg_send![&*self.label, cell];
            msg_send![cell, cellSizeForBounds: bounds]
        };
        (size.width.ceil() as i32, size.height.ceil() as i32)
    }

    /// A field of AppKit draws its own frame, and is as high as its text needs.
    fn field(&self, lines: u32) -> (i32, i32) {
        (0, if lines > 1 { 76 } else { 22 })
    }
}
