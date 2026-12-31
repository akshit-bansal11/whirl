//! The words and targets that differ between systems, chosen when Whirl is built. The names are
//! those the systems use themselves. The keys' names are with the shortcuts, in `whirl-core`.

use whirl_core::config::{Action, Body};
use whirl_core::defaults::first_start;

use super::form::Tile;

const MAC: bool = cfg!(target_os = "macos");
const LINUX: bool = cfg!(target_os = "linux");

/// The name of the tile with the system's own commands.
pub const SYSTEM_TILE: &str = if MAC || LINUX { "System" } else { "Windows" };

pub const AUTOSTART: &str = if MAC || LINUX {
    "Start at login"
} else {
    "Start with Windows"
};

pub const SNIP_HINT: &str = if MAC || LINUX {
    "Opens the screenshot tool."
} else {
    "Opens the Snipping Tool."
};

pub const SHORTCUT_HINT: &str = if MAC {
    "Press the new shortcut, for example Option+Q. Escape leaves this field."
} else {
    "Press the new shortcut, for example Alt+Q. Escape leaves this field."
};

/// The command of a new Command item.
pub const COMMAND: &str = if MAC {
    "open -a Terminal"
} else if LINUX {
    "xdg-open ."
} else {
    "cmd"
};

/// The program of a new item that switches to one.
pub const SWITCH_TO: &str = if MAC {
    "finder"
} else if LINUX {
    "firefox"
} else {
    "explorer.exe"
};

/// The label and target of a new App item: the first app of the first wheel.
pub fn app() -> (String, String) {
    first_of(0)
}

/// The label and target of a new folder item: the first folder of the first wheel.
pub fn folder() -> (String, String) {
    first_of(1)
}

/// The first item of a submenu of the wheel a new install starts with, so that there is one list
/// of what each system has.
fn first_of(slot: usize) -> (String, String) {
    let config = first_start();
    let first = config
        .sets
        .first()
        .and_then(|set| set.slots.get(slot))
        .and_then(Option::as_ref)
        .and_then(|slot| match &slot.body {
            Body::Ring(children) => children.first(),
            _ => None,
        });
    match first {
        Some(child) => match &child.action {
            Action::Open { target } => (child.label.clone(), target.clone()),
            _ => Default::default(),
        },
        None => Default::default(),
    }
}

/// Whether the target, in lower case, names a program and not a file or folder.
pub fn is_app(lower: &str) -> bool {
    lower.starts_with("shell:appsfolder")
        || lower.ends_with(".exe")
        || lower.ends_with(".lnk")
        || (MAC && lower.trim_end_matches('/').ends_with(".app"))
        || (LINUX
            && (lower.ends_with(".desktop") || matches!(lower, "xdg:browser" | "xdg:terminal")))
}

/// Whether a new item of this kind is offered here: Linux has no one screenshot tool.
pub fn offered(tile: Tile) -> bool {
    !(LINUX && tile == Tile::Snip)
}

#[cfg(test)]
mod tests;
