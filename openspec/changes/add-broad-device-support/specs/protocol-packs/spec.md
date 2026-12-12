# Spec Delta

## Purpose

Lets a HID lighting device be supported by a data file instead of Rust code, so that the many
devices sharing a protocol family need one description each.

## ADDED Requirements

### Requirement: Pack files
A protocol pack SHALL be a TOML file with `schema = 1`, an `id` (lowercase letters, digits and
underscores; it is the driver name), `name`, `vendor`, `status` (`experimental` or `verified`),
a `notes` path, a device list, zones, and at least one of a `[direct]` section, `[[mode]]`
entries or `[[property]]` entries, as laid out in design D3. Packs in the repository SHALL live
under `assets/protocols/` and SHALL be compiled into `lightsmith-drivers`.

#### Scenario: Repository packs are embedded
- **WHEN** `lightsmith-drivers` is built
- **THEN** every `assets/protocols/**/*.toml` file is available to the HID bus without reading the disk at run time

### Requirement: Packs are validated before use
Loading a pack SHALL check the whole file: known keys only, ids and lengths in range, every
packet template parses, every multi-byte token fits in the packet length, checksum ranges lie
inside the packet, and zone sizes are between 1 and 2048 LEDs. A pack that fails SHALL be
rejected as a whole with an error naming the file and field, and SHALL NOT claim any device.

#### Scenario: Bad template
- **WHEN** a packet template has `len = 64` and a `colors:30` token (90 bytes)
- **THEN** the pack is rejected with an `invalid_params` error naming the packet

#### Scenario: Repository packs all load
- **WHEN** `cargo test -p lightsmith-drivers` runs
- **THEN** every embedded pack validates and every `[[example]]` in it renders the expected bytes

### Requirement: Pack and device ids are unique
Two devices in one pack SHALL NOT share a VID:PID and interface filter, and two packs SHALL NOT
share an `id`. The pack loaded second SHALL be rejected.

#### Scenario: Duplicate pack id
- **WHEN** a user pack has the `id` of an embedded pack
- **THEN** the user pack is rejected and the embedded pack keeps working

### Requirement: User packs are opt-in
Packs under `<data_root>\protocols\*.toml` SHALL be loaded only when `[drivers] user_packs =
true`. A user pack SHALL always be treated as `experimental` whatever its `status` says. A
rejected user pack SHALL be reported as a daemon warning and SHALL NOT stop the daemon.

#### Scenario: User packs off by default
- **WHEN** a pack file exists in `<data_root>\protocols\` and `user_packs` is not set
- **THEN** the file is not read

### Requirement: Pack devices
Each pack SHALL register one detector named after the pack `id`, placed after the code
detectors of the HID bus and before `lamparray`. It SHALL claim a candidate whose VID and PID
are in the pack's device list and that exposes the interface the pack names. An opened pack
device SHALL publish the kind, vendor, name, model, zones, modes, capabilities and properties
the pack describes, and SHALL open only the named interface.

#### Scenario: Device from a pack
- **WHEN** the gate allows pack `nzxt_hue2` and a candidate `1e71:2001` with the pack's interface is present
- **THEN** `devices.list` shows it with the pack's name, kind and zones and driver `nzxt_hue2`

### Requirement: Packets are rendered exactly
A pack device SHALL build every packet from its template alone: literal bytes, parameters,
expressions, colour tokens and the checksum, padded to the declared length, and SHALL send it
as the declared report type. A pack device SHALL never send a packet the pack does not describe.

#### Scenario: Checksum
- **WHEN** a template declares `checksum = { algo = "xor", from = 2, to = 87, at = 88 }`
- **THEN** byte 88 of the sent report is the XOR of bytes 2 through 87

### Requirement: Frame sequence
A pack device SHALL send `init` packets once before the first frame, `packet` templates once
per chunk, `commit` packets after the last chunk, and `release` packets on close. A frame whose
rendered packets equal the last ones sent MAY be skipped.

#### Scenario: Chunked frame
- **WHEN** a 40-LED zone is written with `chunk = 20`
- **THEN** two `packet` reports are sent with `start` 0 and 20, then the `commit` packets

### Requirement: Pack properties are read-only
A `[[property]]` entry SHALL describe a read-only property: an optional request packet, the
reply to read and how the value is decoded. Pack devices SHALL NOT accept property writes. A
reply that does not match SHALL make the property `unavailable`, not fail the device.

#### Scenario: Battery level
- **WHEN** a client reads `battery.level` of a pack device whose reply byte is `0x4b` with `mul = 1`
- **THEN** `properties.get` returns `75`

### Requirement: Packs never save to flash
Repository packs SHALL NOT contain a packet that stores settings in the device's persistent
memory or enters a firmware or bootloader mode. Pack devices SHALL report `save_to_flash` as
unsupported.

#### Scenario: Save requested
- **WHEN** a client asks a pack device to save to flash
- **THEN** the call fails with `unsupported` and nothing is sent

### Requirement: Pack check command
`lightsmith dev pack check [path]` SHALL validate one pack file or every pack under a folder
(default `assets/protocols`), run their examples, and report each problem with file and field.
It SHALL exit `0` when all packs pass and `2` otherwise, and SHALL follow the `lightsmith.v1`
JSON envelope with `--json`.

#### Scenario: Clean repository
- **WHEN** `lightsmith dev pack check` runs in a checkout
- **THEN** it lists every pack with its device count and exits `0`
