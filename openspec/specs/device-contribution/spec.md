# device-contribution Specification

## Purpose

What a contributor can see and check when they add or confirm a device: driver status, built-in packs
as examples, test vectors, and a report for an experimental driver.

## Requirements

### Requirement: Driver status in enumeration
`orlum support enumerate` and the MCP tool `support_enumerate` SHALL report `orlum.status` as
`verified` or `experimental` when a driver matches a device, and null when none does. When a
verified and an experimental driver match, they SHALL name the verified one.

#### Scenario: Driver that is off by default
- **WHEN** only an experimental driver matches a connected device
- **THEN** `orlum.status` is `experimental` and the table shows `<driver> (experimental)`

### Requirement: Built-in packs are readable
The CLI SHALL list the built-in protocol packs with every `vid:pid` they cover
(`orlum dev pack list`) and print the text of one (`orlum dev pack show <id>`) without a
repository checkout.

#### Scenario: Unknown pack
- **WHEN** `<id>` is not a built-in pack
- **THEN** the command exits 3

### Requirement: Test vectors are mandatory for lighting packs
A pack with `[direct]` or `[[mode]]` SHALL have at least one `[[example]]`. A pack whose examples
are missing or do not match what it renders SHALL fail `orlum dev pack check`, and as a user pack
SHALL NOT be loaded and SHALL be reported as `pack_rejected`.

#### Scenario: User pack with wrong bytes
- **WHEN** a user pack's `[[example]]` differs from the rendered report
- **THEN** the pack is rejected, the other packs load, and nothing is sent to the device

### Requirement: Report an experimental driver
The repository SHALL offer an issue form to report the result of an experimental driver on real
hardware, and the maintainer guide SHALL say how such a report changes the driver's status.

#### Scenario: Confirmed driver
- **WHEN** an owner reports that the driver works on a named model
- **THEN** the maintainer guide leads to `status = "verified"` and names what that turns on
