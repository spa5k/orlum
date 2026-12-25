# virtual-devices Specification

## Purpose

Provides fake lighting devices that behave like real ones (zones, modes, pacing, failures) and record everything written to them. Development, CI and every later change's integration tests can then run without hardware.

## Requirements

### Requirement: Virtual bus
The drivers crate SHALL provide a bus named `virtual` and a detector for it, enabled by a default cargo feature. The bus SHALL enumerate one candidate per configured virtual device, in configuration order. Its detector SHALL open every virtual candidate.

#### Scenario: Detection yields configured devices
- **WHEN** detection runs on the virtual bus with the default device set
- **THEN** exactly 7 devices open, in order: strip, keyboard, 4 DIMMs, mouse

#### Scenario: Disabled bus yields nothing
- **WHEN** the virtual configuration has `enabled = false`
- **THEN** the virtual bus enumerates no candidates

### Requirement: Default virtual device set
When enabled without a device list, the virtual bus SHALL provide:
- a 60-LED resizable linear `led_strip`, range 1..=300
- a 104-key `keyboard` with one matrix zone (exactly 104 mapped cells)
- 4 `dram` devices, each with one 8-LED linear zone
- a `mouse` with one single-LED zone

All use vendor `Orlum` and output format `rgb`.

#### Scenario: Strip shape
- **WHEN** the default strip's description is read
- **THEN** it has kind `led_strip`, one linear zone of 60 LEDs, the resizable-zones cap, and resizable range 1..=300

#### Scenario: Keyboard shape
- **WHEN** the default keyboard's description is read
- **THEN** it has kind `keyboard`, one matrix zone whose map has exactly 104 non-empty cells covering LED indices 0..=103, and an LED count of 104

#### Scenario: DIMM set
- **WHEN** the default DRAM devices are listed
- **THEN** there are 4, each with kind `dram` and 8 LEDs, and with distinct ids

#### Scenario: Mouse shape
- **WHEN** the default mouse's description is read
- **THEN** it has kind `mouse` and one single zone with 1 LED

### Requirement: Stable virtual device ids
A virtual device id SHALL be `virtual:0000:<pid4>:<serial>`. The pid is 0001 for strips, 0002 for keyboards, 0003 for DRAM and 0004 for mice. The serial is the configured `serial`, or `<kind-short><n>` with n the 0-based ordinal among devices of that kind (`strip`, `kbd`, `dimm`, `mouse`). Ids MUST be identical across restarts with the same configuration.

#### Scenario: Default ids
- **WHEN** the default set is enumerated
- **THEN** the ids are `virtual:0000:0001:strip0`, `virtual:0000:0002:kbd0`, `virtual:0000:0003:dimm0` through `virtual:0000:0003:dimm3`, and `virtual:0000:0004:mouse0`

#### Scenario: Ids stable across restarts
- **WHEN** the virtual bus is enumerated twice from the same configuration
- **THEN** both enumerations produce identical ids in identical order

#### Scenario: Duplicate configured serial rejected
- **WHEN** two configured devices of the same kind share serial `desk`
- **THEN** configuration validation fails with code `invalid_params`, naming the duplicate id

### Requirement: Virtual configuration table
The virtual bus SHALL be configured by a `[virtual]` TOML table:
- `enabled`: default false.
- `devices`: optional array of tables. Each has `kind` (`strip`, `keyboard`, `dram`, `mouse`) and optional `serial`, `name`, `leds` (strips only, default 60, within 1..=300), `format` (`rgb` or `rgbw`, strips only), `direct` (default true), `min_frame_interval_ms` (default 16), `keepalive_ms`, `open_delay_ms` (default 0), `write_latency_ms` (default 0) and `fault`.

#### Scenario: Custom device list
- **WHEN** `[virtual]` sets `enabled = true` and `devices` lists one strip with `leds = 144` and `format = "rgbw"`
- **THEN** exactly one device opens, with one 144-LED zone and output format `rgbw`

#### Scenario: Empty table defaults
- **WHEN** `[virtual]` sets only `enabled = true`
- **THEN** the default device set is used

#### Scenario: Unknown key rejected
- **WHEN** a device entry contains `colour = "red"`
- **THEN** parsing fails with code `invalid_params`, naming the unknown key

#### Scenario: LED count out of range
- **WHEN** a strip entry sets `leds = 0` or `leds = 301`
- **THEN** parsing fails with code `invalid_params`, stating the range 1–300

#### Scenario: LEDs on a non-strip
- **WHEN** a keyboard entry sets `leds = 50`
- **THEN** parsing fails with code `invalid_params`

#### Scenario: Unknown kind
- **WHEN** a device entry sets `kind = "fan"`
- **THEN** parsing fails with code `invalid_params`, listing the valid virtual kinds

### Requirement: Virtual hardware modes
Every virtual device SHALL support direct frames and expose hardware modes: `Direct`, `Static` (1 color), `Breathing` (speed 0..=100, 1..=2 colors) and `Rainbow` (speed 0..=100, directions left/right). The keyboard SHALL also expose `Wave` (speed 0..=100, directions left/right/up/down). Only the keyboard SHALL support save-to-flash. A device configured with `direct = false` SHALL lack the direct cap and the `Direct` mode, and SHALL reject every frame write with `unsupported`.

#### Scenario: Mode change recorded
- **WHEN** mode `Breathing` is set on the strip with speed 40 and colors `#ff0000`, `#0000ff`
- **THEN** the call succeeds, and the recording contains that mode change with those settings

