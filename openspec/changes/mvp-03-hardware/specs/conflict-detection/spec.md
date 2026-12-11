# Spec Delta

## Purpose

Tells the user, and agents, when another RGB application or Windows Dynamic Lighting may
be competing with Lightsmith for the same hardware. The daemon reports and explains
these conflicts and never interferes with the other software. The one exception is a
user-invoked, consent-gated command that turns off Windows Dynamic Lighting for the
user's own account.

## ADDED Requirements

### Requirement: Vendor RGB software detection
The daemon SHALL detect running competing RGB software by matching process image names
and Windows service names (case-insensitive) against a built-in table. Processes in
every session count, including other users' sessions. The table covers at least:
- iCUE;
- Armoury Crate / LightingService;
- SignalRGB;
- OpenRGB;
- MSI Center / Mystic Light;
- Logitech G HUB;
- Razer Synapse;
- NZXT CAM;
- Lian Li L-Connect.

A service counts only while it is running.

#### Scenario: iCUE running
- **WHEN** a process named `iCUE.exe` is running
- **THEN** the conflict report contains an entry with id `icue`, name "Corsair iCUE", the matched process names, and a hint to quit iCUE or disable its control of the affected devices

#### Scenario: Software running in a user session
- **WHEN** the daemon runs as the LocalSystem service and `SignalRgb.exe` runs in the signed-in user's session
- **THEN** the report contains the `signalrgb` entry

#### Scenario: Service installed but stopped
- **WHEN** the Armoury Crate `LightingService` service is installed but stopped, and no matching process runs
- **THEN** Armoury Crate is not reported

#### Scenario: Nothing running
- **WHEN** none of the table's processes or services is running
- **THEN** the software list in the report is empty

### Requirement: Detection is read-only
Conflict detection in the daemon SHALL only read process, service and registry
information. It SHALL NOT terminate, suspend or reconfigure any process or service, or
write any setting, including Dynamic Lighting settings. It SHALL work the same under the
service and under `lightsmithd run` without requesting elevation.

#### Scenario: Process owned by another user or SYSTEM
- **WHEN** a matching process runs as another user or as SYSTEM and its details cannot be opened
- **THEN** it is still detected by image name from the process snapshot, and no elevation is requested

#### Scenario: Never kills
- **WHEN** a conflict is detected
- **THEN** the only effects are the report, the warnings and the hints, and the conflicting process keeps running

### Requirement: Dynamic Lighting state detection
The daemon SHALL report the Windows Dynamic Lighting state (`enabled`, `disabled`,
`unknown` or `unavailable`) of the user signed in at the active console session. As the
LocalSystem service it SHALL read that user's hive under `HKEY_USERS\<SID>`, never its
own HKCU; in `lightsmithd run` and standalone mode, the current user's. With no console
user, or missing or unreadable keys, the state is `unknown`. Without Dynamic Lighting in
the OS, it is `unavailable`.

#### Scenario: Dynamic Lighting on
- **WHEN** the console user's global "Use Dynamic Lighting on my devices" value reads as enabled
- **THEN** the report shows `dynamic_lighting.state = "enabled"` and lists the ids of present LampArray devices as affected

#### Scenario: Service reads the console user's setting
- **WHEN** the daemon runs as the LocalSystem service, the console user has Dynamic Lighting disabled, and LocalSystem's own hive has no Lighting values
- **THEN** the report shows `dynamic_lighting.state = "disabled"`

#### Scenario: No user signed in
- **WHEN** the service runs and no user is signed in at the console
- **THEN** the state is `unknown`, and the hint says no user is signed in at the console

#### Scenario: Keys not found
- **WHEN** the expected registry values do not exist (for example, after a Windows update renamed them)
- **THEN** the state is `unknown`, no error is raised, and a debug log line names the keys that were missing

#### Scenario: State change observed
- **WHEN** the user toggles Dynamic Lighting in Settings while the daemon runs
- **THEN** the daemon notices within about 2 seconds without polling, and re-evaluates the LampArray devices' status

#### Scenario: Console session changes
- **WHEN** fast user switching makes another user's session the active console session
- **THEN** the daemon reads and watches that user's values from then on, and re-evaluates the LampArray devices' status

### Requirement: diagnostics.conflicts result
The `diagnostics.conflicts` IPC method SHALL return a fresh report (cached for at most
5 s) with `conflicts` (the contract's base list of `{kind, name, detail}`, `kind`
being `vendor_software` or `dynamic_lighting`), `checked_at` (RFC 3339), `software`
(`{id, name, processes, services, affected_devices, hint}` entries) and
`dynamic_lighting` (`{state, affected_devices, hint}`). A software entry affects the
present devices whose vendor ID is in its table row, or all of them if it has none.

