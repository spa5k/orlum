# Design

## Context

See proposal.md for the motivation. This design assumes what the earlier changes
deliver, and the shared contract in `openspec/config.yaml`:

- **mvp-01:**
  - `lightsmith-core`: `DeviceInfo`, `DeviceId` (with the stable discriminator
    derivation: a valid serial verbatim, else a 12-hex-character hash), `DeviceKind`,
    `Zone`, `DeviceStatus` (`ok | offline | busy | access_denied | unsupported | error`,
    plus an optional `hint`) and the error codes.
  - `lightsmith-drivers`: the `Bus`, `Detector`, `Device` and `Transport` traits
    (docs/PLAN.md §5), the `#[non_exhaustive]` `Candidate` enum, the recording
    transport with its golden-file format, and the `virtual` driver.
- **mvp-02:**
  - `lightsmith-engine`: the registry and one worker thread per device, each with a
    latest-frame slot, a bounded command queue, `keepalive_interval`, unchanged-frame
    skipping, and backoff/reopen on failure (§18b item 7). Desired state is held in
    memory (state.toml arrives in mvp-04). On-exit behavior and suspend/resume reapply.
  - `lightsmithd` as the Windows service "Lightsmith" (LocalSystem, session 0), its
    control handler, `install|uninstall|start|stop`, and `lightsmithd run` for
    development. The JSON-RPC IPC with `devices.*` and `diagnostics.conflicts`,
    `device.*` notifications, the config.toml loader, and the CLI with its `--json`
    envelope and `warnings` array.

The constraints that shape this design:

- The daemon is a LocalSystem service in session 0 (§18c). There is no interactive
  desktop, no HKCU of the signed-in user, and no way to show prompts.
- Exactly one process owns the hardware, through the named mutex.
- IPC comes up first, and devices appear as they are found (§18b item 11).
- The owner's hardware list is unknown (§19).

## Goals / Non-Goals

**Goals:**
- Real HID and WLED devices driven through the existing engine. Workers, IPC and the
  CLI need no changes beyond status values, hints, warnings and the one new command.
- Every driver byte-for-byte testable without hardware.
- No polling in the steady state: hotplug, Dynamic Lighting and mDNS are all
  event-driven.
- Every failure is visible: a device that cannot be driven is listed, with a reason.
- Identical behavior under the service and under `lightsmithd run` (current user), apart
  from where the Dynamic Lighting setting is read from.

**Non-Goals:**
- A generic "probe any HID device" mode. Only detectors in the table open devices.
- Reading colors back from devices. LampArray and DDP are write-only for us.
- Cross-process coordination with vendor apps (a shared mutex such as the SMBus global
  mutex). HID has no such convention.
- Becoming Windows' ambient lighting controller (post-MVP, see "Future work").

## Decisions

### D1. HID backend: `hidapi` (windows-native) rather than `async-hid` or raw Win32
- **Choice.** `hidapi` at its latest 2.x with
  `default-features = false, features = ["windows-native"]`. It is a pure-Rust Windows
  backend with no C toolchain or DLL. It exposes `write`, `send_feature_report`,
  `get_feature_report`, `read_timeout`, `serial_number` and `get_report_descriptor`
  (reconstructed from the preparsed data on Windows).
- **Rationale.** Workers are blocking threads (§5), so a sync API fits directly. hidapi
  is the de-facto standard and also has Linux and macOS backends for later. Its error
  messages keep the Win32 error code, which D5 needs. It uses plain `CreateFileW` on
  device interfaces, which works unchanged from a session-0 service.
- **Alternatives:**
  - `async-hid`: async-only, so it would need a runtime inside every worker. Its Windows
    backend uses WinRT `HidDevice`, which refuses some top-level collections, gives
    less control over share mode, and is awkward from a service without package
    identity. Its feature-report and descriptor support is thinner.
  - Raw `windows` crate calls (`CreateFileW` + `HidD_*`/`HidP_*`): the most control, but
    we would rebuild what hidapi already does. We still use `windows` for CfgMgr32
    (D2, D3) and keep raw HidP as a fallback for D7 if the reconstructed descriptors
    turn out to be wrong.

