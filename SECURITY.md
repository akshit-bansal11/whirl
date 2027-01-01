# Security policy

## Supported versions

Only the latest release receives security fixes.

## What Whirl touches

This section and the next one describe Windows. On macOS and Linux the settings are in `~/Library/Application Support/Whirl` and `~/.config/whirl`, and text is not typed into a field known to be a password field; on Linux only programs that report it to the accessibility service are known.

- It installs for your user only, in `%LOCALAPPDATA%\Whirl`, with a Start menu shortcut. It does not ask for an administrator.
- It keeps its settings, log and icons in `%APPDATA%\Whirl`. Icons of apps and websites, and your own pictures, are in `%APPDATA%\Whirl\icons`. Ones no item uses are moved to the Recycle Bin.
- **Start with Windows** adds one entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- It registers one global shortcut with Windows.
- It reads the selected text through Windows UI Automation when you open the wheel. Password fields are not read.
- It reads the clipboard for **Copied** files and for **Paste SVG** in Settings. It writes the clipboard for **Copy**, for the **Case** changes and for pasting a text item, and then presses Ctrl+V where needed.
- It presses keys for shortcut actions.
- Its actions can open programs, run commands, switch windows, lock, sleep, restart or shut down the PC, change dark mode, sound and Wi-Fi, and clear the clipboard history. They run when you pick them.
- While files are dragged it watches the mouse button, and while a wheel is shown without the keyboard it watches the Escape key. While the shortcut holds a wheel open (Quick mode) it checks whether the keys of the shortcut, and the Windows keys, are still down. It installs no keyboard hook. When a wheel opens during a drag, it moves the pointer to the wheel and releases the primary mouse button there, only while that wheel is what lies under the pointer, so that the drag ends as a copy or a link on Whirl and never as a move.
- Before it sends keys, and when such a wheel closes with Alt or Win still down, it presses an unused key so that no menu opens.

## What leaves your PC

Whirl has no account, no telemetry and no updater.

**Search** on selected text opens your browser on Google with the text. **Website** items open in your browser.

Whirl itself fetches three things: the icon of a website you put on the wheel, an add-on when you press its **Download** or **Update** button, and what a link you drop on the wheel offers.

### Website icons

An icon is asked for in Settings:

- when you drop a web link or an internet shortcut on the wheel;
- when you type or paste an address and then leave the field or press Enter, not while you type;
- when Settings opens or reloads, for website items that still have no icon;
- when you press **Automatic**.

Switching to another program or closing Settings asks for nothing. An item with an icon you chose is left alone, unless you press **Automatic**.

How it fetches an icon:

- It asks that website, and nobody else. It reads the page and the icon it names, or `/favicon.ico`.
- A redirect of the page to another public host makes that host the site. The icon must come from the site's host, a subdomain of it or a domain above it, and never steps down from `https` to `http`.
- The query and fragment of your address are not sent. No cookies, logins, Windows logon or referrer are sent. No proxy is used. The request names itself `Whirl`.
- A public site cannot redirect Whirl, or point its icon, to an address on your own network. A website item that is itself on your network is asked, at its own host only.
- **Get website icons from the site** in Settings switches this off (`"siteIcons": false` in `config.json`). Then Whirl does not go online for icons.

Known limit: while Windows checks a site's certificate, Windows itself may fetch a missing certificate from the address its issuer names.

### Add-ons

Add-ons are optional tools on the **Add-ons** page of Settings. Nothing is fetched, and no version is looked up, before you press a button.

- Only over HTTPS, with Windows' certificate checks, and only from the hosts built into Whirl (`HOSTS` in `crates/core/src/addons.rs`), also after a redirect. No cookies, logins, Windows logon or referrer are sent. The request names itself `Whirl`.
- The proxy set in Windows is used, as a browser uses it. A proxy that asks for a sign-in is not supported.
- Each file has a size limit, a temporary name until its size and SHA-256 are right, and is removed when they are not.
- Addresses, sizes and checksums are built into Whirl. The one exception is a program that is always taken at its newest, from the official releases of its project: it is checked against the `SHA2-256SUMS` of that release. That finds a damaged file, not a taken-over project account.
- The files are kept in `%LOCALAPPDATA%\Whirl\addons` and checked again before their first use after Whirl starts. A program or library there that is not part of an add-on stops their use.
- Upscaling runs a downloaded program, Real-ESRGAN-ncnn-vulkan, and reads downloaded model files. Both have built-in checksums. The program is started by its full path, without a shell, as a child of the converter and so inside its job with the memory limit. It is given a PNG that the converter wrote itself, not your file. It is not sandboxed: it runs with your rights, and Whirl cannot check what it does.
- Not covered: another program running as you can change these files, or Whirl itself, after the check.

### Links

- Nothing is asked while you drag. A drop sends the address to `yt-dlp.exe`, which you downloaded on the **Add-ons** page, and it asks that site and whatever the site's page leads it to: its media hosts, and the hosts it redirects to. A pick asks again and downloads. yt-dlp runs the site's JavaScript in QuickJS-NG when a site needs it.
- Only one `http` or `https` address is taken. Typed addresses of this PC or the local network are refused. **A site's redirects, and what a name resolves to, cannot be checked**, so a public link can still make yt-dlp ask a local address.
- yt-dlp is given no configuration, plugins, cookies, logins or outside programs, fetches no code of its own, and uses the proxy settings it finds. It runs without a shell, in a Windows job with a memory limit that ends its children with it. It is not a sandbox: it runs with your rights.
- What it answers is untrusted: it is limited in size, only plain format ids go back to it, and only a file in the folder made for the download is taken. The file is marked as from the internet, as a browser marks one.
- Addresses, titles and file names are not logged.

## What it never does

- Your files are never uploaded. The converter opens them read-only and writes new files.
- An app's icon is read on your PC. The app is not started, and files on a network or not stored on this PC are not looked at.
- The log is meant to hold no content: no selected text, file paths, commands or addresses. A log that does is a bug.

## Known limits

- The installer is not code-signed.
- `config.json` holds commands that run when you pick them. Anyone who can write to it can make Whirl run what they like, as you.
- The converter reads files that may come from strangers. It is a separate program, started only by its full path from Whirl's own folder, inside a Windows job with a memory limit. It is not a sandbox: it runs with your rights. It converts without any network. It never goes online while converting.
- Only one Whirl runs per user session. A second start sends the first a message with no data, which opens the wheel.

## Check a download

In the folder with the installer and `SHA256SUMS` from the same release:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

The first line must show the same value as `SHA256SUMS`. The second needs the [GitHub CLI](https://cli.github.com) and checks that this repository's release workflow built the file. On Linux, `sha256sum -c SHA256SUMS` checks the downloaded files.

## Reporting a vulnerability

Do not put the details of a security problem in a public issue. Use **Report a vulnerability** on the repository's [Security tab](https://github.com/akshit-bansal11/whirl/security/advisories/new). If that does not work, open an issue that only asks for a private way to report, with no details.
