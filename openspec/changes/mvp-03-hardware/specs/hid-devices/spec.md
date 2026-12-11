# Spec Delta

## Purpose

Lets Lightsmith find, identify, open and drive USB HID lighting devices on Windows.
Covers stable device identity, hotplug, failures that are reported rather than hidden,
the generic HID LampArray driver, and the bar every vendor-specific HID driver must
clear.

## ADDED Requirements

### Requirement: HID enumeration and interface merging
The HID bus SHALL enumerate all present HID interfaces without opening them. It SHALL
group interfaces that belong to the same physical USB device into one candidate. That
candidate carries every interface's path, interface number, usage page and usage, so
one physical device produces at most one Lightsmith device.

#### Scenario: Composite keyboard with several HID interfaces
- **WHEN** a keyboard exposes a boot-keyboard interface, a consumer-control interface and a vendor-defined lighting interface (same VID/PID, same USB parent device)
- **THEN** the HID bus yields exactly one candidate that lists all three interfaces
- **AND** `devices.list` shows exactly one device for the keyboard

#### Scenario: Enumeration does not open devices
- **WHEN** the HID bus scans
- **THEN** it reads only enumeration metadata
- **AND** no device handle is opened until a detector matches the candidate

### Requirement: Stable HID device ids
Each HID device id SHALL be `hid:<vid4>:<pid4>:<discriminator>`. The core
discriminator derivation SHALL produce the discriminator from the first available input:
a usable USB serial, else the container ID (unless it is the shared "this computer"
container), else the USB port chain. `#<n>` is appended only when siblings would
otherwise collide. Ids SHALL be identical under the service and `lightsmithd run`.

#### Scenario: Device with a serial
- **WHEN** a device with VID 0x1B1C, PID 0x1B2D and serial "ABC123" is detected
- **THEN** its id is `hid:1b1c:1b2d:ABC123`, with the serial used verbatim after trimming

#### Scenario: Serial with unsafe characters
- **WHEN** a device reports serial "AB/12 34"
- **THEN** the discriminator is the 12-hex-character hash the core derivation gives for that serial

#### Scenario: Identical pair of devices without serials
- **WHEN** two identical controllers (same VID/PID, no serial, both internal so they share the "this computer" container ID) are connected to different USB ports
- **THEN** each gets a different discriminator derived from its own port chain
- **AND** both ids are unchanged after a daemon restart and after unplugging and replugging into the same ports

#### Scenario: Colliding discriminators get ordinals
- **WHEN** two devices would get the same discriminator (for example, a vendor that writes the same serial "0000000001" to every unit)
- **THEN** the devices are ordered by port-chain string, and the first keeps the bare id while the next ones get `#2`, `#3`, …

#### Scenario: Unusable serial is ignored
- **WHEN** a device reports an empty serial, only whitespace, or only zeros
- **THEN** the serial is treated as absent and the container-ID or port-chain rule applies

#### Scenario: Same id under the service and in run mode
- **WHEN** the same device is enumerated once by the `lightsmithd` service and once by `lightsmithd run`
- **THEN** both produce the same id

### Requirement: HID detector table
HID drivers SHALL be registered in one explicit, ordered detector table. Vendor-specific
detectors come before the generic LampArray detector. Each candidate is offered to the
detectors in table order, and the first one that matches claims the device. Candidates
that no detector matches are not published as devices.

#### Scenario: Vendor driver wins over LampArray
- **WHEN** a device both matches a vendor-specific detector by VID/PID and exposes a usage page 0x59 interface
- **THEN** the vendor-specific driver claims it and the LampArray driver does not open it

#### Scenario: Unknown HID device
- **WHEN** a HID mouse that matches no detector is connected
- **THEN** no Lightsmith device is published for it and no handle to it is opened

### Requirement: HID hotplug with debounced rescan
On Windows, the daemon SHALL subscribe to HID device-interface arrival and removal
notifications from the OS, using a mechanism that needs no window, so it works in the
session-0 service and in `lightsmithd run` alike. It SHALL NOT poll. Notifications SHALL
be coalesced so that one HID rescan runs about 500 ms after the last notification in a
burst. The rescan emits `device.added` and `device.removed` for the differences.

#### Scenario: Device plugged in
- **WHEN** a supported device is plugged in and its interfaces arrive within 200 ms of each other
- **THEN** exactly one rescan runs about 500 ms after the last arrival
- **AND** one `device.added` notification is emitted for the merged device
- **AND** the desired state the engine holds for that id, if any, is applied

