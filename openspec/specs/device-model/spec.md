# device-model Specification

## Purpose

Defines the shared vocabulary every Orlum component uses to describe lighting devices, colors, targets and failures. It also defines the contracts that drivers implement, so the engine, IPC, CLI, effects and agent layers agree on one model.

## Requirements

### Requirement: sRGB and linear color types
The core library SHALL provide an 8-bit sRGB color (`Rgb`), an 8-bit RGBW color (`Rgbw`) and a linear-light f32 color (`LinearRgb`). It SHALL convert sRGB to linear with the sRGB transfer function. Converting an 8-bit sRGB value to linear and quantizing it back MUST return the original value for all 256 channel values.

#### Scenario: Round trip is lossless
- **WHEN** any `Rgb` value with channels 0..=255 is converted to linear and quantized back to `Rgb`
- **THEN** the result equals the original value

#### Scenario: Linear midpoint is not sRGB midpoint
- **WHEN** `LinearRgb { r: 0.5, g: 0.5, b: 0.5 }` is quantized to `Rgb`
- **THEN** each channel equals 188 (sRGB encoding of 0.5 linear), not 128

#### Scenario: Linear color serializes as a float table
- **WHEN** `LinearRgb { r: 1.0, g: 0.5, b: 0.0 }` is serialized to JSON
- **THEN** the output is `{"r":1.0,"g":0.5,"b":0.0}`

### Requirement: Quantization clamps out-of-range values
Quantizing a linear color SHALL clamp each channel to [0.0, 1.0] before encoding. A NaN channel SHALL be treated as 0.0. Quantization MUST NOT panic for any f32 input.

#### Scenario: Over-range channel clamps to full
- **WHEN** `LinearRgb { r: 3.0, g: -1.0, b: 0.25 }` is quantized
- **THEN** red is 255, green is 0, and blue is the sRGB encoding of 0.25

#### Scenario: NaN channel becomes zero
- **WHEN** a linear color with a NaN green channel is quantized
- **THEN** green is 0 and no panic occurs

### Requirement: RGBW quantization extracts white
Quantizing a linear color to `Rgbw` SHALL move the common component min(r, g, b) into the white channel in linear space, then sRGB-encode all four channels.

#### Scenario: Pure white uses only the white channel
- **WHEN** linear (1.0, 1.0, 1.0) is quantized to RGBW
- **THEN** the result is (0, 0, 0, 255)

#### Scenario: Saturated red has no white
- **WHEN** linear (1.0, 0.0, 0.0) is quantized to RGBW
- **THEN** the result is (255, 0, 0, 0)

### Requirement: Color serialization format
`Rgb` SHALL serialize to and deserialize from a lowercase `"#rrggbb"` string in every serde format (JSON, TOML). Deserializing SHALL accept any input form the color parser accepts.

#### Scenario: Serialize to hex string
- **WHEN** `Rgb { r: 255, g: 0, b: 128 }` is serialized to JSON
- **THEN** the output is `"#ff0080"`

#### Scenario: Deserialize rejects garbage
- **WHEN** the JSON string `"#ggg"` is deserialized as `Rgb`
- **THEN** deserialization fails with an error message naming the invalid input

### Requirement: Hex color input
The color parser SHALL accept `#rgb`, `#rrggbb` and bare `rrggbb`, case-insensitively, with surrounding whitespace ignored. Bare 3-digit hex MUST be rejected. Any other length or a non-hex digit MUST be rejected with code `invalid_params`.

#### Scenario: Short hex expands
- **WHEN** `#F08` is parsed
- **THEN** the result is `#ff0088`

#### Scenario: Bare six-digit hex
- **WHEN** `ff0080` is parsed
- **THEN** the result is `#ff0080`

#### Scenario: Bare three-digit hex rejected
- **WHEN** `abc` is parsed
- **THEN** parsing fails with code `invalid_params`, and the hint lists the accepted color forms

#### Scenario: Wrong hex length rejected
- **WHEN** `#ff00` is parsed
- **THEN** parsing fails with code `invalid_params`

### Requirement: Functional and named color input
The color parser SHALL accept `rgb(...)` and `hsl(...)` in CSS comma or space syntax, and all CSS named colors, case-insensitively. Any alpha component other than fully opaque MUST be rejected. Any other CSS function (for example `hwb`, `lab`, `oklch`) MUST be rejected with code `invalid_params`.

