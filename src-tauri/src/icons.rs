// The icons Whirl offers, taken from lucide-react 0.460.0.
// Lucide is ISC licensed, and its Feather icons MIT: see THIRD-PARTY-NOTICES.txt.

/// One element of an icon, on Lucide's 24 x 24 grid.
pub enum Shape {
    /// SVG path data.
    Path(&'static str),
    /// Centre and radius.
    Circle(f32, f32, f32),
    /// Left, top, width, height and corner radius.
    Rect(f32, f32, f32, f32, f32),
}

#[rustfmt::skip]
pub static ICONS: &[(&str, &[Shape])] = &[
    (
        "Laptop",
        &[
            Shape::Path("M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16"),
        ],
    ),
    (
        "Tablet",
        &[
            Shape::Rect(4.0, 2.0, 16.0, 20.0, 2.0),
            Shape::Path("M12 18L12.01 18"),
        ],
    ),
    (
        "Watch",
        &[
            Shape::Circle(12.0, 12.0, 6.0),
            Shape::Path("M12 10 12 12 13 13"),
            Shape::Path("m16.13 7.66-.81-4.05a2 2 0 0 0-2-1.61h-2.68a2 2 0 0 0-2 1.61l-.78 4.05"),
            Shape::Path("m7.88 16.36.8 4a2 2 0 0 0 2 1.61h2.72a2 2 0 0 0 2-1.61l.81-4.05"),
        ],
    ),
    (
        "Signal",
        &[
            Shape::Path("M2 20h.01"),
            Shape::Path("M7 20v-4"),
            Shape::Path("M12 20v-8"),
            Shape::Path("M17 20V8"),
            Shape::Path("M22 4v16"),
        ],
    ),
    (
        "SignalZero",
        &[
            Shape::Path("M2 20h.01"),
        ],
    ),
    (
        "LayoutGrid",
        &[
            Shape::Rect(3.0, 3.0, 7.0, 7.0, 1.0),
            Shape::Rect(14.0, 3.0, 7.0, 7.0, 1.0),
            Shape::Rect(14.0, 14.0, 7.0, 7.0, 1.0),
            Shape::Rect(3.0, 14.0, 7.0, 7.0, 1.0),
        ],
    ),
    (
        "Folder",
        &[
            Shape::Path("M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"),
        ],
    ),
    (
        "Terminal",
        &[
            Shape::Path("M4 17 10 11 4 5"),
            Shape::Path("M12 19L20 19"),
        ],
    ),
    (
        "Repeat",
        &[
            Shape::Path("m17 2 4 4-4 4"),
            Shape::Path("M3 11v-1a4 4 0 0 1 4-4h14"),
            Shape::Path("m7 22-4-4 4-4"),
            Shape::Path("M21 13v1a4 4 0 0 1-4 4H3"),
        ],
    ),
    (
        "Scan",
        &[
            Shape::Path("M3 7V5a2 2 0 0 1 2-2h2"),
            Shape::Path("M17 3h2a2 2 0 0 1 2 2v2"),
            Shape::Path("M21 17v2a2 2 0 0 1-2 2h-2"),
            Shape::Path("M7 21H5a2 2 0 0 1-2-2v-2"),
        ],
    ),
    (
        "AppWindow",
        &[
            Shape::Rect(2.0, 4.0, 20.0, 16.0, 2.0),
            Shape::Path("M10 4v4"),
            Shape::Path("M2 8h20"),
            Shape::Path("M6 4v4"),
        ],
    ),
    (
        "Clipboard",
        &[
            Shape::Rect(8.0, 2.0, 8.0, 4.0, 1.0),
            Shape::Path("M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"),
        ],
    ),
    (
        "Settings",
        &[
            Shape::Path("M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"),
            Shape::Circle(12.0, 12.0, 3.0),
        ],
    ),
    (
        "StickyNote",
        &[
            Shape::Path("M16 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V8Z"),
            Shape::Path("M15 3v4a2 2 0 0 0 2 2h4"),
        ],
    ),
    (
        "Calculator",
        &[
            Shape::Rect(4.0, 2.0, 16.0, 20.0, 2.0),
            Shape::Path("M8 6L16 6"),
            Shape::Path("M16 14L16 18"),
            Shape::Path("M16 10h.01"),
            Shape::Path("M12 10h.01"),
            Shape::Path("M8 10h.01"),
            Shape::Path("M12 14h.01"),
            Shape::Path("M8 14h.01"),
            Shape::Path("M12 18h.01"),
            Shape::Path("M8 18h.01"),
        ],
    ),
    (
        "Activity",
        &[
            Shape::Path("M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"),
        ],
    ),
    (
        "Download",
        &[
            Shape::Path("M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"),
            Shape::Path("M7 10 12 15 17 10"),
            Shape::Path("M12 15L12 3"),
        ],
    ),
    (
        "FileText",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M10 9H8"),
            Shape::Path("M16 13H8"),
            Shape::Path("M16 17H8"),
        ],
    ),
    (
        "Image",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Circle(9.0, 9.0, 2.0),
            Shape::Path("m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"),
        ],
    ),
    (
        "Clock",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
            Shape::Path("M12 6 12 12 16 14"),
        ],
    ),
    (
        "Monitor",
        &[
            Shape::Rect(2.0, 3.0, 20.0, 14.0, 2.0),
            Shape::Path("M8 21L16 21"),
            Shape::Path("M12 17L12 21"),
        ],
    ),
    (
        "RefreshCw",
        &[
            Shape::Path("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"),
            Shape::Path("M21 3v5h-5"),
            Shape::Path("M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"),
            Shape::Path("M8 16H3v5"),
        ],
    ),
    (
        "Network",
        &[
            Shape::Rect(16.0, 16.0, 6.0, 6.0, 1.0),
            Shape::Rect(2.0, 16.0, 6.0, 6.0, 1.0),
            Shape::Rect(9.0, 2.0, 6.0, 6.0, 1.0),
            Shape::Path("M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"),
            Shape::Path("M12 12V8"),
        ],
    ),
    (
        "Play",
        &[
            Shape::Path("M6 3 20 12 6 21 6 3z"),
        ],
    ),
    (
        "Sparkles",
        &[
            Shape::Path("M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"),
            Shape::Path("M20 3v4"),
            Shape::Path("M22 5h-4"),
            Shape::Path("M4 17v2"),
            Shape::Path("M5 18H3"),
        ],
    ),
    (
        "FileDown",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M12 18v-6"),
            Shape::Path("m9 15 3 3 3-3"),
        ],
    ),
    (
        "Files",
        &[
            Shape::Path("M20 7h-3a2 2 0 0 1-2-2V2"),
            Shape::Path("M9 18a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h7l4 4v10a2 2 0 0 1-2 2Z"),
            Shape::Path("M3 7.6v12.8A1.6 1.6 0 0 0 4.6 22h9.8"),
        ],
    ),
    (
        "FolderOpen",
        &[
            Shape::Path("m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"),
        ],
    ),
    (
        "History",
        &[
            Shape::Path("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"),
            Shape::Path("M3 3v5h5"),
            Shape::Path("M12 7v5l4 2"),
        ],
    ),
    (
        "Trash2",
        &[
            Shape::Path("M3 6h18"),
            Shape::Path("M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"),
            Shape::Path("M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"),
            Shape::Path("M10 11L10 17"),
            Shape::Path("M14 11L14 17"),
        ],
    ),
    (
        "Moon",
        &[
            Shape::Path("M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"),
        ],
    ),
    (
        "VolumeX",
        &[
            Shape::Path("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Shape::Path("M22 9L16 15"),
            Shape::Path("M16 9L22 15"),
        ],
    ),
    (
        "Wifi",
        &[
            Shape::Path("M12 20h.01"),
            Shape::Path("M2 8.82a15 15 0 0 1 20 0"),
            Shape::Path("M5 12.859a10 10 0 0 1 14 0"),
            Shape::Path("M8.5 16.429a5 5 0 0 1 7 0"),
        ],
    ),
    (
        "Lock",
        &[
            Shape::Rect(3.0, 11.0, 18.0, 11.0, 2.0),
            Shape::Path("M7 11V7a5 5 0 0 1 10 0v4"),
        ],
    ),
    (
        "Power",
        &[
            Shape::Path("M12 2v10"),
            Shape::Path("M18.4 6.6a9 9 0 1 1-12.77.04"),
        ],
    ),
    (
        "PowerOff",
        &[
            Shape::Path("M18.36 6.64A9 9 0 0 1 20.77 15"),
            Shape::Path("M6.16 6.16a9 9 0 1 0 12.68 12.68"),
            Shape::Path("M12 2v4"),
            Shape::Path("m2 2 20 20"),
        ],
    ),
    (
        "Smile",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
            Shape::Path("M8 14s1.5 2 4 2 4-2 4-2"),
            Shape::Path("M9 9L9.01 9"),
            Shape::Path("M15 9L15.01 9"),
        ],
    ),
    (
        "SkipForward",
        &[
            Shape::Path("M5 4 15 12 5 20 5 4z"),
            Shape::Path("M19 5L19 19"),
        ],
    ),
    (
        "SkipBack",
        &[
            Shape::Path("M19 20 9 12 19 4 19 20z"),
            Shape::Path("M5 19L5 5"),
        ],
    ),
    (
        "Wrench",
        &[
            Shape::Path("M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"),
        ],
    ),
    (
        "Search",
        &[
            Shape::Circle(11.0, 11.0, 8.0),
            Shape::Path("m21 21-4.3-4.3"),
        ],
    ),
    (
        "Copy",
        &[
            Shape::Rect(8.0, 8.0, 14.0, 14.0, 2.0),
            Shape::Path("M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"),
        ],
    ),
    (
        "CaseSensitive",
        &[
            Shape::Path("m3 15 4-8 4 8"),
            Shape::Path("M4 13h6"),
            Shape::Circle(18.0, 12.0, 3.0),
            Shape::Path("M21 9v6"),
        ],
    ),
    (
        "CaseUpper",
        &[
            Shape::Path("m3 15 4-8 4 8"),
            Shape::Path("M4 13h6"),
            Shape::Path("M15 11h4.5a2 2 0 0 1 0 4H15V7h4a2 2 0 0 1 0 4"),
        ],
    ),
    (
        "CaseLower",
        &[
            Shape::Circle(7.0, 12.0, 3.0),
            Shape::Path("M10 9v6"),
            Shape::Circle(17.0, 12.0, 3.0),
            Shape::Path("M14 7v8"),
        ],
    ),
    (
        "Minus",
        &[
            Shape::Path("M5 12h14"),
        ],
    ),
    (
        "Hash",
        &[
            Shape::Path("M4 9L20 9"),
            Shape::Path("M4 15L20 15"),
            Shape::Path("M10 3L8 21"),
            Shape::Path("M16 3L14 21"),
        ],
    ),
    (
        "FlaskConical",
        &[
            Shape::Path("M10 2v7.527a2 2 0 0 1-.211.896L4.72 20.55a1 1 0 0 0 .9 1.45h12.76a1 1 0 0 0 .9-1.45l-5.069-10.127A2 2 0 0 1 14 9.527V2"),
            Shape::Path("M8.5 2h7"),
            Shape::Path("M7 16h10"),
        ],
    ),
    (
        "GitBranch",
        &[
            Shape::Path("M6 3L6 15"),
            Shape::Circle(18.0, 6.0, 3.0),
            Shape::Circle(6.0, 18.0, 3.0),
            Shape::Path("M18 9a9 9 0 0 1-9 9"),
        ],
    ),
    (
        "AlignLeft",
        &[
            Shape::Path("M15 12H3"),
            Shape::Path("M17 18H3"),
            Shape::Path("M21 6H3"),
        ],
    ),
    (
        "Bug",
        &[
            Shape::Path("m8 2 1.88 1.88"),
            Shape::Path("M14.12 3.88 16 2"),
            Shape::Path("M9 7.13v-1a3.003 3.003 0 1 1 6 0v1"),
            Shape::Path("M12 20c-3.3 0-6-2.7-6-6v-3a4 4 0 0 1 4-4h4a4 4 0 0 1 4 4v3c0 3.3-2.7 6-6 6"),
            Shape::Path("M12 20v-9"),
            Shape::Path("M6.53 9C4.6 8.8 3 7.1 3 5"),
            Shape::Path("M6 13H2"),
            Shape::Path("M3 21c0-2.1 1.7-3.9 3.8-4"),
            Shape::Path("M20.97 5c0 2.1-1.6 3.8-3.5 4"),
            Shape::Path("M22 13h-4"),
            Shape::Path("M17.2 17c2.1.1 3.8 1.9 3.8 4"),
        ],
    ),
    (
        "PenLine",
        &[
            Shape::Path("M12 20h9"),
            Shape::Path("M16.376 3.622a1 1 0 0 1 3.002 3.002L7.368 18.635a2 2 0 0 1-.855.506l-2.872.838a.5.5 0 0 1-.62-.62l.838-2.872a2 2 0 0 1 .506-.854z"),
        ],
    ),
    (
        "Video",
        &[
            Shape::Path("m16 13 5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5"),
            Shape::Rect(2.0, 6.0, 14.0, 12.0, 2.0),
        ],
    ),
    (
        "Music",
        &[
            Shape::Path("M9 18V5l12-2v13"),
            Shape::Circle(6.0, 18.0, 3.0),
            Shape::Circle(18.0, 16.0, 3.0),
        ],
    ),
    (
        "Minimize2",
        &[
            Shape::Path("M4 14 10 14 10 20"),
            Shape::Path("M20 10 14 10 14 4"),
            Shape::Path("M14 10L21 3"),
            Shape::Path("M3 21L10 14"),
        ],
    ),
    (
        "MapPinOff",
        &[
            Shape::Path("M12.75 7.09a3 3 0 0 1 2.16 2.16"),
            Shape::Path("M17.072 17.072c-1.634 2.17-3.527 3.912-4.471 4.727a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 1.432-4.568"),
            Shape::Path("m2 2 20 20"),
            Shape::Path("M8.475 2.818A8 8 0 0 1 20 10c0 1.183-.31 2.377-.81 3.533"),
            Shape::Path("M9.13 9.13a3 3 0 0 0 3.74 3.74"),
        ],
    ),
    (
        "Equal",
        &[
            Shape::Path("M5 9L19 9"),
            Shape::Path("M5 15L19 15"),
        ],
    ),
    (
        "Sparkle",
        &[
            Shape::Path("M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"),
        ],
    ),
    (
        "Circle",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
        ],
    ),
    (
        "Undo2",
        &[
            Shape::Path("M9 14 4 9l5-5"),
            Shape::Path("M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"),
        ],
    ),
    (
        "Globe",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
            Shape::Path("M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"),
            Shape::Path("M2 12h20"),
        ],
    ),
    (
        "Mail",
        &[
            Shape::Rect(2.0, 4.0, 20.0, 16.0, 2.0),
            Shape::Path("m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7"),
        ],
    ),
    (
        "Code",
        &[
            Shape::Path("M16 18 22 12 16 6"),
            Shape::Path("M8 6 2 12 8 18"),
        ],
    ),
    (
        "FileSpreadsheet",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M8 13h2"),
            Shape::Path("M14 13h2"),
            Shape::Path("M8 17h2"),
            Shape::Path("M14 17h2"),
        ],
    ),
    (
        "BookOpen",
        &[
            Shape::Path("M12 7v14"),
            Shape::Path("M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"),
        ],
    ),
    (
        "Archive",
        &[
            Shape::Rect(2.0, 3.0, 20.0, 5.0, 1.0),
            Shape::Path("M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"),
            Shape::Path("M10 12h4"),
        ],
    ),
    (
        "RotateCcw",
        &[
            Shape::Path("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"),
            Shape::Path("M3 3v5h5"),
        ],
    ),
    (
        "RotateCw",
        &[
            Shape::Path("M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"),
            Shape::Path("M21 3v5h-5"),
        ],
    ),
    (
        "IterationCcw",
        &[
            Shape::Path("M20 10c0-4.4-3.6-8-8-8s-8 3.6-8 8 3.6 8 8 8h8"),
            Shape::Path("M16 14 L20 18 L16 22"),
        ],
    ),
    (
        "IterationCw",
        &[
            Shape::Path("M4 10c0-4.4 3.6-8 8-8s8 3.6 8 8-3.6 8-8 8H4"),
            Shape::Path("M8 22 L4 18 L8 14"),
        ],
    ),
    (
        "FlipHorizontal2",
        &[
            Shape::Path("m3 7 5 5-5 5V7"),
            Shape::Path("m21 7-5 5 5 5V7"),
            Shape::Path("M12 20v2"),
            Shape::Path("M12 14v2"),
            Shape::Path("M12 8v2"),
            Shape::Path("M12 2v2"),
        ],
    ),
    (
        "FlipVertical2",
        &[
            Shape::Path("m17 3-5 5-5-5h10"),
            Shape::Path("m17 21-5-5-5 5h10"),
            Shape::Path("M4 12H2"),
            Shape::Path("M10 12H8"),
            Shape::Path("M16 12h-2"),
            Shape::Path("M22 12h-2"),
        ],
    ),
    (
        "FileImage",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Circle(10.0, 12.0, 2.0),
            Shape::Path("m20 17-1.296-1.296a2.41 2.41 0 0 0-3.408 0L9 22"),
        ],
    ),
    (
        "FileVideo",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("m10 11 5 3-5 3v-6Z"),
        ],
    ),
    (
        "FileMusic",
        &[
            Shape::Path("M10.5 22H18a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v8.4"),
            Shape::Path("M8 18v-7.7L16 9v7"),
            Shape::Circle(14.0, 16.0, 2.0),
            Shape::Circle(6.0, 18.0, 2.0),
        ],
    ),
    (
        "FileCode",
        &[
            Shape::Path("M10 12.5 8 15l2 2.5"),
            Shape::Path("m14 12.5 2 2.5-2 2.5"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"),
        ],
    ),
    (
        "FileArchive",
        &[
            Shape::Path("M10 12v-1"),
            Shape::Path("M10 18v-2"),
            Shape::Path("M10 7V6"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M15.5 22H18a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v16a2 2 0 0 0 .274 1.01"),
            Shape::Circle(10.0, 20.0, 2.0),
        ],
    ),
    (
        "FileAudio",
        &[
            Shape::Path("M17.5 22h.5a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v3"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M2 19a2 2 0 1 1 4 0v1a2 2 0 1 1-4 0v-4a6 6 0 0 1 12 0v4a2 2 0 1 1-4 0v-1a2 2 0 1 1 4 0"),
        ],
    ),
    (
        "FileType",
        &[
            Shape::Path("M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M9 13v-1h6v1"),
            Shape::Path("M12 12v6"),
            Shape::Path("M11 18h2"),
        ],
    ),
    (
        "Film",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M7 3v18"),
            Shape::Path("M3 7.5h4"),
            Shape::Path("M3 12h18"),
            Shape::Path("M3 16.5h4"),
            Shape::Path("M17 3v18"),
            Shape::Path("M17 7.5h4"),
            Shape::Path("M17 16.5h4"),
        ],
    ),
    (
        "SignalLow",
        &[
            Shape::Path("M2 20h.01"),
            Shape::Path("M7 20v-4"),
        ],
    ),
    (
        "SignalMedium",
        &[
            Shape::Path("M2 20h.01"),
            Shape::Path("M7 20v-4"),
            Shape::Path("M12 20v-8"),
        ],
    ),
    (
        "SignalHigh",
        &[
            Shape::Path("M2 20h.01"),
            Shape::Path("M7 20v-4"),
            Shape::Path("M12 20v-8"),
            Shape::Path("M17 20V8"),
        ],
    ),
    (
        "Clapperboard",
        &[
            Shape::Path("M20.2 6 3 11l-.9-2.4c-.3-1.1.3-2.2 1.3-2.5l13.5-4c1.1-.3 2.2.3 2.5 1.3Z"),
            Shape::Path("m6.2 5.3 3.1 3.9"),
            Shape::Path("m12.4 3.4 3.1 4"),
            Shape::Path("M3 11h18v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"),
        ],
    ),
    (
        "Images",
        &[
            Shape::Path("M18 22H4a2 2 0 0 1-2-2V6"),
            Shape::Path("m22 13-1.296-1.296a2.41 2.41 0 0 0-3.408 0L11 18"),
            Shape::Circle(12.0, 8.0, 2.0),
            Shape::Rect(6.0, 2.0, 16.0, 16.0, 2.0),
        ],
    ),
    (
        "Camera",
        &[
            Shape::Path("M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"),
            Shape::Circle(12.0, 13.0, 3.0),
        ],
    ),
    (
        "Aperture",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
            Shape::Path("m14.31 8 5.74 9.94"),
            Shape::Path("M9.69 8h11.48"),
            Shape::Path("m7.38 12 5.74-9.94"),
            Shape::Path("M9.69 16 3.95 6.06"),
            Shape::Path("M14.31 16H2.83"),
            Shape::Path("m16.62 12-5.74 9.94"),
        ],
    ),
    (
        "Disc3",
        &[
            Shape::Circle(12.0, 12.0, 10.0),
            Shape::Path("M6 12c0-1.7.7-3.2 1.8-4.2"),
            Shape::Circle(12.0, 12.0, 2.0),
            Shape::Path("M18 12c0 1.7-.7 3.2-1.8 4.2"),
        ],
    ),
    (
        "Bell",
        &[
            Shape::Path("M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"),
            Shape::Path("M10.3 21a1.94 1.94 0 0 0 3.4 0"),
        ],
    ),
    (
        "Headphones",
        &[
            Shape::Path("M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"),
        ],
    ),
    (
        "AudioLines",
        &[
            Shape::Path("M2 10v3"),
            Shape::Path("M6 6v11"),
            Shape::Path("M10 3v18"),
            Shape::Path("M14 8v7"),
            Shape::Path("M18 5v13"),
            Shape::Path("M22 10v3"),
        ],
    ),
    (
        "AudioWaveform",
        &[
            Shape::Path("M2 13a2 2 0 0 0 2-2V7a2 2 0 0 1 4 0v13a2 2 0 0 0 4 0V4a2 2 0 0 1 4 0v13a2 2 0 0 0 4 0v-4a2 2 0 0 1 2-2"),
        ],
    ),
    (
        "Gauge",
        &[
            Shape::Path("m12 14 4-4"),
            Shape::Path("M3.34 19a10 10 0 1 1 17.32 0"),
        ],
    ),
    (
        "Captions",
        &[
            Shape::Rect(3.0, 5.0, 18.0, 14.0, 2.0),
            Shape::Path("M7 15h4M15 15h2M7 11h2M13 11h4"),
        ],
    ),
    (
        "ImagePlay",
        &[
            Shape::Path("m11 16-5 5"),
            Shape::Path("M11 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v6.5"),
            Shape::Path("M15.765 22a.5.5 0 0 1-.765-.424V13.38a.5.5 0 0 1 .765-.424l5.878 3.674a1 1 0 0 1 0 1.696z"),
            Shape::Circle(9.0, 9.0, 2.0),
        ],
    ),
    (
        "Gem",
        &[
            Shape::Path("M6 3h12l4 6-10 13L2 9Z"),
            Shape::Path("M11 3 8 9l4 13 4-13-3-6"),
            Shape::Path("M2 9h20"),
        ],
    ),
    (
        "Radio",
        &[
            Shape::Path("M4.9 19.1C1 15.2 1 8.8 4.9 4.9"),
            Shape::Path("M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"),
            Shape::Circle(12.0, 12.0, 2.0),
            Shape::Path("M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"),
            Shape::Path("M19.1 4.9C23 8.8 23 15.1 19.1 19"),
        ],
    ),
    (
        "Share2",
        &[
            Shape::Circle(18.0, 5.0, 3.0),
            Shape::Circle(6.0, 12.0, 3.0),
            Shape::Circle(18.0, 19.0, 3.0),
            Shape::Path("M8.59 13.51L15.42 17.49"),
            Shape::Path("M15.41 6.51L8.59 10.49"),
        ],
    ),
    (
        "Scaling",
        &[
            Shape::Path("M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"),
            Shape::Path("M14 15H9v-5"),
            Shape::Path("M16 3h5v5"),
            Shape::Path("M21 3 9 15"),
        ],
    ),
    (
        "Combine",
        &[
            Shape::Path("M10 18H5a3 3 0 0 1-3-3v-1"),
            Shape::Path("M14 2a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2"),
            Shape::Path("M20 2a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2"),
            Shape::Path("m7 21 3-3-3-3"),
            Shape::Rect(14.0, 14.0, 8.0, 8.0, 2.0),
            Shape::Rect(2.0, 2.0, 8.0, 8.0, 2.0),
        ],
    ),
    (
        "Mic",
        &[
            Shape::Path("M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"),
            Shape::Path("M19 10v2a7 7 0 0 1-14 0v-2"),
            Shape::Path("M12 19L12 22"),
        ],
    ),
    (
        "Volume2",
        &[
            Shape::Path("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Shape::Path("M16 9a5 5 0 0 1 0 6"),
            Shape::Path("M19.364 18.364a9 9 0 0 0 0-12.728"),
        ],
    ),
    (
        "Palette",
        &[
            Shape::Circle(13.5, 6.5, 0.5),
            Shape::Circle(17.5, 10.5, 0.5),
            Shape::Circle(8.5, 7.5, 0.5),
            Shape::Circle(6.5, 12.5, 0.5),
            Shape::Path("M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"),
        ],
    ),
    (
        "MessageSquare",
        &[
            Shape::Path("M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"),
        ],
    ),
    (
        "Gamepad2",
        &[
            Shape::Path("M6 11L10 11"),
            Shape::Path("M8 9L8 13"),
            Shape::Path("M15 12L15.01 12"),
            Shape::Path("M18 10L18.01 10"),
            Shape::Path("M17.32 5H6.68a4 4 0 0 0-3.978 3.59c-.006.052-.01.101-.017.152C2.604 9.416 2 14.456 2 16a3 3 0 0 0 3 3c1 0 1.5-.5 2-1l1.414-1.414A2 2 0 0 1 9.828 16h4.344a2 2 0 0 1 1.414.586L17 18c.5.5 1 1 2 1a3 3 0 0 0 3-3c0-1.545-.604-6.584-.685-7.258-.007-.05-.011-.1-.017-.151A4 4 0 0 0 17.32 5z"),
        ],
    ),
    (
        "Zap",
        &[
            Shape::Path("M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"),
        ],
    ),
    (
        "Layers",
        &[
            Shape::Path("m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"),
            Shape::Path("m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"),
            Shape::Path("m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"),
        ],
    ),
    (
        "Apple",
        &[
            Shape::Path("M12 20.94c1.5 0 2.75 1.06 4 1.06 3 0 6-8 6-12.22A4.91 4.91 0 0 0 17 5c-2.22 0-4 1.44-5 2-1-.56-2.78-2-5-2a4.9 4.9 0 0 0-5 4.78C2 14 5 22 8 22c1.25 0 2.5-1.06 4-1.06Z"),
            Shape::Path("M10 2c1 .5 2 2 2 5"),
        ],
    ),
    (
        "Grid2x2",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M3 12h18"),
            Shape::Path("M12 3v18"),
        ],
    ),
    (
        "Crop",
        &[
            Shape::Path("M6 2v14a2 2 0 0 0 2 2h14"),
            Shape::Path("M18 22V8a2 2 0 0 0-2-2H2"),
        ],
    ),
    (
        "Scissors",
        &[
            Shape::Circle(6.0, 6.0, 3.0),
            Shape::Path("M8.12 8.12 12 12"),
            Shape::Path("M20 4 8.12 15.88"),
            Shape::Circle(6.0, 18.0, 3.0),
            Shape::Path("M14.8 14.8 20 20"),
        ],
    ),
    (
        "ListFilter",
        &[
            Shape::Path("M3 6h18"),
            Shape::Path("M7 12h10"),
            Shape::Path("M10 18h4"),
        ],
    ),
    (
        "Bookmark",
        &[
            Shape::Path("m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"),
        ],
    ),
    (
        "FilePen",
        &[
            Shape::Path("M12.5 22H18a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v9.5"),
            Shape::Path("M14 2v4a2 2 0 0 0 2 2h4"),
            Shape::Path("M13.378 15.626a1 1 0 1 0-3.004-3.004l-5.01 5.012a2 2 0 0 0-.506.854l-.837 2.87a.5.5 0 0 0 .62.62l2.87-.837a2 2 0 0 0 .854-.506z"),
        ],
    ),
    (
        "ScrollText",
        &[
            Shape::Path("M15 12h-5"),
            Shape::Path("M15 8h-5"),
            Shape::Path("M19 17V5a2 2 0 0 0-2-2H4"),
            Shape::Path("M8 21h12a2 2 0 0 0 2-2v-1a1 1 0 0 0-1-1H11a1 1 0 0 0-1 1v1a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v2a1 1 0 0 0 1 1h3"),
        ],
    ),
    (
        "Table",
        &[
            Shape::Path("M12 3v18"),
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M3 9h18"),
            Shape::Path("M3 15h18"),
        ],
    ),
    (
        "Sheet",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M3 9L21 9"),
            Shape::Path("M3 15L21 15"),
            Shape::Path("M9 9L9 21"),
            Shape::Path("M15 9L15 21"),
        ],
    ),
    (
        "Rows3",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M21 9H3"),
            Shape::Path("M21 15H3"),
        ],
    ),
    (
        "Braces",
        &[
            Shape::Path("M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"),
            Shape::Path("M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"),
        ],
    ),
    (
        "Brackets",
        &[
            Shape::Path("M16 3h3v18h-3"),
            Shape::Path("M8 21H5V3h3"),
        ],
    ),
    (
        "ListTree",
        &[
            Shape::Path("M21 12h-8"),
            Shape::Path("M21 6H8"),
            Shape::Path("M21 18h-8"),
            Shape::Path("M3 6v4c0 1.1.9 2 2 2h3"),
            Shape::Path("M3 10v6c0 1.1.9 2 2 2h3"),
        ],
    ),
    (
        "IndentIncrease",
        &[
            Shape::Path("M21 12H11"),
            Shape::Path("M21 18H11"),
            Shape::Path("M21 6H11"),
            Shape::Path("m3 8 4 4-4 4"),
        ],
    ),
    (
        "Package",
        &[
            Shape::Path("M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"),
            Shape::Path("M12 22V12"),
            Shape::Path("m3.3 7 7.703 4.734a2 2 0 0 0 1.994 0L20.7 7"),
            Shape::Path("m7.5 4.27 9 5.15"),
        ],
    ),
    (
        "Box",
        &[
            Shape::Path("M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z"),
            Shape::Path("m3.3 7 8.7 5 8.7-5"),
            Shape::Path("M12 22V12"),
        ],
    ),
    (
        "Boxes",
        &[
            Shape::Path("M2.97 12.92A2 2 0 0 0 2 14.63v3.24a2 2 0 0 0 .97 1.71l3 1.8a2 2 0 0 0 2.06 0L12 19v-5.5l-5-3-4.03 2.42Z"),
            Shape::Path("m7 16.5-4.74-2.85"),
            Shape::Path("m7 16.5 5-3"),
            Shape::Path("M7 16.5v5.17"),
            Shape::Path("M12 13.5V19l3.97 2.38a2 2 0 0 0 2.06 0l3-1.8a2 2 0 0 0 .97-1.71v-3.24a2 2 0 0 0-.97-1.71L17 10.5l-5 3Z"),
            Shape::Path("m17 16.5-5-3"),
            Shape::Path("m17 16.5 4.74-2.85"),
            Shape::Path("M17 16.5v5.17"),
            Shape::Path("M7.97 4.42A2 2 0 0 0 7 6.13v4.37l5 3 5-3V6.13a2 2 0 0 0-.97-1.71l-3-1.8a2 2 0 0 0-2.06 0l-3 1.8Z"),
            Shape::Path("M12 8 7.26 5.15"),
            Shape::Path("m12 8 4.74-2.85"),
            Shape::Path("M12 13.5V8"),
        ],
    ),
    (
        "Container",
        &[
            Shape::Path("M22 7.7c0-.6-.4-1.2-.8-1.5l-6.3-3.9a1.72 1.72 0 0 0-1.7 0l-10.3 6c-.5.2-.9.8-.9 1.4v6.6c0 .5.4 1.2.8 1.5l6.3 3.9a1.72 1.72 0 0 0 1.7 0l10.3-6c.5-.3.9-1 .9-1.5Z"),
            Shape::Path("M10 21.9V14L2.1 9.1"),
            Shape::Path("m10 14 11.9-6.9"),
            Shape::Path("M14 19.8v-8.1"),
            Shape::Path("M18 17.5V9.4"),
        ],
    ),
    (
        "Shapes",
        &[
            Shape::Path("M8.3 10a.7.7 0 0 1-.626-1.079L11.4 3a.7.7 0 0 1 1.198-.043L16.3 8.9a.7.7 0 0 1-.572 1.1Z"),
            Shape::Rect(3.0, 14.0, 7.0, 7.0, 1.0),
            Shape::Circle(17.5, 17.5, 3.5),
        ],
    ),
    (
        "Pyramid",
        &[
            Shape::Path("M2.5 16.88a1 1 0 0 1-.32-1.43l9-13.02a1 1 0 0 1 1.64 0l9 13.01a1 1 0 0 1-.32 1.44l-8.51 4.86a2 2 0 0 1-1.98 0Z"),
            Shape::Path("M12 2v20"),
        ],
    ),
    (
        "Cuboid",
        &[
            Shape::Path("m21.12 6.4-6.05-4.06a2 2 0 0 0-2.17-.05L2.95 8.41a2 2 0 0 0-.95 1.7v5.82a2 2 0 0 0 .88 1.66l6.05 4.07a2 2 0 0 0 2.17.05l9.95-6.12a2 2 0 0 0 .95-1.7V8.06a2 2 0 0 0-.88-1.66Z"),
            Shape::Path("M10 22v-8L2.25 9.15"),
            Shape::Path("m10 14 11.77-6.87"),
        ],
    ),
    (
        "Map",
        &[
            Shape::Path("M14.106 5.553a2 2 0 0 0 1.788 0l3.659-1.83A1 1 0 0 1 21 4.619v12.764a1 1 0 0 1-.553.894l-4.553 2.277a2 2 0 0 1-1.788 0l-4.212-2.106a2 2 0 0 0-1.788 0l-3.659 1.83A1 1 0 0 1 3 19.381V6.618a1 1 0 0 1 .553-.894l4.553-2.277a2 2 0 0 1 1.788 0z"),
            Shape::Path("M15 5.764v15"),
            Shape::Path("M9 3.236v15"),
        ],
    ),
    (
        "MapPin",
        &[
            Shape::Path("M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0"),
            Shape::Circle(12.0, 10.0, 3.0),
        ],
    ),
    (
        "Route",
        &[
            Shape::Circle(6.0, 19.0, 3.0),
            Shape::Path("M9 19h8.5a3.5 3.5 0 0 0 0-7h-11a3.5 3.5 0 0 1 0-7H15"),
            Shape::Circle(18.0, 5.0, 3.0),
        ],
    ),
    (
        "MapPinned",
        &[
            Shape::Path("M18 8c0 3.613-3.869 7.429-5.393 8.795a1 1 0 0 1-1.214 0C9.87 15.429 6 11.613 6 8a6 6 0 0 1 12 0"),
            Shape::Circle(12.0, 8.0, 2.0),
            Shape::Path("M8.714 14h-3.71a1 1 0 0 0-.948.683l-2.004 6A1 1 0 0 0 3 22h18a1 1 0 0 0 .948-1.316l-2-6a1 1 0 0 0-.949-.684h-3.712"),
        ],
    ),
    (
        "Contact",
        &[
            Shape::Path("M16 2v2"),
            Shape::Path("M7 22v-2a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v2"),
            Shape::Path("M8 2v2"),
            Shape::Circle(12.0, 11.0, 3.0),
            Shape::Rect(3.0, 4.0, 18.0, 18.0, 2.0),
        ],
    ),
    (
        "Type",
        &[
            Shape::Path("M4 7 L4 4 L20 4 L20 7"),
            Shape::Path("M9 20L15 20"),
            Shape::Path("M12 4L12 20"),
        ],
    ),
    (
        "Snail",
        &[
            Shape::Path("M2 13a6 6 0 1 0 12 0 4 4 0 1 0-8 0 2 2 0 0 0 4 0"),
            Shape::Circle(10.0, 13.0, 8.0),
            Shape::Path("M2 21h12c4.4 0 8-3.6 8-8V7a2 2 0 1 0-4 0v6"),
            Shape::Path("M18 3 19.1 5.2"),
            Shape::Path("M22 3 20.9 5.2"),
        ],
    ),
    (
        "Turtle",
        &[
            Shape::Path("m12 10 2 4v3a1 1 0 0 0 1 1h2a1 1 0 0 0 1-1v-3a8 8 0 1 0-16 0v3a1 1 0 0 0 1 1h2a1 1 0 0 0 1-1v-3l2-4h4Z"),
            Shape::Path("M4.82 7.9 8 10"),
            Shape::Path("M15.18 7.9 12 10"),
            Shape::Path("M16.93 10H20a2 2 0 0 1 0 4H2"),
        ],
    ),
    (
        "Footprints",
        &[
            Shape::Path("M4 16v-2.38C4 11.5 2.97 10.5 3 8c.03-2.72 1.49-6 4.5-6C9.37 2 10 3.8 10 5.5c0 3.11-2 5.66-2 8.68V16a2 2 0 1 1-4 0Z"),
            Shape::Path("M20 20v-2.38c0-2.12 1.03-3.12 1-5.62-.03-2.72-1.49-6-4.5-6C14.63 6 14 7.8 14 9.5c0 3.11 2 5.66 2 8.68V20a2 2 0 1 0 4 0Z"),
            Shape::Path("M16 17h4"),
            Shape::Path("M4 13h4"),
        ],
    ),
    (
        "Rabbit",
        &[
            Shape::Path("M13 16a3 3 0 0 1 2.24 5"),
            Shape::Path("M18 12h.01"),
            Shape::Path("M18 21h-8a4 4 0 0 1-4-4 7 7 0 0 1 7-7h.2L9.6 6.4a1 1 0 1 1 2.8-2.8L15.8 7h.2c3.3 0 6 2.7 6 6v1a2 2 0 0 1-2 2h-1a3 3 0 0 0-3 3"),
            Shape::Path("M20 8.54V4a2 2 0 1 0-4 0v3"),
            Shape::Path("M7.612 12.524a3 3 0 1 0-1.6 4.3"),
        ],
    ),
    (
        "FastForward",
        &[
            Shape::Path("M13 19 L22 12 L13 5 L13 19 Z"),
            Shape::Path("M2 19 L11 12 L2 5 L2 19 Z"),
        ],
    ),
    (
        "Rocket",
        &[
            Shape::Path("M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"),
            Shape::Path("m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"),
            Shape::Path("M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"),
            Shape::Path("M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"),
        ],
    ),
    (
        "ListOrdered",
        &[
            Shape::Path("M10 12h11"),
            Shape::Path("M10 18h11"),
            Shape::Path("M10 6h11"),
            Shape::Path("M4 10h2"),
            Shape::Path("M4 6h1v4"),
            Shape::Path("M6 18H4c0-1 2-2 2-3s-1-1.5-2-1"),
        ],
    ),
    (
        "ArrowDownAZ",
        &[
            Shape::Path("m3 16 4 4 4-4"),
            Shape::Path("M7 20V4"),
            Shape::Path("M20 8h-5"),
            Shape::Path("M15 10V6.5a2.5 2.5 0 0 1 5 0V10"),
            Shape::Path("M15 14h5l-5 6h5"),
        ],
    ),
    (
        "CalendarArrowDown",
        &[
            Shape::Path("m14 18 4 4 4-4"),
            Shape::Path("M16 2v4"),
            Shape::Path("M18 14v8"),
            Shape::Path("M21 11.354V6a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h7.343"),
            Shape::Path("M3 10h18"),
            Shape::Path("M8 2v4"),
        ],
    ),
    (
        "MessageCircle",
        &[
            Shape::Path("M7.9 20A9 9 0 1 0 4 16.1L2 22Z"),
        ],
    ),
    (
        "Tv",
        &[
            Shape::Rect(2.0, 7.0, 20.0, 15.0, 2.0),
            Shape::Path("M17 2 L12 7 L7 2"),
        ],
    ),
    (
        "Smartphone",
        &[
            Shape::Rect(5.0, 2.0, 14.0, 20.0, 2.0),
            Shape::Path("M12 18h.01"),
        ],
    ),
    (
        "Timer",
        &[
            Shape::Path("M10 2L14 2"),
            Shape::Path("M12 14L15 11"),
            Shape::Circle(12.0, 14.0, 8.0),
        ],
    ),
    (
        "Shrink",
        &[
            Shape::Path("m15 15 6 6m-6-6v4.8m0-4.8h4.8"),
            Shape::Path("M9 19.8V15m0 0H4.2M9 15l-6 6"),
            Shape::Path("M15 4.2V9m0 0h4.8M15 9l6-6"),
            Shape::Path("M9 4.2V9m0 0H4.2M9 9 3 3"),
        ],
    ),
    (
        "Expand",
        &[
            Shape::Path("m21 21-6-6m6 6v-4.8m0 4.8h-4.8"),
            Shape::Path("M3 16.2V21m0 0h4.8M3 21l6-6"),
            Shape::Path("M21 7.8V3m0 0h-4.8M21 3l-6 6"),
            Shape::Path("M3 7.8V3m0 0h4.8M3 3l6 6"),
        ],
    ),
    (
        "Minimize",
        &[
            Shape::Path("M8 3v3a2 2 0 0 1-2 2H3"),
            Shape::Path("M21 8h-3a2 2 0 0 1-2-2V3"),
            Shape::Path("M3 16h3a2 2 0 0 1 2 2v3"),
            Shape::Path("M16 21v-3a2 2 0 0 1 2-2h3"),
        ],
    ),
    (
        "Maximize",
        &[
            Shape::Path("M8 3H5a2 2 0 0 0-2 2v3"),
            Shape::Path("M21 8V5a2 2 0 0 0-2-2h-3"),
            Shape::Path("M3 16v3a2 2 0 0 0 2 2h3"),
            Shape::Path("M16 21h3a2 2 0 0 0 2-2v-3"),
        ],
    ),
    (
        "HardDrive",
        &[
            Shape::Path("M22 12L2 12"),
            Shape::Path("M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"),
            Shape::Path("M6 16L6.01 16"),
            Shape::Path("M10 16L10.01 16"),
        ],
    ),
    (
        "Feather",
        &[
            Shape::Path("M12.67 19a2 2 0 0 0 1.416-.588l6.154-6.172a6 6 0 0 0-8.49-8.49L5.586 9.914A2 2 0 0 0 5 11.328V18a1 1 0 0 0 1 1z"),
            Shape::Path("M16 8 2 22"),
            Shape::Path("M17.5 15H9"),
        ],
    ),
    (
        "ArrowDown",
        &[
            Shape::Path("M12 5v14"),
            Shape::Path("m19 12-7 7-7-7"),
        ],
    ),
    (
        "ArrowRight",
        &[
            Shape::Path("M5 12h14"),
            Shape::Path("m12 5 7 7-7 7"),
        ],
    ),
    (
        "GalleryVertical",
        &[
            Shape::Path("M3 2h18"),
            Shape::Rect(3.0, 6.0, 18.0, 12.0, 2.0),
            Shape::Path("M3 22h18"),
        ],
    ),
    (
        "ChevronFirst",
        &[
            Shape::Path("m17 18-6-6 6-6"),
            Shape::Path("M7 6v12"),
        ],
    ),
    (
        "Tally1",
        &[
            Shape::Path("M4 4v16"),
        ],
    ),
    (
        "Tally2",
        &[
            Shape::Path("M4 4v16"),
            Shape::Path("M9 4v16"),
        ],
    ),
    (
        "ArrowDownUp",
        &[
            Shape::Path("m3 16 4 4 4-4"),
            Shape::Path("M7 20V4"),
            Shape::Path("m21 8-4-4-4 4"),
            Shape::Path("M17 4v16"),
        ],
    ),
    (
        "Columns2",
        &[
            Shape::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
            Shape::Path("M12 3v18"),
        ],
    ),
    (
        "RectangleVertical",
        &[
            Shape::Rect(6.0, 2.0, 12.0, 20.0, 2.0),
        ],
    ),
    (
        "Dot",
        &[
            Shape::Circle(12.1, 12.1, 1.0),
        ],
    ),
    (
        "ArrowRightToLine",
        &[
            Shape::Path("M17 12H3"),
            Shape::Path("m11 18 6-6-6-6"),
            Shape::Path("M21 5v14"),
        ],
    ),
    (
        "SeparatorVertical",
        &[
            Shape::Path("M12 3L12 21"),
            Shape::Path("M8 8 L4 12 L8 16"),
            Shape::Path("M16 16 L20 12 L16 8"),
        ],
    ),
    (
        "Binary",
        &[
            Shape::Rect(14.0, 14.0, 4.0, 6.0, 2.0),
            Shape::Rect(6.0, 4.0, 4.0, 6.0, 2.0),
            Shape::Path("M6 20h4"),
            Shape::Path("M14 10h4"),
            Shape::Path("M6 14h2v6"),
            Shape::Path("M14 4h2v6"),
        ],
    ),
    (
        "Flame",
        &[
            Shape::Path("M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z"),
        ],
    ),
    (
        "Brush",
        &[
            Shape::Path("m9.06 11.9 8.07-8.06a2.85 2.85 0 1 1 4.03 4.03l-8.06 8.08"),
            Shape::Path("M7.07 14.94c-1.66 0-3 1.35-3 3.02 0 1.33-2.5 1.52-2 2.02 1.08 1.1 2.49 2.02 4 2.02 2.2 0 4-1.8 4-4.04a3.01 3.01 0 0 0-3-3.02z"),
        ],
    ),
];
