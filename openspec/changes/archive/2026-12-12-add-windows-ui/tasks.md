# Tasks

## 1. Spike and scaffold

- [x] 1.1 Spike: create `ui/windows/Lightsmith.sln`, `Directory.Build.props`, `Lightsmith.Client` and `Lightsmith.App` (unpackaged, self-contained WinUI 3, assembly `Lightsmith.UI`) with an empty Mica window. Verify that `dotnet build ui/windows/Lightsmith.sln` and `dotnet publish ui/windows/Lightsmith.App -c Release -r win-x64` succeed with only the .NET 10 SDK and Build Tools, and that the published exe opens a window. If no CLI-only route exists, stop and report.
- [x] 1.2 Add `bin/`, `obj/` and publish output ignores for `ui/` to `.gitignore`, and SPDX headers on C# files. Verify that `git status` shows no build output.

## 2. Client library (`Lightsmith.Client`)

- [x] 2.1 Implement framing (u32 LE length, 1 MiB cap) and the JSON-RPC session: request ids, a single reader loop, serialized writes, 5 s request timeout, `LightsmithException {Code, Reason, Hint}`. Verify by calling `daemon.hello` against `lightsmithd run --virtual` on a test instance.
- [x] 2.2 Implement pipe name resolution (`LIGHTSMITH_INSTANCE`) and `PipeTrust.Verify`, mirroring `crates/lightsmith-client/src/trust.rs` and `scm.rs`. Verify manually: passes against a same-user `run` daemon and against the installed LocalSystem service.
- [x] 2.3 Add DTOs for every method and notification in `crates/lightsmith-proto/src/types.rs` (snake_case, unknown members ignored) and the typed methods listed in design D3. Verify with a console smoke run that lists devices, effects, profiles, status and conflicts.
- [x] 2.4 Implement `events.subscribe` and the notification event (unknown notifications ignored), plus `Disconnected`. Verify that a colour change made with the CLI arrives as `state.changed`.
- [ ] (deferred: tests) 2.5 Unit tests for framing, DTO round-trips and the trust-check branches.

## 3. App shell

- [x] 3.1 Implement `ConnectionService` (connect, hello, subscribe, backoff reconnect, UI-thread dispatch) and `LightingStore` (observable devices, state, profiles; applies notifications). Verify that stopping and restarting the dev daemon flips the app between Disconnected and connected.
- [x] 3.2 Implement `MainWindow`: Mica, custom title bar, `NavigationView` (Devices, Effects, Profiles, Status/Settings), frame navigation, system theme. Verify visually in light and dark.
- [x] 3.3 Implement the Disconnected page (install instruction, error code/hint including `untrusted_server`, Retry). Verify with no daemon running.
- [x] 3.4 Add shared styles (card, swatch, status badge), converters and an app icon. Verify visually.

## 4. Pages

- [x] 4.1 Devices page: card grid (kind icon, name, status badge and hint, source text, swatch), empty state with Rescan, navigation to detail. Verify live updates against virtual devices.
- [x] 4.2 Device detail page: zones list with zone selection, `ColorPicker` with the 50 ms latest-wins throttle, brightness slider, hardware mode picker with generated params, effect picker, Off; mutation failures shown in an `InfoBar`. Verify each control against a virtual device.
- [x] 4.3 Reusable `ParamEditor` control generated from `ParamSpec` (bool, number, color, color_list, enum). Verify with every built-in effect.
- [x] 4.4 Effects page: list, `ParamEditor`, selector choice (all / kind / device), Apply. Verify `rainbow-wave` on all virtual devices.
- [x] 4.5 Profiles page: list with active marker, load, save with overwrite confirmation, delete with confirmation; refresh on `profile.changed`. Verify the full cycle.
- [x] 4.6 Status/Settings page: daemon status, warnings, clients, last changes, conflicts, "Start with Windows" toggle (HKCU Run value `Lightsmith` → `"<exe>" --tray`). Verify the conflict list shows OpenRGB when it runs and the toggle adds/removes the value.

## 5. Tray and lifecycle

- [x] 5.1 Single instance with activation redirect, `--tray` start hidden, close-to-tray, Exit. Verify a second launch focuses the first.
- [x] 5.2 Tray icon and menu: Open, profiles (load on click, refreshed on `profile.changed`), Off all, Exit. Verify each item.

## 6. Install, release and docs

- [x] 6.1 Extend `lightsmithd install` to copy `ui\` (when present next to `lightsmithd.exe`) into `%ProgramFiles%\Lightsmith\ui\` and create the all-users Start Menu shortcut; locked UI files under `--force` are a warning. `uninstall` removes both. Verify with `cargo build --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`.
- [x] 6.2 Add .NET setup and `dotnet publish` to `.github/workflows/release.yml`, stage the output under `ui/` in the zip, and update the zip content check and release notes. Verify by reading the workflow (CI is unavailable).
- [x] 6.3 Update `README.md`: the UI, how to launch it, how to build it, dev mode with `LIGHTSMITH_INSTANCE`. Verify the commands as written.
- [ ] (deferred: needs elevation) 6.4 Run `lightsmithd install --force` from a folder with a published `ui\` and check the Start Menu shortcut and uninstall.
