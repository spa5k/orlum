# key-lighting Specification

## Purpose

Lets clients colour single lights by name and lets the Windows Keyboard page draw the
user's keyboard and paint its keys.

## Requirements

### Requirement: Light selector
The selector grammar SHALL accept `led:<device-id>/<zone>/<led-name>`, matching one light
of the named zone by name, case-insensitively. Zone and light values SHALL use the same
quoting as other selector values. A term matching no light SHALL be `not_found`.
`state.set_color` SHALL set only the named lights and keep the device's other static
colours. Methods that act on whole devices SHALL reject `led:` terms with
`invalid_params`.

#### Scenario: Paint two keys
- **WHEN** a client calls `state.set_color` with selector `led:<kbd>/Keys/W,led:<kbd>/Keys/A` and colour red while the keyboard shows static white
- **THEN** W and A are red and every other key stays white

#### Scenario: Quoted light name
- **WHEN** the selector is `led:<kbd>/Keys/"Numpad /"`
- **THEN** it matches the light named `Numpad /`

#### Scenario: Unknown light
- **WHEN** the selector names a light the zone does not have
- **THEN** the call fails with `not_found`

#### Scenario: Whole-device method
- **WHEN** `state.set_effect` is called with a `led:` selector
- **THEN** it fails with `invalid_params`

### Requirement: Virtual keyboard layouts
A virtual keyboard SHALL accept `layout = "full" | "96" | "tkl" | "75" | "65" | "60"`
(default `full`) and report only that layout's keys, named as in the full layout.

#### Scenario: Tenkeyless
- **WHEN** a virtual keyboard has `layout = "tkl"`
- **THEN** its `Keys` zone has 87 lights and none named `Numpad …`

### Requirement: Keyboard page key painting
The Keyboard page SHALL draw the keyboard in the form factor the device's light names
indicate, colour each drawn key with its light's preview colour, and let the user select
keys (click, drag, groups) and paint them through `led:` selectors. A keyboard with fewer
than 30 recognised key names SHALL keep the catalog picture.

#### Scenario: Paint WASD
- **WHEN** the user chooses the WASD group and picks red
- **THEN** the app calls `state.set_color` with the four keys' `led:` terms and the picture shows them red

#### Scenario: Unknown keyboard
- **WHEN** a keyboard's lights are not named after keys
- **THEN** the page shows the catalog picture and the usual lighting controls