### D2. Interface merging and device identity
- **Grouping key.** Map each HID interface path to its devnode
  (`CM_Get_Device_Interface_PropertyW(DEVPKEY_Device_InstanceId)`). Walk up with
  `CM_Get_Parent` to the first node whose instance id starts with `USB\VID_` and has no
  `&MI_` segment. That is the physical USB device, and every interface with the same
  physical-device instance id belongs to one candidate. Bluetooth HID
  (`BTHLEDEVICE`/`BTHENUM`) uses the HID devnode's parent device in the same way.
- **Discriminator** (spec: "Stable HID device ids"). The raw identifying input is chosen
  here; the text is produced by mvp-01's core derivation, so every bus formats ids the
  same way:
  1. A usable serial from hidapi (trimmed; empty, whitespace-only and all-zero serials
     count as absent), unless the same VID/PID/serial appears more than once. A serial
     that is not valid discriminator text is hashed by the core rule.
  2. Else the container ID from `DEVPKEY_Device_ContainerId` on the physical device,
     unless it is the "this computer" container. Internal (non-removable) USB
     devices such as motherboard RGB controllers and AIOs all share that container.
     Detect it by comparing against the root devnode's container ID.
  3. Else `DEVPKEY_Device_LocationPaths[0]`, the port chain, for example
     `PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(3)#USB(2)`.
- **Ordinals.** `#2…` are assigned after sorting colliding siblings by location path,
  so they are deterministic.
- **Alternatives:**
  - Hashing the HID path. It contains the interface instance suffix, which changes
    when another device is plugged in, so it is not stable.
  - Grouping by container ID alone. This merges two identical internal controllers
    into one (they share the computer container), which is exactly the
    "identical pair" failure.
  - A local hash format (for example 10 hex characters of SHA-256). Rejected so that
    one derivation, owned by mvp-01, defines every id.
- **Trade-off.** Two serial-less devices keep their ids per port. Swapping their ports
  swaps the ids. This is documented in `docs/supported-devices.md`.

### D3. Hotplug: `CM_Register_Notification` rather than polling or `RegisterDeviceNotification`
- **Choice.** `CM_Register_Notification` with `CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE`
  for `GUID_DEVINTERFACE_HID`. The callback runs on a system thread-pool thread and only
  sends a unit message to the HID bus's debouncer, a dedicated thread.
- **Debouncer.** It waits until 500 ms pass with no new event, then runs one rescan and
  diffs it against the registry: new candidates go to detectors, and missing
  candidates' workers are told to close. `devices.rescan` bypasses the debounce.
- **Rationale.** It needs no window or message pump, so it works in a session-0 service
  as well as in `lightsmithd run`, and costs nothing when idle.
- **Alternatives:**
  - Polling `hid_enumerate` every 1–2 s: wastes CPU (enumeration opens SetupAPI each
    time), is slow to react, and goes against §1 "no polling storms".
  - `RegisterDeviceNotification` / `WM_DEVICECHANGE`: needs a hidden window and a
    message loop (or the service-handle variant via `SERVICE_CONTROL_DEVICEEVENT`, which
    ties the HID bus to the service control handler and breaks `run` mode).
  - WMI `Win32_DeviceChangeEvent`: heavy, needs COM, and polls internally.
- **Linux and macOS.** A `Hotplug` trait sits behind `cfg(windows)`, with udev and
  IOHIDManager implementations later.

### D4. Golden-packet harness: extend mvp-01's, do not fork it
- **Transport.** `HidTransport` implements mvp-01's `Transport` (write report, set and
  get feature report, read with timeout). Drivers never see `hidapi` types.
- **Test fake and format.** mvp-01's recording transport and golden-file format are
  used as is. This change adds no second format.
- **USBPcap conversion.** `cargo run -p lightsmith-drivers --example pcap2golden -- <capture.pcapng> --bus <n> --device <addr>`
  reads USBPcap pcapng with `pcap-file`. It keeps interrupt-OUT and
  SET_REPORT/GET_REPORT control transfers and writes mvp-01's golden format. A tool
  under `tools/` was considered, but an example keeps the workspace crate list
  unchanged.

### D5. Open-failure classification
hidapi errors keep the Win32 code. The mapping onto core `DeviceStatus`:

| Win32 code | Status | Per-device outcome for `state.*` commands |
|---|---|---|
| `ERROR_SHARING_VIOLATION` (32) | `busy` | `deferred` (desired state recorded, written once the open succeeds) |
| `ERROR_ACCESS_DENIED` (5) | `access_denied` | `failed` with code `permission_denied` |
| `ERROR_FILE_NOT_FOUND` / `ERROR_DEVICE_NOT_CONNECTED` | device gone, wait for rescan | none |
| anything else | `error` | `deferred` (mvp-02: requests to a device in error still update its desired state) |

