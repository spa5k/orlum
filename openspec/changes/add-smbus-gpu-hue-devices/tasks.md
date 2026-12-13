# Tasks

## 1. Shared bus

- [x] 1.1 Add `lightsmith_drivers::i2c` (`I2cBus`, `ReadOnly`, `FakeI2c`, reserved-address check). Verify with unit tests: reads pass, every write is refused before the bus, reserved addresses never reach the bus.

## 2. SMBus through PawnIO

- [x] 2.1 Add the `smbus` feature and module: PawnIO loader, module lookup, mutex, host allow-list, `I2cBus` for a PawnIO host, missing-PawnIO errors and hints. Verify that it builds on Windows and that the portable part builds without Windows code.
- [x] 2.2 Add the `smbus` bus, `Candidate::Smbus`, device ids, `[smbus]` config (`enabled`, `allow_remap`) in drivers and engine. Verify with config loader tests and a scan test on `FakeI2c` that records no write.
- [x] 2.3 Add the write guard (SPD and paging addresses, forbidden save values). Verify with unit tests.
- [x] 2.4 Add `ene_smbus` (Aura motherboard controllers, ENE DIMM modules). Verify with golden tests on `FakeI2c`: open, frame, off, unknown string refused, no save value in any packet.
- [x] 2.5 Add `kingston_fury_dram` and the further DRAM families the notes support. Verify with golden tests on `FakeI2c`.
- [x] 2.6 Add `examples/smbus-probe.rs` (read-only). Verify that it builds and that its probe function sends no write on `FakeI2c`.
- [x] 2.7 Independent review of 2.1-2.6 for SMBus safety and kernel-driver interaction; fix every finding or record why not.

## 3. Gigabyte GPU over NVAPI I2C

- [x] 3.1 Add NVAPI I2C read/write and an `I2cBus` per GPU. Verify with struct size, offset and version tests.
- [x] 3.2 Add `os/gpu_i2c/gigabyte.rs` (Blackwell protocol, layouts, default for unknown cards, config override). Verify with golden tests on `FakeI2c` and a test that detection sends no write.
- [x] 3.3 Merge the zones into the NVML GPU device behind `[sensors] nvapi` and the `gigabyte_gpu` gate. Verify with gating tests.
- [x] 3.4 Add `examples/gigabyte-gpu-probe.rs` (one read by default, handshake only with a flag). Verify that it builds.

## 4. AMD through ADLX

- [x] 4.1 Add `os/adlx.rs`: run-time loading, GPU enumeration, I2C as `I2cBus`; `[sensors] adlx`. Verify with layout tests and that a machine without the AMD driver gets no device and no warning.
- [x] 4.2 Add `sapphire_nitro_glow` and attach `gigabyte_gpu` to Gigabyte Radeon cards. Verify with golden tests on `FakeI2c`.
- [x] 4.3 Add `examples/adlx-probe.rs` and `docs/protocols/amd-adlx.md`. Verify that the probe prints "not available" on a machine without an AMD driver.

## 5. Philips Hue

- [x] 5.1 Add `net/hue`: discovery, pairing with the private-address check, key store with redaction. Verify against an in-process fake bridge and with the redaction test.
- [ ] 5.2 Add the DTLS 1.2 PSK client. Verify with a PRF test vector, an in-process handshake test (cookie, wrong key, lost flight) and one manual interoperability run against `openssl s_server` on loopback. (PRF vector and in-process handshake tests pass. The OpenSSL run was reported by the implementer but could not be repeated: on the manager's machine `openssl s_server` answers no DTLS client, its own included. Open until repeated.)
- [x] 5.3 Add the HueStream v2 builder, the entertainment device and the REST light device. Verify with golden bytes and the fake bridge.
- [x] 5.4 Add `hue.discover`, `hue.pair`, `hue.list`, `hue.forget`, the `hue` capability, `[hue]` config and the client wrappers. Verify with proto round trips, config tests and handler tests on a fake backend.
- [x] 5.5 Add `lightsmith hue discover|pair|list|forget`. Verify the argument parsing and the `--json` envelope; update `docs/cli.md` and `docs/protocol.md`.

## 6. Aula F75

- [x] 6.1 Research the F75 protocol for the receiver layout the owner has; update `docs/protocols/aula.md` and `compx.md`. Verify that every frame rated high has two sources.
- [x] 6.2 Fix the receiver battery pack for the 20-byte report layout. Verify with pack examples and `lightsmith dev pack check`.
- [x] 6.3 Add F75 lighting as far as the notes document it (pack or code driver, experimental). Verify with golden examples.
- [x] 6.4 Update `docs/hardware-inventory.md` and the device catalog entry (model "Aula F75"). Verify with `lightsmith dev catalog check`.

## 6b. OEM keyboard families (owner update, 2026-12-13)

- [x] 6b.1 Download the official software of Aula and of the OEM-family brands (Epomaker, Royal Kludge, Ajazz, Weikav, MCHOSE, Akko/MonsGeek, Attack Shark, Redragon, Machenike) to a folder outside the repository and inspect it statically (never run, no decompiling). Verify that each group note lists every download with its SHA-256.
- [x] 6b.2 Write `docs/protocols/oem-keyboards.md`: the protocol families, and brand and VID:PID coverage per family. Verify that every frame rated high has two sources.
- [x] 6b.3 Implement each family whose frames are established as one experimental pack or driver with the VID:PIDs from the tables (lighting modes, per-key colour where present, battery, polling rate). Verify with pack examples and `lightsmith dev pack check`.
- [x] 6b.4 List the read-only checks for the owner's agent in `docs/hardware-inventory.md`.

## 7. Contracts, docs and merge

- [x] 7.1 Add the round-2 contracts to `openspec/config.yaml` and decisions to `docs/PLAN.md` §18h.
- [x] 7.2 Update `docs/supported-devices.md`, `README.md` and the owner verification steps in `docs/hardware-inventory.md`.
- [ ] 7.3 Run the full CI list from `AGENTS.md` and the Linux portable builds; rebase on `origin/main`; fast-forward `main`.

## 8. Owner verification (needs the owner's machine)

- [ ] 8.1 Run the read-only probes (`gigabyte-gpu-probe`, `smbus-probe` once PawnIO is installed) and record the output in `docs/hardware-inventory.md`.
- [ ] 8.2 Enable one experimental driver at a time and confirm on hardware; promote confirmed drivers to `verified`.
