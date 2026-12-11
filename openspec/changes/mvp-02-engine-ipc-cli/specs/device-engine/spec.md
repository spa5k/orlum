# Spec Delta

## Purpose

The device engine (`lightsmith-engine`) owns live devices. It discovers and opens them, drives each one from its own worker, resolves selectors, keeps one desired `Source` per device in memory, and answers every request through one handler that the daemon and standalone mode share. Persisting the desired state is delegated to an optional provider (state-persistence, mvp-04).

## ADDED Requirements

### Requirement: Configuration file location and defaults
The engine SHALL read `config.toml` from the host's data directory (`%ProgramData%\Lightsmith\` for the service, `%LOCALAPPDATA%\Lightsmith\` for run mode and standalone, or `LIGHTSMITH_HOME`). A missing file or key SHALL use the defaults. The file is read once at start; changes SHALL take effect only after a restart.

#### Scenario: No config file
- **WHEN** the engine starts and `config.toml` does not exist
- **THEN** it starts with defaults: the virtual bus disabled, on-exit behavior `keep`, and log level `info`, with no warning

#### Scenario: Edit while running
- **WHEN** an administrator changes `[on_exit] default` in `config.toml` while the service runs
- **THEN** the running service keeps its previous on-exit behavior until it is restarted

### Requirement: Configuration validation
The engine SHALL validate `config.toml` without failing startup. A value of the wrong type or out of range SHALL produce a `config_invalid` warning naming the key, the value and the expected type or range, and that key SHALL use its default. An unknown key SHALL produce a `config_unknown_key` warning. Unparseable TOML SHALL produce a `config_parse_error` warning with line and column, and all defaults SHALL be used. Warnings SHALL be logged and listed in `daemon.status`.

#### Scenario: Wrong value type
- **WHEN** `config.toml` contains `[buses]\nvirtual = "yes"`
- **THEN** the engine starts with the virtual bus disabled, and a `config_invalid` warning names `buses.virtual` and the expected boolean type

#### Scenario: Unknown key
- **WHEN** `config.toml` contains `[engine]\nfuture_knob = 3`
- **THEN** the engine starts normally, and a `config_unknown_key` warning names `engine.future_knob`

#### Scenario: Unparseable file
- **WHEN** `config.toml` is not valid TOML
- **THEN** the engine starts with all defaults, the warning includes the parse error's line and column, and the file is left unchanged

### Requirement: Configuration schema and sections
`config.toml` MAY carry a top-level integer `schema`. When absent it SHALL be treated as `1`. A newer schema than supported SHALL produce a `config_unsupported_schema` warning, and all defaults SHALL be used. This change defines `[buses]`, `[engine]`, `[daemon]` and `[on_exit]`, and embeds the `[virtual]` table. Later changes SHALL add their own sections through the same loader and warning rules.

#### Scenario: Newer schema
- **WHEN** `config.toml` contains `schema = 2`
- **THEN** the engine starts with all defaults, and a `config_unsupported_schema` warning names schema 2 and the supported schema 1

#### Scenario: Section registered by a later change
- **WHEN** a later change registers a section `[effects]` and `config.toml` contains it
- **THEN** its keys are not reported as unknown, and that section's own validation warnings appear in `daemon.status`

### Requirement: Bus enablement
The engine SHALL scan only the buses that are enabled. The `virtual` bus SHALL be enabled only when `[buses] virtual = true` or when the host passes an explicit virtual override, such as the `--virtual` flag. When no bus is enabled, the engine SHALL run with zero devices and SHALL NOT fail.

#### Scenario: Virtual bus enabled by flag
- **WHEN** the engine is started with the virtual override and the default `[virtual]` configuration
- **THEN** the default virtual devices are published

#### Scenario: Nothing enabled
- **WHEN** the engine starts with no enabled buses
- **THEN** it starts, `devices.list` returns an empty list, and the initial scan is reported as complete

### Requirement: Incremental device publication
The engine SHALL scan every enabled bus, match candidates against detectors, and open each matched candidate independently and concurrently. Each device SHALL be published, with a `device.added` event, as soon as its own open completes. A slow or failing open SHALL NOT delay the publication of other devices or fail the scan.

