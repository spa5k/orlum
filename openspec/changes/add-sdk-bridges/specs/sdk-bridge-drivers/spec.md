# Spec Delta

## Purpose

One bridge driver per vendor SDK, each off by default, each loading the SDK from the user's own
install at run time.

## ADDED Requirements

### Requirement: Six bridge drivers, experimental
Lightsmith SHALL provide the bridge drivers `sdk_icue`, `sdk_chroma`, `sdk_logitech`,
`sdk_gamesense`, `sdk_aura` and `sdk_mysticlight`. Each SHALL be `experimental` and SHALL be gated
by `[drivers]` exactly like any other driver. There SHALL be no Wooting bridge.

#### Scenario: Default configuration
- **WHEN** `config.toml` has no `[drivers]` section
- **THEN** `bridge.config` reports every bridge as not enabled and the host loads no SDK

#### Scenario: One bridge enabled
- **WHEN** `[drivers] enable = ["sdk_chroma"]` is set
- **THEN** `bridge.config` reports only `chroma` as enabled

#### Scenario: Wooting is not a bridge
- **WHEN** `[drivers] enable = ["sdk_wooting"]` or `[bridges.wooting]` is set
- **THEN** `bridge.config` lists no `wooting` bridge and the unknown bridge table produces a config warning

### Requirement: SDKs are loaded from the user's install
A bridge SHALL load its vendor library only by absolute path, from the vendor's install location
or, for `icue` and `mysticlight`, from `[bridges.<name>] library`, after verifying its Authenticode
signature and signer as design D6 describes. An HTTP bridge SHALL
talk only to a loopback address. Lightsmith SHALL NOT ship vendor libraries.

#### Scenario: Library missing
- **WHEN** the vendor library is not at the vendor's install location, or `[bridges.icue] library` is not set
- **THEN** the bridge reports `app_missing` with a hint naming what to install or set, and no library is loaded

#### Scenario: Signature mismatch
- **WHEN** the library at the vendor's location is unsigned or signed by someone else
- **THEN** the bridge reports `error` and the library is not loaded

#### Scenario: Endpoint not local
- **WHEN** `coreProps.json` or the Chroma session answer names an address that is not loopback
- **THEN** the bridge reports `error` and sends nothing to that address

### Requirement: Devices map onto the device model
Each bridge SHALL offer its devices with a Lightsmith kind, a name, the vendor and zones: a matrix
zone where the SDK addresses a fixed grid, otherwise one linear zone with one LED per SDK light.
SDK device types with no matching kind SHALL map to `other`.

#### Scenario: iCUE keyboard
- **WHEN** the iCUE SDK reports a device of type keyboard with 110 LEDs
- **THEN** the bridge offers a device of kind `keyboard` with one zone of 110 LEDs in the SDK's LED order

#### Scenario: Chroma device classes
- **WHEN** the Chroma REST session is open
- **THEN** the bridge offers one device per Chroma REST class (keyboard, mouse, mousepad, headset, keypad, chromalink), keyed by the class name, with the class's documented grid, whether or not hardware of that class is connected

#### Scenario: GameSense device types
- **WHEN** SteelSeries Engine answers at the address in `coreProps.json`
- **THEN** the GameSense bridge offers one device per driven device type, keyed by the type string: `rgb-per-key-zones` as a 6 x 22 bitmap matrix, `mouse`, `headset` and `rgb-N-zone` with one LED per zone

#### Scenario: GameSense not running
- **WHEN** `coreProps.json` is missing, or the address it names does not answer
- **THEN** the GameSense bridge reports `app_not_running` (`app_missing` when the Engine folder does not exist) with a hint naming SteelSeries GG

#### Scenario: Logitech classes
- **WHEN** the Logitech engine library named under its `ServerBinary` registry entry loads and `LogiLedInitWithName` succeeds
- **THEN** the Logitech bridge offers `perkey-keyboard` as a 6 x 21 bitmap matrix and `zone-keyboard`, `zone-mouse`, `zone-mousemat`, `zone-headset` and `zone-speaker` with one LED per documented zone, and takes control only with the first frame

#### Scenario: Chroma service not answering
- **WHEN** nothing answers on `localhost:54235`
- **THEN** the Chroma bridge reports `app_not_running` within a few seconds with a hint naming Razer Synapse

### Requirement: Bridges carry colours only and give control back
A bridge SHALL call only the SDK functions that connect, list devices, take control, set colours
and release control. It SHALL NOT call functions that save profiles, change device settings or
update firmware. On `release` and on host stop it SHALL release control so the vendor
application resumes its own lighting. Each backend SHALL use a device key that stays the same
across host restarts.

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