`ownership_conflict` is not used for busy devices: it is reserved for the
`Global\Lightsmith.HardwareOwner` mutex (config contract).

The device record is published either way. The engine's reopen backoff (mvp-02) plus
every rescan retries the open. Hints come from conflict detection (D10). Running as
LocalSystem makes `access_denied` rarer than in a user process, but it still happens for
collections Windows opens exclusively, so the mapping stays.

### D6. Detector table
`lightsmith-drivers/src/hid/mod.rs` has `pub static HID_DETECTORS: &[&dyn Detector]`.
Vendor detectors come first, in alphabetical order, and `lamparray::DETECTOR` comes
last. A unit test asserts the ordering and that no two vendor detectors claim the same
VID/PID/interface. `docs/supported-devices.md` is generated from the table (§14), by a
test that fails when the file is stale. HID candidates use a `Candidate::Hid(..)`
variant and WLED candidates a `Candidate::Net(..)` variant, both added to mvp-01's
non-exhaustive enum behind the `hid` and `net` features.

### D7. LampArray protocol mapping
- **Report ids.** They are found by parsing the report descriptor for usage page 0x59
  usages: LampArrayAttributesReport 0x02, LampAttributesRequestReport 0x20,
  LampAttributesResponseReport 0x22, LampMultiUpdateReport 0x50,
  LampRangeUpdateReport 0x60, LampArrayControlReport 0x70. Report ids are
  device-specific. The number of LampId slots in the multi-update report also comes from
  the descriptor.
- **Acquire:**
  1. Get the attributes (lamp count, bounding box, kind, minimum update interval).
  2. For each lamp, send the attributes request (the device auto-increments the lamp
     id) and then get the response.
  3. Send `AutonomousMode = 0`.
- **Frame.** Multi-update chunks go in lamp-id order. Each RGB channel is scaled to
  `level_count - 1`, and intensity is set to its maximum level. The update-complete flag
  goes on the last chunk only.
  `LampRangeUpdate` is used when every lamp in a frame has the same color, for example
  for `lightsmith color`, which is one report.
- **Release.** Send `AutonomousMode = 1`.
- **Kind mapping:**

  | LampArrayKind | `DeviceKind` |
  |---|---|
  | Keyboard | `keyboard` |
  | Mouse | `mouse` |
  | Chassis | `other` |
  | Scene, Art | `light` |
  | everything else | `other` |

- **Positions.** Lamp positions are in micrometers. They are normalized by the bounding
  box into the zone's `local_pos` (0..1). The zone shape is `Linear`, since Matrix needs
  a grid that LampArray does not guarantee.

### D8. The Dynamic Lighting spike (blocking gate)
Windows 11 Dynamic Lighting ships an in-box LampArray consumer that runs for the
signed-in user (§12). The spike answers three questions before any LampArray driver code
or the fix command merges: what happens when we write while Dynamic Lighting is on, does
that differ when we write from the service, and can the per-user switch be turned off
reliably by writing the registry. Task group 5 runs it. Its outcome is recorded in this
file, in "Spike result" below, and compiled into the driver and the CLI as constants.

**Setup.** A LampArray device (from the owner, or a cheap reference device such as a
Dynamic-Lighting-certified keyboard) and a throwaway spike binary that uses hidapi. The
binary runs in two contexts:
- **interactive**: a normal process of the signed-in user;
- **service**: registered as a temporary LocalSystem service (session 0), the same way
  `lightsmithd install` registers the real one.

**Contention criteria**, each measured in both contexts over 10 minutes at 30 fps with a
solid color and then a moving pattern:

| # | Condition | Pass when |
|---|---|---|
| S1 | Dynamic Lighting **off** (global) | Opening succeeds, autonomous-off is accepted, colors match visually, there is no flicker, no write error, and autonomous-on at release returns the device to its own effect |
| S2 | Dynamic Lighting **on**, device enabled in Settings | Opening succeeds **and** no visible override or flicker from Windows (fewer than 1 interfering change per 10 min, counted on video) **and** no write errors |
| S3 | Dynamic Lighting **on**, then a foreground app with lighting control takes over | Documented only (not a gate). This shows whether Windows reasserts control |
| S4 | Dynamic Lighting toggled while we stream | Documented: time until the device recovers to our colors after toggling off |
| S6 | No user signed in (service context, at the sign-in screen), and after sign-in | Documented: whether Windows drives the device with nobody signed in, and how fast it grabs it at sign-in |

