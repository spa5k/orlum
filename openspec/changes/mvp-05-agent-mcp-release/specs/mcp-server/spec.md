# Spec Delta

## Purpose

`lightsmith mcp` is a Model Context Protocol server that lets AI agents (Claude Code, Claude Desktop, any MCP client) discover Lightsmith devices and change lighting through a small, schema-described, self-correcting tool set. It talks to the Lightsmith Windows service over its named pipe, or to an embedded engine.

## ADDED Requirements

### Requirement: Stdio MCP server subcommand
`lightsmith mcp` SHALL run an MCP server over stdio that speaks MCP JSON-RPC on stdin/stdout and completes the MCP `initialize` handshake. It SHALL advertise the `tools` capability only and report server name `lightsmith` with the Lightsmith version. stdout SHALL carry only MCP protocol messages. All logs and diagnostics SHALL go to stderr. The process SHALL exit 0 when stdin reaches EOF.

#### Scenario: Handshake succeeds
- **WHEN** an MCP client spawns `lightsmith mcp` and sends `initialize`
- **THEN** the server responds with serverInfo name `lightsmith` and the same version as `lightsmith --version`, and its capabilities include `tools` but not `resources` or `prompts`

#### Scenario: Nothing but protocol on stdout
- **WHEN** the server logs a warning (for example "daemon unavailable") while running
- **THEN** the warning appears on stderr and every line on stdout parses as an MCP JSON-RPC message

#### Scenario: Client disconnects
- **WHEN** the MCP client closes the server's stdin
- **THEN** the server closes its service connection and exits with code 0 within 2 seconds

### Requirement: Exactly six MVP tools
`tools/list` SHALL return exactly these tools: `list_devices`, `get_state`, `set_color`, `apply_effect`, `load_profile`, `save_profile`. Each tool SHALL have a JSON-Schema `inputSchema` that rejects unknown properties, an `outputSchema`, a title, and a description.

#### Scenario: Tool inventory
- **WHEN** a client calls `tools/list`
- **THEN** the response contains exactly the six named tools, each with `inputSchema`, `outputSchema`, `title`, `description` and `annotations`

#### Scenario: Deferred tools are absent
- **WHEN** a client calls a tool named `set_leds`, `undo`, `describe_layout` or `delete_profile`
- **THEN** the server answers with an MCP protocol error for an unknown tool, and no daemon request is made

### Requirement: Tool annotations
Each tool SHALL carry MCP annotations as follows:
- `list_devices` and `get_state`: readOnlyHint true.
- `set_color`, `apply_effect` and `load_profile`: readOnlyHint false, destructiveHint false, idempotentHint true.
- `save_profile`: readOnlyHint false, destructiveHint true (it can overwrite a stored profile), idempotentHint false.

All tools SHALL set openWorldHint false.

#### Scenario: Read-only tools are marked
- **WHEN** a client inspects the annotations of `list_devices` and `get_state`
- **THEN** both have `readOnlyHint: true` and `openWorldHint: false`

#### Scenario: Overwriting tool is marked destructive
- **WHEN** a client inspects the annotations of `save_profile`
- **THEN** it has `readOnlyHint: false`, `destructiveHint: true` and `idempotentHint: false`

#### Scenario: Lighting changes are idempotent and non-destructive
- **WHEN** a client inspects `set_color`, `apply_effect` and `load_profile`
- **THEN** each has `readOnlyHint: false`, `destructiveHint: false` and `idempotentHint: true`

### Requirement: LLM-oriented tool descriptions
Every tool description SHALL be written for an LLM reader. It SHALL state what the tool does, when to call it, and what it returns. Descriptions of tools that take a selector SHALL include the selector grammar with examples. Descriptions of tools that take a color SHALL list the accepted color forms with examples. `apply_effect` SHALL list the available effect ids and their parameters.

#### Scenario: Selector grammar is discoverable
- **WHEN** an agent reads the `set_color` description
- **THEN** it documents `all`, an exact device id, `kind:<kind>`, `name:<glob>`, `zone:<device-id>/<zone-name>` and comma-separated unions, each with an example

#### Scenario: Color forms are discoverable
- **WHEN** an agent reads the `set_color` description
- **THEN** it lists `#rgb`, `#rrggbb`, `rrggbb`, `rgb()`, `hsl()`, CSS names, `off` and Kelvin such as `2700k`, with an example of each

