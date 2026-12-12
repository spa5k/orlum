# Design

## Context

The device model (`crates/lightsmith-core/src/device.rs`) has zones, modes and lighting `caps`. Effects already describe their parameters with `ParamSpec`/`ParamValue` and the Windows app generates editors from them (`add-windows-ui` `ParamEditor`). Each device has one worker thread with an ordered command queue (docs/PLAN.md §18b #7). The owner's hardware is listed in `docs/hardware-inventory.md`. The design sample's mock data (`ui/windows/Lightsmith.Design/State.cs`) is the list of things the pages want to show. Contract names: `openspec/config.yaml` "Properties".

## Goals / Non-Goals

**Goals:** one small, uniform model that covers every non-lighting control in the approved design; UIs render it without per-device code; real data for the two pages that need no research (System health, Graphics card readings); everything testable on virtual devices.

**Non-Goals:** vendor protocols; fan control; a typed Rust API per capability (a `Battery` trait, a `Dpi` trait, …).

## Decisions

### D1. Flat properties with descriptors, grouped by capability
A capability is a **group** of properties (`battery`, `connection`, `pointer`, `buttons`, `audio`, `microphone`, `power`, `fans`, `sensors`). A device publishes `properties: [PropertySpec]`; a client that knows a group renders a tailored section (a battery pill, a DPI slider, an EQ), and a client that does not can still render a generic row from the descriptor.

```json
{"id":"pointer.dpi","group":"pointer","label":"Pointer speed","access":"read_write",
 "type":"number","min":400,"max":6400,"step":400,"unit":"dpi",
 "volatile":false,"persistence":"device"}
```
Values are `ParamValue` restricted to `bool`, `number` and `enum` (enum values are strings). The wire field is named `properties`, not `capabilities`, because `caps` (IPC) and `capabilities` (MCP `list_devices`) already mean the lighting caps.
*Alternative:* typed capability objects per group (`{"battery":{"level":78,"charging":false}}`). Rejected: every new control would be a protocol and client change, and generic rendering would be impossible.
*Alternative:* new `ParamValue` variants (text, point lists). Rejected for now: firmware version is a device field (D2), EQ bands and buttons are several numeric/enum properties, and fan curves are out of scope.

### D2. Device record fields
`firmware_version` (optional string) sits on the device record because it is static text, not a control. `model` is defined by `add-device-catalog-assets`. All additive; old clients ignore them.

### D3. Well-known ids and conventions
Ids are lower-case, dot-separated, stable, and listed in `config.yaml`. Rules:
- Percentages are `number` with `unit: percent`, 0–100. Temperatures are °C. Battery level is 0–100.
- Indexed families use a number segment (`buttons.3.action`, `fan.1.rpm`, `audio.eq.band4`); the descriptor's `label` carries the human name ("Back side button", "Rear fan", "1 kHz").
- Enum options carry `{value, label}`; `value` is stable snake_case, `label` is plain English for display. Localisation is a UI concern keyed on `id` + `value`.
- `label` is always present, so a generic client never shows a raw id.
- A driver whose control matches a well-known id's meaning MUST use that id; otherwise it adds its own id under the right group prefix.

### D4. Driver hooks, on the worker
```rust
trait Device {
    fn properties(&self) -> Vec<PropertySpec> { vec![] }
    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> { Ok(vec![]) }
    fn write_properties(&mut self, values: &[(String, ParamValue)]) -> Result<()> { Err(unsupported) }
    fn property_poll_interval(&self) -> Option<Duration> { None }
}
```
All four run on the device's worker thread, queued through the same ordered command queue as mode changes, so a property write can never interleave with a frame or another report. The engine validates against the descriptor (type, range, step, options, access) before the driver sees a write, so drivers only handle protocol.

### D5. Reading, caching and notifications
- The engine keeps the last read value of every property per device.
- `properties.get` answers from the cache when the value is younger than the device's poll interval (or the device has none), otherwise it queues a read and waits (bounded by the request timeout). Properties the device could not read are listed in `unavailable`, not failed as a whole.
- Volatile properties are polled at `property_poll_interval` (driver default; floor 1 s) **only while at least one subscriber has named `property.changed`**; otherwise nothing wakes the device. This matters for wireless devices and matches the "no polling storms" goal (PLAN §1). Calling `events.subscribe` again replaces the connection's event list, which is how a UI stops polling when its window is hidden (task 3.2 confirms the current behaviour and makes it so if it is not).
- `property.changed {id, values}` carries only changed values. Non-volatile changes (a write, a physical DPI button press the device reports) go to every subscriber of the event; volatile ones are coalesced to at most one notification per device per second and go only to subscribers that named the event explicitly. Under queue pressure, `property.changed` is dropped before anything else, like `FramePreview` was planned to be (PLAN §18b #15).

### D6. Writing and persistence
`properties.set {selector, values}` uses the same selector resolution and the same per-device outcome shape as `state.*`. Per device it is all-or-nothing: if any value is invalid for that device the device gets `failed` with `invalid_params` and nothing is sent. Under a broad selector, devices lacking any of the named properties are `skipped`.
`persistence` tells everyone where a value lives:
- `device` — the device stores it (DPI, button map). Nothing is saved by Lightsmith; the UI can say "saved on the mouse".
- `daemon` — the device forgets on power loss; the engine records the value in `state.toml` under the device's `properties` table and reapplies it after open and after resume.
- `none` — momentary (mic mute that follows a physical switch).
Standalone mode never writes `state.toml`, as before.

### D7. CLI and MCP parity
- `lightsmith prop list [<selector>]` (descriptors and current values), `prop get <selector> [<id>...]`, `prop set <selector> <id>=<value>...`. Values parse by the descriptor's type (`true/false/on/off`, numbers, enum values). `watch --events property.changed` streams readings.
- MCP `get_properties {selector?, ids?}` (read-only hint) and `set_property {selector, property, value}` (one property per call; shares the existing 10 calls/s session bucket). Tool descriptions list the well-known ids. The mvp-05 statement "exactly six tools" is superseded: the tool list is now the mvp-05 six plus the tools named in `config.yaml` "MCP (phase 2)". `list_devices` gains a `properties` summary (ids only) per device.

### D8. Write safety rules
1. **Primary click is protected.** A write to `buttons.*` on a `mouse` that would leave no button mapped to `click` is rejected by the engine (`invalid_params`, reason `out_of_range`, hint explains). The check uses the current cached map plus the write.
2. **Fans are read-only here.** `fan.<n>.duty` is published `read` in this change. Fan control waits for a change that defines floors, failsafes and what happens when the daemon dies.
3. **No hidden flash writes.** A driver may only store to device memory for properties it declares `persistence: device`.
4. **Firmware is never a property.**
These are engine- or review-enforced, not agent policy; agent policy stays advisory.

### D9. The owner's hardware: what is realistic, honestly

| Device (id prefix) | Page | Realistic in this change | Needs research first |
| --- | --- | --- | --- |
| This PC (`os:0000:0000:host`) | System health | Processor load, memory load (Windows APIs, unprivileged) | Processor temperature (kernel access on AMD via PawnIO), motherboard temperature |
| Gigabyte RTX 5070 Ti (`os:10de:…:gpu0`) | Graphics card, System health | Temperature, load, fan speed (%, and rpm if NVML reports it), memory use via NVML | Fan control and "rest when cool"; lighting (OpenRGB drives Gigabyte cards over I²C; needs the SMBus/NVAPI work and a GPL-2.0-or-later check of the upstream files) |
| MSI MAG X870E Tomahawk (`hid:0db0:0076`) | Cooling & lights | Lighting only (done) | Fan speeds, fan control, board temperature: Super I/O chip via PawnIO `LpcIO`. The chip model on this board is **not verified** |
| HyperX Cloud Alpha Wireless (`hid:03f0:098d`, vendor page `0xff43`) | Headset | Nothing yet | Battery, auto power-off, sidetone: **documented** by HeadsetControl for exactly VID `03f0` PID `098d`, under GPL-3.0-or-later (task 6.2 below). Mic mute state and equalizer: **not covered** by that source; unknown whether the device stores an equalizer or the vendor app does it in software |
| SC900 Pro mouse (`hid:093a:522c`, Pixart, vendor pages `0xff00/0xff01/0xff05`) | Mouse | Nothing yet | Everything (battery, DPI, polling rate, buttons, sleep). **No public protocol documentation is known to us.** First customer of `add-device-support-kit` |
| Razer Seiren V3 Mini (`hid:1532:056a`) | Microphone | Nothing yet | Its HID interface exposes only consumer controls. Gain and mute are standard USB Audio controls owned by Windows, reachable through the capture endpoint; the endpoint maps to the HID device by container id (**verified**, task 6.1 below). Whether the LocalSystem service may set them: **provisional go, owner check pending**. Monitoring and noise reduction: **unknown** |
| Compx 2.4G receiver (`hid:3554:fa09`) | Keyboard | Nothing yet | Confirmed by the owner as their **keyboard's** wireless receiver. Protocol unknown; vendor page `ff02`/`ff04` collections are the place to start; first target for the device support kit |
| USB Audio (`hid:0db0:cd0e`) | — | Not planned | — |
| A keyboard | Keyboard | Virtual keyboard only | The owner has no keyboard with a known lighting protocol on the inventory |

#### Task 6.1: Seiren V3 Mini through the Windows audio endpoint

- **Verified (read-only, as a normal user, 2026-12-12):** the USB composite device, its HID
  consumer-control collection, its `MEDIA` node and the capture endpoint
  "Microphone (Razer Seiren V3 Mini)" all report the same `DEVPKEY_Device_ContainerId`. So a
  driver can pair the HID device (`hid:1532:056a`) with its audio endpoint by container id,
  without matching names. Nothing was read from or written to the endpoint's volume or mute.
- **Known (documentation):** a USB Audio Class microphone exposes gain and mute as Feature Unit
  controls; Windows presents them as the endpoint's `IAudioEndpointVolume`
  (`GetMasterVolumeLevelScalar`/`SetMasterVolumeLevelScalar`, `GetMute`/`SetMute`, plus
  `GetVolumeRange` in dB). Endpoint volume is a per-endpoint, machine-wide setting, not a
  per-user one, and the MMDevice API (`IMMDeviceEnumerator`) is plain COM that does not need an
  interactive desktop.
- **Owner check (not run; needs the service as LocalSystem):** that `IMMDeviceEnumerator` sees
  the capture endpoint from session 0 and that `SetMasterVolumeLevelScalar`/`SetMute` take
  effect and show in the Windows sound settings. This cannot be run from a user session.
- **Provisional decision: go.** `mic.gain` (percent, mapped onto the endpoint's dB range) and
  `mic.mute` come from the endpoint volume in the service, paired by container id. **On no-go**
  (the owner check fails), microphone gain and mute belong in the per-user UI process, which
  sets them through the same API in the user's session, and the service publishes no `mic.*`
  properties for this device. `mic.monitor` ("Listen to this device") and noise reduction stay
  unknown; noise reduction is probably done in Razer's software, not in the device.

#### Task 6.2: HyperX Cloud Alpha Wireless, desk research

- **Project:** HeadsetControl, `https://github.com/Sapd/HeadsetControl`.
- **File:** `lib/devices/hyperx_cloud_alpha_wireless.hpp` at commit
  `00b117333f12d641a07a963aa4c21564945c835a` (default branch head on 2026-12-12; the file last
  changed in `d4fb352721a715aefc07968be30225cc5a7e554f`).
- **Licence:** GPL-3.0-or-later. The repository `license` file is the GPL v3 text, the README
  says "Released under GPL v3", and the program notice (`cli/main.cpp`) reads "either version 3
  of the License, or (at your option) any later version". The device file itself carries no
  licence header, so the project notice applies. This is compatible with Lightsmith's
  GPL-3.0-or-later; it is **not** an OpenRGB file, so `AGENTS.md` has no porting rule for it
  yet. Porting needs the owner's approval and a matching rule (attribution line, commit).
- **PID `098d`:** covered explicitly (`VENDOR_HP = 0x03f0`, `SUPPORTED_PRODUCT_IDS { 0x098d }`).
- **Features documented there:** battery status (percent), inactive time (auto power-off),
  sidetone, voice prompts. **Not covered:** microphone mute state, equalizer, charging state.
- Nothing was ported or copied in this change.

#### Task 6.4: follow-up driver changes to open (one per device)

| Change | Device | Properties | Source of truth | Depends on |
| --- | --- | --- | --- | --- |
| `add-hyperx-cloud-alpha-wireless` | HyperX Cloud Alpha Wireless | `battery.level`, `power.auto_off_minutes`, `audio.sidetone` | HeadsetControl (GPL-3.0-or-later, above) once the owner approves a porting rule; otherwise a capture | Owner decision on porting from HeadsetControl; a confirming capture from `add-device-support-kit` |
| `add-seiren-mic-endpoint` | Razer Seiren V3 Mini | `mic.gain`, `mic.mute` | Windows Core Audio endpoint (no device protocol) | Owner LocalSystem check (task 6.1); no capture needed |
| `add-sc900-mouse` | SC900 Pro mouse | battery, DPI, polling rate, buttons, sleep | None known | Capture from `add-device-support-kit` |
| `add-compx-keyboard-receiver` | Compx `3554:fa09` keyboard receiver | battery, connection, lighting if any | None known | Capture from `add-device-support-kit` |
| `add-msi-board-sensors` | MSI MAG X870E Tomahawk | `fan.<n>.rpm`, `fan.<n>.duty`, `temp.<name>` | Super I/O datasheet / PawnIO `LpcIO` | Verifying the board's Super I/O chip model |

Consequence: after this change, System health and the Graphics card readings are real, virtual devices exercise everything else, and the Mouse, Headset and Microphone pages show the honest "not supported on this device yet" state from `redesign-windows-ui` until their driver changes land.

### D10. The `os` bus
A bus like any other (`Bus::scan` yields candidates; a detector opens them), compiled under `cfg(windows)` + feature `os-sensors`, enabled by `[sensors] enabled = true` (default true; `nvml = true`; `interval_ms = 2000`, floor 1000).
- **Host:** `GetSystemTimes` deltas for processor load, `GlobalMemoryStatusEx` for memory. Works as LocalSystem and as a user. Device name from the registry `BaseBoardProduct`/`SystemProductName` ("This PC" fallback).
- **NVIDIA GPU:** `nvml.dll` loaded from the system directory at run time; absent or failing to initialise → no GPU device, one info log, no warning to the user. One device per GPU index; id `os:10de:<pci device id>:gpu<n>`; name from NVML.
- **NVML route (task 1.1, decided):** no wrapper crate. `nvml.dll` is loaded with the `windows`
  crate the drivers already depend on (`LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, then
  `GetProcAddress` for the dozen entry points used), so there is no new dependency and
  `cargo deny` is unaffected. Searching `System32` only keeps a planted `nvml.dll` in the working
  directory or on `PATH` from being loaded into a LocalSystem service. The function signatures are
  declared from NVIDIA's public NVML API reference; no NVIDIA header or binary is copied or
  shipped. Why this is acceptable under GPL-3.0-or-later: `nvml.dll` is part of the installed
  NVIDIA display driver, a component of the system the program runs on, loaded at run time and
  never distributed with Lightsmith; GPLv3 section 1 excludes such System Libraries from the
  Corresponding Source, and the owner's vendor-library rule in `config.yaml` allows using it.
  Optional entry points (fan count, fan rpm) may be missing in older drivers; the GPU device then
  publishes only the readings that work at open. Verified with
  `cargo run -p lightsmith-drivers --example sensors-probe` (read-only) on the owner's machine:
  GPU temperature, load, memory use and three fans were read.
- These devices have no zones. `state.*` broad selectors and `profiles.save` skip zoneless devices silently (contract in `config.yaml`), so `lightsmith color all red` does not start reporting `skipped` for "This PC".
- When a lighting driver for the same physical GPU exists later, the two records must merge into one device. Out of scope; noted so ids are not relied on to be permanent for `os:` GPUs (documented in `docs/protocol.md`).
*Alternative:* a separate `sensors.*` API. Rejected: a second model for the same idea; pages would need two code paths.
*Alternative:* LibreHardwareMonitor. Rejected: .NET, MPL-2.0, and it brings its own kernel driver story.

## Risks / Trade-offs

- **The model ships before most devices can use it** → virtual devices and the two `os` devices prove it; D9 sets expectations; the UI never shows mock data.
- **NVML packaging** → owner rule (config.yaml, "Vendor and system libraries"): using vendor libraries is explicitly allowed. `nvml.dll` is loaded from the system at run time and nothing NVIDIA-owned is redistributed. Task 1.1 records the wrapper crate's licence; it does not gate the GPU device.
- **Polling wakes wireless devices and drains batteries** → poll only while subscribed (D5); driver-chosen intervals; battery typically 60 s.
- **A generic `set` is a wide door** → descriptor validation in the engine, `persistence` shown to users, D8 rules, all writes attributed in `daemon.status` like lighting changes.
- **Enum labels in English in the daemon** → acceptable for now; ids/values are the localisation keys.
- **`os` GPU ids may change when merged with a lighting device** → documented; scenes do not reference zoneless devices.
