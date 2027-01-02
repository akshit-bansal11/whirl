//! The wheel in the middle of the window, the pictures of the other controls, and what the mouse
//! does on them: drags on the wheel, from the row of new items and from other programs. The rules
//! are the shared ones.

use objc2_foundation::NSPoint;
use whirl_app::settings_ui::drag::{Carried, Drag, Rest, SLOP};
use whirl_app::settings_ui::drop::is_link_text;
use whirl_app::settings_ui::form::{Model, Page, TILES};
use whirl_app::settings_ui::wheel::{self, Target};
use whirl_core::geometry::{HUE, SIZE};
use whirl_core::view::{Context, Mode, config_session};
use whirl_render::tiny_skia::Pixmap;
use whirl_render::{Colours, EditorWheel, Renderer};

use super::super::super::sys::items;
use super::super::super::{files, panel};
use super::*;

/// How often items that slide are drawn again, in milliseconds.
const FRAME_MS: u32 = 15;
/// The side of the button a screen reader finds a place of the wheel by, in points.
const SPOT: i32 = 36;
/// NSDragOperationCopy.
const COPY: usize = 1;

/// What the window keeps for the pictures and between two mouse events.
#[derive(Default)]
pub(super) struct Editing {
    renderer: Option<Renderer>,
    wheel: EditorWheel,
    drag: Option<Drag>,
    /// Where the wheel is in the window.
    pub canvas: Rect,
    /// The number of the rest timer that is still wanted.
    rest: u32,
    /// A frame of a slide is on its way.
    sliding: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mouse {
    Down,
    Dragged,
    Up,
}

impl Editing {
    fn renderer(&mut self) -> &mut Renderer {
        self.renderer.get_or_insert_with(|| {
            let mut renderer = Renderer::new();
            renderer.own_dir = files::icons();
            renderer.pictures_dir = files::icons();
            renderer
        })
    }
}

/// The pixels of one point of the window, and whether it is dark.
fn looks(win: &Win) -> (f64, bool) {
    // SAFETY: two questions to our own window.
    unsafe {
        let scale: f64 = msg_send![&*win.window, backingScaleFactor];
        let appearance: Id = msg_send![&*win.window, effectiveAppearance];
        let name: Id = msg_send![appearance, name];
        let dark = text(name).is_some_and(|name| name.contains("Dark"));
        (scale.max(1.0), dark)
    }
}

/// A picture as AppKit takes it, `scale` pixels of it in a point.
fn image(picture: &Pixmap, scale: f64) -> Option<Obj> {
    let side = picture.width() as usize;
    let image = panel::image(picture.data().to_vec(), side)?;
    let points = side as f64 / scale;
    // SAFETY: a new image of a CGImage it keeps; ours is released after.
    unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
        let made: Option<Obj> = msg_send![allocated, initWithCGImage: image.cast::<panel::CGImage>(),
            size: NSSize::new(points, points)];
        panel::release(image);
        made
    }
}

/// One icon of `points` points in the colour `ink`.
fn glyph(win: &Win, name: &str, points: i32, ink: u32) -> Option<Obj> {
    let (scale, _) = looks(win);
    let side = (f64::from(points) * scale).round() as u32;
    let mut editing = win.editing.try_borrow_mut().ok()?;
    let surface = editing
        .renderer()
        .glyph(name, side, whirl_app::look::rgb(ink), false)?;
    image(surface.pixmap()?, scale)
}

fn set_image(view: &AnyObject, image: Option<&Obj>) {
    let image = image.map_or(std::ptr::null(), |i| std::ptr::from_ref::<AnyObject>(i));
    // SAFETY: a button or an image view, which both take an image or none.
    unsafe {
        let _: () = msg_send![view, setImage: image];
    }
}

