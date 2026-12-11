# Tasks

## 1. Workspace skeleton and licensing

- [x] 1.1 Create the root `Cargo.toml` workspace:
  - members: the nine contract crates under `crates/`
  - `edition = "2024"`, `license = "GPL-3.0-or-later"`, `rust-version` set to the current stable release, and `publish = false`
  - shared `[workspace.dependencies]`, each at its latest major on crates.io (any exception commented), and `[workspace.lints]`
  - `rust-toolchain.toml` pinning stable with rustfmt and clippy

  Verify that `cargo metadata` lists exactly the nine members, and that `cargo +<previous stable> check` refuses with the required version.
- [x] 1.2 Stub the library crates (`lightsmith-core`, `-drivers`, `-effects`, `-engine`, `-proto`, `-client`, `-mcp`), each with a `lib.rs` doc comment naming its responsibility. Stub the binaries `lightsmith-cli` (bin `lightsmith`) and `lightsmithd` (bin `lightsmithd`):
  - `--version` prints the version and exits 0
  - any other argument prints "not yet implemented" to stderr and exits 2

  Add an `assert_cmd` test per binary for both behaviors. Verify with `cargo test --workspace`.
- [x] 1.3 Configure lints:
  - `#![forbid(unsafe_code)]` in core, proto and effects
  - `clippy::undocumented_unsafe_blocks = "deny"` at workspace level

  Verify with a temporary local check that an `unsafe {}` in core fails to compile. Do not commit the check.
- [x] 1.4 Add `LICENSE` (the unmodified GPLv3 text), `LICENSES/GPL-3.0-or-later.txt`, and a License section in `README.md` stating `GPL-3.0-or-later`. Put `GPL-3.0-or-later` SPDX headers on every `.rs` file. Verify by diffing `LICENSE` against the FSF GPLv3 text and reading the README section.
- [x] 1.5 Write `tools/check-spdx.ps1`. It scans `crates/**/*.rs` and `build.rs`, fails and lists paths that lack the `GPL-3.0-or-later` SPDX first line, and fails on a `Ported from OpenRGB:` line missing an upstream path, a 40-hex commit or the `(upstream GPL-2.0-or-later)` note. Verify with fixture files under `tools/check-spdx-fixtures/` (good, good-port, missing, wrong-id MIT, wrong-id GPL-2.0-or-later, port-without-commit, port-without-upstream-license). A `-SelfTest` switch asserts each fixture's expected result.

## 2. Core error model

- [x] 2.1 Implement `ErrorCode`:
  - the eleven codes, including `already_exists` and `rate_limited`
  - snake_case serde, `as_str`, plus `FromStr` where unknown maps to `Internal`
  - `exit_code` (including 9 and 10)

  Verify with unit tests for every code's string round trip, the full exit table, and `exploded` → `internal`.
- [x] 2.2 Implement `Error { code, message, hint, reason, source }` with `thiserror`, constructors per code, `with_hint`, `with_reason` and `with_source`, and the `Result<T>` alias. Verify with unit tests on `Display`, hint presence, the `untrusted_server` reason scenario and `source()` chaining.

## 3. Colors

- [x] 3.1 Implement `Rgb`, `Rgbw`, `LinearRgb` (serde as an `{r,g,b}` float table) and `OutputFormat`, with a const sRGB decode LUT and an encode function. Verify with tests:
  - an exhaustive 0..=255 round trip
  - 0.5 linear → 188
  - clamping of over-range, negative and NaN values (proptest that it never panics)
  - the `LinearRgb` JSON shape
- [x] 3.2 Implement RGBW quantization (linear `min` extraction). Verify with tests for white → (0,0,0,255), red → (255,0,0,0) and a mixed color.
- [x] 3.3 Implement the hex, `off` and Kelvin parsing paths (Tanner Helland, 1000–40000 K). Verify with tests for `#F08`, `ff0080`, `abc` rejected, `#ff00` rejected, empty input, `OFF`, the 2700k ordering, 6600k ≥ 245, and 500k/50000k rejected with a range hint.
- [x] 3.4 Add `csscolorparser` and implement the `rgb()`/`hsl()`/named path, with the function allowlist and alpha rejection. Verify with tests for `rgb(255, 0, 128)`, `hsl(120, 100%, 50%)`, `RebeccaPurple`, `rgb(300,0,0)`, `rgb(255 0 0 / 50%)`, `oklch(...)` and `blurple`.
- [x] 3.5 Implement serde for `Rgb`: serialize to `"#rrggbb"`, deserialize through `parse_color`. Verify with JSON and TOML round-trip tests and the `"#ggg"` error test.