#### Scenario: rgb function
- **WHEN** `rgb(255, 0, 128)` is parsed
- **THEN** the result is `#ff0080`

#### Scenario: hsl function
- **WHEN** `hsl(120, 100%, 50%)` is parsed
- **THEN** the result is `#00ff00`

#### Scenario: Named color
- **WHEN** `RebeccaPurple` is parsed
- **THEN** the result is `#663399`

#### Scenario: Out-of-range rgb component rejected
- **WHEN** `rgb(300, 0, 0)` is parsed
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Translucent color rejected
- **WHEN** `rgb(255 0 0 / 50%)` is parsed
- **THEN** parsing fails with code `invalid_params`, and the message says transparency is not supported

#### Scenario: Unsupported function rejected
- **WHEN** `oklch(0.7 0.1 200)` is parsed
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Unknown name rejected
- **WHEN** `blurple` is parsed
- **THEN** parsing fails with code `invalid_params`

### Requirement: Kelvin and off color input
The color parser SHALL accept a color temperature written as an integer followed by `k` or `K` (for example `2700k`), from 1000 K to 40000 K inclusive. It SHALL map that temperature to an sRGB color of the blackbody white point. It SHALL accept `off` as black (`#000000`).

#### Scenario: Warm white is warm
- **WHEN** `2700k` is parsed
- **THEN** red is 255, and blue is less than green, which is less than red

#### Scenario: Daylight is near white
- **WHEN** `6600k` is parsed
- **THEN** every channel is at least 245

#### Scenario: Off is black
- **WHEN** `OFF` is parsed
- **THEN** the result is `#000000`

#### Scenario: Kelvin out of range
- **WHEN** `500k` or `50000k` is parsed
- **THEN** parsing fails with code `invalid_params`, and the hint states the 1000k–40000k range

#### Scenario: Empty input
- **WHEN** an empty or whitespace-only string is parsed
- **THEN** parsing fails with code `invalid_params`

### Requirement: Device identifier format
A `DeviceId` SHALL have the form `<bus>:<vid4>:<pid4>:<discriminator>`:
- bus matches `[a-z][a-z0-9_]{0,15}` and is not `all`, `kind`, `name` or `zone`.
- vid4 and pid4 are exactly 4 hex digits, stored lowercase.
- The discriminator matches `[A-Za-z0-9._-]{1,64}`, optionally followed by `#<n>`, where n is a decimal ≥ 2 without leading zeros. The first identical sibling has no suffix; the next get `#2`, `#3`, …

#### Scenario: Valid id round-trips
- **WHEN** `hid:1b1c:1b2d:ABC123` is parsed and formatted
- **THEN** the formatted string equals the input

#### Scenario: Uppercase vid/pid normalized
- **WHEN** `hid:1B1C:1B2D:x` is parsed
- **THEN** the id equals `hid:1b1c:1b2d:x`

#### Scenario: Sibling ordinal accepted
- **WHEN** `usb:0b05:1872:3f9a0c11d2e4#2` is parsed
- **THEN** parsing succeeds, with ordinal 2

#### Scenario: Malformed ids rejected
- **WHEN** any of `hid:1b1c:x`, `hid:1b1c1:1b2d:x`, `HID:1b1c:1b2d:x`, `hid:1b1c:1b2d:a/b`, `hid:1b1c:1b2d:x#1` or `kind:1b1c:1b2d:x` is parsed
- **THEN** parsing fails with code `invalid_params`

### Requirement: Network device identifiers
The `DeviceId` grammar SHALL admit network ids of the form `net:0000:0000:<mac12>` (a discovered device's MAC as 12 lowercase hex digits) and `net:0000:0000:h<hash>` (a manually configured device's lowercase hex hash).

#### Scenario: Network ids accepted
- **WHEN** `net:0000:0000:a8032a112233` or `net:0000:0000:h3f9a0c11d2e4` is parsed
- **THEN** parsing succeeds, with bus `net` and the discriminator unchanged

### Requirement: Stable discriminator derivation
The core library SHALL derive a discriminator from a serial number when the serial is valid discriminator text. Otherwise, it SHALL derive it from a stable hash of the raw identifying bytes (serial, container ID or port chain), rendered as 12 lowercase hex characters. The hash MUST be identical across runs, platforms and compiler versions.