/// The icon of a tile or of a line of the sidebar, in the colours of the Windows app.
pub(super) fn decorate(win: &Win, column: usize, view: &AnyObject, item: &Item) {
    let Item::Button { cmd, style, .. } = item else {
        return;
    };
    let (_, dark) = looks(win);
    let grey = 0x8a8f98;
    // The box beside the name shows the icon of the item; pressing it opens the choice.
    if matches!(style, Style::Icon) {
        let icon = win.session.try_borrow().ok().and_then(|s| {
            let face = s.model().and_then(Model::face)?;
            Some(face.icon.to_owned())
        });
        // Only a picture is on it, so its name has to be said.
        controls::name(view, "Change icon");
        if let Some(icon) = icon {
            let ink = if dark { 0xf2f4f8 } else { 0x14181f };
            set_image(view, glyph(win, &icon, 28, ink).as_ref());
            // SAFETY: a button; NSImageOnly.
            unsafe {
                let _: () = msg_send![view, setImagePosition: 1usize];
            }
        }
        return;
    }
    let (name, points, ink, place) = match style {
        Style::Tile(_) if column == TRAY => {
            let (name, ink) = match cmd {
                Cmd::Add(tile) => {
                    let at = TILES.iter().position(|(t, _)| t == tile).unwrap_or(0);
                    let part = if dark { 100 } else { 62 };
                    (tile.icon(), shade(HUE[at % HUE.len()], part))
                }
                Cmd::Bin => ("Trash2", grey),
                _ => ("lib:dial", grey),
            };
            // NSImageAbove.
            (name, 20, ink, 5usize)
        }
        // NSImageLeft.
        Style::Nav(icon) if column == NAV && !icon.is_empty() => (*icon, 16, grey, 2usize),
        _ => return,
    };
    set_image(view, glyph(win, name, points, ink).as_ref());
    // SAFETY: a button.
    unsafe {
        let _: () = msg_send![view, setImagePosition: place];
    }
}

fn shade(colour: u32, percent: u32) -> u32 {
    let [_, r, g, b] = colour.to_be_bytes();
    let part = |c: u8| u32::from(c) * percent / 100;
    part(r) << 16 | part(g) << 8 | part(b)
}

/// The preview of the look, in the view kept for it.
pub(super) fn preview(win: &Win, view: &AnyObject) {
    let config = win.session.try_borrow().ok().and_then(|s| s.editing());
    let (scale, _) = looks(win);
    let (Some(config), Ok(mut editing)) = (config, win.editing.try_borrow_mut()) else {
        return;
    };
    let look = config.look();
    let side = (f64::from(layout::PREVIEW) * scale).round() as u32;
    let model = config_session(&config, Context::Everyday, 0, Mode::Hotkey).model;
    // A renderer of its own: the editor's keeps the usual look.
    let mut renderer = Renderer::new();
    renderer.own_dir = editing.renderer().own_dir.clone();
    renderer.pictures_dir = editing.renderer().pictures_dir.clone();
    let picture = renderer.look_preview(model, &look, side, &Colours::slate());
    let picture = picture
        .as_ref()
        .and_then(|s| s.pixmap())
        .and_then(|p| image(p, scale));
    set_image(view, picture.as_ref());
}

/// Brings the picture of the wheel up to date and shows it.
pub(super) fn draw(win: &Rc<Win>) {
    let (scale, dark) = looks(win);
    let (Ok(session), Ok(mut editing)) = (win.session.try_borrow(), win.editing.try_borrow_mut())
    else {
        return;
    };
    let editing = &mut *editing;
    let side = (f64::from(editing.canvas.w) * scale).round() as u32;
    let model = session.model().filter(|_| win.shown.get().0);
    if !editing
        .wheel
        .update(model, editing.drag.as_ref(), side, ui::motion())
    {
        return;
    }
    editing.renderer();
    let Some(renderer) = &mut editing.renderer else {
        return;
    };
    let ink = whirl_app::look::rgb(if dark { 0xf2f4f8 } else { 0x14181f });
    let picture = editing
        .wheel
        .picture(renderer, &Colours::slate(), ink, scale as f32);
    if let Some(picture) = picture.and_then(|p| image(&p, scale)) {
        set_image(&win.wheel, Some(&picture));
    }
    if editing.wheel.moving() && !std::mem::replace(&mut editing.sliding, true) {
        after(FRAME_MS, || {
            with(|win| {
                if let Ok(mut editing) = win.editing.try_borrow_mut() {
                    editing.sliding = false;
                }
                draw(win);
            });
        });
    }
}

/// Puts the buttons of the places where the places are.
pub(super) fn arrange_spots(win: &Win, column: &Column, at: Rect) {
    place(&column.scroll, at);
    let all = Rect {
        x: 0,
        y: 0,
        w: at.w,
        h: at.h,
    };
    place(&column.document, all);
    place(&win.wheel, all);
    let spots = win
        .session
        .try_borrow()
        .ok()
        .and_then(|s| s.model().map(wheel::spots))
        .unwrap_or_default();
    let unit = f64::from(at.w) / SIZE;
    for ((_, view), (x, y)) in column.controls.iter().zip(spots) {
        let spot = Rect {
            x: (x * unit) as i32 - SPOT / 2,
            y: (y * unit) as i32 - SPOT / 2,
            w: SPOT,
            h: SPOT,
        };
        place(view, spot);
        hide(view, false);
    }
    if let Ok(mut editing) = win.editing.try_borrow_mut() {
        editing.canvas = at;
    }
}

