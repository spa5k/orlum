# Spec Delta

## Purpose

Lets Lightsmith drive any device OpenRGB already supports, by talking to an OpenRGB SDK server
the user runs, until Lightsmith has its own driver for it.

## ADDED Requirements

### Requirement: OpenRGB client bus
`lightsmith-drivers` SHALL provide a bus named `openrgb`, enabled only by `[openrgb] enabled =
true` (default `false`) with `host` (default `127.0.0.1`) and `port` (default `6742`). It SHALL
speak the OpenRGB SDK network protocol as a client, negotiate the protocol version (its own
maximum against the server's) and set the client name `Lightsmith`.

#### Scenario: Server not running
- **WHEN** the bus is enabled and nothing listens on the port
- **THEN** the scan returns no candidates, logs at info level, and the daemon keeps running

### Requirement: OpenRGB controllers become devices
Each controller SHALL be published as a device with id `openrgb:0000:0000:h<hash>` (hash of
host, port, controller name, serial and location), the controller's zones and LEDs, a kind
mapped from the OpenRGB device type, and a `Direct` mode. The driver SHALL be `experimental`
until it has been checked against a real OpenRGB server.

#### Scenario: Controllers listed
- **WHEN** the server reports two controllers
- **THEN** `devices.list` contains two `openrgb:` devices with their zones

### Requirement: Frames and release
A direct frame SHALL be sent as one update-LEDs packet for the controller after selecting its
custom (direct) mode once. On close the driver SHALL only close its connection. It SHALL NOT
send profile, save-mode or resize packets.

#### Scenario: Frame
- **WHEN** a frame of 20 colours is written to a 20-LED controller
- **THEN** one update-LEDs packet with 20 colours is sent

### Requirement: No double ownership
The bridge SHALL skip controllers that correspond to a device Lightsmith drives itself: a
controller SHALL be skipped when its name or location identifies the MSI Mystic Light
controller while the `msi_mysticlight` driver is allowed. The conflict warning for a running
OpenRGB SHALL say that the bridge is an alternative to quitting OpenRGB.

#### Scenario: Motherboard handled natively
- **WHEN** the server lists a controller whose location contains `VID_0DB0&PID_0076` (any case)
- **THEN** the bridge does not publish it
