# Spec Delta

## Purpose

Lighting controllers that sit on a graphics card's own I2C bus, reached through the GPU
vendor's driver library (NVAPI for NVIDIA, ADLX for AMD).

## ADDED Requirements

### Requirement: Gigabyte RGB Fusion 2 cards over NVAPI I2C
When `[sensors] nvapi = true` and the driver gate allows the experimental driver
`gigabyte_gpu`, the `os` bus SHALL drive Gigabyte cards (PCI subsystem vendor `1458`) that
speak the RGB Fusion 2 "Blackwell" protocol at I2C address `0x75`, and SHALL add their
lighting zones to the card's `os:10de:<pid4>:gpu<n>` device.

#### Scenario: Driver off
- **WHEN** the gate does not allow `gigabyte_gpu`
- **THEN** no NVAPI I2C function is called and the GPU device has no Gigabyte zones

#### Scenario: Card not in the layout table
- **WHEN** the subsystem device id is unknown and the handshake succeeds
- **THEN** the card gets the documented default layout, and `config.toml` can name another

#### Scenario: Wrong handshake reply
- **WHEN** the reply to the handshake does not match the documented pattern
- **THEN** no lighting zone is added and no colour packet is sent

### Requirement: GPU I2C detection is read-only
Detection of a GPU lighting controller SHALL consist of the PCI subsystem match and at most
read transactions at the documented address, through the read-only bus view. Writes,
including a protocol handshake that starts with a write, SHALL happen only when the device is
opened with its driver allowed.

#### Scenario: Detection traffic
- **WHEN** detection runs for a matching card
- **THEN** the recorded bus traffic contains no write

### Requirement: AMD graphics cards through ADLX
When `[sensors] adlx = true` (default `true`), the `os` bus SHALL load `amdadlx64.dll` from the
Windows system directory at run time and publish each AMD GPU as `os:1002:<pid4>:gpu<n>` (kind
`gpu`) with the board partner as `model`. A machine without the AMD driver SHALL get no AMD
device and no warning.

#### Scenario: No AMD driver
- **WHEN** `amdadlx64.dll` cannot be loaded
- **THEN** no AMD GPU device is published and the daemon reports no error

### Requirement: AMD partner card lighting
With the matching experimental driver allowed, the `os` bus SHALL drive documented partner
lighting controllers on an AMD card's I2C bus: `sapphire_nitro_glow`, and `gigabyte_gpu` on
Gigabyte Radeon cards.

#### Scenario: Sapphire card, driver off
- **WHEN** a Sapphire Nitro+ card is present and `sapphire_nitro_glow` is not allowed
- **THEN** no I2C function is called for it

### Requirement: No GPU flash saves
GPU I2C drivers SHALL NOT send save-to-flash commands; `save_to_flash` SHALL be `unsupported`.

#### Scenario: Save requested
- **WHEN** a client asks a GPU device to save to flash
- **THEN** the call fails with `unsupported`

### Requirement: Probe examples
The repository SHALL contain example programs for NVAPI and ADLX that, by default, send
nothing but reads and state what they sent.

#### Scenario: Default probe run
- **WHEN** the Gigabyte probe runs without flags
- **THEN** it performs one plain read at `0x75` and no write
