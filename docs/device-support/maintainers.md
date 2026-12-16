# Device Support Maintainer Guide

This guide explains how Orlum maintainers triage device requests and capture submissions, verify submitted bundles, check prior-art licensing, record accepted protocol notes, scaffold a driver with golden-packet tests, confirm behavior on real hardware, and credit contributors — without safety or legal shortcuts.

## 1. Repository labels and triage

### Label definitions

| Label | Meaning |
| --- | --- |
| `device-request` | Request to add support for an unsupported device (may or may not have enumeration data yet). |
| `needs-capture` | Device request lacks a labelled vendor-app capture; reply pointing to [docs/device-support/README.md](README.md). |
| `capture-submitted` | Contributor submitted a reviewed support bundle and protocol notes for triage. |
| `protocol-notes` | Protocol layout is documented and accepted under `docs/protocols/<vendor>-<model>.md`. |
| `driver-wanted` | Protocol notes are ready; waiting for a contributor to implement the driver. |
| `driver-in-progress` | Someone is actively implementing or testing a driver PR for this device. |
| `driver-report` | Someone tried an experimental driver on the real device. If it works, move it to `verified` (see [below](#driver-reports)). |
| `legal-review` | Submission mentions decompilation/disassembly or includes vendor code, string tables, or firmware images; **do not use findings** until resolved (usually closed without use). |

### Creating labels on GitHub (repository setup)

Run these commands once with the GitHub CLI (`gh`) to create or update the repository labels:

```pwsh
gh label create "device-request"     --color "0e8a16" --description "Request for support of a new hardware device" --force
gh label create "needs-capture"      --color "fbca04" --description "Needs a labelled vendor-app USB capture via orlum support" --force
gh label create "capture-submitted"  --color "1d76db" --description "Sanitized support bundle submitted for maintainer review" --force
gh label create "protocol-notes"     --color "5319e7" --description "Protocol documented under docs/protocols/" --force
gh label create "driver-wanted"      --color "006b75" --description "Protocol documented; driver implementation wanted" --force
gh label create "driver-in-progress" --color "c2e0c6" --description "Driver PR is actively underway" --force
gh label create "driver-report"      --color "bfdadc" --description "Result of an experimental driver on real hardware" --force
gh label create "legal-review"       --color "b60205" --description "Blocked: mentions decompilation or contains vendor code/firmware" --force
```

### Triage rules

1. **Request with only VID/PID (no capture):** Keep `device-request`, add `needs-capture`, and reply pointing the requester to [docs/device-support/README.md](README.md) (and [docs/agents/device-support.md](../agents/device-support.md) if they use an AI coding agent).
2. **Capture submission missing required confirmations:** Ask the submitter to complete all five confirmations on the form before inspecting or using the submission.
3. **Any mention of decompiling/disassembling or attached vendor code/firmware:** Immediately apply `legal-review`, remove or hide any uploaded vendor binary/firmware/decompiled output, and **do not use the findings** to write a driver. Orlum learns protocols strictly by observing vendor-app traffic on the user's own hardware (interoperability by observation).

### Driver reports

A report that everything works on a named model is what moves an experimental driver to verified:

1. Check that the `vid:pid` and the driver name match, and that the reporter saw the right colours on the right lights.
2. Change `status = "verified"` in the pack (or `stability()` in a Rust driver). This removes the "Experimental" mark for **everyone** with a device it covers, and lets the driver win over untested ones. When a driver covers several models and only one was tested, ask for a second report or split off the tested model.
3. Run `python tools/gen-pack-docs.py`, credit the reporter by their GitHub handle, and close the issue.

A report that something is wrong keeps the driver experimental. Link it from the protocol notes.

## 2. Verifying a submitted bundle

Before importing or relying on an `orlum-support-<vid>-<pid>-<yyyymmdd>.zip` archive:

1. **Check the archive SHA-256** against the hash posted in the issue body.
2. **Unzip into a temporary directory** and verify every file listed in `manifest.json` matches its recorded byte size and SHA-256 hash.
3. **Check `manifest.json` and `REVIEW.md`:**
   - Confirm `leftover_scan_passed` is `true`.
   - Confirm `capture.pcapng` (raw capture) and `session.json` are **not** present.
   - Confirm no raw serial numbers, usernames, machine names, or personal paths appear in `enumerate.json`, `analysis.json`, `notes.md`, `marks.json`, or `probe.json`. If personal data slipped through, delete the attachment from the issue, notify the contributor, and open a bug on `orlum-support`'s redactor/scanner.
   - Check `consent_log` and `warnings` (especially whether `--include-standard-input` was enabled).
   - Confirm no firmware/bootloader/DFU payloads or vendor binaries are present.

## 3. Prior-art license check (OpenRGB rule)

Before writing code, check whether an open-source implementation already exists (for example in OpenRGB):

- **OpenRGB files tagged `SPDX-License-Identifier: GPL-2.0-or-later`:** MAY be ported into Orlum (licensed `GPL-3.0-or-later`). Every ported `.rs` file MUST start on line 1 with:
  ```rust
  // SPDX-License-Identifier: GPL-3.0-or-later
  // Ported from OpenRGB: <path> @ <40-hex-commit> (upstream GPL-2.0-or-later)
  // <upstream copyright lines>
  ```
- **OpenRGB files tagged `GPL-2.0-only` or untagged (and any other incompatible license):** **MUST NOT** be ported or translated into Rust. Do not read or translate them while implementing the driver; implement cleanly from the submitted capture notes (`docs/protocols/<vendor>-<model>.md`) and sanitized golden traces instead.
- **Permissively licensed docs/implementations (MIT, Apache-2.0, BSD, public USB/HID specs):** Record attribution cleanly if referenced.

## 4. Recording accepted protocol notes

Once the bundle passes verification:

1. Create `docs/protocols/<vendor>-<model>.md` following [docs/protocols/README.md](../protocols/README.md).
2. Link the source GitHub submission issue(s), clearly separate **confirmed** behavior from **candidate** interpretations, and include zero vendor code, vendor string tables, or firmware data.
3. Add the `protocol-notes` label (and `driver-wanted` if no one is immediately implementing the driver).

## 5. Scaffolding and golden-packet tests

Place the verified bundle's contents into a local support session directory (or use the submitter's `enumerate.json`, `analysis.json`, and `notes.md`) and run inside an Orlum checkout:

```pwsh
# Export golden-packet traces for every `normal` mark (skips `save` and `firmware` marks)
orlum dev pcap2golden <session> --out <dir>

# Scaffold draft driver module, golden tests, and protocol notes
orlum dev new-driver <snake_case_name> --from <session> --repo .
```

`orlum dev new-driver`:
- Creates `crates/orlum-drivers/src/hid/<name>/` (`mod.rs`, `protocol.rs`, `device.rs`, `golden_tests.rs`, `golden/*.golden`) and `docs/protocols/<vendor>-<model>.md`.
- Marks every inferred constant or offset with `// CANDIDATE:`.
- Keeps `open()` returning `unsupported` until all `// TODO(driver)` items are completed.
- **Never modifies `HID_DETECTORS`**; a human wires `pub mod <name>;` and registers `&<name>::DETECTOR` during review.

Verify golden tests against `RecordingTransport` so every report built by `protocol.rs` and `device.rs` matches the captured vendor-app bytes verbatim.

## 6. Hardware confirmation with the device owner

Never merge an enabled driver that has only been tested against synthetic packets:

1. Ask the device owner either to confirm one harmless `normal` mark via `orlum support replay` (if they haven't already) or to run a debug/release test build from the PR branch with competing vendor software closed.
2. Record the hardware verification result (date, firmware/board details with serial redacted, what worked and what was not tested) in the PR description and protocol notes.

## 7. Driver review checklist (binding before merging)

Every driver PR written from a capture submission MUST pass all of the following:

- [ ] **Protocol notes:** `docs/protocols/<vendor>-<model>.md` exists, links to the submission issue(s), separates confirmed vs. candidate fields, and contains no vendor code, string tables, or firmware images; the driver's module doc references it.
- [ ] **License provenance:** No code ported or translated from `GPL-2.0-only` or untagged OpenRGB files; all ported `GPL-2.0-or-later` files carry exact attribution lines passing `pwsh tools/check-spdx.ps1`.
- [ ] **Golden-packet tests:** Every supported write command has golden-packet tests via `RecordingTransport` matching the verified capture.
- [ ] **No persistent-memory or firmware writes:** `save_to_flash` returns `unsupported` (unless explicitly audited and safe), no EEPROM/flash save command is emitted on normal lighting updates, and zero firmware-update or DFU/bootloader commands exist anywhere in the driver.
- [ ] **Fail-closed detection:** `Detector::open` validates descriptor report IDs/sizes before writing anything, and returns `unsupported` (writing nothing) on any mismatch or unknown variant.
- [ ] **Hardware confirmation:** A real owner of the device confirmed live behavior on hardware.
- [ ] **CI gates:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, `pwsh tools/check-spdx.ps1`, and the Linux portable build all pass.

## 8. Crediting the submitter and closing the loop

1. Credit the capture submitter in the PR description, release notes, and `docs/protocols/<vendor>-<model>.md` (by GitHub handle, never real name unless they use it publicly).
2. Update `docs/supported-devices.md` with the newly supported device.
3. Close both the `capture-submission` issue and any linked `device-request` issue once merged, reminding the submitter they can delete their local raw captures with `orlum support session clean <session>`.
