# daemon Specification

## Purpose

`orlumd` owns the hardware. It normally runs as the Windows service "Orlum" (LocalSystem), and `orlumd run` runs the same engine in the foreground as the current user for development. In both modes it hosts the device engine behind a hardened named pipe, starts quickly, is the single hardware owner, and stops, suspends and resumes without leaving devices broken.

## Requirements

### Requirement: Windows service host
`orlumd` SHALL run as a Windows service named `Orlum` in its own process, under the LocalSystem account, with automatic start. Under the Service Control Manager (SCM) it SHALL report `Running` once the pipe accepts connections, before the device scan completes. If startup fails, it SHALL report `Stopped` with a service-specific exit code equal to the contract exit code of the error.

#### Scenario: Service starts at boot
- **WHEN** the machine boots with the `Orlum` service installed
- **THEN** the SCM starts it as LocalSystem, the service reports `Running`, and `\\.\pipe\orlum` accepts connections

#### Scenario: Running reported before scan completes
- **WHEN** the service starts with a virtual device whose open takes 3 s
- **THEN** the service reports `Running` within 1 s of start, and `daemon.status` reports `scan: "running"` until the slow device is published

#### Scenario: Startup failure reported to the SCM
- **WHEN** the service starts while another process holds the hardware ownership mutex
- **THEN** it reports `Stopped` with service-specific exit code 7 and logs the conflict

### Requirement: Service entry point outside the SCM
The service entry point SHALL be a hidden `orlumd service` subcommand, used only as the registered service command line. When it is run from a console rather than by the SCM, it SHALL exit 2 (`usage`) with a hint to use `orlumd run` or `orlumd start`.

#### Scenario: Service entry run from a terminal
- **WHEN** a user types `orlumd service` in a terminal
- **THEN** it exits 2, opens no devices, and the hint names `orlumd run` and `orlumd start`

### Requirement: Service stop and system shutdown
On `SERVICE_CONTROL_STOP` and `SERVICE_CONTROL_SHUTDOWN` the service SHALL report `StopPending` with a wait hint, perform the graceful shutdown, and then report `Stopped` with exit code 0.

#### Scenario: Stop through the SCM
- **WHEN** `sc stop Orlum` is run from an elevated prompt while a device shows static red
- **THEN** the service applies on-exit behavior, reports `Stopped` with exit code 0, and the hardware ownership mutex no longer exists

#### Scenario: System shutdown
- **WHEN** Windows shuts down while the service runs
- **THEN** the service receives `SERVICE_CONTROL_SHUTDOWN` and completes on-exit behavior within 3 s

### Requirement: Elevation for service management
`orlumd install`, `uninstall`, `start` and `stop` SHALL check that the calling process token is elevated before making any change. If it is not, the command SHALL make no change and exit 5 (`permission_denied`, reason `not_elevated`) with a hint to rerun from an elevated (Administrator) terminal. No other `orlumd` or `orlum` command SHALL require elevation.

#### Scenario: Not elevated
- **WHEN** a standard user runs `orlumd install` from a non-elevated terminal
- **THEN** it exits 5 with `permission_denied` and reason `not_elevated`, no service is registered, and no directory is created

#### Scenario: Stop without elevation
- **WHEN** `orlumd stop` runs non-elevated while the service runs
- **THEN** it exits 5, and the service keeps running

### Requirement: Service install
`orlumd install` SHALL copy `orlumd.exe` and `orlum.exe` from the running executable's folder into `%ProgramFiles%\Orlum\`, add that folder to the machine `Path` once, create the service data directories, run the install hooks of later changes (mvp-03: the mDNS firewall rule), register the `Orlum` service (LocalSystem, automatic start, restart on failure) with the copied `orlumd.exe`, start it, wait up to 10 s for `Running`, and exit 0.

