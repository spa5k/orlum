# Spec Delta

## Purpose

More LAN lights on the `net` bus: LIFX, WiZ, Yeelight, TP-Link Kasa and Twinkly.

## ADDED Requirements

### Requirement: Five network light drivers, off by default
Lightsmith SHALL provide the experimental drivers `lifx`, `wiz`, `yeelight`, `kasa` and `twinkly`,
each enabled only by its own `config.toml` section (`enabled`, `discovery`,
`[[<name>.device]] host`) and by the driver gate. With a section disabled no socket SHALL be
opened and no discovery packet SHALL be sent for that vendor.

#### Scenario: Nothing enabled
- **WHEN** none of the five sections is enabled
- **THEN** no socket is bound and no packet is sent for these vendors

#### Scenario: Enabled but gated
- **WHEN** `[wiz] enabled = true` is set and `wiz` is not allowed by `[drivers]`
- **THEN** configured WiZ hosts are listed as `unsupported` with the opt-in hint and no packet is sent to them

### Requirement: Rate limits are respected
Each driver SHALL pace frames at or below its vendor's documented limit: LIFX 20 messages per
second per device, WiZ 10 per second, Yeelight 60 commands per minute outside music mode.

#### Scenario: Yeelight without music mode
- **WHEN** a Yeelight bulb refuses music mode
- **THEN** the driver sends at most one colour command per second

### Requirement: Unreachable lights go offline
A configured light that does not answer SHALL be published as `offline` and retried, and SHALL NOT
delay other devices.

#### Scenario: Host down
- **WHEN** a configured LIFX host does not answer at start
- **THEN** the device is listed as `offline` and the daemon start is not delayed

### Requirement: Cloud-credential protocols are not used
Lightsmith SHALL NOT ask for, store or send vendor cloud account credentials. TP-Link devices that
only speak KLAP or Tapo SHALL be reported as unsupported with a hint.

#### Scenario: KLAP device
- **WHEN** a Kasa device answers only on the KLAP protocol
- **THEN** it is listed as `unsupported` with a hint that says why

### Requirement: Golden packets
Each driver's packets SHALL be checked against golden bytes or golden JSON in unit tests, and its
device lifecycle against an in-process fake on 127.0.0.1.

#### Scenario: LIFX SetColor
- **WHEN** the LIFX driver encodes a colour for a known target
- **THEN** the datagram equals the golden bytes, including the header size, protocol and message type fields
