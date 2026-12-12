# Spec Delta

## Purpose

Gives addressable-header zones a sensible LED count out of the box and one deliberate,
admin-only, CLI-driven way to change it, without a UI control and without a restart.

## ADDED Requirements

### Requirement: Driver default LED counts
Every resizable zone SHALL have a driver-defined default LED count. The engine SHALL
resolve a resizable zone's LED count from, in order: `[zones."<device-id>"]` in
`config.toml`, the legacy driver section (`[hid.msi_mysticlight]`), the driver default,
and last the count the controller reports. The resolved count SHALL be clamped to the
zone's resizable range. The `msi_mysticlight` driver's default SHALL be 60 for each of
`JAF`, `JARGB 1`, `JARGB 2` and `JARGB 3`.

#### Scenario: Fresh install lights the headers
- **WHEN** the service opens the MSI Mystic Light controller with no `[zones]` and no `[hid.msi_mysticlight]` entry
- **THEN** `devices.get` reports 60 LEDs for each of the four header zones

#### Scenario: Legacy section still honoured
- **WHEN** `config.toml` has `[hid.msi_mysticlight]` with `"JARGB 1" = 30` and no `[zones]` entry for that device
- **THEN** `JARGB 1` has 30 LEDs and the other headers have 60

#### Scenario: Generic section wins
- **WHEN** both `[zones."<device-id>"]` and `[hid.msi_mysticlight]` set `JARGB 1`
- **THEN** the `[zones]` value is used and the daemon logs one warning naming the zone

#### Scenario: Out-of-range configured value
- **WHEN** `[zones."<device-id>"]` sets a count above the zone's resizable maximum
- **THEN** the count is clamped to the maximum and `daemon.status` carries a warning

### Requirement: devices.resize_zone method
The daemon SHALL provide `devices.resize_zone {id, zone, led_count}` and
`devices.resize_zone {id, zone, default: true}`. `id` MUST be an exact device id and
`zone` SHALL match a zone name case-insensitively. On success the daemon SHALL apply the
new count to the device without a restart, persist it, emit `device.changed`, and return
`{id, zone, led_count, previous, source}` where `source` is `config` or `default`.
`daemon.hello` capabilities SHALL include `zone_resize`.

#### Scenario: Resize a header
- **WHEN** an authorised client calls `devices.resize_zone` with `zone: "JARGB 1"` and `led_count: 30`
- **THEN** the result is `{led_count: 30, previous: 60, source: "config"}`, `devices.get` reports 30 LEDs for that zone, and subscribers receive `device.changed`

#### Scenario: Back to the default
- **WHEN** an authorised client calls it with `default: true`
- **THEN** the configured value is removed, the zone returns to the driver default, and `source` is `default`

#### Scenario: Both or neither of led_count and default
- **WHEN** the params contain both `led_count` and `default`, or neither
- **THEN** the call fails with `invalid_params`

#### Scenario: Count outside the range
- **WHEN** `led_count` is outside the zone's resizable range
- **THEN** the call fails with `invalid_params` and reason `out_of_range`, and the hint states the range

#### Scenario: Zone is not resizable
- **WHEN** the zone has a fixed LED count
- **THEN** the call fails with `unsupported`

#### Scenario: Unknown device or zone
- **WHEN** `id` or `zone` does not exist
- **THEN** the call fails with `not_found`

#### Scenario: Device offline
- **WHEN** the device is known but offline
- **THEN** the count is persisted, the result reports it, and it is applied when the device opens again

### Requirement: Resize needs elevation in service scope
When `lightsmithd` runs as the Windows service, `devices.resize_zone` SHALL be accepted
only from a client whose token is an elevated member of Administrators. Any other client
SHALL receive `permission_denied` with reason `not_elevated`, and nothing SHALL be
changed. In `lightsmithd run` and in `--standalone` mode the current user SHALL be
allowed. No other existing method's privilege changes.

