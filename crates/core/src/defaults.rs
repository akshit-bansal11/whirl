//! The menu a new install starts with.

use crate::config::{
    Action, AppWheel, Body, CONFIG_VERSION, Child, Config, ConvertSource, SetDef, Slot,
    SystemCommand, TextOp,
};

/// The systems that start with a menu of their own: the slices are the same, at the same places,
/// and what they open and run is each system's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum System {
    Windows,
    Mac,
    Linux,
}

impl System {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Windows
        }
    }
}

/// The menu of Windows.
pub fn defaults() -> Config {
    for_system(System::Windows)
}

/// The menu a new install starts with here.
pub fn first_start() -> Config {
    for_system(System::current())
}

pub fn for_system(system: System) -> Config {
    Config {
        convert: Default::default(),
        site_icons: true,
        version: CONFIG_VERSION,
        hotkey: "Alt+KeyQ".to_string(),
        sets: vec![everyday(system), more(system)],
        text: text(),
        // Apps are told apart by their .exe name, which only Windows has.
        apps: match system {
            System::Windows => vec![vscode()],
            System::Mac | System::Linux => Vec::new(),
        },
        pick: Default::default(),
        font: String::new(),
        font_size: 100,
        wheel_size: 100,
        icon_size: 100,
        icon_weight: Default::default(),
    }
}

fn everyday(system: System) -> SetDef {
    set(
        "everyday",
        "Everything",
        vec![
            ring("Apps", "lib:apps", apps(system)),
            ring("Folders", "lib:folder", folders(system)),
            run_ring(system),
            ring(
                "Convert",
                "lib:swap",
                vec![
                    child(
                        "Last file",
                        "lib:file-down",
                        convert(ConvertSource::LastDownload),
                    ),
                    child("Copied", "lib:copy", convert(ConvertSource::ClipboardFiles)),
                    child("Pick file", "lib:folder-open", convert(ConvertSource::Pick)),
                ],
            ),
            match system {
                System::Windows | System::Mac => leaf("Snip", "lib:crop", Action::Snip),
                System::Linux => None,
            },
            slot("Windows", "lib:app-window", Body::OpenWindows),
            clips(system),
            ring("System", "lib:laptop", system_ring(system)),
        ],
    )
}

fn apps(system: System) -> Vec<Child> {
    match system {
        System::Windows => vec![
            child("Notepad", "lib:sticky-note", open("notepad.exe")),
            child("Calc", "lib:calculator", open("calc.exe")),
            child("Terminal", "lib:terminal", open("powershell.exe")),
            child("Tasks", "lib:activity", open("taskmgr.exe")),
            child("Explorer", "lib:folder", open("explorer.exe")),
        ],
        System::Mac => vec![
            child(
                "TextEdit",
                "lib:sticky-note",
                open("/System/Applications/TextEdit.app"),
            ),
            child(
                "Calc",
                "lib:calculator",
                open("/System/Applications/Calculator.app"),
            ),
            child(
                "Terminal",
                "lib:terminal",
                open("/System/Applications/Utilities/Terminal.app"),
            ),
            child(
                "Tasks",
                "lib:activity",
                open("/System/Applications/Utilities/Activity Monitor.app"),
            ),
            child(
                "Finder",
                "lib:folder",
                open("/System/Library/CoreServices/Finder.app"),
            ),
        ],
        // The `xdg:` names are for the Linux app to look up: each desktop has its own programs.
        System::Linux => vec![
            child("Browser", "lib:globe", open("xdg:browser")),
            child("Terminal", "lib:terminal", open("xdg:terminal")),
            child("Files", "lib:folder", open("~/")),
        ],
    }
}

fn folders(system: System) -> Vec<Child> {
    let [downloads, documents, pictures, desktop] = match system {
        System::Windows => [
            "shell:Downloads",
            "shell:Personal",
            "shell:My Pictures",
            "shell:Desktop",
        ],
        System::Mac => ["~/Downloads", "~/Documents", "~/Pictures", "~/Desktop"],
        // The names of the person's folders differ with the language.
        System::Linux => [
            "xdg:download",
            "xdg:documents",
            "xdg:pictures",
            "xdg:desktop",
        ],
    };
    let mut all = vec![
        child("Downloads", "lib:download", open(downloads)),
        child("Documents", "lib:docs", open(documents)),
        child("Pictures", "lib:gallery", open(pictures)),
        child("Desktop", "lib:monitor", open(desktop)),
    ];
    // Only Windows has a folder of the recent files.
    if system == System::Windows {
        all.push(child("Recent", "lib:history", open("shell:Recent")));
    }
    all
}