#### Scenario: Effects are discoverable without a list tool
- **WHEN** an agent reads the `apply_effect` description
- **THEN** it names every built-in effect id with its parameters, their types, ranges and defaults

### Requirement: list_devices tool
`list_devices` SHALL accept an optional `selector` (default `all`). It SHALL return structured content `{devices: [...], conflicts: [...]}`. Each device entry has `id`, `name`, `vendor`, `kind`, `status`, an optional `hint`, `led_count`, `zones` (each with `name` and `led_count`) and `capabilities`. `conflicts` carries the entries from `diagnostics.conflicts` (for example running vendor software or Windows Dynamic Lighting), or is empty when that capability is not advertised.

#### Scenario: List all devices
- **WHEN** the daemon has three virtual devices and the agent calls `list_devices` with no arguments
- **THEN** the result has `isError: false` and `structuredContent.devices` has three entries with the listed fields

#### Scenario: Filter by selector
- **WHEN** the agent calls `list_devices` with `selector: "kind:keyboard"`
- **THEN** only keyboard devices are returned

#### Scenario: No devices present
- **WHEN** the daemon has no devices and the agent calls `list_devices`
- **THEN** the result is `isError: false` with `devices: []`, and the text content hints that the user may need to connect hardware or resolve the reported `conflicts`

#### Scenario: Device with a status hint
- **WHEN** a device reports status `access_denied` with a hint
- **THEN** its entry carries `status: "access_denied"` and the same `hint`, so the agent can relay it to the user

### Requirement: get_state tool
`get_state` SHALL accept an optional `selector` (default `all`). It SHALL call `state.get` and return `{devices: [{id, source, brightness, status, last_change}], active_profile}`. `source` is the contract `Source` tagged by `kind` (with `colors`, `mode_name` or `effect_id` and `params`), or null when unmanaged. `active_profile` is `state.get`'s value, or null when omitted. `last_change` is `{client, method, at}` from `daemon.status` `last_changes`, or null.

#### Scenario: Snapshot after a color change
- **WHEN** the agent sets `all` to `red` and then calls `get_state`
- **THEN** every device reports `source.kind: "static"` with `colors` of `#ff0000`, `active_profile` is null, and `last_change.client` is `mcp:<client-name>`

#### Scenario: Active profile reported
- **WHEN** the agent loads profile `gaming` and then calls `get_state`
- **THEN** the result has `active_profile: "gaming"`

#### Scenario: Read-only call changes nothing
- **WHEN** the agent calls `get_state`
- **THEN** no `state.changed` notification is emitted by the daemon

### Requirement: set_color tool
`set_color` SHALL accept a required `selector`, a required `color` and an optional `brightness` number (0.0–1.0). It SHALL call `state.set_color`, passing `brightness` unchanged as the desired-state brightness, and return `{devices, color, brightness}`: `devices` is the per-device mutation result passed through, `color` the normalized `#rrggbb` (brightness not applied) and `brightness` the value sent, or null.

#### Scenario: Set a named color
- **WHEN** the agent calls `set_color` with `selector: "all"` and `color: "warm white"`
- **THEN** all devices switch to static warm white, and every entry in `devices` has outcome `applied` or `deferred`

#### Scenario: Kelvin with brightness
- **WHEN** the agent calls `set_color` with `color: "2700k"` and `brightness: 0.5`
- **THEN** the service receives `state.set_color` with `brightness: 0.5`, the devices show the 2700 K white at half intensity, and `color` in the result is the normalized hex value of 2700 K

#### Scenario: Invalid color
- **WHEN** the agent calls `set_color` with `color: "sunsetish"`
- **THEN** the result is a tool error with code `invalid_params`, a message naming the bad value, and a hint listing the accepted color forms. No device changes.

#### Scenario: Brightness out of range
- **WHEN** the agent calls `set_color` with `brightness: 1.5`
- **THEN** the result is a tool error with code `invalid_params` and a hint stating the 0.0–1.0 range

### Requirement: Per-device results map to tool success
For tools that return the per-device mutation result (`set_color`, `apply_effect`, `load_profile`), the MCP server SHALL apply the contract's CLI rule: the call succeeds if any device is `applied` or `deferred` (or, for `load_profile`, every listed device is `absent`), and otherwise it is a tool error with the code of the first `failed` device. A busy device SHALL appear as `deferred`, never as an error.

#### Scenario: Busy device is deferred
- **WHEN** the agent calls `set_color` on a device whose status is `busy`
- **THEN** the result is a success, and that device's entry has outcome `deferred`