**Registry criteria** (interactive context, the inputs to D9 and D14):

| # | Check | Pass when |
|---|---|---|
| S5a | Process Monitor while toggling the global switch, the foreground-app switch and one per-device switch in Settings | The exact keys, value names, types and values are recorded in D9 |
| S5b | Write the recorded "off" values to HKCU with no Settings window open | Within 5 s, and without sign-out, Windows stops driving the device (S1 behavior from then on), and Settings shows the switch off when opened. Repeated 5 times, including once right after sign-in |
| S5c | Read the same values from the service via `HKEY_USERS\<SID>` | The service reads the same state the user sees, and `RegNotifyChangeKeyValue` on that key fires within 2 s of a Settings toggle |

**Outcome rules:**
- S1 fails (in either context): the LampArray driver is **not shipped** in the MVP.
  Matching devices are listed as `unsupported` with hint "LampArray support is not
  available in this version", and the spec scenario for Dynamic Lighting off is
  deferred. The proposal and specs must then be updated; this is the one result that
  changes scope.
- S1 passes and S2 fails (the expected case): the driver ships. While Dynamic Lighting
  is `enabled`, LampArray devices are `unsupported` with the fix hint. When it is
  `disabled` or `unknown`, they are driven.
- S1 and S2 pass: devices are driven in every state. When Dynamic Lighting is on, it
  shows up only as a conflict warning.
- S5b passes: `fix dynamic-lighting` writes the recorded values (`FIX_MODE = Registry`).
  S5b fails: the command prints the exact manual steps and exits 8
  (`FIX_MODE = ManualOnly`). Neither outcome changes scope.
- S5c fails: detection falls back to `unknown` in service mode (LampArray devices are
  then driven with the "may interfere" hint), and D9 is revisited.
- Interactive and service results differ: the service result decides, since that is how
  Lightsmith runs. The difference is recorded.

**Spike result:** _pending (tasks 5.2–5.5)._

### D9. Dynamic Lighting detection from a LocalSystem service
The Dynamic Lighting switches are per-user values under HKCU. In the service, HKCU is
LocalSystem's own hive, which says nothing about the person at the keyboard.

- **Choice: the service reads the interactive user's hive.**
  1. Resolve the interactive user: `WTSGetActiveConsoleSessionId`, then
     `WTSQueryUserToken` (allowed for LocalSystem), then the token's user SID. In
     `lightsmithd run` and standalone mode, use the current process token instead.
  2. Read `HKEY_USERS\<SID>\<lighting key>` (the hive is loaded while that user is
     signed in). Never load an unloaded hive.
  3. Watch the key with `RegNotifyChangeKeyValue` (subtree, value-change filter) on a
     dedicated thread, and wake the engine to re-evaluate LampArray status.
  4. Re-resolve the user on session changes (sign-in, sign-out, console switch, fast
     user switching). mvp-02's service forwards `SERVICE_CONTROL_SESSIONCHANGE` to the
     engine, and this change registers the session listener that receives it. As a safety net, the active session id is also re-checked on every
     evaluation (a cheap call), so a missed event only delays the update until the next
     `diagnostics.conflicts` call or rescan.
  5. No active console user (sign-in screen, only RDP sessions): state `unknown`, with
     hint "no user is signed in at the console". The S6 spike result may refine this.
- **Why.** The daemon needs the state itself: it gates LampArray devices (D8) and
  answers `diagnostics.conflicts` the same way for every client (CLI, MCP, a later UI).
  Reading the hive keeps it event-driven, needs no new IPC method and no per-user
  helper, and gives the same code path for service and `run` mode (only the SID source
  differs). The console session is the right user because Dynamic Lighting controls the
  locally attached devices for whoever is using them.
