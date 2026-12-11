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

### D7. Install integration in `lightsmithd`
`install` copies `<exe dir>\ui\` recursively to `<install dir>\ui\` after the binaries (failure to replace locked UI files is a warning, not a failure, so a running UI cannot block a service upgrade) and creates the `.lnk` through the `IShellLinkW`/`IPersistFile` COM interfaces from the `windows` crate already in the dependency tree. `uninstall` deletes the shortcut and the folder (it is inside the install dir that uninstall already removes). Registered next to the existing install steps in `crates/lightsmithd/src/install.rs`; rollback removes what was added.
*Alternative:* shell out to PowerShell for the shortcut. Rejected: slower and fragile under LocalSystem/constrained environments.

## Risks / Trade-offs

- **WinUI 3 without the IDE** → spike first (task 1.1); known-good hand-written csproj.
- **Self-contained publish is large (~150 MB+ unzipped)** → accepted for now; trimming is a later optimisation.
- **Trust check P/Invoke mistakes** would lock users out or weaken the check → port branch for branch from `trust.rs`; verify manually against both the service and a `run` daemon.
- **No tests** (owner decision) → manual check against `lightsmithd run --virtual` with `LIGHTSMITH_INSTANCE`.
- **Event queue overflow disconnects slow subscribers** (PLAN §18b #15) → the reader loop never blocks on the UI thread; reconnect covers the rest.
