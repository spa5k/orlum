# Proposal

## Why

Orlum grew fast: about 112k lines of Rust and 37k lines of C# in a few weeks, most of it in
`orlum-drivers` (63k lines, 132 files). Two read-only reviews on 2026-12-15 found no
crash-on-device-input bugs in library code, but did find patterns that make every future
change more expensive:

- Driver boilerplate copied many times: 9 identical `fn hid(c: &Candidate)` helpers,
  26 `open_hid` functions (Windows and stub), 14 identical `check_open()`s, 6 identical test
  transports, and 64 hand-written 13-field `DeviceInfo { .. }` literals. A new `DeviceInfo`
  field means editing about 60 places.
- Per-frame allocation in the engine: about 4 or 5 allocations and 3 full frame copies per
  device per frame (`worker.rs` `apply_current` and `encode`, `effects/host.rs`).
- Device events repeat `device_id`/`bus`/`driver` by hand (and 17 forget them) because no
  tracing span carries them.
- Oversized files: `orlum-proto/src/types.rs` (1,598 lines), `os/nvapi` (1,532),
  `os/adlx.rs` (1,503), `engine/src/config.rs` (1,452 lines, 20 near-identical loaders),
  `os/gpu_i2c/gigabyte.rs` (1,416); in C#, a 3,422-line `DevicePage` partial class.
- Crate layering: `orlum-effects` depends on `orlum-engine` (and so on all drivers) only for
  `host.rs` and `config.rs`.
- Errors lose their cause: 174 sites format the cause into a message; `with_source` is used 21
  times. Reason codes are 40 untyped string literals.
- The Windows app's logic (previews, layouts, planners) is untested: one test file, 14 tests.

This change also records the strict lint policy added on 2026-12-15 (see `design.md`), which
keeps these problems from coming back.

## What Changes

- **Lint policy (done):** `pedantic` plus hand-picked `nursery`/`restriction` lints enforced,
  a per-crate lint ratchet (`tools/lint-ratchet.ps1`, `tools/lint-baseline.json`), ast-grep
  rules for Orlum conventions (`sgconfig.yml`), strict .NET analyzers with warnings as
  errors, and `docs/linting.md`.
- **Shared driver helpers:** `Candidate::as_hid()`/`as_smbus()`, one `hid::open_device`,
  `ensure_open`, `DeviceInfo::new(..)` plus `with_*` setters, `Rgb::to_array()` and a
  `ChannelOrder` packer, `crate::test_util` for the recording transport and candidate builders,
  one hex formatter in `orlum_core`.
- **Engine frame path without per-frame allocation:** reuse buffers in `worker.rs` and
  `effects/host.rs`.
- **Tracing spans:** one `device` span per worker and around `detector.open`, carrying
  `device_id`, `bus`, `driver`.
- **Errors:** `orlum_core::reason` constants for every reason code in `openspec/config.yaml`;
  `.with_source(e)` instead of formatting causes; module-local `PacketError` and
  `ReassembleError` folded into `orlum_core::Error`.
- **Splits:** the five largest Rust files and the C# `DevicePage` (one panel per device kind),
  without behaviour changes.
- **Layering:** `orlum-effects` depends on `orlum-core` only; the effect host moves to
  `orlum-engine`.
- **Visibility:** driver modules used only inside `orlum-drivers` become `pub(crate)`, so dead
  code is reported.
- **Windows app tests:** move UI-free logic into a portable `Orlum.App.Core` library and test
  it.

### Out of scope

- Behaviour changes, new features and wire-format changes. Every step keeps the IPC, CLI and
  MCP contracts byte-for-byte, except the internal type rename in task 5.3.
- Driving every ratchet count to zero. The ratchet only needs to trend down.

## Capabilities

### New Capabilities
- `code-health`: the lint policy, the ratchet and the project rules that CI enforces.

### Modified Capabilities
<!-- None: the refactors keep every existing requirement. -->

## Impact

- All crates, the Windows app and CI. No user-visible change; the installed service and the
  app behave the same.
- Contributors and agents must keep the ratchet baseline in step (`AGENTS.md`).
