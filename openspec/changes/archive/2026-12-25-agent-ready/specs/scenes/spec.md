# scenes

## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: MCP wording
The MCP tools `load_profile` and `save_profile` SHALL keep their names and schemas.
Their descriptions SHALL state that a profile is what the app calls a scene, and the
`not_found` hint of `load_profile` SHALL list each existing profile's name with its
display name when one is set.

#### Scenario: Agent asked for a scene by display name
- **WHEN** an agent calls `load_profile` with `name: "Movie night"` and one scene has that display name
- **THEN** the scene is applied

#### Scenario: Unknown scene
- **WHEN** an agent calls `load_profile` with `name: "party"` and no scene has that name or display name
- **THEN** the tool fails with `not_found` and the hint shows each scene, such as `evening ("Evening")`
