# Tasks

## 1. Brand research

- [ ] 1.1 Run analyzer helpers per brand group; each writes `docs/protocols/<brand>.md` with sources, licence tags, device tables, packet layouts and confidence. Verify that each file has the seven sections and that no vendor code is pasted.
- [ ] 1.2 Extend `docs/protocols/README.md` with the brand-note kind and an index of the notes. Verify links resolve.

## 2. Driver gating

- [x] 2.1 Add `Stability`, `Detector::stability`, `DriverGate`, `Bus::gate`, `Claim`, `find_claim` and `gated_error` to `lightsmith-drivers`; map reason `experimental_disabled` to `unsupported` in `classify_open_error`. Verify with unit tests for `DriverGate::allows` and `find_claim` on the virtual bus.
- [x] 2.2 Load `[drivers]` in `lightsmith-engine` `config.rs` (defaults, warnings) and pass the gate through `DriversConfig`. Verify with config unit tests.
- [x] 2.3 Use `find_claim` in the engine open path and in `detect()`; publish gated devices as `unsupported` with the hint and never open them. Verify with the `find_claim` and `gated_error` unit tests and by code review of the three engine call sites (open, reopen, scan). *(The engine crate has no test harness for fake buses; owner decision "tests deferred" applies.)*
- [x] 2.4 Add the `[drivers]` contract, the `openrgb` bus name and the `experimental_disabled` reason to `openspec/config.yaml`.

## 3. Protocol packs

- [ ] 3.1 Add `hid/pack/` schema, expression parser and validator, and `build.rs` embedding `assets/protocols/**/*.toml`. Verify with unit tests for tokens, expressions, each checksum algorithm and each validation rule in the spec.
- [ ] 3.2 Add the renderer (frames, chunking, by-row, init/commit/release, modes) and `[[example]]` checking. Verify with unit tests on a synthetic pack and a test that validates every embedded pack and its examples.
- [ ] 3.3 Add the pack device and detectors (open the named interface only, frames, modes, properties, release on close, save unsupported) and register them between the code detectors and `lamparray`. Verify on `RecordingTransport`.
- [ ] 3.4 Load user packs from `<data_root>\protocols\` when `user_packs = true`, forced experimental, with daemon warnings for rejected files. Verify with a temp-dir test.
- [ ] 3.5 Add `lightsmith dev pack check [path]`. Verify that it exits 0 on the repository and 2 on a broken pack.

## 4. Packs from the research

- [ ] 4.1 Write packs for the families the notes rate medium or high confidence and that fit schema 1, each with at least one example per packet kind. Review every pack against a second source. Verify with `lightsmith dev pack check`.
- [ ] 4.2 Add packs or properties for the owner's devices where the notes allow (HyperX Cloud Alpha Wireless battery, Compx receiver, SC900 Pro). Verify with examples; record owner verification steps in `docs/hardware-inventory.md`.

## 5. Generic HID drivers

- [ ] 5.1 Add `qmk_via` (design D5). Verify with golden tests on `RecordingTransport` for open, a colour frame and the unsupported-version path.
- [ ] 5.2 Add `logitech_hidpp` (design D6). Verify with golden tests for feature lookup, a zone colour and a battery read.

## 6. OpenRGB bridge

- [x] 6.1 Add `net/openrgb/proto.rs` with the header and the controller-data parser for protocol versions 0 to 5. Verify with unit tests on hand-built blobs.
- [x] 6.2 Add the client, bus, device and `[openrgb]` config; skip natively driven controllers. Verify against an in-process fake server test (list, frame, server gone).

## 7. GPU lighting

- [ ] 7.1 Add `os/nvapi.rs` (run-time loading, GPU enumeration, PCI ids, illumination zone query and set) and merge zones into the NVML GPU device; publish the board partner as `model`. Verify that it builds, that struct sizes match the header versions in a unit test, and that the device stays sensors-only when the driver is gated off.

## 8. Network lights

- [ ] 8.1 Add `govee` (LAN API). Verify with a loopback UDP test.
- [ ] 8.2 Add `elgato` (HTTP 9123). Verify with a fake HTTP test.
- [ ] 8.3 Add `nanoleaf` (OpenAPI and external control). Verify with a fake server test.

## 9. Catalog and docs

- [ ] 9.1 Add `tools/gen-pack-catalog.py` (or a `dev` subcommand) that writes catalog entries for pack devices; regenerate the index. Verify with `lightsmith dev catalog check`.
- [ ] 9.2 Update `docs/supported-devices.md` (every driver and pack with stability and how to enable it), `docs/PLAN.md` §18g, `README.md` device summary and `docs/hardware-inventory.md` (owner verification steps).
- [ ] 9.3 Run the full CI command list from `AGENTS.md` and the Linux portable builds where possible. Verify all pass before each merge to main.

## 10. Owner verification (needs the owner)

- [ ] 10.1 Owner enables one experimental driver at a time for a device they own and reports the result; drivers confirmed on hardware are promoted to `verified`.
