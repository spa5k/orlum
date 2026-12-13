# Spec Delta

## Purpose

Lighting controllers on the motherboard SMBus (memory modules and on-board controllers),
reached through the PawnIO kernel driver the user installed.

## ADDED Requirements

### Requirement: The SMBus bus is off by default
The `smbus` bus SHALL exist only when `[smbus] enabled = true` (default `false`). When it is
off, PawnIO SHALL NOT be loaded and no SMBus transaction SHALL be sent.

#### Scenario: Default configuration
- **WHEN** `config.toml` has no `[smbus]` section
- **THEN** no `smbus` device is published and `PawnIOLib.dll` is not loaded

### Requirement: PawnIO is loaded at run time and never installed
The bus SHALL load `PawnIOLib.dll` by absolute path from the PawnIO install folder and SMBus
module files from `<exe dir>\pawnio\` or `<data_root>\pawnio\`. Lightsmith SHALL NOT install,
download or bundle PawnIO or its modules. When PawnIO, its modules or the needed privileges
are missing, the scan SHALL fail with `unsupported`, a reason of `pawnio_missing` or
`pawnio_modules_missing`, and a hint that says what to install and where, and SHALL send
nothing.

#### Scenario: PawnIO absent
- **WHEN** `[smbus] enabled = true` and PawnIO is not installed
- **THEN** the daemon reports a warning with reason `pawnio_missing` and a hint naming
  `https://pawnio.eu`, and no SMBus transaction is sent

#### Scenario: Unknown host controller
- **WHEN** a module binds an SMBus host whose PCI id is not on the allow-list
- **THEN** that host is not scanned

### Requirement: SMBus detection is read-only
The scan SHALL use read transactions only, SHALL address only the allow-listed addresses of
the supported controller families, and SHALL NOT use quick-write, SPD page selects, register
pointer writes or slot remaps. All detection code SHALL reach the bus through the read-only
view, which refuses writes before they are sent.

#### Scenario: Scan with every driver gated off
- **WHEN** `[smbus] enabled = true` and `[drivers]` allows no SMBus driver
- **THEN** recognised controllers are published as `unsupported` with a hint naming the driver,
  and the recorded bus traffic contains no write

#### Scenario: A write is attempted during detection
- **WHEN** detection code calls a write on the read-only view
- **THEN** it gets an `internal` error with reason `read_only_bus` and the backend is not called

### Requirement: SPD and paging addresses are never written
No SMBus driver SHALL write to addresses `0x50`-`0x57` or `0x30`-`0x37`. The guard every
driver writes through SHALL refuse such a write before it reaches the bus.

#### Scenario: Guarded address
- **WHEN** a driver asks the guard to write to `0x50`
- **THEN** the call fails with `internal` and nothing is sent

### Requirement: Writes need a verified controller
A driver SHALL write to a controller only after `open()` re-read and verified its signature.
An unknown controller id string, a failed mirror test or an ambiguous signature SHALL make
`open()` fail with `unsupported`.

#### Scenario: Unknown ENE controller string
- **WHEN** the device string at the ENE id register is not a known controller id
- **THEN** `open()` fails with `unsupported` and no lighting register is written

### Requirement: No flash saves and no remap by default
SMBus drivers SHALL NOT send save or commit-to-flash values; `save_to_flash` SHALL be
`unsupported`. Slot remapping SHALL happen only when `[smbus] allow_remap = true`.

#### Scenario: Save requested
- **WHEN** a client asks an SMBus device to save to flash
- **THEN** the call fails with `unsupported`

#### Scenario: Remap off
- **WHEN** several modules answer at a shared address and `allow_remap` is false
- **THEN** no remap register is written and the shared controller is driven as one device

### Requirement: SMBus drivers are experimental
Every SMBus driver SHALL have stability `experimental` and SHALL be allowed only through
`[drivers]`. The drivers are `ene_smbus` and `kingston_fury_dram`, plus one per further DRAM
family the notes document sufficiently.

#### Scenario: Driver enabled
- **WHEN** `[smbus] enabled = true` and `[drivers] enable = ["kingston_fury_dram"]`
- **THEN** a FURY module with a valid signature opens with its LEDs as one zone

### Requirement: A read-only probe exists for the owner
The repository SHALL contain an example program that reports what the scan would find, using
the read-only view for every transaction, and that exits without touching hardware when PawnIO
is missing.

#### Scenario: Probe without PawnIO
- **WHEN** the probe runs on a machine without PawnIO
- **THEN** it prints the install hint and exits with code 0
