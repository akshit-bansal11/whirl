# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-30

### Added

- Download video, sound and subtitles from a link: drag it and press the shortcut, and the wheel takes it. The download tools come from the new Add-ons page of Settings, which checks every file before it is used.
- AI upscaling of pictures, 2x to 16x, with models you download: **Upscale** on the page Edit. It needs a graphics card with Vulkan.
- A choice of **How to pick** on the General page: **Quick** or **Manual**. **Quick** is the default: the wheel stays open only while the shortcut is held, and letting go picks the item the pointer is on. A click or Enter while holding still works, Escape closes the wheel, and a file or link being dragged when the shortcut is pressed is taken by the wheel at once, with no drop by hand. **Manual**: press once, then click.
- A round menu that opens at the mouse pointer with Alt+Q, used by mouse or keyboard, with search by typing. The shortcut can be changed, also with the Windows key.
- Submenus, wheel sets, a wheel for selected text and wheels for single apps, with one for VS Code.
- Actions for apps, files, folders, websites, commands, shortcuts, open windows, clipboard history and the system. Restart, Shut down and clearing the clipboard history are held to confirm.
- One press of Escape closes the wheel from anywhere, also while files are dragged and after a drop. Escape also closes the settings window. After Escape during a conversion, its result shows again only if something failed.
- A built-in converter for dragged, copied or picked files, with progress, cancel and undo (**Ctrl+Z** in File Explorer, on the desktop or in the wheel, and in the tray menu): pictures, PDF, video, audio, subtitles, documents, slides, sheets, data, archives, e-books, fonts, 3D models, maps, contacts and DXF drawings.
- **Rotate** (left or right by 90° or 180°) for videos, pictures and PDF, and **Flip** (horizontal or vertical) for videos and pictures. A turned or flipped video is encoded again with square pixels, so that every player shows it the same way.
- The converter wheel lists conversions on the pages **Convert** and edits of the same kind of file on the pages **Edit**, and every entry has its own icon.
- A settings window in which the wheel itself is the editor, with undo, and pages for general and converter settings. You can click, drag and drop or use the keyboard, and drop files, programs and web links onto a place.
- Built-in icons, and your own from SVG files, pasted SVG code and pictures.
- Apps show their own icon and websites their favicon. Website icons can be switched off.
- A tray icon: left click opens the wheel, right click opens the menu.
- Support for Windows contrast themes.
- An installer for 64-bit Windows 10 (version 1607 or later) and 11 that needs no administrator, with the third-party licence notices.

[Unreleased]: https://github.com/akshit-bansal11/whirl/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/akshit-bansal11/whirl/releases/tag/v0.1.0
