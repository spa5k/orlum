# Contributing to Lightsmith

Thank you for your interest in contributing to Lightsmith.

## Development Setup

- **OS:** Windows 11 for the full workspace build (portable crates also build on Linux).
- **Rust:** Install via [rustup](https://rustup.rs/). `rust-toolchain.toml` selects the stable toolchain with `rustfmt` and `clippy` automatically.
- **Tools:** PowerShell 7 (`pwsh`) for the SPDX check, and `cargo-deny` (`cargo install cargo-deny`) to run dependency checks locally.

## Workflow

1. **Plan with OpenSpec.** Non-trivial changes are proposed and tracked under `openspec/changes/<name>/` (`proposal.md`, `design.md`, `specs/`, `tasks.md`). Shared crate names, IPC contracts, error codes, paths, and conventions live in `openspec/config.yaml` (see also [AGENTS.md](AGENTS.md)).
2. **Develop with virtual devices.** To test without physical hardware, enable virtual devices with `[virtual] enabled = true` in `config.toml` or run `lightsmithd run --virtual`.
3. **Run the CI checks locally** before opening a pull request:
   ```pwsh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo deny check
   pwsh tools/check-spdx.ps1
   ```
4. **Open a pull request** against `main`. Both the `windows` and `portable` CI jobs must pass.

## Licensing

Lightsmith is licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). By contributing, you agree that your contributions are licensed under `GPL-3.0-or-later`.

Every Rust source file (`*.rs` and `build.rs`) must begin with the SPDX header on line 1, followed by a copyright line:

```rust
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith Contributors
```

Dependencies are gated by `deny.toml` to GPL-3.0-compatible licenses from crates.io only.

## Porting Code from OpenRGB

OpenRGB contains files under different licenses. Follow these rules strictly:

- You may port code **only** from upstream OpenRGB files whose SPDX tag is `GPL-2.0-or-later`.
- Files tagged `GPL-2.0-only` or untagged **must not** be ported (GPL-2.0-only cannot be combined with GPL-3.0). Reimplement those devices from protocol documentation or USB captures instead.
- **Translating C++ into Rust still counts as porting** and is subject to the same license check.
- Every ported file keeps Lightsmith's `GPL-3.0-or-later` SPDX identifier on line 1, followed by an attribution line with the upstream path, full 40-character commit SHA, `(upstream GPL-2.0-or-later)`, and the upstream copyright lines.

Example header (passes `pwsh tools/check-spdx.ps1`):

```rust
// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/ExampleController/ExampleController.cpp @ 0123456789abcdef0123456789abcdef01234567 (upstream GPL-2.0-or-later)
// Copyright (C) 2020-2024 OpenRGB Contributors
// Copyright (C) 2026 Lightsmith Contributors
```

## Device properties in a driver

Settings and readings that are not lighting are exposed as properties (see
[docs/protocol.md](docs/protocol.md#device-properties-propertiesget-propertiesset)). A driver
adds them with four `Device` trait methods, all with defaults, so lighting-only drivers change
nothing:

- `properties()` — the descriptors (`PropertySpec`, built with `PropertySpec::number`,
  `boolean` or `enumeration`, then `writable(persistence)`, `with_unit`, `with_step`,
  `volatile`). Use the well-known ids in `lightsmith_core::property::ids` where one fits; ids
  must be stable across releases. The default returns `DeviceInfo::properties`.
- `read_properties(&mut self, ids)` — read the requested values. Return only the ones that
  could be read; missing ids are reported as `unavailable`. An `Err` counts toward the
  three-strikes `error` status.
- `write_properties(&mut self, values)` — write already validated values (range, step,
  options and access are checked by the engine against the descriptors). The default returns
  `unsupported`.
- `property_poll_interval()` — how often volatile readings may be polled while someone watches
  them (never more than once per second).

Reads and writes run on the device's worker thread, between frames, so a driver never has to
lock against its own frame writer. Set `DeviceInfo::firmware_version` when the device reports
one. A device with properties and no zones is treated as a non-lighting device.

## Requesting Support for a New Device

To request support for an RGB device, open a **Device support request** issue using the repository issue form (`.github/ISSUE_TEMPLATE/device-request.yml`) and provide:

- Vendor and model name
- USB Vendor ID (VID) and Product ID (PID) in 4-digit hex (required)
- Output of `lightsmith --json devices`
- Whether OpenRGB already supports the device
- Optional: a Wireshark/USBPcap capture of the vendor software changing colors or modes, or links to protocol documentation