/// Where a point of the event's window is in the shared layout.
fn point(win: &Win, at: NSPoint) -> (i32, i32) {
    // SAFETY: converts from the window's coordinates to our flipped content view's.
    let at: NSPoint = unsafe {
        msg_send![&*win.content, convertPoint: at, fromView: std::ptr::null::<AnyObject>()]
    };
    (at.x.round() as i32, at.y.round() as i32)
}

/// Where the control of `column` that `of` picks is in the window.
fn control(win: &Win, column: usize, of: impl Fn(&Item) -> bool) -> Option<Rect> {
    let columns = win.columns.try_borrow().ok()?;
    let column = columns.get(column)?;
    let at = column.items.iter().position(of)?;
    let (_, view) = column.controls.get(at)?;
    // SAFETY: a view of ours, measured in our content view.
    let r: NSRect = unsafe {
        let hidden: bool = msg_send![&**view, isHiddenOrHasHiddenAncestor];
        if hidden {
            return None;
        }
        let bounds: NSRect = msg_send![&**view, bounds];
        msg_send![&*win.content, convertRect: bounds, fromView: &**view]
    };
    Some(Rect {
        x: r.origin.x as i32,
        y: r.origin.y as i32,
        w: r.size.width as i32,
        h: r.size.height as i32,
    })
}

fn under(win: &Win, at: (i32, i32), carried: Option<Carried>) -> Option<Target> {
    if !win.shown.get().0 {
        return None;
    }
    let bin = control(win, TRAY, |i| {
        matches!(i, Item::Button { cmd: Cmd::Bin, .. })
    });
    let canvas = win.editing.try_borrow().ok()?.canvas;
    let session = win.session.try_borrow().ok()?;
    wheel::under(session.model()?, at, canvas, bin, carried)
}

/// While something is dragged the bin says what a drop on it does.
fn bin(win: &Win, removing: bool) {
    let view = win.columns.try_borrow().ok().and_then(|columns| {
        let tray = &columns[TRAY];
        let is_bin = |item: &Item| matches!(item, Item::Button { cmd: Cmd::Bin, .. });
        let at = tray.items.iter().position(is_bin)?;
        tray.controls.get(at).map(|(_, view)| view.clone())
    });
    let Some(view) = view else {
        return;
    };
    let (words, ink) = if removing {
        ("Delete", 0xf4655d)
    } else {
        ("Bin", 0x8a8f98)
    };
    // SAFETY: our own button.
    unsafe {
        let _: () = msg_send![&*view, setTitle: &*ns(words)];
    }
    set_image(&view, glyph(win, "Trash2", 20, ink).as_ref());
}

/// The words that follow the pointer.
fn ghost(win: &Win, said: Option<(&str, (i32, i32))>) {
    hide(&win.ghost, said.is_none());
    bin(win, said.is_some());
    if let Some((words, (x, y))) = said {
        set_text(&win.ghost, words);
        let w = win.ruler.text(Font::Body, words, 0).0 + 16;
        place(
            &win.ghost,
            Rect {
                x: x + 12,
                y: y + 12,
                w,
                h: 22,
            },
        );
    }
}

/// Ends a drag without doing anything. `false` when there was none.
pub(super) fn cancel(win: &Rc<Win>) -> bool {
    let was = win.editing.try_borrow_mut().is_ok_and(|mut editing| {
        editing.rest += 1;
        editing.drag.take().is_some()
    });
    if was {
        ghost(win, None);
        draw(win);
    }
    was
}

/// The button went down on a new item of the row. `false` when `sender` is not one.
pub(super) fn press_tile(win: &Rc<Win>, sender: Id, at: NSPoint) -> bool {
    let tile = win.columns.try_borrow().ok().and_then(|columns| {
        let tray = &columns[TRAY];
        tray.items
            .iter()
            .zip(&tray.controls)
            .find(|(_, (_, view))| std::ptr::from_ref(&**view).cast_mut() == sender)
            .and_then(|(item, _)| match item {
                Item::Button {
                    cmd: Cmd::Add(tile),
                    ..
                } => Some(*tile),
                _ => None,
            })
    });
    let Some(tile) = tile else {
        return false;
    };
    let from = point(win, at);
    if let Ok(mut editing) = win.editing.try_borrow_mut() {
        editing.drag = Some(Drag::new(Carried::New(tile), from));
    }
    true
}