fn run_ring(system: System) -> Option<Slot> {
    let children = match system {
        System::Windows => vec![
            child("Flush DNS", "lib:reconnect", run("ipconfig /flushdns")),
            child("IP info", "lib:network", run("cmd /k ipconfig")),
            child("Run box", "lib:play", keys("Win+R")),
            child("Cleanup", "lib:sparkles", run("cleanmgr")),
        ],
        // Command+Space is Spotlight.
        System::Mac => vec![
            child(
                "IP info",
                "lib:network",
                open("x-apple.systempreferences:com.apple.preference.network"),
            ),
            child("Run box", "lib:play", keys("Win+Space")),
        ],
        // Nothing here is the same on every desktop.
        System::Linux => return None,
    };
    ring("Run", "lib:terminal", children)
}

fn clips(system: System) -> Option<Slot> {
    let clear = child(
        "Clear all",
        "lib:trash",
        system_command(SystemCommand::ClearClipboardHistory),
    );
    let children = match system {
        System::Windows => vec![child("History", "lib:history", keys("Win+V")), clear],
        // macOS keeps no history, so this empties the clipboard.
        System::Mac => vec![clear],
        System::Linux => return None,
    };
    ring("Clips", "lib:clipboard", children)
}

fn system_ring(system: System) -> Vec<Child> {
    use SystemCommand as S;
    let all = [
        ("Dark mode", "lib:theme", S::DarkMode),
        ("Mute", "lib:volume-mute", S::Mute),
        ("Wi-Fi", "lib:wifi", S::Wifi),
        ("Lock", "lib:lock", S::Lock),
        ("Sleep", "lib:moon", S::Sleep),
        ("Restart", "lib:refresh", S::Restart),
        ("Shut down", "lib:power", S::ShutDown),
    ];
    all.into_iter()
        .filter(|&(_, _, command)| match system {
            System::Windows => true,
            System::Mac => command != S::DarkMode,
            System::Linux => command == S::Mute,
        })
        .map(|(label, icon, command)| child(label, icon, system_command(command)))
        .collect()
}

fn more(system: System) -> SetDef {
    use SystemCommand as S;
    let emoji = match system {
        System::Windows => leaf("Emoji", "lib:smile", keys("Win+.")),
        // Control+Command+Space is the character viewer.
        System::Mac => leaf("Emoji", "lib:smile", keys("Ctrl+Win+Space")),
        System::Linux => None,
    };
    // Whirl's own settings window is only on Windows so far.
    let settings = match system {
        System::Windows => leaf("Settings", "lib:settings", system_command(S::WhirlSettings)),
        System::Mac | System::Linux => None,
    };
    let of_the_system = match system {
        System::Windows => leaf("Windows", "lib:sliders", open("ms-settings:")),
        System::Mac => leaf(
            "Mac",
            "lib:sliders",
            open("x-apple.systempreferences:com.apple.preference"),
        ),
        System::Linux => None,
    };
    set(
        "more",
        "More",
        vec![
            emoji,
            leaf("Play", "lib:play", system_command(S::PlayPause)),
            leaf("Next", "lib:next", system_command(S::NextTrack)),
            leaf("Previous", "lib:previous", system_command(S::PreviousTrack)),
            settings,
            of_the_system,
        ],
    )
}

fn text() -> SetDef {
    set(
        "text",
        "Selected text",
        vec![
            leaf("Search", "lib:search", text_op(TextOp::Search)),
            leaf("Copy", "lib:copy", text_op(TextOp::Copy)),
            ring(
                "Case",
                "lib:case-sensitive",
                vec![
                    child("UPPER", "lib:case-upper", text_op(TextOp::Upper)),
                    child("lower", "lib:case-lower", text_op(TextOp::Lower)),
                    child("Title", "lib:text", text_op(TextOp::Title)),
                    child("kebab", "lib:minus", text_op(TextOp::Kebab)),
                ],
            ),
            leaf("Count", "lib:hash", text_op(TextOp::Count)),
        ],
    )
}

