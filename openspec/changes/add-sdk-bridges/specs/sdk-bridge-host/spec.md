# Spec Delta

## Purpose

Lets Lightsmith control devices through vendor SDKs that only work in the signed-in user's
session, while the daemon stays in session 0 and loads no vendor code.

## ADDED Requirements

### Requirement: Vendor SDKs run only in the bridge host
Vendor SDK libraries, COM servers and local HTTP endpoints SHALL be used only by the worker
process of `lightsmith bridge run`. `lightsmithd` SHALL NOT load a vendor SDK library or call a
vendor SDK endpoint in any mode.

#### Scenario: Service with a bridge enabled
- **WHEN** the service starts with `[drivers] enable = ["sdk_icue"]` and no bridge host is running
- **THEN** the daemon starts normally, loads no vendor library and publishes no `sdk` device

### Requirement: The host connects to the daemon
The bridge host SHALL connect to the daemon pipe through `lightsmith-client` with client kind
`bridge`. The daemon SHALL NOT open a connection to the host. The host SHALL obtain the list of
enabled bridges with `bridge.config` and SHALL load only the SDKs of enabled bridges. The host's
connection SHALL NOT subscribe to events.

#### Scenario: Nothing enabled
- **WHEN** `bridge.config` reports no enabled bridge
- **THEN** the host loads no SDK and exits with code 0

#### Scenario: Daemon not running
- **WHEN** the host starts and the daemon pipe does not exist
- **THEN** the host retries with backoff and loads no SDK until it has a `bridge.config` answer

#### Scenario: Daemon too old
- **WHEN** the daemon rejects client kind `bridge` or does not advertise the capability `bridges`
- **THEN** the host prints that the Lightsmith service is older than the bridge host and exits with code 8

#### Scenario: Protocol mismatch
- **WHEN** `bridge.config` or `bridge.attach` is called with a `protocol` other than 1
- **THEN** the call fails with `unsupported`, reason `bridge_protocol`

### Requirement: Attach, poll and status methods
The daemon SHALL implement `bridge.config`, `bridge.attach`, `bridge.poll` and `bridge.status`
with the shapes in design D2 and SHALL advertise the capability `bridges` in `daemon.hello`.
`bridge.attach` SHALL replace everything the same host offered before. `bridge.poll` SHALL clamp
`wait_ms` to 2000, SHALL return within it, and SHALL return within 20 ms of a command becoming
pending.

#### Scenario: Frame delivery
- **WHEN** a client sets a colour on a published `sdk` device and the host is polling
- **THEN** the next `bridge.poll` answer carries one `frame` command for that device whose `colors` has exactly 6 lowercase hex characters per LED

#### Scenario: Coalescing
- **WHEN** three frames are rendered for one device between two polls
- **THEN** the poll answer carries only the newest frame for that device

#### Scenario: Answer size budget
- **WHEN** the pending frames of all devices hold more than 768 KiB of colour data
- **THEN** one poll answer carries at most 768 KiB of it and the rest is delivered first by the following polls

#### Scenario: Failed result
- **WHEN** a poll carries the result `ok: false` with a message for a device's newest `seq`
- **THEN** the device status becomes `error` with that message, and the next `ok: true` result returns it to `ok`

### Requirement: Attach input is validated
`bridge.attach` SHALL fail with `invalid_params` and publish nothing when the request exceeds a
limit of design D2: an unknown, repeated or disabled bridge name, more than 64 devices in a
bridge, a device key that is empty, longer than 64 characters, outside `[A-Za-z0-9._-]` or
repeated in its bridge, a name longer than 128 characters, more than 64 zones, an empty zone, a
matrix side over 64, more than 4096 LEDs in a device or more than 32 768 in the attach. Control and
Unicode format characters SHALL be removed from text fields before they are stored or logged.

#### Scenario: Too many LEDs
- **WHEN** `bridge.attach` offers a device with 4097 LEDs
- **THEN** the call fails with `invalid_params` and no device of that attach is published

#### Scenario: Disabled bridge
- **WHEN** `bridge.attach` names a bridge whose driver is not enabled
- **THEN** the call fails with `invalid_params`

#### Scenario: Attach flood
- **WHEN** `bridge.attach` is called twice within one second
- **THEN** the second call fails with `rate_limited`

### Requirement: The host is one connection of the console user
The daemon SHALL bind the host to the pipe connection that called `bridge.attach`, SHALL accept
`bridge.poll` only on that connection, and SHALL detach the host when that connection closes or
has not polled for 10 seconds. In service mode it SHALL accept `bridge.attach` only from a client
in the active console session and SHALL detach the host when the console session changes. While a
host is attached, `bridge.attach` on another connection SHALL fail. The host's process id and user
shown by `bridge.status` SHALL come from the pipe, not from the request.

#### Scenario: Second host
- **WHEN** a second connection calls `bridge.attach` while a host is attached
- **THEN** the call fails with `already_exists`, reason `bridge_host_attached`

#### Scenario: Restart after a crash
- **WHEN** the host's connection closes and a new host attaches one second later
- **THEN** the attach succeeds

#### Scenario: Poll from another connection
- **WHEN** `bridge.poll` arrives on a connection that did not attach
- **THEN** it fails at once with `invalid_params`, reason `bridge_not_attached`

