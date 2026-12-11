# Spec Delta

## Purpose

Keeps Lightsmith's lighting across restarts and lets users name and switch between
lighting setups. This covers automatic saving and restoring of the desired device
state (which mvp-02 keeps in memory only), the `[effects]` configuration keys, and
named profiles with their IPC and CLI surface.

## ADDED Requirements

### Requirement: File locations
`state.toml` and the `profiles\` directory SHALL live in the daemon's data directory: `%ProgramData%\Lightsmith\` when lightsmithd runs as the Windows service, `%LOCALAPPDATA%\Lightsmith\` for `lightsmithd run` and `lightsmith --standalone`, and the `LIGHTSMITH_HOME` directory in any mode when that variable is set.

#### Scenario: Development run mode
- **WHEN** `lightsmithd run` is used with `LIGHTSMITH_HOME` unset and a color is applied
- **THEN** state is saved to `%LOCALAPPDATA%\Lightsmith\state.toml`, and nothing under `%ProgramData%\Lightsmith\` is written

#### Scenario: LIGHTSMITH_HOME override
- **WHEN** a test daemon starts with `LIGHTSMITH_HOME=C:\tmp\ls-a`
- **THEN** it reads and writes `C:\tmp\ls-a\state.toml` and `C:\tmp\ls-a\profiles\`, and no other data directory

### Requirement: Service writes and file ACLs
Under the service, `state.toml` and profile files SHALL be written only by the service process (LocalSystem), including profiles saved by any interactive user over IPC. New files SHALL inherit the ACL of the directory they are created in, and this change SHALL NOT add or change ACEs. A missing `profiles\` directory SHALL be created on first save.

#### Scenario: Profile saved by a standard user under the service
- **WHEN** a non-administrator interactive user runs `lightsmith profile save evening` against the service
- **THEN** the file `%ProgramData%\Lightsmith\profiles\evening.toml` is created by the service process, its ACL is inherited from the `profiles\` directory, and the user did not need write access to that directory

### Requirement: Versioned file schema
`state.toml` and every profile file SHALL carry a top-level integer `schema` field (currently `1`). A file with an older supported schema SHALL be migrated when it is read. A file with a schema newer than the daemon supports, or with no `schema` field, SHALL NOT be interpreted as valid data. Writers SHALL always emit the current schema.

#### Scenario: Newer schema profile
- **WHEN** a client calls `profiles.load` for a profile whose file has `schema = 2`, and the daemon supports only 1
- **THEN** the call fails with `unsupported`, the message names the file's schema and the supported schema, and the file is left untouched

#### Scenario: Missing schema field
- **WHEN** state.toml has no `schema` field
- **THEN** it is treated as corrupt, as defined for corrupt state files

### Requirement: State file content
`state.toml` SHALL hold, per device id, the device's desired `source` and `brightness` (0.0–1.0, mvp-02's desired-state entry). The source uses the core `Source` serialization, tagged by `kind`: `off`, `static` (`colors` as sRGB hex), `hardware_mode` (`mode_name` and `params`) or `effect` (`effect_id` and `params`). Unmanaged devices (source null) SHALL NOT have entries. Entries for devices that are not currently present SHALL be kept.

#### Scenario: Round trip
- **WHEN** the desired state contains an `effect` source with params, a `static` source with per-LED colors, a `hardware_mode` source and an `off` source, and it is saved and loaded back
- **THEN** the loaded state equals the saved state, including each entry's brightness

#### Scenario: Source keys in the file
- **WHEN** an `effect` source for `rainbow-wave` with brightness 0.8 is saved
- **THEN** its entry is `brightness = 0.8` and `source = { kind = "effect", effect_id = "rainbow-wave", params = {...} }`, with no `type` or `mode` key

### Requirement: Debounced autosave
The daemon SHALL save the desired state to `state.toml`, via mvp-02's desired-state persistence hook, after any desired-state change (a `state.*` mutation or a profile load). The write SHALL happen 1 s after the last change, and no later than 10 s after the first unsaved change. Pending changes SHALL be flushed during orderly daemon shutdown (service stop, system shutdown, or Ctrl+C in `run` mode). Effect render ticks SHALL NOT trigger saves.

#### Scenario: Burst of changes
- **WHEN** a client makes 20 `state.set_color` calls within 500 ms
- **THEN** state.toml is written once, about 1 s after the last call, and contains the final state

#### Scenario: Continuous changes
- **WHEN** a client changes state every 300 ms for 15 seconds
- **THEN** state.toml is written at least once in every 10-second window

#### Scenario: Shutdown flush
- **WHEN** the service is stopped 200 ms after a state change
- **THEN** state.toml contains that change before the process exits

#### Scenario: Animated effect does not cause writes
- **WHEN** `rainbow-wave` runs for 60 seconds with no client calls
- **THEN** state.toml is not rewritten

### Requirement: Atomic writes
Every write of `state.toml` or a profile SHALL be atomic. The daemon SHALL write and flush a temporary file in the same directory, then rename it over the target. A failed write SHALL leave the previous file intact, be logged, and be retried at the next save.

#### Scenario: Crash during write
- **WHEN** the process is killed after the temporary file is written but before the rename
- **THEN** state.toml still holds the previous complete content, and the next daemon start restores it

#### Scenario: Disk write fails
- **WHEN** writing the temporary file fails (for example, the disk is full)
- **THEN** state.toml is unchanged, an error is logged, a `state_save_failed` warning appears in `daemon.status`, and the daemon keeps running

### Requirement: Restore at daemon start
At startup, before devices are published, the daemon SHALL load `state.toml` and seed it into the engine's desired state. As each device appears, the engine SHALL apply that device's stored entry if one exists. A device with no entry SHALL stay unmanaged.

#### Scenario: Effect restored after restart
- **WHEN** `rainbow-wave` was applied to all devices, the service is restarted, and the devices are re-detected
- **THEN** every device that is present again runs `rainbow-wave` with the same params and brightness, without any client call

#### Scenario: No state file
- **WHEN** the daemon starts and state.toml does not exist
- **THEN** startup succeeds with empty desired state, and no warning is reported

### Requirement: Standalone mode does not touch state.toml
`lightsmith --standalone` SHALL neither restore from nor write to `state.toml`. It SHALL apply only what the command requests. Standalone mode can still read and manage profiles in its own data directory.

#### Scenario: Standalone color is not persisted
- **WHEN** `LIGHTSMITH_HOME` points at a directory with an existing state.toml, a user runs `lightsmith --standalone color all red`, and then starts `lightsmithd run`
- **THEN** state.toml is byte-identical after the standalone command, and the daemon restores the state.toml content from before it

### Requirement: Absent devices keep their state
A stored entry for a device that is not present SHALL be kept in the desired state and in `state.toml`. It SHALL be applied when a device with that id is added later, and SHALL NOT be deleted automatically.

#### Scenario: Device plugged in after start
- **WHEN** state.toml has a `static` entry for keyboard K, the daemon starts without K, and K is plugged in 2 minutes later
- **THEN** K receives its stored static colors when it is added, and `state.get` reports K with that `static` source

#### Scenario: Absent entry survives autosave
- **WHEN** another device's state changes while K is absent
- **THEN** the rewritten state.toml still contains K's entry

### Requirement: Corrupt state file handling
If `state.toml` cannot be parsed, has a missing or unsupported schema, or fails validation, the daemon SHALL rename it to `state.toml.<YYYYMMDD-HHMMSS>.bak`, keep at most the 5 newest such backups, and start with empty desired state. It SHALL log a warning and report a `state_restore_failed` warning in `daemon.status`.

#### Scenario: Garbage state file
- **WHEN** state.toml contains invalid TOML and the daemon starts
- **THEN** the daemon starts normally with empty desired state, the original bytes are preserved in `state.toml.<timestamp>.bak`, and `daemon.status` lists a warning with code `state_restore_failed`

#### Scenario: Backup rotation
- **WHEN** a corrupt state.toml is backed up and 5 backups already exist
- **THEN** the oldest backup is deleted, so that 5 remain

### Requirement: Invalid state entries
Individually invalid entries in an otherwise valid `state.toml` (for example, an unknown effect id) SHALL be skipped with a `state_entry_skipped` warning, and the original file SHALL be backed up before it is first overwritten.

#### Scenario: One bad entry
- **WHEN** state.toml is valid but one device's entry references effect id `plasma`
- **THEN** all other entries are restored, that device stays unmanaged, a `state_entry_skipped` warning names the device and the effect id, and a backup of the original file exists before the next autosave

### Requirement: Effects configuration section
The `[effects]` section of config.toml SHALL be registered with mvp-02's config loader and follow its validation and unknown-key rules. It SHALL accept:

- `fps`: integer 1–240, default 60.
- `layout_order`: a list of device ids, default empty.

A missing section or key SHALL use the default. An invalid value SHALL produce a `config_invalid` warning naming the key, the value and the allowed range or type, and the default is used. Changes take effect on daemon restart.

#### Scenario: Custom frame rate
- **WHEN** config.toml sets `[effects] fps = 30` and an animated effect runs for 10 seconds
- **THEN** the effect host renders 300 ± 6 frames

#### Scenario: Out-of-range fps
- **WHEN** config.toml contains `[effects] fps = 1000`
- **THEN** the daemon starts with `fps` 60, and `daemon.status` lists a `config_invalid` warning naming `effects.fps`, the value 1000 and the range 1–240

#### Scenario: Wrong type for layout_order
- **WHEN** config.toml contains `[effects] layout_order = "a,b"`
- **THEN** the daemon starts with an empty `layout_order`, and a `config_invalid` warning names `effects.layout_order` and the expected list of device ids

### Requirement: Profile names
A profile name SHALL be 1–64 characters from `a-z`, `0-9`, `-` and `_`, starting with a letter or digit. Uppercase input SHALL be lowercased. Windows reserved device names (`con`, `prn`, `aux`, `nul`, `com1`–`com9`, `lpt1`–`lpt9`) SHALL be rejected. An invalid name SHALL fail with `invalid_params`. A profile named `<name>` is stored at `profiles\<name>.toml` in the data directory, and no other path SHALL ever be derived from a name.

#### Scenario: Invalid name
- **WHEN** a client calls `profiles.save` with name `../evil`
- **THEN** the call fails with `invalid_params`, the message states the allowed characters, and no file is written

#### Scenario: Reserved name
- **WHEN** a client calls `profiles.save` with name `CON`
- **THEN** the call fails with `invalid_params`

#### Scenario: Case is normalized
- **WHEN** a client saves profile `Gaming`
- **THEN** it is stored as `profiles\gaming.toml`, and `profiles.load` with `gaming` or `GAMING` loads it

### Requirement: Save profile
`profiles.save {name, overwrite, selector?}` SHALL write a snapshot of the desired state to the profile file and return `{name, overwritten}`. `overwrite` is a required boolean on the wire (a request without it fails with `invalid_params`, per mvp-02); the CLI sends `false` unless `--force` is given. Without a selector, the snapshot includes every entry, including those of absent devices. With a selector, it includes only the matched devices.

#### Scenario: Save new profile
- **WHEN** a client calls `profiles.save` with name `gaming`, `overwrite: false`, and no profile `gaming` exists
- **THEN** `profiles\gaming.toml` is written atomically with `schema = 1` and all device entries, the result is `{name: "gaming", overwritten: false}`, and a `profile.changed` notification with `{name: "gaming", action: "saved"}` is sent

#### Scenario: Partial profile via selector
- **WHEN** a client saves profile `kbd` with selector `kind:keyboard`
- **THEN** the profile contains entries only for keyboard devices

#### Scenario: Selector matches nothing
- **WHEN** a client saves a profile with selector `name:*Nonexistent*`
- **THEN** the call fails with `not_found`, and no file is written

### Requirement: Profile overwrite protection
An existing profile SHALL only be replaced by `profiles.save` when `overwrite` is true. Otherwise the call SHALL fail with `already_exists` (CLI exit 9) and the hint `use --force or overwrite:true`.

#### Scenario: Overwrite without flag
- **WHEN** a client calls `profiles.save` with name `gaming` and `overwrite: false`, and profile `gaming` exists
- **THEN** the call fails with `already_exists`, the hint says `use --force or overwrite:true`, the file is unchanged, and no `profile.changed` is sent

#### Scenario: Overwrite without flag from the CLI
- **WHEN** a user runs `lightsmith profile save gaming` while `gaming` exists
- **THEN** the error code is `already_exists`, and the exit code is 9

#### Scenario: Overwrite with flag
- **WHEN** a user runs `lightsmith profile save gaming --force` while `gaming` exists
- **THEN** the profile is replaced, the result has `overwritten: true`, and the exit code is 0

### Requirement: Load profile
`profiles.load {name, wait?}` SHALL validate the whole profile first. Every effect id must be known, and every parameter must be valid. If any of it is invalid, nothing is applied. If it is valid, its entries SHALL replace the desired state of the devices it lists, and other devices SHALL be left unchanged.

#### Scenario: Load existing profile
- **WHEN** a client calls `profiles.load` with name `gaming`, and all its devices are present
- **THEN** each listed device's state matches the profile, `state.changed` is emitted per changed device, `profile.changed` with `action: "loaded"` is sent, and an autosave follows

#### Scenario: Profile not found
- **WHEN** a client calls `profiles.load` with name `nosuch`
- **THEN** the call fails with `not_found`, and `lightsmith profile load nosuch` exits with code 3

#### Scenario: Invalid profile content
- **WHEN** a profile file is not valid TOML, or it references an unknown effect id
- **THEN** `profiles.load` fails with `invalid_params`, the message names the profile and the problem, and no device state changes

### Requirement: Profile load results
`profiles.load` SHALL return mvp-02's per-device mutation result `{devices:[{id, outcome, code?, message?}]}`. A listed device that is not present SHALL be `absent`, and a busy or offline one `deferred`. A present device that cannot take its entry SHALL be `skipped` with a `code` and `message`, and SHALL keep its state. `lightsmith profile load` SHALL exit 0 if any device is `applied` or `deferred` or none `failed`, else with the first failure's code.

#### Scenario: Device in profile not present
- **WHEN** profile `gaming` lists device D, which is not connected, and it is loaded
- **THEN** the load succeeds, D has outcome `absent`, D's entry becomes its desired state, and D gets it when it is plugged in

#### Scenario: Present device lacks Direct mode
- **WHEN** a profile assigns an `effect` source to a present device that does not support Direct mode
- **THEN** that device has outcome `skipped` with code `unsupported`, its state is unchanged, and the other devices are applied

### Requirement: Active profile tracking
A successful `profiles.load` SHALL set `active_profile` in the `state.get` result (the field defined by mvp-02) to the loaded profile's name. Any later successful `state.*` mutation, and deleting that profile, SHALL clear it, so that `state.get` omits `active_profile`. Saving a profile SHALL NOT set it. `active_profile` SHALL NOT be persisted, so it is absent after a daemon restart.

#### Scenario: Load sets the active profile
- **WHEN** a client loads profile `gaming` and then calls `state.get`
- **THEN** the result has `active_profile: "gaming"`

#### Scenario: Later change clears it
- **WHEN** profile `gaming` is active and a client calls `state.set_color` on any device
- **THEN** a following `state.get` has no `active_profile`

#### Scenario: Failed load keeps the previous value
- **WHEN** profile `gaming` is active and loading profile `broken` fails with `invalid_params`
- **THEN** `state.get` still reports `active_profile: "gaming"`

### Requirement: List profiles
`profiles.list {}` SHALL return `{profiles:[...]}` with every `*.toml` file in the profiles directory, sorted by name. Each entry has `name` and `modified` (as fixed by mvp-02), plus `device_count` and `valid`. A file that cannot be parsed SHALL still be listed, with `valid: false` and an `error` message. A missing profiles directory SHALL yield an empty list.

#### Scenario: List with one broken file
- **WHEN** the profiles directory holds `gaming.toml` (valid) and `work.toml` (invalid TOML)
- **THEN** `profiles.list` returns both, `work` has `valid: false` and an error, and the call succeeds

### Requirement: Delete profile
`profiles.delete {name}` SHALL delete the profile file and send `profile.changed` with `action: "deleted"`. Deleting a missing profile SHALL fail with `not_found`. Deleting SHALL NOT change the current device state.

#### Scenario: Delete existing
- **WHEN** a user runs `lightsmith profile delete gaming`
- **THEN** `profiles\gaming.toml` no longer exists, the device state is unchanged, and the exit code is 0

#### Scenario: Delete missing
- **WHEN** a user runs `lightsmith profile delete nosuch`
- **THEN** the error code is `not_found`, and the exit code is 3

### Requirement: Profile capability advertisement
A daemon with this change SHALL install a profile store and include `profiles` in the `daemon.hello` capabilities, so `profiles.*` no longer fail with `unsupported`.

#### Scenario: Hello advertises profiles
- **WHEN** a client completes `daemon.hello` with a daemon from this change
- **THEN** `capabilities` contains `profiles`, and `profiles.list` succeeds

### Requirement: Profile change notifications
The daemon SHALL send a `profile.changed` notification `{name, action}`, where action is `saved`, `loaded` or `deleted`, to every client subscribed to profile events, after each successful profile operation. Failed operations SHALL NOT send it.

#### Scenario: Subscriber sees a save
- **WHEN** client A is subscribed to events and client B saves profile `work`
- **THEN** A receives `profile.changed` with `{name: "work", action: "saved"}`

### Requirement: CLI profile commands
The CLI SHALL provide `lightsmith profile list`, `profile load <name>`, `profile save <name> [--force] [--selector <sel>]` and `profile delete <name>`. They map to the `profiles.*` methods (`--force` sends `overwrite: true`), support `--json`, and never prompt. `profile save` with `--standalone` SHALL fail with a usage error (exit 2), because a standalone process has no persisted desired state to snapshot.

#### Scenario: JSON profile list
- **WHEN** a user runs `lightsmith --json profile list`
- **THEN** stdout is a `lightsmith.v1` success envelope whose `data` is the `profiles.list` result, and the exit code is 0

#### Scenario: Standalone profile load
- **WHEN** a user runs `lightsmith --standalone profile load gaming` with no daemon running and `gaming` exists in the standalone data directory
- **THEN** the profile is applied in-process to the present devices, and the command exits 0 (animated effects stop when the process exits)

#### Scenario: Standalone profile save rejected
- **WHEN** a user runs `lightsmith --standalone profile save gaming`
- **THEN** the command exits 2, and the hint says to save profiles through the daemon
