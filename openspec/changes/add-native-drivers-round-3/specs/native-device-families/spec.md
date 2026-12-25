# Spec Delta

## Purpose

Native support, without the vendor application, for the device families the brand notes describe
as fixed-packet HID protocols.

## ADDED Requirements

### Requirement: New families are experimental
Every driver and protocol pack added by this change SHALL be `experimental` and SHALL open a
device only when `[drivers]` allows it.

#### Scenario: Default configuration
- **WHEN** a device matched only by a round 3 pack is connected and `config.toml` has no `[drivers]` section
- **THEN** the device is listed as `unsupported` with a hint naming the pack, and nothing is sent to it

### Requirement: Whole families come from tables
A pack or driver SHALL list every VID:PID that its primary source lists for the protocol variant
it implements, with the interface filter the source uses. A VID:PID that is shared by unrelated
products SHALL NOT be listed.

#### Scenario: Family coverage
- **WHEN** the primary source lists five product ids for one protocol variant
- **THEN** the pack has five `[[device]]` entries for that variant

### Requirement: Only volatile lighting packets
Packs and drivers added by this change SHALL send only packets that set lighting until the next
power cycle. They SHALL NOT send save-to-flash, profile-store, firmware, bootloader, fan, pump or
key-mapping packets. A family whose colours cannot be set without a persistent write SHALL be left
out and recorded in the notes.

#### Scenario: Family with no volatile path
- **WHEN** a controller applies colours only through a command that also writes its flash
- **THEN** no pack is shipped for it and the brand note says why

### Requirement: Every pack has golden examples
Every lighting pack SHALL carry `[[example]]` vectors written from the protocol source, covering
the first frame with its init packets and each hardware mode it defines, and
`orlum dev pack check` SHALL pass for the repository.

#### Scenario: Pack check
- **WHEN** `orlum dev pack check` runs on the repository
- **THEN** it exits 0 and lists every pack

### Requirement: Interface filter on a declared report
A pack's interface filter SHALL be able to require an output or feature report that the interface
declares, by report id and optionally by length. The check SHALL use only what the operating system
already knows about the interface. An interface whose reports are not known SHALL NOT match such a
filter.

#### Scenario: Controller on Bluetooth
- **WHEN** a DualSense is connected over Bluetooth, where it declares output report `0x31` and not `0x02`
- **THEN** `sony_dualsense` does not claim it and nothing is sent to it

#### Scenario: Controller on USB
- **WHEN** a DualSense is connected over USB and declares output report `0x02`
- **THEN** `sony_dualsense` matches it, whatever its USB interface number is

### Requirement: MSI legacy Mystic Light driver
The experimental `msi_mysticlight_legacy` driver SHALL drive the 112, 162 and 185 byte `0x52`
Mystic Light controllers by reading the report, changing only the static colour bytes of the
driven zones and writing it back with the save byte set to 0. While it is switched off, every
`0db0:0076` device SHALL be claimed and opened by `msi_mysticlight` exactly as before.

#### Scenario: Legacy driver off
- **WHEN** a `0db0:0076` controller is connected and `[drivers]` does not enable `msi_mysticlight_legacy`
- **THEN** `msi_mysticlight` opens or publishes it as before and the legacy driver sends nothing

#### Scenario: Static colour frame
- **WHEN** the legacy driver is enabled and a frame is written to a 185-byte board
- **THEN** only `0x52` reports are sent, their last byte is 0, and only the driven zone records differ from the report read back

### Requirement: Probe examples build only with their feature
The `sensors-probe` and `nvapi-probe` examples SHALL require the `os-sensors` feature.

#### Scenario: Virtual-only test build
- **WHEN** `cargo test -p orlum-drivers --no-default-features --features virtual` runs
- **THEN** it compiles and passes without building the probe examples