#### Scenario: Clean serial used verbatim
- **WHEN** a discriminator is derived from serial `A1B2-C3`
- **THEN** the discriminator is `A1B2-C3`

#### Scenario: Unsafe serial is hashed
- **WHEN** a discriminator is derived from serial `AB/12 34`
- **THEN** the discriminator is 12 lowercase hex characters, and equals the value pinned in the test suite

#### Scenario: Hash is deterministic
- **WHEN** the same container ID bytes are hashed in two separate processes
- **THEN** both produce the same discriminator

#### Scenario: Hashed network discriminator
- **WHEN** a hashed network discriminator is derived from the host string `wled-desk.local`
- **THEN** it is `h` followed by the same 12 lowercase hex characters as the stable hash of those bytes, and `net:0000:0000:` plus it is a valid `DeviceId`

### Requirement: Device kinds
The core library SHALL define these device kinds, each with a snake_case name used in serialization and in selectors: `motherboard`, `dram`, `gpu`, `keyboard`, `mouse`, `mousepad`, `headset`, `cooler`, `fan_hub`, `led_strip`, `light`, `speaker`, `other`.

#### Scenario: Kind parses from snake_case
- **WHEN** `fan_hub` is parsed as a device kind
- **THEN** the result is the fan hub kind

#### Scenario: Unknown kind rejected
- **WHEN** `toaster` is parsed as a device kind
- **THEN** parsing fails with code `invalid_params`, and the hint lists every valid kind

### Requirement: Device status
The core library SHALL define `DeviceStatus` with the values `ok`, `offline`, `busy`, `access_denied`, `unsupported` and `error`, and a device status record pairing a `status` with an optional human-readable `hint`. Device records published by later changes SHALL use this type. When deserializing, an unrecognized status string from a newer peer SHALL become `error` rather than failing, and the original string SHALL be kept in the hint when no hint was given.

#### Scenario: Status serializes as snake_case
- **WHEN** a status record with `access_denied` and hint `run as administrator` is serialized to JSON
- **THEN** the output is `{"status":"access_denied","hint":"run as administrator"}`

#### Scenario: Hint omitted when absent
- **WHEN** a status record with `ok` and no hint is serialized to JSON
- **THEN** the output is `{"status":"ok"}`

#### Scenario: Unknown status from a newer peer
- **WHEN** `{"status":"sleeping"}` is deserialized as a status record
- **THEN** the status is `error` and the hint mentions `sleeping`

### Requirement: Wire enums are snake_case
Every enum in the core library that appears in serialized data (device kind, device status, zone shape, output format, direction, source kind, parameter type and error code) SHALL serialize as a lowercase snake_case string, and the same string SHALL be accepted when parsing.

#### Scenario: Enum casing
- **WHEN** the device kind fan hub, the zone shape matrix, the output format RGBW and the direction up are serialized to JSON
- **THEN** they are `"fan_hub"`, `"matrix"`, `"rgbw"` and `"up"`

### Requirement: LED positions
The core library SHALL define `LedPos { x: f32, y: f32 }` (origin top-left, +y down), serialized as `{"x":..,"y":..}`. It is used both for an LED's local position inside its zone and for positions on an effect layout. Both coordinates MUST be finite.

#### Scenario: Position serializes as a table
- **WHEN** `LedPos { x: 1.5, y: 0.0 }` is serialized to JSON
- **THEN** the output is `{"x":1.5,"y":0.0}`

### Requirement: Zone shapes and LED layout
A zone SHALL have a name, a shape (`single`, `linear` or `matrix`) and an ordered list of LEDs, each with a name and a local position (`LedPos`):
- A single zone has exactly one LED at (0, 0).
- By default, LED i of a linear zone is at (i, 0), in LED-pitch units.
- A matrix zone has width w, height h and a w×h cell map. Each cell is empty or holds a distinct LED index. LED positions are their cell coordinates.

#### Scenario: Linear positions
- **WHEN** a linear zone with 3 LEDs is constructed
- **THEN** the LED positions are (0, 0), (1, 0) and (2, 0)

#### Scenario: Matrix map index out of range
- **WHEN** a matrix zone is constructed whose map references LED index 10 but only 10 LEDs exist
- **THEN** construction fails with code `invalid_params`

