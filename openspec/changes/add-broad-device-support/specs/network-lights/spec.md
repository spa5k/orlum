# Spec Delta

## Purpose

Room lights that offer a documented local network API.

## ADDED Requirements

### Requirement: Network light drivers are opt-in
Each network light driver SHALL be enabled only by its own config section: `[govee]`,
`[elgato]`, `[nanoleaf]`, each with `enabled = false` by default and an optional `device` list
of hosts. With `enabled = true` the driver MAY also discover devices on the local network by
the vendor's documented discovery method. All three SHALL be `experimental` and SHALL also need
the driver gate. Devices SHALL use ids `net:0000:0000:<mac12>` or `net:0000:0000:h<hash>`.

#### Scenario: Nothing enabled
- **WHEN** no network light section is present
- **THEN** Lightsmith sends no discovery traffic for these vendors

### Requirement: Govee LAN
The `govee` driver SHALL use the Govee LAN API (scan on UDP 4001, replies on 4002, control on
4003) and SHALL publish each answering device as kind `light` with one single-LED zone, set
through the colour and brightness commands, at no more than ten commands per second.

#### Scenario: Colour
- **WHEN** a client sets a Govee device to blue
- **THEN** one colour command with r 0, g 0, b 255 is sent to UDP port 4003 of the device

### Requirement: Elgato lights
The `elgato` driver SHALL use the lights HTTP API on port 9123 and SHALL publish Key Light
family devices as kind `light` with one single-LED zone, mapping the frame colour to on/off,
brightness and colour temperature, and Light Strip devices with hue, saturation and brightness.

#### Scenario: Off
- **WHEN** the frame colour is black
- **THEN** the light is switched off

### Requirement: Nanoleaf
The `nanoleaf` driver SHALL use the Nanoleaf OpenAPI on port 16021 with a user-supplied
`token` per device, read the panel layout, publish one LED per light panel, and stream frames
with the external control UDP protocol. Without a token the device SHALL be published as
`access_denied` with a hint that explains pairing.

#### Scenario: No token
- **WHEN** a Nanoleaf host is configured without `token`
- **THEN** the device status is `access_denied` and nothing is sent to it