#### Scenario: Only target fails
- **WHEN** the agent calls `set_color` on one device id and that device's write fails
- **THEN** the result is a tool error with code `device_io`

### Requirement: apply_effect tool
`apply_effect` SHALL accept a required contract `effect` id (`static`, `breathing`, `spectrum-cycle`, `rainbow-wave` or `gradient`), an optional `selector` (default `all`), optional `params` and an optional `brightness` (0.0–1.0). It SHALL call `state.set_effect` and return `{devices, effect, params}`: `devices` is the per-device mutation result passed through (devices without Direct mode are `skipped`), and `params` the effective values with defaults filled in.

#### Scenario: Apply rainbow wave everywhere
- **WHEN** the agent calls `apply_effect` with `effect: "rainbow-wave"` and no selector
- **THEN** all devices run the effect, and the result echoes the effective params including defaults

#### Scenario: Device without Direct mode
- **WHEN** the agent applies `spectrum-cycle` to `all` and one device lacks Direct mode
- **THEN** the result is a success, and that device's entry has outcome `skipped` with code `unsupported`

#### Scenario: Unknown effect
- **WHEN** the agent calls `apply_effect` with `effect: "disco"`
- **THEN** the result is a tool error with code `not_found` and a hint listing the valid effect ids

#### Scenario: Invalid effect parameter
- **WHEN** the agent passes a parameter value outside its declared range
- **THEN** the result is a tool error with code `invalid_params` and a hint stating the parameter's range and default

### Requirement: load_profile tool
`load_profile` SHALL accept a required profile `name`. It SHALL apply the stored profile through `profiles.load` and return `{name, devices: [{id, outcome, code?, message?}]}`, passing the per-device mutation result through unchanged: profile devices that are not currently present have outcome `absent`, and devices that could not take their entry have outcome `skipped`.

#### Scenario: Load an existing profile
- **WHEN** the agent calls `load_profile` with `name: "gaming"` and the profile exists
- **THEN** device state matches the profile, and every entry in `devices` has outcome `applied` or `deferred`

#### Scenario: Profile with an absent device
- **WHEN** the agent loads a profile that lists a device which is not connected
- **THEN** the result is a success, and that device's entry has outcome `absent`

#### Scenario: Profile not found
- **WHEN** the agent calls `load_profile` with a name that has no stored profile
- **THEN** the result is a tool error with code `not_found` and a hint that lists the existing profile names

### Requirement: save_profile tool
`save_profile` SHALL accept a required `name` and an optional `overwrite` boolean (default false). It SHALL snapshot the current desired state through `profiles.save`, always sending `overwrite` explicitly (false when omitted), and return the method's result `{name, overwritten}`. Without `overwrite: true`, saving over an existing profile SHALL fail with `already_exists` (CLI exit 9).

#### Scenario: Save a new profile
- **WHEN** the agent calls `save_profile` with `name: "sunset"` and no profile has that name
- **THEN** the profile is stored, and the result is `{name: "sunset", overwritten: false}`

#### Scenario: Profile exists without overwrite
- **WHEN** the agent calls `save_profile` with `name: "gaming"`, that profile exists, and `overwrite` is absent
- **THEN** the result is a tool error with code `already_exists`, a message saying the profile already exists, and a hint to retry with `overwrite: true` only if the user agreed. The stored profile is unchanged.

#### Scenario: Explicit overwrite
- **WHEN** the agent calls `save_profile` with `name: "gaming"` and `overwrite: true`
- **THEN** the profile is replaced, and the result has `overwritten: true`

