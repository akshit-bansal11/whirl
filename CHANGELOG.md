# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Whirl is written in Rust alone and needs no web engine: the wheel and the settings window are drawn with Windows itself.
- A left click on the tray icon opens the wheel; the menu is on the right button.
- A shortcut with the Windows key written as `Win` can be registered.

## [0.1.0]

### Added

- A round menu that opens at the mouse pointer with Alt+Q, used by mouse or keyboard.
- Wheels for apps, folders, commands, open windows, clipboard history and system actions.
- A wheel for selected text and one for VS Code.
- Converting dragged, copied or picked files through Filee, with progress, cancel and undo.
- A settings window for the wheels, the shortcut and starting with Windows.
- Support for Windows contrast themes.
- An installer for 64-bit Windows, with the third-party licence notices.
