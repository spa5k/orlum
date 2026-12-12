# Spec Delta

## Purpose

Lets devices expose non-lighting capabilities (battery, connection, pointer speed,
buttons, audio, microphone, power, fans, sensors) as self-describing properties that
UIs, the CLI and agents can read, render and change uniformly.

## ADDED Requirements

### Requirement: Property descriptors
A device record returned by `devices.list`, `devices.get`, `device.added` and
`device.changed` SHALL carry `properties`, a list of `PropertySpec` objects
`{id, group, label, access, type, min?, max?, step?, unit?, options?, volatile,
persistence, hint?}`. A device with no such capabilities SHALL report an empty list.
`daemon.hello` capabilities SHALL include `properties`.

#### Scenario: Mouse descriptors
- **WHEN** a client calls `devices.get` for the virtual mouse
- **THEN** `properties` includes `battery.level` (number, percent, read, volatile), `pointer.dpi` (number with min, max and step, read_write, persistence `device`) and `buttons.1.action` (enum with labelled options)

#### Scenario: Lighting-only device
- **WHEN** a client calls `devices.get` for the MSI Mystic Light controller
- **THEN** `properties` is an empty list and every lighting field is unchanged

#### Scenario: Old client
- **WHEN** a client that predates this change reads a device record
- **THEN** it ignores `properties` and works as before

### Requirement: Property descriptor fields
In a `PropertySpec`, `access` SHALL be `read` or `read_write`; `type` SHALL be `bool`,
`number` or `enum`; `group` SHALL be one of `battery`, `connection`, `pointer`,
`buttons`, `audio`, `microphone`, `power`, `fans`, `sensors`; and `persistence` SHALL be
`device`, `daemon` or `none`. A `number` spec SHALL state `min` and `max`, and an `enum`
spec SHALL list `options` as `{value, label}`.

#### Scenario: Number descriptor
- **WHEN** a driver publishes a `number` property
- **THEN** its descriptor states `min` and `max`, and `unit` when the value has one

#### Scenario: Enum descriptor
- **WHEN** a driver publishes an `enum` property
- **THEN** its descriptor lists every allowed value with a display label

#### Scenario: Unknown group from a newer daemon
- **WHEN** a client meets a descriptor whose `group` it does not know
- **THEN** it can still render the property from `label`, `type` and `access`

### Requirement: Well-known property ids
A driver exposing a capability whose meaning matches a well-known id from
`openspec/config.yaml` ("Properties") SHALL use that id, its unit and its value
convention: percentages 0–100 with unit `percent`, temperatures in `celsius`, speeds in
`rpm`, and the documented enum values for `connection.type` and `connection.link`.
Other properties SHALL use an id under their group's prefix. Every property SHALL have a
plain-language `label`.

#### Scenario: Battery convention
- **WHEN** any driver reports a battery
- **THEN** it is `battery.level` with a value between 0 and 100 and unit `percent`

#### Scenario: Driver-specific property
- **WHEN** a headset driver exposes a voice-prompt switch that has no well-known id
- **THEN** it is published under the `audio.` prefix with its own id and a label

### Requirement: Additional device kinds and fields
Device kinds SHALL additionally include `microphone` and `system`, valid in `kind:`
selectors. Device records MAY carry `firmware_version` as a string. Both additions SHALL
be optional for clients to understand.

#### Scenario: kind selector
- **WHEN** a client lists devices with selector `kind:system`
- **THEN** the "This PC" device is returned when sensors are enabled

#### Scenario: Firmware shown
- **WHEN** a driver knows the device's firmware version
- **THEN** `devices.get` includes `firmware_version`, and it is absent otherwise

### Requirement: Devices without zones are not lighting targets
A device with no zones SHALL be left out of broad selectors (`all`, `kind:`, `name:`) in
`state.*` methods, `profiles.save` and `profiles.load` without a `skipped` outcome or
warning. Addressing it by exact id in a `state.*` method SHALL fail with `unsupported`.

#### Scenario: Colour everything
- **WHEN** a client calls `state.set_color` with selector `all` while "This PC" is present
- **THEN** the result lists only lighting devices and contains no entry for "This PC"

#### Scenario: Explicit id
- **WHEN** a client calls `state.set_color` with the id of "This PC"
- **THEN** the call fails with `unsupported`

