# Spec Delta

## Purpose

Lets Lightsmith control devices through vendor SDKs that only work in the signed-in user's
session, while the daemon stays in session 0 and loads no vendor code.

## ADDED Requirements

### Requirement: Vendor SDKs run only in the bridge host
Vendor SDK libraries, COM servers and local HTTP endpoints SHALL be used only by the
`lightsmith bridge run` process. `lightsmithd` SHALL NOT load a vendor SDK library or call a
vendor SDK endpoint in any mode.

#### Scenario: Service with a bridge enabled
- **WHEN** the service starts with `[drivers] enable = ["sdk_icue"]` and no bridge host is running
- **THEN** the daemon starts normally, loads no vendor library and publishes no `sdk` device

### Requirement: The host connects to the daemon
The bridge host SHALL be a client of the daemon pipe with client kind `bridge`. The daemon SHALL
NOT open a connection to the host. The host SHALL obtain the list of enabled bridges with
`bridge.config` and SHALL load only the SDKs of enabled bridges.

#### Scenario: Nothing enabled
- **WHEN** `bridge.config` reports no enabled bridge
- **THEN** the host loads no SDK and exits with code 0

#### Scenario: Daemon not running
- **WHEN** the host starts and the daemon pipe does not exist
- **THEN** the host retries with backoff and loads no SDK until it has a `bridge.config` answer

### Requirement: Attach, poll and status methods
The daemon SHALL implement `bridge.config`, `bridge.attach`, `bridge.poll` and `bridge.status`
with the shapes in design D2 and SHALL advertise the capability `bridges` in `daemon.hello`.
`bridge.attach` SHALL replace everything the same host offered before. `bridge.poll` SHALL return
within `wait_ms` (at most 2000 ms) and SHALL return at once when a command is pending.

#### Scenario: Frame delivery
- **WHEN** a client sets a colour on a published `sdk` device and the host is polling
- **THEN** the next `bridge.poll` answer carries one `frame` command for that device with one colour per LED

#### Scenario: Coalescing
- **WHEN** three frames are rendered for one device between two polls
- **THEN** the poll answer carries only the newest frame for that device

#### Scenario: Unknown token
- **WHEN** `bridge.poll` is called with a token the daemon does not know
- **THEN** the answer has `reattach: true` and no commands

#### Scenario: Limits
- **WHEN** `bridge.attach` offers a device with more than 4096 LEDs or a bridge with more than 64 devices
- **THEN** the call fails with `invalid_params` and nothing is published

### Requirement: One live host
The daemon SHALL accept one bridge host at a time. A host SHALL be stale when it has not polled
for 10 seconds. A `bridge.attach` from another host SHALL fail with `already_exists` and reason
`bridge_host_attached` while the current host is live, and SHALL replace a stale host.

#### Scenario: Second host
- **WHEN** a second host calls `bridge.attach` while the first polled one second ago
- **THEN** the call fails with `already_exists`, reason `bridge_host_attached`

### Requirement: Devices of a lost host go offline
When the host is stale, or a bridge reports a state other than `ok`, the affected `sdk` devices
SHALL stay listed with status `offline` and a hint, SHALL keep their desired state, and SHALL
receive it again when the host is live and the bridge is `ok`. State changes for them SHALL
return outcome `deferred`.

#### Scenario: Host killed
- **WHEN** the host process is killed while an `sdk` device shows a static colour
- **THEN** within 15 seconds the device is `offline` with a hint naming `lightsmith bridge run`, and no daemon request fails or blocks because of it

#### Scenario: Host returns
- **WHEN** the host starts again and offers the same device
- **THEN** the device returns to `ok` and receives its desired colour without a new request

### Requirement: Clear status when something is missing
`bridge.status` and `lightsmith bridge status` SHALL report for every bridge one of the states
`disabled`, `no_host`, `ok`, `app_missing`, `app_not_running`, `sdk_disabled`, `error`, with a hint
that names the next step. While an `sdk_*` driver is enabled and no host is live, `daemon.status`
SHALL carry a warning with code `bridge_host_missing`.

#### Scenario: Vendor app not installed
- **WHEN** `sdk_icue` is enabled and the host finds no iCUE install
- **THEN** `bridge.status` reports `icue` as `app_missing` with a hint naming iCUE, and the host keeps serving the other bridges

#### Scenario: Vendor app not running
- **WHEN** the SDK library loads but the vendor application does not answer
- **THEN** the bridge is `app_not_running`, and the host retries the connection at least every 30 seconds

### Requirement: A failing SDK cannot stop the daemon or the other bridges
Each bridge SHALL run on its own thread in a worker process separate from the supervisor. A
vendor call that does not return within 10 seconds SHALL mark that bridge `error` and restart the
worker. A worker that exits abnormally SHALL be restarted with backoff. No daemon request SHALL
wait on a vendor call.

#### Scenario: Worker crash
- **WHEN** the worker process exits with an access violation inside a vendor library
- **THEN** the supervisor starts a new worker after the backoff delay and the daemon keeps answering requests meanwhile

### Requirement: Per-user autostart without elevation
`lightsmith bridge autostart enable|disable|status` SHALL manage one value under the current
user's `Software\Microsoft\Windows\CurrentVersion\Run` key and SHALL need no elevation. It SHALL
NOT change any machine-wide setting.

#### Scenario: Enable
- **WHEN** `lightsmith bridge autostart enable` is run by a standard user
- **THEN** the Run value names the full path of the running `lightsmith.exe` with `bridge run`, and the command exits 0
