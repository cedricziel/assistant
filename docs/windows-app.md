# Windows app

The Windows app connects to a server you already run with `assistant webui serve`, on the same machine or elsewhere. Unlike the macOS app, it does not include a server.

## Install

You need 64-bit Windows 10 or later. Windows 11 on Arm should run the app through x64 emulation, but this is untested.

1. Download `assistant-app-vX.Y.Z-windows-x64-setup.exe` from the [releases page](https://github.com/cedricziel/assistant/releases).
2. To check the download, run this in PowerShell and compare the result with the file's line in `checksums.sha256` from the same release:

   ```powershell
   Get-FileHash .\assistant-app-vX.Y.Z-windows-x64-setup.exe
   ```

3. Run the installer. It is not code signed, so SmartScreen may warn you. Choose **More info**, then **Run anyway**.

To run the app without installing it, download `assistant-app-vX.Y.Z-windows-x64.zip` instead, extract it and start `assistant_app.exe`. Updating from inside the app installs it with the installer.

The installer sets the app up for your user only, into `%LOCALAPPDATA%\Programs\Assistant`, and needs no administrator rights.

## Sign in

1. Enter your **Server URL** and choose **Sign in**. Your default browser opens the server's sign-in page.
2. Sign in there. The app comes back to the front when you are done.

The app waits five minutes for the browser. Choose **Cancel** to stop earlier.

To use a token, choose **Use token authentication instead**.

## Tray icon

Closing the window hides the app in the notification area, where it keeps running. Left-click the icon to open the window again, or start the app again from the Start menu.

Right-click the icon to switch context, open the window or quit.

## Update

The app looks for a new release when it starts, at most once a day. It ignores pre-releases.

When a banner offers an update, choose **Download**, then **Download & Install**. The app checks the download's SHA-256 checksum, installs it and restarts.

## Uninstall

Quit the app from the tray icon, then uninstall **Assistant** in Windows Settings. The uninstaller does not delete your saved connections and credentials.

## Known limits

- MCP Apps do not run. The chat shows "This app cannot be shown on this device."
- The app has no bundled server.
- The installer is not code signed.

## Build from source

On Windows, install Flutter at the version pinned in `app/pubspec.yaml`, plus the tools listed at the top of [`build_windows_installer.ps1`](../app/scripts/build_windows_installer.ps1). Then run this from the repository root:

```powershell
./app/scripts/build_windows_installer.ps1 -Version 1.2.3
```

The installer and the ZIP are written to `app/build/windows/installer/`.

[ADR-0026](adr/adr-0026-windows-desktop-app.md) explains the design.