### Requirement: properties.get method
The daemon SHALL provide `properties.get {selector?, ids?}` (selector default `all`)
returning `{devices: [{id, values, unavailable}]}` for every matched device that has
properties, where `values` maps property ids to current values and `unavailable` lists
requested ids the device could not read. It SHALL NOT change any device setting. A
value SHALL be served from the engine's cache when it is no older than the device's poll
interval, and read from the device otherwise.

#### Scenario: Read everything
- **WHEN** a client calls `properties.get` with no params
- **THEN** each device with properties is listed with its current values

#### Scenario: Selected ids
- **WHEN** a client calls it with `ids: ["battery.level"]` and selector `kind:mouse`
- **THEN** each mouse entry contains only `battery.level`

#### Scenario: Device asleep
- **WHEN** a wireless device does not answer a read
- **THEN** its entry lists the ids under `unavailable` with the last known values omitted, and the call still succeeds

#### Scenario: Unknown property id
- **WHEN** `ids` names a property no matched device has
- **THEN** the call fails with `not_found` and reason `unknown_property`

#### Scenario: Selector matches nothing
- **WHEN** the selector matches no device
- **THEN** the call fails with `not_found`

### Requirement: properties.set method
The daemon SHALL provide `properties.set {selector, values}` returning the per-device
mutation result shape `{devices: [{id, outcome, code?, message?}]}`. Under a broad
selector, a device lacking any named property SHALL be `skipped`; for an exact device id
it SHALL fail the call with `not_found` and reason `unknown_property`. A successful
write SHALL be attributed in `daemon.status` `last_changes` like a lighting change.

#### Scenario: Change pointer speed
- **WHEN** a client sets `pointer.dpi` to 1600 on the virtual mouse
- **THEN** the outcome is `applied`, `properties.get` returns 1600, and subscribers receive `property.changed`

#### Scenario: Device offline
- **WHEN** the target device is offline
- **THEN** a property with persistence `daemon` gives `deferred` and is applied on reconnect, and a property with persistence `device` or `none` gives `failed` with code `device_io`

#### Scenario: Broad selector over mixed devices
- **WHEN** a client sets `pointer.dpi` with selector `all`
- **THEN** mice with that property are `applied` and devices without it are `skipped`

#### Scenario: Exact device without the property
- **WHEN** a client sets `pointer.dpi` on the exact id of a headset
- **THEN** the call fails with `not_found` and reason `unknown_property`

### Requirement: Property writes are validated before sending
Before anything is sent to a device, the engine SHALL validate every value in a
`properties.set` call against its descriptor: type, `min`, `max`, `step`, enum `options`
and `access`. For each device the write SHALL be all-or-nothing: if any value is
invalid for that device, none of that device's values SHALL be sent.

#### Scenario: Out of range
- **WHEN** a value is above the descriptor's `max`
- **THEN** that device's outcome is `failed` with code `invalid_params`, reason `out_of_range`, and nothing is written to it

#### Scenario: Read-only property
- **WHEN** a client sets `battery.level`
- **THEN** that device's outcome is `failed` with code `invalid_params` and reason `read_only`

#### Scenario: One bad value blocks the device's write
- **WHEN** a call sets one valid and one invalid property on the same device
- **THEN** neither is written

### Requirement: Property writes are serialized with other device I/O
Property reads and writes SHALL run on the owning device's worker through its ordered
command queue. They SHALL NOT interleave with a lighting frame or another report on the
same device.

#### Scenario: Write during an effect
- **WHEN** `properties.set` targets a device that is rendering an effect at 30 fps
- **THEN** the write is sent between frames and the effect continues

### Requirement: property.changed notification
The daemon SHALL emit `property.changed {id, values}` with only the changed values when
a property changes through a write, a device report or polling. Under subscriber queue
pressure, `property.changed` SHALL be dropped before other notifications.

#### Scenario: Write is announced
- **WHEN** one client sets `pointer.dpi`
- **THEN** other subscribed clients receive `property.changed` with only that value

#### Scenario: Unknown to old clients
- **WHEN** a client that predates this change receives `property.changed`
- **THEN** it ignores the notification and stays connected

### Requirement: Volatile updates are opt-in and throttled
Changes to volatile properties SHALL be coalesced to at most one notification per device
per second and SHALL be delivered only to subscribers that named `property.changed` in
`events.subscribe`. The engine SHALL poll volatile properties only while at least one
such subscriber is connected. A later `events.subscribe` call on the same connection
SHALL replace that connection's event list, so a client can stop volatile updates.

#### Scenario: Client stops watching
- **WHEN** the only subscriber that named `property.changed` calls `events.subscribe` again without it
- **THEN** the engine stops periodic reads