- **Alternatives:**
  - *CLI-side check in the user's context, merged into the output.* Simple, but the
    daemon would still not know the state for LampArray gating, and every client (MCP,
    UI) would have to repeat it. Pushing it to the daemon would need a new IPC method
    outside the contract. Rejected. (The fix command, D14, does run in the user's
    context, because it writes rather than reads.)
  - *A per-user helper process reporting to the service.* This is the post-MVP tray
    app's job (config: nothing in the MVP needs one). Rejected for the MVP.
  - *`HKEY_USERS\.DEFAULT` or loading the user's NTUSER.DAT.* Wrong hive, or interferes
    with the profile service. Rejected.
  - *WinRT `LampArray.IsAvailable`.* Needs package identity and the AppExtension
    (post-MVP). Rejected for the MVP.
- **Expected locations.** These are **unverified** until spike S5a records them:

  | Purpose | Location under the user's hive (unverified) | Expected values |
  |---|---|---|
  | Global "Use Dynamic Lighting on my devices" | `Software\Microsoft\Lighting`, value `AmbientLightingEnabled` (DWORD) | 1 = on, 0 = off |
  | "Compatible apps in the foreground always control lighting" | `Software\Microsoft\Lighting`, value `ControlledByForegroundApp` (DWORD) | 1/0 (informational) |
  | Per-device enable | `Software\Microsoft\Lighting\Devices\<device-instance-or-hash>`, value `AmbientLightingEnabled` (DWORD) | 1/0, used when present |
  | Feature present | OS build ≥ 22621 with the Lighting key present (to verify the exact build) | otherwise `unavailable` |

- **Fallback.** If the spike shows Dynamic Lighting holds the device with exclusive
  access, the `busy` status from D5 carries the Dynamic Lighting hint whenever the state
  is `enabled` or `unknown`.

### D10. Conflict detection
- **Module.** `lightsmith-engine::diagnostics::conflicts`. The OS parts are under
  `cfg(windows)`; other OSes return an empty report with state `unavailable`. Standalone
  mode gets the same report, since it is the same engine.
- **Processes.** `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` gives image names for
  all sessions. As LocalSystem this sees every user's processes. In `run` mode it also
  works without elevation.
- **Services.** `OpenSCManagerW(SC_MANAGER_ENUMERATE_SERVICE)` +
  `EnumServicesStatusExW(SERVICE_WIN32, SERVICE_ACTIVE)`.
- **Table.** A `const` table of `{id, name, processes, services, vids, hint}`. It is
  data, not code, so additions are one-line PRs. The initial entries are **unverified**
  (task 6.4 checks each on a machine with the software where possible):

  | id | name | processes | services | vids |
  |---|---|---|---|---|
  | icue | Corsair iCUE | iCUE.exe, Corsair.Service.exe | CorsairService, CorsairLLAService | 1b1c |
  | armoury_crate | ASUS Armoury Crate | ArmouryCrate.exe, ArmouryCrate.Service.exe, LightingService.exe | LightingService, ArmouryCrateService | 0b05 |
  | signalrgb | SignalRGB | SignalRgb.exe, SignalRgbLauncher.exe | – | – |
  | openrgb | OpenRGB | OpenRGB.exe | – | – |
  | msi_center | MSI Center / Mystic Light | MSI Center.exe, MSI.CentralServer.exe, LEDKeeper2.exe, MysticLight.exe | MSI_Central_Service, Mystic_Light_Service | 1462, 0db0 |
  | ghub | Logitech G HUB | lghub.exe, lghub_agent.exe, lghub_system_tray.exe | LGHUBUpdaterService | 046d |
  | synapse | Razer Synapse | RazerAppEngine.exe, Razer Synapse 3.exe, Razer Synapse Service.exe | Razer Synapse Service, RzActionSvc | 1532 |
  | nzxt_cam | NZXT CAM | NZXT CAM.exe | NZXT CAM Service | 1e71 |
  | lconnect | Lian Li L-Connect | L-Connect 3.exe, L-Connect.exe | L-Connect Service | 0cf2 |

  An entry with no vids applies to every device (SignalRGB and OpenRGB drive
  everything).
- **Result shape.** mvp-02 fixes the base `{conflicts:[{kind, name, detail}]}` and
  allows only optional additions. This change fills `conflicts` (kinds
  `vendor_software`, `dynamic_lighting`) and adds `checked_at`, `software` and
  `dynamic_lighting` alongside it, so mvp-02 clients keep working.
- **Affected devices.** Each software entry lists `affected_devices`: present devices
  whose VID is in the entry's vids (all present devices for an entry without vids).
  mvp-05's `list_devices` uses this to attach warnings per device.