#### Scenario: Matrix map duplicate index
- **WHEN** a matrix zone is constructed whose map references the same LED index in two cells
- **THEN** construction fails with code `invalid_params`

#### Scenario: Matrix map size mismatch
- **WHEN** a 4×2 matrix zone is constructed with a map of 7 cells
- **THEN** construction fails with code `invalid_params`

#### Scenario: Single zone with two LEDs
- **WHEN** a single zone is constructed with 2 LEDs
- **THEN** construction fails with code `invalid_params`

### Requirement: Driver-supplied LED positions
A linear zone MAY be built from driver-supplied positions, one per LED (for example lamp positions normalized to 0..1). The positions SHALL be kept exactly, every coordinate MUST be finite, and such a zone is not resizable.

#### Scenario: Driver-supplied positions kept
- **WHEN** a linear zone is constructed from the positions (0.0, 0.0), (0.5, 0.25) and (1.0, 1.0)
- **THEN** the zone has 3 LEDs with exactly those positions, and it has no resizable range

#### Scenario: Non-finite position rejected
- **WHEN** a linear zone is constructed from positions that include a NaN coordinate
- **THEN** construction fails with code `invalid_params`

### Requirement: Resizable zones
A zone MAY declare an inclusive resizable LED-count range. Only linear zones may be resizable. Resizing SHALL accept a length inside the range and regenerate the LED list and positions. It SHALL reject a length outside the range with `invalid_params`, and reject any resize of a non-resizable zone with `unsupported`.

#### Scenario: Resize within range
- **WHEN** a linear zone with range 1..=300 and 60 LEDs is resized to 120
- **THEN** the zone has 120 LEDs at positions (0, 0) through (119, 0)

#### Scenario: Resize below range
- **WHEN** that zone is resized to 0
- **THEN** resizing fails with code `invalid_params`, the hint states the range 1–300, and the zone is unchanged

#### Scenario: Resize above range
- **WHEN** that zone is resized to 301
- **THEN** resizing fails with code `invalid_params`, and the zone is unchanged

#### Scenario: Resize a fixed zone
- **WHEN** a zone without a resizable range is resized
- **THEN** resizing fails with code `unsupported`

#### Scenario: Resizable matrix rejected
- **WHEN** a matrix zone is constructed with a resizable range
- **THEN** construction fails with code `invalid_params`

### Requirement: Device description
`DeviceInfo` SHALL carry:
- id, kind, vendor, name, location and optional serial
- an ordered zone list with unique non-empty names
- hardware modes, and caps
- `min_frame_interval`, and an optional `keepalive_interval` not shorter than `min_frame_interval`

A device frame is all zones' LEDs concatenated in zone order.

#### Scenario: LED count and zone offsets
- **WHEN** a device has zones of 8, 60 and 1 LEDs
- **THEN** its LED count is 69, and the zone offsets are 0, 8 and 68

#### Scenario: Duplicate zone names rejected
- **WHEN** a `DeviceInfo` with two zones named `Strip` is validated
- **THEN** validation fails with code `invalid_params`

#### Scenario: Keepalive shorter than frame interval rejected
- **WHEN** a `DeviceInfo` with a 16 ms min frame interval and a 10 ms keepalive is validated
- **THEN** validation fails with code `invalid_params`

#### Scenario: Zone lookup by name
- **WHEN** a zone is looked up by a name that does not exist on the device
- **THEN** the lookup fails with code `not_found`

### Requirement: Capabilities
`Caps` SHALL state whether a device supports:
- direct (streamed) frames and per-LED color
- hardware brightness and resizable zones
- save-to-flash and hardware modes

It SHALL also state the output color format (`rgb` or `rgbw`). When a device supports direct frames and has hardware modes, mode index 0 MUST be named `Direct`.

#### Scenario: Direct mode first
- **WHEN** a `DeviceInfo` with the direct cap whose mode 0 is `Static` is validated
- **THEN** validation fails with code `invalid_params`

#### Scenario: Output format serialized
- **WHEN** caps with output format RGBW are serialized
- **THEN** the format field is `"rgbw"`

### Requirement: Hardware mode parameters
Each `ModeInfo` SHALL have a name and `ModeParams` describing the parameters it accepts:
- an optional speed range and an optional brightness range
- a color slot count range
- the allowed directions

Mode settings SHALL be validated against the params. A value outside its range, too few or too many colors, or an unlisted direction MUST fail with `invalid_params`.

