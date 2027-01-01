# Architecture

Whirl is written in Rust. There is no web engine. The parts below about processes and limits describe Windows.

## The parts

| Path | What it holds |
| --- | --- |
| `crates/core` | What needs no system: the config and its store, the wheel's geometry, layout and state, keys, drag rules, undo, the names of the library icons |
| `crates/app` | What the app does and no system decides, so far: what the open wheel does with the mouse, keys and timers, the rules of a drag wheel, Quick mode and Escape, the converter's running and staging, the add-ons, downloading a dragged link, what moves on the wheel, what a painter is told to draw, the icons, own icons and those of apps and sites. A system hands in what only it can do, through `Processes`, `Files` and `Downloader`; for the movement, a function that waits for the screen |
| `src-tauri` | `whirl.exe`: tray, shortcut, wheel window, settings window, drag and drop, running actions, icons. The folder keeps its old name; Tauri is not used |
| `crates/convert` | `whirl-convert.exe`: one module for each family of formats |
| `crates/render` | Draws the wheel on macOS and Linux |
| `crates/desktop` | The app on macOS and Linux |
| `crates/shell-test` | The tray, shortcut, single instance and shutdown code in a program of its own, driven by CI |
| `media-build` | The script that builds `whirl-media.exe`, a trimmed FFmpeg |
| `installer` | The NSIS script for a per-user install |
| `site` | The website |
| `assets/brand` | The mark and wordmark; the letters are drawn by hand, not set in a font |

## Processes

```
whirl.exe  --starts-->  whirl-convert.exe  --starts-->  whirl-media.exe
```

- `whirl.exe` runs once per user session, held by a named mutex. A second start sends the first a message with no data, which opens the wheel.
- `whirl-convert.exe` is started only when files are to be converted, its options are read or an icon is made, and only from Whirl's own folder. Its commands are `menu`, `settings`, `icon`, `item-icon` (an app's or a website's icon), `run`, `addon-get` and `addon-check`. Only `item-icon` and `addon-get` go online.
- `whirl-media.exe` is started by the converter, from the same folder, for video, audio and the pictures Windows cannot read or write, and by `whirl.exe` to join or re-encode what a link download fetched. It may open local files only.
- A dragged link: `crates/core/src/links.rs` holds the pure part (address rules, the listing, the wheel, command lines, progress, messages), `crates/app/src/video.rs` runs `yt-dlp.exe` (with `qjs.exe`) and `whirl-media.exe`, in jobs on Windows, and `crates/app/src/session/converting/link.rs` ties them to the wheel.

`whirl.exe` puts the converter in a Windows job before it sends the settings on stdin, and the converter starts nothing until it has read them. The job holds every encoder too. Closing it ends them all.

## Limits

- The job's memory: half of the PC's memory, at least 2 GB and at most 4 GB.
- A running conversion that reports nothing for 10 minutes is ended. There is no limit on the total time. Time the PC slept does not count.
- Upscaling: a result, and each step on the way to it, of at most 268 million pixels and 65,535 on a side. While the engine runs the converter reports every 30 seconds, also when the engine says nothing; it ends an engine that says nothing for 30 minutes (`crates/convert/src/picture/upscale.rs`).
- Asking the converter for its menu or options: 10 seconds. Turning an SVG into an own icon: 5 seconds for the drawing and 20 in all, the reading of the fonts included; at most 1 MB in and 400 paths.
- One drop: at most 200 files.
- One input file: 512 MB; unpacked: 2 GB; pictures: 120 million pixels; documents: 2,000 pages; nesting: 64 (`LIMITS` in `crates/convert/src/contract.rs`). Families add their own lower limits.

## Threads of whirl.exe

- The main thread owns the wheel window and every wheel session. Other threads hand work to it.
- One thread asks UI Automation for the selected text and the app in front.
- While files are dragged, a poll thread watches the mouse button and the time limits.
- A drag wheel ends the drag itself: a pointer nudge makes OLE enter it, then one `SendInput` call moves to the wheel's centre and releases the button. Dropping by hand is the fallback.
- The settings window has a thread of its own, which exists only while the window is open.
- While the shortcut holds a wheel open (Quick mode), a thread polls the keys of the shortcut; it ends with the wheel. It only reads them. There is no keyboard hook.
- While a wheel or note is on screen without the keyboard, a thread polls the Escape key. It only reads the key.
- While something on the wheel moves, a clock thread waits for each screen refresh.
- Conversions, their menu, undo and other blocking work run on short-lived threads.

## Data

Everything is local, under `%APPDATA%\Whirl`:

- `config.json`: the wheels, the shortcut and the converter's settings. It can hold commands that run when picked.
- `logs\whirl.log` and `logs\whirl.old.log`: the log, moved aside at start once it passes 1 MB. It holds no content.
- `icons`: own icons, as filled paths, and the pictures of apps, sites and picked files.
- `staging`: a record of each temporary folder a conversion uses, so that a later start can clean up.

Downloaded add-ons are in `%LOCALAPPDATA%\Whirl\addons`, each with a record of its files. The one list of them is in `crates/core/src/addons.rs`. An upgrade keeps them and the uninstaller removes them.

Converted files are written beside the originals or to the folder chosen in Settings. Originals are opened read-only. Nothing is overwritten.

Whirl has no updater and no telemetry. Search opens the browser with the selected text. The icon of a website on the wheel is fetched from that website, unless that is switched off. An add-on is downloaded when you ask for it, and a link dropped on the wheel is asked for with yt-dlp (see [SECURITY.md](../SECURITY.md)).

## What the tests cover

- Unit tests in `crates/core`: config, geometry, state, keys, drag and undo.
- Tests in `crates/app`, on Linux, macOS and Windows: the open wheel with a made-up clock, drag, Quick mode, Escape, the movement, SVG paths, and a conversion with a stand-in system.
- Tests in `src-tauri`: the wheel as drawn, the settings window, and the job around the converter.
- Tests in `crates/convert`: real conversions of each family, the media ones with `whirl-media.exe`.
- `e2e/`: `shell-drive.ps1` drives the tray and shortcut, `smoke.mjs` drives the built program, `package-check.ps1` installs, upgrades and uninstalls the setup file.

## Build and release

| Workflow | Does |
| --- | --- |
| `ci.yml` | The quality gate. Its `ci-ok` job is the one required check |
| `smoke.yml` | Drives a release build of `whirl.exe`. Part of `ci.yml`, so of `ci-ok` and the release gate |
| `media.yml` | Builds and checks `whirl-media.exe` |
| `build.yml` | Builds the installer, names the files, writes `SHA256SUMS`, installs them |
| `package.yml` | `build.yml` for a pull request labelled `package`, unless `ci.yml` builds it already |
| `release.yml` | Releases, see [DEVELOPING.md](DEVELOPING.md#cutting-a-release) |
| `site.yml`, `site-deploy.yml` | Check and publish the website |
