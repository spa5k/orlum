# Spec Delta

## Purpose

One bridge driver per vendor SDK, each off by default, each loading the SDK from the user's own
install at run time.

## ADDED Requirements

### Requirement: Seven bridge drivers, experimental
Lightsmith SHALL provide the bridge drivers `sdk_icue`, `sdk_chroma`, `sdk_logitech`,
`sdk_gamesense`, `sdk_aura`, `sdk_mysticlight` and `sdk_wooting`. Each SHALL be `experimental` and
SHALL be gated by `[drivers]` exactly like any other driver.

#### Scenario: Default configuration
- **WHEN** `config.toml` has no `[drivers]` section
- **THEN** `bridge.config` reports every bridge as not enabled and the host loads no SDK

#### Scenario: One bridge enabled
- **WHEN** `[drivers] enable = ["sdk_chroma"]` is set
- **THEN** `bridge.config` reports only `chroma` as enabled

### Requirement: SDKs are loaded from the user's install
A bridge SHALL load its vendor library only by absolute path from the vendor's install location
(found through the registry or the vendor's documented folder), or reach the vendor's documented
local endpoint. It SHALL NOT search the current directory or `PATH`, and Lightsmith SHALL NOT ship
vendor libraries.

#### Scenario: Library missing
- **WHEN** the vendor library is not at the vendor's install location
- **THEN** the bridge reports `app_missing` and no library is loaded

### Requirement: Devices map onto the device model
Each bridge SHALL offer its devices with a Lightsmith kind, a name, the vendor and zones: a matrix
zone where the SDK addresses a fixed grid, otherwise one linear zone with one LED per SDK light.
SDK device types with no matching kind SHALL map to `other`.

#### Scenario: iCUE keyboard
- **WHEN** the iCUE SDK reports a device of type keyboard with 110 LEDs
- **THEN** the bridge offers a device of kind `keyboard` with one zone of 110 LEDs in the SDK's LED order

#### Scenario: Chroma device classes
- **WHEN** the Chroma REST session is open
- **THEN** the bridge offers one device per Chroma device class it could open, with the class's documented grid

### Requirement: Bridges carry colours only and give control back
A bridge SHALL call only the SDK functions that connect, list devices, take control, set colours
and release control. It SHALL NOT call functions that save profiles, change device settings or
update firmware. On `release`, on host exit and on daemon shutdown it SHALL release control so the
vendor application resumes its own lighting.

#### Scenario: Host exit
- **WHEN** the host receives Ctrl+C
- **THEN** every connected bridge releases control and disconnects before the process exits

### Requirement: Layouts and requests are checked without a vendor app
Struct layouts used for vendor libraries SHALL be checked against the documented sizes in unit
tests, and HTTP request bodies SHALL be checked against golden JSON. Tests SHALL NOT load a
vendor library or contact a vendor endpoint.

#### Scenario: Golden request
- **WHEN** the Chroma backend builds a keyboard frame for a known colour grid
- **THEN** the JSON body equals the golden body in the test