#### Scenario: Slow open does not block others
- **WHEN** a scan finds a virtual device whose open is configured to take 3 s, plus three normal virtual devices
- **THEN** the three normal devices are published and listed within 500 ms, and the slow device is published after its open completes

#### Scenario: Initial scan completion is observable
- **WHEN** a client lists devices with the wait-for-scan option during the initial scan
- **THEN** the call returns after every candidate open has finished or failed, bounded by 5 s

### Requirement: Open failure classification
When a driver classifies an open failure with a device status (`busy`, `access_denied`, `offline` or `unsupported`) and a description, the engine SHALL publish the device with that status and an optional `hint`, and retry the open with the reopen backoff. An unclassified open failure SHALL be logged with the candidate location, and the device SHALL NOT be published.

#### Scenario: Unclassified open failure
- **WHEN** a virtual device is configured to fail on open without a classification
- **THEN** it is not published, a warning is logged with its candidate location, and all other devices are published

#### Scenario: Classified open failure
- **WHEN** a test detector reports an open failure classified as `busy` with hint "held by another app"
- **THEN** the device is listed with status `busy` and that hint, and requests to it update its desired state with outcome `deferred`

### Requirement: Rescan reconciliation
On a rescan request the engine SHALL enumerate the buses again. It SHALL open and publish candidates that are not yet known. It SHALL stop the workers of known devices that are no longer enumerated and emit `device.removed` for them. Devices present in both scans SHALL keep their worker and state untouched.

#### Scenario: Device disappears
- **WHEN** a virtual device is removed from the virtual configuration and a rescan is requested
- **THEN** that device's worker stops, `device.removed` is emitted with its id, and other devices are unaffected

#### Scenario: Rescan with no changes
- **WHEN** a rescan is requested and the enumerated set is unchanged
- **THEN** no `device.added` or `device.removed` events are emitted and no device is reopened

### Requirement: Per-device worker isolation
Each open device SHALL be driven by its own dedicated worker, which is the only code that calls that device. A device whose writes are slow or blocked SHALL NOT delay requests, frames or writes for any other device.

#### Scenario: Slow device does not block others
- **WHEN** one virtual device is configured with 500 ms write latency and `color all red` is applied
- **THEN** every other device records the red frame within its `min_frame_interval` plus 50 ms, and the request handler returns without waiting for the slow device unless the caller asked to wait

### Requirement: Latest-frame-wins slot
Each worker SHALL hold a single latest-frame slot for Direct-mode frames. Submitting a frame SHALL replace any frame not yet written. Frames SHALL never queue up behind each other.

#### Scenario: Superseded frames are dropped
- **WHEN** 10 frames are submitted to a device within one `min_frame_interval`
- **THEN** the device records at most two writes for that interval, and the last recorded frame equals the 10th frame submitted

### Requirement: Frame pacing
A worker SHALL NOT write frames to its device more often than once per that device's `min_frame_interval`.

#### Scenario: Pacing respected
- **WHEN** frames are submitted continuously for 1 s to a device with `min_frame_interval` 20 ms
- **THEN** the device records no two frame writes less than 20 ms apart, and at most 51 writes in total

### Requirement: Unchanged frame skipping
A worker SHALL skip writing a frame that is identical, after quantization to the device format, to the last frame successfully written to that device, except when a keepalive is due or a reapply is forced (resume, reopen).

#### Scenario: Same color twice
- **WHEN** `color <id> red` is applied twice in a row to a device without a keepalive interval
- **THEN** the device records exactly one frame write

### Requirement: Keepalive rewrite
For a device whose keepalive interval is set, the worker SHALL write the last frame again whenever no write has happened for that interval. This applies only while the device's Source is Static, Effect or Off-via-frame. A device without a keepalive interval SHALL receive no unsolicited writes.

#### Scenario: Keepalive fires
- **WHEN** a device with a keepalive interval of 1 s holds a static color for 3.5 s with no new requests
- **THEN** the device records three additional identical frame writes, about 1 s apart

#### Scenario: No keepalive configured
- **WHEN** a device with no keepalive interval holds a static color for 5 s
- **THEN** the device records no further writes after the initial one

