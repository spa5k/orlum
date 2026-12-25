# Spec Delta

## ADDED Requirements

### Requirement: Writable pack properties
This replaces "Pack properties are read-only" of `add-broad-device-support`, and is the only
exception to its "Packs never save to flash": a setting declared `device` is stored by the device.
A pack property SHALL be read-only unless it has a `write` table that states the packets and the
persistence (`device` or `daemon`). A repository pack SHALL have an example for every writable
property. A write SHALL succeed only when the device's reply matches.

#### Scenario: Confirmed write
- **WHEN** a client sets `pointer.dpi` on a Razer mouse and the reply has status `0x02`
- **THEN** the value is reported as set

#### Scenario: No confirmation
- **WHEN** the reply does not match
- **THEN** the write fails with `device_io`

### Requirement: Collection with the pack's feature report
When several collections pass a device's interface filter, the driver SHALL open the one that
declares a feature report of the pack's length, and the first one when none is known to.

#### Scenario: Filter with an interface number only
- **WHEN** interface 3 has a keyboard collection and a collection with a 91-byte feature report
- **THEN** a Razer pack with `interface = { number = 3 }` opens the second one

### Requirement: Razer packs match OpenRazer
Every writable property of a `razer_*` pack, the lighting frame of every Razer keyboard with a
key matrix and the lights of the mice in the recording SHALL be compared in the tests with a recording of what OpenRazer sends.

#### Scenario: Setting without a recording
- **WHEN** a writable property is added to a Razer device and is not in the recording
- **THEN** the pack tests fail

### Requirement: LED names in a matrix zone
A matrix zone MAY name its LEDs with `led_names`. The number of names SHALL equal the number of
LEDs in the zone, and the names SHALL be reported with the LEDs.

#### Scenario: Mouse with a logo and a wheel
- **WHEN** a zone of 2 LEDs has `led_names = ["Wheel", "Logo"]`
- **THEN** the device reports those two names

### Requirement: Device without lights in a pack with lights
A device with `zones = []` SHALL have no zones, no direct control and no effects, and SHALL have at
least one property.

#### Scenario: Settings only
- **WHEN** a mouse with `zones = []` is found by a pack that has a `[direct]` table
- **THEN** its settings can be changed and a colour is refused as `unsupported`