#### Scenario: Normal terminal against the service
- **WHEN** a non-elevated client calls `devices.resize_zone` on the installed service
- **THEN** the call fails with `permission_denied`, reason `not_elevated`, and neither the device nor `config.toml` changes

#### Scenario: Elevated terminal against the service
- **WHEN** an elevated Administrators client makes the same call
- **THEN** it succeeds

#### Scenario: Development daemon
- **WHEN** the same user who started `lightsmithd run` calls it without elevation
- **THEN** it succeeds and the user-scope `config.toml` is updated

### Requirement: Resize is persisted to config.toml
A successful resize SHALL be written to `config.toml` in the resolved data directory as
`"<zone-name>" = <count>` under `[zones."<device-id>"]`, preserving every other key,
table and comment in the file, and replacing the file atomically. `default: true` SHALL
remove the key, and the table when it becomes empty. The daemon SHALL NOT write any
other part of `config.toml`. If the file cannot be parsed or written, the call SHALL
fail with `internal` and the device SHALL keep its previous count.

#### Scenario: Survives a restart
- **WHEN** a zone is resized to 30 and the service restarts
- **THEN** the zone has 30 LEDs after the restart

#### Scenario: Comments preserved
- **WHEN** `config.toml` contains comments and a `[wled]` section before a resize
- **THEN** both are unchanged after it

#### Scenario: Unwritable config
- **WHEN** `config.toml` cannot be replaced
- **THEN** the call fails with `internal`, the hint names the path, and the zone keeps its previous count

### Requirement: Desired state follows the new length
After a resize, or when a saved state or profile is applied to a zone of a different
length, the engine SHALL refit the zone's desired state: a static per-LED colour list is
truncated, or padded by repeating its last colour, and a running effect is re-rendered
over the new LED positions. The device SHALL NOT be left showing stale or partial data.

#### Scenario: Shrinking under a static colour
- **WHEN** a zone showing solid red is resized from 60 to 30
- **THEN** all 30 lights are red and `state.get` reports a colour list consistent with 30 LEDs

#### Scenario: Growing under an effect
- **WHEN** a zone running `rainbow-wave` is resized from 30 to 60
- **THEN** the effect spans all 60 lights without the client reapplying it

### Requirement: lightsmith zone resize command
The CLI SHALL provide `lightsmith zone resize <device> <zone> <count>` and
`lightsmith zone resize <device> <zone> --default`, calling `devices.resize_zone`.
`<device>` SHALL be an exact device id or a selector that matches exactly one device.
The command SHALL support `--json` with the `lightsmith.v1` envelope, SHALL never
prompt, and SHALL map errors to the shared exit codes.

#### Scenario: Human output
- **WHEN** an elevated user runs `lightsmith zone resize kind:motherboard "JARGB 1" 30`
- **THEN** it prints the zone, the previous and new counts and that the value was saved, and exits 0

#### Scenario: JSON output
- **WHEN** the same command runs with `--json`
- **THEN** stdout is one envelope whose `data` is `{id, zone, led_count, previous, source}`

#### Scenario: Not elevated
- **WHEN** it runs from a normal terminal against the service
- **THEN** it exits 5 with code `permission_denied` and a hint to use an elevated terminal

#### Scenario: Ambiguous device
- **WHEN** `<device>` is a selector matching two devices
- **THEN** it exits 2 with `invalid_params` and the hint lists the matching ids

#### Scenario: Count is not a number
- **WHEN** `<count>` is not a non-negative integer and `--default` is absent
- **THEN** it exits 2 with code `usage`

### Requirement: No UI or MCP resize path
The MCP server SHALL NOT expose a tool that changes a zone's LED count, and UI clients
SHALL present LED counts read-only. `list_devices` SHALL keep reporting each zone's
`led_count`.

#### Scenario: Agent asked to fix a strip length
- **WHEN** an MCP client lists the server's tools
- **THEN** no tool can change an LED count, and `docs/agents.md` tells the agent to give the user the `lightsmith zone resize` command
