//! The settings window: AppKit's controls, placed by the shared layout and fed by the shared
//! session. Everything here runs on the main thread. It is made when asked for and freed when it
//! closes.
//!
//! The session is never held while a call can come back: what it asks for is done once it is let
//! go of, and the window is brought up to date after the present event.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use block2::RcBlock;
use objc2::rc::{Allocated, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use whirl_app::session::AppState;
use whirl_app::settings::App as _;
use whirl_app::settings_ui::form::{Cmd, Field, Item, Style, Value};
use whirl_app::settings_ui::layout::{self, Font, Kind, Measure as _, Rect};
use whirl_app::settings_ui::session::{Effect, Keyboard, Pick, Session, Work};
use whirl_app::settings_ui::wheel::keys;

use super::super::sys::{Id, after, guard, items, ns, on_main, text};
use super::super::{hotkey, ui};
use super::app::MacSettings;
use super::controls::{self, Ink, Look, Obj, Ruler, add, hide, place, set_text};

const NAV: usize = 0;
const ROWS: usize = 1;
const TRAY: usize = 2;
const PANEL: usize = 3;
/// The tag of a control is its column times this, and its place in the column. The buttons
/// outside the columns are in the one after the last.
const COLUMN: isize = 10_000;
const TOP: usize = 4;
const UNDO: usize = 0;
const RELOAD: usize = 1;
const KEEP: usize = 2;
const DISCARD: usize = 3;

mod appkit;
mod columns;
mod wheelview;
use appkit::{menu, set_regular, should_close, target_class, window_class};
use columns::{arrange, panel_items, row_items, sync};

/// A control of a column, and what it was made for.
type Key = ((u8, Option<Field>, Option<Cmd>), u32);

struct Column {
    scroll: Obj,
    document: Obj,
    items: Vec<Item>,
    controls: Vec<(Key, Obj)>,
}

struct Win {
    app: AppState,
    settings: Arc<MacSettings>,
    window: Obj,
    content: Obj,
    target: Obj,
    title: Obj,
    status: Obj,
    banner: Obj,
    hint: Obj,
    /// The picture of the edited wheel, and the words that follow a drag.
    wheel: Obj,
    ghost: Obj,
    editing: RefCell<wheelview::Editing>,
    buttons: [Obj; 4],
    ruler: Ruler,
    session: RefCell<Session>,
    columns: RefCell<[Column; 4]>,
    /// What the session's threads sent.
    queue: Arc<Mutex<Vec<Work>>>,
    /// The page with the wheel, and "Close without saving?".
    shown: Cell<(bool, bool)>,
    /// A dialog is up: the window is neither brought up to date nor closed under it.
    sheet: Cell<bool>,
    /// What waits for the window to close.
    then: RefCell<Vec<Box<dyn FnOnce()>>>,
}

thread_local! {
    static WIN: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) };
}

/// The number of the save timer that is still wanted.
static TIMER: AtomicU32 = AtomicU32::new(0);

fn current() -> Option<Rc<Win>> {
    WIN.with_borrow(Clone::clone)
}

/// Does `f` with the window, if there is one.
fn with(f: impl FnOnce(&Rc<Win>)) {
    if let Some(win) = current() {
        f(&win);
    }
}

/// Hands the session what happened, lets go of it, and does what it asks.
fn act(win: &Rc<Win>, f: impl FnOnce(&mut Session) -> Vec<Effect>) {
    let effects = {
        let Ok(mut session) = win.session.try_borrow_mut() else {
            return;
        };
        f(&mut session)
    };
    for effect in effects {
        perform(win, effect);
    }
}

fn later(f: fn(&Rc<Win>)) {
    on_main(move || with(f));
}