## 4. Device identity and kinds

- [x] 4.1 Implement `DeviceKind` with snake_case serde, `FromStr` (unknown → `invalid_params`, with a hint listing all kinds) and an `ALL` list. Verify with tests for `fan_hub` and `toaster`.
- [x] 4.2 Implement `DeviceId` with private fields, a validating constructor, `FromStr` (vid/pid normalized to lowercase), `Display`, string serde, reserved bus names and the `#n` ordinal (n ≥ 2). Verify with tests for every valid and invalid example in the spec, including the two `net:0000:0000:` network ids.
- [x] 4.3 Implement FNV-1a 64, `stable_hash_hex` and `discriminator_from`. Verify with golden tests pinning the hash of `AB/12 34` and two container-ID byte strings, the verbatim path for `A1B2-C3`, and `h` + `stable_hash_hex("wled-desk.local")` forming a valid `net` id.
- [x] 4.4 Implement `DeviceStatus` and the `StatusInfo { status, hint }` record (D15), with snake_case serde, hint skipped when absent, and lenient deserialization of unknown values. Verify with tests for the `access_denied` JSON, the hint-less `ok` JSON and `sleeping` → `error` with the hint.

## 5. Zones, modes, caps and device description

- [x] 5.1 Implement `LedPos` (serde `{x,y}`), `Led { name, local_pos }`, `ZoneShape` and `Zone`, with the `single`/`linear`/`linear_at`/`matrix` constructors and their invariants (D6). Verify with tests for the `LedPos` JSON shape, linear positions, driver-supplied positions kept and not resizable, a NaN position rejected, matrix out-of-range, duplicate and size-mismatch errors, a single zone with 2 LEDs, and a resizable matrix rejected.
- [x] 5.2 Implement `Zone::resize`. Verify with tests for resizing to 120, 0 and 301 (zone unchanged after a failure), and for a fixed zone returning `unsupported`.
- [x] 5.3 Implement `Direction`, `ModeParams`, `ModeSettings`, `ModeInfo` and `ModeParams::validate`. Verify with tests for valid speed, speed 150, speed on a mode with no speed, and too many colors.
- [x] 5.4 Implement `Caps` (`#[non_exhaustive]`, including `output_format`) and `DeviceInfo`, with `led_count`, `zone_offsets`, `zone_by_name` and `validate`:
  - unique zone names
  - keepalive ≥ min frame interval
  - Direct is mode 0 when the direct cap is set

  Verify with tests for offsets 0/8/68, duplicate zone names, the 10 ms keepalive error, the unknown zone `not_found`, and the Direct-first error.
- [ ] (deferred: tests) 5.5 Snapshot-test the `DeviceInfo` JSON serialization with `insta`, using a 3-zone example. Verify that the snapshot is committed and stable.
- [ ] (deferred: tests) 5.6 Add the wire-enum casing test (D16): one value of each serialized core enum, checked against its snake_case string and parsed back. Verify that it covers `fan_hub`, `matrix`, `rgbw` and `up` from the spec scenario.

## 6. Desired-state Source and effect wire types

- [x] 6.1 Implement `ParamValue` (`#[non_exhaustive]`, `Bool`/`Number`/`Color`/`ColorList`/`Enum`) with the untagged serde rules of D8. Verify with tests for `true`, `3`, `"#ff0080"`, `"left"`, `["red","#0000ff"]` and the mixed-array rejection, in JSON and TOML.
- [x] 6.2 Implement `ParamKind`, `ParamSpec` (flattened `type`) with `check()`, and `EffectInfo`. Verify with the `period_s` JSON-shape test, the default-out-of-range `check()` failure, an empty enum options failure, and the `rainbow-wave` `EffectInfo` round trip.
- [x] 6.3 Implement `Source` with the `kind`-tagged serde. Verify with the `{"kind":"static","colors":["#ff0000"]}` test, the `hardware_mode` and `effect` TOML round-trip tests, and the `{"kind":"disco"}` rejection test.
- [x] 6.4 Implement `Source::validate(&DeviceInfo)`. Verify with tests for a 1-color fill, 5 colors on 69 LEDs, an unknown mode name returning `not_found`, invalid mode settings, and `external` returning `unsupported`.

