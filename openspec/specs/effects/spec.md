# effects Specification

## Purpose

Software lighting effects rendered by Orlum itself. This covers the effect
contract and its typed parameters, the built-in effects, the auto-generated spatial
layout that lets one effect span several devices, the engine's render loop, and the
IPC and CLI surface used to list and apply effects.

## Requirements

### Requirement: Effect parameter specifications
Every effect SHALL describe its parameters as a list of typed parameter specs (`ParamSpec`, defined in `orlum-core` together with `ParamValue` and `EffectInfo`). Each spec has a key, a label, a default, and one of these types: `color`, `color_list` (with min/max length), `number` (with min, max, step and an optional unit), `enum` (with options) or `bool`. Clients SHALL be able to build controls from these specs alone.

#### Scenario: Number parameter spec is fully described
- **WHEN** a client reads the `rainbow-wave` effect's parameter specs
- **THEN** the `period_s` parameter has type `number`, a numeric min, max, step and default, and the default lies within [min, max]

#### Scenario: Enum parameter lists its options
- **WHEN** a client reads the `rainbow-wave` effect's parameter specs
- **THEN** the `direction` parameter has type `enum` with options `left`, `right`, `up` and `down`, and a default that is one of them

### Requirement: Parameter validation
The engine SHALL validate every supplied parameter against the effect's specs before applying anything. Unknown keys, wrong types, numbers outside [min, max], enum values not in the options, and color lists outside the allowed length SHALL be rejected with `invalid_params`, and no device state SHALL change. Numbers within range SHALL be rounded to the nearest step. Omitted parameters SHALL take their defaults.

#### Scenario: Parameter out of range
- **WHEN** a client calls `state.set_effect` with effect_id `breathing` and `period_s = 500` while that spec's max is 30
- **THEN** the call fails with error code `invalid_params`, the message names `period_s` and the allowed range 0.5–30, and no device's source changes

#### Scenario: Unknown parameter key
- **WHEN** a client calls `state.set_effect` with effect_id `static` and a parameter `speed`
- **THEN** the call fails with `invalid_params` naming the unknown key `speed`, and the hint lists the valid keys

#### Scenario: Omitted parameters use defaults
- **WHEN** a client calls `state.set_effect` with effect_id `rainbow-wave` and no params
- **THEN** the call succeeds, and `state.get` reports every `rainbow-wave` parameter at its default value

#### Scenario: String values are coerced by type
- **WHEN** a client sends the parameter `color = "warm white"` (a string) for the `static` effect
- **THEN** the engine parses it using the shared color input grammar and accepts it. An unparseable color string fails with `invalid_params`.

### Requirement: Effect rendering contract
An effect SHALL render one linear-light f32 RGB value per LED position, given the elapsed effect time and the LED positions of every device in its group. Rendering SHALL be deterministic: the same parameters, time and positions SHALL produce the same output. Each effect SHALL declare whether it is animated (its output changes with time).

#### Scenario: Deterministic output
- **WHEN** an effect instance renders twice with identical parameters, time and positions
- **THEN** both outputs are bit-identical

#### Scenario: Non-animated effect declares itself static
- **WHEN** a client lists effects
- **THEN** `static` reports `animated: false`, and `gradient` reports `animated: false` when its `speed` is 0 and `animated: true` otherwise

### Requirement: Built-in effects
The engine SHALL ship these built-in effects with stable ids: `static` (one color), `breathing` (a color fading between full and `min_level` over `period_s`), `spectrum-cycle` (all LEDs cycling hue together over `period_s`), `rainbow-wave` (hue varying along the layout and moving over time, with `period_s`, `wavelength` and `direction`) and `gradient` (2–8 colors interpolated across the layout in Oklab, with `direction` and `speed`).

#### Scenario: Rainbow wave spans the layout
- **WHEN** `rainbow-wave` with `wavelength = 1.0` and `direction = right` renders at t = 0 over a layout of several devices
- **THEN** the hue rises monotonically from the leftmost LED to the rightmost LED and covers one full hue cycle across the whole layout

