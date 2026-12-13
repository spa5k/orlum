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
`lightsmith dev pack check` SHALL pass for the repository.

#### Scenario: Pack check
- **WHEN** `lightsmith dev pack check` runs on the repository
- **THEN** it exits 0 and lists every pack

### Requirement: Probe examples build only with their feature
The `sensors-probe` and `nvapi-probe` examples SHALL require the `os-sensors` feature.

#### Scenario: Virtual-only test build
- **WHEN** `cargo test -p lightsmith-drivers --no-default-features --features virtual` runs
- **THEN** it compiles and passes without building the probe examples
