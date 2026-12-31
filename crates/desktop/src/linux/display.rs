//! What differs between the display systems. The wheel on screen (`ui`) and the rules' side
//! (`shell`) ask through this; each system has one, chosen at start.

use std::path::PathBuf;
use std::sync::OnceLock;

use whirl_app::run::Launch;
use whirl_app::session::{AppState, DragStep};
use whirl_core::layout::Bounds;

/// A "window" of the rules is a number that only the display gives a meaning.
pub trait Display: Sync {
    /// Makes what the wheel needs and reads events from here on. Once.
    fn start(&self) -> bool;

    /// The pointer, in the coordinates of [`Bounds`].
    fn pointer(&self) -> (i16, i16);
    /// Where a wheel at the pointer goes.
    fn place(&self) -> Option<Bounds>;
    /// Called after a place was only asked for, not shown at.
    fn drop_unshown(&self) {}
    /// Puts the wheel's window at `bounds`, on top, without the keyboard.
    fn show(&self, bounds: Bounds) -> bool;
    fn hide(&self);
    /// The wheel has its content; whether it was to have the keyboard is now known.
    fn settle(&self) {}
    /// Cuts what takes the mouse to the wheel.
    fn shape(&self, size: u32, ring_open: bool);
    /// The side in pixels of the picture of a wheel of side `size`.
    fn pixels(&self, size: u32) -> u32 {
        size
    }
    /// Shows the rows `top..top + height` of `pixels`, a BGRA picture `size` pixels square.
    fn present(&self, pixels: &[u8], size: u32, top: u32, height: u32);
    /// Waits until the server has what was sent.
    fn sync(&self);
    fn flush(&self);
    /// The wheel has the keyboard.
    fn has_keyboard(&self) -> bool;
    /// The keysym of the key `code` with the modifiers `state`.
    fn sym(&self, code: u8, state: u16) -> u32;

    /// Whether Whirl takes its shortcut from the system itself. Else the desktop's settings run
    /// `whirl --open`.
    fn grabs(&self) -> bool;
    fn registered(&self) -> Option<String>;
    fn claim(&self, hotkey: &str) -> Result<bool, &'static str>;
    fn release(&self, hotkey: &str) -> Result<(), &'static str>;
    fn take_escape(&self, mods: u32, on: bool);
    fn watch_escape(&self, on: bool);
    /// Whether the key of the Windows code `key` is down.
    fn is_down(&self, key: u16) -> bool;

    fn wheel(&self) -> Option<isize>;
    fn foreground(&self) -> isize;
    /// Asks for `window` to be given the keyboard.
    fn activate(&self, window: isize);
    fn launcher(&self) -> &'static dyn Launch;
    fn windows(&self) -> Result<Vec<(isize, String, String)>, String>;
    /// The selected text and the program's name, for the window `front`.
    fn front(&self, front: isize) -> (Option<String>, Option<String>);
    fn clipboard_files(&self) -> Result<Vec<PathBuf>, String>;

    fn takes_drops(&self) -> bool;
    fn drag(&self, app: &AppState, step: DragStep);
    fn dragging(&self) -> bool;
}

static DISPLAY: OnceLock<&'static dyn Display> = OnceLock::new();

pub fn set(display: &'static dyn Display) {
    let _ = DISPLAY.set(display);
}

pub fn get() -> &'static dyn Display {
    *DISPLAY.get().expect("connected at start")
}