#### Scenario: Hotplug while running as a service
- **WHEN** the daemon runs as the LocalSystem service with no user signed in, and a supported device is plugged in
- **THEN** the device is detected and published exactly as in `lightsmithd run`

#### Scenario: Device unplugged mid-frame
- **WHEN** a device is unplugged while its worker is writing a frame
- **THEN** the write fails with `device_io` without panicking or blocking other devices' workers
- **AND** after the debounced rescan a `device.removed` notification is emitted for that id
- **AND** the engine keeps the device's desired state, so a replug while the daemon runs restores it

#### Scenario: Manual rescan
- **WHEN** a client calls `devices.rescan`
- **THEN** the HID bus rescans at once and the same difference logic applies

### Requirement: HID open-failure handling
When opening a matched HID device fails, the device SHALL still be published. Its
`DeviceStatus` is:
- `access_denied` for an OS access-denied error;
- `busy` for a sharing violation (another process holds it exclusively);
- `error` otherwise.

Each status comes with a hint. Opening is retried on every rescan and with backoff.

#### Scenario: Another app holds the device exclusively
- **WHEN** a vendor application has opened the device's lighting interface with no sharing, and Lightsmith's open fails with a sharing violation
- **THEN** the device appears in `devices.list` with status `busy`
- **AND** the hint names the conflicting software if conflict detection found any running, or otherwise says "another application has this device open"
- **AND** `state.set_color` targeting it succeeds with that device's outcome `deferred`, and the color is written once the other app releases the device

#### Scenario: Access denied
- **WHEN** opening fails with an OS access-denied error
- **THEN** the device appears with status `access_denied`, and commands targeting it report outcome `failed` with code `permission_denied`

#### Scenario: Recovery after the other app exits
- **WHEN** the conflicting application exits and a later rescan or backoff retry opens the device
- **THEN** the status changes to `ok`, a `device.changed` notification is emitted, and the desired state is applied

#### Scenario: Only the needed interface is opened
- **WHEN** a driver opens a composite device
- **THEN** it opens only the interfaces it writes to and never the keyboard or mouse input collections

### Requirement: Commands to unopened HID devices
A `state.*` command for a `busy` HID device SHALL record the desired state and report outcome `deferred`; the state is written once the open succeeds. A command for an `access_denied` device SHALL report outcome `failed` with code `permission_denied`. `ownership_conflict` is reserved for the hardware-owner mutex and SHALL NOT be used for busy devices.

#### Scenario: Busy device command is deferred
- **WHEN** `lightsmith color <id> red` targets a HID device with status `busy`
- **THEN** the command exits 0 with that device's outcome `deferred`, and red is written after the device opens

### Requirement: Golden-packet driver tests
Every HID driver SHALL write only through the transport abstraction. Each driver SHALL
have golden tests that compare the exact transfers (kind, report id, bytes) for its
initialization, a direct-mode frame, every exposed hardware mode, and its release
sequence against checked-in golden files in the core golden-file format.

#### Scenario: Driver output changes unintentionally
- **WHEN** a code change alters any byte a driver sends for a recorded case
- **THEN** the golden test fails and shows the transfer index and the differing bytes

#### Scenario: Golden file from a USB capture
- **WHEN** a developer converts a USBPcap capture of the vendor software with the capture conversion tool, filtering by device address
- **THEN** it produces a golden file in the same text format the tests consume, so it can be compared with Lightsmith's output

### Requirement: LampArray attribute discovery
The LampArray driver SHALL claim devices that expose a usage page 0x59 LampArray
collection. It SHALL read the LampArray attributes and each lamp's attributes, and
expose:
- the lamps as a zone with normalized positions;
- a device kind mapped from LampArrayKind;
- `min_frame_interval` taken from the device's minimum update interval.

#### Scenario: Keyboard LampArray
- **WHEN** a LampArray device reports kind Keyboard, 104 lamps, a bounding box and a minimum update interval of 10 ms
- **THEN** the device is published with kind `keyboard`, one zone of 104 LEDs whose positions are normalized to the bounding box, and `min_frame_interval` of 10 ms

#### Scenario: Non-programmable lamps
- **WHEN** a lamp's attributes report it is not programmable
- **THEN** it is excluded from the zone's LEDs and never written

#### Scenario: Malformed attributes
- **WHEN** the attribute report is missing, or reports zero lamps
- **THEN** the device is published with status `error`, a hint, and no zones, and no update report is sent

