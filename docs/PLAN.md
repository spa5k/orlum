# Orlum — Project Plan

Orlum is an open-source (GPL-2.0-or-later), Rust-based RGB lighting controller.
It has one shared core, a privileged background daemon that owns the hardware, and
**native** UIs per OS that are thin clients of that daemon.

Status: **MVP implemented and running** (service, CLI, MCP server, effects, profiles,
the MSI Mystic Light driver and a first WinUI app). **Phase 2 is planned** (§15b, §18d):
Orlum grows from a lighting controller into a device app. Primary dev platform:
Windows 11. Sections 18b, 18c and 18d override older sections where they conflict.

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
- Firmware flashing. Never, including through the device support kit (§11.7).
- Fan or pump **control**. Reading sensors and fan speeds is now in scope (§18d,
  `add-device-capabilities`); writing fan speeds waits for a later change with its own
  safety design.
- 32-bit Windows (PawnIO doesn't support it anyway).

---

## 2. Architecture

```
┌─────────────────────────── orlumd (daemon / OS service) ──────────────────────────┐
│                                                                                        │
│  ┌──────────────┐   ┌─────────────────┐   ┌──────────────┐   ┌───────────────────────┐ │
│  │ Bus backends │──▶│ Device registry │◀──│ Effect engine│◀──│ Profile store (TOML)  │ │
│  │ HID/USB/SMBus│   │ + per-device    │   │ (spatial     │   └───────────────────────┘ │
│  │ /Net/OpenRGB │   │   worker threads│   │  canvas)     │                             │
│  └──────────────┘   └────────▲────────┘   └──────────────┘                             │
│                              │                                                         │
│                     ┌────────┴──────────┐         ┌───────────────────────────┐        │
│                     │  IPC server       │         │ OpenRGB SDK server :6742  │ (opt)  │
│                     │ (Orlum proto)│         │ (compat for 3rd parties)  │        │
│                     └────────▲──────────┘         └───────────────────────────┘        │
└──────────────────────────────┼─────────────────────────────────────────────────────────┘
          named pipe \\.\pipe\orlum  /  unix socket /run/orlum.sock
                               │
                 ┌─────────────┴─────────────────┐
                 │ orlum-client (Rust lib)  │──── UniFFI ────┬──────────────┐
                 └─────────────┬─────────────────┘                │              │
              ┌──────────┴──────────┐           WinUI 3 (C#)    SwiftUI     GTK4 (Rust, direct)
        orlum (CLI)    orlum mcp ◀── AI agents (Claude Code, Claude Desktop, any MCP client)
```

`orlum-engine` holds the registry, device workers and effect engine as a
library. `orlumd` wraps it in a service, and `orlum --standalone` embeds it
directly without a daemon.

**Why a daemon:**
1. Privileged hardware access (PawnIO on Windows, `/dev/i2c-*` on Linux) stays in
   one service, and UIs run unprivileged.
2. Effects keep running when the UI is closed, at login, and before login.
3. Exactly one owner per device, so clients never fight over it.
4. A protocol boundary lets us write UIs in any language.

---

## 3. Repository layout (Cargo workspace + Windows app)

```
Orlum/
├─ crates/                    # the ten workspace members; see the crate map in AGENTS.md
├─ ui/windows/                # WinUI 3 app (C#, .NET 11) and its tests
├─ assets/
│  ├─ protocols/              # protocol packs: HID drivers described in TOML
│  ├─ devices/                # device catalog and art
│  ├─ brand/                  # logo and app icon
│  └─ release/                # release and link-preview pictures, and the scripts that make them
├─ skills/                    # agent skills that ship inside orlum.exe
├─ docs/                      # this plan, user and protocol docs
├─ openspec/                  # specs, changes in progress, archived changes
└─ tools/                     # lint, doc and art scripts
```

Planned and not there yet: `orlum-openrgb` (OpenRGB SDK server), `ui/gtk`, `ui/macos`, `packaging/`.

---

## 4. Core domain model (`orlum-core`)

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

## 5. Driver architecture (`orlum-drivers`)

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
  | OpenRGB import | `orlum-openrgb` client | ✅ | ✅ | ✅ |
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

## 6. Effects engine (`orlum-effects`)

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
- Built-in effects: Static, Breathing, Spectrum cycle, Rainbow wave, Gradient and 13 more
  (`more-effects-and-profiles`: fire, aurora, rain, comet, ...),
  Reactive (keypress, later), Audio visualizer (later, via `cpal`), Screen ambient
  (later).
- **Idle optimization.** A static effect renders once and then sleeps, so the
  CPU cost is zero.
- **Later:** user effects via WASM (`wasmtime`) as a sandboxed plugin ABI.

---

## 7. Profiles and config

- Config dir: `%ProgramData%\Orlum\` (service), `/etc/orlum` and `/var/lib/orlum` (Linux),
  `/Library/Application Support/Orlum` (macOS).
- `config.toml` holds daemon settings: enabled buses, SMBus opt-in, OpenRGB compat
  on/off and port, frame rate.
- `profiles/<name>.toml` holds the canvas layout, zone sizes, per-device mode or
  effect stack, and parameters.
- `devices.toml` holds user overrides: names, zone lengths, canvas placement, and a
  disabled flag.
- Profiles can switch on a schedule, on app or game launch, or on lock/unlock (later).

---

## 8. Orlum IPC protocol (`orlum-proto`)

- **Transport:** a named pipe `\\.\pipe\orlum` (Windows) or unix socket
  `/run/orlum.sock` (Linux/macOS), via the `interprocess` crate. Local only.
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
  `orlum` group.
- The spec lives in `docs/protocol.md`. The Rust types are the source of truth, and
  the doc gets generated or checked against them.

---

## 9. OpenRGB interoperability (`orlum-openrgb`)

- **Compat server (opt-in):** a TCP listener on `127.0.0.1:6742` that implements the
  OpenRGB SDK protocol (`ORGB` header, protocol versions 4–5):
  - controller count/data
  - `UpdateLEDs`, `UpdateZoneLEDs`, `UpdateMode`, `ResizeZone`
  - `SetClientName`
  - the profile packets

  It maps our `DeviceInfo` to OpenRGB `RGBController` data. Third-party apps then
  see Orlum devices. When an external client is streaming, our engine yields that
  device to it ("external control" state shown in the UI).
- **Import client (opt-in):** connects to a running OpenRGB server and exposes its
  devices as a `Bus`. This gives us immediate coverage of hardware we don't support
  yet.
- **Conformance tests:** run the `openrgb2` Rust client and `openrgb-python` against
  our server in CI.

---

## 10. Daemon (`orlumd`)

- **Modes:**
  - `orlumd run`: foreground console, for dev.
  - `orlumd service`: launched by the SCM, via the `windows-service` crate.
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

### 11.1 CLI (`orlum`), the first client and our main test tool
```
orlum devices                         # list
orlum info <device>                   # zones, modes, caps
orlum color <device|all> ff0080       # static color (also: "red", "warm white", hsl(...))
orlum mode <device> "Rainbow" --speed 50
orlum effect apply rainbow-wave --all
orlum profile load gaming
orlum watch                           # stream events
orlum --json devices                  # machine-readable output (see §11.6)
orlum --standalone color all red      # no daemon (see below)
```

**Standalone mode (`--standalone`).** The CLI embeds `orlum-engine` (the same
registry, drivers and effects the daemon uses) and talks to hardware directly. It's
for quick scripts, debugging drivers, and machines where the service isn't installed.
- If the daemon is running (its pipe/socket exists), standalone mode refuses and
  says so, because two processes must never write to the same device. `--force`
  is deliberately not offered.
- Static colors and hardware modes persist after exit. Software effects only run
  while the command runs (`orlum --standalone effect run rainbow-wave` blocks
  until Ctrl+C).
- SMBus devices need an elevated shell on Windows, or `/dev/i2c-*` access on Linux.
  Without that they're skipped with a notice, never with an error.

### 11.2 `orlum-client` + UniFFI
- An async Rust client (tokio) with a high-level API and an event stream.
- UniFFI exports: `Client`, `DeviceInfo`, `Effect`, plus a callback interface for
  events.
- Bindings:
  - Swift: `uniffi-bindgen`
  - C#: `uniffi-bindgen-cs` (NordSecurity)
  - GTK: uses the crate directly

### 11.3 Windows UI (`ui/windows`), WinUI 3 / C# / .NET 11
- Windows App SDK, **unpackaged first** (simpler dev loop). MSIX comes later.
- MVVM with CommunityToolkit.Mvvm. `orlum_client.dll` (Rust cdylib) plus the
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
  only, without the full VS IDE. *(Done in `add-windows-ui`.)*

#### 11.3b Redesigned Windows UI (phase 2, supersedes the page list above)

The owner approved a new design, built as the mock-data sample
`ui/windows/Orlum.Design` (deleted 2026-12-25; in the history up to `a51a917`): a neutral
Windows 11 / Apple-like device app with one ink-blue accent (`#2F6BD9` light, `#7AA7F2`
dark), centred grouped lists, monochrome device illustrations and plain language. The
change `redesign-windows-ui` rebuilds `Orlum.App` on it:

