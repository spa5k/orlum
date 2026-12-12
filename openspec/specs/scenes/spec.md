# scenes Specification

## Purpose

Turns profiles into "scenes" for people: a readable name, an icon, an order and a colour
preview, switchable from anywhere, while every wire name and saved file stays compatible.

## Requirements

### Requirement: Scene is a user-facing name only
User-facing text in the CLI help, the UI and the docs SHALL call a saved profile a
"scene". IPC method names, notification names, wire field names, the `profiles\` folder,
profile file names and MCP tool names SHALL NOT change, and existing clients and profile
files SHALL keep working unmodified.

#### Scenario: Old client
- **WHEN** a client built before this change calls `profiles.list` and `profiles.load`
- **THEN** both behave as before and the client ignores the new optional fields

#### Scenario: Old profile file
- **WHEN** a profile file without a `[meta]` table exists
- **THEN** it lists and loads as before, with no display name, icon or order

### Requirement: Scene metadata
A profile file MAY contain a `[meta]` table with `display_name` (1–48 characters, no
control characters), `icon` (one of the documented icon ids) and `order` (integer). The
daemon SHALL return these as optional fields of each `profiles.list` entry, sorted by
`order` then `name` with entries lacking `order` last. `daemon.hello` capabilities SHALL
include `scene_meta`.

#### Scenario: Listed with metadata
- **WHEN** `evening.toml` has `display_name = "Evening"`, `icon = "moon"`, `order = 20`
- **THEN** its `profiles.list` entry carries those three fields

#### Scenario: Invalid metadata in a file
- **WHEN** a profile file has an `icon` that is not a documented id
- **THEN** the profile still lists and loads, the `icon` field is omitted, and the daemon logs a warning

### Requirement: profiles.set_meta method
The daemon SHALL provide `profiles.set_meta {name, display_name?, icon?, order?}`. A
field that is present SHALL be set, a field that is `null` SHALL be cleared, and an
absent field SHALL be left unchanged. It SHALL return the updated profile summary and
emit `profile.changed` with action `updated`. It SHALL NOT change the profile's saved
sources or the active profile.

#### Scenario: Set a display name
- **WHEN** a client calls `profiles.set_meta {name: "work", display_name: "Work"}`
- **THEN** the result's `display_name` is `Work`, the file's `[meta]` table is updated, and subscribers receive `profile.changed`

#### Scenario: Clear an icon
- **WHEN** a client calls it with `icon: null`
- **THEN** the icon is removed and the other metadata is unchanged

#### Scenario: Unknown profile
- **WHEN** `name` does not exist
- **THEN** the call fails with `not_found` and the hint lists existing names

#### Scenario: Bad value
- **WHEN** `display_name` is empty after trimming or longer than 48 characters
- **THEN** the call fails with `invalid_params` and nothing is written

#### Scenario: Editing the active scene
- **WHEN** the active profile's metadata is changed
- **THEN** `state.get.active_profile` is unchanged

### Requirement: Metadata on save
`profiles.save` SHALL accept optional `display_name`, `icon` and `order`. When an
existing profile is overwritten and a metadata field is omitted, the stored value SHALL
be kept.

#### Scenario: Re-saving keeps the look
- **WHEN** a client overwrites `work` with `overwrite: true` and no metadata fields
- **THEN** the saved file keeps its previous `[meta]` table

#### Scenario: New scene with metadata
- **WHEN** a client saves a new profile with `display_name: "Movie night"` and `icon: "film"`
- **THEN** the new file contains both and `profiles.list` returns them

### Requirement: Scene previews
Each valid `profiles.list` entry SHALL include `preview: {colors, lights_on}` where
`colors` is 1 to 16 `#rrggbb` strings representing the saved lighting with brightness
applied, and `lights_on` is false when every saved device is off. Effect sources SHALL
be sampled with the daemon's own effect implementation. Computing previews SHALL NOT
write to any device.

