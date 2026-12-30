# Spec Delta

## Purpose

Makes the Orlum daemon, its clients and its HID and network buses work on macOS, with the same wire protocol as on Windows.

## ADDED Requirements

### Requirement: Daemon on macOS
`orlumd run` SHALL start the daemon on macOS as the current user, with the user data directory
`~/Library/Application Support/Orlum` (or `ORLUM_HOME`), report `mode: "run"` in `daemon.status`, and stop cleanly on
`SIGINT` and `SIGTERM`. `--virtual`, `--log-level` and `--instance` SHALL work as on Windows.

#### Scenario: Foreground daemon with virtual devices
- **WHEN** the user runs `orlumd run --virtual --instance dev`
- **THEN** the daemon starts, and `ORLUM_INSTANCE=dev orlum devices` lists the virtual devices

#### Scenario: Stop
- **WHEN** the daemon receives `SIGTERM`
- **THEN** it applies the on-exit behaviour, closes its devices, removes its socket and exits with code 0

#### Scenario: Wake from sleep
- **WHEN** the Mac wakes from sleep
- **THEN** the daemon reopens failed devices and applies every desired state again

### Requirement: Unix socket transport
On macOS the daemon SHALL listen on the Unix domain socket `~/Library/Application Support/Orlum/orlum.sock`, or
`orlum-<instance>.sock` for an instance, in a folder with mode `0700`, with socket mode `0600`. Framing, handshake, methods,
notifications and limits SHALL be the same as on the Windows named pipe. The socket path SHALL NOT depend on `ORLUM_HOME`.

#### Scenario: Stale socket
- **WHEN** the daemon starts and a socket file is left from a daemon that was killed
- **THEN** it removes the file and listens

#### Scenario: Socket in use
- **WHEN** the daemon starts and another process is listening on the socket path
- **THEN** it fails with `permission_denied`, reason `pipe_name_taken`, and opens no device

#### Scenario: No daemon
- **WHEN** a client connects and no socket exists
- **THEN** it fails with `daemon_unavailable` and a hint that names `orlumd install` and `orlumd run`

### Requirement: Peer trust on the socket
The daemon SHALL close a connection whose peer user id is not its own. A client SHALL check, before it sends any data, that
the server's user id is its own or root, and otherwise fail with `permission_denied`, reason `untrusted_server`.

#### Scenario: Same user
- **WHEN** `orlum` connects to a daemon started by the same user
- **THEN** the check passes and `daemon.hello` is sent

### Requirement: Hardware ownership on Unix
Exactly one Orlum process SHALL drive hardware per user: the daemon, `orlum --standalone` and `orlum mcp --standalone`
SHALL take an exclusive lock on `orlum.lock` (or `orlum-<instance>.lock`) next to the socket, and fail with
`ownership_conflict` while another process holds it. The lock SHALL be released when the process ends, however it ends.

#### Scenario: Standalone while the daemon runs
- **WHEN** the daemon runs and the user runs `orlum --standalone devices`
- **THEN** the command fails with `ownership_conflict` (exit 7)

#### Scenario: Killed owner
- **WHEN** the owning process is killed
- **THEN** the next process takes the lock without any cleanup

### Requirement: launchd agent
On macOS `orlumd install` SHALL register and start a per-user launchd agent `io.github.spa5k.orlum.daemon` that runs
`orlumd run` from the binary that was invoked, at login and after a crash, without elevation.

#### Scenario: Install
- **WHEN** the user runs `orlumd install` with no agent installed
- **THEN** `~/Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist` exists, the daemon is running, and `orlum daemon status` succeeds

### Requirement: launchd agent upkeep
A second `orlumd install` SHALL fail with `already_exists` unless `--force` is given. `orlumd uninstall` SHALL stop and
remove the agent and keep the data directory unless `--purge` is given. `orlumd start` and `orlumd stop` SHALL start and
stop the installed agent, and fail with `not_found` when it is not installed.

#### Scenario: Install twice
- **WHEN** the user runs `orlumd install` again without `--force`
- **THEN** it fails with `already_exists` (exit 9) and the running daemon is not touched

#### Scenario: Start without an agent
- **WHEN** the user runs `orlumd start` with no agent installed
- **THEN** it fails with `not_found` (exit 3)

#### Scenario: Uninstall keeps data
- **WHEN** the user runs `orlumd uninstall`
- **THEN** the agent is gone and `~/Library/Application Support/Orlum` still holds `state.toml` and the profiles

### Requirement: HID bus on macOS
The HID bus SHALL list HID devices on macOS without opening them, merge the collections of one physical device into one
device, give it an id by the existing rule (serial, else a hash of its USB location, `#<n>` for identical siblings), fill
the declared input, output and feature reports from the report descriptor, and rescan when a device is plugged in or
removed. It SHALL open devices without taking exclusive control. The repository drivers and protocol packs SHALL run
unchanged on top of it.

#### Scenario: Keyboard keeps typing
- **WHEN** Orlum opens a keyboard's lighting collection
- **THEN** the keyboard still types in every application

#### Scenario: Hotplug
- **WHEN** a supported device is plugged in while the daemon runs
- **THEN** `device.added` is sent within a few seconds, without `devices.rescan`

#### Scenario: Input Monitoring not granted
- **WHEN** macOS refuses to open a collection because Input Monitoring is not granted
- **THEN** the device has status `access_denied` and a hint that names System Settings › Privacy & Security › Input Monitoring

### Requirement: Network and virtual devices on macOS
The `net` bus (WLED, Hue and the other network lights, mDNS discovery) and the virtual bus SHALL work on macOS as on
Windows. Hue keys SHALL be stored in files only the user can read.

#### Scenario: WLED by address
- **WHEN** `config.toml` lists a WLED controller by address
- **THEN** the device appears and `orlum color` changes its colour

### Requirement: Windows-only features say so
A feature that exists only on Windows (the service control manager, SMBus, SDK bridges, the `os` sensor bus, Dynamic
Lighting, capture control) SHALL fail on macOS with `unsupported` and a message that names that feature, and SHALL NOT
stop the daemon from starting.

#### Scenario: SMBus enabled in the configuration
- **WHEN** `config.toml` has `[smbus] enabled = true` on macOS
- **THEN** the daemon starts, and `daemon.status` carries a warning that SMBus is not available on this system
