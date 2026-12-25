# Spec Delta

## ADDED Requirements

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
