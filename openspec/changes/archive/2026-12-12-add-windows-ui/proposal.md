# Proposal

## Why

Lightsmith is headless: a service, a CLI and an MCP server. The first post-MVP change (docs/PLAN.md §11.3, `openspec/config.yaml`) is a native Windows app so the owner can see devices, pick colours and switch profiles without a terminal.

## What Changes

- **New WinUI 3 app** at `ui/windows/` in C# (.NET 10, Windows App SDK, unpackaged, self-contained), built with `dotnet build` / `dotnet publish` only (no Visual Studio IDE).
- **C# pipe client** speaking the existing protocol directly (PLAN §18b #9, no Rust FFI): u32 little-endian length-prefixed JSON-RPC frames over `\\.\pipe\lightsmith` (or `\\.\pipe\lightsmith-<LIGHTSMITH_INSTANCE>`), `daemon.hello` with kind `ui`, `events.subscribe` for live updates, auto-reconnect.
- **Client trust check** ported from `lightsmith-client`: the pipe server must be LocalSystem (or the running `Lightsmith` service configured as LocalSystem) or the current user; otherwise the app refuses to talk with `permission_denied` / `untrusted_server`.
- **Shell:** Mica backdrop, `NavigationView`, Fluent styling, light and dark themes.
- **Pages:** Devices (cards), Device detail (zones, colour picker, brightness, hardware modes, effects, off), Effects (list, ParamSpec-generated editor, apply to selector), Profiles (list, load, save with overwrite confirm, delete), Status/Settings (`daemon.status`, clients, last changes, conflicts, "Start with Windows"), and a Disconnected page with retry.
- **Tray icon** with quick profile switch, Off-all and Open; closing the window minimizes to tray.
- **Install and release:** `lightsmithd install` copies a `ui\` folder found next to `lightsmithd.exe` into `%ProgramFiles%\Lightsmith\ui\` and creates an all-users Start Menu shortcut; `uninstall` removes both. The release workflow publishes the UI into the zip. README documents it.

### Out of scope

- MSIX packaging, code signing, auto-update, and registering as the Dynamic Lighting ambient controller (later change).
- The canvas editor, live per-LED previews, zone resize UI, and per-LED painting.
- Any new IPC method, notification or wire field. The UI only consumes the existing contract.
- Screen/audio reactive features and any per-user helper service.
- Automated UI tests (owner decision: tests deferred).
- Linux/macOS UIs.

## Capabilities

### New Capabilities
- `windows-ui`: the WinUI 3 app: pipe client and trust check, connection lifecycle, pages, tray behaviour and autostart.
- `windows-ui-distribution`: building and publishing the UI, its place in the release zip, and install/uninstall of the UI files and Start Menu shortcut by `lightsmithd`.

### Modified Capabilities
<!-- None. daemon/release capabilities from mvp-02/05 are extended through the new windows-ui-distribution capability, not modified. -->

## Impact

- **New tree `ui/windows/`:** `Lightsmith.Client` (class library) and `Lightsmith.App` (WinUI 3). NuGet: `Microsoft.WindowsAppSDK`, `CommunityToolkit.Mvvm`, `H.NotifyIcon.WinUI` (all MIT, GPL-compatible).
- **`lightsmithd`:** install/uninstall copy the optional `ui\` folder and manage one Start Menu `.lnk`.
- **`.github/workflows/release.yml`:** adds .NET setup, `dotnet publish`, and a `ui/` folder in the zip.
- **`README.md`, `.gitignore`:** UI section, `bin/`/`obj/` ignores.
- **Registry:** the UI writes only its own `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Lightsmith` value, and only when the user toggles "Start with Windows".
