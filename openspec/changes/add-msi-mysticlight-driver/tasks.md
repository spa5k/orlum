# Tasks

## 1. Provenance and read-only probe

- [x] 1.1 Record provenance in `docs/hardware-inventory.md`: upstream paths, pinned commit `efb0857028a05ed28ad186a5c0ca322935bc89e9`, the SPDX tag of every file ported from, and which protocol variant and board config PID `0x0076` uses on this board. Verify that every ported source shows `GPL-2.0-or-later`.
- [x] 1.2 Add the read-only example `mystic-probe` to `lightsmith-drivers` (opens the vendor collection, reads the feature report(s), prints variant, length, hex dump and the board name; sends no lighting report). Verify by running it on the owner's machine and recording the output summary in `docs/hardware-inventory.md`.

## 2. Driver

- [x] 2.1 Add `src/hid/msi_mysticlight/` with the protocol module: report layout for the board's variant, parse and serialize, exact length and report-id validation, save flag forced off. Verify with `cargo build -p lightsmith-drivers` and that parsing the probe dump and serializing it back is byte-identical.
- [x] 2.2 Implement the detector (VID/PID + vendor collection only) and open: probe the variant, read the report, resolve the board config, and return an `unsupported`-reason error with a hint on any mismatch without writing. Verify that `lightsmith --standalone devices` lists the board (status `ok`, or `unsupported` with the hint). *(Verified through the same read-only open path in `mystic-probe`; `--standalone` cannot run while the service holds the hardware-owner mutex.)*
- [x] 2.3 Implement `Device`: zones (onboard, JRGB, JARGB), `write_frame` through the read-modify-write shadow report, `close`, and `save_to_flash` returning `unsupported`. Verify by code review against design D4 that no path sets the save flag or sends a buffer of the wrong length.
- [x] 2.4 Implement the hardware modes with their params in `set_mode`. Verify that `lightsmith --standalone devices <id>` lists the modes and params. *(761 variant: upstream implements no hardware modes, so only `Direct` is exposed and `set_mode` accepts only it; listing verified via `mystic-probe`.)*
- [x] 2.5 Implement `resize_zone` for ARGB headers if the variant carries an LED count; otherwise leave zones fixed and note it in design D5. Verify with `cargo build`.
- [x] 2.6 Register `msi_mysticlight::DETECTOR` in `HID_DETECTORS` before LampArray and add the device to `docs/supported-devices.md`. Verify that `cargo clippy --workspace --all-targets -- -D warnings` and `pwsh tools/check-spdx.ps1` pass.
- [ ] (deferred: tests) 2.7 Golden tests on the recording transport for open, static frame, mode and the unsupported paths.

## 3. Live hardware check (owner approval required)

- [x] 3.1 Ask the owner to quit OpenRGB and approve the elevated step (stop the service, or `lightsmithd install --force`). Verify that OpenRGB no longer appears in `diagnostics.conflicts`.
- [x] 3.2 Smoke test: static colour on each zone, one hardware mode, `off`, then restore the previous lighting. Verify visually with the owner and by re-reading the report. *(No hardware modes exist on this variant; the previous lighting cannot be read back, so the owner chose solid white as the end state.)*
- [x] 3.3 Record the results in `docs/hardware-inventory.md` and update the vendor driver selection table.