#### Scenario: Gradient interpolates in Oklab
- **WHEN** `gradient` with colors `#ff0000` and `#0000ff` and `direction = horizontal` renders
- **THEN** the leftmost LED is red, the rightmost is blue, and the midpoint equals the Oklab midpoint of the two colors converted to linear RGB (within 1/255 after quantization)

#### Scenario: Breathing respects minimum level
- **WHEN** `breathing` with `min_level = 0.2` renders over one full period
- **THEN** the darkest frame's scale is 0.2 (±0.01) of the color, and the brightest is 1.0 (±0.01)

### Requirement: Effect listing
`effects.list {}` SHALL return `{effects:[EffectInfo]}` (the shape fixed by mvp-02, with the core `EffectInfo`) with every available effect. Each entry has `id`, `name` and `params` (its full `ParamSpec` list), plus `description` and the `animated` flag for default parameters. The result SHALL be stable across calls within one daemon version. A daemon with this change SHALL install the effect provider and include `state.effect` and `effects` in the `daemon.hello` capabilities.

#### Scenario: List all built-ins
- **WHEN** a client calls `effects.list`
- **THEN** `effects` contains exactly the ids `static`, `breathing`, `spectrum-cycle`, `rainbow-wave` and `gradient`, each with a non-empty `params` array (`static` has at least `color`)

#### Scenario: Hello advertises effects
- **WHEN** a client completes `daemon.hello` with a daemon from this change
- **THEN** `capabilities` contains `state.effect` and `effects`

### Requirement: Applying an effect to a selector
`state.set_effect {selector, effect_id, params?, brightness?, wait?}` SHALL set the source of every device the selector matches to `Effect{effect_id, params}` and emit `state.changed` for each changed device. The optional `brightness` is mvp-02's desired-state brightness (0.0–1.0), applied by its worker. The result SHALL be the per-device mutation result: a device that cannot run the effect is `skipped` with a `code` and `message`, and a busy or offline device is `deferred`.

#### Scenario: Apply rainbow wave to all devices
- **WHEN** a client calls `state.set_effect` with selector `all` and effect_id `rainbow-wave`, and every present device supports Direct mode
- **THEN** every present device's source becomes `Effect{effect_id: "rainbow-wave", params}`, no device has outcome `skipped`, and the devices start receiving frames within two render ticks

#### Scenario: Effect with half brightness
- **WHEN** a client applies `static` with color `#ffffff` and `brightness = 0.5` to one RGB device
- **THEN** the device's entry has brightness 0.5, and the device receives 188 on each 8-bit channel (scaled in linear light by mvp-02's worker)

#### Scenario: Unknown effect id
- **WHEN** a client calls `state.set_effect` with effect_id `plasma`
- **THEN** the call fails with error code `not_found`, the hint suggests `orlum effect list`, and no device state changes

#### Scenario: Selector matches nothing
- **WHEN** a client calls `state.set_effect` with selector `name:"*Nonexistent*"`
- **THEN** the call fails with `not_found`, as for any selector that matches no device

### Requirement: Direct mode is required for effects
Software effects SHALL only run on devices whose capabilities include Direct mode. If none of the matched devices supports Direct mode, the call SHALL fail with `unsupported` (CLI exit 8). If only some do, the effect SHALL apply to those, and the others SHALL be reported with outcome `skipped` and code `unsupported`.

#### Scenario: Single device without Direct mode
- **WHEN** a client applies `rainbow-wave` to the exact id of a device that only has hardware modes
- **THEN** the call fails with error code `unsupported`, the message names the device, the hint suggests `orlum mode`, and `orlum effect apply` exits with code 8

#### Scenario: Mixed selector
- **WHEN** a client applies `spectrum-cycle` to `all`, and one of three devices lacks Direct mode
- **THEN** the call succeeds, two devices run the effect, and the third has outcome `skipped` with code `unsupported`

### Requirement: Effects apply to whole devices
In this release an effect source SHALL cover a whole device. A `zone:` selector passed to `state.set_effect` SHALL be rejected with `unsupported`, and the hint SHALL say that effects apply to whole devices.

#### Scenario: Zone selector rejected
- **WHEN** a client calls `state.set_effect` with selector `zone:hid:1532:0084:abc/Logo`
- **THEN** the call fails with `unsupported`, and no state changes

