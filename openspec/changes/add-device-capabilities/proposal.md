# Proposal

## Why

Lightsmith only models lights. The approved UI design (`ui/windows/Lightsmith.Design`) is a device app: battery and connection on the mouse and headset, pointer speed, polling rate and button mapping, sidetone and equalizer, microphone gain/mute/monitoring, auto power-off, fans, temperatures, load and firmware version. None of that has a model, an IPC method, a CLI command or an MCP tool, so the redesigned pages would have nothing real to show. docs/PLAN.md §1 even lists fan control and sensor monitoring as non-goals; §18d reverses that for reading, and keeps writing to fans out for now.

This change adds the **model and plumbing** for non-lighting capabilities, proves it end to end on virtual devices and on the readings that need no protocol research, and is honest that most of the owner's peripherals need protocol work (through `add-device-support-kit`) before their pages fill in.

## What Changes

- **Properties: capability descriptors.** Every device can publish a list of `PropertySpec` (`id`, `group`, `label`, `access`, `type`, range/options, `unit`, `volatile`, `persistence`). UIs, the CLI and agents render and validate from the descriptors, exactly as they already do for effect `ParamSpec`. Well-known ids are fixed in `openspec/config.yaml` (`battery.level`, `pointer.dpi`, `audio.sidetone`, `mic.mute`, `fan.<n>.rpm`, `temp.<name>`, …).
- **IPC:** `properties.get`, `properties.set`, notification `property.changed`; device records gain `properties`, `model` and `firmware_version` (the `model` field is specified by `add-device-catalog-assets`; this change only fills `properties` and `firmware_version`).
- **Driver trait:** optional `properties` / `read_properties` / `write_properties` on `Device`, run on the device's own worker like every other device call.
- **New device kinds** `microphone` and `system`; **new bus** `os` for readings that come from Windows or a vendor library rather than a device protocol.
- **First real data (no protocol research needed):**
  - `os:0000:0000:host` ("This PC", kind `system`): processor load and memory load from Windows.
  - `os:<vid>:<pid>:gpu<n>` (kind `gpu`): temperature, load, fan speed and memory use through NVML when the NVIDIA driver is installed.
- **Virtual devices** gain properties (mouse: battery, DPI, polling rate, buttons; a new virtual headset: battery, sidetone, EQ, mic, auto-off; a virtual system with synthetic sensors) so the UI and tests work without hardware.
- **CLI:** `lightsmith prop list|get|set`; `watch --events property.changed`.
- **MCP:** `get_properties` (read-only) and `set_property` (rate limited), so agents have parity.
- **Safety rules for writes:** descriptors mark what is stored in the device's own memory; button mapping can never leave a pointing device without a primary click; fan duty is read-only in this change.
- **A hardware reality table** (design D9) saying, per owner device, what is realistic now and what needs captures.

### Out of scope

- **Any vendor protocol for the SC900 Pro, HyperX Cloud Alpha Wireless, Razer Seiren V3 Mini or the Compx receiver.** Each becomes its own driver change once its protocol is known (see design D9); this change ships no such driver.
- **Fan control** (writing duty or curves) and **motherboard sensors/fan speeds**: they need Super I/O access through PawnIO, which has no change yet. Later change `add-fan-control`.
- **Processor temperature** (needs kernel-level access on AMD; same dependency).
- Firmware updates. Never in scope (docs/PLAN.md §1).
- Per-key remapping macros, DPI stage lists, onboard profile slots, EQ curve import.
- Putting properties into scenes.
- The Windows pages that show all this (`redesign-windows-ui`).

## Capabilities

### New Capabilities
- `device-properties`: the property model, driver hooks, IPC methods and notification, persistence, CLI and MCP parity, write safety rules, virtual-device coverage.
- `system-sensors`: the `os` bus, the "This PC" and GPU sensor devices, their polling and failure behaviour.

### Modified Capabilities
<!-- None. device-model, ipc-protocol, cli, mcp-server and virtual-devices are extended additively through the two new capabilities. The mvp-05 statement that the MCP server has exactly six tools is superseded by the tool list in device-properties (see design D7). -->

## Impact

- **`lightsmith-core`:** `PropertySpec`, `PropertyAccess`, `PropertyPersistence`; `DeviceKind::{Microphone, System}`; `DeviceInfo` optional fields.
- **`lightsmith-drivers`:** `Device` trait methods with defaults; virtual device properties; new module `os/` (host and NVML devices) behind feature `os-sensors` (`cfg(windows)`).
- **`lightsmith-engine`:** worker polling and write commands, property cache, `state.toml` `properties` table, handlers, broad-selector rule for devices without zones.
- **`lightsmith-proto`, `lightsmith-client`, `lightsmith-cli`, `lightsmith-mcp`:** new types, client methods, commands and tools.
- **New dependency (to be confirmed by task 1.1):** `nvml-wrapper` (MIT/Apache-2.0) loading the system's `nvml.dll` at run time. No NVIDIA code is shipped.
- **Config:** new `[sensors]` section (`enabled`, `nvml`, `interval_ms`).
- **Docs:** `docs/protocol.md`, `docs/cli.md`, `docs/agents.md`, `docs/supported-devices.md` (a properties column), `docs/writing-a-driver.md` (property hooks).
- **Dependencies:** none on other phase 2 changes. `add-device-catalog-assets` uses the two new kinds; `redesign-windows-ui` consumes everything here. `add-device-support-kit` is how the missing protocols get discovered.
