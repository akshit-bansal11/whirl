# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- The dot of the open page is a pill, so it differs in shape as well as in colour. The dots are further apart and easier to hit.
- Each section of Settings keeps its own scroll position.
- Tick boxes in Settings are larger to hit.
- "Delete" is the word for items, wheels, icons and steps. Add-ons keep "Remove".
- After an item or a wheel is deleted, Settings says that Ctrl+Z (Cmd+Z on a Mac) brings it back.

### Fixed

- Settings says why when the installed apps cannot be listed, when a chosen program cannot be used and when an add-on cannot be removed.
- A wheel for one app that cannot be added now says which of the two reasons it is.

## [0.1.0] - 2027-01-02

The macOS and Linux versions were checked only by automatic tests, not by people on real machines.

### Added

- A round menu that opens at the mouse pointer with Alt+Q (Option+Q on a Mac), used by mouse or keyboard, with search by typing.
- A wheel of 1 to 10 items that fill the circle, submenus of up to 10 items and a third level of up to 5. The digits 1 to 9 and 0 pick the ten places.
- Names in white, and icons from the project's own icon library.
- Two ways to pick: **Quick** (the default) keeps the wheel open while the shortcut is held, and letting go picks; **Manual** is press once, then click.
- Actions for apps, files, folders, websites, commands, shortcuts, open windows, the clipboard and the system. What is hard to take back is held to confirm.
- Wheel sets, a wheel for selected text and wheels for single apps.
- Page dots in the middle of the wheel: click or rest on one to change page, alongside the mouse wheel, a two-finger swipe and Page Up and Page Down.
- A built-in converter for dragged, copied or picked files, with progress, cancel and undo: pictures, PDF, video, audio, subtitles, documents, slides, sheets, data, archives, e-books, fonts, 3D models, maps, contacts and DXF drawings.
- **Rotate** for videos, pictures and PDF, and **Flip** for videos and pictures.
- Text and pasted text are not sent into password fields.
- A settings window in which the wheel itself is the editor: drag, insert and reorder items, up to the third level, with undo.
- A **Look** group: font, font size, wheel size, icon size and icon weight (thin, normal, bold), with a preview.
- Your own icons from SVG files, pasted SVG code and pictures; websites show their favicon.
- Download video, sound and subtitles from a link, with tools from the **Add-ons** page.
- AI upscaling of pictures, 2x to 16x, with models you download. It needs a graphics card with Vulkan support.

### Windows

- **Ctrl+Z** in File Explorer or on the desktop takes back a conversion.
- Apps show their own icon.
- Support for contrast themes, and an installer for 64-bit Windows 10 (version 1607 or later) and 11 that needs no administrator.

### macOS and Linux

- macOS 11 or later, on Apple silicon and Intel, as a `.dmg` that Apple has not notarized. Apps show their own icon.
- Linux on x64 and arm64, as `.deb`, `.rpm` and `.tar.gz`, on X11, and on Wayland with KDE Plasma, GNOME or sway.
- Screen readers cannot read the Linux settings window.
- No AI upscaling on Linux on ARM: the maker of the engine offers none.
- H.264 video on Linux needs Cisco's OpenH264 library, downloaded on the **Add-ons** page.
- [macOS](docs/INSTALL-MACOS.md) and [Linux](docs/INSTALL-LINUX.md) list what does not work.

[Unreleased]: https://github.com/akshit-bansal11/whirl/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/akshit-bansal11/whirl/releases/tag/v0.1.0