### Requirement: Effect groups
Devices whose sources have the same effect id and the same normalized parameters SHALL share one effect instance, one layout and one effect clock, so that a spatial effect flows across them. When a device joins or leaves a group, the group's layout SHALL be rebuilt without resetting its clock.

#### Scenario: Second apply extends the wave
- **WHEN** `rainbow-wave` with default params runs on device A, and a client then applies `rainbow-wave` with default params to device B
- **THEN** A and B form one group, the layout spans both devices, and A's animation phase continues without a jump in time

#### Scenario: Device unplugged from a group
- **WHEN** one device of a three-device `rainbow-wave` group is removed
- **THEN** the remaining two devices keep animating, and the layout is rebuilt over those two

### Requirement: Auto-generated layout
Each group SHALL get a layout giving every LED a position (x, y) in [0, 1]². Devices SHALL sit left to right in equal-width cells, ordered by `effects.layout_order` in config.toml, then by ascending device id. A device's zones SHALL stack top to bottom in its cell. A Linear zone is one row of evenly spaced LEDs, a Matrix zone keeps its grid (making the device 2-D), and a Single zone sits at the center.

#### Scenario: Two strips side by side
- **WHEN** a group contains two Linear-zone devices with ids `a` < `b`, 10 LEDs each, and no `layout_order`
- **THEN** all of `a`'s LED x positions are smaller than all of `b`'s, LED x increases with LED index within each strip, and all y positions are equal

#### Scenario: Matrix keeps rows and columns
- **WHEN** a group contains one device with a 4×3 Matrix zone
- **THEN** LEDs in the same matrix column share an x position, LEDs in the same row share a y position, and row 0 has the smallest y

#### Scenario: Single-zone device
- **WHEN** a group contains a device with one Single zone
- **THEN** that LED is at the horizontal center of the device's cell

#### Scenario: Configured order wins
- **WHEN** config.toml sets `effects.layout_order = ["b", "a"]`
- **THEN** device `b` occupies the leftmost cell, even though `a` < `b`

#### Scenario: Layout is stable
- **WHEN** the same set of devices is laid out twice, even in a different arrival order
- **THEN** both layouts are identical

### Requirement: Render tick
The effect host SHALL render all animated groups once per tick at `effects.fps` (default 60, allowed 1–240). It SHALL hand each device its slice of the frame through the device's latest-frame slot. Ticks SHALL be scheduled against absolute deadlines. Missed ticks SHALL be skipped, not queued.

#### Scenario: Default rate
- **WHEN** one animated effect runs for 10 seconds with default config
- **THEN** the host renders 600 ± 12 frames

#### Scenario: Overrun drops ticks
- **WHEN** a render tick takes longer than the tick interval
- **THEN** the host skips the missed deadlines and renders at the next future deadline, and no backlog of frames is sent to any device

### Requirement: Idle when no animation is needed
The effect host SHALL perform no periodic wakeups while no device has an `Effect` source. A group whose effect is not animated SHALL be rendered once, when it is created, its parameters change or its layout changes, and SHALL NOT be re-rendered on ticks.

#### Scenario: Static scene costs nothing
- **WHEN** every device has an `Off`, `Static` or `HardwareMode` source for 10 seconds
- **THEN** the effect host's render counter does not increase, and its thread is blocked waiting for commands

#### Scenario: Static effect renders once
- **WHEN** the `static` effect is applied to two devices and 5 seconds pass
- **THEN** exactly one frame per device is produced for that group

### Requirement: CLI effect list
`orlum effect list` SHALL print every effect id, name and parameter summary. With `--json` it SHALL print the `effects.list` result in the standard `orlum.v1` success envelope.

#### Scenario: JSON listing
- **WHEN** a user runs `orlum --json effect list`
- **THEN** stdout is `{"schema":"orlum.v1","ok":true,"data":{"effects":[...]}}`, `data.effects` contains the five built-in effects with their params, and the exit code is 0

### Requirement: CLI effect apply
`orlum effect apply <effect> <selector> [--param k=v]... [--brightness B]` SHALL call `state.set_effect` with `<effect>` as `effect_id` and `--brightness` (0.0–1.0) as `brightness`. Each `--param` value SHALL be passed as a string and coerced by the engine according to the parameter type. A `--param` without `=` SHALL be a usage error (exit 2). Exit codes SHALL follow the standard mapping and the per-device result rule.

