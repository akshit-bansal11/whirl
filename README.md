<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/brand/whirl/whirl-wordmark-dark.svg"><img src="assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">A round menu for Windows, macOS and Linux that opens at your mouse pointer: open apps, run commands, act on selected text and convert files.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Latest release"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Total downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licence"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Platform: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Website"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="README.md">English</a> · <a href="docs/readme/README.ar.md">العربية</a> · <a href="docs/readme/README.de.md">Deutsch</a> · <a href="docs/readme/README.es.md">Español</a> · <a href="docs/readme/README.fr.md">Français</a> · <a href="docs/readme/README.hi.md">हिन्दी</a> · <a href="docs/readme/README.it.md">Italiano</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.nl.md">Nederlands</a> · <a href="docs/readme/README.pl.md">Polski</a> · <a href="docs/readme/README.pt-BR.md">Português (Brasil)</a> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.tr.md">Türkçe</a> · <a href="docs/readme/README.zh-CN.md">简体中文</a></p>
<!-- languages:end -->

<p align="center"><img src="assets/wheel-full.png" width="520" alt="The Whirl wheel: 1 to 10 items that fill the circle, for apps, folders, commands and more."></p>

## Why Whirl

The things you use often are one key press and one movement away, wherever your pointer is. Hold **Alt+Q** (**Option+Q** on a Mac), point, and let go. Files you are dragging can be changed into another format on the same wheel, on your own computer.

## Features

- Open apps, files, folders and websites, run commands, and press shortcuts.
- A wheel holds 1 to 10 items, which fill the circle. An item can open up to 10 more, and each of those up to 5 on a third level.
- The digits 1 to 9 and 0 pick the ten places.
- A built-in converter: drag files onto a format.
- A different wheel for selected text, and one for each app you choose.
- Icons in three line weights, your own icons and the icons of your websites; on Windows and macOS also those of your apps.
- A settings window where the wheel itself is the editor, and a **Look** group for the font, the sizes and the icon weight.

<details>
<summary><b>More about the features</b></summary>

- Use it with the mouse or the keyboard. Type to search.
- Up to 8 everyday wheels, which you switch with Page Up and Page Down, and up to 32 wheels for single apps. On Windows a wheel for VS Code is included.
- Actions that are hard to take back, such as Restart, only run while you hold them down.
- Your own icons can come from an SVG file, from pasted SVG code, or from a picture.
- Written in Rust. It draws its own wheel, so there is no web engine inside.

</details>

<p align="center"><img src="assets/editor.png" width="720" alt="The settings window on Windows: the wheel itself is the editor."></p>

<p align="center"><img src="assets/look.png" width="390" alt="The Look group on Windows: a preview of the wheel, with font, font size, wheel size, icon size and icon weight."> <img src="assets/converter.png" width="390" alt="The converter wheel for a JPG picture, with the formats it can become."></p>

Measured on GitHub's Windows machines at commit `4739d12`: installer 8.5 MB (8,468,848 bytes), installed 30.3 MB (30,301,409 bytes), 5.1 MB of private memory when idle, the wheel opens in 17.6 ms (median of 11 opens; the first after start took 85.5 ms). Your PC will differ. There are no such figures for macOS and Linux.

## Install

The macOS and Linux versions were checked only by automatic tests, not by people on real machines. All three have the same settings window, where the wheel itself is the editor.

### Windows

Whirl needs 64-bit Windows 10, version 1607 or later, or Windows 11.