#### Scenario: Valid settings
- **WHEN** settings with speed 50 are validated against a mode with speed range 0..=100
- **THEN** validation succeeds

#### Scenario: Speed out of range
- **WHEN** settings with speed 150 are validated against that mode
- **THEN** validation fails with code `invalid_params`, and the message names the speed parameter and its range

#### Scenario: Speed on a mode without speed
- **WHEN** settings with a speed are validated against a mode with no speed range
- **THEN** validation fails with code `invalid_params`

#### Scenario: Too many colors
- **WHEN** 3 colors are given to a mode accepting 1..=2 colors
- **THEN** validation fails with code `invalid_params`

### Requirement: Desired-state source
Each device's desired state SHALL be exactly one `Source`:
- `off`
- `static` with `colors`
- `hardware_mode` with `mode_name` and `params` (the mode settings)
- `effect` with `effect_id` and `params`, a map of `ParamValue`s
- `external` (reserved, not produced in the MVP)

It SHALL serialize as a table tagged by a snake_case `kind` field, in JSON and TOML. Any source may replace any other.

#### Scenario: Static source serializes
- **WHEN** `Source::Static` with the single color `#ff0000` is serialized to JSON
- **THEN** the output is `{"kind":"static","colors":["#ff0000"]}`

#### Scenario: Hardware mode and effect field names
- **WHEN** a `hardware_mode` source for mode `Breathing` and an `effect` source for `rainbow-wave` are serialized to JSON
- **THEN** the first has the keys `kind` (`"hardware_mode"`), `mode_name` and `params`, the second has `kind` (`"effect"`), `effect_id` and `params`, and neither has a `type` or `mode` key

#### Scenario: TOML round trip
- **WHEN** a `hardware_mode` source with mode `Breathing`, speed 40 and two colors is serialized to TOML and parsed back
- **THEN** the result equals the original

#### Scenario: Unknown source kind rejected
- **WHEN** `{"kind":"disco"}` is deserialized as a `Source`
- **THEN** deserialization fails

#### Scenario: Effect source round trip
- **WHEN** an `effect` source with effect id `breathing` and params `color = #ff0080` and `period_s = 3` is serialized to TOML and parsed back
- **THEN** the result equals the original, with `color` still a color value

### Requirement: Effect parameter wire types
The core library SHALL define the effect wire types shared by IPC, client and effects:
- `ParamValue`: bool, number (f64), color (`Rgb`), color list, or enum (a string).
- `ParamSpec`: `key`, `label`, optional `description`, `default`, and a flattened `type`: `color`, `color_list` (`min_len`, `max_len`), `number` (`min`, `max`, `step`, `unit?`), `enum` (`options`) or `bool`.
- `EffectInfo`: `id`, `name`, `description`, `animated`, `params`.

#### Scenario: Number spec JSON shape
- **WHEN** a `number` spec with key `period_s`, label `Period`, min 0.5, max 30, step 0.1, unit `s` and default 4 is serialized to JSON
- **THEN** the object has `"key":"period_s"`, `"label":"Period"`, `"type":"number"`, `"min":0.5`, `"max":30.0`, `"step":0.1`, `"unit":"s"` and `"default":4.0`

#### Scenario: Effect info round trip
- **WHEN** an `EffectInfo` for `rainbow-wave` with a number and an enum parameter is serialized to JSON and parsed back
- **THEN** the result equals the original

### Requirement: Parameter value serialization
`ParamValue` SHALL serialize untagged: a color as `"#rrggbb"`, a color list as an array of those, a number as a number, an enum value as a string. When deserializing, a string in `#rrggbb` form SHALL become a color and any other string an enum value. An array SHALL become a color list only if every element is accepted by the color parser.

#### Scenario: Untagged parameter values
- **WHEN** the JSON values `true`, `3`, `"#ff0080"`, `"left"` and `["red","#0000ff"]` are deserialized as `ParamValue`
- **THEN** they become a bool, a number, a color, an enum value, and a color list of `#ff0000` and `#0000ff`

#### Scenario: Mixed array rejected
- **WHEN** `["#ff0000", 3]` is deserialized as a `ParamValue`
- **THEN** deserialization fails

