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
];
