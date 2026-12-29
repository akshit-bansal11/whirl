# Whirl user guide

Whirl is a round menu for 64-bit Windows 10 and 11. How to install it is in the [README](../README.md#install).

## Open and close the wheel

- Press **Alt+Q**, or click the Whirl icon in the tray (next to the clock).
- Press **Alt+Q** again, or **Escape**, to close it.

The wheel opens at your mouse pointer. You can change the shortcut in Settings.

## Keys

| Key | What it does |
| --- | --- |
| Arrow left and right | Move around the wheel |
| Arrow up and down | Open and close a submenu |
| Enter | Pick |
| 1 to 8 | Pick a place by number |
| Page Up, Page Down | Change the wheel set |
| Letters | Search. Backspace edits the search |
| Escape | Close the wheel |

The mouse does the same things. **Restart**, **Shut down** and clearing the clipboard history only run while you hold them down.

## What the first wheel has

The first set has Apps, Folders, Run, Convert, Snip, Windows (your open windows), Clips and System. The second set has Emoji, Play, Next, Previous, Settings and Windows Settings. You can change all of it.

## Selected text

Select text in another program and press **Alt+Q**. You get another wheel:

- **Search** opens Google in your browser with the text.
- **Copy** puts the text on the clipboard.
- **Case** changes it to UPPER, lower, Title or kebab-case. Whirl puts the result on the clipboard and pastes it over your selection.
- **Count** counts the words and characters.

Some programs do not tell Windows what is selected. Then you get the normal wheel. Password fields are never read.

## Wheels for single apps

An app can have its own wheel, which opens while that app is in front. One for VS Code is included. Selected text comes first: with text selected you get the text wheel.

## Settings

Right-click the tray icon and choose **Settings**. <!-- check: settings -->

### Edit a wheel

Pick a wheel on the left. **Everyday** wheels are the normal ones, **Selected text** is the text wheel, and **Only in one app** lists the app wheels. **+ New wheel** makes another one. <!-- check: settings -->

1. Drag a tile from under the wheel onto a place. The tiles are **App**, **File or folder**, **Website**, **Command**, **Shortcut**, **Text**, **Windows**, **Convert**, **Snip**, **Open windows**, **Submenu**, **Several steps**, **Text action** and **Switch to app**. <!-- check: settings -->
2. Fill in the panel on the right: the name, the icon and what the item does. <!-- check: settings -->
3. To move an item, drag it to another place. <!-- check: settings -->
4. To remove one, drag it onto the **Bin**. <!-- check: settings -->
5. To take a change back, press **Undo** or **Ctrl+Z**. <!-- check: settings -->

You can also drop files, programs and web links from Windows onto a place. A submenu opens its ring when you click it, and holds up to 8 items. <!-- check: settings -->

### Icons

- An item that opens an app gets that app's icon. An item that opens a website gets the site's icon. <!-- check: settings -->
- You can pick one of the built-in icons. <!-- check: settings -->
- You can use your own: **Choose file...** takes an SVG file or a picture (PNG, JPG, ICO or WEBP), and SVG code can be pasted from the clipboard. <!-- check: settings -->
- **Automatic** goes back to the app's or site's own icon. <!-- check: settings -->

### General

- **Open Whirl with**: your shortcut. Press Ctrl, Alt, Shift or the Windows key together with another key. Shortcuts used for editing everywhere, such as Ctrl+C, are refused. <!-- check: settings -->
- **Start with Windows**. <!-- check: settings -->
- **Get website icons from the site**: switch this off and Whirl does not go online for icons. <!-- check: settings -->
- **Reset wheels...** puts the first wheels back. You can undo it. <!-- check: settings -->

### Converter

The page **Converter** has: where to save new files (next to the original, in Downloads, or a folder you choose), picture quality, video size, and **Remove photo location and camera info**. **All options** shows the rest. <!-- check: settings -->

## Drag to convert

1. Start dragging files in File Explorer and keep the mouse button down.
2. Press **Alt+Q**.
3. Drop the files on a format.

You can also convert without dragging. The **Convert** place has **Last file** (your newest download), **Copied** (files on the clipboard) and **Pick file**.

- New files are saved next to the originals, or in the folder set in Settings. A name that is taken gets a number, such as `photo (2).jpg`.
- Originals are not changed and nothing is overwritten.
- **Undo last conversion** in the tray menu sends the new files to the Recycle Bin, if you have not changed them.
- **Cancel conversion** in the tray menu, or a click on the middle of the wheel, stops a running one. Finished files stay.
- Files of different kinds only offer what works for all of them, which can be just packing them into a ZIP or 7Z.

## What it converts

| Files | Reads | Makes |
| --- | --- | --- |
| Pictures | JPG, PNG, APNG, WEBP, GIF, BMP, DIB, TIFF, ICO, CUR, ICNS, HEIC, HEIF, AVIF, JXL, JXR, WDP, DDS, SVG, SVGZ, PSD, TGA, PCX, PPM, PGM, PBM, PNM, QOI, EXR, HDR, DPX, JP2, J2K, CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF, SRW | JPG, PNG, WEBP (lossy or lossless), PDF (one or separate), GIF, BMP, TIFF, ICO, ICNS, JP2, TGA, QOI, CBZ. Also: resize, rotate, greyscale, compress, remove information, trim edges, join |
| PDF | PDF | JPG, PNG, TIFF, TXT, DOCX, HTML. Also: merge, split pages, keep pages, rotate, 2 or 4 pages a sheet, compress, greyscale, remove information |
| Video | MP4, M4V, MOV, MKV, WEBM, AVI, WMV, FLV, MPEG, MPG, TS, M2TS, MTS, 3GP, OGV, VOB, MXF | MP4 (H.264, HEVC, AV1), MKV, WEBM, MOV, AVI, GIF, WEBP, MP3, M4A (AAC, lossless), WAV, the sound as it is. Also: smaller MP4, compress, for e-mail or Discord, resize, mute, join, change speed, take pictures or text subtitles out |
| Audio | MP3, M4A, AAC, WAV, FLAC, OGG, OPUS, WMA, AIFF, AIF, AMR, APE, WV, TTA, DSF, AC3, DTS, M4R | MP3, M4A (AAC, lossless), WAV, FLAC, OGG, OPUS, M4R ringtone, AAC, AIFF. Also: compress, join, mono, even loudness, change speed |
| Subtitles | SRT, ASS, SSA, VTT, SMI, SAMI, LRC, TTML, DFXP | SRT, VTT, ASS, TXT, SMI, LRC, TTML |
| Documents | DOCX, DOCM, ODT, RTF, EML, MD, HTML, TXT | PDF, DOCX, ODT, HTML, Markdown, TXT, EPUB, RTF |
| Slides | PPTX, ODP | PDF, TXT, Markdown, HTML, take pictures out |
| Sheets | XLSX, XLSM, XLS, XLSB, ODS, CSV, TSV | PDF, XLSX, CSV, ODS, TSV, JSON, HTML. CSV and TSV also to JSONL, YAML and XML; CSV also to VCF contacts |
| Data | JSON, JSONL, YAML, TOML, XML, CSV | Between JSON, YAML, CSV, XML, TOML and JSONL; format or minify JSON |
| Archives | ZIP, 7Z, RAR, TAR, TAR.GZ, TGZ, TAR.BZ2, TAR.XZ, TAR.ZST, GZ, BZ2, XZ, ZST, ISO, CAB, CBZ | Extract (CBZ: take pictures out), ZIP, 7Z, TAR, TAR.GZ, TAR.XZ, TAR.ZST. Any mixed files can be packed into ZIP or 7Z |
| E-books | EPUB, FB2, MOBI, AZW3, AZW (without DRM) | PDF, DOCX, ODT, HTML, Markdown, TXT, EPUB, RTF |
| Fonts | TTF, OTF, WOFF, WOFF2 | TTF or OTF, WOFF |
| 3D models | STL, OBJ, PLY, GLB, GLTF, 3MF | GLB, STL, OBJ, 3MF, PLY, GLTF, a PNG preview |
| Maps | GeoJSON, KML, KMZ, GPX | GeoJSON, KML, GPX, KMZ, CSV |
| Contacts and calendars | VCF, ICS | CSV, JSON. CSV to VCF |
| Drawings | DXF (text) | SVG |

What it cannot do: a PDF made from a document does not look exactly as in Word. Old DOC and PPT files, DWG, STEP and books with DRM are not read. AVIF cannot be written. HEIC, AVIF and camera RAW input have not been tried on a real file.

Sizes: at most 200 files in one drop, 512 MB for one input file, 2 GB when unpacked, 120 million pixels for a picture and 2,000 pages for a document. Some kinds of files have lower limits.

## Converter options

| Group | Options (the first value is the normal one) |
| --- | --- |
| Where files go | Folder (empty: next to the original), file name (`{name}` is the original) |
| Pictures | Keep metadata (on), background for see-through parts (white or black), resize, rotate, flip, greyscale |
| JPG and WEBP | Quality (JPG 90, WEBP 80) |
| TIFF and ICO | TIFF compression (LZW, ZIP, none), ICO sizes (16, 32, 48, 64, 128, 256) |
| PDF | Page size and margin for pictures, DPI for pages to pictures (150), DPI when compressing (150), page range such as `1-3,5` |
| Documents to PDF | Page size, margin (56 points) |
| Video | Quality (normal, high, small), largest resolution, frame rate, size limit for e-mail (18 MB) and Discord (10 MB) |
| Audio | Bit rate, sample rate, channels |
| Data and archives | CSV separator and encoding, which sheets to write, archive compression |

Photos keep their information, such as where they were taken, unless you switch **Keep metadata** off.

## The tray menu

**Open wheel**, **Settings**, **Cancel conversion**, **Undo last conversion**, **Licences** and **Quit**.

## Your files

- Settings: `%APPDATA%\Whirl\config.json`. It can hold commands, so treat it like a script.
- Icons of your own: `%APPDATA%\Whirl\icons`. <!-- check: settings -->
- Log: `%APPDATA%\Whirl\logs\whirl.log`.

## If something does not work

- **The shortcut does nothing:** another program may use it. Click the tray icon and pick another shortcut in Settings.
- **No text wheel:** that program does not tell Windows what is selected.
- **Still stuck:** [open an issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