fn vscode() -> AppWheel {
    AppWheel {
        exe: "code.exe".to_string(),
        set: set(
            "vscode",
            "VS Code",
            vec![
                leaf("Run", "lib:play", keys("Ctrl+F5")),
                leaf("Test", "lib:flask", keys("Ctrl+; A")),
                leaf("Source", "lib:git-branch", keys("Ctrl+Shift+G")),
                leaf("Format", "lib:align-left", keys("Shift+Alt+F")),
                leaf("Terminal", "lib:terminal", keys("Ctrl+`")),
                leaf("Find", "lib:search", keys("Ctrl+Shift+F")),
                leaf("Debug", "lib:bug", keys("F5")),
                leaf("Rename", "lib:pen-line", keys("F2")),
            ],
        ),
    }
}

fn set(id: &str, name: &str, slots: Vec<Option<Slot>>) -> SetDef {
    SetDef {
        id: id.to_string(),
        name: name.to_string(),
        slots: slots.into_iter().flatten().collect(),
    }
}

/// Default ids are the label in lowercase with dashes for spaces.
fn id_of(label: &str) -> String {
    label.to_ascii_lowercase().replace(' ', "-")
}

fn slot(label: &str, icon: &str, body: Body) -> Option<Slot> {
    Some(Slot {
        id: id_of(label),
        label: label.to_string(),
        icon: icon.to_string(),
        body,
    })
}

fn leaf(label: &str, icon: &str, action: Action) -> Option<Slot> {
    slot(label, icon, Body::Action(action))
}

fn ring(label: &str, icon: &str, children: Vec<Child>) -> Option<Slot> {
    slot(label, icon, Body::Ring(children))
}

fn child(label: &str, icon: &str, action: Action) -> Child {
    Child {
        id: id_of(label),
        label: label.to_string(),
        icon: icon.to_string(),
        action: Some(action),
        items: Vec::new(),
    }
}

fn open(target: &str) -> Action {
    Action::Open {
        target: target.to_string(),
    }
}

fn run(command: &str) -> Action {
    Action::Run {
        command: command.to_string(),
    }
}

fn keys(keys: &str) -> Action {
    Action::Keys {
        keys: keys.to_string(),
    }
}

fn system_command(command: SystemCommand) -> Action {
    Action::System { command }
}

fn convert(source: ConvertSource) -> Action {
    Action::Convert { source }
}

fn text_op(op: TextOp) -> Action {
    Action::Text { op }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::validate;

    const ALL: [System; 3] = [System::Windows, System::Mac, System::Linux];

    #[test]
    fn defaults_are_valid() {
        for system in ALL {
            assert_eq!(validate(&for_system(system)), Ok(()), "{system:?}");
        }
    }

    /// What a new Windows install writes. A change here changes what Windows users get.
    #[test]
    fn the_windows_menu_is_written_byte_for_byte() {
        let written = serde_json::to_string(&for_system(System::Windows)).unwrap();
        assert_eq!(written, include_str!("defaults_windows.json").trim_end());
    }

    #[test]
    fn the_slices_keep_their_order_everywhere() {
        let windows = for_system(System::Windows);
        for system in [System::Mac, System::Linux] {
            for (set, theirs) in for_system(system).sets.iter().zip(&windows.sets) {
                // A system may lack an item; those after it then move up.
                let order: Vec<usize> = set
                    .slots
                    .iter()
                    .filter_map(|slot| {
                        theirs
                            .slots
                            .iter()
                            .position(|t| t.id == slot.id && t.icon == slot.icon)
                    })
                    .collect();
                assert!(
                    !order.is_empty() && order.is_sorted(),
                    "{system:?} {order:?}"
                );
            }
        }
    }

    #[test]
    fn no_windows_target_reaches_another_system() {
        for system in [System::Mac, System::Linux] {
            let json = serde_json::to_string(&for_system(system)).unwrap();
            for target in [".exe", "shell:", "ms-settings:", "ipconfig", "Win+R"] {
                assert!(!json.contains(target), "{system:?} {target}");
            }
        }
    }
}
