# Spec Delta

## Purpose

The Lightsmith IPC protocol (`lightsmith-proto`) is the wire contract between `lightsmithd` and every client (CLI, MCP, UIs in any language). It fixes the framing, the JSON-RPC 2.0 envelope, the handshake and versioning, each method's params and result, the notifications, the error mapping, and the forward-compatibility rules.

## ADDED Requirements

### Requirement: Message framing
Every message in either direction SHALL be one frame: a 4-byte unsigned little-endian length N, followed by exactly N bytes of UTF-8 JSON encoding a single JSON object. N SHALL be between 1 and 1,048,576 (1 MiB), inclusive.

#### Scenario: Round trip
- **WHEN** a client writes a frame with length 27 followed by a 27-byte JSON request
- **THEN** the server decodes exactly that request, and its response arrives as one length-prefixed frame

#### Scenario: Peer closes mid-frame
- **WHEN** a connection ends after a length prefix but before the payload is complete
- **THEN** the receiver discards the partial frame and closes the connection without a response

### Requirement: Frame size limit
A receiver SHALL check the length prefix before reading the payload. When N exceeds 1 MiB or is 0, the server SHALL send an error response with `id` null, JSON-RPC code -32600, `data.code` `invalid_params` and `data.reason` `frame_too_large` (or `empty_frame`), and then close the connection. A sender SHALL refuse to send a frame over 1 MiB and report `invalid_params` locally.

#### Scenario: Oversized frame from client
- **WHEN** a client sends a length prefix of 2,000,000
- **THEN** the server, without reading or allocating 2,000,000 bytes, replies with `data.code` `invalid_params` and reason `frame_too_large`, then closes the connection, and other connections are unaffected

#### Scenario: Client refuses to send an oversized request
- **WHEN** a client library call would serialize a request larger than 1 MiB
- **THEN** the call fails locally with `invalid_params`, and nothing is written to the pipe

#### Scenario: Oversized frame from server
- **WHEN** a client receives a length prefix over 1 MiB
- **THEN** the client closes the connection and reports `internal` with reason `frame_too_large`

### Requirement: JSON-RPC 2.0 envelope
Requests SHALL be JSON-RPC 2.0 request objects (`jsonrpc` "2.0", `method`, optional `params` object, and `id` as a number or string). Responses SHALL echo the request `id` and carry exactly one of `result` or `error`. Server events SHALL be JSON-RPC notifications (no `id`). Batch arrays SHALL be rejected with code -32600 and `data.code` `invalid_params`. Client-sent notifications SHALL be ignored.

#### Scenario: Invalid JSON
- **WHEN** a frame contains `{"jsonrpc":"2.0",` (truncated JSON)
- **THEN** the server responds with code -32700, `data.code` `invalid_params`, `id` null, and keeps the connection open

#### Scenario: Batch request
- **WHEN** a frame contains a JSON array of two requests
- **THEN** the server responds once with code -32600 and `data.code` `invalid_params`, and executes neither request

### Requirement: Request ordering
The server SHALL process requests from one connection in the order received, and send their responses in the same order. Notifications MAY be interleaved between responses. Requests on different connections SHALL be processed independently.

#### Scenario: Pipelined requests
- **WHEN** a client sends `devices.list` (id 1) and `state.get` (id 2) back to back without waiting
- **THEN** it receives the response to id 1 before the response to id 2

### Requirement: Hello handshake
The first request on every connection MUST be `daemon.hello` with params `{protocol: <int>, client: {name: <1-64 chars, no control characters>, kind: "ui"|"cli"|"mcp"|"other"}}`. Its result SHALL be `{protocol, daemon_version, capabilities: [string]}`. Any other method before a successful hello SHALL fail with code -32600, `data.code` `invalid_params` and `data.reason` `handshake_required`. A connection that does not complete the hello within 5 s SHALL be closed.

#### Scenario: Successful hello
- **WHEN** a client sends `daemon.hello {protocol: 1, client: {name: "lightsmith-cli", kind: "cli"}}`
- **THEN** the result is `{protocol: 1, daemon_version: "<semver>", capabilities: [...]}`, and the capabilities include `devices`, `state.static`, `state.mode`, `state.off` and `events`

