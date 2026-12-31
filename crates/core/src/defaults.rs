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
        icon_motion: true,
    }
}

fn everyday(system: System) -> SetDef {
    set(
        "everyday",
        "Everything",
        vec![
            ring("Apps", "LayoutGrid", apps(system)),
            ring("Folders", "Folder", folders(system)),
            run_ring(system),
            ring(
                "Convert",
                "Repeat",
                vec![
                    child(
                        "Last file",
                        "FileDown",
                        convert(ConvertSource::LastDownload),
                    ),
                    child("Copied", "Files", convert(ConvertSource::ClipboardFiles)),
                    child("Pick file", "FolderOpen", convert(ConvertSource::Pick)),
                ],
            ),
            match system {
                System::Windows | System::Mac => leaf("Snip", "Scan", Action::Snip),
                System::Linux => None,
            },
            slot("Windows", "AppWindow", Body::OpenWindows),
            clips(system),
            ring("System", "Settings", system_ring(system)),
        ],
    )
}

fn apps(system: System) -> Vec<Child> {
    match system {
        System::Windows => vec![
            child("Notepad", "StickyNote", open("notepad.exe")),
            child("Calc", "Calculator", open("calc.exe")),
            child("Terminal", "Terminal", open("powershell.exe")),
            child("Tasks", "Activity", open("taskmgr.exe")),
            child("Explorer", "Folder", open("explorer.exe")),
        ],
        System::Mac => vec![
            child(
                "TextEdit",
                "StickyNote",
                open("/System/Applications/TextEdit.app"),
            ),
            child(
                "Calc",
                "Calculator",
                open("/System/Applications/Calculator.app"),
            ),
            child(
                "Terminal",
                "Terminal",
                open("/System/Applications/Utilities/Terminal.app"),
            ),
            child(
                "Tasks",
                "Activity",
                open("/System/Applications/Utilities/Activity Monitor.app"),
            ),
            child(
                "Finder",
                "Folder",
                open("/System/Library/CoreServices/Finder.app"),
            ),
        ],
        // The `xdg:` names are for the Linux app to look up: each desktop has its own programs.
        System::Linux => vec![
            child("Browser", "Globe", open("xdg:browser")),
            child("Terminal", "Terminal", open("xdg:terminal")),
            child("Files", "Folder", open("~/")),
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
        child("Downloads", "Download", open(downloads)),
        child("Documents", "FileText", open(documents)),
        child("Pictures", "Image", open(pictures)),
        child("Desktop", "Monitor", open(desktop)),
    ];
    // Only Windows has a folder of the recent files.
    if system == System::Windows {
        all.push(child("Recent", "Clock", open("shell:Recent")));
    }
    all
}

fn run_ring(system: System) -> Option<Slot> {
    let children = match system {
        System::Windows => vec![
            child("Flush DNS", "RefreshCw", run("ipconfig /flushdns")),
            child("IP info", "Network", run("cmd /k ipconfig")),
            child("Run box", "Play", keys("Win+R")),
            child("Cleanup", "Sparkles", run("cleanmgr")),
        ],
        // Command+Space is Spotlight.
        System::Mac => vec![
            child(
                "IP info",
                "Network",
                open("x-apple.systempreferences:com.apple.preference.network"),
            ),
            child("Run box", "Play", keys("Win+Space")),
        ],
        // Nothing here is the same on every desktop.
        System::Linux => return None,
    };
    ring("Run", "Terminal", children)
}

fn clips(system: System) -> Option<Slot> {
    let clear = child(
        "Clear all",
        "Trash2",
        system_command(SystemCommand::ClearClipboardHistory),
    );
    let children = match system {
        System::Windows => vec![child("History", "History", keys("Win+V")), clear],
        // macOS keeps no history, so this empties the clipboard.
        System::Mac => vec![clear],
        System::Linux => return None,
    };
    ring("Clips", "Clipboard", children)
}

fn system_ring(system: System) -> Vec<Child> {
    use SystemCommand as S;
    let all = [
        ("Dark mode", "Moon", S::DarkMode),
        ("Mute", "VolumeX", S::Mute),
        ("Wi-Fi", "Wifi", S::Wifi),
        ("Lock", "Lock", S::Lock),
        ("Sleep", "Moon", S::Sleep),
        ("Restart", "Power", S::Restart),
        ("Shut down", "PowerOff", S::ShutDown),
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
        System::Windows => leaf("Emoji", "Smile", keys("Win+.")),
        // Control+Command+Space is the character viewer.
        System::Mac => leaf("Emoji", "Smile", keys("Ctrl+Win+Space")),
        System::Linux => None,
    };
    // Whirl's own settings window is only on Windows so far.
    let settings = match system {
        System::Windows => leaf("Settings", "Wrench", system_command(S::WhirlSettings)),
        System::Mac | System::Linux => None,
    };
    let of_the_system = match system {
        System::Windows => leaf("Windows", "Monitor", open("ms-settings:")),
        System::Mac => leaf(
            "Mac",
            "Monitor",
            open("x-apple.systempreferences:com.apple.preference"),
        ),
        System::Linux => None,
    };
    set(
        "more",
        "More",
        vec![
            emoji,
            leaf("Play", "Play", system_command(S::PlayPause)),
            leaf("Next", "SkipForward", system_command(S::NextTrack)),
            leaf("Previous", "SkipBack", system_command(S::PreviousTrack)),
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
            leaf("Search", "Search", text_op(TextOp::Search)),
            leaf("Copy", "Copy", text_op(TextOp::Copy)),
            ring(
                "Case",
                "CaseSensitive",
                vec![
                    child("UPPER", "CaseUpper", text_op(TextOp::Upper)),
                    child("lower", "CaseLower", text_op(TextOp::Lower)),
                    child("Title", "CaseSensitive", text_op(TextOp::Title)),
                    child("kebab", "Minus", text_op(TextOp::Kebab)),
                ],
            ),
            leaf("Count", "Hash", text_op(TextOp::Count)),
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
                leaf("Run", "Play", keys("Ctrl+F5")),
                leaf("Test", "FlaskConical", keys("Ctrl+; A")),
                leaf("Source", "GitBranch", keys("Ctrl+Shift+G")),
                leaf("Format", "AlignLeft", keys("Shift+Alt+F")),
                leaf("Terminal", "Terminal", keys("Ctrl+`")),
                leaf("Find", "Search", keys("Ctrl+Shift+F")),
                leaf("Debug", "Bug", keys("F5")),
                leaf("Rename", "PenLine", keys("F2")),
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