#### Scenario: Invalid mode settings
- **WHEN** mode `Rainbow` is set with speed 101
- **THEN** the call fails with code `invalid_params`, and nothing is recorded

#### Scenario: Mode index out of range
- **WHEN** mode index 9 is set on the mouse
- **THEN** the call fails with code `not_found`

#### Scenario: Save to flash unsupported
- **WHEN** save-to-flash is called on a DIMM
- **THEN** the call fails with code `unsupported`

#### Scenario: Save to flash on keyboard
- **WHEN** save-to-flash is called on the keyboard
- **THEN** the call succeeds and is recorded

#### Scenario: Device without Direct mode
- **WHEN** a strip configured with `direct = false` is opened and a frame is written to it
- **THEN** its modes start with `Static`, its caps lack direct frames, and the write fails with code `unsupported`

### Requirement: Virtual zone resize
A virtual strip SHALL support resizing its zone within its range. Resizing SHALL update the device description. Later frames must then match the new LED count.

#### Scenario: Resize then write
- **WHEN** the default strip is resized to 30 and a 30-color frame is written
- **THEN** both calls succeed, the description reports 30 LEDs, and the recorded frame has 30 colors

#### Scenario: Old frame length after resize
- **WHEN** the strip is resized to 30 and then a 60-color frame is written
- **THEN** the write fails with code `invalid_params`

#### Scenario: Resize keyboard
- **WHEN** a resize is requested on the keyboard
- **THEN** the call fails with code `unsupported`

### Requirement: Frame and event recording
Each virtual device SHALL record every successful frame (colors and a monotonic timestamp), mode change, resize, save and close. Tests can read the recording through a handle obtained from its device id, even while the device is owned by another thread. Each device SHALL keep only the newest 4096 events.

#### Scenario: Frame recorded verbatim
- **WHEN** a frame is written to the mouse with color `#123456`
- **THEN** the recording's last event is a frame with exactly that one color

#### Scenario: Recording bounded
- **WHEN** 5000 frames are written to one device
- **THEN** the recording holds exactly the newest 4096 events

#### Scenario: Recording handle for unknown id
- **WHEN** a recording handle is requested for an id that no virtual device has
- **THEN** the request fails with code `not_found`

#### Scenario: Recording from another thread
- **WHEN** a device is moved to a worker thread, and the test thread reads its recording after frames are written
- **THEN** the test thread sees those frames

### Requirement: Virtual pacing hints
A virtual device SHALL report its configured `min_frame_interval_ms` (default 16 ms) and optional `keepalive_ms` in its description, unchanged. It SHALL NOT throttle or reject writes itself, so that the engine's pacing can be observed from recorded timestamps. To simulate slow hardware, opening SHALL block for `open_delay_ms` and each write, mode change, resize or save SHALL block for `write_latency_ms` before completing.

#### Scenario: Pacing reported
- **WHEN** a strip is configured with `min_frame_interval_ms = 33` and `keepalive_ms = 1000`
- **THEN** its description reports a 33 ms min frame interval and a 1000 ms keepalive

#### Scenario: Slow open
- **WHEN** a strip is configured with `open_delay_ms = 3000` and detection runs
- **THEN** opening that strip takes at least 3 s, and detection still returns it

#### Scenario: Slow writes
- **WHEN** a strip is configured with `write_latency_ms = 500` and a frame is written
- **THEN** the write returns after at least 500 ms, and the recorded frame's timestamp is taken when it completes

#### Scenario: Keepalive shorter than frame interval
- **WHEN** a device sets `min_frame_interval_ms = 50` and `keepalive_ms = 20`
- **THEN** configuration validation fails with code `invalid_params`

### Requirement: Fault injection
A virtual device entry SHALL accept `fault`, where every injected failure has code `device_io`:
- `open_fails`: open fails.
- `write_fails`: every frame write fails.
- `{ write_fails_after = N }`: writes succeed N times, then fail.
- `{ write_fails_next = N }`: the first N writes fail, then writes succeed (a transient failure).

Write counts SHALL be kept per device id for the process lifetime, so a reopen does not reset them. Failed writes MUST NOT be recorded as frames, only as error events.

#### Scenario: Open failure
- **WHEN** detection runs with one strip set to `fault = "open_fails"` and the default other devices
- **THEN** that strip appears as a detection failure with code `device_io`, and the other devices open

#### Scenario: Write fails after N
- **WHEN** a device with `fault = { write_fails_after = 2 }` receives 3 frames
- **THEN** the first two succeed and are recorded, and the third fails with code `device_io` and is recorded as an error event

#### Scenario: Transient failure recovers across reopen
- **WHEN** a device with `fault = { write_fails_next = 2 }` gets a write that fails, is closed and reopened, and then gets two more writes
- **THEN** the first write after reopening fails with code `device_io`, and the second succeeds and is recorded as a frame

### Requirement: RGBW virtual output
A virtual strip with `format = "rgbw"` SHALL report output format `rgbw`, accept only RGBW frames, and record the RGBW values it receives.

#### Scenario: RGBW frame accepted
- **WHEN** an RGBW frame of the correct length is written to an RGBW strip
- **THEN** the write succeeds, and the recording holds the RGBW values

#### Scenario: RGB frame to RGBW strip
- **WHEN** an RGB frame is written to an RGBW strip
- **THEN** the write fails with code `invalid_params`