### Requirement: Bounded ordered command queue
Each worker SHALL process non-frame commands (mode changes, zone resizes, close) in submission order through a bounded queue with a capacity of 32. When the queue is full, a new command SHALL be rejected at once with error code `device_io` and `data.reason` `queue_full`. Accepted commands SHALL NOT be dropped.

#### Scenario: Commands applied in order
- **WHEN** three mode changes A, B, C are submitted to one device in that order
- **THEN** the device records A, B, C in that order, and its final mode is C

#### Scenario: Command queue full
- **WHEN** a device's writes are blocked and 33 mode changes are submitted
- **THEN** the first 32 are accepted, the 33rd fails with code `device_io` and reason `queue_full` and a hint to retry later, and other devices still accept commands

### Requirement: Write failure handling
When a device write or reopen fails, the worker SHALL set the device status to `error` and emit one `device.error` event (device id, code `device_io`, message) per failure episode. It SHALL then close the device and retry opening it with exponential backoff from 500 ms, doubling up to 30 s, with ±20% jitter. Requests targeting a device in error SHALL still update its desired state.

#### Scenario: Request while in error
- **WHEN** `color <id> blue` is applied while that device is in `error` status
- **THEN** the request succeeds with per-device outcome `deferred`, and blue is written once the device reopens

#### Scenario: Backoff is bounded
- **WHEN** a device fails every reopen attempt for 5 minutes
- **THEN** consecutive reopen attempts are never more than 36 s apart, and only the first failure emits `device.error` until the device recovers

### Requirement: Device recovery after reopen
On a successful reopen, the worker SHALL set the device status back to `ok`, clear its hint, emit `device.changed`, and reapply the device's current desired state.

#### Scenario: Transient failure recovers
- **WHEN** a virtual device is configured to fail its next 2 writes and then succeed, and a color is applied
- **THEN** exactly one `device.error` is emitted, the device reopens after backoff, `device.changed` reports status `ok`, and the device's last recorded frame is the applied color

### Requirement: Selector resolution
The engine SHALL resolve selectors, parsed by the shared selector grammar, against the published devices: `all` is every device, an exact id is that device, `kind:<kind>` is every device of that kind, `name:<glob>` is every device whose name matches case-insensitively, and `zone:<device-id>/<zone-name>` is that zone only. A comma-separated list SHALL resolve to the union, deduplicated, in device-id order.

#### Scenario: Union of selectors
- **WHEN** the selector `kind:keyboard,name:*strip*` is resolved with one virtual keyboard and one virtual strip present
- **THEN** both devices are targeted, each exactly once

#### Scenario: Zone selector
- **WHEN** `color zone:<strip-id>/main red` is applied
- **THEN** only the LEDs of zone `main` change, and the device's other zones keep their previous colors

### Requirement: Selector errors
A selector that fails to parse, or that names an unknown kind, SHALL be rejected with code `invalid_params`. A selector term that matches no device or no zone SHALL be rejected with code `not_found`, naming the unmatched term, even when other terms match. A rejected selector SHALL change no state.

#### Scenario: Unknown device id
- **WHEN** `color virtual:0000:0000:nope red` is requested
- **THEN** the request fails with code `not_found`, the message names `virtual:0000:0000:nope`, and no device state changes

#### Scenario: Partially unmatched union
- **WHEN** `color kind:keyboard,name:*nonexistent* red` is requested and a keyboard exists
- **THEN** the request fails with code `not_found` naming `name:*nonexistent*`, and the keyboard is not changed

#### Scenario: Malformed selector
- **WHEN** `color kind:banana red` is requested
- **THEN** the request fails with code `invalid_params`, and the hint lists the valid kinds

#### Scenario: All with no devices
- **WHEN** `color all red` is requested while no devices are published
- **THEN** the request fails with code `not_found`, with a hint that no devices are available

### Requirement: Desired state per device
The engine SHALL keep, for every device it has managed, one desired-state entry `{source, brightness}` with exactly one `Source`: `Off`, `Static{colors}`, `HardwareMode{mode_name, params}`, `Effect{effect_id, params}` or `External`. A device that no request or restored state has targeted SHALL be reported as unmanaged (source `null`) and SHALL NOT be written to.