#### Scenario: Request before hello
- **WHEN** the first request on a connection is `devices.list`
- **THEN** it fails with reason `handshake_required`, and the connection stays open for a hello

#### Scenario: Silent connection
- **WHEN** a client connects and sends nothing for 5 s
- **THEN** the server closes the connection

#### Scenario: Unknown client kind
- **WHEN** hello carries `client.kind` "robot"
- **THEN** the hello fails with `invalid_params`, and the hint lists `ui`, `cli`, `mcp` and `other`

#### Scenario: Invalid client name
- **WHEN** hello carries a `client.name` of 65 characters, or one containing a newline
- **THEN** the hello fails with `invalid_params` naming `client.name`

### Requirement: Protocol version negotiation
The client SHALL send the highest protocol version it supports. The server SHALL reply with min(client version, server maximum) if that is at least the server minimum. Otherwise it SHALL fail with `data.code` `unsupported`, `data.reason` `protocol_version`, and `data.supported` `{min, max}`. A client SHALL close the connection if the negotiated version is one it does not support. This version of the protocol is 1, and only breaking changes increment it.

#### Scenario: Newer client
- **WHEN** a client sends `protocol: 2` to a server whose maximum is 1
- **THEN** the hello result has `protocol: 1`, and the client either continues with version 1 or closes the connection

#### Scenario: Unsupported version
- **WHEN** a client sends `protocol: 0`
- **THEN** the hello fails with `data.code` `unsupported`, reason `protocol_version` and `supported` `{min: 1, max: 1}`, and the CLI maps it to exit code 8

### Requirement: Capability advertisement
The hello result's `capabilities` SHALL list every optional feature group the daemon serves: `devices`, `state.static`, `state.mode`, `state.off`, `state.effect`, `effects`, `profiles`, `events` and `diagnostics.conflicts`. A contract method whose feature group is not advertised SHALL fail with `data.code` `unsupported` and JSON-RPC code -32006.

#### Scenario: Profiles not yet available
- **WHEN** a daemon without a profile store receives `profiles.list`
- **THEN** `profiles` is absent from its hello capabilities, and the call fails with `unsupported` and code -32006

### Requirement: Error object
Every error response SHALL carry a numeric JSON-RPC `code`, a human-readable `message`, and a `data` object. The `data` object has `code` (a stable snake_case string from the contract error set), an optional `hint`, an optional `reason`, and optional structured details. Clients SHALL branch on `data.code` only. `daemon_unavailable` SHALL never appear on the wire.

#### Scenario: Hint carried
- **WHEN** a request fails because no device matches its selector
- **THEN** the error's `data` has `code` `not_found` and a non-empty `hint`

### Requirement: Numeric error codes
The server SHALL use these JSON-RPC codes:

- -32602 for `invalid_params`, plus -32700 for parse errors and -32600 for invalid requests
- -32001 for `not_found`
- -32003 for `permission_denied`
- -32004 for `device_io`
- -32005 for `ownership_conflict`
- -32006 for `unsupported`, or -32601 for an unknown method
- -32009 for `already_exists`
- -32010 for `rate_limited`, with optional `data.retry_after_ms`
- -32603 for `internal`

#### Scenario: Unknown method
- **WHEN** a client calls `lights.dance`
- **THEN** the error has code -32601, `data.code` `unsupported` and `data.reason` `method_not_found`

#### Scenario: Not found mapping
- **WHEN** `devices.get {id: "virtual:0000:0000:none"}` is called
- **THEN** the error has code -32001, `data.code` `not_found`, and a message naming the id

#### Scenario: Codes round-trip
- **WHEN** a client library decodes an error with code -32009 and `data.code` `already_exists`, or -32010 and `rate_limited`
- **THEN** it reports `already_exists` or `rate_limited` respectively, with the message and hint preserved

### Requirement: Color and source shapes
Colors in results and notifications SHALL be `"#rrggbb"` strings. A device's source SHALL be the shared `Source` object tagged by `kind`, or `null` for an unmanaged device:

