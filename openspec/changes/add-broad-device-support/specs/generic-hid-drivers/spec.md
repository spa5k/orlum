# Spec Delta

## Purpose

Covers device families whose open protocol is discovered at run time, so one driver serves
every product that speaks it.

## ADDED Requirements

### Requirement: VIA keyboards
The HID bus SHALL have an experimental `qmk_via` detector that claims candidates exposing usage
page `0xFF60` usage `0x61`. On open it SHALL read the VIA protocol version and the lighting
values, and SHALL publish a keyboard with one single-LED zone whose colour is set through the
VIA lighting value commands (effect, hue, saturation, brightness).

#### Scenario: Solid colour
- **WHEN** `qmk_via` is enabled and a client sets the keyboard to red
- **THEN** the driver sends lighting value commands for effect, hue, saturation and brightness

#### Scenario: Old protocol
- **WHEN** the keyboard reports a VIA protocol version the driver does not know
- **THEN** the device is published as `unsupported` with a hint naming the version

### Requirement: VIA commands that are never sent
The `qmk_via` driver SHALL NOT send the VIA save command, keymap writes, macro writes, EEPROM
reset or bootloader jump commands.

#### Scenario: Colour change does not save
- **WHEN** a colour frame is written
- **THEN** no report with the VIA save command id is sent

### Requirement: Logitech HID++ 2.0 detection
The HID bus SHALL have an experimental `logitech_hidpp` detector that claims candidates with
VID `0x046D` exposing a HID++ long-report collection (usage page `0xFF00` usage `0x0002`, or
`0xFF43` usage `0x0202`). On open it SHALL look up the features it needs through the Root
feature. A device without a lighting or battery feature SHALL NOT be published by this driver.

#### Scenario: Receiver with no device paired
- **WHEN** the Root feature query gets no answer within the timeout
- **THEN** the device is published as `offline` and retried later

### Requirement: Logitech HID++ 2.0 device model
An opened HID++ device SHALL publish one zone per colour LED zone (feature `0x8070` or
`0x8071`), `battery.level` and `battery.charging` when a battery feature is present, and
read-only `pointer.dpi` when feature `0x2201` is present. It SHALL use only volatile
(non-persistent) lighting calls.

#### Scenario: Mouse with two LED zones
- **WHEN** `logitech_hidpp` is enabled and a mouse reports two zones through feature `0x8070`
- **THEN** the device has two single-LED zones and accepts direct frames