#### Scenario: Fresh device is unmanaged
- **WHEN** a device is published with no restored state and no request has targeted it
- **THEN** `state.get` reports it with source `null`, and the device records no writes

#### Scenario: One source at a time
- **WHEN** a hardware mode is set on a device and then a static color is applied to it
- **THEN** `state.get` reports only the `static` source for that device

### Requirement: Per-device brightness
Each desired-state entry SHALL carry a `brightness` from 0.0 to 1.0, default 1.0. `state.set_color`, `state.set_mode` and `state.set_effect` SHALL accept an optional `brightness` that sets it for every target device; when it is omitted, each device keeps its current brightness. A value outside 0.0–1.0 SHALL fail with `invalid_params` and change nothing.

#### Scenario: Invalid brightness
- **WHEN** a mutation is requested with brightness 1.5
- **THEN** it fails with `invalid_params` naming `brightness` and the range 0.0–1.0, and no device's state changes

### Requirement: Brightness applied in linear light
Before writing a frame, the worker SHALL convert it to linear light, multiply it by the device's brightness, apply the sRGB transfer function, and quantize it to the device's output format. For a `hardware_mode` source the brightness SHALL be stored and reported but SHALL NOT scale anything; the mode's own `params.brightness` controls the hardware.

#### Scenario: Half brightness
- **WHEN** `color <id> #ffffff` is applied with brightness 0.5 to an RGB virtual device
- **THEN** the device records a frame whose channels are all 188 (linear 0.5, sRGB-encoded and quantized), and `state.get` reports `brightness` 0.5

#### Scenario: Brightness kept when omitted
- **WHEN** a device has brightness 0.5 and `color <id> red` is applied without a brightness
- **THEN** the device's brightness stays 0.5, and the recorded frame is red scaled to half in linear light

### Requirement: Desired state is held in memory
The engine SHALL keep the desired state in memory only and SHALL NOT read or write `state.toml` itself. Without a state persistence provider, every device SHALL start unmanaged after a restart.

#### Scenario: Restart without a provider
- **WHEN** an engine without a persistence provider is stopped after a color was applied and a new engine is started
- **THEN** every device is unmanaged, and no `state.toml` exists in the data directory

### Requirement: State persistence provider hook
The engine SHALL accept at most one state persistence provider at construction. At start it SHALL ask the provider for initial entries, keyed by device id, and apply each one as that device is published. It SHALL notify the provider after every accepted desired-state change, and ask it to flush during shutdown within the shutdown bound.

#### Scenario: Restore through a provider
- **WHEN** a test provider returns a static blue entry for a virtual device at start
- **THEN** that device records a blue frame shortly after being published, and `state.get` reports source `static`

#### Scenario: Entries for absent devices
- **WHEN** the provider returns an entry for a device that is never published
- **THEN** the engine keeps the entry, reports nothing for it in `state.get`, and applies it if that device is published later

#### Scenario: Provider notified of changes
- **WHEN** a color is applied to two devices through an engine with a test provider
- **THEN** the provider receives a change notification whose snapshot contains both devices' new sources

### Requirement: Static source transition
Applying a color SHALL set the target devices' Source to `Static`, with one color per LED. If the device is in a hardware mode and supports Direct mode, the worker SHALL switch it to Direct mode before writing the frame. For a zone selector, only that zone's LEDs SHALL change, and a device that was not `Static` before SHALL get its other LEDs set to black. A device without Direct-mode support is rejected with `unsupported`.

#### Scenario: From hardware mode to static
- **WHEN** a device is in hardware mode "Rainbow" and `color <id> ff0080` is applied
- **THEN** the device records a switch to Direct mode followed by a frame where every LED is #ff0080, and `state.changed` reports source `static`

#### Scenario: Device without Direct mode targeted by id
- **WHEN** a color is applied by exact id to a virtual device configured without Direct-mode support
- **THEN** the request fails with code `unsupported`, and that device's state is unchanged

