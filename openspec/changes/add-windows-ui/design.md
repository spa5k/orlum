# Design

## Context

The service speaks length-prefixed JSON-RPC over a named pipe (`openspec/config.yaml` "IPC"; wire types in `crates/lightsmith-proto/src/types.rs`; framing in `frame.rs`; trust check in `crates/lightsmith-client/src/trust.rs` and `scm.rs`). docs/PLAN.md §11.3 sketches the UI; §18b #9 drops UniFFI, so the C# app implements the protocol itself. The dev machine has the .NET 10 SDK and VS 2026 Build Tools but no Visual Studio IDE and no WinUI templates.

## Goals / Non-Goals

**Goals:** a good-looking, working control app shipped fast; no new IPC; CLI-only build.

**Non-Goals:** MSIX, signing, canvas editor, LED previews, tests, pixel-perfect polish.

## Decisions

### D1. Two projects under `ui/windows/`
```
ui/windows/
  Lightsmith.sln
  Directory.Build.props         (net10.0-windows10.0.19041.0, nullable, win-x64)
  Lightsmith.Client/            class library, no UI dependency
  Lightsmith.App/               WinUI 3 app, assembly name Lightsmith.UI
    Services/  ViewModels/  Views/  Controls/  Converters/  Assets/
```
`Lightsmith.Client` stays UI-free so it can be reused (a tray-only helper, tests later). C# files carry the SPDX header like Rust files.

### D2. Unpackaged, self-contained WinUI 3 built by `dotnet`
`WindowsPackageType=None`, `WindowsAppSDKSelfContained=true`, `SelfContained=true`, `RuntimeIdentifier=win-x64`, `UseWinUI=true`, hand-written csproj (no templates needed; the XAML compiler ships in the `Microsoft.WindowsAppSDK` NuGet package). Task 1.1 is a spike proving `dotnet build` and `dotnet publish` work with the installed tools before anything else is written.
*Alternatives:* MSIX (needs signing, later); framework-dependent (needs runtime installers). If the spike cannot find any CLI route, stop and report before choosing another framework.

### D3. Client API (the contract between the client library and the pages)
`Lightsmith.Client` exposes:
- `LightsmithClient` — one connection: `ConnectAsync`, typed async methods one per IPC method (`GetStatusAsync`, `ListDevicesAsync`, `GetDeviceAsync`, `RescanAsync`, `GetStateAsync`, `SetColorAsync`, `SetModeAsync`, `SetEffectAsync`, `OffAsync`, `ListEffectsAsync`, `ListProfilesAsync`, `LoadProfileAsync`, `SaveProfileAsync`, `DeleteProfileAsync`, `GetConflictsAsync`), an `event` for notifications, and `Disconnected`.
- DTO records mirroring `types.rs` with `System.Text.Json` snake_case, unknown members ignored, and `JsonElement` for open-ended values (`Source`, params).
- `LightsmithException` with `Code`, `Reason`, `Hint` from `error.data`.
- A single reader loop demultiplexes responses (by id) and notifications; writes are serialized; requests time out after 5 s like the Rust client.
- `PipeTrust.Verify(SafePipeHandle, instance)` via P/Invoke (`GetNamedPipeServerProcessId`, `OpenProcess`, `OpenProcessToken`, `GetTokenInformation`, `IsWellKnownSid`, `EqualSid`, and SCM queries for the fallback), mirroring `trust.rs` branch for branch.

In the app, `ConnectionService` (singleton) owns the client, reconnects with backoff (1 s → 10 s), raises `Connected`/`Disconnected`, and marshals notifications to the UI thread. `LightingStore` (singleton) holds observable devices + state, applies notifications, and is what pages bind to.
*Alternative:* one connection per page. Rejected: duplicate subscriptions and state.

### D4. MVVM with CommunityToolkit.Mvvm, no DI container
Services are static singletons on `App`. Pages get a view model each. Keeps the code small.

### D5. Live colour: latest-wins throttle
Colour picker changes go through a 50 ms throttle that always sends the last value and never queues more than one pending call per target, so dragging cannot flood the pipe or lag behind.

### D6. Tray and lifecycle
`H.NotifyIcon.WinUI` for the tray. Closing the window cancels the close and hides it. Single instance via `AppInstance.FindOrRegisterForKey` with redirection of activation. `--tray` starts hidden (used by the Run value).
*Alternative:* raw `Shell_NotifyIcon` P/Invoke: fallback only if the package fails on .NET 10.

