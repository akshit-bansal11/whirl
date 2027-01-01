# Whirl user guide

Whirl is a round menu for 64-bit Windows 10 (version 1607 or later) and 11. How to install it is in the [README](../README.md#install).

## Open and close the wheel

There are two ways to pick, chosen under **How to pick** in Settings. A change takes effect the next time the wheel opens.

**Quick** (the default): hold **Alt+Q**, point at an item and let go.

- Letting go of any one key of the shortcut picks the item the pointer is on, or the one you chose with the keys.
- Letting go in the middle, outside the wheel, on a submenu or with nothing chosen only closes the wheel. So does a quick tap.
- A click or **Enter** while you hold picks at once.
- **Restart**, **Shut down** and clearing the clipboard history never run by letting go. Hold the mouse button or **Enter** on them.
- If a file or link is being dragged when you press the shortcut, the wheel takes it at once: let go of the mouse button. In **Quick** mode, hold the shortcut, point at a format and let go; letting go anywhere else leaves the wheel open for a click. Files you copy or pick never need the shortcut held.
- **Escape** closes the wheel, also while you hold the keys.
- Nothing is picked when a Windows security prompt or the lock screen comes up. If you keep the keys down long after picking something that types text or presses keys, it does not run: let go, then try again.

**Manual**: press **Alt+Q** once. The wheel stays open. Pick with a click or the keys, and press **Alt+Q** again, or **Escape**, to close it.

A click on the Whirl icon in the tray (next to the clock) opens a wheel that stays open in both.

The wheel opens at your mouse pointer. You can change the shortcut in Settings.

## Keys

| Key | What it does |
| --- | --- |
| Arrow left and right | Move around the wheel |
| Arrow up and down | Open and close a submenu |
| Enter | Pick |
| 1 to 9, 0 | Pick an item by number (0 is the tenth) |
| Page Up, Page Down | Change the wheel set |
| Letters | Search. Backspace edits the search |
| Escape | Close the wheel |

The mouse does the same things. **Restart**, **Shut down** and clearing the clipboard history only run while you hold them down.

## What the first wheel has

The first set has Apps, Folders, Run, Convert, Snip, Windows (your open windows), Clips and System. The second set has Emoji, Play, Next, Previous, Settings and Windows Settings. You can change all of it.

## Selected text

Select text in another program and open the wheel with **Alt+Q**. You get another wheel:

- **Search** opens Google in your browser with the text.
- **Copy** puts the text on the clipboard.
- **Case** changes it to UPPER, lower, Title or kebab-case. Whirl puts the result on the clipboard and pastes it over your selection.
- **Count** counts the words and characters.

Some programs do not tell Windows what is selected. Then you get the normal wheel. Password fields are never read.

## Wheels for single apps

An app can have its own wheel, which opens while that app is in front. One for VS Code is included. Selected text comes first: with text selected you get the text wheel.

## Settings

Right-click the tray icon and choose **Settings**. Changes save by themselves.

### Edit a wheel

Pick a wheel on the left. **Everyday** wheels are the normal ones, **Selected text** is the text wheel, and **Only in one app** lists the app wheels. **+ New wheel** makes an everyday wheel or a wheel for one app.

1. Drag a tile from under the wheel onto a place. The tiles are **App**, **File or folder**, **Website**, **Command**, **Shortcut**, **Text** and **Submenu**. **More** shows **Windows**, **Convert**, **Snip**, **Open windows**, **Several steps**, **Text action** and **Switch to app**.
2. Click a place to change its name, icon and what it does, in the panel on the right.
3. To move an item, drag it to another place. The two swap. Dropped on a submenu with room, the item goes inside.
4. To remove an item, drag it onto the **Bin**. It reads **Remove** while you drag. The **Delete** button does the same.
5. To take a change back, press **Undo** or **Ctrl+Z**. It goes back one change at a time.

You can also drop files, folders, programs, shortcuts and web links from Windows onto the wheel. A wheel holds 1 to 10 items, which fill the circle. A submenu opens its ring when you click it, and holds up to 10 items; each of those can hold up to 5 on a third level. Click the middle of the wheel to rename or delete the wheel.

With the keyboard, on the wheel:

| Key | What it does |
| --- | --- |
| Arrow left and right | Move around the wheel |
| Enter or Arrow up | Open a submenu |
| Arrow down | Close the submenu |
| Delete | Remove the item |
| Ctrl+D | Duplicate the item |
| Ctrl+Left, Ctrl+Right | Move the item |
| Ctrl+Up | Take the item out of its submenu, to an empty place |
| Ctrl+Down | Put the item into a submenu beside it, or into the open one |

### Icons

- An item that opens an app, a file or a folder gets the icon Windows has for it. An item that opens a website gets the site's icon.
- To change an icon, click it at the top of the panel. You can pick a built-in icon and search for it by name.
- You can use your own: **Choose file...** takes an SVG file (up to 1 MB) or a PNG, JPG, ICO or WEBP picture (up to 8 MB). **Paste SVG** takes SVG code from the clipboard. You can also drop such a file on the icon.
- **Automatic** goes back to the app's, file's or site's own icon.

### General

- **Open Whirl with**: your shortcut. Click the box and press Ctrl, Alt, Shift or the Windows key together with another key. Shortcuts used for editing everywhere, such as Ctrl+C, are refused.
- **Start with Windows**.
- **Get website icons from the site**: switch this off and Whirl does not go online for icons. Otherwise it goes online only when you download an add-on or drop a link.
- **Reset wheels...** puts the first wheels back. You can undo it.

### Add-ons

The page **Add-ons** has optional tools. Press **Download** to get one and **Remove** to delete it. Downloads run one after the other. Closing Settings cancels them.

### Converter

The page **Converter** has **Save new files** (next to the original, in Downloads, or a folder you choose), **Picture quality**, **Video size** and **Remove photo location and camera info**. **All options** shows the rest.

## Download from a link

1. In Settings, open **Add-ons** and download **Download tools** (yt-dlp and QuickJS-NG).
2. Drag a link, or a selected web address, and keep the mouse button down.
3. Press **Alt+Q**. The wheel takes the link; let go of the mouse button. Nothing is asked from the site before the wheel has the link.
4. Pick **Best quality**, **Video**, **Audio** or **Subtitles**. Video goes by container, then height; audio by format, then rate. Only what the link has, and what fits without re-encoding the picture, is offered.

The file goes to your Downloads folder and never replaces one. It is taken back as a conversion is, see **Take it back** below. **Escape** cancels. Live streams, copy-protected videos and videos that need a login cannot be downloaded. If a site stops working, update the download tools.

Only download what you have the right to. Many sites, YouTube among them, forbid downloading in their terms.

## Upscale a picture

Upscaling makes a picture 2, 4, 8 or 16 times as wide and high with an AI model that runs on your PC. It needs a graphics card with Vulkan.

1. Open Settings, then **Add-ons**, and download a model. **Photo and drawings** holds two, **Fast** is small and quick, **High Fidelity** keeps close to the original. The engine comes with the first one.
2. Drag, copy or pick your pictures as for any conversion, open the page **Edit** and choose **Upscale**, an amount, and a model if you have several. The middle shows the size of the result.

- The result is a new PNG such as `photo (4x).png`. Transparency and the colour profile are kept, other metadata is not.
- A result has at most 268 megapixels (16384 x 16384), so 16x takes pictures up to about 1 megapixel, 8x up to 4, and 4x and 2x up to 16.
- Animated pictures are not offered.
- A slow graphics chip can take minutes. **Cancel** stops it.

## Drag to convert

1. Start dragging files in File Explorer and keep the mouse button down.
2. Press **Alt+Q**.
3. The wheel takes the files at once: let go of the mouse button and pick a format.

If the wheel cannot take them, for example when the other program runs as administrator, it says **Waiting** or **Drop the link here**: move onto the wheel and drop by hand.

The page **Convert** holds what makes another kind of file, such as MP3 from a video. The page **Edit** holds what changes the file and keeps its kind, such as **Compress** or **Rotate**. When there is more than fits on one page, there is also **Convert 2** or **Edit 2**. The middle of the wheel shows which page you are on, such as **1 of 3**. Turn the pages with the mouse wheel or Page Up and Page Down. If you are dropping by hand, those stay with File Explorer while you drag, so first drop the files in the middle of the wheel: it stays open and nothing is converted until you pick.

Rotate turns by 90° or 180°, to the left or to the right; **Flip** swaps left and right (horizontal) or top and bottom (vertical). A turned or flipped video is encoded again, which takes a while for a long one. It comes out upright with square pixels, so every player shows it the same way.

You can also convert without dragging. The **Convert** place has **Last file** (your newest download), **Copied** (files on the clipboard) and **Pick file**.

- New files are saved next to the originals, or in the folder set in Settings. A name that is taken gets a number, such as `photo (2).jpg`.
- Originals are not changed and nothing is overwritten.
- When it has worked, the wheel closes by itself. It stays only to say what did not work.
- **Cancel conversion** in the tray menu, or a click on the middle of the wheel, stops a running one. Finished files stay.
- Files of different kinds only offer what works for all of them, which can be just packing them into a ZIP or 7Z.

### Take it back

- **Ctrl+Z** in File Explorer or on the desktop removes what was just made, as **Undo Copy**. It is Explorer's own undo, so it takes its turn with what you did there after.
- **Ctrl+Z** while the wheel has the keyboard, or **Undo last conversion** in the tray menu, sends the new files of the last conversion or download to the Recycle Bin, if you have not changed them. When they are gone already it says **Already undone**. After one of these two, Ctrl+Z in File Explorer can say **Item Not Found**: close it, nothing is changed.

## What it converts

| Files | Reads | Makes |
| --- | --- | --- |
| Pictures | JPG, PNG, APNG, WEBP, GIF, BMP, DIB, TIFF, ICO, CUR, ICNS, HEIC, HEIF, AVIF, JXL, JXR, WDP, DDS, SVG, SVGZ, PSD, TGA, PCX, PPM, PGM, PBM, PNM, QOI, EXR, HDR, DPX, JP2, J2K, CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF, SRW | JPG, PNG, WEBP (lossy or lossless), PDF (one or separate), GIF, BMP, TIFF, ICO, ICNS, JP2, TGA, QOI, CBZ. Also: resize, compress, rotate, flip, join, remove information, trim edges, greyscale |
| PDF | PDF | JPG, PNG, TIFF, TXT, DOCX, HTML. Also: merge, split pages, keep pages, rotate, 2 or 4 pages a sheet, compress, greyscale, remove information |
| Video | MP4, M4V, MOV, MKV, WEBM, AVI, WMV, FLV, MPEG, MPG, TS, M2TS, MTS, 3GP, OGV, VOB, MXF | MP4 (H.264, HEVC, AV1), MKV, WEBM, MOV, AVI, GIF, WEBP, MP3, M4A (AAC, lossless), WAV, the sound as it is. Also: take pictures or text subtitles out, compress, for e-mail or Discord, resize, rotate, flip, mute, join, change speed |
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

The mark that Windows or macOS keeps on a downloaded file goes along to every result that could carry something that runs, such as an archive, extracted files, a PDF or an Office document; on macOS your approval of the original does not go with it.

What it cannot do: a PDF made from a document does not look exactly as in Word. Old DOC and PPT files, DWG, STEP and books with DRM are not read. AVIF cannot be written. HEIC, AVIF and camera RAW input have not been tried on a real file.

Sizes: at most 200 files in one drop, 512 MB for one input file, 2 GB when unpacked, 120 million pixels for a picture and 2,000 pages for a document. Some kinds of files have lower limits.

## Converter options

| Group | Options (the first value is the normal one) |
| --- | --- |
| Where files go | Folder (empty: next to the original), file name (`{name}` is the original) |
| Pictures | Remove photo location and camera info (off), background for see-through parts (white or black), resize, rotate, flip, greyscale |
| JPG and WEBP | Quality (JPG 90, WEBP 80) |
| TIFF and ICO | TIFF compression (LZW, ZIP, none), ICO sizes (16, 32, 48, 64, 128, 256) |
| PDF | Page size and margin for pictures, DPI for pages to pictures (150), DPI when compressing (150), page range such as `1-3,5` |
| Documents to PDF | Page size, margin (56 points) |
| Video | Quality (normal, high, small), video size, frame rate, size limit for e-mail (18 MB) and Discord (10 MB) |
| Audio | Bit rate, sample rate, channels |
| Data and archives | CSV separator and encoding, which sheets to write, archive compression |

Photos keep their information, such as where they were taken, unless you tick **Remove photo location and camera info**.

## The tray menu

**Open wheel**, **Settings**, **Cancel conversion**, **Undo last conversion**, **Licences** and **Quit**.

## Your files

- Settings: `%APPDATA%\Whirl\config.json`. It can hold commands, so treat it like a script.
- Icons of your own, and those of apps and websites: `%APPDATA%\Whirl\icons`.
- Log: `%APPDATA%\Whirl\logs\whirl.log`.

## If something does not work

- **The shortcut does nothing:** another program may use it. Right-click the tray icon, choose **Settings** and set another shortcut on the **General** page.
- **No text wheel:** that program does not tell Windows what is selected.
- **Still stuck:** [open an issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
