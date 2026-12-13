# Spec Delta

## Purpose

Keeps one writer per physical device when both a native driver and an SDK bridge can reach it,
with rules simple enough to explain.

## ADDED Requirements

### Requirement: The `[bridges]` section
`config.toml` SHALL accept a table `[bridges.<name>]` for each bridge name (`icue`, `chroma`,
`logitech`, `gamesense`, `aura`, `mysticlight`) with `prefer` (`"native"` or `"bridge"`,
default `"native"`), `skip` and `include` (arrays of device-name globs, default empty), and for
`icue` and `mysticlight` only `library` (the absolute path of the SDK DLL). Unknown bridge names, unknown keys and wrong
types SHALL produce config warnings and fall back to the defaults.

#### Scenario: Unknown value
- **WHEN** `[bridges.icue] prefer = "both"` is set
- **THEN** a config warning is reported and `prefer` is `native`

### Requirement: Exact matches are one device
When a bridge device carries a USB vendor and product id and a native device has the same ids,
the daemon SHALL publish only one of the two: the native device with `prefer = "native"`, the
bridge device with `prefer = "bridge"`.

#### Scenario: Same ids, native preferred
- **WHEN** the iCUE bridge offers a device with usb `1b1c:1b2d` and a native device `hid:1b1c:1b2d:...` exists
- **THEN** the bridge device is `suppressed` and `bridge.status` names the native device

### Requirement: Native drivers win by default
With `prefer = "native"` and no exact match, a bridge device SHALL be published only when no native
device that an enabled native driver claims exists, in any status, whose USB vendor id is one of
the bridge's vendor ids and whose kind is in the same kind group (design D4). The momentary status
of the native device SHALL NOT matter; a device only a switched-off driver claims SHALL NOT count.

#### Scenario: Keyboard driven natively
- **WHEN** a native Corsair keyboard exists and the iCUE bridge offers a keyboard without USB ids
- **THEN** the bridge keyboard is `suppressed`

#### Scenario: Native device busy
- **WHEN** that native keyboard is `busy` because the vendor app holds it
- **THEN** the bridge keyboard stays `suppressed`, and the native device's hint names `[bridges.icue] prefer = "bridge"`

#### Scenario: Native driver switched off
- **WHEN** a native Corsair keyboard is published as `unsupported` because its experimental driver is not enabled, and only `sdk_icue` is enabled
- **THEN** the iCUE bridge keyboard is published

#### Scenario: Kind known before the open
- **WHEN** a native device of the brand has not opened yet and its driver knows from enumeration that it is a mouse
- **THEN** it suppresses only bridge devices in the mouse kind group

#### Scenario: No native device of that kind
- **WHEN** the iCUE bridge offers a cooler and no native device with vendor id `1b1c` is in the cooler's kind group
- **THEN** the bridge cooler is published

### Requirement: A brand can be handed to its bridge
With `prefer = "bridge"`, once the bridge has been `ok` with at least one device for 10 seconds,
the daemon SHALL close and remove native devices on the `hid` bus whose USB vendor id is one of the
bridge's vendor ids, SHALL NOT open such devices, and SHALL publish the bridge's devices. It SHALL
give the brand back to native drivers 30 seconds after the bridge stopped being `ok` or the host
was detached.

#### Scenario: Bridge preferred
- **WHEN** `[bridges.chroma] prefer = "bridge"` is set, the Chroma bridge has been `ok` for 10 seconds and a Razer mouse has a native driver enabled
- **THEN** the native mouse device is removed and the Chroma bridge's mouse device is published

#### Scenario: Short outage
- **WHEN** the host is killed and attaches again 5 seconds later
- **THEN** the native mouse device is not published in between

#### Scenario: Bridge lost
- **WHEN** the host stays away for more than 30 seconds
- **THEN** the native mouse device is published again

### Requirement: Single bridge devices can be skipped or forced
A bridge device whose name matches a glob in that bridge's `skip` list SHALL NOT be published and
SHALL be listed by `bridge.status` as `skipped`. A bridge device whose name matches a glob in
`include` (and none in `skip`) SHALL be published whatever the two requirements above say.

#### Scenario: Skip by name
- **WHEN** `[bridges.icue] skip = ["*Vengeance*"]` is set and the bridge offers "Vengeance RGB PRO"
- **THEN** that device is not published

#### Scenario: Include by name
- **WHEN** `[bridges.icue] include = ["*K100*"]` is set and a native Corsair keyboard exists
- **THEN** the bridge device named "K100 RGB" is published

### Requirement: Ownership follows device changes
The daemon SHALL re-evaluate ownership on every attach, on every rescan and whenever a native
device of a bridge's brand is added or removed, and SHALL remove a bridge device that became
suppressed before queuing another frame for it.

#### Scenario: Native device appears later
- **WHEN** a bridge keyboard is published and a native keyboard of the brand is added (prefer `native`)
- **THEN** the bridge keyboard is removed and listed as `suppressed`
