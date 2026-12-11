# Proposal

## Why

Lightsmith is greenfield: there is no workspace, no shared types and no CI. All four later MVP changes (engine/IPC/CLI, hardware, effects/profiles, agent/MCP) need the same device model, error codes, color and selector grammar, driver traits and a hardware-free test device. Without that, they would each make up their own versions in parallel. This change is phase P0 (docs/PLAN.md §15). It sets up the shared vocabulary and the repo rules once, so that later changes only add behavior.

## What Changes

- Create the Cargo workspace (edition 2024, MSRV = current stable, latest dependency majors) with every contract crate stubbed: `lightsmith-core`, `lightsmith-drivers`, `lightsmith-effects`, `lightsmith-engine`, `lightsmith-proto`, `lightsmith-client`, `lightsmith-cli` (binary `lightsmith`), `lightsmithd` (binary `lightsmithd`), `lightsmith-mcp`.
- Implement the device model in `lightsmith-core`:
  - sRGB `Rgb`/`Rgbw` and linear `LinearRgb` color types, with quantization.
  - `DeviceId` with the contract format (including `net:0000:0000:<mac12>` and `net:0000:0000:h<hash>` network ids, and `#n` sibling suffixes from 2) and a stable hash discriminator.
  - `DeviceKind`, `DeviceStatus` (ok, offline, busy, access_denied, unsupported, error, with an optional hint), `DeviceInfo`, `Zone` (Single/Linear/Matrix, resizable range, optional driver-supplied positions), `Led` with a `LedPos` local position.
  - `ModeInfo`, `ModeParams` and `ModeSettings`.
  - `Caps`, `min_frame_interval` and `keepalive_interval`.
  - The desired-state `Source` enum.
  - The shared effect wire types `ParamSpec`, `ParamValue` and `EffectInfo`.
  - Every serialized enum uses snake_case.
- Add a color parser for every contract input form, and a selector parser (grammar only; resolution, including `not_found` for a selector that matches nothing, is mvp-02's).
- Add a `lightsmith_core::Error` type that carries the stable snake_case error codes (including `already_exists` and `rate_limited`), an optional reason, and their CLI exit-code mapping.
- Add a `paths` module (service root `%ProgramData%\Lightsmith\`, user root `%LOCALAPPDATA%\Lightsmith\`, `LIGHTSMITH_HOME` override) and a `logging` setup helper with tracing conventions.
- Add the driver contracts in `lightsmith-drivers`: the `Device`, `Detector` and `Bus` traits, the `Candidate` type, explicit static detector tables, a `detect` helper, and a `Transport` trait with a recording transport for golden-byte tests.
- Add a `virtual` driver:
  - Default fake devices: a 60-LED resizable strip, a 104-key matrix keyboard, 4 DIMMs with 8 LEDs each, and a single-LED mouse.
  - Configurable through a `[virtual]` table of `config.toml`, with fault injection (open failure, write failures, transient failures), open delay, write latency and devices without Direct mode.
  - Records every frame, mode change, resize and flash save for tests.
- Add repo governance:
  - LICENSE: GPL-3.0-or-later.
  - `GPL-3.0-or-later` SPDX headers, with a CI check.
  - The OpenRGB porting and attribution rule (only upstream GPL-2.0-or-later files, translation included).
  - `AGENTS.md` and `CONTRIBUTING.md`.
  - GitHub Actions CI: fmt, clippy `-D warnings` and test on windows-latest, plus a portable-crates build and test on ubuntu-latest.
  - cargo-deny license policy, Dependabot, and issue templates (bug, device request).

### Out of scope

- Any IPC, `lightsmith-proto` messages, the pipe server, or the `lightsmithd` daemon and Windows service behavior (including `install` and data-directory ACLs). The daemon and the CLI exist only as stubs here. Loading `config.toml` as a whole, device records on the wire, and selector *resolution* against live devices belong to `mvp-02-engine-ipc-cli`; `state.toml` persistence belongs to `mvp-04-effects-profiles`.
- Real hardware buses (HID, network), hotplug, LampArray, vendor drivers and Dynamic Lighting checks belong to `mvp-03-hardware`.
- Effects, the effect trait's rendering contract, checking parameter values against a `ParamSpec`, the layout, the canvas and profiles belong to `mvp-04-effects-profiles`.
- MCP, agent docs and release packaging belong to `mvp-05-agent-mcp-release`.
- macOS CI, the WinUI build, cargo-dist/MSI, NuGet Dependabot, and the driver-contribution issue template come after the MVP.

## Capabilities

### New Capabilities

- `device-model`: the shared domain vocabulary in `lightsmith-core` and the driver contracts in `lightsmith-drivers`. It covers color types and parsing, device identity and status, device and zone description, LED positions, modes, capabilities, the desired-state `Source`, the effect parameter wire types, the selector grammar, the error/code model, and the `Device`/`Detector`/`Bus`/`Transport` traits.
- `virtual-devices`: a hardware-free `virtual` bus and driver with configurable fake devices, fault injection and frame recording. Later changes use it for development and CI.
- `repo-governance`: the workspace layout and toolchain, licensing and SPDX/porting rules, the CI pipeline, the dependency license policy, Dependabot, issue templates, agent/contributor docs, and the file-path and logging conventions.

### Modified Capabilities

None. No specs exist yet.

## Impact

- **New code:** the entire repository skeleton under `crates/`, plus `.github/`, `deny.toml`, `rust-toolchain.toml`, `LICENSE`, `LICENSES/`, `AGENTS.md`, `CONTRIBUTING.md` and `tools/check-spdx.ps1`. `README.md` gains a License section.
- **Dependencies introduced:**
  - `serde`, `thiserror`, `csscolorparser`
  - `tracing`, `tracing-subscriber`, `tracing-appender`
  - `directories` (non-Windows path fallback)
  - `toml` (for the `[virtual]` table tests)
  - dev-only: `insta`, `proptest`, `assert_cmd`, `serial_test`
- **Downstream:**
  - `mvp-02` builds the engine, IPC and CLI on these types and error codes, uses `DeviceStatus` and `EffectInfo` in its wire records, resolves paths by scope, and embeds `VirtualConfig` in its `config.toml` loader.
  - `mvp-03` adds the HID and net `Candidate` variants and detectors to the static tables, uses `discriminator_from` for ids, reports `DeviceStatus` values, builds LampArray zones from driver-supplied positions, and uses `Transport` for golden tests.
  - `mvp-04` uses `ParamSpec`, `ParamValue`, `EffectInfo`, `LinearRgb` and `LedPos` from core (it does not redefine them), and returns `already_exists` for an existing profile.
  - `mvp-05` reuses the error codes (including `rate_limited`) and the selector grammar.
