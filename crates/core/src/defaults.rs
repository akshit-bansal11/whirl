//! The menu a new install starts with.

use crate::config::{
    Action, AppWheel, Body, CONFIG_VERSION, Child, Config, ConvertSource, SLOTS, SetDef, Slot,
    SystemCommand, TextOp,
};

pub fn defaults() -> Config {
    Config {
        convert: Default::default(),
        site_icons: true,
        version: CONFIG_VERSION,
        hotkey: "Alt+KeyQ".to_string(),
        sets: vec![everyday(), more()],
        text: text(),
        apps: vec![vscode()],
        pick: Default::default(),
    }
}

fn everyday() -> SetDef {
    use SystemCommand as S;
    set(
        "everyday",
        "Everything",
        vec![
            ring(
                "Apps",
                "LayoutGrid",
                vec![
                    child("Notepad", "StickyNote", open("notepad.exe")),
                    child("Calc", "Calculator", open("calc.exe")),
                    child("Terminal", "Terminal", open("powershell.exe")),
                    child("Tasks", "Activity", open("taskmgr.exe")),
                    child("Explorer", "Folder", open("explorer.exe")),
                ],
            ),
            ring(
                "Folders",
                "Folder",
                vec![
                    child("Downloads", "Download", open("shell:Downloads")),
                    child("Documents", "FileText", open("shell:Personal")),
                    child("Pictures", "Image", open("shell:My Pictures")),
                    child("Desktop", "Monitor", open("shell:Desktop")),
                    child("Recent", "Clock", open("shell:Recent")),
                ],
            ),
            ring(
                "Run",
                "Terminal",
                vec![
                    child("Flush DNS", "RefreshCw", run("ipconfig /flushdns")),
                    child("IP info", "Network", run("cmd /k ipconfig")),
                    child("Run box", "Play", keys("Win+R")),
                    child("Cleanup", "Sparkles", run("cleanmgr")),
                ],
            ),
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
            leaf("Snip", "Scan", Action::Snip),
            slot("Windows", "AppWindow", Body::OpenWindows),
            ring(
                "Clips",
                "Clipboard",
                vec![
                    child("History", "History", keys("Win+V")),
                    child("Clear all", "Trash2", system(S::ClearClipboardHistory)),
                ],
            ),
            ring(
                "System",
                "Settings",
                vec![
                    child("Dark mode", "Moon", system(S::DarkMode)),
                    child("Mute", "VolumeX", system(S::Mute)),
                    child("Wi-Fi", "Wifi", system(S::Wifi)),
                    child("Lock", "Lock", system(S::Lock)),
                    child("Sleep", "Moon", system(S::Sleep)),
                    child("Restart", "Power", system(S::Restart)),
                    child("Shut down", "PowerOff", system(S::ShutDown)),
                ],
            ),
        ],
    )
}

fn more() -> SetDef {
    use SystemCommand as S;
    set(
        "more",
        "More",
        vec![
            leaf("Emoji", "Smile", keys("Win+.")),
            leaf("Play", "Play", system(S::PlayPause)),
            leaf("Next", "SkipForward", system(S::NextTrack)),
            leaf("Previous", "SkipBack", system(S::PreviousTrack)),
            leaf("Settings", "Wrench", system(S::WhirlSettings)),
            leaf("Windows", "Monitor", open("ms-settings:")),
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

/// Pads the unnamed slots with empty ones.
fn set(id: &str, name: &str, mut slots: Vec<Option<Slot>>) -> SetDef {
    slots.resize(SLOTS, None);
    SetDef {
        id: id.to_string(),
        name: name.to_string(),
        slots,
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
        action,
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

fn system(command: SystemCommand) -> Action {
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

    #[test]
    fn defaults_are_valid() {
        assert_eq!(validate(&defaults()), Ok(()));
    }
}