### Requirement: Parameter spec consistency
A `ParamSpec` SHALL be checkable for self-consistency: min ≤ max, step > 0, non-empty enum options, min_len ≤ max_len, and a default of the matching type within those bounds. Checking a supplied value against a spec is not part of this library.

#### Scenario: Inconsistent spec rejected
- **WHEN** a `number` spec with min 0, max 10 and default 20 is checked
- **THEN** the check fails with code `invalid_params`, naming the key and the range

#### Scenario: Empty enum rejected
- **WHEN** an `enum` spec with no options is checked
- **THEN** the check fails with code `invalid_params`

### Requirement: Source validation against a device
A source SHALL be checkable against a `DeviceInfo`:
- A static source must have 1 color (fill) or exactly the device's LED count.
- A hardware mode must name one of the device's modes, and its settings must validate.
- `external` is rejected in the MVP.

#### Scenario: Fill color accepted
- **WHEN** a static source with 1 color is checked against a 69-LED device
- **THEN** the check succeeds

#### Scenario: Wrong color count rejected
- **WHEN** a static source with 5 colors is checked against a 69-LED device
- **THEN** the check fails with code `invalid_params`, and the message states 1 or 69 colors are required

#### Scenario: Unknown mode name
- **WHEN** a hardware mode source naming `Lightning` is checked against a device without that mode
- **THEN** the check fails with code `not_found`

#### Scenario: External rejected
- **WHEN** an `external` source is checked
- **THEN** the check fails with code `unsupported`

### Requirement: Selector grammar
A selector list SHALL be one or more selectors separated by commas, with surrounding whitespace ignored. A selector is one of:
- `all`
- `kind:<kind>`
- `name:<value>`
- `zone:<device-id>/<value>`
- an exact device id

A value is either bare text with no comma, or double-quoted text with `\"` and `\\` escapes. Parsing SHALL NOT consult any device list. Resolving a parsed list against devices (a union, failing with `not_found` when nothing matches) is the engine's job, not the parser's.

#### Scenario: Union of selectors
- **WHEN** `kind:keyboard, name:"*Trident, Z*"` is parsed
- **THEN** the result is two selectors: kind keyboard, and the name glob `*Trident, Z*`

#### Scenario: Zone selector with device id
- **WHEN** `zone:virtual:0000:0001:strip0/Main` is parsed
- **THEN** the result is a zone selector for device `virtual:0000:0001:strip0` and zone `Main`

#### Scenario: Bare device id
- **WHEN** `hid:1b1c:1b2d:ABC123` is parsed as a selector
- **THEN** the result is a device-id selector

#### Scenario: Canonical form round-trips
- **WHEN** a parsed selector list is formatted and parsed again
- **THEN** the second parse equals the first

### Requirement: Selector grammar errors
Selector parsing SHALL fail with code `invalid_params` and a message giving the offending selector and its position when:
- the input or one element is empty
- the kind is unknown, or the name value is empty
- a zone selector lacks `/` or a zone name, or has an invalid device id
- a quote is unterminated
- the text is neither a reserved form nor a valid device id

#### Scenario: Empty input
- **WHEN** an empty string is parsed as a selector list
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Trailing comma
- **WHEN** `all,` is parsed
- **THEN** parsing fails with code `invalid_params`, and the message identifies element 2 as empty

#### Scenario: Unknown kind
- **WHEN** `kind:toaster` is parsed
- **THEN** parsing fails with code `invalid_params`, and the hint lists the valid kinds

#### Scenario: Zone without zone name
- **WHEN** `zone:virtual:0000:0001:strip0` or `zone:virtual:0000:0001:strip0/` is parsed
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Unterminated quote
- **WHEN** `name:"Trident` is parsed
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Unrecognized selector
- **WHEN** `keyboard` is parsed
- **THEN** parsing fails with code `invalid_params`, and the hint suggests `kind:keyboard`

### Requirement: Name glob semantics
A `name:` value SHALL be a glob where `*` matches any run of characters (including none), `?` matches exactly one character, and every other character matches itself case-insensitively. The whole name must match.

#### Scenario: Star glob matches
- **WHEN** the glob `*trident*` is tested against `G.Skill Trident Z5 RGB`
- **THEN** it matches

#### Scenario: Anchored match
- **WHEN** the glob `Trident` is tested against `G.Skill Trident Z5 RGB`
- **THEN** it does not match

