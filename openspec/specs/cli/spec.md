# cli Specification

## Purpose

The `orlum` command-line client and the `orlum-client` library give people, scripts and agents a stable, non-interactive way to list devices and set lighting. They work through the daemon by default, or in-process with `--standalone`, with a versioned JSON contract and documented exit codes.

## Requirements

### Requirement: Client library connection
The client library SHALL connect to `\\.\pipe\orlum` (or a test instance's pipe), verify the server identity, and perform `daemon.hello` with the caller's client name and kind before it returns a connection. If the pipe does not exist, it SHALL fail with `daemon_unavailable`. If all pipe instances are busy, it SHALL retry until the connect timeout (default 5 s) and then fail with `daemon_unavailable`.

#### Scenario: Daemon not running
- **WHEN** a client connects and no daemon pipe exists
- **THEN** the connection fails with `daemon_unavailable` within 100 ms, without waiting for the timeout

#### Scenario: Handshake done on connect
- **WHEN** a client connects to a running daemon
- **THEN** the returned connection exposes the negotiated protocol version, the daemon version and the capabilities

#### Scenario: Untrusted server
- **WHEN** the pipe is served by a process that is neither LocalSystem nor the client's own user
- **THEN** the connection fails with `permission_denied` and reason `untrusted_server`, and no request is sent

### Requirement: Client library calls and events
The client library SHALL provide typed calls for every protocol method, and an event stream that yields typed notifications after a subscription. It SHALL map server errors to the stable error codes, with the message, hint and data preserved. A call that gets no response within the request timeout (default 5 s) SHALL fail with `daemon_unavailable` and reason `timeout`. A closed connection SHALL end the event stream with `daemon_unavailable`.

#### Scenario: Error preserved
- **WHEN** a typed `state.set_color` call targets an unknown device id
- **THEN** it returns an error with code `not_found`, the server's message and its hint

#### Scenario: Daemon exits during watch
- **WHEN** the daemon stops while a client is reading the event stream
- **THEN** the stream ends with `daemon_unavailable`

### Requirement: Embedded backend
The client library SHALL offer an embedded backend that exposes the same call and event API as a daemon connection. It runs an in-process engine and calls the shared request handler directly. Results and error codes SHALL be identical to the daemon path for the same request and devices.

#### Scenario: Same API in-process
- **WHEN** the same sequence of typed calls runs once over a daemon connection and once over an embedded backend with identical virtual devices
- **THEN** every result and error code is identical

### Requirement: Query commands
The `orlum` binary SHALL provide these read-only commands:

- `devices [<selector>]` lists devices, waiting for the initial scan.
- `info <selector>` shows full details of each matched device.
- `state [<selector>]` shows each device's source and status.
- `daemon status` shows the daemon's status.

#### Scenario: Info on one device
- **WHEN** `orlum info kind:keyboard` runs against a daemon with the virtual keyboard
- **THEN** it prints the keyboard's zones, LED counts, modes and caps, and exits 0

#### Scenario: Daemon status
- **WHEN** `orlum --json daemon status` runs against a running daemon
- **THEN** `data` holds the daemon version, pid, mode, uptime, device counts, `clients`, `last_changes` and `warnings`

### Requirement: Lighting commands
The `orlum` binary SHALL provide these commands that change lighting:

- `color <selector> <color> [--brightness B]` sets a static color; `--brightness` is the desired-state brightness (0.0–1.0).
- `mode <selector> <mode> [--speed N] [--mode-brightness N] [--color C]... [--direction D]` sets a hardware mode; `--mode-brightness` is the mode's own `params.brightness`.
- `off <selector>` turns devices off.

#### Scenario: Set a color on all devices
- **WHEN** `orlum color all ff0080` runs against a daemon with virtual devices
- **THEN** every virtual device records an all-#ff0080 frame, and the command exits 0

#### Scenario: Hardware mode with params
- **WHEN** `orlum mode kind:keyboard Rainbow --speed 50` runs
- **THEN** the virtual keyboard records a mode change to "Rainbow" with speed 50, and the command exits 0

#### Scenario: Color with brightness level
- **WHEN** `orlum color all white --brightness 0.5` runs
- **THEN** every virtual RGB device records channels of 188, and `orlum --json state` reports `brightness` 0.5 for each

### Requirement: Commands added by later changes
Later changes add commands that follow this capability's envelope, exit-code and no-prompt rules: `fix dynamic-lighting` (mvp-03), `effect` and `profile` (mvp-04), and `mcp` (mvp-05). A build of this change alone SHALL treat them as unknown commands (`usage`, exit 2).

#### Scenario: Command from a later change
- **WHEN** `orlum profile list` runs on a build that contains only this change
- **THEN** it exits 2 with `usage`, naming the unknown command

### Requirement: Watch command
`orlum watch [--events <name,...>]` SHALL subscribe to the named notifications, or to all of them, and print each notification as it arrives until interrupted.

#### Scenario: Watch events
- **WHEN** `orlum --json watch` is running and another process applies a color to one device
- **THEN** watch prints one line containing a `state.changed` event for that device

### Requirement: Mutations wait for writes by default
`color`, `mode` and `off` SHALL request write completion (`wait`) by default and accept `--no-wait`. The output SHALL list the per-device outcomes. The exit code SHALL be 0 if any device is `applied` or `deferred`, and otherwise the exit code of the first `failed` device's code. A `deferred` device SHALL be reported but SHALL NOT fail the command.

#### Scenario: Device I/O failure
- **WHEN** `orlum color <id> red` runs and that device's write fails
- **THEN** the command exits 6 (`device_io`), and the output lists the device with outcome `failed` and code `device_io`

#### Scenario: One device fails among several
- **WHEN** `orlum color all red` runs, one device's write fails and the others are written
- **THEN** the command exits 0, and the output lists the failed device with outcome `failed` and the others `applied`

#### Scenario: Busy device
- **WHEN** `orlum color <id> red` targets a device with status `busy`
- **THEN** the command exits 0 with that device's outcome `deferred`

### Requirement: Skipped devices are warnings
When a lighting command succeeds with some devices `skipped`, the CLI SHALL exit 0 and report each skipped device as a warning with code `device_skipped`, naming the device and the reason.

#### Scenario: Color on a mixed set
- **WHEN** `orlum --json color all red` runs and one device lacks Direct mode
- **THEN** it exits 0, and `warnings` holds a `device_skipped` entry naming that device and `unsupported`

### Requirement: JSON output envelope
With `--json`, every command SHALL print exactly one JSON document. Success goes to stdout as `{"schema":"orlum.v1","ok":true,"data":<result>}`, plus an optional top-level `warnings` array of `{code, message, hint?}`. Failure goes to stderr as `{"schema":"orlum.v1","ok":false,"error":{"code","message","hint"}}`, with nothing on stdout. `watch` prints one `{"schema":"orlum.v1","event":<method>,"data":<params>}` per line.

#### Scenario: Successful JSON
- **WHEN** `orlum --json devices` runs against a daemon with the default virtual devices
- **THEN** stdout is a single JSON object with `ok: true` and `data.devices` holding one entry per virtual device, and stderr is empty

#### Scenario: Failure JSON
- **WHEN** `orlum --json info virtual:0000:0000:none` runs
- **THEN** stdout is empty, stderr holds one JSON object with `ok: false` and `error.code` `not_found`, and the exit code is 3

#### Scenario: Success with warnings
- **WHEN** a command succeeds and has warnings to report
- **THEN** stdout holds one envelope with `ok: true`, `data`, and a `warnings` array, and the exit code is 0; without warnings the `warnings` key is omitted

### Requirement: Exit codes
The CLI SHALL exit with 0 on success, and otherwise with the code mapped from the error code:

| Code | Exit |
|---|---|
| `invalid_params` or `usage` | 2 |
| `not_found` | 3 |
| `daemon_unavailable` | 4 |
| `permission_denied` | 5 |
| `device_io` | 6 |
| `ownership_conflict` | 7 |
| `unsupported` | 8 |
| `already_exists` | 9 |
| `rate_limited` | 10 |
| `internal` | 1 |

Argument parsing errors SHALL use code `usage`, and SHALL use the JSON envelope when `--json` is present.

#### Scenario: Daemon not running
- **WHEN** `orlum devices` runs without `--standalone` and no daemon is running
- **THEN** it exits 4, the message says the daemon is not running, and the hint names `orlumd install` or `orlumd start` (elevated), `orlumd run` for development, and `--standalone`

#### Scenario: Service installed but stopped
- **WHEN** `orlum devices` runs while the `Orlum` service is installed but stopped
- **THEN** it exits 4, and the hint says the service is stopped and names `orlumd start` from an elevated prompt

#### Scenario: Untrusted server exit code
- **WHEN** `orlum devices` connects to a pipe served by an untrusted process
- **THEN** it exits 5 with `error.code` `permission_denied`, and the message says the server is not trusted

#### Scenario: Unknown selector
- **WHEN** `orlum color name:*nothing-matches* red` runs against a running daemon
- **THEN** it exits 3, and the message names the unmatched selector term

#### Scenario: Usage error in JSON mode
- **WHEN** `orlum --json color all` runs (color missing)
- **THEN** it exits 2, and stderr holds an envelope with `error.code` `usage`

#### Scenario: Unsupported protocol
- **WHEN** the daemon refuses the CLI's protocol version
- **THEN** the CLI exits 8 with `error.code` `unsupported`

### Requirement: Local input validation
The CLI SHALL parse colors with the shared color grammar, and selectors with the shared selector grammar, before contacting the daemon or starting an engine. Invalid input SHALL exit 2 even when no daemon is running. Selector resolution SHALL be left to the engine.

#### Scenario: Bad color without daemon
- **WHEN** `orlum color all notacolor` runs with no daemon running
- **THEN** it exits 2 (not 4), and the hint lists the accepted color forms

#### Scenario: Accepted color forms
- **WHEN** `orlum color all <c>` runs with c set to each of `#f08`, `#ff0080`, `ff0080`, `rgb(255,0,128)`, `hsl(330,100%,50%)`, `hotpink`, `2700k` and `off`
- **THEN** each one is accepted, and `off` sets black static colors

### Requirement: Human-readable output
Without `--json`, the CLI SHALL print concise human-readable output to stdout and errors to stderr as `error: <message>` plus `hint: <hint>`. It SHALL use terminal colors only when stdout is a terminal and `NO_COLOR` is unset. The human format is not a stable interface.

#### Scenario: Piped output
- **WHEN** `orlum devices | more` runs
- **THEN** the output contains no ANSI escape sequences

### Requirement: No interactive prompts
The CLI SHALL never read from stdin, prompt, page output, or wait for confirmation, in any mode. `watch` is the only command that runs until interrupted. It SHALL exit 0 on Ctrl+C, and 4 if the daemon connection is lost.

#### Scenario: Closed stdin
- **WHEN** any command runs with stdin closed or redirected from an empty file
- **THEN** it behaves exactly as with an interactive stdin

### Requirement: Standalone mode
With `--standalone`, the CLI SHALL run an embedded engine in its own process as the current user, using the same request handler as the daemon and `%LOCALAPPDATA%\Orlum\` as its data directory. It SHALL acquire the hardware ownership mutex first. If the mutex is held, it SHALL exit 7 (`ownership_conflict`), with a hint to drop `--standalone` when a daemon or the service is running. `--virtual` SHALL enable the virtual bus. `daemon status` with `--standalone` SHALL exit 2.

#### Scenario: Standalone color
- **WHEN** `orlum --standalone --virtual color all red` runs with no daemon
- **THEN** the embedded engine scans, writes red to every virtual device, and the command exits 0

#### Scenario: Daemon holds ownership
- **WHEN** `orlum --standalone color all red` runs while the `Orlum` service is running
- **THEN** it opens no device, exits 7 with `error.code` `ownership_conflict`, and the hint says to run the command without `--standalone`

### Requirement: Standalone persistence semantics
A standalone command SHALL apply only the requested change, wait for the writes, and exit without applying on-exit behavior. It SHALL NOT read or write `state.toml`. Static colors and hardware modes stay on the device after exit, but a daemon started later does not know about them. Software effects run only while a standalone command runs. Help text SHALL state these points. When a changed device needs keepalive writes, the CLI SHALL warn that its color may revert.

#### Scenario: Standalone leaves no saved state
- **WHEN** `orlum --standalone --virtual color all blue` runs and exits
- **THEN** the virtual devices' last frames are blue, and no `state.toml` is created or changed in the data directory

#### Scenario: Keepalive warning
- **WHEN** a standalone `color` targets a device with a keepalive interval
- **THEN** the command still exits 0, and it emits a `keepalive_required` warning (in the envelope's `warnings` with `--json`) that the device may revert without a running daemon

### Requirement: Update command
`orlum update` SHALL look for a newer version in the project's GitHub releases, download its installer, compare it with the SHA-256 GitHub publishes for the file, start Windows Installer with it and return. `--check` SHALL only report. A pre-release SHALL be offered only when the running version is one. It SHALL need no daemon and send nothing about the user or the PC.

#### Scenario: Nothing newer
- **WHEN** the running version is the highest one released
- **THEN** `orlum update` says so, exits 0 and downloads nothing

#### Scenario: Only look
- **WHEN** a newer version exists and the user runs `orlum update --check`
- **THEN** it prints both versions and the release page, exits 0 and downloads nothing

#### Scenario: JSON output
- **WHEN** the user adds `--json`
- **THEN** `data` is `{current, latest, url, installer_started}`, with `latest` and `url` `null` when there is nothing newer

#### Scenario: No checksum
- **WHEN** GitHub gives no SHA-256 for the installer
- **THEN** nothing is downloaded or started, and the command exits 1

#### Scenario: Broken download
- **WHEN** the downloaded file does not match its checksum
- **THEN** the file is deleted, the installer is not started, and the command exits 1

#### Scenario: Test versions
- **WHEN** `0.1.0` is running and the newest release is `0.2.0-alpha.1`
- **THEN** it is not offered

#### Scenario: Too many requests
- **WHEN** GitHub answers 403 or 429
- **THEN** the command fails with `rate_limited` (exit 10)
