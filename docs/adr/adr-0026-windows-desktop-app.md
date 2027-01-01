# ADR 0026: The Windows App Is a Client with a Per-User Installer

**Status**: Accepted
**Date**: 2027-01-02
**Builds on**: [ADR-0005](adr-0005-flutter-frontend.md)

## Context

The Flutter app ships for the web, macOS and iOS. A Windows version needs a server to talk to, a way to install and update, and a way to sign in. The macOS answers do not carry over: that bundle embeds the Rust server, which is not built or tested for Windows, and macOS has a system sign-in sheet.

## Decision

**Ship a client-only x64 app, installed per user with Inno Setup.**

- **No bundled server.** The app connects to any `assistant webui serve` instance.
- **Per-user installer.** It installs into `%LOCALAPPDATA%\Programs\Assistant` without administrator rights, so the app can update itself without a UAC prompt.
- **Self-update.** The app uses the updater it shares with macOS. It verifies the installer against the release's `checksums.sha256`, runs it with `/SILENT`, and the installer starts the new version.
- **Sign-in in the default browser.** The app listens on a random `127.0.0.1` port and receives the OAuth redirect there ([RFC 8252, section 7.3](https://www.rfc-editor.org/rfc/rfc8252#section-7.3)). It stops waiting after five minutes.
- **One instance in the tray.** Closing the window hides it. A second launch brings the running window forward and exits.

## Consequences

- Windows users need a server running elsewhere, or one they run themselves.
- The installer is not code signed, so SmartScreen warns on install. The checksum detects a corrupt download, but it comes from the same release as the installer and does not prove who published it.
- MCP Apps do not run, because `webview_flutter` has no Windows implementation.
- CI installs, updates, smoke-tests and uninstalls the app on `windows-2025`. Windows on Arm is untested.

## Alternatives considered

- **Bundle the server, as on macOS.** Rejected until the server is built and tested for Windows.
- **MSIX.** Rejected: Windows installs it only when a trusted certificate signed the package.
- **Sign-in in an embedded web view.** Rejected: identity providers block it, and the user's password manager is not available.
- **Custom URI scheme for the redirect.** Rejected: it needs a registry entry, and a second instance would have to forward the redirect to the running one.
