# Lightsmith — Project Plan

Lightsmith is an open-source (GPL-2.0-or-later), Rust-based RGB lighting controller.
It has one shared core, a privileged background daemon that owns the hardware, and
**native** UIs per OS that are thin clients of that daemon.

Status: **planning**. Primary dev platform: Windows 11.

---

## 1. Goals and non-goals

### Goals
- **Our own stack end to end.** Our daemon, our protocol, our clients (CLI + native UIs).
  Nothing in the core depends on OpenRGB being installed.
- **Interoperable.** As a secondary feature, the daemon can *also* expose an
  OpenRGB-SDK-compatible server so existing tools (Artemis, Home Assistant
  integration, etc.) can drive our devices. It can optionally *consume* devices from
  an OpenRGB server too.
- **Native UIs**: WinUI 3 (Windows), SwiftUI (macOS), GTK4/libadwaita (Linux).
- **Agent-controllable.** AI agents and scripts can drive everything a human can
  (except privileged settings) through a JSON CLI contract and an MCP server (§11.6).
- **Fast and light.** Low idle CPU and no polling storms. Per-device frame pacing.
- **Safe by default.** Never write to SMBus addresses we haven't positively identified.

### Non-goals (for now)
- Matching OpenRGB's device count. We grow drivers deliberately, test-first.
- Firmware flashing, fan or pump control, or sensor monitoring.
- 32-bit Windows (PawnIO doesn't support it anyway).

---

## 2. Architecture

```
┌─────────────────────────── lightsmithd (daemon / OS service) ──────────────────────────┐
│                                                                                        │
│  ┌──────────────┐   ┌─────────────────┐   ┌──────────────┐   ┌───────────────────────┐ │
│  │ Bus backends │──▶│ Device registry │◀──│ Effect engine│◀──│ Profile store (TOML)  │ │
│  │ HID/USB/SMBus│   │ + per-device    │   │ (spatial     │   └───────────────────────┘ │
│  │ /Net/OpenRGB │   │   worker threads│   │  canvas)     │                             │
│  └──────────────┘   └────────▲────────┘   └──────────────┘                             │
│                              │                                                         │
│                     ┌────────┴──────────┐         ┌───────────────────────────┐        │
│                     │  IPC server       │         │ OpenRGB SDK server :6742  │ (opt)  │
│                     │ (Lightsmith proto)│         │ (compat for 3rd parties)  │        │
│                     └────────▲──────────┘         └───────────────────────────┘        │
└──────────────────────────────┼─────────────────────────────────────────────────────────┘
          named pipe \\.\pipe\lightsmith  /  unix socket /run/lightsmith.sock
                               │
                 ┌─────────────┴─────────────────┐
                 │ lightsmith-client (Rust lib)  │──── UniFFI ────┬──────────────┐
                 └─────────────┬─────────────────┘                │              │
              ┌──────────┴──────────┐           WinUI 3 (C#)    SwiftUI     GTK4 (Rust, direct)
        lightsmith (CLI)    lightsmith mcp ◀── AI agents (Claude Code, Claude Desktop, any MCP client)
```

`lightsmith-engine` holds the registry, device workers and effect engine as a
library. `lightsmithd` wraps it in a service, and `lightsmith --standalone` embeds it
directly without a daemon.

**Why a daemon:**
1. Privileged hardware access (PawnIO on Windows, `/dev/i2c-*` on Linux) stays in
   one service, and UIs run unprivileged.
2. Effects keep running when the UI is closed, at login, and before login.
3. Exactly one owner per device, so clients never fight over it.
4. A protocol boundary lets us write UIs in any language.

---

## 3. Repository layout (Cargo workspace + native UI folders)

```
Lightsmith/
├─ Cargo.toml                 # workspace
├─ LICENSE                    # GPL-2.0-or-later
├─ crates/
│  ├─ lightsmith-core/           # device model, color types, layout/canvas, effect trait, errors
│  ├─ lightsmith-drivers/        # bus backends + device drivers (feature-gated per bus)
│  │  └─ src/{hid,usb,smbus,net,virtual}/...
│  ├─ lightsmith-effects/        # built-in effects (static, breathing, wave, rainbow, ...)
│  ├─ lightsmith-proto/          # IPC message types + framing + version handshake
│  ├─ lightsmith-openrgb/        # OpenRGB SDK protocol: server (compat) + client (import)
│  ├─ lightsmith-engine/         # registry, per-device workers, effect host, profiles (embeddable)
│  ├─ lightsmithd/               # daemon binary: service/console modes, IPC server around the engine
│  ├─ lightsmith-client/         # async client lib; UniFFI exports for Swift/C#
│  ├─ lightsmith-mcp/            # MCP server for AI agents (exposed as `lightsmith mcp`)
│  └─ lightsmith-cli/            # `lightsmith` CLI (daemon client, or --standalone embedding the engine)
├─ ui/
│  ├─ windows/                # WinUI 3, C#, .NET 10, Windows App SDK
│  ├─ gtk/                    # gtk4-rs + libadwaita
│  └─ macos/                  # SwiftUI Xcode project
├─ packaging/
│  ├─ windows/                # WiX/MSI (+ later MSIX), service registration, PawnIO
│  ├─ linux/                  # udev rules, systemd unit, flatpak/deb
│  └─ macos/                  # launchd plist, app bundle
├─ docs/                      # this plan, protocol spec, driver-writing guide
└─ tools/                     # capture/replay helpers, device probing scripts
```

---

## 4. Core domain model (`lightsmith-core`)

```rust
pub struct Rgb { pub r: u8, pub g: u8, pub b: u8 }

pub struct DeviceId(String);          // stable: "<bus>:<vid>:<pid>:<serial|path-hash>"

pub enum DeviceKind { Motherboard, Dram, Gpu, Keyboard, Mouse, Mousepad, Headset,
                      Cooler, FanHub, LedStrip, Light, Speaker, Other }

pub struct DeviceInfo {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub vendor: String,
    pub name: String,
    pub location: String,             // "HID: \\?\hid#vid_..." / "I2C: bus 0 addr 0x71"
    pub serial: Option<String>,
    pub zones: Vec<Zone>,
    pub modes: Vec<ModeInfo>,         // hardware modes; index 0 is always Direct if supported
    pub caps: Caps,                   // direct, per-LED, brightness, resizable zones, save-to-flash...
    pub min_frame_interval: Duration, // pacing hint from the driver
}

pub struct Zone {
    pub name: String,
    pub shape: ZoneShape,             // Single | Linear | Matrix { w, h, map: Vec<Option<u32>> }
    pub leds: Vec<Led>,               // Led { name, local_pos: (f32, f32) }
    pub resizable: Option<RangeInclusive<u32>>, // ARGB headers with a user-set length
}

pub struct ModeInfo {                 // hardware effects (keep running with the daemon stopped)
    pub name: String,
    pub params: ModeParams,           // speed range, brightness range, color slots, direction...
}
```

- **Direct mode vs hardware modes.** In Direct mode the daemon streams frames.
  Hardware modes are fire-and-forget and survive daemon exit.
- **Spatial canvas.** The user places each device on a 2D canvas in the UI, and
  each LED gets a global position. Effects are functions of (position, time), so a
  wave flows across the keyboard, the RAM and the fans together.

---

## 5. Driver architecture (`lightsmith-drivers`)

```rust
/// One per bus type. Enumerates candidates and hands them to detectors.
pub trait Bus { fn scan(&self) -> Vec<Candidate>; }

/// One per supported controller family. Pure, cheap match, then an optional probe.
pub trait Detector: Sync {
    fn name(&self) -> &'static str;
    fn matches(&self, c: &Candidate) -> bool;          // VID/PID/usage page, SMBus addr...
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>>;
}

/// A live device. Called only from its own worker thread.
pub trait Device: Send {
    fn info(&self) -> &DeviceInfo;
    fn set_mode(&mut self, mode: usize, p: &ModeSettings) -> Result<()>;
    fn write_frame(&mut self, colors: &[Rgb]) -> Result<()>;   // Direct mode
    fn resize_zone(&mut self, zone: usize, len: u32) -> Result<()> { Err(Unsupported) }
    fn save_to_flash(&mut self) -> Result<()> { Err(Unsupported) }
    fn close(&mut self) {}
}
```

- **Registration.** Detectors are listed in one `static DETECTORS: &[&dyn Detector]`
  table per bus. It's explicit and greppable, with no linker magic.
- **One worker thread per device.** Each worker holds a *latest-frame-wins* slot
  (no queue) and writes at most every `min_frame_interval`. A slow device can't
  stall the others, and we never build a backlog.
- **Hotplug.** On Windows we use `CM_Register_Notification` for HID interface
  arrival and removal. On Linux it's a udev monitor, on macOS IOHIDManager callbacks.
  A rescan is debounced to about 500 ms.
- **Bus backends:**
  | Bus | Crate / API | Windows | Linux | macOS |
  |---|---|---|---|---|
  | HID | `hidapi` (`windows-native` / `linux-native` backends) | ✅ | ✅ (hidraw + udev rule) | ✅ |
  | Raw USB | `nusb` | ✅ (WinUSB devices only) | ✅ | ✅ |
  | SMBus/I²C | PawnIO (`PawnIOLib.dll`) | ✅ admin/service | `/dev/i2c-*` (`i2cdev`) | ❌ |
  | Network | `tokio` UDP/TCP/HTTP | ✅ | ✅ | ✅ |
  | OpenRGB import | `lightsmith-openrgb` client | ✅ | ✅ | ✅ |
- **The first universal drivers, before vendor-specific ones:**
  1. `virtual`: fake devices (strip, 104-key keyboard, 4×DIMM). Used for dev and CI
     without hardware.
  2. `hid::lamparray`: the HID LampArray standard (usage page 0x59). It covers every
     Dynamic-Lighting-compatible device at once.
  3. `net::wled` (JSON API + DDP realtime) and `net::e131`.
- **Porting from OpenRGB.** We're GPL-compatible, so we can port controllers from
  `OpenRGB/Controllers/*`. Every ported file keeps an attribution header naming its
  OpenRGB origin.
- **Driver tests.** Drivers write through a `Transport` trait, so tests can record
  the exact bytes and compare them to golden captures (`tools/capture` records real
  USB traffic with USBPcap/Wireshark).

### SMBus safety rules
- Only probe controllers and addresses on an explicit allowlist per detector.
- Read-only identification first (e.g. ENE chip-ID registers). Write only after
  the ID matches.
- Disabled by default in the UI ("Enable motherboard/RAM lighting"), with a warning.
- Do RAM SPD-adjacent addresses last, and only with known-good chip IDs.

---

## 6. Effects engine (`lightsmith-effects`)

```rust
pub trait Effect: Send {
    fn params(&self) -> &[ParamSpec];                 // UI auto-generates controls from this
    fn set_param(&mut self, key: &str, v: ParamValue);
    fn render(&mut self, t: Duration, leds: &[LedPos], out: &mut [Rgb]);
}
```
- The engine ticks at 60 Hz by default (configurable). It renders once per tick
  across the global canvas, slices the result per device and hands each slice to
  that device's latest-frame slot.
- Layers with blend modes (normal, add, multiply) and per-device or per-zone masks.
- Built-in effects: Static, Breathing, Spectrum cycle, Rainbow wave, Gradient,
  Reactive (keypress, later), Audio visualizer (later, via `cpal`), Screen ambient
  (later).
- **Idle optimization.** A static effect renders once and then sleeps, so the
  CPU cost is zero.
- **Later:** user effects via WASM (`wasmtime`) as a sandboxed plugin ABI.

---

## 7. Profiles and config

- Config dir: `%ProgramData%\Lightsmith\` (service), `/etc/lightsmith` and `/var/lib/lightsmith` (Linux),
  `/Library/Application Support/Lightsmith` (macOS).
- `config.toml` holds daemon settings: enabled buses, SMBus opt-in, OpenRGB compat
  on/off and port, frame rate.
- `profiles/<name>.toml` holds the canvas layout, zone sizes, per-device mode or
  effect stack, and parameters.
- `devices.toml` holds user overrides: names, zone lengths, canvas placement, and a
  disabled flag.
- Profiles can switch on a schedule, on app or game launch, or on lock/unlock (later).

---

## 8. Lightsmith IPC protocol (`lightsmith-proto`)

- **Transport:** a named pipe `\\.\pipe\lightsmith` (Windows) or unix socket
  `/run/lightsmith.sock` (Linux/macOS), via the `interprocess` crate. Local only.
- **Framing:** `u32 LE length` + a CBOR payload (`ciborium`). CBOR is binary and
  compact, and it can add fields without breaking old clients.
- **Handshake:** the client sends `Hello { proto_version, client_name }`. The
  server replies `Welcome { proto_version, daemon_version, caps }`. On a version
  mismatch the server negotiates the older version, or refuses with a clear error.
- **Messages:**
  - Request/Response, correlated by `id: u32`:
    - `ListDevices`, `GetDevice(id)`
    - `SetMode`, `SetColors` (static per-LED), `ResizeZone`, `RenameDevice`
    - `ListEffects`, `ApplyEffect(target, effect, params)`, `SetEffectParam`
    - `ListProfiles`, `LoadProfile`, `SaveProfile`, `DeleteProfile`
    - `GetConfig`, `SetConfig`, `Rescan`
  - **Events** (server push, after `Subscribe(topics)`): `DeviceAdded`,
    `DeviceRemoved`, `DeviceChanged`, `ProfileChanged`, and
    `FramePreview(device, colors)`. Previews are throttled to about 15 fps and sent
    only when a UI asks for live LED preview.
- **Security:** the pipe/socket ACL allows local interactive users. Changing config
  (SMBus opt-in, compat server) needs the client to be in Administrators / the
  `lightsmith` group.
- The spec lives in `docs/protocol.md`. The Rust types are the source of truth, and
  the doc gets generated or checked against them.

---

## 9. OpenRGB interoperability (`lightsmith-openrgb`)

- **Compat server (opt-in):** a TCP listener on `127.0.0.1:6742` that implements the
  OpenRGB SDK protocol (`ORGB` header, protocol versions 4–5):
  - controller count/data
  - `UpdateLEDs`, `UpdateZoneLEDs`, `UpdateMode`, `ResizeZone`
  - `SetClientName`
  - the profile packets

  It maps our `DeviceInfo` to OpenRGB `RGBController` data. Third-party apps then
  see Lightsmith devices. When an external client is streaming, our engine yields that
  device to it ("external control" state shown in the UI).
- **Import client (opt-in):** connects to a running OpenRGB server and exposes its
  devices as a `Bus`. This gives us immediate coverage of hardware we don't support
  yet.
- **Conformance tests:** run the `openrgb2` Rust client and `openrgb-python` against
  our server in CI.

---

## 10. Daemon (`lightsmithd`)

- **Modes:**
  - `lightsmithd run`: foreground console, for dev.
  - `lightsmithd service`: launched by the SCM, via the `windows-service` crate.
  - `install` / `uninstall` subcommands.
- **Linux:** a systemd unit. **macOS:** a launchd daemon plist.
- **Logging:** `tracing` with a rolling file in the config dir, plus the Windows
  Event Log for errors.
- **Startup:**
  1. Load config.
  2. Scan buses.
  3. Open devices.
  4. Restore the last profile.
  5. Start IPC (and the compat server if enabled).
- **Shutdown:** apply each device's "on exit" behavior (keep, hardware mode, or off).
- **Sleep/resume:** handle power events (`RegisterPowerSettingNotification`).
  Reapply state on resume, since many devices lose it.

---

## 11. Clients

### 11.1 CLI (`lightsmith`), the first client and our main test tool
```
lightsmith devices                         # list
lightsmith info <device>                   # zones, modes, caps
lightsmith color <device|all> ff0080       # static color (also: "red", "warm white", hsl(...))
lightsmith mode <device> "Rainbow" --speed 50
lightsmith effect apply rainbow-wave --all
lightsmith profile load gaming
lightsmith watch                           # stream events
lightsmith --json devices                  # machine-readable output (see §11.6)
lightsmith --standalone color all red      # no daemon (see below)
```

**Standalone mode (`--standalone`).** The CLI embeds `lightsmith-engine` (the same
registry, drivers and effects the daemon uses) and talks to hardware directly. It's
for quick scripts, debugging drivers, and machines where the service isn't installed.
- If the daemon is running (its pipe/socket exists), standalone mode refuses and
  says so, because two processes must never write to the same device. `--force`
  is deliberately not offered.
- Static colors and hardware modes persist after exit. Software effects only run
  while the command runs (`lightsmith --standalone effect run rainbow-wave` blocks
  until Ctrl+C).
- SMBus devices need an elevated shell on Windows, or `/dev/i2c-*` access on Linux.
  Without that they're skipped with a notice, never with an error.

### 11.2 `lightsmith-client` + UniFFI
- An async Rust client (tokio) with a high-level API and an event stream.
- UniFFI exports: `Client`, `DeviceInfo`, `Effect`, plus a callback interface for
  events.
- Bindings:
  - Swift: `uniffi-bindgen`
  - C#: `uniffi-bindgen-cs` (NordSecurity)
  - GTK: uses the crate directly

### 11.3 Windows UI (`ui/windows`), WinUI 3 / C# / .NET 10
- Windows App SDK, **unpackaged first** (simpler dev loop). MSIX comes later.
- MVVM with CommunityToolkit.Mvvm. `lightsmith_client.dll` (Rust cdylib) plus the
  generated C# bindings.
- **Pages:**
  - **Devices.** A grid of device cards with a live LED preview.
  - **Device detail.** Zone visualizer (matrix/linear), mode picker,
    `ColorPicker`, and zone resize.
  - **Canvas.** Drag devices into a spatial layout.
  - **Effects.** Effect library and a parameter panel generated from `ParamSpec`.
  - **Profiles.**
  - **Settings.** Buses, SMBus opt-in, OpenRGB compat, startup.
- A tray icon (H.NotifyIcon) for quick profile switching. Closing the window keeps
  only the tray app, and the daemon keeps running regardless.
- To validate early: building WinUI 3 with `dotnet build` plus the Build Tools
  only, without the full VS IDE.

### 11.4 Linux UI (`ui/gtk`): gtk4-rs + libadwaita, the same pages, links `lightsmith-client` directly.
### 11.5 macOS UI (`ui/macos`): SwiftUI and a menu-bar extra, with a UniFFI Swift package (XCFramework).

### 11.6 Agent control (AI agents are first-class clients)

An AI agent (Claude Code, Claude Desktop, any MCP client, or a plain script) should be
able to discover devices, understand their physical layout, and change lighting as
reliably as a human using the UI. There are three layers, from simplest to richest.

**Layer 1: a machine-friendly CLI.** This is the contract everything else builds on.
- `--json` on every command. Output is a stable, versioned envelope:
  `{"schema":"lightsmith.v1","ok":true,"data":...}`. Errors go to stderr as
  `{"ok":false,"error":{"code":"device_not_found","message":"...","hint":"..."}}`.
- Documented exit codes (0 ok, 2 usage, 3 not found, 4 daemon unavailable,
  5 permission, 6 device I/O). There are never interactive prompts, and `--yes` /
  `--dry-run` exist where they matter.
- `lightsmith schema [command]` prints JSON Schemas for inputs and outputs, so agents
  can introspect them instead of guessing.
- Forgiving inputs, strict outputs:
  - Colors accept `#ff0080`, `ff0080`, `rgb(...)`, `hsl(...)`, CSS names and
    `"warm white"` / Kelvin.
  - Targets accept **selectors**: `all`, a device id, `kind:keyboard`,
    `name:"*Trident*"`, `zone:<device>/<zone>`.

**Layer 2: an MCP server, `lightsmith mcp`.** A subcommand of the CLI, on stdio,
built with `rmcp` (the official Rust MCP SDK).
- Setup is one line: `claude mcp add lightsmith -- lightsmith mcp`. It works against
  the daemon, or with `--standalone`.
- **Tools.** Each has JSON-Schema inputs and annotations. `readOnlyHint` is set on
  queries, and `destructiveHint` on overwrite/delete.

  | Tool | Purpose |
  |---|---|
  | `list_devices` | Devices with kind, zones, LED counts, caps |
  | `describe_layout` | Global canvas positions per LED/zone, so an agent can do "left half red" or "top row of keyboard blue" |
  | `get_state` | Current color/mode/effect per device (snapshot) |
  | `set_color` | selector + color (+ optional brightness) |
  | `set_leds` | Per-LED colors for one zone (bounded array) |
  | `set_mode` | Hardware mode + params |
  | `list_effects` / `apply_effect` / `set_effect_param` | Software effects, params described by `ParamSpec` |
  | `list_profiles` / `load_profile` / `save_profile` / `delete_profile` | Profiles |
  | `undo` | Revert the last agent change (see below) |
  | `rescan` | Re-detect devices |
- **Resources:** `lightsmith://devices`, `lightsmith://devices/{id}`,
  `lightsmith://profiles/{name}`, `lightsmith://effects`. Change notifications come
  from daemon events.
- **Prompts** (optional): e.g. `theme_from_description` ("cozy sunset",
  "match my wallpaper colors").
- **Later:** a streamable-HTTP transport on `127.0.0.1` with a bearer token, for
  agents running outside the user session.

**Layer 3: docs for agents.**
- `AGENTS.md` at the repo root (build, test, layout and conventions for coding agents
  working *on* Lightsmith).
- `docs/agents.md` (how agents *use* Lightsmith: CLI JSON contract, MCP setup,
  selector grammar, examples).
- An installable Claude Code skill that wraps the CLI (`packaging/agent-skill/`).

**Safety and policy for agents:**
- Agents are always unprivileged clients. Over IPC they can't enable SMBus, start the
  OpenRGB compat server, change buses or install services. Those stay human-only:
  UI, or elevated CLI with a `--yes`.
- The daemon tags each change with its client (`ui`, `cli`, `mcp:<client-name>`) and
  keeps a short **undo stack** (a state snapshot before each change). The UI shows
  "Changed by Claude · Undo".
- **Rate limits:**
  - `set_leds` streaming from MCP is capped at about 30 fps per device.
  - Bulk operations are bounded.
  - A runaway agent loop can't saturate USB.
- `config.toml` has an `[agents]` section:
  - `enabled = true`
  - an optional device allow/deny list
  - optional `max_brightness`
  - `allow_profile_delete = false` by default

---

## 12. Windows-specific concerns

| Concern | Plan |
|---|---|
| SMBus access | **PawnIO**, which is what OpenRGB uses. WinRing0 is now quarantined by Defender. The installer installs or detects the PawnIO driver, and we load its signed modules (`SmbusI801`, `SmbusPIIX4`, `LpcIO`...) through `PawnIOLib`. We wrap it in a small `pawnio-sys`/`pawnio` crate (could be its own published crate). |
| Dynamic Lighting conflicts | Windows 11 grabs HID LampArray devices. Detect whether "Use Dynamic Lighting on my devices" is on, and guide the user to turn it off or set Lightsmith as the background controller. Optional later: register as an ambient lighting app (needs MSIX + `com.microsoft.windows.lighting` AppExtension). |
| Vendor software conflicts | Detect running iCUE, Armoury Crate, SignalRGB, OpenRGB, etc., and warn in the UI. Two apps writing the same SMBus device can corrupt it. |
| Privileges | The service runs as LocalSystem, and the UI and CLI are unprivileged. |
| Install | WiX MSI (`cargo-wix`). It installs the service, PawnIO (optional), the UI and the CLI on PATH. Code signing comes later (cheap option: SignPath for OSS). |

---

## 13. Linux and macOS concerns (later phases)
- **Linux:**
  - `60-lightsmith.rules` udev rules, giving the `lightsmith` group or `uaccess` access to
    hidraw/usb nodes of supported VID/PIDs.
  - `i2c-dev`, plus `i2c-piix4`/`i2c-i801` module loading. Document
    `acpi_enforce_resources=lax` for some boards.
  - Packages: Flatpak for the UI, and deb/rpm/AUR for the daemon.
- **macOS:**
  - HID + USB + network only. No SMBus.
  - IOHIDManager needs the "Input Monitoring" permission for some keyboards.
  - Notarization.

---

## 14. Quality and tooling
- **CI (GitHub Actions)** runs a matrix of windows-latest, ubuntu-latest and
  macos-latest:
  - `cargo fmt --check`, `clippy -D warnings` and `cargo test`
  - a `cargo deny` license check. Source is GPL-2.0-or-later. Distributed binaries
    are effectively **GPL-3.0-or-later**, because some deps are Apache-2.0
    (e.g. `rmcp`).
    - Allowed: MIT, BSD, ISC, Zlib, Apache-2.0, MPL-2.0, GPL-*-or-later.
    - Denied: GPL-2.0-only, LGPL-2.1-only.
    - Every file ported from OpenRGB must carry an `SPDX-License-Identifier:
      GPL-2.0-or-later` header upstream. Files without that tag are not ported.

  Windows CI also builds the WinUI app.
- **GitHub** (`spa5k/lightsmith`):
  - Branch protection on `main`, with PRs requiring green CI.
  - Issue templates: bug, device request (asks for VID/PID + `lightsmith --json
    devices` output + USB capture), driver contribution.
  - Releases via `cargo-dist` for CLI/daemon archives and installers. The MSI and
    WinUI app are attached to the same release.
  - Dependabot for Cargo + NuGet + Actions.
- **Tests:**
  - Unit tests for model, effects and protocol round-trips.
  - Golden-packet tests per driver.
  - Integration tests that spin up `lightsmithd` with only `virtual` devices and drive
    it through the client and CLI.
  - OpenRGB compat conformance tests.
- **Benchmarks** (`criterion`) for the effect render path and frame fan-out.
  Target: < 1% CPU at 60 fps with ~500 LEDs.
- **Docs:** `docs/protocol.md`, `docs/writing-a-driver.md`, `docs/supported-devices.md`
  (generated from the detector table).

---

## 15. Phased roadmap

Each phase ends with something runnable.

| Phase | Deliverable | Key work |
|---|---|---|
| **P0 Foundation** | Workspace builds, CI green on GitHub | Workspace + crates skeleton, LICENSE, `AGENTS.md`, `lightsmith-core` model, `virtual` driver, tracing, GitHub Actions CI, cargo-deny |
| **P1 Engine + daemon + protocol + CLI** | `lightsmithd run` plus `lightsmith devices` / `color`, and the same via `--standalone`, all against virtual devices | `lightsmith-engine` (registry + worker threads), `lightsmith-proto` framing + handshake, IPC server (named pipe), `lightsmith-client`, `lightsmith-cli` with `--json` envelope, exit codes, selectors, color parsing, standalone mode + daemon-running guard, integration tests |
| **P2 First real hardware** | Your real devices light up from the CLI | HID bus + hotplug, HID LampArray generic driver, 1–3 vendor drivers for hardware you own (ported from OpenRGB), WLED/DDP, golden tests |
| **P3 Effects + profiles** | Rainbow wave across all devices, and profiles persist | Effect engine, canvas, built-in effects, profile store, on-exit behavior, sleep/resume |
| **P4 Agent interface** | `claude mcp add lightsmith -- lightsmith mcp`, then "make my keyboard a sunset gradient" works | `lightsmith mcp` (rmcp, stdio), tools/resources/prompts, `describe_layout`, `lightsmith schema`, change attribution + undo stack, agent rate limits and `[agents]` policy, `docs/agents.md`, Claude Code skill, MCP integration tests |
| **P5 Windows UI** | A usable WinUI 3 app plus tray | UniFFI + `uniffi-bindgen-cs`, MVVM app, device and detail pages, color/mode UI, live preview, effects, profiles, settings, "changed by agent · undo" banner |
| **P6 Windows service + installer + SMBus** | One MSI install: service, UI, CLI, motherboard/RAM via PawnIO | `windows-service`, WiX, PawnIO wrapper crate, first SMBus drivers (e.g. ENE/ASUS Aura DRAM + mobo), conflict detection |
| **P7 OpenRGB interop** | Artemis / HA / openrgb-python can drive Lightsmith, and Lightsmith can import OpenRGB devices | SDK server v4–5 subset, import client, conformance tests |
| **P8 Linux** | GTK4 app + systemd daemon + udev rules | gtk4-rs UI, i2c-dev backend, packaging |
| **P9 macOS** | SwiftUI app + launchd daemon | XCFramework via UniFFI, menu-bar extra, notarization |
| **Later** | Ecosystem | WASM effect plugins, audio-reactive, screen ambient, game integrations, Dynamic Lighting ambient provider, more drivers |

---

## 16. Key dependencies (initial picks)

| Purpose | Crate |
|---|---|
| Async runtime | `tokio` |
| IPC transport | `interprocess` |
| Serialization | `serde`, `ciborium` (IPC), `toml` (config) |
| HID | `hidapi` (native backends) |
| Raw USB | `nusb` |
| Linux I²C | `i2cdev` |
| Windows APIs | `windows` (windows-rs), `windows-service` |
| Errors/logging | `thiserror`, `anyhow` (bins only), `tracing`, `tracing-subscriber`, `tracing-appender` |
| CLI | `clap`, `csscolorparser` (color input) |
| Agents | `rmcp` (official Rust MCP SDK), `schemars` (JSON Schemas for CLI + MCP) |
| Paths | `directories` |
| Bindings | `uniffi` |
| Colors | `palette` (HSV/Oklab interpolation for effects) |
| Testing | `insta` (snapshots), `criterion` |

All deps must pass `cargo deny` against GPL-2.0-or-later compatibility.

---

## 17. Risks
- **Hardware damage via SMBus writes.** Mitigated by the allowlist, ID-before-write,
  opt-in, and going last in the roadmap.
- **PawnIO availability and behavior** (admin requirement, controller coverage,
  issues reported on 25H2). Mitigated by testing on our boards early in P6 and
  keeping it behind a trait so it can be swapped.
- **WinUI 3 tooling friction** (unpackaged deploy, `dotnet build` without the VS IDE).
  Mitigated by a spike at the start of P5. The fallback is Visual Studio Community.
- **UniFFI C# generator maturity** (third-party). Fallback: the C# app speaks the
  IPC protocol directly with a small hand-written CBOR client.
- **Device coverage expectations.** Mitigated by being explicit in
  `supported-devices.md`, plus the OpenRGB import bridge.
- **Agents misbehaving** (loops, overwriting profiles, unwanted changes). Mitigated
  by unprivileged IPC, rate limits, the undo stack, attribution in the UI, and the
  `[agents]` policy.
- **Standalone and daemon fighting over a device.** Mitigated by the daemon-running
  guard, and on Windows a named mutex `Global\Lightsmith.HardwareOwner` held by
  whichever process owns hardware.

---

## 18. Decisions log
- **2026-12-11:**
  - Name: **Lightsmith**.
  - License: **GPL-2.0-or-later**, so OpenRGB controller code may be ported with
    attribution.
  - Hosting: **GitHub** (`spa5k/lightsmith`).
  - Own daemon and protocol first. OpenRGB compat is secondary (server + import).
  - Windows is the first platform.
  - The CLI has a `--standalone` mode.
  - Agents are first-class clients: CLI `--json` contract + MCP server.

## 18b. Review outcome (2026-12-11, independent review by Claude Fable 5.2)

**These supersede the conflicting parts of §§2–17.** The detailed MVP spec lives in
`openspec/`.

1. **Licensing.** Binaries ship as GPL-3.0-or-later (Apache-2.0 deps). The
   cargo-deny rule is inverted (see §14), and every ported OpenRGB file is checked
   for its SPDX tag.
2. **Dynamic Lighting.** "Set Lightsmith as background controller" isn't possible
   for a hidapi daemon. The only supported mode is "Dynamic Lighting off for the
   device". A spike measures contention before LampArray work begins.
3. **The MVP daemon is per-user, not a LocalSystem service.** It autostarts at
   logon, has an owner-only pipe and needs no admin. The privileged piece comes
   later as a small **SMBus broker service**, and the engine stays unprivileged.
4. **Pipe hardening:**
   - `FILE_FLAG_FIRST_PIPE_INSTANCE`, against squatting.
   - `PIPE_REJECT_REMOTE_CLIENTS`.
   - An explicit SDDL (owner-only in the MVP).
   - Clients verify the server process owner.
   - A 1 MiB frame cap.
5. **Agent policy is advisory, not a security boundary.** Client names are
   self-declared. The real boundary is the OS token.
6. **A desired-state model.** Each device has an explicit `Source`
   (`Off | Static | HardwareMode | Effect | External`) with defined transitions.
   The state is autosaved to `state.toml` and restored at start. Profiles are named
   snapshots of it.
7. **Workers:**
   - A latest-frame slot plus a **bounded ordered command queue**.
   - A per-device `keepalive_interval`.
   - Unchanged frames are skipped.
   - On failure: an error event, then backoff and reopen.
8. **Stable device identity.** Container ID or port chain plus an ordinal when
   there's no serial. Multiple HID interfaces are merged into one device.
9. **IPC is length-prefixed JSON (v1), not CBOR.** C#/Swift clients speak it
   directly, so UniFFI is dropped for now. String-tagged messages, and unknown
   events are skipped.
10. **OpenRGB interop targets SDK protocol 6** (OpenRGB 1.0), with a v4/5 fallback.
    Deferred past the MVP. The compat server and import client must not share a
    default port.
11. **IPC starts first.** Devices are published as they appear, so one slow device
    blocks nothing.
12. **Suspend/resume:** `RegisterSuspendResumeNotification` (process). Modern
    Standby gets handled explicitly.
13. **PawnIO:**
    - Ship upstream signed modules only.
    - Load them through PawnIOLib.
    - Confirm licensing with the author.
    - Take the cross-vendor global SMBus mutex around transfers.
14. **Conflict detection moves into the MVP.** Warn about running vendor software
    and Dynamic Lighting being on.
15. **Events:** a bounded per-subscriber queue. `FramePreview` is dropped first, and
    a client is disconnected on overflow. Selectors are resolved by the daemon.
16. **Color:** render in linear float, quantize in the worker. RGBW-capable output
    is supported.
17. **Standalone** is the same request handler called in-process. The named mutex is
    the only ownership check.

**Deferred past MVP:** undo stack, MCP resources/prompts, `lightsmith schema`, agent
skill, `[agents]` policy, WASM, layers/blend modes, canvas editor, OpenRGB interop,
UniFFI, Event Log, MSI/cargo-dist, Linux/macOS.

## 18c. Owner decisions on the review (2026-12-12)

These override 18b where they conflict.

- **License → GPL-3.0-or-later.** Translating OpenRGB code to Rust is still a
  derivative work. Only port files tagged GPL-2.0-or-later upstream; anything else
  gets reimplemented from docs or captures.
- **The daemon is a Windows service (LocalSystem) from the MVP onward**, reversing
  18b #3.
  - Pipe `\\.\pipe\lightsmith`, with Interactive Users read/write and remote
    clients rejected.
  - Clients verify the server is LocalSystem (or the same user in dev `run` mode).
  - Data lives in `%ProgramData%\Lightsmith`.
  - `lightsmithd install` runs from an elevated prompt. There's still no MSI in the
    MVP.
  - Per-user features come later via a user-session helper or tray app.
- **Dynamic Lighting: take it over.**
  - MVP: detection, plus `lightsmith fix dynamic-lighting --yes` (registry values to
    be verified by a spike).
  - Post-MVP: the tray app registers as Windows' ambient lighting controller, so
    Windows hands LampArray devices to us properly.
- **Pipe hardening, the state model and JSON IPC:** accepted.
- **Agent policy:** advisory. What a user's agent does is up to them.
- **"Latest by default":**
  - OpenRGB interop targets SDK protocol 6, with v4/5 fallback.
  - Rust edition 2024, current stable, latest crate majors.
- **The MVP spec** lives in `openspec/changes/mvp-0{1..5}-*`. Shared contracts are in
  `openspec/config.yaml`.

## 19. Open questions
1. **What RGB hardware do you own?** Motherboard, RAM, GPU, keyboard, mouse, AIO,
   fan hub, strips. This sets the P2 driver list.
