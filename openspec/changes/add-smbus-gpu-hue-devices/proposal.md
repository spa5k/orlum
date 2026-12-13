# Proposal

## Why

`add-broad-device-support` left out everything that needs more than HID or a plain network
socket: lighting on the SMBus (memory modules and motherboard controllers), lighting behind a
graphics card's I2C master, Philips Hue (which needs pairing and DTLS) and the owner's own
keyboard. The owner asked (2026-12-13) for all of it, with no questions back. The owner also
confirmed that the Compx receiver `3554:fa09` on their desk is an **Aula F75**.

The vendor-library rule in `openspec/config.yaml` allows PawnIO, NVAPI and ADLX, loaded from
the user's system at run time. The device-support safety rules still apply, and the SMBus
carries the SPD EEPROM of every memory module, so safety comes first in this change.

## What Changes

- **A shared I2C/SMBus bus trait** (`lightsmith_drivers::i2c`) with a read-only view used for
  all detection, and a fake for tests.
- **`smbus` bus through PawnIO** (off by default, `[smbus] enabled`). PawnIO is loaded at run
  time if the user installed it; Lightsmith never installs it. Experimental drivers for ENE /
  ASUS Aura controllers (motherboards and DDR4 modules such as G.Skill Trident Z), Kingston
  FURY modules, and the other DRAM families the notes document well enough.
- **Gigabyte graphics card lighting over NVAPI I2C** (`gigabyte_gpu`, experimental): the RGB
  Fusion 2 "Blackwell" protocol at I2C address `0x75`.
- **AMD graphics cards through ADLX** (`[sensors] adlx`): AMD GPUs appear on the `os` bus, and
  their I2C bus carries experimental partner-card lighting drivers (`sapphire_nitro_glow`, and
  `gigabyte_gpu` on Radeon cards).
- **Philips Hue** (`[hue]`, driver `hue`, experimental): bridge discovery, link-button
  pairing, CLIP v2 over HTTPS and Entertainment API v2 streaming over an in-tree DTLS 1.2 PSK
  client. New IPC methods `hue.discover`, `hue.pair`, `hue.list`, `hue.forget`, and the CLI
  group `lightsmith hue`.
- **Aula F75**: the inventory, catalog entry and protocol notes name the keyboard; lighting and
  battery for the receiver the owner has, as far as public sources document the protocol.
- **OEM keyboard families** (owner update): the configurators of Aula and of the budget brands
  that share its chipsets and firmware are compared by static inspection, the protocol
  families are recorded in `docs/protocols/oem-keyboards.md`, and each established family
  becomes one experimental pack or driver that lists many VID:PIDs.
- **Probe examples** the owner's agent can run to confirm each driver's read-only detection on
  the real machine before anything is enabled.

## Capabilities

- `smbus-lighting` (new): the `smbus` bus, PawnIO loading, read-only detection rules and the
  SMBus lighting drivers.
- `gpu-i2c-lighting` (new): lighting controllers behind a graphics card's I2C master (NVAPI
  and ADLX).
- `hue-bridge` (new): Hue pairing, key storage, devices and streaming.
- `aula-f75` (new): the owner's keyboard.

## Out of Scope

- Installing, bundling or updating PawnIO, its modules, or any vendor driver.
- Any save-to-flash, firmware or SPD write. DDR5 lighting other than Kingston FURY.
- Slot remapping of shared DRAM controllers by default (opt-in only).
- Legacy Gigabyte GPU protocols (8-byte and gen 1), ASUS/MSI/other partner GPU protocols.
- The Hue cloud API, the cloud discovery endpoint, Hue Sync boxes, CLIP v1 streaming, MCP
  tools for pairing.
- Key remapping, macros and per-key effects on the Aula F75.
- Linux SMBus (`i2c-dev`) backends; the portable parts build on Linux, the backends are
  Windows only.
- Verification on hardware. Nothing here was run against a real device; every driver is
  experimental until the owner's checks pass.

## Impact

- `lightsmith-drivers`: new modules `i2c`, `smbus`, `os/adlx`, `os/gpu_i2c`, `net/hue`; new
  cargo feature `smbus`; new crates for AES-GCM and HMAC.
- `lightsmith-proto`, `lightsmith-engine`, `lightsmith-client`, `lightsmith-cli`: the `hue.*`
  methods, `[smbus]` and `[hue]` config, `[sensors] adlx`.
- `openspec/config.yaml`: a "Round 2 device contracts" section.
- Docs: `docs/PLAN.md` §18h, `docs/supported-devices.md`, `docs/hardware-inventory.md`, the
  protocol notes.