fn perform(win: &Rc<Win>, effect: Effect) {
    match effect {
        Effect::Refresh | Effect::Progress => later(refresh),
        Effect::Start(_, ms) => {
            let number = TIMER.fetch_add(1, Ordering::Relaxed) + 1;
            after(ms, move || {
                if TIMER.load(Ordering::Relaxed) == number {
                    with(|win| {
                        act(win, |session| {
                            session.timer(whirl_app::settings_ui::session::Timer::Save)
                        });
                    });
                }
            });
        }
        Effect::Stop(_) => {
            TIMER.fetch_add(1, Ordering::Relaxed);
        }
        Effect::PickPath { folder, then } => pick(win, folder, then),
        Effect::PasteSvg => {
            // SAFETY: reads the text of the clipboard.
            let pasted = unsafe {
                let board: Id = msg_send![class!(NSPasteboard), generalPasteboard];
                let string: Id = msg_send![board, stringForType: &*ns("public.utf8-plain-text")];
                text(string).unwrap_or_default()
            };
            act(win, |session| session.pasted(pasted));
        }
        Effect::ListPrograms => {
            let programs = win.settings.programs();
            act(win, |session| session.programs(programs));
        }
        Effect::RemoveIcon(name) => {
            let editing = win.session.try_borrow().ok().and_then(|s| s.editing());
            if let Some(editing) = editing {
                let removed = win.settings.remove_icon(&name, &editing);
                act(win, |session| session.icon_removed(removed));
            }
        }
        Effect::Load => {
            load(win);
            later(refresh);
        }
        Effect::PanelLeft(page) => {
            // Read now: the old column goes at the refresh.
            let left = win.columns.try_borrow().ok().map(|columns| {
                // SAFETY: plain queries of our own scroll view.
                unsafe {
                    let clip: Id = msg_send![&*columns[PANEL].scroll, contentView];
                    let bounds: NSRect = msg_send![clip, bounds];
                    bounds.origin.y
                }
            });
            let to = match (left, win.session.try_borrow_mut()) {
                (Some(left), Ok(mut session)) => session.panel_scrolled(page, left as i32),
                _ => return,
            };
            // After the refresh that was asked for before this.
            on_main(move || {
                with(move |win| {
                    if let Ok(columns) = win.columns.try_borrow() {
                        // SAFETY: our own views. The place is held to the document's length.
                        unsafe {
                            let clip: Id = msg_send![&*columns[PANEL].scroll, contentView];
                            let seen: NSRect = msg_send![clip, bounds];
                            let all: NSRect = msg_send![&*columns[PANEL].document, frame];
                            let most = (all.size.height - seen.size.height).max(0.0);
                            let to = NSPoint::new(0.0, f64::from(to).min(most));
                            let _: () = msg_send![&*columns[PANEL].document, scrollPoint: to];
                        }
                    }
                });
            });
        }
        Effect::FocusKeep => {
            refresh(win);
            front(win);
            focus(win, Some(&win.buttons[KEEP]));
        }
        Effect::FocusWheel => later(|win| {
            let row = win.columns.try_borrow().ok().and_then(|columns| {
                let rows = &columns[ROWS];
                let at = rows
                    .items
                    .iter()
                    .position(|item| matches!(item, Item::Button { checked: true, .. }))?;
                rows.controls.get(at).map(|(_, view)| view.clone())
            });
            focus(win, row.as_deref());
        }),
        Effect::Kept => {
            win.then.borrow_mut().clear();
            win.app.set_quitting(false);
        }
        // Not now: this may run inside a callback of the window that goes.
        Effect::Discard | Effect::Close => on_main(destroy),
        Effect::CloseRequest => later(|win| {
            should_close(win);
        }),
    }
}

fn load(win: &Rc<Win>) {
    let downloads = win.settings.downloads();
    act(win, |session| session.load(downloads));
}