### Requirement: Hardware mode source transition
Setting a mode SHALL look the mode up by name, case-insensitively, among the device's modes, validate the params against that mode's ranges and color slots, queue the mode change on the worker, and set the Source to `HardwareMode`. An unknown mode name is rejected with `not_found`, and out-of-range params with `invalid_params`. A zone selector SHALL fail with `invalid_params`, because modes are device-wide.

#### Scenario: Valid mode
- **WHEN** `mode <id> rainbow --speed 50` is requested on a device whose mode "Rainbow" accepts speed 0..100
- **THEN** the device records a mode change to "Rainbow" with speed 50, and its source is `hardware_mode`

#### Scenario: Unknown mode
- **WHEN** `mode <id> Sparkle` is requested and the device has no such mode
- **THEN** the request fails with code `not_found`, and the hint lists the device's mode names

#### Scenario: Out-of-range parameter
- **WHEN** `mode <id> Rainbow --speed 500` is requested and the range is 0..100
- **THEN** the request fails with code `invalid_params`, naming `speed` and the range 0..100

### Requirement: Off source transition
Turning devices off SHALL set their Source to `Off`. Devices that support Direct mode SHALL receive an all-black frame. Other devices SHALL be switched to a hardware mode named "Off" when they have one. Otherwise the device is rejected with `unsupported`.

#### Scenario: Off on a Direct device
- **WHEN** `off all` is requested
- **THEN** every Direct-capable device records an all-black frame, and each reports source `off`

### Requirement: Atomic validation of state changes
A state-changing request SHALL validate the selector and the input (color, mode name, params) for every target device before changing any desired state. If a device matched by an exact id or zone term is rejected, the request SHALL fail with that device's error code, and no device's desired state SHALL change.

#### Scenario: Explicit device lacks the mode
- **WHEN** `mode <id-a>,<id-b> Rainbow` is requested and device B has no "Rainbow" mode
- **THEN** the request fails with code `not_found` naming device B, and neither device changes state

### Requirement: Skipping devices matched by broad selectors
A device matched only by broad terms (`all`, `kind:`, `name:`) that is rejected for a device-specific reason (`unsupported`, `not_found` for a mode, `invalid_params` for a mode param range) SHALL be skipped with outcome `skipped` and that code and message, and the other devices SHALL be changed. If every target is rejected, the request SHALL fail with the first rejection's code and change nothing.

#### Scenario: One device lacks the mode
- **WHEN** `mode all Rainbow` is requested and one of three devices has no "Rainbow" mode
- **THEN** two devices switch to "Rainbow", and the third is reported `skipped` with code `not_found` and keeps its state

#### Scenario: Every target skipped
- **WHEN** `color kind:dram red` is requested and no DRAM device supports Direct mode
- **THEN** the request fails with code `unsupported`, and no state changes

### Requirement: Effect source hook
The engine SHALL accept at most one effect provider at construction time. The provider lists effects, starts and stops effects for a set of devices, and pushes frames into those devices' latest-frame slots. Setting any Source SHALL stop any effect running on those devices first. With no provider installed, `state.set_effect` SHALL fail with `unsupported`, and `effects.list` SHALL return an empty list.

#### Scenario: No provider in this change
- **WHEN** `state.set_effect` is called on an engine built without an effect provider
- **THEN** it fails with code `unsupported`, and the hint says that effects are not available in this build

#### Scenario: Leaving an effect stops it
- **WHEN** a test provider is running an effect on a device and a static color is applied to that device
- **THEN** the provider receives a stop for that device before the static frame is written, and no later effect frames reach the device

### Requirement: External source reserved
The `External` source SHALL be accepted when it comes from a persistence provider and reported as-is. The engine SHALL treat it as "do not write". No request method SHALL set it in this version. A request that tries to set it SHALL fail with `invalid_params`.

#### Scenario: Restored external state
- **WHEN** a test persistence provider returns a device with source `external`
- **THEN** that device is reported with source `external` and receives no writes

### Requirement: State change notification
Every accepted change to a device's desired state SHALL emit one `state.changed` event with the device id and its new source. Publishing an event SHALL never block a worker or the request handler.