#### Scenario: Fresh install from a download folder
- **WHEN** an administrator unzips the release into `%USERPROFILE%\Downloads\orlum` and runs `orlumd install` there from an elevated prompt on a machine without the service
- **THEN** both executables exist in `%ProgramFiles%\Orlum\`, the machine `Path` contains that folder once, the service is registered with start type automatic and account LocalSystem and a command line pointing at `%ProgramFiles%\Orlum\orlumd.exe`, it reaches `Running`, and the command exits 0

#### Scenario: CLI on PATH after install
- **WHEN** a standard user opens a new terminal after the install
- **THEN** `orlum devices` runs from `%ProgramFiles%\Orlum\orlum.exe` without a full path

#### Scenario: Already installed
- **WHEN** `orlumd install` runs elevated without `--force` and a service named `Orlum` already exists
- **THEN** it exits 9 (`already_exists`) without changing the service, its files, the PATH or the data directories, and the hint names `orlumd install --force` to upgrade and `orlumd start`

#### Scenario: Service fails to start after install
- **WHEN** the newly installed service does not reach `Running` within 10 s
- **THEN** the service stays registered, and the command exits 1 (`internal`) with a hint pointing at the service log directory

### Requirement: Install runs the service only from Program Files
The service SHALL never be registered against an executable outside `%ProgramFiles%\Orlum\`, wherever the release zip was unpacked. If `orlum.exe` is missing beside `orlumd.exe`, or an install hook fails, `install` SHALL fail without registering the service and SHALL undo the copy and PATH steps.

#### Scenario: Missing CLI binary
- **WHEN** `orlumd install` runs elevated from a folder that holds only `orlumd.exe`
- **THEN** it exits 3 (`not_found`) naming `orlum.exe`, and no file is copied, no PATH entry is added and no service is registered

#### Scenario: Hook failure rolls back
- **WHEN** a registered install hook fails during `orlumd install`
- **THEN** the command fails with the hook's error, no service is registered, and `%ProgramFiles%\Orlum\` and the PATH entry are removed again

### Requirement: Service upgrade in place
`orlumd install --force` on an existing `Orlum` service SHALL stop the service (with on-exit behavior), replace both executables in `%ProgramFiles%\Orlum\` with the ones beside the running `orlumd.exe`, re-apply the PATH, data-directory and hook steps idempotently, update the service registration, and start it again. It SHALL keep the data directory's content. Without an existing service, `--force` SHALL behave as a fresh install.

#### Scenario: Upgrade to a new release
- **WHEN** the service from version 0.1.0 runs and an administrator runs `orlumd install --force` from the unpacked 0.2.0 zip
- **THEN** the service is stopped, both executables in `%ProgramFiles%\Orlum\` are the 0.2.0 ones, the service runs again with `daemon_version` 0.2.0, the PATH has a single entry, and `state.toml` and the profiles are unchanged

### Requirement: Service data directory access control
`install` SHALL create `%ProgramData%\Orlum\` with `profiles\` and `logs\`, owned by Administrators, with a protected DACL: SYSTEM and Administrators full control, Users read-only. It SHALL apply this DACL and reset child ACLs to inherit it even when the directory already exists. The service SHALL never create or write `config.toml`.

#### Scenario: Standard user cannot change the config
- **WHEN** a standard user tries to write `%ProgramData%\Orlum\config.toml` after install
- **THEN** the write fails with access denied, and the user can still read the file and the logs

#### Scenario: Pre-created data directory
- **WHEN** a standard user created `%ProgramData%\Orlum\` with a writable `config.toml` before an administrator runs `orlumd install`
- **THEN** after install the directory is owned by Administrators, the user's write access is gone, and the existing `config.toml` is no longer user-writable

### Requirement: Service uninstall
`orlumd uninstall` SHALL stop the service if it is running (with on-exit behavior), delete its registration, run the uninstall hooks (mvp-03 removes the firewall rule), remove the machine `Path` entry and delete `%ProgramFiles%\Orlum\` (files in use are deleted at reboot). It SHALL keep `%ProgramData%\Orlum\` and print its path unless `--purge` is given, which deletes it too. With no `Orlum` service it SHALL exit 3 (`not_found`).

#### Scenario: Uninstall a running service
- **WHEN** `orlumd uninstall` runs elevated while the service runs
- **THEN** the service stops, its registration is deleted, the PATH entry and `%ProgramFiles%\Orlum\` are gone (or scheduled for deletion at reboot), the data directory remains, and the command exits 0

#### Scenario: Uninstall with purge
- **WHEN** `orlumd uninstall --purge` runs elevated
- **THEN** everything above is removed, and `%ProgramData%\Orlum\` (config, state, profiles, logs) is deleted as well

#### Scenario: Nothing to uninstall
- **WHEN** `orlumd uninstall` runs elevated and no `Orlum` service exists
- **THEN** it exits 3 with `not_found`

### Requirement: Service start and stop commands
`orlumd start` SHALL start the installed service and wait up to 10 s for `Running`. `orlumd stop` SHALL stop it and wait up to 10 s for `Stopped`. Both SHALL exit 0 when the service is already in the requested state, and 3 (`not_found`) when the service is not installed.

#### Scenario: Start an already running service
- **WHEN** `orlumd start` runs elevated while the service runs
- **THEN** it exits 0 and reports that the service is already running

#### Scenario: Start when not installed
- **WHEN** `orlumd start` runs elevated and no `Orlum` service exists
- **THEN** it exits 3, and the hint names `orlumd install`

### Requirement: Foreground run mode
`orlumd run` SHALL run the same engine in the foreground as the current user, for development. It SHALL use `%LOCALAPPDATA%\Orlum\` as its data directory, log to stderr and to that directory, and accept `--virtual`, `--log-level <level>` and a hidden `--instance <name>`. It SHALL exit 0 after a graceful shutdown, and with the contract exit code of the failing error otherwise.

#### Scenario: Start with virtual devices
- **WHEN** `orlumd run --virtual` is started with no other Orlum process running
- **THEN** the pipe accepts connections, the default virtual devices become listable, and the process keeps running

#### Scenario: Ctrl+C
- **WHEN** Ctrl+C is pressed in the console running `orlumd run`
- **THEN** the daemon performs graceful shutdown and exits 0

### Requirement: Run mode refused while the service runs
When `orlumd run` finds the hardware ownership mutex held and the `Orlum` service is running, it SHALL exit 7 (`ownership_conflict`) before creating a pipe. The message SHALL say that the Orlum service owns the hardware, and the hint SHALL name `orlumd stop` from an elevated prompt.

#### Scenario: Service already running when run starts
- **WHEN** a developer runs `orlumd run --virtual` while the `Orlum` service is running
- **THEN** it exits 7 with `ownership_conflict`, opens no devices, creates no pipe, and the hint says to stop the service with `orlumd stop` from an elevated prompt

### Requirement: Pipe name
The daemon SHALL serve IPC on `\\.\pipe\orlum` in both service and run mode. With a test instance (`--instance <name>` or `ORLUM_INSTANCE`), it SHALL use `\\.\pipe\orlum-<name>`. Clients SHALL derive the same name from the same inputs.

#### Scenario: Default name
- **WHEN** the service runs without an instance
- **THEN** it listens on `\\.\pipe\orlum`

#### Scenario: Test instance name
- **WHEN** `orlumd run --instance it-7` runs
- **THEN** it listens on `\\.\pipe\orlum-it-7`

### Requirement: Hardened pipe creation
Every pipe instance SHALL be created with `PIPE_REJECT_REMOTE_CLIENTS`, and the first one also with `FILE_FLAG_FIRST_PIPE_INSTANCE`. If creating the first instance fails because the name exists, the daemon SHALL treat it as squatting: log an error, open no devices, release the ownership mutex, and exit 5 (`permission_denied`, reason `pipe_name_taken`).

#### Scenario: Pipe squatting attempt
- **WHEN** another process has already created a pipe named `\\.\pipe\orlum` before the daemon starts
- **THEN** the daemon logs that the pipe name is taken by another process, opens no devices, releases the ownership mutex, and exits 5

#### Scenario: Remote access refused
- **WHEN** a client on another machine tries to connect to the pipe over SMB
- **THEN** the connection is rejected

### Requirement: Pipe access control
In service mode the pipe DACL SHALL grant SYSTEM and Administrators full access and Interactive Users (S-1-5-4) read/write, with no right to create pipe instances and no other ACEs. In run mode the DACL SHALL grant access only to the daemon's own user SID.

#### Scenario: Interactive user connects to the service
- **WHEN** a standard user logged on interactively runs `orlum devices` while the service runs
- **THEN** the connection succeeds without elevation

#### Scenario: Users cannot add pipe instances
- **WHEN** a standard user process tries to create another instance of `\\.\pipe\orlum` while the service runs
- **THEN** the creation fails with access denied

#### Scenario: Non-interactive account refused
- **WHEN** a process running as a non-interactive service account (for example LocalService) opens the service pipe
- **THEN** the open fails with access denied

#### Scenario: Run mode is owner-only
- **WHEN** a process running as a different local user opens the pipe of an `orlumd run` daemon
- **THEN** the open fails with access denied

### Requirement: Client verification of server identity
Before sending any data, a client SHALL open the pipe with an impersonation level of at most Identification, get the server process from the pipe, and verify that the server runs as LocalSystem or as the client's own user. If not, or if the check cannot be completed, the client SHALL close the pipe and fail with `permission_denied`, reason `untrusted_server`.

#### Scenario: Service trusted by a standard user
- **WHEN** a standard user's client connects to the pipe served by the `Orlum` service
- **THEN** verification succeeds, and the handshake proceeds

#### Scenario: Run-mode daemon trusted by its own user
- **WHEN** a client connects to an `orlumd run` daemon started by the same user
- **THEN** verification succeeds

#### Scenario: Squatter running as another user
- **WHEN** a process running as a different non-SYSTEM user serves `\\.\pipe\orlum` (for example while the service is stopped) and a client connects
- **THEN** the client sends nothing, fails with `permission_denied` and reason `untrusted_server`, and the CLI exits 5 with a hint naming the server's account when it is known

### Requirement: Startup order
The daemon SHALL start in this order: (1) load the configuration and initialize logging, (2) acquire the hardware ownership mutex, (3) create the pipe and begin accepting connections, (4) start the device scan and, if a state persistence provider is installed, its restore. Clients connecting during the scan SHALL be served, with devices appearing as they are published. A failure in step 2 SHALL exit before any pipe exists.

#### Scenario: IPC available before devices
- **WHEN** a virtual device is configured with a 3 s open delay and a client connects 200 ms after daemon start
- **THEN** `daemon.hello` succeeds, `daemon.status` reports `scan: "running"`, and the slow device appears later through `device.added`

#### Scenario: Config problem does not block startup
- **WHEN** `config.toml` contains a value of the wrong type
- **THEN** the daemon starts with that key's default, and `daemon.status` lists a `config_invalid` warning

### Requirement: Single hardware owner
At most one daemon per pipe name, and at most one hardware owner per machine, SHALL run. When the ownership mutex is held, the daemon SHALL exit 7 (`ownership_conflict`) without creating a pipe, and say which kind of owner holds it when it can tell (the service, a daemon reachable on the pipe with its pid, or another Orlum process).

#### Scenario: Second run-mode daemon
- **WHEN** `orlumd run` is started while another `orlumd run` is running
- **THEN** the second process prints that a daemon is already running with its pid, and exits 7 without creating a pipe

#### Scenario: Standalone holds ownership
- **WHEN** `orlumd run` is started while `orlum --standalone watch` holds the ownership mutex
- **THEN** the daemon exits 7 with a hint that another Orlum process owns the hardware

### Requirement: Service ownership mutex access
In service mode the daemon SHALL create the ownership mutex with a DACL granting SYSTEM and Administrators full access and Interactive Users only `SYNCHRONIZE`, so user processes can detect the owner but cannot take or alter the mutex.

#### Scenario: Standalone detects the service
- **WHEN** a standard user runs `orlum --standalone color all red` while the service runs
- **THEN** it exits 7 with `ownership_conflict` and opens no device

### Requirement: Connection handling
The daemon SHALL serve each connection independently and accept up to 64 concurrent connections. At the limit, a new connection SHALL get an error response with `data.code` `internal` and reason `too_many_clients`, and then be closed. A misbehaving or disconnected client SHALL NOT affect other connections or device workers.

#### Scenario: Client killed mid-request
- **WHEN** a client process is killed while waiting for a `wait`-mode response
- **THEN** the daemon drops that connection, completes the device writes, and keeps serving other clients

#### Scenario: Connection limit
- **WHEN** 64 connections are open and a 65th client connects
- **THEN** it receives `internal` with reason `too_many_clients` and is closed, and the other 64 keep working

### Requirement: Graceful shutdown with on-exit behavior
On a service stop or system shutdown, or in run mode on Ctrl+C, Ctrl+Break or console close, the daemon SHALL: stop accepting and close connections, stop effects, apply each device's on-exit behavior from `[on_exit]`, flush the state persistence provider if one is installed, close the devices, release the mutex and exit. On-exit, flush and close SHALL be bounded to 3 s in total.

#### Scenario: Keep on exit
- **WHEN** the daemon with default config is stopped while a device shows static red
- **THEN** the device records no further writes after shutdown begins, and the virtual device's last frame is still red

#### Scenario: Off on exit for one device
- **WHEN** `[on_exit]` sets `devices."<strip-id>" = "off"` and the daemon is stopped
- **THEN** the strip records an all-black frame before close, and other devices are left as they were

#### Scenario: Hung device during shutdown
- **WHEN** a device's write blocks indefinitely during on-exit handling
- **THEN** the daemon exits within 3.5 s of the shutdown signal anyway, and logs which device did not finish

#### Scenario: State is not kept across restarts without a persistence provider
- **WHEN** the daemon from this change is stopped and started again after a color was applied
- **THEN** every device starts unmanaged (source `null`) and receives no writes until a client targets it

### Requirement: Session change forwarding
In service mode the daemon SHALL accept `SERVICE_CONTROL_SESSIONCHANGE` and forward each event (session id and reason, such as console connect, logon or logoff) to the engine, which passes it to the session listeners registered by later changes (mvp-03's console-user tracking for Dynamic Lighting detection). With no listener registered the event SHALL only be logged at debug level. Session changes SHALL NOT affect device writes or desired state.

#### Scenario: Session change reaches a listener
- **WHEN** a test session listener is registered and the service host receives a session-change control for a console logon
- **THEN** the listener receives one event with that session id and reason, and no device records a write because of it

#### Scenario: No listener
- **WHEN** the service receives a session-change control and no listener is registered
- **THEN** the daemon logs it at debug level and keeps running unchanged

### Requirement: Suspend and resume handling
The daemon SHALL receive suspend and resume notifications: in service mode through `SERVICE_CONTROL_POWEREVENT`, and in run mode through `RegisterSuspendResumeNotification`. On suspend it SHALL pause all device writes, including keepalives. On any resume it SHALL resume workers, reopen devices that fail, and reapply every managed device's desired state, also when the console display turns back on (Modern Standby).

#### Scenario: Resume reapplies state
- **WHEN** a virtual device holds static green and the daemon processes a suspend followed by a resume notification
- **THEN** the device records a green frame within 1 s of the resume, even though the frame is unchanged from the last write

#### Scenario: Device lost across suspend
- **WHEN** a virtual device is configured to fail its first write after resume
- **THEN** the daemon emits `device.error`, reopens the device with backoff, and then writes the desired state

#### Scenario: No writes while suspended
- **WHEN** the daemon has received a suspend notification
- **THEN** no device records writes until the resume notification arrives

#### Scenario: Display on after Modern Standby
- **WHEN** the daemon receives a console-display-on power setting notification after display-off
- **THEN** every managed device's desired state is written again within 1 s

### Requirement: Logging
The daemon SHALL write logs to `logs\orlumd.log` in its data directory, rotated daily, keeping the 7 newest files. The level SHALL come from `--log-level`, then `ORLUM_LOG`, then `[daemon] log_level`. Each line SHALL include a timestamp, level and target. Logs SHALL NOT contain per-LED frame data at `info` or above. The service SHALL NOT write to a console.

#### Scenario: Log directory created
- **WHEN** the daemon starts and `logs\` does not exist
- **THEN** it creates the directory and writes a startup line with its version, pid, mode (`service` or `run`), pipe name and data directory

#### Scenario: Service log location
- **WHEN** the service starts without `ORLUM_HOME`
- **THEN** it logs to `%ProgramData%\Orlum\logs\orlumd.log`

### Requirement: Test instance isolation
A daemon started with `--instance <name>` or `ORLUM_INSTANCE` SHALL use the instance-suffixed pipe and mutex names, and the data directory from `ORLUM_HOME` when set. Such an instance SHALL enable no bus other than `virtual`, so test instances never touch real hardware. Instance names SHALL match `[a-z0-9-]{1,32}`.

#### Scenario: Parallel test daemons
- **WHEN** two test daemons are started with instances `a` and `b` and separate `ORLUM_HOME` directories
- **THEN** both run at once, each with its own pipe, mutex, log and virtual devices

#### Scenario: Real buses refused on test instance
- **WHEN** a test instance's config enables a non-virtual bus
- **THEN** that bus is ignored, and a warning is logged

#### Scenario: Invalid instance name
- **WHEN** `orlumd run --instance "../x"` is started
- **THEN** it exits 2 with `usage`, and no pipe or mutex is created

### Requirement: Uninstall for the installer
`orlumd uninstall --keep-files` SHALL do everything `orlumd uninstall` does except delete `%ProgramFiles%\Orlum\`, which the installer deletes itself. A missing service SHALL NOT stop it. The flag is hidden from the help text.

#### Scenario: Removal under Settings > Apps
- **WHEN** Windows Installer removes Orlum
- **THEN** the service, the PATH entry, the shortcut and the firewall rule are gone before the files are deleted
