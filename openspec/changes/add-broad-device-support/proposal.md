# Proposal

## Why

Lightsmith drives one real lighting controller (MSI Mystic Light), plus LampArray and WLED.
The owner asked (2026-12-13) for support of many more devices, using generic mechanisms, by
studying the software and public protocol knowledge of the top 20 to 30 PC peripheral and
component brands. Writing one Rust driver per device does not scale to that. Most RGB devices
follow a small number of patterns, so data and a few generic drivers can cover hundreds of them.

Nothing added here can be tested on hardware by the people writing it: the owner's machine has
six HID devices and one GPU. So every new driver must be off until a user opts in.

## What Changes

- **Driver gating.** Every detector declares a stability: `verified` or `experimental`. A new
  `[drivers]` section in `config.toml` (`experimental`, `enable`, `disable`, `user_packs`)
  decides which drivers may open devices. Experimental drivers are off by default. A device
  that only a switched-off driver claims is published with status `unsupported` and a hint that
  names the driver and the config line that turns it on. Nothing is written to it.
- **Protocol packs.** A data-driven HID driver. A pack is a TOML file under `assets/protocols/`
  that lists devices (VID, PID, kind, zones) and describes packets as byte templates: literal
  bytes, parameters, colour data, counters and a checksum. Packs describe direct frames,
  optional hardware modes and read-only properties (battery and similar). Packs are compiled
  into the drivers crate; users may add their own under `<data_root>\protocols\` when
  `user_packs = true`. Adding a device that speaks a known protocol needs a data change only.
- **Generic HID drivers** (code, experimental): `qmk_via` for any keyboard that exposes the VIA
  raw HID interface, and `logitech_hidpp` for Logitech devices that speak HID++ 2.0.
- **OpenRGB bridge** (`openrgb` bus, off by default): Lightsmith connects to an OpenRGB SDK
  server as a client and publishes its controllers as Lightsmith devices.
- **GPU lighting** (experimental): NVIDIA illumination zones through the driver's own
  `nvapi64.dll`, loaded at run time; board-partner I2C protocols where the notes allow.
- **Network lights** (experimental, each off by default): Govee LAN, Elgato Key Light and
  Nanoleaf.
- **Brand protocol notes.** `docs/protocols/<brand>.md` for each analysed brand: device tables,
  transports, packet layouts, sources with licence tags, and confidence.
- **Catalog entries** in `assets/devices/` for devices that gain a driver, and for the owner's
  devices.
- **CLI:** hidden developer command `lightsmith dev pack check [path]` validates packs.
- **Docs:** `docs/supported-devices.md` lists every driver and pack with its stability;
  `docs/PLAN.md` records the decisions.

### Out of scope

- Writing to any real device while developing this change. Verification is by golden packets
  and by the owner later.
- SMBus / PawnIO access (DRAM and motherboard SMBus controllers). The notes are written; the
  bus is a later change with its own safety design.
- Saving to device flash, firmware updates, fan or pump control.
- Philips Hue entertainment streaming (needs DTLS-PSK).
- Per-key layouts (key names and positions) for pack keyboards; matrix zones are plain grids.

## Capabilities

### New Capabilities
- `driver-gating`: driver stability levels and the `[drivers]` config section.
- `protocol-packs`: the pack file format, loading, validation and the pack device driver.
- `generic-hid-drivers`: the `qmk_via` and `logitech_hidpp` drivers.
- `openrgb-bridge`: the OpenRGB SDK client bus.
- `gpu-lighting`: GPU lighting through vendor libraries.
- `network-lights`: Govee, Elgato and Nanoleaf LAN drivers.
- `brand-protocol-notes`: the brand research notes and their rules.

### Modified Capabilities
<!-- None. windows-ui is not changed: the UI already shows unsupported devices with their hint. -->

## Impact

- **`lightsmith-drivers`:** `Detector::stability`, `DriverGate`, `Bus::gate`, gated detector
  lookup; new modules `hid/pack/`, `hid/qmk_via.rs`, `hid/logitech_hidpp/`, `net/openrgb/`,
  `net/govee.rs`, `net/elgato.rs`, `net/nanoleaf.rs`, `os/nvapi.rs`; `build.rs` embeds packs.
  New dependency: `toml` (already in the workspace).
- **`lightsmith-engine`:** `[drivers]`, `[openrgb]`, `[govee]`, `[elgato]`, `[nanoleaf]` config
  sections; the open path uses the gated lookup.
- **`lightsmith-cli`:** `dev pack check`.
- **Shared contracts (`openspec/config.yaml`):** new bus name `openrgb`; new config sections;
  new error reason `experimental_disabled`. No IPC method or wire shape changes.
- **Users:** more devices appear. Those with an experimental driver show as `unsupported` with
  an opt-in hint until the user enables the driver.
