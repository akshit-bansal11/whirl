# Install Whirl on macOS

Whirl needs macOS 11 or later, on an Apple silicon or an Intel Mac. It was checked by automated runs on macOS 15 only, not by a person on a Mac.

1. Get `Whirl-<version>-macos-universal.dmg` from the [releases page](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Open it and drag **Whirl** onto **Applications**.
3. Open Whirl from the Applications folder.

## The first start

Whirl is not notarized: it has not been sent to Apple to be checked, so macOS does not open it at once. If you trust the file, [Apple's way to open it](https://support.apple.com/en-us/102445) is:

1. Try to open Whirl, and close the warning. Do not move Whirl to the Trash.
2. Open **System Settings**.
3. Click **Privacy & Security**, scroll down, and click **Open Anyway**.
4. In the warning that comes back, click **Open**.

macOS saves this choice. Whirl then sits in the menu bar; it has no icon in the Dock.

## Settings and add-ons

Choose **Settings** in the menu bar menu. The wheel in the window is the editor, and **Start at login** is on the **General** page. The settings are the file `~/Library/Application Support/Whirl/config.json`; quit Whirl before you edit it by hand.

Upscaling and downloading from links use tools that you download on the **Add-ons** page. The page says upscaling needs a graphics card with Vulkan; on a Mac the engine brings its own way to Metal, and if it finds no graphics card Whirl says **Needs a graphics card with Vulkan.**

## What does not work on macOS yet

- AV1 video is not written.

## Updates

Quit Whirl from its menu bar item, then drag the new version onto **Applications** and replace the old one. Every release is signed with the same self-signed certificate, so that macOS can treat an update as the same app and keep what you allowed it. This has not been tried on a real Mac: if macOS asks again, allow it again.

## Check the file

Compare the fingerprint with the line in `SHA256SUMS` from the same release:

```sh
shasum -a 256 Whirl-<version>-macos-universal.dmg
```

## Uninstall

Quit Whirl and move it from Applications to the Trash. Your settings and log are in `~/Library/Application Support/Whirl`.

## Licences

They are inside the app: right-click Whirl in Applications, choose **Show Package Contents**, then `Contents`, `Resources`, `THIRD-PARTY-NOTICES.txt`.