*As built (tasks 5.1–5.2):* `H.NotifyIcon.WinUI` 2.4.1 (latest stable) restores and builds against Windows App SDK 2.7.2, but its WinUI layer is compiled against WinAppSDK 1.6 and its context menu is a XAML flyout (or a flyout converted to a native menu) that is awkward to rebuild per open. The app therefore references only the core package `H.NotifyIcon` 2.4.1 (MIT; no WinAppSDK dependency): its `TrayIcon` owns the `Shell_NotifyIconW` registration, the hidden message window and re-adding the icon after an Explorer restart. The tray GUID is derived from the exe path and `LIGHTSMITH_INSTANCE` (Windows binds a notification-icon GUID to one exe path). The menu (`Services/TrayService.cs`) is a native Win32 popup (`CreatePopupMenu`/`TrackPopupMenuEx` with `TPM_RETURNCMD`) built fresh on every right click from `App.Store.Profiles`/`ActiveProfile` and `App.Connection.IsConnected`: Open Lightsmith (default item), Profiles ▸ (active one checked; "No profiles"/"Not connected" placeholder when empty), Turn all off, separator, Exit. Profile and off items are grayed while disconnected; failed calls show a balloon notification. Left click/double click opens the window; the tooltip is "Lightsmith" plus " (disconnected)". Lifecycle lives in a custom `Program.Main` (`DISABLE_XAML_GENERATED_MAIN`): the single-instance key is `Lightsmith.UI[.<LIGHTSMITH_INSTANCE>]`; a second launch calls `AllowSetForegroundWindow` for the first process, redirects its activation and exits; the first instance shows and foregrounds its window unless the redirected command line has `--tray`. A hidden `--exit` argument makes the running instance quit (no-op when none runs) for scripts and installers. If the tray icon cannot be created, closing the window quits the app.

### D7. Install integration in `lightsmithd`
`install` copies `<exe dir>\ui\` recursively to `<install dir>\ui\` after the binaries (failure to replace locked UI files is a warning, not a failure, so a running UI cannot block a service upgrade) and creates the `.lnk` through the `IShellLinkW`/`IPersistFile` COM interfaces from the `windows` crate already in the dependency tree. `uninstall` deletes the shortcut and the folder (it is inside the install dir that uninstall already removes). Registered next to the existing install steps in `crates/lightsmithd/src/install.rs`; rollback removes what was added.
*Alternative:* shell out to PowerShell for the shortcut. Rejected: slower and fragile under LocalSystem/constrained environments.

## Risks / Trade-offs

- **WinUI 3 without the IDE** → spike first (task 1.1); known-good hand-written csproj.
- **Self-contained publish is large (~150 MB+ unzipped)** → accepted for now; trimming is a later optimisation.
- **Trust check P/Invoke mistakes** would lock users out or weaken the check → port branch for branch from `trust.rs`; verify manually against both the service and a `run` daemon.
- **No tests** (owner decision) → manual check against `lightsmithd run --virtual` with `LIGHTSMITH_INSTANCE`.
- **Event queue overflow disconnects slow subscribers** (PLAN §18b #15) → the reader loop never blocks on the UI thread; reconnect covers the rest.

## Implementation notes (tasks 1–3)

- **D2 spike result.** CLI-only works with no templates or workarounds: `Microsoft.WindowsAppSDK` 2.7.2 ships the XAML compiler and PRI tasks; `EnableMsixTooling=true` is set for the PRI generation of an unpackaged app. Other packages: `CommunityToolkit.Mvvm` 8.4.2 (partial-property `[ObservableProperty]`). `dotnet build ui/windows/Lightsmith.sln` and `dotnet publish ui/windows/Lightsmith.App -c Release -r win-x64` produce `ui/windows/Lightsmith.App/bin/Release/net10.0-windows10.0.19041.0/win-x64/publish/` (524 files, ~233 MB untrimmed, entry `Lightsmith.UI.exe`).
- **D3 client API as built.** Connecting opens the pipe with `CreateFileW` (`SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`, overlapped) to map Win32 errors exactly like `pipe.rs` (missing → `daemon_unavailable` with the SCM-based hint, busy → retry 2 s then `daemon_unavailable/busy`, access denied → `permission_denied`), then runs `PipeTrust.Verify` before wrapping the handle in a `NamedPipeClientStream`. `ConnectAsync` performs `daemon.hello`; `SubscribeAsync` is a separate call (the app's `ConnectionService` attaches the handler first). List-only results are unwrapped (`ListDevicesAsync` → `IReadOnlyList<DeviceSummary>`, `GetDeviceAsync` → `DeviceDetail`, `ListEffectsAsync`, `ListProfilesAsync`); `Source` is typed (`OffSource`, `StaticSource`, `HardwareModeSource`, `EffectSource`, `ExternalSource`, `UnknownSource`) via a custom converter rather than `JsonElement`; effect params stay `JsonElement`. Enums (`DeviceStatus`, `Outcome`, `ProfileAction`) use a tolerant converter mapping unknown values to a fallback.
- **D3 shell.** While disconnected `MainWindow` collapses the `NavigationView` and shows `DisconnectedPage` in its place, so the frame and back stack survive and reconnecting returns to the previous page. Window-close policy lives only in `App.OnMainWindowClosing` (task 5.1 hooks close-to-tray there).
