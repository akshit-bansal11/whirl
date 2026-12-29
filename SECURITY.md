# Security policy

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Do not put the details of a security problem in a public issue. Use "Report a vulnerability" on the repository's Security tab. If that button is not there, open an issue that only asks for a private way to report, with no details.

## What to know

- Whirl has no updater and no telemetry, and no web engine: the wheel and the settings window are drawn with Windows itself.
- Whirl goes online for one thing only: to fetch a website's icon, from that website, when you add or change an item that opens it, and for the website items you already have when Settings opens. A redirect of the page to another public host makes that host the site; the icon must be on the site's own host or a subdomain of it. "Get website icons from the site" switches this off (`"siteIcons": false` in `config.json`), and then nothing goes online. The request carries no cookie, login, Windows logon or referrer, and none of the query or fragment of your address. It uses no proxy. A public site cannot redirect it, or point its icon, to an address on your local network. Known limit: while checking a site's certificate, Windows itself may fetch a missing certificate from the address its issuer names.
- An app's icon is read on this PC. The app is not started, and files on the network or not stored on this PC are not looked at.
- Search opens your browser on Google with the text you selected.
- The converter is a separate program in Whirl's own folder, started only by its full path. It opens files read-only. It converts without any network; fetching a website's icon is the only thing it does online.
- `config.json` holds commands that run when you pick them. Treat it like a script. Anyone who can write to it can make Whirl run what they like, as you.
- The log is meant to hold no content: no selected text, file paths, commands or addresses. A log that does is a bug.
- Selected text is read through Windows UI Automation. Password fields are not read.
- Only one Whirl runs per user session. A second start sends the first a message with no data, which opens the wheel.
- The installer is not code-signed. Each release has a `SHA256SUMS` file.