1. Get `Whirl-<version>-x64-setup.exe` from the [releases page](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Run it. The installer is not code-signed, so Windows may show **Windows protected your PC**. This means Windows does not know the publisher. If you trust the file, choose **More info**, then **Run anyway**.

It installs for your user only and does not ask for an administrator. Whirl then sits in the tray, next to the clock. Click its icon to open the wheel, or right-click it for the menu. If an older Whirl is running, quit it from that menu before you install.

To check the file first, compare its fingerprint with the line in `SHA256SUMS` from the same release:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

With the [GitHub CLI](https://cli.github.com) you can also check that the file was built by this repository:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Whirl needs macOS 11 or later, on Apple silicon or Intel. Get `Whirl-<version>-macos-universal.dmg` from the [releases page](https://github.com/akshit-bansal11/whirl/releases/latest) and drag **Whirl** onto **Applications**.

Whirl is not notarized by Apple, so macOS does not open it at once. If you trust the file:

1. Try to open Whirl, and close the warning. Do not move Whirl to the Trash.
2. Open **System Settings**, then **Privacy & Security**.
3. Scroll down, click **Open Anyway**, then click **Open**.

More in [Install Whirl on macOS](docs/INSTALL-MACOS.md).

### Linux

There are `.deb`, `.rpm` and `.tar.gz` files for x64 and arm64. Whirl runs on X11, and on Wayland with KDE Plasma, GNOME or sway, where some actions do not work yet. See [Install Whirl on Linux](docs/INSTALL-LINUX.md).

## Quick start

1. Hold **Alt+Q**. The wheel opens at your pointer.
2. Point at an item, press the arrow keys, or press its number (1 to 9, and 0 for the tenth).
3. Let go to pick it. A click or **Enter** works too. An item with a submenu opens a second ring.
4. Let go in the middle, or press **Escape**, to close the wheel.
5. Select some text and hold **Alt+Q** again. You get a wheel for that text.

That is **Quick** mode. In **Manual** mode, set under **How to pick** in Settings, you press **Alt+Q** once and then click.

All the keys are in the [user guide](docs/USER-GUIDE.md#keys).

## Drag to convert

1. Start dragging one or more files in your file manager. Keep the mouse button down.
2. Press **Alt+Q**. The wheel shows what these files can become.
3. Let go of the mouse button and pick a format. On a Mac, and on Linux with Wayland, move the pointer a little first, so that the wheel sees the files.

The new files are saved next to the originals. The originals are not changed, and nothing is overwritten. It works with pictures, PDF, video, audio, subtitles, documents, sheets, data, archives, e-books, fonts, 3D models, maps, contacts and drawings. The [full list of formats](docs/USER-GUIDE.md#what-it-converts) and the limits are in the user guide.

## Upscale pictures

On Windows, macOS and x64 Linux. Make a picture 2, 4, 8 or 16 times as wide and high with an AI model that runs on your PC. Download a model in Settings, page **Add-ons**, then choose **Upscale** on the **Edit** page of the converter wheel. It needs a graphics card with Vulkan, and the result has at most 268 megapixels.

## Download from a link

Drag a link and press **Alt+Q**: the wheel takes it. Save the video as MP4, WEBM or MKV, in the qualities the link has, or only its sound as MP3, M4A or Opus, or its subtitles. This uses yt-dlp, which you download in Settings, page **Add-ons**. Only download what you have the right to; many sites forbid it in their terms.

## Settings

Open the menu of the tray icon (the menu bar icon on a Mac) and choose **Settings**. You drag a tile, such as App, Website or Submenu, onto the wheel, or press **Add item**, drag items to move them, and drop one on the **Bin** to remove it. Files, programs and web links can be dropped onto the wheel too. Under **Look** on the **General** page you set the font, the font size, the wheel size, the icon size and the icon weight. You can also change the shortcut, turn on **Start with Windows** (**Start at login** on macOS and Linux) and set how converted files are saved. Changes save by themselves, and **Undo** takes back changes to your wheels one at a time.

On Windows, the first time Whirl runs, apps on the wheel that have the standard icon or a plain circle get their own icon. An icon you chose is never replaced.

## Documentation

- [User guide](docs/USER-GUIDE.md): everything you can do.
- [Architecture](docs/ARCHITECTURE.md): how Whirl is built.
- [Developing](docs/DEVELOPING.md): build, test and release.
- [Changelog](CHANGELOG.md): what each version has.

## Security and privacy

- No account and no tracking. Whirl does not update itself; the download tools have an **Update** button.
- Your files are converted on your computer. They are not uploaded.
- Whirl goes online by itself for one thing: the icon of a website you put on the wheel, asked from that website. You can switch this off in Settings.
- An add-on is fetched only when you press **Download** or **Update**. A link is looked up only after the wheel has taken it.
- **Search** on selected text opens your browser on Google with that text.
- `config.json` holds commands that run when you pick them. Do not use one from someone you do not trust.

Details and how to report a problem are in [SECURITY.md](SECURITY.md).

## Uninstall

For macOS and Linux, see the install pages above. On Windows:

1. Right-click the tray icon and choose **Quit**.
2. Open Windows **Settings**, then **Apps**, then **Installed apps**.
3. Find **Whirl** and choose **Uninstall**.

Your settings stay. To remove them too, delete the folder `%APPDATA%\Whirl`.

## Contributing

- A bug, or something Whirl should do: [open an issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- A security problem: report it privately, as [SECURITY.md](SECURITY.md) says.
- Code: read [CONTRIBUTING.md](CONTRIBUTING.md). Everyone follows the [code of conduct](CODE_OF_CONDUCT.md).

## Support

Whirl is free. If it is useful to you and you would like to say so with money, there are three ways:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, from anywhere.
- **[PayPal](https://paypal.me/AkshitBansal141)**, from anywhere.
- **UPI**, from any UPI app in India: `artistbansal2004@okaxis`

A star, a bug report or telling someone about it helps as much.

## License

[MIT](LICENSE).

## Credits

- The icons are from the project's own icon library, under the MIT licence.
- The website's text is set in [Geist and Geist Mono](https://github.com/vercel/geist-font), under the SIL Open Font License 1.1 ([text](site/fonts/LICENSE-Geist.txt)).
- The converter uses [FFmpeg](https://ffmpeg.org), unmodified, under the GNU Lesser General Public License, version 2.1 or later. Its source is [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), and each release has the sources in `Whirl-<version>-media-sources.zip`.
- FFmpeg comes with other libraries, each under its own licence.
- The add-ons are not part of the installer; you download them in Settings. They are yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), the Real-ESRGAN models (BSD-3-Clause) and 4xHFA2k by Philip Hofmann (CC BY 4.0, converted to ncnn).
- On Linux, H.264 video is made with Cisco's OpenH264 library, an add-on you download on the **Add-ons** page. OpenH264 Video Codec provided by Cisco Systems, Inc. It is under the BSD licence, with Cisco's H.264 patent licence for personal and unpaid use.
- All other licences are in `THIRD-PARTY-NOTICES.txt`, which is installed with Whirl. The tray menu item **Licences** opens it.
- Whirl is inspired by Kando and Arc. It is not affiliated with or endorsed by either of them, or by Microsoft or Apple. Windows is a trademark of Microsoft, macOS of Apple, and Linux of Linus Torvalds.
