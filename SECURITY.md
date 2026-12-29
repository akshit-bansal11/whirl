# Security policy

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Do not put the details of a security problem in a public issue. Use "Report a vulnerability" on the repository's Security tab. If that button is not there, open an issue that only asks for a private way to report, with no details.

## What to know

- Whirl has no updater and no telemetry, and no web engine: the wheel and the settings window are drawn with Windows itself.
- Search opens your browser on Google with the text you selected.
- The converter is a separate program in Whirl's own folder, started only by its full path. It opens files read-only and uses no network.
- `config.json` holds commands that run when you pick them. Treat it like a script. Anyone who can write to it can make Whirl run what they like, as you.
- The log is meant to hold no content: no selected text, file paths, commands or addresses. A log that does is a bug.
- Selected text is read through Windows UI Automation. Password fields are not read.
- Only one Whirl runs per user session. A second start sends the first a message with no data, which opens the wheel.
- The installer is not code-signed. Each release has a `SHA256SUMS` file.