/// The dialog for a file or folder, as a sheet of the window.
fn pick(win: &Rc<Win>, folder: bool, then: Pick) {
    // SAFETY: a new panel, set up before it is shown.
    let panel: Obj = unsafe {
        let panel: Id = msg_send![class!(NSOpenPanel), openPanel];
        let _: () = msg_send![panel, setCanChooseFiles: !folder];
        let _: () = msg_send![panel, setCanChooseDirectories: folder];
        let _: () = msg_send![panel, setAllowsMultipleSelection: false];
        if then == Pick::Program {
            let url: Id =
                msg_send![class!(NSURL), fileURLWithPath: &*ns("/Applications"), isDirectory: true];
            let _: () = msg_send![panel, setDirectoryURL: url];
            let kinds: Id = msg_send![class!(NSArray), arrayWithObject: &*ns("app")];
            let _: () = msg_send![panel, setAllowedFileTypes: kinds];
        }
        let Some(panel) = objc2::rc::Retained::retain(panel) else {
            return;
        };
        panel
    };
    win.sheet.set(true);
    let answered = panel.clone();
    let then = RefCell::new(Some(then));
    let done = RcBlock::new(move |response: isize| {
        guard(|| {
            // 1 is OK.
            let path = (response == 1)
                .then(|| {
                    // SAFETY: the address the panel was answered with.
                    unsafe {
                        let url: Id = msg_send![&*answered, URL];
                        let path: Id = msg_send![url, path];
                        text(path)
                    }
                })
                .flatten();
            let Some(then) = then.borrow_mut().take() else {
                return;
            };
            on_main(move || {
                with(|win| {
                    win.sheet.set(false);
                    act(win, |session| session.picked(then, path));
                    // What arrived under the dialog is shown now.
                    later(refresh);
                });
            });
        });
    });
    // SAFETY: the sheet of our own window; AppKit keeps the block until it has called it.
    unsafe {
        let _: () =
            msg_send![&*panel, beginSheetModalForWindow: &*win.window, completionHandler: &*done];
    }
}

