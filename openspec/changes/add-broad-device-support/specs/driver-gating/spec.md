# Spec Delta

## Purpose

Lets Lightsmith ship drivers nobody has tested on hardware without letting them touch a device
until the user opts in.

## ADDED Requirements

### Requirement: Detectors declare a stability
Every detector SHALL report a stability of `verified` or `experimental`. A driver whose protocol
has not been confirmed on real hardware by a maintainer or the owner SHALL be `experimental`.
The default for existing detectors (`msi_mysticlight`, `lamparray`, `wled`, `virtual`, `host`,
`nvml`) SHALL be `verified`.

#### Scenario: New pack driver
- **WHEN** a protocol pack has `status = "experimental"`
- **THEN** its detector reports stability `experimental`

### Requirement: The `[drivers]` section
`config.toml` SHALL accept a `[drivers]` table with `experimental` (boolean, default `false`),
`enable` (array of driver names, default empty), `disable` (array of driver names, default
empty) and `user_packs` (boolean, default `false`). Unknown keys and wrong types SHALL produce
config warnings and fall back to the defaults.

#### Scenario: Wrong type
- **WHEN** `[drivers] experimental = "yes"` is set
- **THEN** a config warning is reported and `experimental` is `false`

### Requirement: Which drivers may open devices
A driver SHALL be allowed to open devices when it is not listed in `disable` and it is either
`verified`, or listed in `enable`, or `experimental = true` is set. `disable` SHALL win over
`enable`.

#### Scenario: Default configuration
- **WHEN** `config.toml` has no `[drivers]` section
- **THEN** verified drivers open devices and no experimental driver opens any device

#### Scenario: One experimental driver enabled
- **WHEN** `[drivers] enable = ["razer_chroma"]` is set
- **THEN** `razer_chroma` may open devices and other experimental drivers may not

#### Scenario: Verified driver disabled
- **WHEN** `[drivers] disable = ["lamparray"]` is set
- **THEN** the LampArray driver opens no device

### Requirement: Detector choice respects the gate
For each candidate the first matching allowed detector in table order SHALL open it. If no
allowed detector matches but a switched-off detector does, the device SHALL be published with
status `unsupported` and a hint that names the driver, says it is experimental (or disabled)
and gives the `[drivers]` line that enables it. The open error SHALL carry reason
`experimental_disabled`. No report SHALL be written to, and no handle opened on, such a device.

#### Scenario: Experimental driver is off
- **WHEN** a candidate is matched only by the experimental driver `logitech_hidpp` and the gate does not allow it
- **THEN** `devices.list` contains the device with status `unsupported` and a hint containing `enable = ["logitech_hidpp"]`
- **AND** the device was never opened

#### Scenario: Verified driver wins over a switched-off one
- **WHEN** a candidate is matched by a switched-off experimental driver and by the allowed `lamparray` driver
- **THEN** `lamparray` opens the device
