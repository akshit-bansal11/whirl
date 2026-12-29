# Whirl

Whirl is a round menu for Windows 10 and 11. Press Alt+Q and it opens at your mouse pointer. Use it to open apps and folders, run commands, act on selected text, and convert files you are dragging.

![The Whirl wheel](assets/wheel-full.png)
![A wheel with a ring open](assets/ring.png)

Version 0.1.0 has not been published yet, and it has not been checked by hand on a real PC. What is tested automatically is what the workflows in [.github/workflows](.github/workflows) run.

## Install

1. Get `Whirl-0.1.0-x64-setup.exe` from the [releases page](https://github.com/akshit-bansal11/whirl/releases). It is for 64-bit Windows.
2. Run it. The installer is not code-signed, so Windows may show "Windows protected your PC". This means Windows does not know the publisher. If you trust where you got the file, choose "More info", then "Run anyway". If an older build of Whirl is running, quit it from its tray icon first.
3. To check the file first, run `Get-FileHash .\Whirl-0.1.0-x64-setup.exe` in PowerShell and compare the result with `SHA256SUMS` from the same release.

It installs for your user only. Whirl then sits in the notification area (the tray): click its icon to open the wheel, right-click it for the menu.

Whirl is written in Rust and draws with Windows itself. There is no web engine inside, so nothing else has to be installed.

## Use

Press **Alt+Q** to open the wheel. Press it again to close it. Escape closes it from anywhere.

| Key | What it does |
| --- | --- |
| Arrow left and right | Move around the wheel |
| Arrow up and down | Open and close a ring |
| Escape | Close the wheel |
| Enter | Pick |
| 1 to 8 | Pick a slot by number |
| Page Up, Page Down | Change wheel set |
| Letters | Search. Backspace edits the search |

You can use the mouse in the same way. Some actions, such as Restart, only run while you hold them down.

The wheel follows Windows contrast themes.

### Selected text and apps

Select text in another program and press Alt+Q to get Search, Copy, Case and Count. Search opens Google in your browser with the selected text. Some programs do not tell Windows what is selected, and then you get the normal wheel.

Some programs can have their own wheel. One for VS Code is included.

### Drag to convert

Whirl has its own converter: there is nothing else to install. It starts only while it is needed.

1. Start dragging one or more files in File Explorer and keep the mouse button down.
2. Press Alt+Q. The wheel shows the formats these files can become.
3. Drop the files on a format.

The new files are saved next to the originals. The originals are not changed and nothing is overwritten. "Undo last conversion" in the tray menu sends the new files to the Recycle Bin. "Cancel conversion" there, or a click on the middle of the wheel, stops a running one, and Quit cancels it and waits for finished files before it closes.

A drop of different kinds of files offers only what works for all of them, which can be just packing them into a ZIP or 7Z.

### What it converts

| Files | What you can do |
| --- | --- |
| Pictures (JPG, PNG, WEBP, GIF, BMP, TIFF, ICO, ICNS, SVG, JXL, PSD, TGA and more) | Save as another picture format or as PDF; resize, rotate, greyscale, compress, remove information, trim, join |
| PDF | Pages as pictures, text as TXT, DOCX or HTML; merge, split, keep or rotate pages, several pages a sheet, compress, greyscale, remove information |
| Video and audio | Save as MP4, MKV, WEBM, MOV, AVI, GIF, MP3, M4A, WAV, FLAC and more; make smaller, resize, mute, join, change speed, take pictures out |
| Subtitles (SRT, VTT, ASS, SMI, LRC, TTML) | Save as one of the others or as text |
| Documents and slides (DOCX, ODT, RTF, EML, Markdown, HTML, TXT, PPTX, ODP) | Save as PDF or as another text format |
| Sheets and data (XLSX, XLS, ODS, CSV, TSV, JSON, YAML, TOML, XML) | Save as one of the others, format or minify |
| Archives (ZIP, 7Z, RAR, TAR and more) | Extract, pack again, or pack any files together |
| E-books (EPUB, FB2, MOBI, AZW3 without DRM) and fonts | Save as another format |
| 3D models, maps, contacts and calendars, DXF drawings | Save as another format of the same kind |

Some limits: a PDF made from a document does not look exactly like it does in Word; old DOC and PPT files, DWG, STEP and books with DRM are not read; AVIF cannot be written. HEIC, AVIF and camera RAW input have not been tried on a real file.

### Converter options

The Converter page in Settings holds the defaults, such as the folder and name of the new files.

## Settings

Right-click the tray icon and choose Settings. In the middle is your wheel, drawn as it really looks, and you change it there:

- Click a slot to edit it on the right: its icon, its name and what it does. Click a submenu to open its ring.
- Drag a new item from the row under the wheel onto a slot. Drag a slot onto another to swap them, onto a submenu to put it inside, or onto the bin to delete it.
- Drop a file, folder, program, shortcut or web link onto a slot to add it.
- Undo, or Ctrl+Z, takes back one change at a time. Changes save by themselves.
- With the keyboard: the arrows move around the wheel, Enter opens a ring, Delete deletes, Ctrl+arrow moves a slot, Ctrl+D duplicates.

Apps and websites get their own icon by themselves (General has a switch for website icons, the one thing Whirl goes online for). Or pick a built-in icon by searching, or your own SVG, copied SVG text or picture file.

On the left are your wheels, "+ New wheel" (for everyday use, or for one app), General (the shortcut, "Start with Windows" and reset) and Converter.

## Icons

An item that opens an app gets that app's own icon, and one that opens a website gets the site's favicon. You can choose any other icon instead. Once after the update, apps that still have the standard icon get their own; an icon you chose is never replaced.

Whirl goes online only to fetch a website's icon, from that website, when you add or change the item, and, for website items you already have, when Settings opens. The icon must be on the site's own host or a subdomain of it (a redirect of the page to another public host makes that host the site), and no other service is asked. To switch it off, turn off "Get website icons from the site" (`"siteIcons": false` in `config.json`).

## Where your files are

- Settings: `%APPDATA%\Whirl\config.json`. It can hold commands that run when you pick them, so treat it like a script and do not use one from someone you do not trust.
- Log: `%APPDATA%\Whirl\logs\whirl.log`.
- Icons of apps and websites: `%APPDATA%\Whirl\icons`. Ones no item uses are moved to the Recycle Bin.

## Uninstall

Open Windows Settings, then Apps, then Installed apps, find Whirl and choose Uninstall. Your `config.json` stays. To remove it too, delete the folder `%APPDATA%\Whirl`.

## Credits

- Icons by [Lucide](https://lucide.dev) (ISC).
- Whirl is inspired by Kando and Arc. It is not affiliated with or endorsed by either of them, or by Microsoft.

The licences of the software inside Whirl ship with it in `THIRD-PARTY-NOTICES.txt`. The tray menu item "Licences" opens that file.

## More

[Contributing](CONTRIBUTING.md), [security](SECURITY.md), [code of conduct](CODE_OF_CONDUCT.md), [changelog](CHANGELOG.md). Licence: [MIT](LICENSE).
