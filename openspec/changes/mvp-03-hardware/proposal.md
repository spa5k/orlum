# Proposal

## Why

After mvp-02, Lightsmith runs end to end (the `lightsmithd` Windows service, IPC, CLI)
but only against `virtual` devices. Phase P2 (docs/PLAN.md §15) needs the owner's real
lights to respond to `lightsmith color`: USB HID peripherals and WLED strips on
Windows 11. It also needs Lightsmith to warn when another RGB app or Windows Dynamic
Lighting is competing for the same hardware (§12, §18b item 14). Without these warnings,
a "broken" device is usually a silent conflict. Per the owner's decision (§18c),
Lightsmith also offers a one-command way to take LampArray devices back from Windows
Dynamic Lighting.

## What Changes

- Add the **HID bus** to `lightsmith-drivers`, built on `hidapi` with the
  `windows-native` backend, driven from the `lightsmithd` service (LocalSystem,
  session 0):
  - Enumerate HID interfaces and merge the interfaces of one physical device into one
    candidate.
  - Give each device a stable id `hid:<vid4>:<pid4>:<discriminator>` using mvp-01's
    discriminator derivation: the serial, else a hash of the container ID or USB port
    chain, plus `#<n>` for identical siblings.
  - Detect hotplug through `CM_Register_Notification` (works in a service with no
    window), followed by a debounced rescan (about 500 ms).
  - Classify open failures into the core `DeviceStatus` values (`access_denied`,
    `busy`, `error`). Affected devices stay listed with a hint and are never dropped
    silently.
  - Register detectors in one explicit `HID_DETECTORS` table.
- Extend mvp-01's **golden-packet test harness** for HID:
  - A `HidTransport` implementation of the mvp-01 `Transport` trait.
  - A `pcap2golden` example that turns USBPcap captures into mvp-01's golden file
    format.
- Add a **generic HID LampArray driver** (usage page 0x59). It reads attributes and
  per-lamp attributes, sends multi-lamp updates, and turns autonomous mode off on
  acquire and back on at release. A **Dynamic Lighting spike gates it**. The spike runs
  from the service context (LocalSystem, session 0) as well as from an interactive
  process, has explicit pass/fail criteria, and also verifies the registry values that
  the fix command writes. If contention fails, LampArray devices are still listed,
  marked `unsupported` while Dynamic Lighting is on, with a hint to run the fix command.
- Add **1–3 vendor-specific HID drivers** for hardware the owner has. They are specified
  by generic per-driver acceptance criteria. Choosing them is an explicit blocking task
  that waits for the owner's hardware list. Ports from OpenRGB are allowed only from
  upstream files tagged `GPL-2.0-or-later` (Lightsmith is GPL-3.0-or-later; translating
  to Rust does not change that rule), with attribution headers. Anything else is
  reimplemented from protocol docs or captures.
- Add a **WLED network driver**, driven from the service:
  - Discovery through mDNS (`_wled._tcp`) plus manual hosts in `config.toml`.
  - Ids `net:0000:0000:<mac12>` (discovered) or `net:0000:0000:h<hash>` (manual).
  - LED count and segments read through the JSON API.
  - Realtime frames streamed over DDP (UDP 4048), with a keepalive below the WLED
    realtime timeout.
  - WLED's own state restored on release.
  - Defined offline and recovery behavior.
  - A Windows Firewall rule for inbound mDNS, added by `lightsmithd install` and removed
    by `uninstall`.
- Add **conflict detection** for vendor RGB software running (by process and service
  name, across all sessions) and for Windows Dynamic Lighting being enabled:
  - Dynamic Lighting is a per-user (HKCU) setting. The service reads it from the hive
    of the user signed in at the active console session (`HKEY_USERS\<SID>`), and
    follows session changes.
  - The results come from the existing `diagnostics.conflicts` IPC method.
  - `lightsmith devices` shows them in the contract's `warnings` array.
  - Detection only reads. It never kills or changes anything.
- Add the **`lightsmith fix dynamic-lighting --yes`** command. It runs in the user's own
  context (no daemon needed) and turns off Windows Dynamic Lighting control for the
  current user, using the registry values the spike verified. Without `--yes` it exits
  2 with a hint and never prompts. If the values cannot be changed reliably, it prints
  the exact manual steps and exits 8 (`unsupported`).

### Out of scope

- SMBus/I²C, PawnIO, motherboard and DRAM lighting (the second post-MVP change).
- Raw USB devices through `nusb` (WinUSB-only controllers).
- E1.31/sACN, Art-Net and the WLED UDP realtime protocols other than DDP.
- OpenRGB SDK compat server and OpenRGB import (post-MVP).
- Effects, profiles, state.toml persistence and the canvas (mvp-04). On-exit behavior
  and suspend/resume reapply (mvp-02).