#### Scenario: Event per device
- **WHEN** `color all red` is accepted for 4 devices
- **THEN** exactly 4 `state.changed` events are emitted, one per device

### Requirement: Change attribution
The engine SHALL record, for each device, the most recent accepted desired-state change: the attribution `<client kind>:<client name>` from the caller's hello, the method and the time. It SHALL log the attribution, method and device ids at `info` level.

#### Scenario: MCP change attributed
- **WHEN** a client with hello `{name: "claude-code", kind: "mcp"}` applies a color to one device
- **THEN** that device's last change has client `mcp:claude-code`, method `state.set_color` and the time of the change, and the log has a matching `info` line

### Requirement: Per-device mutation outcomes
A state-changing request SHALL return the per-device result `{devices:[{id, outcome, code?, message?}]}` with the contract outcomes `applied`, `deferred`, `skipped`, `absent` and `failed`. Without `wait`, a device whose worker accepted the change is `applied`, and a device that is busy, offline, opening or in error is `deferred`, with its desired state recorded and written when it becomes available.

#### Scenario: Busy device without wait
- **WHEN** `color <id> red` is requested without `wait` for a device with status `busy`
- **THEN** that device's outcome is `deferred`, its desired state is red, and red is written once the device opens

### Requirement: Optional wait for write completion
A state-changing request SHALL accept a `wait` flag. With `wait`, the handler SHALL return only after every targeted device has written the new state, has failed, or 2 s have passed: a written device is `applied`, a device not written within the bound is `deferred`, and a device whose write failed is `failed` with code `device_io`. A failed write SHALL NOT fail the request as a whole and SHALL keep the new desired state, which is reapplied after reopen.

#### Scenario: Write failure surfaces with wait
- **WHEN** `color <id> red` is requested with `wait` and the device's write fails
- **THEN** the result lists that device with outcome `failed` and code `device_io`, and its desired state is still red

#### Scenario: Slow device with wait
- **WHEN** a request with `wait` targets a fast device and a device with 5 s write latency
- **THEN** the response arrives within about 2 s, with the fast device `applied` and the slow device `deferred`

### Requirement: Shared request handler
The engine SHALL expose one request handler that takes a typed protocol request and its client context, and returns a typed response or protocol error. It SHALL serve both the daemon's IPC connections and in-process standalone callers, with identical behavior, results and error codes. It SHALL never block on device I/O, except for the bounded `wait` and wait-for-scan options.

#### Scenario: Same result in both modes
- **WHEN** the same `state.set_color` request is executed through the daemon and through an in-process engine with identical virtual devices
- **THEN** both return the same result structure, and the devices record identical frames

#### Scenario: Unavailable method
- **WHEN** `profiles.list` is handled by an engine without a profile store
- **THEN** the handler returns code `unsupported`

### Requirement: Hardware ownership mutex
Before opening any device, a process hosting the engine SHALL acquire the named mutex `Global\Lightsmith.HardwareOwner` (test instances append `-<instance>`), and hold it until on-exit handling ends. If the mutex exists but cannot be opened with full access, the process SHALL open it with `SYNCHRONIZE` only to test it, and SHALL NOT fall back to another name. A held mutex SHALL fail engine start with `ownership_conflict`, opening no device.

#### Scenario: Second owner refused
- **WHEN** one process holds the ownership mutex and a second process tries to start an engine
- **THEN** the second start fails with `ownership_conflict`, and the second process opens no devices

#### Scenario: Restricted mutex held by the service
- **WHEN** the service holds the mutex with Interactive Users granted only `SYNCHRONIZE`, and a standard user's standalone engine starts
- **THEN** the engine opens the mutex with `SYNCHRONIZE`, finds it held, and fails with `ownership_conflict`

#### Scenario: Test instance uses its own mutex
- **WHEN** an engine starts as test instance `it-42` while the default daemon holds the ownership mutex
- **THEN** the engine acquires `Global\Lightsmith.HardwareOwner-it-42` and starts

#### Scenario: Abandoned mutex
- **WHEN** the previous owner process crashed while holding the mutex
- **THEN** the next process acquires it (as abandoned), logs a warning, and starts normally