- `{kind:"off"}`
- `{kind:"static", colors:[...]}`, reported with one color per LED
- `{kind:"hardware_mode", mode_name, params}`
- `{kind:"effect", effect_id, params}`
- `{kind:"external"}`

#### Scenario: Static source serialization
- **WHEN** a 3-LED device holds static red
- **THEN** its source serializes as `{"kind":"static","colors":["#ff0000","#ff0000","#ff0000"]}`

### Requirement: Device summary shape
A DeviceSummary SHALL be `{id, kind, vendor, name, location, serial, status, hint, zones, modes, caps, min_frame_interval_ms, keepalive_interval_ms}`. `status` is the shared device status (`ok`, `offline`, `busy`, `access_denied`, `unsupported` or `error`). Each zone is `{name, shape, led_count, resizable}`, and `modes` is a list of mode names. `serial`, `hint` and `keepalive_interval_ms` may be null.

#### Scenario: Summary of a virtual strip
- **WHEN** the default virtual strip is listed
- **THEN** its summary has kind `led_strip`, status `ok`, hint `null`, one zone with shape `linear` and its LED count, and a non-null `resizable` range

#### Scenario: Device in error
- **WHEN** a device's writes are failing and it is listed
- **THEN** its summary has status `error` and a non-null `hint`

### Requirement: Device methods
The server SHALL implement:

- `devices.list {selector?, wait_scan?}` returns `{devices:[DeviceSummary]}`.
- `devices.get {id}` returns `{device}`, which adds mode params and per-LED names and positions.
- `devices.rescan {}` returns `{added, removed, opening}`, where `opening` lists ids whose open is still in progress.

#### Scenario: List filtered by selector
- **WHEN** `devices.list {selector: "kind:dram"}` is called with 4 virtual DIMMs and other virtual devices present
- **THEN** exactly the 4 DIMM summaries are returned, ordered by id

#### Scenario: Rescan result
- **WHEN** `devices.rescan {}` is called and one new virtual device is found
- **THEN** the result is `{added: [<new id>], removed: [], opening: []}`

### Requirement: Daemon status method
`daemon.status {}` SHALL return `{daemon_version, protocol, pid, mode, started_at, uptime_s, instance, data_dir, log_dir, scan, devices:{total, by_status}, clients, last_changes, warnings}`. `mode` is `service`, `run` or `standalone`. `scan` is `running` or `complete`. `by_status` maps each device status to a count. Times are RFC 3339 UTC strings.

#### Scenario: Status shape
- **WHEN** `daemon.status` is called on a daemon with 4 healthy devices and 1 device in error
- **THEN** the result reports `devices: {total: 5, by_status: {ok: 4, error: 1}}`, along with the pid, mode and uptime

### Requirement: Connected clients in status
The `clients` field of `daemon.status` SHALL list every connection that completed the hello as `{name, kind, connected_at}`, including the caller. Closed connections SHALL be removed.

#### Scenario: Two clients
- **WHEN** a UI client named `tray` is connected and a CLI client calls `daemon.status`
- **THEN** `clients` holds an entry with name `tray` and kind `ui`, and an entry for the CLI client itself

### Requirement: Last changes in status
The `last_changes` field of `daemon.status` SHALL list, per device, the most recent accepted desired-state change as `{device_id, client, method, at}`, where `client` is the attribution `<kind>:<name>` (for example `mcp:claude-code`).

#### Scenario: Attribution in status
- **WHEN** an MCP client named `claude-code` sets a color on one device and a CLI client then calls `daemon.status`
- **THEN** `last_changes` holds `{device_id: <id>, client: "mcp:claude-code", method: "state.set_color", at: <time>}`

### Requirement: Warnings in status
The `warnings` field of `daemon.status` SHALL list current non-fatal problems as `{code, message, hint?}`, such as configuration warnings. Later changes MAY add warning codes. Clients SHALL treat unknown warning codes as displayable text.

#### Scenario: Config warning listed
- **WHEN** `config.toml` contains an unknown key `engine.future_knob` and `daemon.status` is called
- **THEN** `warnings` holds an entry with code `config_unknown_key` whose message names `engine.future_knob`

