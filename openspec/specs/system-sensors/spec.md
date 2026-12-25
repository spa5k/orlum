# system-sensors Specification

## Purpose

Gives the System health and Graphics card pages real readings from the operating system
and the graphics driver, without any device protocol and without extra privileges.

## Requirements

### Requirement: The os bus
The daemon SHALL provide a bus named `os` whose devices are read from the operating
system or a vendor library. It SHALL be enabled by `[sensors] enabled` in `config.toml`
(default true) and SHALL be built only on Windows. Devices on this bus SHALL have no
zones and SHALL never be written to.

#### Scenario: Disabled
- **WHEN** `config.toml` sets `[sensors] enabled = false`
- **THEN** no `os:` device is listed

#### Scenario: Invalid interval
- **WHEN** `[sensors] interval_ms` is below 1000
- **THEN** 1000 is used and `daemon.status` carries a warning

### Requirement: This PC device
With sensors enabled the daemon SHALL publish one device `os:0000:0000:host` of kind
`system` with read-only, volatile properties `load.cpu` and `load.memory` (percent).
Reading them SHALL work both as LocalSystem and as an unprivileged user.

#### Scenario: Service
- **WHEN** the installed service is running
- **THEN** `properties.get` for `kind:system` returns `load.cpu` and `load.memory` between 0 and 100

#### Scenario: Standalone
- **WHEN** `orlum --standalone prop get kind:system` runs as a normal user
- **THEN** it returns the same two properties

### Requirement: NVIDIA graphics card device
When `[sensors] nvml` is true (the default) and the NVIDIA management library can be
loaded from the system, the daemon SHALL publish one device per NVIDIA GPU with id
`os:10de:<pid4>:gpu<n>`, kind `gpu`, and read-only, volatile properties `temp.gpu`
(celsius), `load.gpu` (percent), `load.gpu_memory` (percent) and `fan.<n>.duty`
(percent) for each fan the library reports, plus `fan.<n>.rpm` where the library
reports a speed. Orlum SHALL NOT ship the library.

#### Scenario: NVIDIA driver installed
- **WHEN** the machine has an NVIDIA GPU and driver
- **THEN** a `gpu` device is listed with a temperature and a load reading

#### Scenario: Library missing
- **WHEN** the library cannot be loaded
- **THEN** no GPU device is published, an info-level log line records why, and no warning or error is surfaced to clients

#### Scenario: A reading is not supported by the card
- **WHEN** the library reports that fan speed is unavailable
- **THEN** the fan properties are left out of the descriptor list and the other readings still work

### Requirement: Sensor polling
Sensor properties SHALL be read at `[sensors] interval_ms` (default 2000) only while a
client is subscribed to `property.changed`; a `properties.get` SHALL otherwise trigger
one fresh read. A failed read SHALL list the property as `unavailable` and SHALL NOT
change the device's status to `error` unless every read fails three times in a row.

#### Scenario: No subscriber
- **WHEN** no client subscribes to `property.changed`
- **THEN** the daemon performs no periodic sensor reads

#### Scenario: Health page open
- **WHEN** a client subscribes to `property.changed`
- **THEN** it receives updated readings about every `interval_ms`, at most once per second per device

#### Scenario: Driver reset
- **WHEN** GPU reads fail three times in a row
- **THEN** the GPU device reports status `error` with a hint and recovers to `ok` on the next successful read