- **Caching.** Results are cached for 5 s, so `lightsmith devices` and repeated agent
  calls stay cheap. It runs only on request, at startup, and when building hints, never
  on a timer.
- **CLI.** `lightsmith devices` calls `devices.list` and then `diagnostics.conflicts`,
  and puts one entry per conflict in the contract's top-level `warnings` array as
  `{code, message, hint}`. Warning codes: `vendor_software_running`,
  `dynamic_lighting_enabled`, `conflict_check_failed`.

### D11. WLED transport: DDP rather than the WLED UDP realtime protocols or E1.31
- **Choice.** DDP on UDP 4048. The header is 10 bytes: flags `0x40` (v1) | `0x01`
  (push, last packet only), a 4-bit sequence, data type `0x0B` (RGB8) or `0x1B` (RGBW8,
  to verify on firmware), destination id 1, a big-endian 32-bit byte offset, and a
  big-endian 16-bit length. Payloads are at most 1440 bytes (480 RGB pixels).
- **Rationale:**
  - No LED limit per frame. The push flag gives atomic multi-packet frames, so there
    is no tearing on long strips.
  - It is a published standard, so it also works with other DDP receivers (xLights,
    ESPixelStick) later.
  - It has no universe arithmetic.
  - It is outbound-only UDP, so it needs no firewall rule from the service.
- **Alternatives:**
  - WLED UDP realtime (port 21324): WARLS is limited to 255 LEDs, DRGB to 490 LEDs per
    packet, and DNRGB chunks frames with no frame-complete flag, so long strips tear.
    Its one advantage is a timeout byte in every packet, which DDP lacks. We cover that
    with a keepalive (D12).
  - E1.31/sACN: 170 RGB pixels per universe, multicast or universe configuration on the
    device, and more setup. Out of scope for this change (`net::e131` comes later).
  - The JSON API `seg.i` per-LED setting: too slow for streaming. It is used only for
    on/bri control.
- **HTTP.** `ureq` 3.x (blocking, with a 2 s timeout) runs on the device worker thread
  and a discovery thread. reqwest + tokio was rejected because workers are threads, and
  pulling tokio into lightsmith-drivers is unnecessary.
- **Verification.** WLED ignores DDP if "Receive UDP realtime" is disabled. The driver
  reads `/json/cfg` `if.live.en` (path to verify) when it acquires the device. If it is
  disabled, the device status is `error`, with hint "enable Sync Interfaces > Realtime >
  Receive UDP realtime in WLED".

### D12. WLED identity, keepalive, restore and offline handling
- **Identity.** Discovered: `net:0000:0000:<mac12>` from the MAC in `/json/info`.
  Manual: `net:0000:0000:h<hash>`, where `<hash>` is mvp-01's 12-hex-character
  derivation over the lowercased host string, so the id exists before first contact. A
  discovered device whose MAC matches a reachable manual entry is folded into the
  manual entry.
- **Keepalive.** The worker's `keepalive_interval` = 1 s, against WLED's default realtime
  timeout of 2500 ms. If the user set a longer timeout, that is harmless. If the user set
  it below 1 s, flicker is possible, and this is documented.
- **Acquire.** GET `/json/info` + `/json/state`. If `on == false` or `bri != 255`, POST
  `{"on":true,"bri":255}` and remember the originals.
- **Release.** Stop frames, POST `{"live":false}` to leave realtime at once (verify; else
  wait out the timeout), then POST the remembered `{on,bri}`. Only fields we changed are
  restored, so presets and segments the user edited in the WLED UI are never clobbered.
- **Offline.**
  - The health check (GET `/json/info`, every 10 s while streaming, otherwise on demand)
    counts failures. A UDP send error such as `WSAEHOSTUNREACH` counts as an immediate
    failure.
  - After 3 failures the worker reports `device_io` → the engine emits `device.error` and
    marks the device `offline`.
  - Probes then back off 2, 4, 8 … 60 s.
  - Discovered devices stay listed while offline, so their ids and desired state
    persist. An mDNS goodbye packet triggers an immediate probe rather than removal.
  - After resume from sleep (mvp-02 reapplies state), a WLED whose network is not back
    yet simply goes through the same offline path.
- **Discovery.** `mdns-sd` runs a browse on its own thread. Resolved services are sent
  to the net bus, which probes them and publishes the devices.