#### Scenario: No problems
- **WHEN** the daemon started with a valid configuration
- **THEN** `warnings` is an empty array

### Requirement: State query method
`state.get {selector?}` SHALL return `{devices:[{id, source, brightness, status}], active_profile?}` for the selected devices, where `brightness` is the desired-state brightness (0.0–1.0). `active_profile` names the active profile and is omitted when none is active; mvp-04 sets and clears it, and a daemon from this change always omits it. The selector defaults to `all`, and with the default an empty device set SHALL be returned as an empty list rather than `not_found`.

#### Scenario: Empty state on empty daemon
- **WHEN** `state.get {}` is called on a daemon with no devices
- **THEN** the result is `{devices: []}`, with no `active_profile` key

#### Scenario: Brightness reported
- **WHEN** `state.set_color {selector: "<id>", color: "red", brightness: 0.5}` succeeded and `state.get {selector: "<id>"}` is called
- **THEN** the device entry has source `{kind:"static", ...}` and `brightness` 0.5

### Requirement: State mutation methods
The server SHALL implement, each returning the per-device mutation result:

- `state.set_color {selector, color, brightness?, wait?}`
- `state.set_mode {selector, mode_name, params?: {speed?, brightness?, colors?, direction?}, brightness?, wait?}`
- `state.set_effect {selector, effect_id, params?, brightness?, wait?}`
- `state.off {selector, wait?}`

Top-level `brightness` (0.0–1.0) is the desired-state brightness; `params.brightness` is the mode's hardware brightness.

#### Scenario: Set color with CSS name
- **WHEN** `state.set_color {selector: "all", color: "warm white"}` is called
- **THEN** each target device's source becomes static with the parsed color, and each outcome is `applied` or `deferred`

#### Scenario: Brightness out of range
- **WHEN** `state.set_color {selector: "all", color: "red", brightness: 1.5}` is called
- **THEN** it fails with `invalid_params` naming `brightness` and the range 0.0–1.0, and no state changes

#### Scenario: Invalid color
- **WHEN** `state.set_color {selector: "all", color: "#12345"}` is called
- **THEN** it fails with `invalid_params`, the message quotes the input, and the hint lists accepted forms

#### Scenario: Missing required param
- **WHEN** `state.set_color {color: "red"}` is called without `selector`
- **THEN** it fails with code -32602 and `data.code` `invalid_params`, naming `selector`

### Requirement: Per-device mutation result
Every `state.*` mutation and `profiles.load` SHALL return `{devices:[{id, outcome, code?, message?}]}`, with `outcome` one of `applied`, `deferred` (recorded, not yet written: device busy, offline or opening, or the `wait` bound passed), `skipped` (broad-selector match that cannot take the change), `absent` (not connected) or `failed`. `code` and `message` SHALL be present for `skipped` and `failed`. An unsupported explicit device id SHALL fail the whole call with `unsupported`.

#### Scenario: Busy device is deferred
- **WHEN** `state.set_color {selector: "<id>", color: "red"}` targets a device with status `busy`
- **THEN** the call succeeds with that device's outcome `deferred`, its desired state is red, and red is written once the device opens

#### Scenario: Skipped device in result
- **WHEN** `state.set_color {selector: "all", color: "red"}` targets a device without Direct mode among others
- **THEN** that device's entry is `{id, outcome: "skipped", code: "unsupported", message}`

### Requirement: Effect listing method
`effects.list {}` SHALL return `{effects:[EffectInfo]}`, using the core `EffectInfo` (`id`, `name`, `description`, `animated`, `params:[ParamSpec]`). Effect ids are exactly the contract ids `static`, `breathing`, `spectrum-cycle`, `rainbow-wave` and `gradient` once mvp-04 installs its provider. When no effect provider is installed, it SHALL return an empty list instead of failing.

#### Scenario: Effects list without provider
- **WHEN** `effects.list` is called on a daemon without an effect provider
- **THEN** the result is `{effects: []}`

### Requirement: Profile methods
The server SHALL define:

