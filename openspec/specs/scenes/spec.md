# scenes Specification

## Purpose

Turns profiles into "scenes" for people: a readable name, an icon, an order and a colour
preview, switchable from anywhere, while every wire name and saved file stays compatible.

## Requirements

### Requirement: People see one word, profile
User-facing text in the CLI help, the UI and the docs SHALL call a saved look a "profile". IPC method names,
notification names, wire field names, the capability `scene_meta`, the icon id `scene`, the `profiles\` folder, profile
file names and MCP tool names SHALL NOT change, and existing clients and profile files SHALL keep working unmodified.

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
Each valid `profiles.list` entry SHALL include `preview: {colors, lights_on, look?}` where `colors` is 1 to 16 `#rrggbb`
strings representing the saved lighting with brightness applied, and `lights_on` is false when every saved device is
off. `look: {source, brightness}` SHALL be present exactly when every lit device is saved with the same source. Effect
sources SHALL be sampled with the daemon's own effect implementation. Computing previews SHALL NOT write to any device.

#### Scenario: Static scene
- **WHEN** a profile sets every device to static `#ff0000` at brightness 1.0
- **THEN** its preview colours are all `#ff0000` and `lights_on` is true

#### Scenario: Lights-off scene
- **WHEN** every device in a profile has source `off`
- **THEN** its preview is `{colors: ["#000000"], lights_on: false}`

#### Scenario: Effect scene
- **WHEN** a profile uses `gradient` from `#ff0000` to `#0000ff`
- **THEN** the preview colours run from red to blue

#### Scenario: One look for every light
- **WHEN** a profile has `fire` on two devices and a third one off
- **THEN** its preview has `look.source` with the effect id `fire`

#### Scenario: Different looks
- **WHEN** a profile has `fire` on one device and a static colour on another
- **THEN** its preview has no `look`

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

### Requirement: Profile CLI commands
The CLI SHALL provide `orlum profile list`, `load <name>`, `save <name>`, `edit <name>` and `delete <name>`. `edit` SHALL
accept `--display-name`, `--icon`, `--order` and `--clear <field>` and call `profiles.set_meta`; `save` SHALL accept the
first three. Every form SHALL also work as `orlum scene ...` with the same arguments, exit codes and output.

#### Scenario: Same JSON as profile
- **WHEN** `orlum --json scene list` and `orlum --json profile list` run against the same daemon
- **THEN** their stdout is identical

#### Scenario: Edit
- **WHEN** a user runs `orlum profile edit evening --display-name "Evening" --icon moon`
- **THEN** the profile's metadata is updated and the command exits 0

#### Scenario: Unknown icon
- **WHEN** `--icon` is not a documented icon id
- **THEN** the command exits 2 with `invalid_params` and the hint lists the valid ids

#### Scenario: Daemon without scene metadata
- **WHEN** `profile edit` runs against a daemon whose hello capabilities lack `scene_meta`
- **THEN** it exits 8 with `unsupported`

### Requirement: Ready-made profiles are added only on request
`profiles.add` SHALL write the named ready-made profiles for every light connected now. It SHALL NOT write to any device
or change the active profile. Existing profiles of those names SHALL be skipped unless `overwrite` is true, and an
unknown name SHALL fail the whole call. `orlum profile add [<name>...] [--all] [--force]` SHALL do the same from the
command line. Neither the daemon nor any installer SHALL create profiles on its own.

#### Scenario: First use
- **WHEN** no profiles exist and the user runs `orlum profile add fireplace`
- **THEN** the profile `fireplace` exists and the lights show the same as before

#### Scenario: Existing scene kept
- **WHEN** `work` already exists and `--force` is not given
- **THEN** `work` is unchanged and the result lists it as skipped

#### Scenario: Unknown name
- **WHEN** a client adds `ocean` and `volcano`
- **THEN** the call fails with `not_found`, the hint lists the names, and `ocean` is not created

#### Scenario: No lighting devices
- **WHEN** no lighting device is connected
- **THEN** the command exits 3 with `not_found` and creates nothing

### Requirement: MCP wording
The MCP tools `load_profile` and `save_profile` SHALL keep their names and schemas. The description of `load_profile`
SHALL say that it also fits when the user speaks of a look or a scene, and its `not_found` hint SHALL list each existing
profile's name with its display name when one is set.

#### Scenario: Agent asked for a scene by display name
- **WHEN** an agent calls `load_profile` with `name: "Movie night"` and one profile has that display name
- **THEN** the profile is applied

#### Scenario: Unknown scene
- **WHEN** an agent calls `load_profile` with `name: "party"` and no profile has that name or display name
- **THEN** the tool fails with `not_found` and the hint shows each profile, such as `evening ("Evening")`

### Requirement: Load a scene by display name
`profiles.load` SHALL accept a profile name or, when no profile has that name, the display name
of exactly one scene, ignoring case. `profiles.save`, `profiles.set_meta` and `profiles.delete`
SHALL accept profile names only.

#### Scenario: Display name
- **WHEN** the scene `film` has the display name "Movie night" and a client loads `movie night`
- **THEN** `film` is applied and becomes the active profile

#### Scenario: Name wins
- **WHEN** a scene is named `work` and another has the display name "Work"
- **THEN** loading `Work` applies the scene named `work`

#### Scenario: Two scenes with the same display name
- **WHEN** two scenes have the display name a client loads
- **THEN** the call fails with `invalid_params` and the hint lists both names

### Requirement: List of ready-made profiles
The daemon SHALL advertise the capability `ready_made_profiles` and return the ready-made profiles from
`profiles.ready_made`, each with its name, display name, description, icon, source and brightness. `orlum profile add`
without a name SHALL print that list.

#### Scenario: Listing
- **WHEN** a user runs `orlum profile add`
- **THEN** it prints every ready-made profile and marks those the user already has