#### Scenario: Invalid profile name
- **WHEN** the agent calls `save_profile` with a name that the profile store rejects (for example one containing `\`)
- **THEN** the result is a tool error with code `invalid_params` and a hint describing the allowed name characters

### Requirement: Structured results
Every successful tool result SHALL include `structuredContent` that validates against the tool's `outputSchema`. It SHALL also include one text content block holding the same data serialized as JSON, for clients that ignore structured content.

#### Scenario: Structured and text forms agree
- **WHEN** any tool succeeds
- **THEN** `structuredContent` validates against the tool's `outputSchema`, and the text block parses as JSON equal to `structuredContent`

### Requirement: Tool errors carry code, message and hint
Failures of a well-formed tool call SHALL be returned as a tool result with `isError: true`, never as an MCP protocol error. The text content SHALL be JSON `{"ok":false,"error":{"code","message","hint"}}`. `code` SHALL be one of the shared contract error codes (including `already_exists` and `rate_limited`); the MCP server SHALL NOT define codes of its own. Protocol errors are reserved for unknown tools and input that fails the schema.

#### Scenario: Engine error is mapped
- **WHEN** the daemon answers a request with JSON-RPC error data code `device_io`
- **THEN** the tool result has `isError: true` and code `device_io`, the service's message, and a non-empty hint

#### Scenario: Schema violation is a protocol error
- **WHEN** a client calls `set_color` without the required `color` property
- **THEN** the server returns an MCP invalid-params protocol error, and no daemon request is made

### Requirement: Selector errors are self-correctable
Selectors SHALL be passed unchanged to the engine, which alone resolves them. A malformed selector SHALL produce a tool error with code `invalid_params` and a hint that summarizes the grammar. A well-formed selector that matches nothing SHALL produce a tool error with code `not_found` and a hint to call `list_devices`.

#### Scenario: Malformed selector
- **WHEN** the agent calls `set_color` with `selector: "keyboard"` and `color: "red"`
- **THEN** the result is a tool error with code `invalid_params` and a hint that shows the selector forms, suggesting `kind:keyboard`. No device changes.

#### Scenario: Selector matches nothing
- **WHEN** the agent calls `set_color` with `selector: "name:*Trident*"` and no device name matches
- **THEN** the result is a tool error with code `not_found` and a hint to call `list_devices` for valid ids and names

### Requirement: Service connection and identity
By default the server SHALL connect through `lightsmith-client` to the contract pipe `\\.\pipe\lightsmith` (or the `LIGHTSMITH_INSTANCE` pipe). It SHALL send `daemon.hello` with `client.kind` `mcp` and `client.name` set to the MCP client's `clientInfo.name` (truncated to 64 characters, control characters removed), or `unknown` when absent. The server SHALL start and answer `tools/list` even when the service is not running.

#### Scenario: Client identity reaches the service
- **WHEN** Claude Code (clientInfo.name `claude-code`) calls its first tool
- **THEN** the service sees a hello with `{kind: "mcp", name: "claude-code"}`

#### Scenario: Server starts while the service is down
- **WHEN** `lightsmith mcp` starts and no Lightsmith pipe exists
- **THEN** `initialize` and `tools/list` succeed normally

### Requirement: Server trust is verified
Before sending any data on the pipe, the server SHALL verify the pipe server's identity exactly as `lightsmith-client` does for the CLI: the server process must run as LocalSystem or as the same user as the MCP server. Otherwise the tool call SHALL return a tool error with code `permission_denied` and reason `untrusted_server`, and no request SHALL be written to the pipe.

#### Scenario: Pipe squatted by another user
- **WHEN** the pipe `\\.\pipe\lightsmith` is served by a process running as a different, non-SYSTEM user and the agent calls `get_state`
- **THEN** the result is a tool error with code `permission_denied`, reason `untrusted_server` and a hint saying the pipe is not served by the Lightsmith service, and nothing was sent to that process

#### Scenario: Development daemon as the same user
- **WHEN** `lightsmithd run` serves the pipe as the same user that runs `lightsmith mcp`
- **THEN** the trust check passes and tools work normally

### Requirement: Service unavailability is reported and recovered
When the service is unreachable or the connection drops, each tool call that needs it SHALL return a tool error with code `daemon_unavailable`. The hint SHALL tell the user how to start or install the service. The server SHALL keep running and SHALL reconnect on a later call once the service is reachable again.

#### Scenario: Service stops mid-session
- **WHEN** the service stops while `lightsmith mcp` is running and the agent then calls `get_state`
- **THEN** the result is a tool error with code `daemon_unavailable` and a hint mentioning `lightsmithd start` and `lightsmithd install` from an elevated prompt, and the MCP server process is still running

#### Scenario: Service comes back
- **WHEN** the service is restarted after such a failure and the agent calls `get_state` again
- **THEN** the server reconnects, repeats the trust check and the hello with the same identity, and returns a normal result

#### Scenario: Service call times out
- **WHEN** the service does not answer a request within 5 seconds
- **THEN** the tool result is a tool error with code `daemon_unavailable` and the hint says the service is not responding

### Requirement: Standalone mode
`lightsmith mcp --standalone` SHALL embed the engine in-process, using the same request handler as `lightsmith --standalone`, and SHALL hold the hardware-owner mutex for the whole session. If the mutex is already held, the server SHALL exit before serving with exit code 7. It SHALL write an `ownership_conflict` message to stderr.

#### Scenario: Standalone with no daemon
- **WHEN** no service or daemon runs and the agent uses `lightsmith mcp --standalone` to call `set_color`
- **THEN** the devices change color, and the tool behaves exactly as in service mode

#### Scenario: Standalone while the service owns hardware
- **WHEN** `lightsmith mcp --standalone` starts while the Lightsmith service holds `Global\Lightsmith.HardwareOwner`
- **THEN** the process writes an `ownership_conflict` error to stderr with a hint to drop `--standalone` and use the service, and exits with code 7 without serving MCP

#### Scenario: Effects stop with the standalone session
- **WHEN** an effect was applied in standalone mode and the MCP client disconnects
- **THEN** the effect stops when the process exits, and static colors already written stay on the devices

### Requirement: Advisory rate limit on lighting changes
`set_color` and `apply_effect` calls SHALL share one limiter per MCP session: a token bucket of 10 calls per second with a burst of 10. Calls over the limit SHALL return a tool error with the shared contract code `rate_limited`, a `retry_after_ms` value in the hint, and no change to the devices. Read-only and profile tools are not limited.

#### Scenario: Burst within the limit
- **WHEN** the agent makes 10 `set_color` calls within 100 ms
- **THEN** all 10 succeed

#### Scenario: Rate limit exceeded
- **WHEN** the agent makes an 11th `set_color` or `apply_effect` call within the same second
- **THEN** that call returns a tool error with code `rate_limited` and a hint giving the retry delay and telling the agent to batch targets with comma-separated selectors. No request is sent to the service.

#### Scenario: Reads are not limited
- **WHEN** the agent is rate-limited and calls `get_state`
- **THEN** `get_state` succeeds

### Requirement: No per-LED streaming
The MVP MCP surface SHALL NOT provide any tool that sets individual LED colors or streams frames. The smallest addressable target is a zone, through a `zone:` selector.

#### Scenario: Zone is the finest target
- **WHEN** the agent wants to color part of a device
- **THEN** it can target a zone with `zone:<device-id>/<zone-name>`, and no tool accepts per-LED color arrays

### Requirement: Change attribution
Every state change made through the MCP server SHALL be made on a connection whose hello identity is `{kind: "mcp", name: <sanitized clientInfo.name>}`, so that the service attributes it as `mcp:<client-name>` in `daemon.status` `last_changes` (recording and reporting are owned by mvp-02). The server SHALL NOT make state changes on any other connection or identity.

#### Scenario: Attribution in status
- **WHEN** an MCP client named `claude-code` sets a color and a CLI user then runs `lightsmith --json daemon status`
- **THEN** the status data lists the MCP connection in `clients` and shows `last_changes` entries with `client: "mcp:claude-code"` for the affected devices

#### Scenario: Attribution in get_state
- **WHEN** an MCP client named `claude-code` applies an effect and then calls `get_state`
- **THEN** each affected device's `last_change.client` is `mcp:claude-code` and `last_change.method` is `state.set_effect`

### Requirement: Policy is advisory
The server's documentation and `initialize` instructions SHALL state that client names, attribution and rate limits are advisory and not a security boundary: any interactive user on the machine can reach the service directly through the CLI, and if a user points their agent at Lightsmith, what the agent does is up to them. MCP sessions SHALL NOT gain any capability beyond what the CLI has for the same user.

#### Scenario: Instructions disclose the policy
- **WHEN** a client reads the `instructions` field from the `initialize` result
- **THEN** it states that limits are advisory, that what the agent does is the user's responsibility, and that agents should confirm with the user before overwriting profiles

#### Scenario: No extra capability over the CLI
- **WHEN** an agent calls any of the six tools
- **THEN** the server issues only IPC methods that `lightsmith` exposes to the same user, and no tool needs elevation

### Requirement: In-process MCP integration tests
The project SHALL include automated tests that drive the MCP server through an in-process MCP client against a test-instance engine (`lightsmithd run` mode, `LIGHTSMITH_INSTANCE`) running only virtual devices. The tests SHALL cover every tool's success path and the service-down, untrusted-server, invalid-selector, rate-limit and profile-exists error paths, and SHALL run in CI without installing the service.

#### Scenario: CI runs the MCP suite
- **WHEN** CI runs `cargo test -p lightsmith-mcp`
- **THEN** the in-process tests start a virtual-device test instance, exercise all six tools and the error paths, and pass without hardware or elevation