#### Scenario: Static scene
- **WHEN** a profile sets every device to static `#ff0000` at brightness 1.0
- **THEN** its preview colours are all `#ff0000` and `lights_on` is true

#### Scenario: Lights-off scene
- **WHEN** every device in a profile has source `off`
- **THEN** its preview is `{colors: ["#000000"], lights_on: false}`

#### Scenario: Effect scene
- **WHEN** a profile uses `gradient` from `#ff0000` to `#0000ff`
- **THEN** the preview colours run from red to blue

#### Scenario: Invalid profile
- **WHEN** a profile file fails validation
- **THEN** its entry has `valid: false` and no `preview`

### Requirement: Current scene contract
The current scene SHALL be the `active_profile` reported by `state.get`. When it is
null, clients SHALL present the lighting as "Custom" and SHALL NOT mark any scene as
current. Switching scenes SHALL be a single `profiles.load` call, and devices reported
`absent` SHALL NOT be presented as errors.

#### Scenario: Manual change after a load
- **WHEN** `work` is loaded and a client then calls `state.set_color`
- **THEN** `active_profile` is null and scene lists mark nothing as current

#### Scenario: Unplugged device
- **WHEN** a scene that includes a disconnected headset is loaded
- **THEN** the result lists it as `absent` and the client reports the switch as successful

### Requirement: scene CLI commands
The CLI SHALL provide `lightsmith scene list`, `scene load <name>`, `scene save <name>`,
`scene delete <name>` with the same arguments, exit codes and `--json` output as the
corresponding `lightsmith profile` commands, which SHALL remain available. It SHALL add
`scene edit <name>` with `--display-name`, `--icon`, `--order` and `--clear <field>`
calling `profiles.set_meta`, and `--display-name`, `--icon`, `--order` on `scene save`.

#### Scenario: Same JSON as profile
- **WHEN** `lightsmith --json scene list` and `lightsmith --json profile list` run against the same daemon
- **THEN** their stdout is identical

#### Scenario: Edit
- **WHEN** a user runs `lightsmith scene edit evening --display-name "Evening" --icon moon`
- **THEN** the scene's metadata is updated and the command exits 0

#### Scenario: Unknown icon
- **WHEN** `--icon` is not a documented icon id
- **THEN** the command exits 2 with `invalid_params` and the hint lists the valid ids

#### Scenario: Daemon without scene metadata
- **WHEN** `scene edit` runs against a daemon whose hello capabilities lack `scene_meta`
- **THEN** it exits 8 with `unsupported`

### Requirement: Starter scenes are created only on request
The CLI SHALL provide `lightsmith scene starter [--force]`, which creates the scenes
`lights-off`, `work`, `evening` and `gaming` with display names, icons and order for the
currently connected lighting devices, and then restores the lighting that was active
before the command ran. Existing scenes of those names SHALL be skipped unless `--force`
is given. Neither the daemon nor any installer SHALL create scenes on its own.

#### Scenario: First use
- **WHEN** no scenes exist and the user runs `lightsmith scene starter`
- **THEN** four scenes exist afterwards and the devices show the same lighting as before

#### Scenario: Existing scene kept
- **WHEN** `work` already exists and `--force` is not given
- **THEN** `work` is unchanged and the result lists it as skipped

#### Scenario: No lighting devices
- **WHEN** no lighting device is connected
- **THEN** the command exits 3 with `not_found` and creates nothing

### Requirement: MCP wording
The MCP tools `load_profile` and `save_profile` SHALL keep their names and schemas.
Their descriptions SHALL state that a profile is what the app calls a scene, and the
`not_found` hint of `load_profile` SHALL list each existing profile's name with its
display name when one is set.

#### Scenario: Agent asked for a scene by display name
- **WHEN** an agent calls `load_profile` with `name: "Evening"` and the profile is named `evening`
- **THEN** the tool fails with `not_found` and the hint shows `evening ("Evening")`
