# Spec Delta

## Purpose

Keeps exactly one writer per physical device when both a native driver and an SDK bridge can
reach it.

## ADDED Requirements

### Requirement: The `[bridges]` section
`config.toml` SHALL accept a table `[bridges.<name>]` for each bridge name (`icue`, `chroma`,
`logitech`, `gamesense`, `aura`, `mysticlight`, `wooting`) with `prefer` (`"native"` or
`"bridge"`, default `"native"`) and `skip` (array of device-name globs, default empty). Unknown
bridge names, unknown keys and wrong types SHALL produce config warnings and fall back to the
defaults.

#### Scenario: Unknown value
- **WHEN** `[bridges.icue] prefer = "both"` is set
- **THEN** a config warning is reported and `prefer` is `native`

### Requirement: Native drivers win by default
With `prefer = "native"`, a bridge device SHALL NOT be published while a native device with status
`ok` matches it. A native device matches when it has the bridge device's USB vendor and product id
if the bridge device has them, and otherwise when its USB vendor id is one of the bridge's vendor
ids and its kind equals the bridge device's kind. A native device whose status is not `ok` SHALL
NOT suppress a bridge device.

#### Scenario: Keyboard driven natively
- **WHEN** a native Corsair keyboard device is `ok` and the iCUE bridge offers a keyboard
- **THEN** the bridge keyboard is not published and `bridge.status` lists it as `suppressed` with the native device's id

#### Scenario: Vendor app holds the device
- **WHEN** the native device for the same keyboard is `busy`
- **THEN** the bridge keyboard is published

#### Scenario: No native driver
- **WHEN** the iCUE bridge offers a cooler and no native device has vendor id `1b1c` and kind `cooler`
- **THEN** the bridge cooler is published

### Requirement: A bridge can be preferred per brand
With `prefer = "bridge"`, while the host is live and that bridge is `ok`, native drivers SHALL NOT
open HID devices whose USB vendor id is one of the bridge's vendor ids, and SHALL close and remove
such devices that are already open. They SHALL be opened again on the next rescan after the bridge
stops being `ok` or the host is lost.

#### Scenario: Bridge preferred
- **WHEN** `[bridges.chroma] prefer = "bridge"` is set, the Chroma bridge is `ok` and a Razer mouse has a native driver enabled
- **THEN** the native mouse device is removed and the Chroma bridge's mouse device is published

#### Scenario: Bridge lost
- **WHEN** the host is then killed
- **THEN** after the next rescan the native mouse device is published again

### Requirement: Single bridge devices can be skipped
A bridge device whose name matches a glob in that bridge's `skip` list SHALL NOT be published and
SHALL be listed by `bridge.status` as `skipped`.

#### Scenario: Skip by name
- **WHEN** `[bridges.icue] skip = ["*Vengeance*"]` is set and the bridge offers "Vengeance RGB PRO"
- **THEN** that device is not published

### Requirement: No device is written by two drivers
At no time SHALL the daemon hold an open native device and a published bridge device that match
each other under the rules above.

#### Scenario: Native device appears later
- **WHEN** a bridge keyboard is published and its native twin becomes `ok` after a rescan (prefer `native`)
- **THEN** the bridge keyboard is removed before the next frame is queued for it