- MCP, agent tooling and release packaging (mvp-05). Native UIs, MSI and code signing.
- **Proper Dynamic Lighting takeover (post-MVP future work).** The tray app registers
  as Windows' ambient/background lighting controller (MSIX package identity plus the
  `com.microsoft.windows.lighting` AppExtension) and proxies LampArray devices to the
  service, so Windows hands control to Lightsmith cleanly instead of being switched
  off. The MVP only detects and offers the registry fix.
- Re-enabling Dynamic Lighting from the CLI (users turn it back on in Settings).
- Linux and macOS hotplug, udev rules and IOHIDManager. The code stays behind `cfg` and
  traits so they can be added later.
- Firmware updates and writes to device flash, except an explicit `save_to_flash`, which
  no driver in this change implements.

## Capabilities

### New Capabilities
- `hid-devices`: HID bus enumeration, interface merging, stable HID device ids, hotplug,
  open-failure handling, the HID detector table, the golden-packet test approach, the
  generic LampArray driver and its Dynamic Lighting gate, and the acceptance criteria
  every vendor-specific HID driver must meet.
- `network-devices`: network-attached lighting, starting with WLED. Covers mDNS and
  manual discovery, the mDNS firewall rule, network device ids, JSON API introspection,
  DDP realtime streaming with keepalive, state restore on release, and offline
  handling.
- `conflict-detection`: detecting competing RGB software and Windows Dynamic Lighting
  (including reading the interactive user's setting from the service), reporting
  through `diagnostics.conflicts`, showing warnings in `lightsmith devices`, and the
  `lightsmith fix dynamic-lighting` command.

### Modified Capabilities
- None. This change only adds capabilities. It relies on these existing contracts:
  - from mvp-01: `DeviceId` and its discriminator derivation, `DeviceStatus`,
    `DeviceKind`, the `Device`, `Detector`, `Bus` and `Transport` traits, and the
    recording transport with its golden-file format;
  - from mvp-02: the service and its control handler, the engine and workers, the
    `devices.*` methods, `diagnostics.conflicts`, the CLI and its JSON envelope with
    the `warnings` array, the config.toml loader, and `lightsmithd install|uninstall`.

  It adds no requirements to capabilities owned by those changes.

## Impact

- **Code**:
  - `crates/lightsmith-drivers/src/hid/` (bus, devnode lookups, hotplug, `lamparray`,
    vendor drivers);
  - `crates/lightsmith-drivers/src/net/wled/`;
  - `crates/lightsmith-drivers/examples/` (`pcap2golden`, `hid-inventory`);
  - golden files under `crates/lightsmith-drivers/tests/golden/`;
  - `crates/lightsmith-engine` (conflict detection, the interactive-user Dynamic
    Lighting reader, wiring of the buses and hotplug);
  - `crates/lightsmith-cli` (warnings in `devices`, the `fix dynamic-lighting`
    command);
  - `crates/lightsmithd` (registering the mDNS firewall rule as an install/uninstall
    hook of mvp-02's `lightsmithd install`). Forwarding session-change events to the
    engine is mvp-02's; this change registers the session listener that consumes them.
- **APIs**:
  - `diagnostics.conflicts` is implemented and advertised. It fills mvp-02's base
    `conflicts` list and adds optional fields (`checked_at`, `software`,
    `dynamic_lighting`).
  - Device records use the core `DeviceStatus` values `access_denied`, `busy`,
    `offline`, `unsupported` and `error`, each with a `hint`.
  - `config.toml` gets `[buses] hid` and `[buses] wled` switches and the `[hid]` and
    `[wled]` sections, through mvp-02's loader.
  - The CLI gains `fix dynamic-lighting`, and `devices` fills the contract's `warnings`
    array.
- **Dependencies** (latest majors, all MIT and/or Apache-2.0, compatible with
  GPL-3.0-or-later and cargo-deny):
  - `hidapi` (`windows-native` feature);
  - `windows` (CfgMgr32, ToolHelp, Services, Registry, RemoteDesktop, Security,
    NetworkManagement/WindowsFirewall);
  - `mdns-sd`;
  - `ureq` (3.x);
  - `serde_json`;
  - `pcap-file` (dev and example only).
- **Systems**: all hardware and network I/O runs in the LocalSystem service in
  session 0. The service touches the network only for WLED, and only on the local LAN.
  `lightsmithd install` (already elevated) also adds one inbound firewall rule for
  mDNS. `lightsmith fix dynamic-lighting` writes only the current user's HKCU and needs
  no elevation.