fn front(win: &Win) {
    // SAFETY: our own window and the application.
    unsafe {
        let application: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![application, activateIgnoringOtherApps: true];
        let _: () = msg_send![&*win.window, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
    }
}

fn focus(win: &Win, view: Option<&AnyObject>) {
    let view = view.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: a view of our own window, or none.
    unsafe {
        let _: bool = msg_send![&*win.window, makeFirstResponder: view];
    }
}

fn first_responder(win: &Win) -> Id {
    // SAFETY: a plain query.
    unsafe { msg_send![&*win.window, firstResponder] }
}

/// The text being edited, when a field has the keyboard: AppKit edits all of them in one view.
fn editor(win: &Win) -> Option<Id> {
    let first = first_responder(win);
    if first.is_null() {
        return None;
    }
    // SAFETY: a live object.
    let is_text: bool = unsafe { msg_send![first, isKindOfClass: class!(NSText)] };
    is_text.then_some(first)
}

fn editing(control: &AnyObject) -> bool {
    // SAFETY: a control.
    let editor: Id = unsafe { msg_send![control, currentEditor] };
    !editor.is_null()
}

fn lay_out(win: &Win) {
    let Ok(columns) = win.columns.try_borrow() else {
        return;
    };
    // SAFETY: the bounds of our own view.
    let bounds: NSRect = unsafe { msg_send![&*win.content, bounds] };
    let size = (bounds.size.width as i32, bounds.size.height as i32);
    let (wheels, asking) = win.shown.get();
    // SAFETY: our own label.
    let banner: Id = unsafe { msg_send![&*win.banner, stringValue] };
    let banner = text(banner).unwrap_or_default();
    let frame = |tray| layout::frame(size, wheels, &banner, asking, tray, &win.ruler);
    let at = frame(0);
    place(&win.title, at.title);
    place(&win.buttons[UNDO], at.undo);
    place(&win.status, at.status);
    if !banner.is_empty() {
        place(&win.banner, at.banner);
        place(&win.buttons[RELOAD], at.reload);
        place(&win.buttons[KEEP], at.keep);
        place(&win.buttons[DISCARD], at.discard);
    }
    arrange(&columns[NAV], Kind::Nav, at.nav, &win.ruler);
    arrange(&columns[PANEL], Kind::Panel, at.panel, &win.ruler);
    for view in [&columns[ROWS].scroll, &columns[TRAY].scroll, &win.hint] {
        hide(view, !wheels);
    }
    if !wheels {
        return;
    }
    // The row of new items first: the list takes what it leaves.
    let tray = layout::column(Kind::Tray, &columns[TRAY].items, at.tray.w, 400, &win.ruler);
    let at = frame(tray.height);
    place(&win.hint, at.hint);
    wheelview::arrange_spots(win, &columns[ROWS], at.canvas);
    arrange(&columns[TRAY], Kind::Tray, at.tray, &win.ruler);
}

/// Tab goes through the columns as they are read, then the buttons above them.
fn key_loop(win: &Win) {
    let Ok(columns) = win.columns.try_borrow() else {
        return;
    };
    let mut order: Vec<&AnyObject> = Vec::new();
    for column in columns.iter() {
        for ((_, view), item) in column.controls.iter().zip(&column.items) {
            if matches!(
                item,
                Item::Edit { .. }
                    | Item::Choice { .. }
                    | Item::Steps { .. }
                    | Item::Check { .. }
                    | Item::Button { .. }
            ) {
                order.push(view);
            }
            // The person's own icons too, so that Delete reaches them.
            if matches!(
                item,
                Item::Grid {
                    field: Field::OwnGrid,
                    ..
                }
            ) {
                // SAFETY: the scroll view of a grid and the buttons in its document, which live
                // until the grid is filled again; the loop is made again after that.
                unsafe {
                    let document: Id = msg_send![&**view, documentView];
                    let buttons: Id = msg_send![document, subviews];
                    order.extend(items(buttons).into_iter().filter_map(|b| b.as_ref()));
                }
            }
        }
    }
    order.extend(win.buttons.iter().map(|b| &**b));
    for (i, view) in order.iter().enumerate() {
        let next = order[(i + 1) % order.len()];
        // SAFETY: two views of the window; AppKit passes over the hidden ones.
        unsafe {
            let _: () = msg_send![*view, setNextKeyView: next];
        }
    }
    if let Some(first) = order.first() {
        // SAFETY: as above.
        unsafe {
            let _: () = msg_send![&*win.window, setInitialFirstResponder: *first];
        }
    }
}

/// Brings every control in line with the session, and places it.
fn refresh(win: &Rc<Win>) {
    if win.sheet.get() {
        return;
    }
    let view = {
        let Ok(mut session) = win.session.try_borrow_mut() else {
            return;
        };
        session.view()
    };
    set_text(&win.title, &view.title);
    set_text(&win.status, view.status);
    set_text(&win.banner, &view.banner);
    hide(&win.banner, view.banner.is_empty());
    hide(&win.buttons[UNDO], view.undo.is_none());
    // SAFETY: our own button.
    unsafe {
        let _: () = msg_send![&*win.buttons[UNDO], setEnabled: view.undo.unwrap_or(false)];
    }
    hide(&win.buttons[RELOAD], !view.reload);
    hide(&win.buttons[KEEP], !view.asking);
    hide(&win.buttons[DISCARD], !view.asking);
    set_text(&win.hint, &view.hint);
    win.shown.set((view.wheels, view.asking));
    {
        let Ok(mut columns) = win.columns.try_borrow_mut() else {
            return;
        };
        let rows = if view.wheels {
            row_items(view.rows, view.row)
        } else {
            Vec::new()
        };
        let all = [view.nav, rows, view.tray, panel_items(view.panel)];
        for (at, (column, items)) in columns.iter_mut().zip(all).enumerate() {
            sync(win, at, column, items);
        }
    }
    lay_out(win);
    show_pictures(win);
    key_loop(win);
    if let Some(said) = view.announce {
        ui::announce(&said);
    }
}

/// The preview, the grid of icons and the wheel, which need their places first.
fn show_pictures(win: &Rc<Win>) {
    if let Ok(columns) = win.columns.try_borrow() {
        let panel = &columns[PANEL];
        for (item, (_, view)) in panel.items.iter().zip(&panel.controls) {
            match item {
                Item::Preview => wheelview::preview(win, view),
                Item::Grid { .. } => {
                    // SAFETY: the frame of our own view.
                    let frame: NSRect = unsafe { msg_send![&**view, frame] };
                    wheelview::fill_grid(win, view, item, frame.size.width as i32);
                }
                _ => {}
            }
        }
    }
    wheelview::draw(win);
}

/// What a control does.
fn pressed(win: &Rc<Win>, sender: &AnyObject) {
    // What was being typed is finished first: a click on a button leaves the field in edit.
    if editor(win).is_some() {
        focus(win, Some(sender));
    }
    // SAFETY: the sender is one of our controls.
    let tag: isize = unsafe { msg_send![sender, tag] };
    let (column, index) = ((tag / COLUMN) as usize, (tag % COLUMN) as usize);
    if column == TOP {
        match index {
            UNDO => act(win, Session::undo),
            RELOAD => perform(win, Effect::Load),
            KEEP => act(win, Session::keep_editing),
            _ => perform(win, Effect::Discard),
        }
        return;
    }
    enum Done {
        Press(Cmd),
        Row(usize),
        Change(Field, usize),
    }
    let done = {
        let Ok(columns) = win.columns.try_borrow() else {
            return;
        };
        match columns.get(column).and_then(|c| c.items.get(index)) {
            Some(Item::Button { .. }) if column == ROWS => Done::Row(index),
            Some(Item::Button { cmd, .. }) => Done::Press(*cmd),
            Some(Item::Check { field, .. }) => {
                // SAFETY: a check box.
                let on: isize = unsafe { msg_send![sender, state] };
                Done::Change(*field, usize::from(on == 1))
            }
            Some(item @ (Item::Choice { .. } | Item::Steps { .. })) => {
                // SAFETY: a pop-up button.
                let at: isize = unsafe { msg_send![sender, indexOfSelectedItem] };
                match (item.key().1, usize::try_from(at)) {
                    (Some(field), Ok(at)) => Done::Change(field, at),
                    _ => return,
                }
            }
            _ => return,
        }
    };
    match done {
        Done::Press(cmd) => act(win, |session| session.press(cmd)),
        // The row keeps the keyboard, so that the arrows go on from it.
        Done::Row(row) => {
            act(win, |session| session.edit(|model| model.select_row(row)));
            perform(win, Effect::FocusWheel);
        }
        Done::Change(field, at) => {
            act(win, |session| session.change(field, Value::Index(at)));
            if field == Field::Autostart {
                tracing::info!(
                    "autostart asked={} now={}",
                    at == 1,
                    win.settings.autostart() == Ok(true)
                );
            }
        }
    }
}

/// The field with this tag.
fn field_of(win: &Win, control: Id) -> Option<(Field, usize)> {
    // SAFETY: the object is one of our text fields.
    let tag: isize = unsafe { msg_send![control, tag] };
    let columns = win.columns.try_borrow().ok()?;
    let column = columns.get((tag / COLUMN) as usize)?;
    match column.items.get((tag % COLUMN) as usize)? {
        Item::Edit { field, limit, .. } => Some((*field, *limit)),
        _ => None,
    }
}

fn typed(win: &Rc<Win>, control: Id) {
    let Some((field, limit)) = field_of(win, control) else {
        return;
    };
    // SAFETY: the field and, while it is edited, the view its text is edited in.
    let value = unsafe {
        let editor: Id = msg_send![control, currentEditor];
        if !editor.is_null() {
            // An input method is in the middle of a composition: that is not text yet.
            let composing: bool = msg_send![editor, hasMarkedText];
            if composing {
                return;
            }
        }
        let value: Id = msg_send![control, stringValue];
        let mut value = text(value).unwrap_or_default();
        if limit > 0 && value.chars().count() > limit {
            value = value.chars().take(limit).collect();
            if editor.is_null() {
                let _: () = msg_send![control, setStringValue: &*ns(&value)];
            } else {
                let _: () = msg_send![editor, setString: &*ns(&value)];
            }
        }
        value
    };
    act(win, |session| session.change(field, Value::Text(value)));
}

/// A key pressed into a recorder. False: it does what it does elsewhere.
pub(super) fn chord(control: Id, event: Id) -> bool {
    let Some(win) = current() else {
        return false;
    };
    let Some((field, _)) = field_of(&win, control) else {
        return false;
    };
    // SAFETY: a key event.
    let (code, flags): (u16, usize) =
        unsafe { (msg_send![event, keyCode], msg_send![event, modifierFlags]) };
    let held = |bit: usize| flags & (1 << bit) != 0;
    let [shift, ctrl, alt, command] = [held(17), held(18), held(19), held(20)];
    // Tab moves on.
    if code == 48 && !ctrl && !alt && !command {
        return false;
    }
    // Escape too: it cannot be recorded.
    if code == 53 {
        // SAFETY: our own window.
        unsafe {
            let _: () = msg_send![&*win.window, selectNextKeyView: std::ptr::null::<AnyObject>()];
        }
        return true;
    }
    // Command with Q, W or Z quits, closes and undoes, as everywhere.
    if command && !ctrl && !alt && !shift && matches!(code, 6 | 12 | 13) {
        return false;
    }
    if let Some(name) = hotkey::key_name(code) {
        act(&win, |session| {
            session.record(field, [ctrl, alt, shift, command], &name)
        });
    }
    true
}

/// Option or Command and an arrow on the list of steps moves the chosen one, as Ctrl does on
/// Windows. False: the key does what it does elsewhere.
pub(super) fn steps_key(control: *mut AnyObject, event: Id) -> bool {
    let Some(win) = current() else {
        return false;
    };
    // SAFETY: a key event, and one of our pop-up buttons.
    let (code, flags, tag): (u16, usize, isize) = unsafe {
        (
            msg_send![event, keyCode],
            msg_send![event, modifierFlags],
            msg_send![control, tag],
        )
    };
    if flags & ((1 << 19) | (1 << 20)) == 0 || !matches!(code, 125 | 126) {
        return false;
    }
    let chosen = win.columns.try_borrow().ok().and_then(|columns| {
        match columns
            .get((tag / COLUMN) as usize)?
            .items
            .get((tag % COLUMN) as usize)?
        {
            Item::Steps { selected, .. } => *selected,
            _ => None,
        }
    });
    if let Some(from) = chosen {
        let to = if code == 126 {
            from.saturating_sub(1)
        } else {
            from + 1
        };
        act(&win, |session| session.edit(|m| m.move_step(from, to)));
    }
    true
}

/// A right click or a Control click on a button of the grid of icons.
pub(super) fn forget_icon(button: *mut AnyObject) {
    with(|win| wheelview::forget(win, button));
}

/// Delete on a button of the grid of icons. False: another key.
pub(super) fn icon_key(button: *mut AnyObject, event: Id) -> bool {
    // SAFETY: a key event.
    let (code, repeated): (u16, bool) =
        unsafe { (msg_send![event, keyCode], msg_send![event, isARepeat]) };
    // Backspace and forward Delete.
    let delete = matches!(code, 51 | 117);
    if delete && !repeated {
        forget_icon(button);
    }
    delete
}

/// A key nothing else took, with the keyboard on the wheel: what it does on Windows.
fn wheel_key(win: &Rc<Win>, event: Id) -> bool {
    let first = first_responder(win);
    let on_row = win.columns.try_borrow().is_ok_and(|columns| {
        columns[ROWS]
            .controls
            .iter()
            .any(|(_, view)| std::ptr::from_ref(&**view).cast_mut() == first)
    });
    if !on_row {
        return false;
    }
    // SAFETY: a key event.
    let (code, flags, repeated): (u16, usize, bool) = unsafe {
        (
            msg_send![event, keyCode],
            msg_send![event, modifierFlags],
            msg_send![event, isARepeat],
        )
    };
    // Option or Command moves the item, as Ctrl does on Windows: macOS keeps Ctrl with the
    // arrows.
    let moving = flags & ((1 << 19) | (1 << 20)) != 0;
    let key = match code {
        123 => keys::LEFT,
        124 => keys::RIGHT,
        125 => keys::DOWN,
        126 => keys::UP,
        36 | 76 => keys::ENTER,
        115 => keys::HOME,
        116 => keys::PAGE_UP,
        121 => keys::PAGE_DOWN,
        // Backspace and forward Delete. A key held down deletes one item, not the wheel.
        51 | 117 if !repeated => keys::DELETE,
        51 | 117 => return true,
        2 => keys::D,
        _ => return false,
    };
    act(win, |session| session.key(key, moving));
    later(|win| {
        perform(win, Effect::FocusWheel);
    });
    true
}

pub(super) fn mouse_down(event: Id) {
    with(|win| wheelview::mouse(win, wheelview::Mouse::Down, place_of(event)));
}

pub(super) fn mouse_dragged(event: Id) {
    with(|win| wheelview::mouse(win, wheelview::Mouse::Dragged, place_of(event)));
}

pub(super) fn mouse_up(event: Id) {
    with(|win| wheelview::mouse(win, wheelview::Mouse::Up, place_of(event)));
}

fn place_of(event: Id) -> NSPoint {
    // SAFETY: a mouse event.
    unsafe { msg_send![event, locationInWindow] }
}

/// The button went down on a button of the row. `false` when it is not a new item.
pub(super) fn tile_down(this: *mut AnyObject, event: Id) -> bool {
    current().is_some_and(|win| wheelview::press_tile(&win, this, place_of(event)))
}

pub(super) fn drag_over(info: Id) -> usize {
    current().map_or(0, |win| wheelview::over(&win, info))
}

pub(super) fn drag_dropped(info: Id) -> bool {
    current().is_some_and(|win| wheelview::dropped(&win, info))
}

fn create(app: &AppState) -> Rc<Win> {
    let settings = Arc::new(MacSettings(app.clone()));
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let sent = queue.clone();
    let session = Session::new(
        settings.clone(),
        Arc::new(move |work| {
            sent.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(work);
            on_main(|| with(take_work));
        }),
    );
    let content = controls::dropping();
    let size = NSSize::new(960.0, 640.0);
    let content_rect = NSRect::new(objc2_foundation::NSPoint::new(0.0, 0.0), size);
    // SAFETY: the target and the window, set up on the main thread before they are shown. The
    // window is not released by closing: the last reference here does that.
    let (target, window) = unsafe {
        let target: Obj = msg_send![target_class(), new];
        let allocated: Allocated<AnyObject> = msg_send![window_class(), alloc];
        // Titled, closable, miniaturizable, resizable; a buffered store.
        let window: Obj = msg_send![allocated, initWithContentRect: content_rect,
            styleMask: 15usize, backing: 2usize, defer: false];
        let _: () = msg_send![&*window, setReleasedWhenClosed: false];
        let _: () = msg_send![&*window, setTitle: &*ns("Whirl Settings")];
        let _: () = msg_send![&*window, setContentMinSize: NSSize::new(860.0, 600.0)];
        let _: () = msg_send![&*window, setAutorecalculatesKeyViewLoop: false];
        let _: () = msg_send![&*window, setContentView: &*content];
        let _: () = msg_send![&*window, setDelegate: &*target];
        let _: () = msg_send![&*window, center];
        #[cfg(feature = "e2e")]
        if std::env::args_os().any(|arg| arg == "--e2e-dark") {
            let dark: Id = msg_send![class!(NSAppearance),
                appearanceNamed: &*ns("NSAppearanceNameDarkAqua")];
            let _: () = msg_send![&*window, setAppearance: dark];
        }
        (target, window)
    };
    let title = controls::label(Font::Heading, Ink::Plain);
    let status = controls::label(Font::Body, Ink::Quiet);
    // SAFETY: our own label. "Right" is 2 on Apple's processors and 1 on Intel's.
    unsafe {
        let right: isize = if cfg!(target_arch = "aarch64") { 2 } else { 1 };
        let _: () = msg_send![&*status, setAlignment: right];
    }
    let banner = controls::label(Font::Body, Ink::Error);
    let hint = controls::label(Font::Body, Ink::Quiet);
    let buttons = ["Undo", "Reload", "Keep editing", "Close without saving"].map(|words| {
        let button = controls::button(Look::Push, &target);
        // SAFETY: a button.
        unsafe {
            let _: () = msg_send![&*button, setTitle: &*ns(words)];
        }
        button
    });
    for (i, button) in buttons.iter().enumerate() {
        // SAFETY: a button.
        unsafe {
            let _: () = msg_send![&**button, setTag: TOP as isize * COLUMN + i as isize];
        }
        add(&content, button);
    }
    for label in [&title, &status, &banner, &hint] {
        add(&content, label);
    }
    let columns = std::array::from_fn(|_| {
        let (scroll, document) = controls::scroller();
        add(&content, &scroll);
        Column {
            scroll,
            document,
            items: Vec::new(),
            controls: Vec::new(),
        }
    });
    let wheel = controls::picture();
    let ghost = controls::label(Font::Body, Ink::Plain);
    // SAFETY: our own label.
    unsafe {
        let _: () = msg_send![&*ghost, setDrawsBackground: true];
        let _: () = msg_send![&*ghost, setBordered: true];
    }
    hide(&ghost, true);
    let document = controls::wheel_view();
    add(&document, &wheel);
    let mut columns: [Column; 4] = columns;
    // SAFETY: the scroll view of the places, whose document is replaced before anything is in it.
    unsafe {
        let _: () = msg_send![&*columns[ROWS].scroll, setDocumentView: &*document];
    }
    columns[ROWS].document = document;
    // Over everything.
    add(&content, &ghost);
    Rc::new(Win {
        app: app.clone(),
        settings,
        window,
        content,
        target,
        title,
        status,
        banner,
        hint,
        wheel,
        ghost,
        editing: RefCell::default(),
        buttons,
        ruler: Ruler::new(),
        session: RefCell::new(session),
        columns: RefCell::new(columns),
        queue,
        shown: Cell::new((false, false)),
        sheet: Cell::new(false),
        then: RefCell::default(),
    })
}

/// Takes in what the threads sent.
fn take_work(win: &Rc<Win>) {
    let sent = std::mem::take(&mut *win.queue.lock().unwrap_or_else(PoisonError::into_inner));
    for work in sent {
        act(win, |session| session.work(work));
    }
}

/// Shows the window, making it if there is none.
pub fn open(app: &AppState) {
    autoreleasepool(|_| {
        if let Some(win) = current() {
            front(&win);
            if !win.sheet.get() {
                act(&win, Session::shown_again);
            }
            return;
        }
        let win = create(app);
        WIN.with_borrow_mut(|slot| *slot = Some(win.clone()));
        let menu = menu(&win.target);
        set_regular(true, Some(&menu), Some(&win.target));
        load(&win);
        refresh(&win);
        front(&win);
        tracing::info!("settings window opened");
    });
}

/// Like `open`, on the Add-ons page.
pub fn open_addons(app: &AppState) {
    open(app);
    with(|win| {
        act(win, |session| {
            session.press(whirl_app::settings_ui::form::Cmd::Addons)
        });
    });
}

/// Closes the window, if it is open, and then does `then`. A window that has to ask first keeps
/// `then` until it is answered, and drops it if the person goes on editing.
pub fn close(then: impl FnOnce() + 'static) {
    let Some(win) = current() else {
        return then();
    };
    win.then.borrow_mut().push(Box::new(then));
    if win.sheet.get() {
        // SAFETY: ends the dialog of our own window, which answers it as cancelled.
        unsafe {
            let sheet: Id = msg_send![&*win.window, attachedSheet];
            if !sheet.is_null() {
                let _: () = msg_send![&*win.window, endSheet: sheet];
            }
        }
        // Once the answer has been taken in.
        on_main(|| on_main(|| with(should_close)));
        return;
    }
    should_close(&win);
}

/// Frees the window and everything in it.
fn destroy() {
    let Some(win) = WIN.with_borrow_mut(Option::take) else {
        return;
    };
    autoreleasepool(|_| {
        act(&win, Session::destroy);
        // SAFETY: our own window, which is not used again.
        unsafe {
            let _: () = msg_send![&*win.window, setDelegate: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![&*win.window, orderOut: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![&*win.window, close];
        }
        set_regular(false, None, None);
        let then = std::mem::take(&mut *win.then.borrow_mut());
        drop(win);
        tracing::info!("settings window closed");
        for then in then {
            then();
        }
    });
}