#### Scenario: Nobody is watching
- **WHEN** no client has subscribed to `property.changed`
- **THEN** the engine sends no periodic read to any device

#### Scenario: Live battery
- **WHEN** a client subscribed with `events: ["property.changed"]` and a battery level changes
- **THEN** it receives one `property.changed` for that device within the poll interval

#### Scenario: Default subscription
- **WHEN** a client subscribed without naming events and a user sets `pointer.dpi`
- **THEN** it receives the non-volatile `property.changed`, and receives no volatile sensor updates

### Requirement: Property persistence
A property written with persistence `daemon` SHALL be recorded in `state.toml` under its
device and reapplied after the device opens and after resume from sleep. Properties with
persistence `device` or `none` SHALL NOT be stored by Lightsmith. Standalone mode SHALL
NOT read or write `state.toml`.

#### Scenario: Device forgets on power loss
- **WHEN** a `daemon`-persisted property was set, and the device is unplugged and plugged in again
- **THEN** the engine writes the stored value back after open

#### Scenario: Stored on the device
- **WHEN** a `device`-persisted property is set
- **THEN** `state.toml` does not contain it

### Requirement: Write safety rules
The engine SHALL reject a `buttons.*` write on a device of kind `mouse` that would leave
no button mapped to the primary click, with `invalid_params` and reason `out_of_range`.
`fan.<n>.duty` SHALL be published with access `read` by every driver in this change. A
driver SHALL write to a device's persistent memory only for properties it declares with
persistence `device`. No property SHALL start a firmware update.

#### Scenario: Unmapping the only click
- **WHEN** the left button is the only button mapped to `click` and a client sets it to `none`
- **THEN** the write is rejected and the hint says another button must be set to click first

#### Scenario: Fan duty is read-only
- **WHEN** a client sets `fan.1.duty`
- **THEN** the outcome is `failed` with reason `read_only`

### Requirement: Virtual devices expose properties
With virtual devices enabled, the virtual mouse SHALL expose battery, connection,
pointer speed, polling rate and at least five button properties; a virtual headset
SHALL expose battery, connection, sidetone on/off and level, an EQ preset, ten EQ bands,
microphone gain and mute, and auto power-off; and a virtual system device SHALL expose
synthetic temperature, load and fan-speed readings. Writes SHALL be held in memory and
readable back.

#### Scenario: UI development without hardware
- **WHEN** `lightsmithd run --virtual` is running
- **THEN** `properties.get` returns values for every group in the property model

### Requirement: prop CLI commands
The CLI SHALL provide `lightsmith prop list [<selector>]`, `prop get <selector>
[<id>...]` and `prop set <selector> <id>=<value>...`, with `--json` envelopes, no
prompts and the shared exit codes. `prop set` SHALL parse values by the descriptor's
type. `lightsmith watch --events property.changed` SHALL stream property changes.

#### Scenario: List
- **WHEN** a user runs `lightsmith prop list kind:mouse`
- **THEN** each property is shown with its label, value, unit and whether it can be changed

#### Scenario: Set
- **WHEN** a user runs `lightsmith prop set kind:mouse pointer.dpi=1600`
- **THEN** the value is applied and the command exits 0

#### Scenario: Malformed assignment
- **WHEN** an argument has no `=`
- **THEN** the command exits 2 with code `usage`

#### Scenario: Wrong type
- **WHEN** a user sets a `bool` property to `banana`
- **THEN** the command exits 2 with `invalid_params` and the hint shows accepted values

### Requirement: MCP property tools
The MCP server SHALL add `get_properties {selector?, ids?}` with `readOnlyHint: true`,
and `set_property {selector, property, value}` with `readOnlyHint: false`, both with
JSON-Schema inputs that reject unknown properties and structured outputs matching the
IPC results. `set_property` SHALL share the session rate limit of the lighting tools.
`list_devices` SHALL report each device's property ids. The six tools from the MVP SHALL
remain unchanged.

#### Scenario: Agent reads battery
- **WHEN** an agent calls `get_properties` with `ids: ["battery.level"]`
- **THEN** it receives each matching device's level in `structuredContent`

#### Scenario: Agent write is rate limited
- **WHEN** an agent exceeds 10 lighting or property changes in one second
- **THEN** the next `set_property` fails with `rate_limited` and `retry_after_ms`

#### Scenario: Invalid value from an agent
- **WHEN** an agent sets a value outside the descriptor's range
- **THEN** the tool returns `isError: true` with code `invalid_params` and a hint stating the range
