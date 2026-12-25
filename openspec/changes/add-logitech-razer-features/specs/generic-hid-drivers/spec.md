# Spec Delta

## ADDED Requirements

### Requirement: Logitech HID++ settings
The `logitech_hidpp` driver SHALL publish a writable property for each settings feature the device
reports (see `docs/protocols/logitech.md`), with persistence `daemon`. It SHALL NOT write the
device's flash. A device with settings but no lights and no battery SHALL be published.

#### Scenario: Mouse with extended DPI
- **WHEN** a mouse reports feature `0x2202` with a lift-off distance
- **THEN** it has `pointer.dpi` with the sensor's own range and `pointer.lift_off`

#### Scenario: Mouse on its own memory
- **WHEN** a mouse with `pointer.settings_source` = `device` keeps its own speed after a write
- **THEN** the write fails with `device_io` and a hint that names `pointer.settings_source`

### Requirement: Logitech lighting claim
The driver SHALL claim the lights before the first frame and give them back when it closes the
device, except on devices with per-key lighting features.

#### Scenario: Close
- **WHEN** a device whose lights were claimed is closed
- **THEN** the release request is sent
