# Install Whirl on Linux

Whirl for Linux was checked by automatic tests only, on no real computer.

It needs an Intel or AMD (x64) or an ARM (arm64) processor, glibc 2.28 or newer, and an X11 session, or Wayland on KDE Plasma, GNOME or sway. Pick the file for your processor (`uname -m` says `x86_64` for x64 and `aarch64` for arm64) from the [releases page](https://github.com/akshit-bansal11/whirl/releases/latest).

Run the commands in the folder that holds the file.

## Debian, Ubuntu and systems like them (`.deb`)

1. Install it: `sudo apt install ./Whirl-<version>-linux-<processor>.deb`
2. Start **Whirl** from your application menu.
3. Press **Alt+Q**. The wheel opens at the pointer; Escape closes it.

## Fedora, openSUSE and systems like them (`.rpm`)

1. Install it on Fedora: `sudo dnf install ./Whirl-<version>-linux-<processor>.rpm`. On openSUSE: `sudo zypper install ./Whirl-<version>-linux-<processor>.rpm`. openSUSE was not tried.
2. The package is not signed. Fedora's `dnf` installed it anyway in the tests; the bare `rpm` command refused it. If your system refuses it, and the file matches its fingerprint (see below), allow the unsigned file: `--nogpgcheck` for `dnf`, `--allow-unsigned-rpm` after `install` for `zypper`.
3. Start **Whirl** from your application menu.
4. Press **Alt+Q**. The wheel opens at the pointer; Escape closes it.

## Any system, for one user (`.tar.gz`)

1. Unpack it: `tar -xzf Whirl-<version>-linux-<processor>.tar.gz`
2. Run the script, without `sudo`: `sh Whirl-<version>-linux-<processor>/install.sh`
3. Start **Whirl** from your application menu.
4. Press **Alt+Q**. The wheel opens at the pointer; Escape closes it.

Keep the unpacked folder: it also removes Whirl.

## The shortcut on Wayland

KDE Plasma and GNOME 48 or newer ask once whether Whirl may have its shortcut: say yes. The desktop may give another key than **Alt+Q**; its keyboard settings show which.

On sway, on an older GNOME, or if you said no, add the shortcut yourself: in the keyboard settings of your desktop, make a shortcut that runs `whirl --open`. To choose by holding the shortcut and letting go, sway can also run `whirl --release` on release:

```
bindsym --no-repeat Mod4+q exec whirl --open
bindsym --release Mod4+q exec whirl --release
```

On GNOME the wheel lies on a window of its own, so it starts below the top bar.

## Settings

Start Whirl again, or pick **Settings** on its tray item. The window is an X11 window: a Wayland desktop shows it through XWayland, which KDE, GNOME and sway normally run. The wheel's picture is not in it yet.

## Files on Wayland

To convert files, drag them, and while still holding them press the shortcut, then move the mouse a little: the wheel opens and takes the drop. Or copy the files in your file manager (Ctrl+C) and pick a **Convert** item that takes files from the clipboard.

## Programs that add to it

Whirl starts without these. `apt` and `dnf` install them with it unless you have told them not to; with the `.tar.gz`, install them yourself.

| Program | Used for |
| --- | --- |
| `poppler-utils` | Pictures of PDF pages |
| `libcurl` | Website icons |
| `xdg-desktop-portal` | Screenshots and the file picker |
| `xdg-utils` | Opening files and web addresses |
| A font such as DejaVu or Noto | Text in the wheel |

## What does not work on Linux yet

| What | Today |
| --- | --- |
| Typing and pasting on Wayland | KDE and GNOME ask for permission once. sway types without asking. Where nothing may type, the text is copied: paste it with Ctrl+V. Whirl types nothing into a password field that the desktop reports as one; not every program reports it. On GNOME, text with characters beyond plain ASCII is pasted through the clipboard, which then keeps it. |
| The list of open windows on Wayland | sway only. KDE and GNOME do not give it to other programs. |
| Selected text on Wayland | sway and KDE only. GNOME does not give it to other programs. |
| Settings window | It lists the items on the wheel, without the wheel's picture. Screen readers cannot read it. |
| Start at sign-in | No switch in Whirl. See below. |
| Downloading from links | Not available. The add-ons can be installed in the settings. |
| Upscaling | Has no engine for arm64. |
| H.264 and HEVC video | Not written. |
| Font, sizes and icon weight | Not applied. |
| RAW photos | Not read. |
| Tray icon on GNOME | GNOME shows none without an extension. Whirl runs without it. |

## Start at sign-in

This was not tried by the tests in this form. Copy the menu entry into your autostart folder:

```sh
mkdir -p ~/.config/autostart
cp /usr/share/applications/io.github.akshit-bansal11.whirl.desktop ~/.config/autostart/
```

After a `.tar.gz` install the file to copy is `~/.local/share/applications/io.github.akshit-bansal11.whirl.desktop`. To stop it, delete the copy.

## Updates

Install the new file the same way. A running Whirl goes on as the old version: quit it from its tray icon, or run `pkill -x whirl`, and start it again.

## Check the file

Compare the fingerprint with the line in `SHA256SUMS` from the same release:

```sh
sha256sum Whirl-<version>-linux-<processor>.deb
```

The packages are not signed in this version. A release also carries a build provenance attestation, which `gh attestation verify <file> --repo akshit-bansal11/whirl` checks.

## Uninstall

Quit Whirl first. Then:

- `.deb`: `sudo apt remove whirl`
- `.rpm`: `sudo dnf remove whirl`, or `sudo zypper remove whirl`
- `.tar.gz`: `sh Whirl-<version>-linux-<processor>/install.sh --uninstall`

Your settings stay in `~/.config/whirl`, and your log and own icons in `~/.local/share/whirl`. Delete those two folders to remove them too. If you made a copy for start at sign-in, delete it.

## Licences

The licence and the third-party notices are installed beside the program, in `/usr/lib/whirl` or, for the `.tar.gz`, in `~/.local/lib/whirl`. Each release also carries the sources of `whirl-media` as `Whirl-<version>-media-sources-linux.zip`.
