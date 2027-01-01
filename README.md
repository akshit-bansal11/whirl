<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/brand/whirl/whirl-wordmark-dark.svg"><img src="assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">A round menu for Windows that opens at your mouse pointer: open apps, run commands, act on selected text and convert files.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Latest release"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Total downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licence"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Platform: Windows 10 and 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Website"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="README.md">English</a> · <a href="docs/readme/README.ar.md">العربية</a> · <a href="docs/readme/README.de.md">Deutsch</a> · <a href="docs/readme/README.es.md">Español</a> · <a href="docs/readme/README.fr.md">Français</a> · <a href="docs/readme/README.hi.md">हिन्दी</a> · <a href="docs/readme/README.it.md">Italiano</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.nl.md">Nederlands</a> · <a href="docs/readme/README.pl.md">Polski</a> · <a href="docs/readme/README.pt-BR.md">Português (Brasil)</a> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.tr.md">Türkçe</a> · <a href="docs/readme/README.zh-CN.md">简体中文</a></p>
<!-- languages:end -->

<p align="center"><img src="assets/wheel-full.png" width="520" alt="The Whirl wheel: 1 to 10 items that fill the circle, for apps, folders, commands and more."></p>

## Why Whirl

The things you use often are one key press and one movement away, wherever your pointer is. Hold **Alt+Q**, point, and let go. Files you are dragging can be changed into another format on the same wheel, on your own PC.

## Features

- Open apps, files, folders and websites, run commands, and press shortcuts.
- Submenus: an item can hold up to 10 more, and each of those up to 5 on a third level.
- A different wheel for selected text, and one for each app you choose.
- A built-in converter: drag files onto a format.
- Your own icons. Apps show their own icon and websites show theirs.
- A settings window where the wheel itself is the editor.

<details>
<summary><b>More about the features</b></summary>

- Use it with the mouse or the keyboard. Type to search.
- Up to 8 everyday wheels, which you switch with Page Up and Page Down, and up to 32 wheels for single apps. A wheel for VS Code is included.
- Actions that are hard to take back, such as Restart, only run while you hold them down.
- Follows Windows contrast themes.
- Has 143 more icons to choose from besides the first set.
- Your own icons can come from an SVG file, from pasted SVG code, or from a picture.
- Written in Rust. It draws with Windows itself, so there is no web engine inside.

</details>

Measured on GitHub's Windows machines at commit `02d6440`: installer 8.3 MB (8,330,304 bytes), installed 29.8 MB (29,846,424 bytes), 5.2 MB of private memory when idle, the wheel opens in 22.8 ms (median) and 24.2 ms (95 % of opens). Your PC will differ.

## Install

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

## Quick start

1. Hold **Alt+Q**. The wheel opens at your pointer.
2. Point at a place, or press the arrow keys.
3. Let go to pick it. A click or **Enter** works too. Places with a submenu open a second ring.
4. Let go in the middle, or press **Escape**, to close the wheel.
5. Select some text and hold **Alt+Q** again. You get a wheel for that text.

That is **Quick** mode. In **Manual** mode, set under **How to pick** in Settings, you press **Alt+Q** once and then click.

All the keys are in the [user guide](docs/USER-GUIDE.md#keys).

## Drag to convert

1. Start dragging one or more files in File Explorer. Keep the mouse button down.
2. Press **Alt+Q**. The wheel shows what these files can become.
3. The wheel takes the files at once: let go of the mouse button and pick a format.

The new files are saved next to the originals. The originals are not changed, and nothing is overwritten. It works with pictures, PDF, video, audio, subtitles, documents, sheets, data, archives, e-books, fonts, 3D models, maps, contacts and drawings. The [full list of formats](docs/USER-GUIDE.md#what-it-converts) and the limits are in the user guide.

## Upscale pictures

Make a picture 2, 4, 8 or 16 times as wide and high with an AI model that runs on your PC. Download a model in Settings, page **Add-ons**, then choose **Upscale** on the **Tools** page of the converter wheel. It needs a graphics card with Vulkan, and the result has at most 268 megapixels.

## Download from a link

Drag a link and press **Alt+Q**: the wheel takes it. Save the video as MP4, WEBM or MKV, in the qualities the link has, or only its sound as MP3, M4A or Opus, or its subtitles. This uses yt-dlp, which you download in Settings, page **Add-ons**. Only download what you have the right to; many sites forbid it in their terms.

## Settings

Right-click the tray icon and choose **Settings**. You drag a tile, such as App, Website or Submenu, onto a place on the wheel, drag places to move them, and drop one on the **Bin** to remove it. Files, programs and web links can be dropped onto a place too. You can also change the shortcut, turn on **Start with Windows** and set how converted files are saved. Changes save by themselves, and **Undo** takes back changes to your wheels one at a time.

The first time Whirl runs, apps on the wheel that have the standard icon or a plain circle get their own icon. An icon you chose is never replaced.

## Documentation

- [User guide](docs/USER-GUIDE.md): everything you can do.
- [Architecture](docs/ARCHITECTURE.md): how Whirl is built.
- [Developing](docs/DEVELOPING.md): build, test and release.
- [Changelog](CHANGELOG.md): what each version has.

## Security and privacy

- No account and no tracking. Whirl does not update itself; the download tools have an **Update** button.
- Your files are converted and upscaled on your PC. They are not uploaded.
- Whirl goes online by itself for one thing: the icon of a website you put on the wheel, asked from that website. You can switch this off.
- An add-on is fetched only when you press **Download** or **Update**. A link is looked up only after the wheel has taken it.
- **Search** on selected text opens your browser on Google with that text.
- `config.json` holds commands that run when you pick them. Do not use one from someone you do not trust.

Details and how to report a problem are in [SECURITY.md](SECURITY.md).

## Uninstall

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

- Icons from the project's icon library. Some are redrawn from [Lucide](https://lucide.dev) (ISC), parts of which come from [Feather](https://github.com/feathericons/feather) (MIT).
- The converter uses [FFmpeg](https://ffmpeg.org), unmodified, under the GNU Lesser General Public License, version 2.1 or later. Its source is [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), and each release has the sources in `Whirl-<version>-media-sources.zip`.
- FFmpeg comes with LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib and the mingw-w64 runtime, each under its own licence.
- The add-ons are not part of the installer; you download them in Settings. They are yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), the Real-ESRGAN models (BSD-3-Clause) and 4xHFA2k by Philip Hofmann (CC BY 4.0, converted to ncnn).
- All other licences are in `THIRD-PARTY-NOTICES.txt`, which is installed with Whirl. The tray menu item **Licences** opens it.
- Whirl is inspired by Kando and Arc. It is not affiliated with or endorsed by either of them, or by Microsoft. Windows is a trademark of Microsoft.