## 7. Selector grammar

- [x] 7.1 Implement the `Selector` enum, a comma/quote-aware splitter, and the prefix dispatch to `DeviceKind`/`DeviceId`, with element index and offset in errors. Verify with tests for the union example, the zone selector, the bare device id, and every error scenario in the spec (empty input, `all,`, `kind:toaster`, zone without a name, unterminated quote, `keyboard` with its hint).
- [x] 7.2 Implement canonical `Display` for selector lists, quoting only when needed. Verify with the spec round trip plus a proptest on generated selector lists.
- [x] 7.3 Implement `NameGlob` (`*`, `?`, case-insensitive, anchored). Verify with tests for `*trident*` matching, `Trident` not matching, `?` matching one char, and an empty name being rejected at parse.

## 8. Paths and logging

- [x] 8.1 Implement `paths::Paths::resolve(Scope)` (D12):
  - `LIGHTSMITH_HOME` for both scopes; otherwise `%ProgramData%\Lightsmith` for `Scope::Service` and `%LOCALAPPDATA%\Lightsmith` for `Scope::User`; non-Windows fallbacks
  - accessors for config, state, profiles, profile(name) and logs
  - create-on-demand (no ACLs)
  - profile-name validation (separators, `..`, reserved device names such as `CON`/`NUL`/`COM1`)

  Verify with tests that set env vars in a serialized test (`serial_test`): the service root, the user root, the override for both scopes, `..\evil`/`CON` rejected, and the missing-variables error for each scope.
- [x] 8.2 Implement `logging::init` behind the core feature `logging`:
  - `LIGHTSMITH_LOG` `EnvFilter`, with a fallback to `info` and a warning
  - a stderr console layer and a daily rolling file layer that keeps 7 files, under the logs directory of the `Paths` passed in

  Verify with an integration test that runs a child process, captures stdout (asserting it is empty) and asserts that the log file exists under `LIGHTSMITH_HOME\logs`.

## 9. Driver contracts

- [x] 9.1 In `lightsmith-drivers`, define:
  - the `Frame<'_>` enum
  - the `Device` trait with `unsupported` defaults for resize and save
  - the `Detector` trait (with the default `identify` method, D15) and the `Bus` trait
  - the `#[non_exhaustive]` `Candidate` enum
  - `DetectReport` and `DetectFailure` (including `device_id: Option<DeviceId>`)

  Verify that the crate compiles and that a doc test shows a trivial `Box<dyn Device>`.
- [x] 9.2 Implement `detect(&[&dyn Bus])` with first-match-wins precedence and per-candidate and per-bus error isolation. Verify with unit tests using in-test mock buses and detectors: first match wins, the open failure is isolated (2 devices, 1 failure carrying the id from `identify`), an unmatched candidate is ignored, and a scan failure still processes other buses.
- [x] 9.3 Implement the `Transport` trait and `RecordingTransport`: an op log, scripted reads, golden-file comparison (a hex text format) with an index/offset/hex diff message, and `device_io` when scripted reads run out. Verify with tests for a golden match, a one-byte mismatch message and an exhausted read.
- [x] 9.4 Add a frame-length check helper used by drivers before any I/O. Verify with a test where a mock driver on `RecordingTransport` gets a 10-color frame for 69 LEDs, returns `invalid_params`, and records zero ops.

## 10. Virtual driver

- [x] 10.1 Implement `VirtualConfig` and `VirtualDeviceSpec` (serde, `deny_unknown_fields`, including `direct`, `open_delay_ms` and `write_latency_ms`), `VirtualFault` (including `write_fails_next`), and `validate()`:
  - LED range
  - `leds`/`format` only on strips
  - duplicate ids
  - keepalive ≥ interval
  - mapping errors to `invalid_params`

  Verify with TOML tests for the custom list, the empty table defaults, `colour` unknown, `leds = 0`/`301`, `leds` on a keyboard, kind `fan`, a duplicate serial, and keepalive 20 < 50.