### Requirement: LampArray frame updates
The LampArray driver SHALL write a frame as LampMultiUpdate reports. Each report holds
at most the number of lamps its report descriptor allows, and only the last report of a
frame sets the update-complete flag. Colors are quantized to each lamp's level counts,
at full intensity.

#### Scenario: Frame larger than one report
- **WHEN** a 104-lamp frame is written and the descriptor allows 8 lamps per report
- **THEN** 13 reports are sent in lamp-id order, and only the 13th has the update-complete flag

### Requirement: LampArray autonomous mode control
The LampArray driver SHALL set AutonomousMode off before its first update and set it
back on when it releases the device (close, removal by the user, or daemon shutdown),
so the device returns to its own behavior.

#### Scenario: Acquire and release
- **WHEN** the daemon opens a LampArray device and later shuts down cleanly
- **THEN** the first transfer is a LampArrayControl report with autonomous mode off, and the last is one with autonomous mode on

### Requirement: LampArray gated by Dynamic Lighting contention
Whether LampArray devices are driven while Windows Dynamic Lighting is enabled SHALL
follow the recorded result of the contention spike, measured with the engine running as
the LocalSystem service. If the spike failed, a LampArray device is listed with status
`unsupported` and a hint to turn off Dynamic Lighting, and receives no writes while
Dynamic Lighting is enabled. The Dynamic Lighting state used here is the one the
conflict detection reads for the interactive console user.

#### Scenario: Dynamic Lighting on, spike failed
- **WHEN** Dynamic Lighting is detected as enabled and the recorded spike outcome is "fail"
- **THEN** the LampArray device is listed with status `unsupported` and hint "Windows Dynamic Lighting controls this device. Run `lightsmith fix dynamic-lighting --yes`, or turn off Settings > Personalization > Dynamic Lighting > 'Use Dynamic Lighting on my devices'; Lightsmith picks this up automatically"
- **AND** commands targeting it by exact id fail with error code `unsupported`, and broad selectors report it `skipped` with code `unsupported`

#### Scenario: Dynamic Lighting off
- **WHEN** Dynamic Lighting is detected as disabled
- **THEN** the LampArray device is driven normally with status `ok`

#### Scenario: Dynamic Lighting state unknown
- **WHEN** the Dynamic Lighting state cannot be determined
- **THEN** the device is driven, with status `ok` and a hint that Dynamic Lighting may interfere

#### Scenario: Dynamic Lighting toggled while running
- **WHEN** the user turns Dynamic Lighting off (in Settings or with `lightsmith fix dynamic-lighting --yes`) while the service runs
- **THEN** within about 2 seconds (on the Dynamic Lighting state-change signal, or at the latest on the next rescan) the device's status changes from `unsupported` to `ok`, a `device.changed` notification is emitted, and its desired state is applied

#### Scenario: Console user changes
- **WHEN** a different user signs in at the console (or fast user switching changes the active console session) and that user has Dynamic Lighting enabled
- **THEN** the LampArray device's status is re-evaluated for that user's setting and changes to `unsupported` with a `device.changed` notification

### Requirement: Vendor HID driver acceptance criteria
Each vendor-specific HID driver SHALL ship only when it matches by explicit VID/PID
(plus interface or usage page), has golden tests, has passed a hardware checklist on the
owner's device, writes no flash or firmware commands, and releases the device to a
defined state.

#### Scenario: Driver without a passed checklist
- **WHEN** a vendor driver has golden tests but its hardware checklist has not passed
- **THEN** it is not registered in `HID_DETECTORS`

#### Scenario: LED order walk
- **WHEN** the hardware checklist lights each LED index in turn
- **THEN** the lit LED matches the published zone and LED order for every index

### Requirement: OpenRGB provenance for HID drivers
Any driver file derived from OpenRGB, including a translation to Rust, SHALL come only
from upstream files whose SPDX tag is `GPL-2.0-or-later` at a pinned commit, and SHALL
carry an attribution header. Code from files with any other tag SHALL be reimplemented
from protocol docs or captures instead.

#### Scenario: Port from a file without the required SPDX tag
- **WHEN** the upstream OpenRGB file for a controller is tagged `GPL-2.0-only` (or lacks `SPDX-License-Identifier: GPL-2.0-or-later`) at the pinned commit
- **THEN** that file is neither copied nor translated to Rust, and the driver is either reimplemented from protocol docs or captures, or dropped

#### Scenario: Attribution header
- **WHEN** a driver file is derived from OpenRGB
- **THEN** its header names the upstream path, the pinned commit, the original copyright holders and `SPDX-License-Identifier: GPL-2.0-or-later`
