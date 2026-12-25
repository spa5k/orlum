# msi-mysticlight-driver Specification

## Purpose

Lets Orlum drive the MSI Mystic Light motherboard RGB controller over USB HID
without ever damaging or permanently reconfiguring the board.

## Requirements

### Requirement: Detection of the MSI Mystic Light controller
The HID detector table SHALL contain an `msi_mysticlight` detector that claims candidates
with VID `0x0DB0` and PID `0x0076` that expose the vendor lighting collection (usage page
`0xFF00` usage `0x01`, or usage page `0x0001` usage `0x00`). It SHALL be ordered before
the LampArray detector and SHALL open only that collection.

#### Scenario: Owner's board is detected
- **WHEN** the HID bus scans a machine with `hid:0db0:0076` exposing `0:ff00/0001`
- **THEN** `devices.list` contains one device of kind `motherboard` with vendor `MSI` and driver `msi_mysticlight`

#### Scenario: Other MSI devices are not claimed
- **WHEN** a candidate has VID `0x0DB0` and a PID other than `0x0076`
- **THEN** the detector does not match it

### Requirement: Protocol variant is probed, never assumed
On open the driver SHALL read the controller's feature report and choose the protocol
variant from the returned report id and length. If the read fails, or the length or
contents match no supported variant, the device SHALL be published with status
`unsupported` and a hint describing the mismatch, and the driver SHALL NOT write to it.

#### Scenario: Unknown report length
- **WHEN** the feature report read returns a length that matches no supported variant
- **THEN** the device appears in `devices.list` with status `unsupported` and a hint naming the observed length
- **AND** no report is written to the device

#### Scenario: Controller held by other software
- **WHEN** the feature report read fails because another program holds the device
- **THEN** the device is published with a non-`ok` status and a hint, and no report is written

### Requirement: Device model
An opened controller SHALL expose one zone per lighting area the board config defines
(onboard LEDs, JRGB headers, JARGB headers). Addressable headers whose LED count the
protocol carries SHALL be resizable linear zones. The device SHALL expose a `Direct`
mode and the controller's hardware modes with their parameters, and SHALL report
`save_to_flash: false`.

#### Scenario: Zones listed
- **WHEN** a client calls `devices.get` for the controller
- **THEN** the result lists every zone with its name, shape and LED count, and the mode list starts with `Direct`

#### Scenario: Static colour per zone
- **WHEN** a client calls `state.set_color` with `zone:<id>/<zone-name>` and `#ff0000`
- **THEN** that zone shows red and the other zones keep their colours

#### Scenario: Hardware mode
- **WHEN** a client calls `state.set_mode` with a listed hardware mode name
- **THEN** the controller runs that mode on its zones

#### Scenario: Off
- **WHEN** a client calls `state.off` for the controller
- **THEN** every zone goes dark

### Requirement: Writes preserve everything except lighting fields
Every write SHALL be built from the last report read from (or successfully written to)
the controller, changing only colour, mode, speed/brightness and LED-count fields. All
other bytes SHALL be written back unchanged. The driver SHALL validate the report id
and exact length before sending and SHALL fail with `device_io` instead of sending a
report of the wrong size.

#### Scenario: Unrelated bytes survive
- **WHEN** the driver sets one zone's colour
- **THEN** every byte outside that zone's lighting fields equals the byte previously read from the controller

#### Scenario: Wrong length is refused
- **WHEN** an internal report buffer does not have the variant's exact length
- **THEN** the write fails with `device_io` and nothing is sent

### Requirement: Never save to flash
The driver SHALL never set the controller's save/persist flag in any report, and
`save_to_flash` SHALL fail with `unsupported`.

#### Scenario: Save requested
- **WHEN** `save_to_flash` is called on the device
- **THEN** it fails with `unsupported` and no report is sent

#### Scenario: Power cycle restores the board's own settings
- **WHEN** the machine is power cycled after Orlum drove the controller
- **THEN** the controller shows the lighting stored before Orlum ran