#### Scenario: Apply with params
- **WHEN** a user runs `orlum effect apply breathing kind:keyboard --param color=ff0080 --param period_s=3`
- **THEN** every keyboard's source becomes `breathing` with that color and period, and the exit code is 0

#### Scenario: Out-of-range param exit code
- **WHEN** a user runs `orlum effect apply rainbow-wave all --param period_s=0`
- **THEN** stderr carries an error envelope with code `invalid_params`, and the exit code is 2

#### Scenario: Unknown effect exit code
- **WHEN** a user runs `orlum effect apply plasma all`
- **THEN** the error code is `not_found`, and the exit code is 3

### Requirement: Standalone effect run
`orlum --standalone effect run <effect> <selector> [--param k=v]... [--brightness B]` SHALL apply the effect in-process and block, rendering frames, until it receives Ctrl+C. Then it SHALL stop rendering, release hardware ownership and exit 0. `effect run` without `--standalone`, and `effect apply` with `--standalone`, SHALL fail with a usage error (exit 2) whose hint names the right command.

#### Scenario: Run until interrupted
- **WHEN** a user runs `orlum --standalone effect run rainbow-wave all` with no daemon running and presses Ctrl+C after 5 seconds
- **THEN** frames are rendered for those 5 seconds, the process exits with code 0, and the hardware-owner mutex is released

#### Scenario: Daemon holds ownership
- **WHEN** a user runs `orlum --standalone effect run rainbow-wave all` while the Orlum service (or `orlumd run`) holds the hardware-owner mutex
- **THEN** the command fails with `ownership_conflict`, and the exit code is 7

#### Scenario: Apply in standalone is rejected
- **WHEN** a user runs `orlum --standalone effect apply rainbow-wave all`
- **THEN** the command fails with exit code 2, and the hint suggests `orlum --standalone effect run`

### Requirement: Effect performance budget
With about 500 LEDs across several devices running `rainbow-wave` at 60 fps, the effect host SHALL use less than 1% of total CPU on a typical 4+ core desktop. Rendering plus slicing one frame of 500 LEDs SHALL take at most 150 µs in the benchmark suite.

#### Scenario: Benchmark budget
- **WHEN** the `criterion` effect benchmarks run in release mode with 500 LEDs across 5 virtual devices
- **THEN** the median full-tick time (render, brightness and slice handoff) for every built-in effect is at most 150 µs

#### Scenario: Process CPU budget
- **WHEN** `orlumd run --virtual` runs `rainbow-wave` at 60 fps on 500 virtual LEDs for 30 seconds on a 4+ core machine
- **THEN** the daemon's process CPU time is below 1% of the available CPU time over that window

### Requirement: More built-in effects
Besides the first five, the engine SHALL ship the effects `color-fade`, `heartbeat`, `candle`, `fire`, `aurora`, `rain`,
`twinkle`, `ripple`, `comet`, `scanner`, `stripes`, `color-wipe` and `confetti` with these stable ids. Each SHALL have
defaults that look right without any parameter, and SHALL show some light at the moment it starts. Changing any
parameter SHALL change what it renders.

#### Scenario: Applied without parameters
- **WHEN** a client applies `fire` with no parameters
- **THEN** the lights show red, orange and yellow flames that are brightest at the bottom

#### Scenario: Listed
- **WHEN** a client calls `effects.list`
- **THEN** it returns 18 effects, the first five in the same order as before

### Requirement: No effect flashes
No built-in effect added by this change SHALL make a light flash more than three times a second, at any setting its parameters allow.

#### Scenario: Fastest setting
- **WHEN** an effect runs at its shortest period in white on black
- **THEN** no light goes from dark to bright and back more than three times in any second

### Requirement: The app's previews match the service
The Windows app SHALL draw the previews of built-in effects with the same result as the service for the same time,
positions and parameters.

#### Scenario: Shared frames
- **WHEN** both test suites render the frames in `crates/orlum-effects/testdata/frames.json`
- **THEN** the app's colours differ from them by at most 1 of 255 per channel