/// The mouse on the wheel, or on the tile a drag began on.
pub(super) fn mouse(win: &Rc<Win>, what: Mouse, at: NSPoint) {
    let at = point(win, at);
    let held = win.editing.try_borrow().ok().and_then(|e| e.drag);
    match what {
        Mouse::Down => press(win, at),
        Mouse::Dragged => {
            if let Some(drag) = held {
                drag_to(win, drag, at);
            }
        }
        Mouse::Up => {
            if let Some(drag) = held {
                let over = under(win, at, Some(drag.what));
                cancel(win);
                act(win, |session| session.released(drag, over));
                later(|win| perform(win, Effect::FocusWheel));
            }
        }
    }
}

fn press(win: &Rc<Win>, at: (i32, i32)) {
    cancel(win);
    // What was being typed is finished first.
    focus(win, None);
    let Some(canvas) = win.editing.try_borrow().ok().map(|e| e.canvas) else {
        return;
    };
    let target = win.session.try_borrow().ok().and_then(|session| {
        wheel::hit(session.model()?, at.0 - canvas.x, at.1 - canvas.y, canvas.w)
    });
    let mut drag = None;
    act(win, |session| {
        let (held, effects) = session.press_wheel(target, at);
        drag = held;
        effects
    });
    if let Ok(mut editing) = win.editing.try_borrow_mut() {
        editing.drag = drag;
    }
    later(|win| perform(win, Effect::FocusWheel));
}

fn drag_to(win: &Rc<Win>, mut drag: Drag, at: (i32, i32)) {
    let over = under(win, at, Some(drag.what));
    let moved = {
        let Ok(session) = win.session.try_borrow() else {
            return;
        };
        let Some(model) = session.model().filter(|m| m.page == Page::Wheels) else {
            return;
        };
        moved(&mut drag, at, over, model)
    };
    let Some((words, rest)) = moved else {
        return;
    };
    let mut timer = None;
    if let Ok(mut editing) = win.editing.try_borrow_mut() {
        editing.drag = Some(drag);
        if rest != Rest::Keep {
            editing.rest += 1;
        }
        if let Rest::Start(ms) = rest {
            timer = Some((ms, editing.rest));
        }
    }
    if let Some((ms, number)) = timer {
        after(ms, move || with(|win| rested(win, number)));
    }
    ghost(win, Some((&words, at)));
    draw(win);
}

fn moved(
    drag: &mut Drag,
    at: (i32, i32),
    over: Option<Target>,
    model: &Model,
) -> Option<(String, Rest)> {
    drag.moved(at, over, SLOP, model)
        .map(|moved| (moved.ghost, moved.rest))
}

/// The drag rested on a submenu.
fn rested(win: &Rc<Win>, number: u32) {
    let drag = win
        .editing
        .try_borrow()
        .ok()
        .filter(|e| e.rest == number)
        .and_then(|e| e.drag);
    if let Some(drag) = drag {
        act(win, |session| session.rest(&drag));
    }
}

/// What a drag from another program carries: paths and web addresses.
fn carried(info: Id) -> Vec<String> {
    // SAFETY: `info` is the drag this call is about.
    let all: Id = unsafe {
        let board: Id = msg_send![info, draggingPasteboard];
        msg_send![board, pasteboardItems]
    };
    let paths = files::paths(all);
    if !paths.is_empty() {
        return paths
            .into_iter()
            .filter_map(|p| p.into_os_string().into_string().ok())
            .collect();
    }
    items(all)
        .into_iter()
        .filter_map(|item| {
            ["public.url", "public.utf8-plain-text"]
                .iter()
                .find_map(|kind| {
                    // SAFETY: a pasteboard item.
                    let found: Id = unsafe { msg_send![item, stringForType: &*ns(kind)] };
                    text(found)
                })
        })
        .filter(|address| is_link_text(address))
        .collect()
}

/// Where a drag from another program is, and whether the wheel or the icon button takes it.
fn outside(win: &Rc<Win>, info: Id) -> (Option<Target>, bool) {
    // SAFETY: the drag's place in the window.
    let at: NSPoint = unsafe { msg_send![info, draggingLocation] };
    let at = point(win, at);
    let target = under(win, at, None);
    let icon = control(win, PANEL, |i| {
        matches!(
            i,
            Item::Button {
                cmd: Cmd::Icons,
                ..
            }
        )
    });
    let on_icon =
        icon.is_some_and(|r| at.0 >= r.x && at.0 < r.x + r.w && at.1 >= r.y && at.1 < r.y + r.h);
    (target, on_icon)
}