- **Rejected alternative.** UDP-only liveness, with no health check: DDP has no acks, so
  an unplugged ESP would never be noticed.

### D13. Vendor drivers (1–3, chosen later)
Task group 8 is blocked on the owner's hardware list. To produce it,
`cargo run -p lightsmith-drivers --example hid-inventory` prints every merged HID
candidate as JSON: VID/PID, interfaces, usage pages, serial presence and the derived id.
The owner runs it, and drivers are chosen by these rules:
1. Ownership.
2. A license-clean source. Lightsmith is GPL-3.0-or-later, so only an OpenRGB file whose
   upstream SPDX tag is `GPL-2.0-or-later` may be ported (GPL-2.0-only cannot be
   combined with GPL-3). Translating it to Rust is still a derivative work, so the rule
   applies to Rust rewrites too. Otherwise the driver is reimplemented from protocol
   docs or our own captures.
3. Direct mode support.

Each chosen driver follows the "Vendor HID driver acceptance criteria" spec and gets its
own task block, copied from the template in tasks.md.

### D14. `lightsmith fix dynamic-lighting`
- **Where it runs.** In the CLI process, in the invoking user's own context, writing
  that user's HKCU. It does not need the daemon (and does not call it), because the
  service has no business writing a user's settings, and the user's own token is the
  natural permission boundary. The daemon notices the change through D9's watcher.
- **Consent.** Without `--yes` it changes nothing and exits 2 (`usage`) with hint
  "re-run with --yes to turn off Windows Dynamic Lighting for your account". It never
  prompts (contract).
- **Behavior with `--yes` and `FIX_MODE = Registry`:**
  1. Read the current values (D9 locations, verified by S5a).
  2. If they already say "off", exit 0 with `changed: false`.
  3. Otherwise write the "off" values, read them back, and exit 0 with
     `{changed: true, previous: {...}, state: "disabled"}`. The message says how to turn
     it back on in Settings.
  4. A write that is denied exits 5 (`permission_denied`). A read-back mismatch (the
     write did not stick) is treated as "cannot be changed reliably": the command
     restores the previous values, prints the manual steps and exits 8
     (`unsupported`).
- **Behavior with `FIX_MODE = ManualOnly`,** or when the feature is `unavailable` or
  the keys are not where S5a found them: change nothing, print the exact manual steps
  ("Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my
  devices'"), and exit 8 (`unsupported`). With `--json` the steps go in `error.hint`.
- **Running as SYSTEM.** If the CLI runs as LocalSystem (no real user HKCU), it exits 8
  with a hint to run it from the user's own prompt.
- **Alternatives:**
  - *A daemon method that writes the interactive user's hive.* It would let any IPC
    client (including an agent) change a user's Windows setting through a LocalSystem
    process. Rejected.
  - *Launching `ms-settings:` for the user.* Not possible non-interactively and
    unverifiable. It is printed as part of the manual steps instead.

### D15. mDNS from a session-0 service and the Windows Firewall
- **Problem.** A service gets no firewall prompt. Unsolicited inbound mDNS announcements
  (UDP 5353 multicast) to `lightsmithd.exe` are dropped unless a rule allows them.
- **Choice.** `lightsmithd install` (already elevated) adds one inbound rule through
  `INetFwPolicy2`: program `%ProgramFiles%\Lightsmith\lightsmithd.exe` (the copy
  install registers), UDP local port 5353, remote scope
  `LocalSubnet`, private and domain profiles, named "Lightsmith (mDNS)". `uninstall`
  removes it. mvp-03 provides `lightsmith_drivers::net::firewall::{install, uninstall}`
  and registers them as install/uninstall hooks in mvp-02's `lightsmithd install`
  sequence (also re-run, idempotently, by `install --force`).
- **Without the rule** (public network profile, `lightsmithd run`, or a removed rule):
  active mDNS queries still work, because Windows allows unicast replies to our own
  multicast queries for a few seconds by default. Passive announcements and goodbyes
  are missed, so new controllers appear only at the next query. Manual hosts always
  work. Task 9.10 verifies this.
- **Alternatives:**
  - *The service adds the rule itself at start.* A silent firewall change on every start
    is surprising, and uninstall would leave it behind. Rejected.
  - *No rule, queries only.* Works, but is slower and misses goodbyes. Kept as the
    fallback.

### D16. Session-0 implications, summarized
- **HID**: `CreateFileW` on HID interfaces, CfgMgr32 lookups and
  `CM_Register_Notification` all work in session 0. Vendor apps in user sessions still
  hold devices exclusively, which shows as `busy`.
- **mDNS**: see D15. **DDP and HTTP**: outbound only, nothing special.
- **Dynamic Lighting**: per-user, read from the console user's hive (D9), changed only
  from the user's context (D14). The spike runs in both contexts (D8).
- **Processes and services**: visible across all sessions (D10).
- **`lightsmithd run`**: the same code, with the current user's token instead of the
  console user's, and no firewall rule.

### Future work: proper Dynamic Lighting takeover (post-MVP)
Per §18c, the post-MVP tray app gets package identity (MSIX) and declares the
`com.microsoft.windows.lighting` AppExtension, so Windows lists it as an
ambient/background lighting controller. It opens LampArray devices through WinRT in the
user's session and proxies them to the service (the `External` source is reserved for
this). Windows then hands control to Lightsmith instead of being switched off, and the
fix command becomes a fallback. Nothing in this change blocks it: the LampArray driver
stays behind the detector table, and the gate in D8 is one constant.

