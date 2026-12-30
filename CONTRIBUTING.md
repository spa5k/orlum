# Contributing to Orlum

Thank you for your interest in contributing to Orlum.

## Ways to Contribute

You do not need to write Rust, and you are welcome to let an AI agent do the work.

| You have | You can | Start with |
| --- | --- | --- |
| A device that an **experimental** driver covers | Try it and tell us whether it works. Most drivers have never run on the real device, so this helps the most. | The **Driver report** issue form |
| A device Orlum does not know | Record what the vendor app sends, or just tell us it exists | `orlum support enumerate`, then [docs/device-support](docs/device-support/README.md) |
| A device that speaks a known protocol | Add a protocol pack: one TOML file | [docs/protocol-packs.md](docs/protocol-packs.md) |
| A bug or an idea | Open an issue, or a pull request with a test | [Workflow](#workflow) |

## Contributing With an AI Agent

- **You use Orlum and want your device to work:** run `orlum skill install --agent claude` (or
  `codex`), start a new session and ask your agent to add your device. The `orlum-add-device`
  skill takes it from there. Anything risky, elevated or public stays your decision.
- **You work in this repository:** agents read [AGENTS.md](AGENTS.md) (the binding rules) and
  the `orlum-contribute` skill in `.claude/skills/` and `.agents/skills/`.
- Work written by an agent is held to the same rules as any other, and you answer for it. Say
  in the pull request that an agent wrote it, what you checked yourself and what nobody tested.

## Development Setup

- **OS:** Windows 11 or macOS for the full workspace build (portable crates also build on Linux). Windows-only code (the service, SMBus, SDK bridges, the Windows app) is compiled only on Windows, so a change to it needs a Windows machine or the `windows` CI job.
- **Rust:** Install via [rustup](https://rustup.rs/). `rust-toolchain.toml` selects the stable toolchain with `rustfmt` and `clippy` automatically.
- **Tools:** PowerShell 7 (`pwsh`), `cargo-deny` (`cargo install cargo-deny`) and [ast-grep](https://ast-grep.github.io/) (`cargo install ast-grep`).
- **Windows app:** the .NET 10 SDK and Visual Studio Build Tools with the Windows SDK.
- **macOS app:** Xcode with Swift 6. The app is the Swift package `ui/macos` (targets `OrlumKit`, `OrlumAppCore` and `Orlum`).

## Workflow

1. **Plan with OpenSpec.** New behaviour is proposed and tracked under `openspec/changes/<name>/` (`proposal.md`, `design.md`, `specs/`, `tasks.md`). Shared crate names, IPC contracts, error codes, paths, and conventions live in `openspec/config.yaml` (see also [AGENTS.md](AGENTS.md)). A bug fix, a protocol pack or a docs fix does not need one.
2. **Develop with virtual devices.** A named instance has its own pipe and data folder and sees only virtual devices, so it runs beside an installed Orlum and never touches your hardware:
   ```pwsh
   $env:ORLUM_HOME = "$env:TEMP\orlum-dev"; $env:ORLUM_INSTANCE = "dev"
   cargo run -p orlumd -- run --virtual     # terminal 1
   cargo run -p orlum-cli -- devices        # terminal 2, same two variables
   ```
   On macOS the instance has its own socket and lock in `~/Library/Application Support/Orlum/`:
   ```sh
   cargo run -p orlumd -- run --virtual --instance dev          # terminal 1
   ORLUM_INSTANCE=dev cargo run -p orlum-cli -- devices         # terminal 2
   cd ui/macos && ORLUM_INSTANCE=dev swift run Orlum            # the app, against the same instance
   ```
3. **Run the CI checks locally** before opening a pull request:
   ```pwsh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo deny check
   pwsh tools/check-spdx.ps1
   ast-grep test --skip-snapshot-tests
   ast-grep scan
   pwsh tools/lint-ratchet.ps1
   ```
   For a change to the Windows app, also `dotnet build ui/windows/Orlum.sln` and `dotnet test ui/windows/Orlum.sln`. On macOS, skip the two `pwsh` steps (CI runs them on Windows); for a change to the macOS app, also run `swift build` and `swift test` in `ui/macos`. The lint policy is in [docs/linting.md](docs/linting.md).

   On macOS, keep Windows code compiling: add `cfg(target_os = "macos")` or `cfg(unix)` code next to the Windows code instead of restructuring it, and run `tools/check-windows.sh` (after `rustup target add x86_64-pc-windows-msvc`). It runs clippy for the Windows target over the whole workspace; it does not link or run tests.
4. **Open a pull request** against `main`. The `windows`, `macos` and `portable` CI jobs must pass.

## Licensing

Orlum is licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). By contributing, you agree that your contributions are licensed under `GPL-3.0-or-later`.

Every Rust source file (`*.rs` and `build.rs`) must begin with the SPDX header on line 1, followed by a copyright line:

```rust
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum Contributors
```

Dependencies are gated by `deny.toml` to GPL-3.0-compatible licenses from crates.io only.

## Porting Code from OpenRGB

OpenRGB contains files under different licenses. Follow these rules strictly:

- You may port code **only** from upstream OpenRGB files whose SPDX tag is `GPL-2.0-or-later`.
- Files tagged `GPL-2.0-only` or untagged **must not** be ported (GPL-2.0-only cannot be combined with GPL-3.0). Reimplement those devices from protocol documentation or USB captures instead.
- **Translating C++ into Rust still counts as porting** and is subject to the same license check.
- Every ported file keeps Orlum's `GPL-3.0-or-later` SPDX identifier on line 1, followed by an attribution line with the upstream path, full 40-character commit SHA, `(upstream GPL-2.0-or-later)`, and the upstream copyright lines.

Example header (passes `pwsh tools/check-spdx.ps1`):

```rust
// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/ExampleController/ExampleController.cpp @ 0123456789abcdef0123456789abcdef01234567 (upstream GPL-2.0-or-later)
// Copyright (C) 2020-2024 OpenRGB Contributors
// Copyright (C) 2026 Orlum Contributors
```

## Device properties in a driver

Settings and readings that are not lighting are exposed as properties (see
[docs/protocol.md](docs/protocol.md#device-properties-propertiesget-propertiesset)). A driver
adds them with four `Device` trait methods, all with defaults, so lighting-only drivers change
nothing:

- `properties()` — the descriptors (`PropertySpec`, built with `PropertySpec::number`,
  `boolean` or `enumeration`, then `writable(persistence)`, `with_unit`, `with_step`,
  `volatile`). Use the well-known ids in `orlum_core::property::ids` where one fits; ids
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

First see what Orlum says about it. This sends nothing to any device:

```pwsh
orlum support enumerate
```

- **A driver name marked `experimental`:** support exists and is on, but nobody has confirmed it. Try the lights and send a **Driver report**, good or bad. See [docs/supported-devices.md](docs/supported-devices.md).
- **`no`:** open a **Device support request**. A recording of the vendor app helps most; [docs/device-support](docs/device-support/README.md) shows how to make one that holds no personal data.
