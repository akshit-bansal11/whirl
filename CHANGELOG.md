# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- 143 more built-in icons.
- A new Settings window in which you edit the wheel itself: click, drag and drop, or use the keyboard. Files, programs and web links can be dropped onto a slot.
- Engine for own SVG icons: an SVG file or pasted text in most forms is turned into an icon.
- An item that opens an app gets the app's own icon, and one that opens a website the site's favicon. Website icons can be switched off with `siteIcons`.

### Changed

- One press of Escape closes the wheel from anywhere, also while files are dragged and after a drop. Down closes a ring.
- Escape closes the settings window.
- After Escape during a conversion, its result shows again only if something failed.
- Rings and pages open faster.

## [0.1.0]

### Added

- Written in Rust alone, with no web engine: the wheel and the settings window are drawn with Windows itself.
- A left click on the tray icon opens the wheel; the menu is on the right button.
- Shortcuts with the Windows key, written as `Win`.
- A round menu that opens at the mouse pointer with Alt+Q, used by mouse or keyboard.
- Wheels for apps, folders, commands, open windows, clipboard history and system actions.
- A wheel for selected text and one for VS Code.
- Converting dragged, copied or picked files with a built-in converter, with progress, cancel and undo: pictures, PDF, video, audio, subtitles, documents, sheets, data, archives, e-books, fonts, 3D models, maps, contacts and DXF drawings.
- A Converter tab in Settings with the defaults for new files.
- A settings window for the wheels, the shortcut and starting with Windows.
- Support for Windows contrast themes.
- An installer for 64-bit Windows, with the third-party licence notices.

[Unreleased]: https://github.com/akshit-bansal11/whirl/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/akshit-bansal11/whirl/releases/tag/v0.1.0