#### Scenario: Query from a client
- **WHEN** a client calls `diagnostics.conflicts` while SignalRGB is running and Dynamic Lighting is disabled
- **THEN** the result has one software entry with id `signalrgb` whose `affected_devices` lists every present device, and `dynamic_lighting.state` is `"disabled"` with an empty `affected_devices`
- **AND** `conflicts` holds exactly one entry, with `kind` `vendor_software` and `name` "SignalRGB"

#### Scenario: Detection partially fails
- **WHEN** service enumeration fails but the process snapshot succeeds
- **THEN** the result still contains the process-based findings, and `hint` notes that the service check was incomplete, rather than returning an error

### Requirement: Warnings in lightsmith devices
`lightsmith devices` SHALL show each detected conflict as a warning. In human output,
each warning is a line starting `warning:` on stderr, after the device list. In `--json`
output, the warnings go in the envelope's top-level `warnings` array as
`{code, message, hint}`, with codes `vendor_software_running`,
`dynamic_lighting_enabled` and `conflict_check_failed`. Warnings SHALL NOT change the
exit code.

#### Scenario: Human output with a conflict
- **WHEN** iCUE is running and the user runs `lightsmith devices`
- **THEN** the device list prints on stdout, stderr has `warning: Corsair iCUE is running and may control the same devices` followed by its hint, and the exit code is 0

#### Scenario: JSON output with Dynamic Lighting on
- **WHEN** Dynamic Lighting is enabled and the user runs `lightsmith --json devices`
- **THEN** stdout has the success envelope with `"warnings":[{"code":"dynamic_lighting_enabled",...}]`, the warning's hint names `lightsmith fix dynamic-lighting --yes`, and the exit code is 0

#### Scenario: Conflict check unavailable
- **WHEN** the daemon is reachable but `diagnostics.conflicts` fails
- **THEN** the device list is still printed with exit code 0, plus one warning with code `conflict_check_failed`

### Requirement: Conflict hints on affected devices
When a HID device is `busy` or `access_denied`, its hint SHALL name the detected
software whose table entry lists that device's vendor ID, or all detected software if
none matches.

#### Scenario: Busy Corsair device with iCUE running
- **WHEN** a Corsair (VID 0x1B1C) device fails to open with a sharing violation and iCUE is detected
- **THEN** the device's hint reads "Corsair iCUE is running and holds this device; quit iCUE to let Lightsmith control it"

### Requirement: Dynamic Lighting fix command
The CLI SHALL provide `lightsmith fix dynamic-lighting --yes`. Running in the invoking
user's own context, without elevation or the daemon, it SHALL turn off Windows Dynamic
Lighting control for that user by writing the registry values the spike verified. It
SHALL never prompt, and SHALL support `--json`. When the values cannot be changed
reliably, it SHALL leave them unchanged, print the exact manual steps, and exit 8
(`unsupported`).

#### Scenario: Missing consent flag
- **WHEN** `lightsmith fix dynamic-lighting` runs without `--yes`
- **THEN** nothing is read or written, the command exits 2 with error code `usage`, and the hint says to re-run with `--yes`

#### Scenario: Turned off
- **WHEN** `lightsmith --json fix dynamic-lighting --yes` runs, the spike verified direct writes, and Dynamic Lighting is enabled for the current user
- **THEN** the verified values are written to the current user's HKCU and read back, stdout has the success envelope with `data.changed` true, the previous values and `data.state` `"disabled"`, and the exit code is 0
- **AND** a running daemon reports `dynamic_lighting.state = "disabled"` within about 2 seconds

#### Scenario: Already off
- **WHEN** `lightsmith fix dynamic-lighting --yes` runs and Dynamic Lighting is already disabled for the current user
- **THEN** nothing is written, the output says it was already off with `data.changed` false, and the exit code is 0

#### Scenario: Cannot be changed reliably
- **WHEN** `lightsmith fix dynamic-lighting --yes` runs and the recorded spike outcome says direct registry writes do not take effect
- **THEN** nothing is written, the output lists the exact manual steps in Settings, and the command exits 8 with error code `unsupported`

#### Scenario: Write does not stick
- **WHEN** the values are written but reading them back gives different values
- **THEN** the previous values are restored, the manual steps are printed, and the command exits 8 with error code `unsupported`

#### Scenario: Write denied
- **WHEN** writing the current user's value fails with access denied
- **THEN** the command exits 5 with error code `permission_denied`, and the hint gives the manual steps

#### Scenario: Run as LocalSystem
- **WHEN** the command runs under the LocalSystem account
- **THEN** nothing is written, and it exits 8 with error code `unsupported` and a hint to run it from the user's own prompt

#### Scenario: Works without the daemon
- **WHEN** no daemon is running and `lightsmith fix dynamic-lighting --yes` runs
- **THEN** the command behaves as when a daemon is running, and does not exit 4