### Requirement: Stable error codes
The core library SHALL define one error type carrying a code, a human message, an optional hint and an optional machine-readable reason (for example `untrusted_server` or `timeout`). The codes are `invalid_params`, `usage`, `not_found`, `daemon_unavailable`, `permission_denied`, `device_io`, `ownership_conflict`, `unsupported`, `already_exists`, `rate_limited` and `internal`. Each code SHALL have a stable snake_case string and a fixed CLI exit code.

#### Scenario: Exit code mapping
- **WHEN** the exit code is requested for each error code
- **THEN** `invalid_params` and `usage` map to 2, `not_found` to 3, `daemon_unavailable` to 4, `permission_denied` to 5, `device_io` to 6, `ownership_conflict` to 7, `unsupported` to 8, `already_exists` to 9, `rate_limited` to 10, and `internal` to 1

#### Scenario: Reason carried
- **WHEN** a `permission_denied` error is built with reason `untrusted_server`
- **THEN** its code is `permission_denied`, its reason is `untrusted_server`, and its exit code is 5

#### Scenario: Code string round trip
- **WHEN** each code is converted to its string and parsed back
- **THEN** the same code results

#### Scenario: Unknown code string
- **WHEN** the string `exploded` is parsed as an error code
- **THEN** the result is `internal`, so newer peers never crash older ones

### Requirement: Driver device contract
A live device SHALL expose its description and accept, all from one owning thread:
- a mode change by index with settings
- a direct frame in the device's output format (one color per LED)
- a zone resize, save-to-flash, and close

Resize and save default to `unsupported`. A frame whose length differs from the LED count MUST be rejected with `invalid_params` without device I/O.

#### Scenario: Frame length mismatch
- **WHEN** a 10-color frame is written to a device with 69 LEDs
- **THEN** the write fails with code `invalid_params`, and nothing is sent to the transport

#### Scenario: Default unsupported operations
- **WHEN** save-to-flash is called on a device that does not implement it
- **THEN** the call fails with code `unsupported`

### Requirement: Detector and bus contract
A bus SHALL enumerate candidates. Each bus SHALL have an explicit, ordered, static table of detectors, which perform a cheap match and then an optional open. Detection SHALL give each candidate to the first matching detector only. It SHALL collect opened devices and per-candidate failures, and one failure MUST NOT stop the others.

#### Scenario: First match wins
- **WHEN** two detectors in a bus table both match a candidate
- **THEN** only the earlier detector's open is called

#### Scenario: Open failure isolated
- **WHEN** detection runs on 3 candidates and opening the second fails with `device_io`
- **THEN** the result holds 2 devices and 1 failure, recording that candidate, the detector name and the error

#### Scenario: Unmatched candidate ignored
- **WHEN** no detector matches a candidate
- **THEN** that candidate yields neither a device nor a failure

#### Scenario: Bus scan failure
- **WHEN** a bus scan itself fails
- **THEN** detection reports a failure for that bus and still processes the other buses

### Requirement: Device id for failed opens
A detector MAY report the device id a candidate would have, from enumeration data alone. A detection failure SHALL carry that id when the detector reports one, so the engine can still list the device with a non-`ok` status.

#### Scenario: Failure carries the id
- **WHEN** a detector that reports id `hid:1b1c:1b2d:ABC123` for a candidate fails to open it with `device_io`
- **THEN** the detection failure for that candidate carries the id `hid:1b1c:1b2d:ABC123`

#### Scenario: No id reported
- **WHEN** a detector that does not report ids fails to open a candidate
- **THEN** the detection failure has no device id, and still records the candidate, detector name and error

### Requirement: Transport recording for golden tests
Drivers SHALL perform byte I/O through a transport abstraction with output report write, feature report send/get, and read with timeout. A recording transport SHALL log every operation with its exact bytes, return scripted responses, and compare the log to a golden file, printing a hex diff on mismatch.

#### Scenario: Golden match
- **WHEN** a driver under test writes bytes equal to its golden file
- **THEN** the golden comparison passes

#### Scenario: Golden mismatch shows diff
- **WHEN** one byte differs from the golden file
- **THEN** the comparison fails, and the message shows the operation index, the byte offset and the expected and actual hex

#### Scenario: Scripted read exhausted
- **WHEN** a driver reads more responses than were scripted
- **THEN** the read fails with code `device_io`