/// A drag from another program moved over the window. The operation it is answered with.
pub(super) fn over(win: &Rc<Win>, info: Id) -> usize {
    let (target, on_icon) = outside(win, info);
    let takes = !win.sheet.get()
        && (target.and_then(Target::dest).is_some() || on_icon)
        && !carried(info).is_empty();
    if takes { COPY } else { 0 }
}

pub(super) fn dropped(win: &Rc<Win>, info: Id) -> bool {
    if over(win, info) == 0 {
        return false;
    }
    let names = carried(info);
    if let Some(to) = outside(win, info).0.and_then(Target::dest) {
        act(win, |session| session.drop_items(&names, to));
    } else {
        if let Ok(mut session) = win.session.try_borrow_mut() {
            session.drop_on_icon(&names);
        }
        later(refresh);
    }
    true
}

/// The grid of icons: a button for each, made again when the list changes.
pub(super) fn fill_grid(win: &Win, view: &AnyObject, item: &Item, width: i32) {
    let Item::Grid {
        icons, selected, ..
    } = item
    else {
        return;
    };
    let cell = layout::CELL;
    let columns = usize::try_from(width / cell).unwrap_or(1).max(1);
    // SAFETY: the scroll view made for this grid, whose document is our flipped view.
    let document: Option<&AnyObject> = unsafe {
        let document: Id = msg_send![view, documentView];
        document.as_ref()
    };
    let Some(document) = document else {
        return;
    };
    // SAFETY: reads the names the buttons were made for.
    let shown: Vec<String> = unsafe {
        let views: Id = msg_send![document, subviews];
        items(views)
            .into_iter()
            .filter_map(|button| {
                let name: Id = msg_send![button, identifier];
                text(name)
            })
            .collect()
    };
    let (_, dark) = looks(win);
    let ink = if dark { 0xf2f4f8 } else { 0x14181f };
    if !shown.iter().eq(icons.iter().map(|icon| &icon.name)) {
        // SAFETY: new views in our own document.
        unsafe {
            let views: Id = msg_send![document, subviews];
            for button in items(views) {
                let _: () = msg_send![button, removeFromSuperview];
            }
        }
        for (at, icon) in icons.iter().enumerate() {
            let button = controls::button(Look::Icon, &win.target);
            set_image(&button, glyph(win, &icon.name, 20, ink).as_ref());
            // SAFETY: a button of ours, which sends `pickIcon:` to the window's target.
            unsafe {
                let _: () = msg_send![&*button, setIdentifier: &*ns(&icon.name)];
                let _: () = msg_send![&*button, setAction: sel!(pickIcon:)];
                let _: () = msg_send![&*button, setTitle: &*ns("")];
                // NSImageOnly.
                let _: () = msg_send![&*button, setImagePosition: 1usize];
                let _: () = msg_send![&*button, setToolTip: &*ns(&icon.label)];
            }
            controls::name(&button, &icon.label);
            let (col, row) = ((at % columns) as i32, (at / columns) as i32);
            place(
                &button,
                Rect {
                    x: col * cell,
                    y: row * cell,
                    w: cell,
                    h: cell,
                },
            );
            add(document, &button);
        }
        let rows = i32::try_from(icons.len().div_ceil(columns)).unwrap_or(0);
        place(
            document,
            Rect {
                x: 0,
                y: 0,
                w: width,
                h: rows * cell,
            },
        );
    }
    // SAFETY: the buttons of the grid, in the order of the list.
    unsafe {
        let views: Id = msg_send![document, subviews];
        for (at, button) in items(views).into_iter().enumerate() {
            // The chosen one stays pressed in.
            let _: () = msg_send![button, setState: isize::from(*selected == Some(at))];
        }
    }
}

/// A button of the grid was pressed.
pub(super) fn pick_icon(win: &Rc<Win>, sender: Id) {
    if let Some(name) = icon_of(sender) {
        act(win, |session| session.edit(|m| m.pick_icon(&name)));
    }
}

/// Removes the icon of a button of the grid, if it is one of the person's own.
pub(super) fn forget(win: &Rc<Win>, button: Id) {
    if let Some(name) = icon_of(button) {
        act(win, |session| session.forget_icon(&name));
    }
}

/// The icon a button of the grid was made for.
fn icon_of(button: Id) -> Option<String> {
    // SAFETY: a button of the grid, which has its name as its identifier.
    unsafe {
        let name: Id = msg_send![button, identifier];
        text(name)
    }
}