#### Scenario: Not the console session
- **WHEN** in service mode a client in a remote desktop session calls `bridge.attach`
- **THEN** the call fails with `permission_denied`, reason `bridge_not_console_session`

### Requirement: Devices of a lost host go offline
When the host is detached, or a bridge reports a state other than `ok`, the affected `sdk` devices
SHALL stay listed with their zones, with status `offline` and a hint, without a `device.error`
event. They SHALL keep their desired state. State changes for them SHALL return outcome
`deferred`. When the host attaches again and the bridge is `ok`, the daemon SHALL send each
device's current frame again without a new request.

#### Scenario: Host killed
- **WHEN** the host process is killed while an `sdk` device shows a static colour
- **THEN** within 5 seconds the device is `offline` with its zones still listed and a hint naming `lightsmith bridge run`, and no daemon request fails or blocks because of it

#### Scenario: State set while the host is away
- **WHEN** a colour is set on that device while it is `offline`
- **THEN** the outcome is `deferred`

#### Scenario: Host returns
- **WHEN** the host starts again and offers the same device
- **THEN** the device returns to `ok` and the host receives a frame with the deferred colour

#### Scenario: Vendor app restarted
- **WHEN** a bridge reports `app_not_running` and later `ok` with the same devices
- **THEN** its devices go `offline` and back to `ok`, and each receives its current frame again

#### Scenario: Device no longer offered
- **WHEN** a later attach of the same bridge leaves out a device it offered before
- **THEN** that device is removed

### Requirement: Clear status when something is missing
`bridge.status` and `lightsmith bridge status` SHALL report for every bridge one of the states
`disabled`, `no_host`, `ok`, `app_missing`, `app_not_running`, `sdk_disabled`, `error`, with a hint
that names the next step. While an `sdk_*` driver is enabled and no host is attached,
`daemon.status` SHALL carry a warning with code `bridge_host_missing`.

#### Scenario: Vendor app not installed
- **WHEN** `sdk_icue` is enabled and the host finds no iCUE install
- **THEN** `bridge.status` reports `icue` as `app_missing` with a hint naming iCUE, and the host keeps serving the other bridges

#### Scenario: Vendor app not running
- **WHEN** the SDK library loads but the vendor application does not answer
- **THEN** the bridge is `app_not_running`, and the host retries the connection at least every 30 seconds

#### Scenario: Nobody signed in
- **WHEN** a bridge driver is enabled and there is no console session
- **THEN** the `bridge_host_missing` hint says that no user is signed in

### Requirement: A failing SDK cannot stop the daemon or the other bridges
The host SHALL be a supervisor process and a worker process. Each bridge SHALL run on its own
thread in the worker. The supervisor SHALL terminate and restart the worker when a vendor call has
not returned for 10 seconds or the worker's heartbeat stops for 10 seconds, and SHALL restart a
worker that exits abnormally, with backoff. A bridge that crashed or hung twice within 10 minutes
SHALL be left out of the next workers and reported as `error`. No daemon request SHALL wait on a
vendor call.

#### Scenario: Worker crash
- **WHEN** the worker process exits with an access violation inside a vendor library
- **THEN** the supervisor starts a new worker after the backoff delay and the daemon keeps answering requests meanwhile

#### Scenario: Vendor call hangs
- **WHEN** a vendor call of one bridge does not return for 10 seconds
- **THEN** the supervisor terminates the worker and starts a new one, and the other bridges are served again

#### Scenario: Repeated failure
- **WHEN** the same bridge hangs twice within 10 minutes
- **THEN** the next worker runs without it and `bridge.status` reports it as `error`

### Requirement: The host gives control back
The worker SHALL release every device and disconnect every SDK when it is asked to stop (Ctrl+C,
console logoff or shutdown event) and when it has lost the daemon connection for more than 5
seconds. After resume from sleep it SHALL reconnect its SDKs and attach again.

#### Scenario: Daemon stops
- **WHEN** the daemon is stopped while the host runs
- **THEN** within 10 seconds every connected bridge has released control, and the host keeps waiting for the daemon

### Requirement: The host does not run elevated by accident
`lightsmith bridge run` SHALL refuse to start with an elevated token unless `--allow-elevated` is
given.

#### Scenario: Elevated prompt
- **WHEN** `lightsmith bridge run` is started from an elevated prompt without the flag
- **THEN** it exits with code 5 and a hint naming the flag, and loads no SDK

### Requirement: Per-user autostart without elevation
`lightsmith bridge autostart enable|disable|status` SHALL manage one value under the current
user's `Software\Microsoft\Windows\CurrentVersion\Run` key naming the window-less launcher
`lightsmith-bridge.exe`, and SHALL need no elevation. It SHALL NOT change any machine-wide
setting.

#### Scenario: Enable
- **WHEN** `lightsmith bridge autostart enable` is run by a standard user
- **THEN** the Run value holds the full path of `lightsmith-bridge.exe` next to the running `lightsmith.exe`, and the command exits 0

#### Scenario: Launcher missing
- **WHEN** `lightsmith-bridge.exe` is not next to `lightsmith.exe`
- **THEN** `autostart enable` fails with `not_found` and writes nothing

#### Scenario: Stale entry
- **WHEN** the Run value names a file that no longer exists
- **THEN** `autostart status` reports `stale`