## Risks / Trade-offs

- [Dynamic Lighting fights our writes] → The spike gate (D8), measured from the service.
  The worst case is `unsupported` plus a clear hint, never silent flicker.
- [The Dynamic Lighting registry keys are wrong, change in a Windows update, or Windows
  ignores a direct write] → Missing keys report `unknown` instead of failing; the fix
  command falls back to manual steps (exit 8); the busy-open fallback gives a hint
  anyway. Spike S5 verifies the keys before release.
- [`WTSQueryUserToken` or the user's hive is unavailable (no console user, RDP-only)] →
  State `unknown` with a hint, devices driven with the "may interfere" hint.
- [Session-change events are missed] → The active session id is re-checked on every
  evaluation.
- [The windows-native hidapi descriptor reconstruction is inaccurate for some LampArray
  devices] → Fall back to `HidP_GetCaps`/`HidP_GetValueCaps` through the `windows`
  crate. Tests use descriptor fixtures from real devices.
- [Serial-less identical devices swap ids when their ports are swapped] → Documented.
  The ids are still stable for a given port layout.
- [Vendor apps open devices exclusively] → The `busy` status names the app. Lightsmith
  never kills processes, so the user decides.
- [WLED's realtime timeout is shorter than our keepalive, or "Receive UDP realtime" is
  off] → Checked at acquire, with a hint. The keepalive interval can be configured per
  device (`[[wled.device]] keepalive_ms`).
- [The firewall blocks mDNS announcements to the service] → The install-time rule (D15),
  with query-only discovery and manual hosts as fallbacks.
- [The conflict process and service names are unverified] → Table-driven, with
  verification tasks. A missed name only means a missing warning, never wrong behavior.
- [OpenRGB license provenance] → Each ported file is checked at a pinned commit, and a
  CI check (from mvp-01's cargo-deny and header checks) requires attribution headers in
  `hid/vendor/*`.

## Migration Plan

Greenfield and additive: there are no data migrations.
- Configuration goes through mvp-02's loader and warning rules: bus switches
  `[buses] hid` and `[buses] wled` (default true, unlike `virtual`), plus the sections
  `[hid]` (`debounce_ms`, default 500) and `[wled]` (`discovery = true`,
  `[[wled.device]] host/name/keepalive_ms`). Absent keys mean the defaults; invalid
  values become `config_invalid` warnings in `daemon.status`, never a failed start.
  config.toml is admin-writable and read at service start, so changes need a service
  restart.
- Existing installs from mvp-02 get the firewall rule by running
  `lightsmithd install --force` from an elevated prompt (plain `install` refuses an
  existing service with `already_exists`); discovery still works without it (D15).
- Rollback: disable a bus in config.toml, or revert the change.

## Open Questions

- The exact Windows build number that introduced the Dynamic Lighting registry keys (it
  affects only the `unavailable` vs `unknown` wording).
- Whether Windows honors a direct registry write of the Dynamic Lighting switch without
  sign-out (spike S5b decides `FIX_MODE`).
- Whether WLED accepts `{"live":false}` to leave realtime immediately on all
  current firmware (0.14/0.15). If not, release waits out the realtime timeout, and
  only timing changes.
