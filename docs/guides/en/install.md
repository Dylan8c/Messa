---
title: Install and update
description: Install Messa on macOS and Windows, and keep it up to date.
---

Choose the installer for your computer on the [download page](/en/download/), then open it to install.

## Installing on your system

### macOS

- Requires **macOS 11 or later**. **Apple silicon (M series)** and **Intel** use different installers. Not sure which you have? Click the Apple menu in the top-left corner → **About This Mac**, and check **Chip** or **Processor**.
- The macOS build is notarized by Apple and opens normally after download.

### Windows

- Built for 64-bit Windows, available as a **standard installer** (recommended, with automatic in-app updates) and a **portable ZIP archive**.
- **x64** (Intel / AMD) and **ARM64** (Snapdragon and others) have separate downloads. Not sure which one? Open **Settings** → **System** → **About** and look at “System type”. ARM64 builds are offered from newer releases on.
- **Portable ZIP archive**: **extract the entire archive** to a regular writable folder (such as `D:\Messa`) before running `Messa.exe` — do not launch it directly from a ZIP preview window. The portable build stores all mail data, settings, and browser cache inside the adjacent `data` folder without writing autostart or default-mail registry entries. Messa still notifies you of new versions; upgrade by extracting the new executable files over the old ones while keeping `data`.
- If Windows shows a blue security prompt the first time you open it, click **More info** → **Run anyway**.

## Keeping Messa up to date

Messa checks for new versions shortly after launch and while running. Manage updates under **Settings → About**.

- **Update source**: defaults to **GitHub**, with **CNB** available as a mirror; Messa falls back to the other source if the selected one is unreachable. Release notes and project links always stay on GitHub.
- **Automatic updates (default)**: once an update is downloaded, choose **Restart now**, or keep working and let it install the next time you quit Messa completely. Messa never restarts on its own.
- **Manual checks**: click **Check for updates** at any time. If you turn off automatic updates, you can read the release notes first and choose when to download.

:::note
Closing the window while keeping Messa in the background does not install an update — quit the app completely to finish upgrading. On macOS, upgrading from an older unsigned build to a signed one asks for Keychain access once; choose **Always Allow**.
:::

Want to keep a backup before upgrading? See [how to back up your local data](/en/docs/troubleshooting/#where-is-my-data-stored-how-do-i-back-it-up).