- [x] 10.2 Implement the device builders for strip, keyboard (the 6×22 ANSI table with 104 mapped cells), DIMM and mouse, with the specified modes, caps and id scheme, and the `direct = false` variant. Verify with tests for each device's shape, the default ids, identical ids across two enumerations, and a no-Direct strip whose modes start with `Static`.
- [x] 10.3 Implement the recording registry (`recording(&DeviceId)`, `clear_recordings`, a 4096-event ring, and the per-id fault write counters). Verify with tests for a verbatim frame, 5000 → 4096 events, unknown id → `not_found`, and a cross-thread read.
- [x] 10.4 Implement the `VirtualDevice` `Device` impl:
  - `write_frame` (format and length checks, `unsupported` without Direct, faults, `write_latency_ms`)
  - `set_mode` (index check → `not_found`, settings validation)
  - `resize_zone`
  - `save_to_flash` (keyboard only)
  - `close`

  Verify with tests for every scenario in "Virtual hardware modes", "Virtual zone resize", "Fault injection" (write paths, including the transient failure across a reopen), "Virtual pacing hints" (slow writes) and "RGBW virtual output".
- [x] 10.5 Implement `VirtualBus` and `virt::DETECTORS` (with `identify`), register them in `lightsmith_drivers::buses()` behind the `virtual` feature, and add `open_fails` and `open_delay_ms`. Verify with integration tests through `detect`: 7 default devices in order, disabled yields none, `open_fails` gives 1 failure (carrying the strip's id) plus 6 devices, and a 3 s open delay still yields the device. Check pacing values in the descriptions.

## 11. Dependency policy, CI and repo automation

- [x] 11.1 Write `deny.toml`: the GPL-3.0-compatible license allow list including `Unicode-3.0`, workspace crates as `GPL-3.0-or-later`, a crates.io-only source policy, advisories, and multiple-versions set to warn. Verify that `cargo deny check` passes locally. Temporarily point a scratch dependency at a GPL-2.0-only crate in a throwaway branch and confirm the check fails.
- [x] 11.2 Write `.github/workflows/ci.yml`:
  - a `windows` job: fmt, clippy `-D warnings`, test, cargo-deny action, `pwsh tools/check-spdx.ps1` (plus `-SelfTest`)
  - a `portable` ubuntu job over `PORTABLE_CRATES`, with drivers at `--no-default-features --features virtual`
  - rust-cache

  Verify by pushing a branch and seeing both jobs pass.
- [x] 11.3 Add `.github/dependabot.yml` (cargo with grouped minor/patch updates and separate major-version PRs, and github-actions, weekly). Verify that GitHub's Dependabot tab shows both ecosystems after the push.
- [x] 11.4 Add the issue forms `.github/ISSUE_TEMPLATE/bug.yml` and `device-request.yml` (VID and PID required, `lightsmith --json devices` output, OpenRGB support, an optional capture), and `config.yml` with blank issues disabled. Verify by opening the new-issue page on GitHub: only the two forms appear, and an empty VID cannot be submitted.

## 12. Contributor and agent docs

- [x] 12.1 Write `AGENTS.md`:
  - the CI commands in CI order
  - the crate map
  - "contracts come from `openspec/config.yaml`"
  - error-code and logging conventions (no stdout, the field names), and the service vs user data roots with `LIGHTSMITH_HOME`
  - SPDX (`GPL-3.0-or-later`) and porting rules (upstream GPL-2.0-or-later only, translation included)
  - enabling virtual devices with `[virtual] enabled = true`
  - the OpenSpec workflow

  Verify by running each listed command, in order, on a clean checkout.
- [x] 12.2 Write `CONTRIBUTING.md` with the human workflow, the GPL-3.0-or-later license note, the OpenRGB porting rule (including that translating to Rust is still porting) with an attribution header example, and the device-request process. Verify that the header example passes `tools/check-spdx.ps1` when pasted into a fixture.

## 13. Integration check

- [ ] (deferred: needs CI run) 13.1 From a clean clone on Windows, run the full CI command sequence from `AGENTS.md`, and run the portable job's commands under WSL or on the Ubuntu runner. Verify that all pass and that `openspec validate mvp-01-foundation --strict` passes.
- [ ] (deferred: repo settings not changed) 13.2 Enable branch protection on `main`, requiring the `windows` and `portable` checks. Verify that a PR with a deliberate fmt error is blocked from merging.

## Workflow follow-up

- Archive the change after review, so `device-model`, `virtual-devices` and `repo-governance` become main specs before `mvp-02-engine-ipc-cli` is applied.