- `profiles.list {}` → `{profiles:[{name, modified}]}`
- `profiles.load {name, wait?}` → the per-device mutation result
- `profiles.save {name, overwrite, selector?}` → `{name, overwritten}`, `overwrite` required
- `profiles.delete {name}` → `{}`

Unless `profiles` is advertised, they SHALL fail with `unsupported`. Saving over an existing profile without `overwrite` is `already_exists` (-32009, exit 9; see mvp-04). Later changes MAY only add optional fields.

#### Scenario: Profiles in this change
- **WHEN** `profiles.save {name: "gaming", overwrite: false}` is called on a daemon from this change
- **THEN** it fails with `unsupported`

#### Scenario: Save params decode
- **WHEN** `profiles.save {name: "kbd", overwrite: true, selector: "kind:keyboard"}` is decoded
- **THEN** the typed request carries the name, `overwrite` true and the selector, and a request without `overwrite` fails with `invalid_params` naming `overwrite`

### Requirement: Diagnostics method
`diagnostics.conflicts {}` SHALL return `{conflicts:[{kind, name, detail}]}`. While `diagnostics.conflicts` is not advertised, it SHALL fail with `unsupported`.

#### Scenario: Diagnostics not yet available
- **WHEN** `diagnostics.conflicts` is called on a daemon from this change
- **THEN** it fails with `unsupported`

### Requirement: Notifications
The server SHALL send these notifications to subscribed connections:

- `device.added {device}` and `device.changed {device}`, with a DeviceSummary
- `device.removed {id}`
- `device.error {id, code, message}`
- `state.changed {id, source, brightness}`
- `profile.changed {name, action: "loaded"|"saved"|"deleted"}`

#### Scenario: Device error notification
- **WHEN** a subscribed client is connected and a device write fails
- **THEN** the client receives `device.error` with that device's id, code `device_io` and a message

### Requirement: Event subscription
`events.subscribe {events?: [name]}` SHALL subscribe the connection to the named notifications, or to all of them when `events` is omitted. Its result is `{subscribed:[name]}`. Unknown names SHALL be ignored and left out of `subscribed`. A connection SHALL receive no notifications before subscribing. A repeated subscribe SHALL replace the previous set.

#### Scenario: Filtered subscription
- **WHEN** a client subscribes with `events: ["state.changed", "future.thing"]` and a color is then applied
- **THEN** `subscribed` is `["state.changed"]`, and the client receives `state.changed` but no `device.*` notifications

### Requirement: Bounded subscriber queues
Each subscribed connection SHALL have its own outgoing notification queue with a capacity of 256. Producing notifications SHALL never wait for a subscriber. When the queue is at least 75% full, a new `state.changed` or `device.changed` SHALL replace any queued notification of the same method for the same device. Other notifications are never dropped. When a notification arrives at a full queue, the server SHALL close that connection.

#### Scenario: Slow subscriber is coalesced
- **WHEN** a subscriber stops reading and 300 `state.changed` events for one device are produced
- **THEN** the connection stays open, and once reading resumes the subscriber receives the latest state for that device

#### Scenario: Overflowing subscriber is disconnected
- **WHEN** a subscriber stops reading while 300 `device.error` events for different devices are produced
- **THEN** the server closes that connection, other clients keep receiving events, and device workers are never delayed

### Requirement: Forward compatibility
Clients SHALL ignore unknown fields in results and notifications, and SHALL skip notifications with unknown method names. They SHALL treat unknown string enum values, such as a new device kind or status, as opaque values without failing. The server SHALL ignore unknown fields in params. New fields SHALL be added only as optional. Removing or retyping a field SHALL require a new protocol version.

#### Scenario: Unknown notification skipped
- **WHEN** a client receives the notification `device.firmware_progress`
- **THEN** it discards it and keeps processing later messages

#### Scenario: Extra field in params
- **WHEN** a client sends `state.off {selector: "all", fade_ms: 200}`
- **THEN** the server ignores `fade_ms` and executes the request

#### Scenario: Unknown device kind
- **WHEN** a result contains a device with `kind: "projector"`
- **THEN** the client keeps the device and exposes the kind as the raw string