- **Sidebar:** search; Home; a Devices group (Mouse, Keyboard, Headset, Microphone,
  Graphics card) showing only kinds that are connected; This PC (Cooling & lights,
  System health); Lighting; Scenes; and a footer with the **scene switcher**, Add a
  device / Help and Settings.
- **Scenes are switched from the sidebar footer**, not from Home (§18d #1). "Scene" is
  the user-facing word for a profile (`add-scenes`).
- **All art comes from a device catalog** (`assets/devices/`, `add-device-catalog-assets`):
  images, button callouts, light positions and motherboard connector positions are
  data, so real product art can be dropped in without code changes (§18d #2).
- **Light counts are read-only** in the UI; they are changed with
  `orlum zone resize` from an administrator terminal (§18d #3,
  `add-zone-resize-cli`).
- **Only real data.** Pages are built from lighting state and from device *properties*
  (`add-device-capabilities`). Sections without data are hidden; a device Orlum
  cannot control yet says so and points to the device support kit. No mock data ships.
- **Accessibility** (keyboard, Narrator, high contrast, reduced motion, text scaling)
  is part of the change, not a follow-up.

Where the sample differs from the OpenSpec changes (scenes on Home, editable light
counts, art drawn in code, mock readings, automations, fan curves), the changes win.

#### 11.3c Windows Settings look (current, supersedes the sidebar and page layouts above)

The owner asked for the app to copy Windows 11 Settings, with device pages that differ by
device. The change `windows-settings-look` does that:

- **Sidebar:** search on top; Home, Devices, Lighting, Profiles, System; Settings at the
  bottom. Devices is one list, and each device opens under a "Devices › name" title. Add a
  device is on Devices.
- **Pages are Windows Settings cards** (Windows Community Toolkit `SettingsCard` and
  `SettingsExpander`) in the Windows accent colour. One lighting editor is shared by the
  Lighting page and every device.
- **Profiles are switched on Home and Profiles**; the sidebar's switcher is gone. The app says
  "profile" since `more-effects-and-profiles`; "scene" above and below is the older word.
- **Technical details** (device ids, service state, error text) are only under "About this
  device", "Details" and "Service & diagnostics".

Scenes by name, catalog art, read-only light counts and real data only stay as above.

### 11.4 Linux UI (`ui/gtk`): gtk4-rs + libadwaita, the same pages, links `orlum-client` directly.
### 11.5 macOS UI (`ui/macos`): SwiftUI and a menu-bar extra, with a UniFFI Swift package (XCFramework).

### 11.6 Agent control (AI agents are first-class clients)

An AI agent (Claude Code, Claude Desktop, any MCP client, or a plain script) should be
able to discover devices, understand their physical layout, and change lighting as
reliably as a human using the UI. There are three layers, from simplest to richest.

**Layer 1: a machine-friendly CLI.** This is the contract everything else builds on.
- `--json` on every command. Output is a stable, versioned envelope:
  `{"schema":"orlum.v1","ok":true,"data":...}`. Errors go to stderr as
  `{"ok":false,"error":{"code":"device_not_found","message":"...","hint":"..."}}`.
- Documented exit codes (0 ok, 2 usage, 3 not found, 4 daemon unavailable,
  5 permission, 6 device I/O). There are never interactive prompts, and `--yes` /
  `--dry-run` exist where they matter.
- `orlum schema [command]` prints JSON Schemas for inputs and outputs, so agents
  can introspect them instead of guessing.
- Forgiving inputs, strict outputs:
  - Colors accept `#ff0080`, `ff0080`, `rgb(...)`, `hsl(...)`, CSS names and
    `"warm white"` / Kelvin.
  - Targets accept **selectors**: `all`, a device id, `kind:keyboard`,
    `name:"*Trident*"`, `zone:<device>/<zone>`.

**Layer 2: an MCP server, `orlum mcp`.** A subcommand of the CLI, on stdio,
built with `rmcp` (the official Rust MCP SDK).
- Setup is one line: `claude mcp add orlum -- orlum mcp`. It works against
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
- **Resources:** `orlum://devices`, `orlum://devices/{id}`,
  `orlum://profiles/{name}`, `orlum://effects`. Change notifications come
  from daemon events.
- **Prompts** (optional): e.g. `theme_from_description` ("cozy sunset",
  "match my wallpaper colors").
- **Later:** a streamable-HTTP transport on `127.0.0.1` with a bearer token, for
  agents running outside the user session.

**Layer 3: docs for agents.**
- `AGENTS.md` at the repo root (build, test, layout and conventions for coding agents
  working *on* Orlum).
- `docs/agents.md` (how agents *use* Orlum: CLI JSON contract, MCP setup,
  selector grammar, examples).
- Installable agent skills that wrap the CLI (`skills/`, `orlum skill install`).

**Layer 4 (phase 2): agents that help add device support.** See §11.7.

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

### 11.7 Agent-assisted device support kit (phase 2, `add-device-support-kit`)

Most peripherals have no public protocol documentation, and maintainers cannot own
every device. Owners can help, and most now have an AI agent. The kit gives them a
prompt plus our CLI:

- **`orlum support …`**, read-only by default, JSON output like every command:
  - `enumerate`: USB/HID descriptors, interfaces, usage pages, report sizes, strings
    with serials redacted, driver binding. Sends nothing to the device.
  - `probe --read-reports --yes`: optional reads of declared reports. Never writes.
  - `session`, `capture check|start|import`, `mark "<label>"`: a guided capture with
    USBPcap/Wireshark. The user changes one setting at a time in the vendor app and
    each action is time-stamped with a label.
  - `analyze`: capture + marks → the reports sent per action and the bytes that differ
    (candidate protocol notes).
  - `bundle` + `review`: one sanitized archive (JSON, markdown summary, optional
    filtered capture) and a privacy review of exactly what it contains. Raw captures
    never leave the machine: a USB capture of a hub can contain keystrokes.
  - `report`: renders a GitHub issue body; opens a prefilled issue or calls `gh` only
    with explicit flags, after the user approved the bundle.
  - `replay`: the only write path. A consented, rate-limited, byte-identical replay of
    what the vendor app was captured sending, to confirm a finding.
- **Agent side:** the playbook `docs/agents/device-support.md`, the MCP prompt
  `device_support`, and MCP tools for the read-only and local steps. Reading reports,
  replaying, approving and submitting are not exposed over MCP.
- **Contributor side:** `orlum dev new-driver` and `dev pcap2golden` turn an
  analyzed session into a driver skeleton with golden-packet tests (the tests §5
  planned).
- **GitHub side:** the device-request form extended, a capture-submission form with
  required confirmations, labels, a user guide and a maintainer guide
  (`docs/device-support/`), accepted notes in `docs/protocols/`.
- **Rules** (binding, in `openspec/config.yaml`): no firmware flashing and no flash or
  EEPROM writes; passive by default; the only writes are replays of the vendor app's
  own captured reports; learn by observing traffic, never by decompiling; no vendor
  code anywhere; the OpenRGB GPL-2.0-or-later porting rule applies to prior art;
  serials, user names, machine names and paths are redacted; nothing leaves the
  machine without the user seeing it and confirming.

---

## 12. Windows-specific concerns

| Concern | Plan |
|---|---|
| SMBus access | **PawnIO**, which is what OpenRGB uses. WinRing0 is now quarantined by Defender. The installer installs or detects the PawnIO driver, and we load its signed modules (`SmbusI801`, `SmbusPIIX4`, `LpcIO`...) through `PawnIOLib`. We wrap it in a small `pawnio-sys`/`pawnio` crate (could be its own published crate). |
| Dynamic Lighting conflicts | Windows 11 grabs HID LampArray devices. Detect whether "Use Dynamic Lighting on my devices" is on, and guide the user to turn it off or set Orlum as the background controller. Optional later: register as an ambient lighting app (needs MSIX + `com.microsoft.windows.lighting` AppExtension). |
| Vendor software conflicts | Detect running iCUE, Armoury Crate, SignalRGB, OpenRGB, etc., and warn in the UI. Two apps writing the same SMBus device can corrupt it. |
| Privileges | The service runs as LocalSystem, and the UI and CLI are unprivileged. |
| Install | WiX MSI (`cargo-wix`). It installs the service, PawnIO (optional), the UI and the CLI on PATH. Code signing comes later (cheap option: SignPath for OSS). |

---

## 13. Linux and macOS concerns (later phases)
- **Linux:**
  - `60-orlum.rules` udev rules, giving the `orlum` group or `uaccess` access to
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
- **GitHub** (`spa5k/orlum`):
  - Branch protection on `main`, with PRs requiring green CI.
  - Issue templates: bug, device request (asks for VID/PID + `orlum --json
    devices` output + USB capture), driver contribution. Phase 2 extends the device
    request with `orlum support enumerate` output and adds a capture-submission
    form, labels and a maintainer guide (§11.7).
  - Releases via `cargo-dist` for CLI/daemon archives and installers. The MSI and
    WinUI app are attached to the same release.
  - Dependabot for Cargo + NuGet + Actions.
- **Tests:**
  - Unit tests for model, effects and protocol round-trips.
  - Golden-packet tests per driver.
  - Integration tests that spin up `orlumd` with only `virtual` devices and drive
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
| **P0 Foundation** | Workspace builds, CI green on GitHub | Workspace + crates skeleton, LICENSE, `AGENTS.md`, `orlum-core` model, `virtual` driver, tracing, GitHub Actions CI, cargo-deny |
| **P1 Engine + daemon + protocol + CLI** | `orlumd run` plus `orlum devices` / `color`, and the same via `--standalone`, all against virtual devices | `orlum-engine` (registry + worker threads), `orlum-proto` framing + handshake, IPC server (named pipe), `orlum-client`, `orlum-cli` with `--json` envelope, exit codes, selectors, color parsing, standalone mode + daemon-running guard, integration tests |
| **P2 First real hardware** | Your real devices light up from the CLI | HID bus + hotplug, HID LampArray generic driver, 1–3 vendor drivers for hardware you own (ported from OpenRGB), WLED/DDP, golden tests |
| **P3 Effects + profiles** | Rainbow wave across all devices, and profiles persist | Effect engine, canvas, built-in effects, profile store, on-exit behavior, sleep/resume |
| **P4 Agent interface** | `claude mcp add orlum -- orlum mcp`, then "make my keyboard a sunset gradient" works | `orlum mcp` (rmcp, stdio), tools/resources/prompts, `describe_layout`, `orlum schema`, change attribution + undo stack, agent rate limits and `[agents]` policy, `docs/agents.md`, Claude Code skill, MCP integration tests |
| **P5 Windows UI** | A usable WinUI 3 app plus tray | UniFFI + `uniffi-bindgen-cs`, MVVM app, device and detail pages, color/mode UI, live preview, effects, profiles, settings, "changed by agent · undo" banner |
| **P6 Windows service + installer + SMBus** | One MSI install: service, UI, CLI, motherboard/RAM via PawnIO | `windows-service`, WiX, PawnIO wrapper crate, first SMBus drivers (e.g. ENE/ASUS Aura DRAM + mobo), conflict detection |
| **P7 OpenRGB interop** | Artemis / HA / openrgb-python can drive Orlum, and Orlum can import OpenRGB devices | SDK server v4–5 subset, import client, conformance tests |
| **P8 Linux** | GTK4 app + systemd daemon + udev rules | gtk4-rs UI, i2c-dev backend, packaging |
| **P9 macOS** | SwiftUI app + launchd daemon | XCFramework via UniFFI, menu-bar extra, notarization |
| **Later** | Ecosystem | WASM effect plugins, audio-reactive, screen ambient, game integrations, Dynamic Lighting ambient provider, more drivers |

### 15b. Phase 2 roadmap (2026-12-12): Orlum as a device app

The MVP (P0–P4), the first vendor driver (part of P2) and the first Windows app (P5)
are implemented. Phase 2 comes before P6–P9 and is specified as six OpenSpec changes.

| Order | Change | Deliverable | Depends on |
|---|---|---|---|
| A1 | `add-zone-resize-cli` | ARGB headers get driver default light counts (Mystic Light: 60). `orlum zone resize` changes them: admin-only in service scope, saved to `config.toml`, no restart, no UI or MCP path | — |
| A2 | `add-scenes` | Profiles become "scenes" for users (wire names unchanged): display name, icon, order, colour previews, `orlum scene …`, starter scenes | — |
| A3 | `add-device-capabilities` | Device *properties* (battery, connection, pointer speed, buttons, audio, microphone, power, fans, sensors) with descriptors, `properties.get/set`, `property.changed`, CLI and MCP parity. Real data first for "This PC" load and NVIDIA GPU readings; virtual devices cover the rest | — |
| A4 | `add-device-catalog-assets` | `assets/devices/` catalog: names, image sets, callout anchors, LED and connector positions, category fallbacks, licensing policy, validator and CI check, asset packs | A3 (new kinds) |
| A5 | `redesign-windows-ui` | `Orlum.App` rebuilt on the approved design with real data, sidebar scene switcher, search, theme and accessibility | A1–A4; `add-windows-ui` archived |
| B | `add-device-support-kit` | `orlum support …`, agent playbook, MCP prompt and tools, GitHub templates and guides, draft-driver scaffolding | — (any time) |

Track B is independent and should start early: it is how the protocols for the owner's
mouse, headset and microphone get discovered, and A5's pages for those devices stay in
the honest "can't control this yet" state until per-device driver changes follow.

**After phase 2 (named, not yet specified):** per-device driver changes fed by
support-kit captures; `add-scene-automations` (time of day, app launch, idle, evaluated
in the tray process); `add-fan-control` and motherboard sensors (need the PawnIO work
of P6); per-LED colours over IPC (per-key keyboard painting); downloadable asset packs.

**What is honestly unknown today** (details in `add-device-capabilities` design D9):
- SC900 Pro mouse: no public protocol documentation known to us. Needs captures.
- HyperX Cloud Alpha Wireless: believed to be covered by an open-source project;
  that, its licence terms and coverage of this exact PID are unverified. Whether the
  equalizer lives in the headset at all is unknown.
- Razer Seiren V3 Mini: gain and mute are standard USB Audio controls owned by Windows.
  The Windows app handles them (change `add-windows-microphones`).
- MSI board fans and temperatures: need Super I/O access through PawnIO; the chip on
  this board is not verified.
- Processor temperature on AMD: needs kernel-level access; not in phase 2.
- The Compx 2.4G receiver: we do not know which product it belongs to.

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
  guard, and on Windows a named mutex `Global\Orlum.HardwareOwner` held by
  whichever process owns hardware.

---

## 18. Decisions log
- **2026-12-11:**
  - Name: **Orlum**.
  - License: **GPL-2.0-or-later**, so OpenRGB controller code may be ported with
    attribution.
  - Hosting: **GitHub** (`spa5k/orlum`).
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
2. **Dynamic Lighting.** "Set Orlum as background controller" isn't possible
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

**Deferred past MVP:** undo stack, MCP resources/prompts, `orlum schema`, agent
skill, `[agents]` policy, WASM, layers/blend modes, canvas editor, OpenRGB interop,
UniFFI, Event Log, MSI/cargo-dist, Linux/macOS.

## 18c. Owner decisions on the review (2026-12-12)

These override 18b where they conflict.

- **License → GPL-3.0-or-later.** Translating OpenRGB code to Rust is still a
  derivative work. Only port files tagged GPL-2.0-or-later upstream; anything else
  gets reimplemented from docs or captures.
- **The daemon is a Windows service (LocalSystem) from the MVP onward**, reversing
  18b #3.
  - Pipe `\\.\pipe\orlum`, with Interactive Users read/write and remote
    clients rejected.
  - Clients verify the server is LocalSystem (or the same user in dev `run` mode).
  - Data lives in `%ProgramData%\Orlum`.
  - `orlumd install` runs from an elevated prompt. (The MSI came with the first alpha, §18l.)
  - Per-user features come later via a user-session helper or tray app.
- **Dynamic Lighting: take it over.**
  - MVP: detection, plus `orlum fix dynamic-lighting --yes` (registry values to
    be verified by a spike).
  - Post-MVP: the tray app registers as Windows' ambient lighting controller, so
    Windows hands LampArray devices to us properly.
- **Pipe hardening, the state model and JSON IPC:** accepted.
- **Agent policy:** advisory. What a user's agent does is up to them.
- **"Latest by default":**
  - OpenRGB interop targets SDK protocol 6, with v4/5 fallback.
  - Rust edition 2024, current stable, latest crate majors.
- **The MVP spec** lives in `openspec/changes/archive/2026-12-25-mvp-0{1..5}-*`. Shared contracts are in
  `openspec/config.yaml`.

## 18d. Owner design decisions for phase 2 (2026-12-12)

These override §11.3 and anything else they conflict with. The plan is specified in
`openspec/changes/` (`add-zone-resize-cli`, `add-scenes`, `add-device-capabilities`,
`add-device-catalog-assets`, `redesign-windows-ui`, `add-device-support-kit`); shared
contracts are in `openspec/config.yaml` under "Phase 2 contracts".

The owner approved the UI design in `ui/windows/Orlum.Design` with three changes,
and added one new idea:

1. **Scenes leave Home.** Home shows no scene tiles. The scene switcher lives at the
   bottom of the sidebar: a compact current-scene control that opens a list to switch,
   plus "Manage scenes…" opening the Scenes page. "Scene" is the user-facing name for a
   profile; nothing is renamed on the wire.
2. **Images must be ready for real assets.** The sample's illustrations are drawn in
   code; the product renders everything from a device catalog keyed by bus/VID/PID and
   model: display name, category, hero and tile images with light/dark variants in SVG
   or PNG at several scales, button callout anchors, zone and LED positions, motherboard
   connector positions (all in normalized coordinates), and a generic fallback per
   category. Assets live in `assets/devices/`, with asset-pack folders reserved for
   later downloads. Art must be original and under CC0-1.0, CC-BY-4.0, CC-BY-SA-4.0 or
   GPL-3.0-or-later; no vendor press images, renders, photos, logos or trademarks. An
   attribution file is generated and a validator runs in CI.
3. **LED counts are not editable in the UI.** Cooling & lights shows each header's
   light count read-only. Drivers ship hard-coded defaults (Mystic Light ARGB headers:
   60). Changing a count is CLI-only (`orlum zone resize <device> <zone> <count>`),
   backed by `devices.resize_zone`, persisted to `config.toml`, admin-only in service
   scope, with **no MCP tool** (decided conservatively). The UI shows an info link
   naming the command.
4. **Agent-assisted device support kit.** Users run their own AI agent with our prompt
   and CLI to produce data they share on GitHub so we can support their device (§11.7).
   Read-only by default; observation of vendor-app traffic rather than decompiling; no
   firmware flashing or flash/EEPROM writes; the only writes are consented replays of
   captured vendor reports; personal data redacted; nothing leaves the machine without
   the user's review and confirmation.

Consequences recorded with these decisions:
- **Reading** sensors, fan speeds and battery levels is now in scope (§1 non-goals
  updated). Fan **control** and firmware flashing remain out.
- `devices.resize_zone` is the first IPC method that needs elevation and the first that
  makes the daemon write `config.toml` (only the `[zones]` tables).
- One new crate, `orlum-support`, and two new device kinds, `microphone` and
  `system`.
- ~~`ui/windows/Orlum.Design` stays in the repository as the visual reference only.~~ Deleted
  on 2026-12-25 by the owner's decision: the app has replaced it.

## 18e. Owner answers to the phase 2 questions (2026-12-12)
- **Compx `3554:fa09`** is the owner's keyboard receiver. The Keyboard page has a real
  target; its protocol is unknown and is the first job for the device support kit.
- **Mystic Light default** stays 60 LEDs on all four headers for now (`JAF` included).
- **Vendor and system libraries (new standing rule):** the goal is working hardware.
  Any vendor or system library, SDK or driver may be used (NVML, NVAPI, ADL/ADLX,
  vendor SDK DLLs, PawnIO, ...), preferably loaded from the user's system at run time.
  Features are not dropped because they need one. Recorded in `openspec/config.yaml`
  and `AGENTS.md`.
- **Microphone gain and mute** may live in the per-user UI process first, without CLI
  or MCP access.
- **Support kit writes** stay opt-in: passive by default, `support replay` remains the
  fenced, explicit opt-in write path.
- **Starter scenes** Lights off, Work, Evening, Gaming: approved.
- **Art licensing:** deferred. Record sources, but nothing blocks on it until before the
  first public release.

## 18f. Manager decisions while finishing phase 2 (2026-12-13)

Taken without the owner, who asked for no more questions. Each can be reversed.

- **`cargo deny` had never been run** (not installed locally, and GitHub Actions is not
  starting jobs because of an account billing block). It failed on two points, both fixed
  in `deny.toml`: path dependencies between the unpublished workspace crates are allowed
  (`allow-wildcard-paths`), and `CDLA-Permissive-2.0` is allowed for `webpki-roots` only
  (Mozilla's root list as data, pulled in by `ureq`; permissive, GPL-compatible).
- **Linux check** is run under WSL (Ubuntu, user-local rustup) with the `AGENTS.md`
  commands until GitHub Actions works again.
- **NVML load failure** is forced in two unit tests instead of by removing the driver.
- **`--version`** prints `0.1.0 (<commit>[-dirty])`. `daemon.hello` `daemon_version`, the
  MCP server version and the support bundle's tool version stay plain semver, because
  clients compare them.
- **UI tests:** `Orlum.App.Tests` holds only the DTO round-trip tests task 1.3 asks
  for. The other UI tests stay deferred, as the owner decided.
- **Accessibility:** the automated FastPass rules were run with the Axe.Windows CLI, and
  the Narrator walkthrough was replaced by a UI Automation and keyboard script. The ten
  results on the Mouse page (button callouts named "Left button, ...") are kept as a
  false positive. Nothing that needs a Windows setting was changed on the owner's
  machine: contrast theme, 200 % text, "Animation effects" off and a Narrator
  listen-through remain owner checks, with steps in `docs/ui-accessibility.md`.
- **Release staging** no longer copies the catalog on top of the published one (it nested
  a second copy at `ui/assets/devices/devices`).
- **Archiving:** only changes with every task done are archived (`add-scenes`,
  `add-device-catalog-assets`). Changes whose only open tasks are owner or hardware steps
  stay open so the steps are not lost.
- **Deferred MVP tests and hardware tasks** stay deferred; no new test suites were written.
## 18g. Broad device support (2026-12-13)

The owner asked for many more supported devices: generic mechanisms first, and research on
the software and public protocol knowledge of the top 20 to 30 brands. The owner was not
available for questions; these decisions were made by the manager of the change
`add-broad-device-support` and can be revisited.

- **This changes a non-goal.** §1 said "we grow drivers deliberately, test-first". Broad
  support is now a goal, but only through mechanisms that keep unverified code away from
  hardware by default (next point).
- **Experimental drivers are off by default.** A driver written from notes, not confirmed on
  hardware, is `experimental`. It opens devices only after the user opts in under `[drivers]`
  in `config.toml`. Until then its devices show as `unsupported` with a hint that names the
  driver. A driver is promoted to `verified` only after a check on real hardware.
- **Data before code.** Most HID lighting protocols are "fixed packet, colours at fixed
  offsets, optional checksum". Those are described by protocol packs (TOML under
  `assets/protocols/`), not Rust. Code drivers are kept for protocols that negotiate at run
  time (VIA keyboards, Logitech HID++), for vendor libraries (NVAPI) and for networks.
- **OpenRGB as a bridge, not a dependency.** The `openrgb` bus is a client of an OpenRGB SDK
  server the user runs. It is off by default and covers devices Orlum has no driver for
  yet. This brings forward the "consume" half of §9; the server half stays planned.
- **Research method.** Public open-source projects first (OpenRGB with a licence check per
  file, liquidctl, libratbag, OpenRazer, HeadsetControl, QMK/VIA). Vendor installers were
  downloaded from vendor sites to a folder outside the repository, unpacked without running
  them, and inspected as data only (device tables, manifests, strings). No vendor binary was
  executed, decompiled or committed. Results: `docs/protocols/<brand>.md`.
- **No hardware was written to** while building this. Tests are golden bytes from the notes,
  recording transports and in-process fake servers.
- **SMBus (DRAM, motherboard SMBus, most partner GPU lighting) is still a later change.** The
  notes are written (`docs/protocols/smbus-dram.md`, `gpu-lighting.md`), but a wrong SMBus
  write can damage SPD data, so that bus needs its own safety design and PawnIO.
- **The owner's graphics card is a Gigabyte board** (PCI subsystem `1458:4183`), found from the
  Windows display adapter list.

## 18h. Device support round 2 (2026-12-13)

The owner asked for the device support that §18g left out, again with no questions back:
SMBus lighting through PawnIO, AMD cards through ADLX, Philips Hue, Gigabyte cards over NVAPI
I2C, and lighting for the owner's keyboard, now confirmed to be an **Aula F75**. Change:
`add-smbus-gpu-hue-devices`. Decisions, made by the manager of that change:

- **Nobody writing the change touched hardware.** No SMBus or I2C access, not even reads, and
  no HID writes. Every driver is experimental. Each bus has a read-only probe example and
  steps for the owner in `docs/hardware-inventory.md`.
- **One I2C trait, and detection cannot write.** SMBus hosts and GPU I2C masters share
  `orlum_drivers::i2c::I2cBus`. Detection gets the bus only through a read-only view that
  refuses writes before they are sent. The trait has no quick-write.
- **SMBus has two switches.** `[smbus] enabled = true` allows the read-only scan; `[drivers]`
  allows each driver to write. The scan is stricter than OpenRGB's: no quick-write, no SPD
  page select, no register-pointer write and no slot remap. Those moved into `open()`, or
  behind `[smbus] allow_remap`. SPD and paging addresses are never written. This supersedes
  the looser wording in §5 ("write only after the ID matches").
- **PawnIO is used if installed, never installed by us.** Its module files are not in the
  repository; the user (or later the release packaging) puts them next to the binary.
- **Gigabyte GPU detection does not use the published handshake**, because that starts with a
  write. Detection is the PCI subsystem vendor plus one plain read. The owner's card
  (`1458:4183`) is in no public table and gets a conservative default layout that
  `config.toml` can correct.
- **AMD goes through ADLX**, with vtable layouts taken from the public SDK headers. No
  Radeon card with lighting is on the owner's machine, so this is the least verified part.
- **Hue pairing is a daemon method** (`hue.pair`), because the service owns the data folder
  where the key is stored. The CLI repeats the call while the user walks to the bridge.
- **DTLS for Hue is an in-tree client** for one cipher suite, on RustCrypto primitives. A
  vendored OpenSSL would need Perl and NASM on every build machine.
- **The owner's receiver does not match the earlier notes.** A passive descriptor read shows
  20-byte reports (id `0x13`) on `ff02:0002` and an 8-byte feature report (id 6) on
  `ff04:0002`, so the 17-byte battery query and the 520-byte lighting frames in the notes do
  not apply to this unit. The notes and the pack were corrected.
- **SMBus got two independent reviews and a stricter gate.** The first review found that a
  blanket `experimental = true` would switch on SMBus writers, that Kingston FURY detection
  could write to an unverified address, that the bus lock was held per transfer only, and
  that DDR4 probes could run on a DDR5 machine. All were fixed before merging: SMBus drivers
  are enabled by name only, the memory generation is decided for the whole machine before any
  family probe, DDR5 module ranges are write-banned centrally unless the machine is
  positively DDR4, compound operations hold the global SMBus mutex, and the PawnIO module
  files are pinned by SHA-256 (PawnIO.Modules 0.2.12).
  The second review confirmed the fixes and added smaller points, also fixed: ENE
  identification is refused while another lighting tool runs and parks the register
  pointer; every transfer to `0x30`-`0x37` is refused, reads included; DDR4 needs all three
  SPD bytes to match; Kingston FURY frames are at least 2 s apart so the system SMBus mutex
  is not held most of the time. Left open, low: `PawnIOLib.dll` is not Authenticode-checked
  and is found through `%ProgramFiles%`; FURY and Corsair writes do not check for other
  running tools (their writes are volatile and use no shared pointer).
- **Patriot Viper and G.Skill beyond the ENE family are not implemented**; the notes do not
  give enough verified facts. PIIX4 port 1 is opt-in (`[smbus] piix4_aux_port`).
- **The installer protects the Hue key folder.** The data folder is readable by Users, so
  `orlumd install` creates `hue\` with an ACL for SYSTEM and Administrators only.
- **There is an AMD integrated GPU on the owner's machine** (`1002:13c0`), so ADLX
  enumeration was seen working once; AMD I2C lighting stays unverified.
- **The DTLS client's by-hand OpenSSL check is unconfirmed.** The helper that wrote it
  reported a successful run against `openssl s_server`; the manager's rerun got no answer
  from that server, and neither did OpenSSL's own client on the same machine, so the result
  says nothing either way. The in-process handshake tests pass.
- **Aula F75 lighting is a code driver** (`by_relay_keyboard`): multi-packet frames, a model
  query and colour grouping do not fit a pack. Only the live command `13 88` is sent; the
  flash-backed settings and palette commands and the unexplained 8-byte feature report are
  never sent. Models other than the F75 open battery-only until their key table is known.
- **OEM keyboard families (owner update).** Official software of Aula, MCHOSE, Akko,
  MonsGeek, Attack Shark, Epomaker, Royal Kludge, Ajazz, Weikav, Redragon and Machenike was
  downloaded outside the repository and read statically. The families and their coverage are
  in `docs/protocols/oem-keyboards.md`. Two families have drivers: the Compx/BY receiver
  (`by_relay_keyboard`, battery pack) and Rongyuan (`rongyuan_keyboard`, hardware modes
  only, because per-key writes land in the keyboard's stored profile). The cable protocol of
  the BY boards (`258a:010c`) and the other families are documented but not driven: their
  setting writes are flash-backed or their frames are not established. The research helpers
  for two brand groups failed twice each on the provider's rate limit and finished on a
  third, narrowed run; some download URLs were not recorded by the failed runs, so those
  notes name the vendor's download page and the file hashes.

## 18i. Device support round 3: SDK bridges and native families (2026-12-13)

The owner asked for vendor SDK bridges and, where possible, native Rust drivers for the largest
gaps, with no further questions. These decisions were made by the manager of the changes
`add-sdk-bridges` and `add-native-drivers-round-3` and can be revisited.

**SDK bridges**

- **The service never loads a vendor SDK.** The service runs as LocalSystem in session 0, where
  vendor SDKs do not work and where a vendor DLL would run with full rights. A bridge host runs
  in the user's session (`orlum bridge run`), loads the SDKs there and connects to the
  service over the existing pipe. The service never connects to a user process.
- **The host is one pipe connection.** There is no token. The service takes the caller's
  process, session and account from the pipe itself, accepts a host only from the active
  console session (service mode), and drops it when the connection closes or stops polling.
- **A supervisor and a worker.** Vendor DLLs can crash or hang. The worker process holds them;
  the supervisor restarts it with backoff, kills it when a bridge call hangs for 10 s, and
  leaves a bridge out after repeated abnormal exits.
- **Ownership: native first.** A bridge device is published only when no enabled native driver
  claims a device of that brand in the same kind group (`prefer = "native"`, the default).
  `[bridges.<name>] prefer = "bridge"` reverses it: the brand's native HID devices are
  released while the bridge is healthy. A device is never driven by both.
- **SDKs are loaded from the user's install,** by absolute path, with a restricted DLL search
  and an Authenticode signer check. No vendor DLL or header is in the repository. iCUE and
  Mystic Light need `[bridges.<name>] library` because no install location is documented.
- **Mystic Light is minimal and needs an elevated host** (`--allow-elevated`); autostart never
  elevates. Its SDK document is marked confidential and carries no licence, so only publicly
  documented function names are used.
- **No Wooting bridge.** The Wooting RGB SDK is plain HID with no vendor app, so a bridge would
  only compete with a native driver. Wooting keyboards are covered by protocol packs.
- **Chroma, GameSense and Logitech are class based.** Their SDKs address "the keyboard", not a
  device, so each bridge shows one device per class.
- **Rejected from the design review:** a new `yielded` device status. Native devices released
  to a bridge are removed and come back when the bridge is lost.
- **Not built:** the hint "state last set under the other id" (design D4).
- **Reviews.** The design and the hub, session check and host were each reviewed by Claude Opus;
  the findings were fixed before merging (the first code review found one way for a host to
  make the service grow without limit).
- **Nothing was run against vendor software.** Every bridge is experimental and off by default.

**Native families**

- **Corsair is code, not packs:** `corsair_bragi`, `corsair_commander_core`, `corsair_icue_link`,
  `corsair_legacy` and `corsair_hydro_platinum` (lighting only; no cooling command is ever
  sent). The legacy protocols need replies and counters that packs cannot express.
- **Older MSI boards** get a second detector, `msi_mysticlight_legacy`. The verified 761 path
  is unchanged, and a controller with the interface the verified driver uses is never claimed
  by the legacy driver.
- **LAN lights:** LIFX, WiZ, Yeelight, Kasa (legacy port 9999 only; KLAP and Tapo need account
  credentials and are reported `unsupported`) and Twinkly.
- **Pack format additions** were made only where several devices needed them: `direct.max_sum`
  (LED limiter for the Lian Li hubs) and the additions listed in `docs/protocol-packs.md`.
- **Left out, with the reason:**
  - Aqua Computer: lighting is part of the configuration report that also carries pump and fan
    settings; no volatile per-LED path is public.
  - EK-Loop Connect: effect packets only, and whether they are saved is unknown.
  - Deepcool, Phanteks, ASUS Ryujin II/III: no public lighting protocol.
  - Glorious mice: every documented path writes the stored profile.
  - Cooler Master ARGB controllers and Wraith Prism, older Lian Li hubs (USB control
    transfers), ROG Claymore, SteelSeries Rival 5 and Arctis Nova 3: no volatile path, or the
    sources disagree on whether a packet saves.
  - Razer Seiren V3 Mini: no lighting to support. The owner confirmed it has only the red/green mute LED, matching `docs/protocols/razer.md`; no capture needed.
  - Written as packs but held back after the author's own review found claims the sources do
    not support. Checked again on 2026-12-25, and most now ship with the doubtful parts removed
    (task 2.8): Sony DualSense and DualShock 4 over USB, ITE 829x, ITE 8291, the ITE and Clevo
    light bars, and Alienware AW410K / AW510K (per-key colours, no hardware modes). Where the
    sources left the interface or the report length open, the pack asks for the report the
    protocol needs (`output_report` / `feature_report` in the interface filter), so a device
    that is different is not opened.
  - Still held back, each for a reason a filter cannot solve: Lenovo Legion Go (the colour
    command is a profile write), Legion legacy per-key (the keyboard has to be asked for its
    layout, which needs a code driver), the Fifine microphones and the BM88 Pro (the command
    byte is the firmware-update trigger on the chip vendor's stock firmware) and the ITE 8297
    light bar (`048d:8297` is also the lighting controller of Gigabyte boards).
  - Not packable: Alienware AW-ELC zones, Lenovo Spectrum keyboards, Legion tower boards,
    AW3423DWF, and Bluetooth Sony controllers (CRC-32).
  - SteelSeries Apex Pro TKL, Apex 9 TKL and Apex 9 Mini: need a firmware-version probe.
  - Partner GPU lighting: waits for the I2C layer of round 2.
- **Helpers.** Research and packs were written by GLM models through T3 (at most three at a
  time because of provider rate limits), hard parts and reviews by Claude Opus. Helper commits
  carry the `Co-Authored-By: Claude Opus 5.5` trailer the brief asked for; the manager's own
  commits carry the trailer of the model that wrote them (Claude Fable 5.2).
- **No hardware was written to,** and no vendor software was installed or run.

## 18j. New product name: Orlum (2026-12-13)

The owner chose **Orlum** (or-LUM) as the new name for Lightsmith. It is short, invented, and
reads as "orbit of light": all of a user's devices around one hub. It does not lock the app into
lighting only.

Availability checked on 2026-12-13 (DNS records, not a registrar or trademark search):

- Domains: `orlum.app`, `orlum.dev`, `orlum.io`, `orlum.so` and `orlum.co` had no DNS records
  (likely free). `orlum.com`, `.net` and `.org` are registered.
- GitHub: the `orlum` user name belongs to a near-empty personal account, so the project will use
  an organisation such as `orlum-app` or `orlumhq`.
- crates.io: `orlum` is free.
- Web search found no company or product named Orlum (nearest: Oriolum, aerospace; Orum, sales
  software).

Rejected along the way: Lumentra (lumentra.com is a lighting photometry company), Halvoren (too
long), Ovan (`ovan.io` is a live product), and most four- and five-letter invented names (domains
taken).

Done on 2026-12-13, directly rather than as an OpenSpec change (owner request): crates,
binaries, the Windows service, the pipe, data folders, environment variables, UI, docs and the
app icon. `orlumd install` migrates an install made under the old name.

Not done yet:

- registering the domains and the GitHub organisation (owner);
- ~~renaming the GitHub repository~~ done: `spa5k/orlum`, and every link points at it;
- a formal trademark search (USPTO, EUIPO);
- ~~retaking the screenshots in `docs/images/`~~ done (`472cf2d`).

## 18k. Strict linting and the code-health plan (2026-12-15)

Owner request: a code-quality pass, strict linting, and a plan to make future work easier.

- **Lint policy:** clippy `pedantic` plus picked `nursery` and `restriction` lints are enforced
  (`-D warnings` in CI). Lints the code does not meet yet are **ratcheted**: counted per crate
  against `tools/lint-baseline.json` by `tools/lint-ratchet.ps1`, and the counts may only go
  down. The first baseline is 2,531 violations, down from 10,312 when everything was switched on
  (the rest were auto-fixed, fixed by hand, exempted in tests, or turned off with a reason).
- **ast-grep** rules (`sgconfig.yml`) enforce Orlum conventions clippy cannot see: no stdout in
  library crates, no per-crate error types, no `process::exit` in libraries, no blocking sleep
  in async code. Four more rules are ratcheted.
- **C#:** .NET analyzers in `Recommended` mode with warnings as errors; the app now has a
  global exception handler and no fire-and-forget task can end the process silently.
- **Plan:** the refactors from the review (shared driver helpers, allocation-free frame path,
  tracing spans, error sources, file splits, crate layering, app tests) are tasks in the
  OpenSpec change `improve-code-health`. Details: `docs/linting.md`.

## 18l. First alpha release (2026-12-25)

- **Version:** `0.1.0-alpha.1` in `Cargo.toml` and `ui/windows/Directory.Build.props`. The tag is
  `v0.1.0-alpha.1`; a tag with a `-` is published as a GitHub pre-release.
- **Dependencies** are current as of this date, including `mdns-sd` 0.23 and the test packages of
  the Windows app.
- **To release:** set the version in both files, merge to `main`, then push the tag. The workflow
  (`.github/workflows/release.yml`) checks the version, runs CI, builds the installer, installs and
  removes it once, and publishes it.
- **To try it first:** Actions > Release > Run workflow. It does the same and publishes nothing.
- **One download:** `Orlum-<version>-x64.msi` (project in `installer/`) and `SHA256SUMS.txt`. There is no
  zip. The MSI places the files; `orlumd install` and `uninstall --keep-files` do the rest.
- **WiX stays on 5.0.2:** from version 6 its binaries come under a separate paid-maintenance agreement
  that the owner has not accepted.
- **Updates:** `orlum update` and Settings > Updates install the newest GitHub release (`docs/cli.md`). The
  file name of the MSI and the `v<version>` tag are what they look for, so keep both.
- **Signing** the MSI is what would remove the SmartScreen warning. Not done yet.
- **Kept small** (openspec change `windows-installer`): link-time optimisation and no symbols in the
  Rust programs, and only the WinUI part of the Windows App SDK in the app.
- **After tagging:** run `docs/release-checklist.md` on a clean Windows 11 machine. `v0.1.0`
  waits for that.

## 18m. Logitech and Razer settings (2026-12-25)

Owner request before the alpha: go through the vendor software, list the devices and what they can
do beyond lighting (such as the Superlight's extras), and support it.

- **Logitech** (`logitech_hidpp`): settings come from the features each device reports, not from a
  list of models. See `docs/protocols/logitech.md`.
- **Razer:** 77 more mice (36 with lights) and 34 more keyboards and laptops (lighting), settings
  for 120 devices. See `docs/protocols/razer.md`.
- **The vendor programs were only read, never run,** and nothing from them is in the repository.
- **Not confirmed on hardware:** the owner has none of these devices, so all of it stays
  `experimental`.
- **Second look** (three DeepSeek runs over the vendor data and the open-source drivers): each
  finding was checked against the source. It led to the mouse lights, five Logitech fixes and
  four corrected Razer names.
- **Next, with a known protocol:** Logitech per-key lighting (`0x8080`, `0x8081`), more than one
  device on a Logitech receiver, newer Logitech headsets, Razer speed stages and game mode.
- Details and what is left out: openspec change `add-logitech-razer-features`.

## 19. Open questions

1. ~~What RGB hardware do you own?~~ Answered: see `docs/hardware-inventory.md`.
2. ~~Compx receiver, Mystic Light default, NVML, microphone process, replay, starter
   scenes, art licensing~~ Answered: see §18e.
3. ~~`Lightsmith.Samples` and `Lightsmith.SamplesPro`~~ Deleted (2026-12-25). They are in the
   history from `5d144b5`. `Orlum.Design` is deleted too.
4. ~~The repository slug used by `support report`~~ Answered (2026-12-15): the repository was
   renamed to `spa5k/orlum` (GitHub redirects the old name); every link now uses it.
5. ~~GitHub Actions is not starting jobs~~ It runs again since 2026-12-25.
6. **Owner checks still open:** see the unchecked tasks in `add-zone-resize-cli`,
   `add-device-support-kit` and `redesign-windows-ui`
   (installed-service upgrade, hardware checks, GitHub labels, accessibility settings).
7. **Left open in the archived MVP changes** (archived 2026-12-25 because the work is in use; each
   `tasks.md` in `openspec/changes/archive/` still shows the open tasks): end-to-end tests that
   drive the real binaries and the installed service, an MCP test over a restarting daemon, tests
   that compare `docs/agents.md` with the code, the LampArray contention checks (no such device
   here), a WLED controller on real hardware, and branch protection on `main`.
