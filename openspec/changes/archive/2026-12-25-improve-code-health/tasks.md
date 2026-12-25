# Tasks

## 1. Lint policy

- [x] 1.1 Fix the cargo manifest warnings (unused workspace dependencies, unused `directories`/`serde_json` in `orlum-core`, inherited `repository`). Verify `cargo build --workspace` prints no warnings.
- [x] 1.2 Apply clippy's machine-applicable fixes for the pedantic and selected lints across the workspace. Verify the workspace builds and `cargo test --workspace` passes.
- [x] 1.3 Write the three-tier `[workspace.lints]` policy and `clippy.toml`; fix every enforced hit by hand. Verify `cargo clippy --workspace --all-targets -- -D warnings` passes.
- [x] 1.4 Add `tools/lint-ratchet.ps1` and `tools/lint-baseline.json`. Verify a deliberate `.unwrap()` in a driver fails the check and `-Update` refuses it.
- [x] 1.5 Add `sgconfig.yml`, the eight rules in `tools/ast-grep/rules/` and their tests. Verify `ast-grep test` passes and `ast-grep scan` has no error-level hits.
- [x] 1.6 Turn on .NET analyzers with warnings as errors and fix every hit. Verify `dotnet build` and `dotnet test` of `Orlum.sln` pass with 0 warnings.
- [x] 1.7 Wire the checks into `.github/workflows/ci.yml` and `AGENTS.md`; write `docs/linting.md`.

## 2. Shared driver helpers (no behaviour change)

- [x] 2.1 Add `Candidate::as_hid()`/`as_smbus()` and replace the 10 local `fn hid(c)` helpers (and their `#[allow(unreachable_patterns)]`). Verify with `cargo test -p orlum-drivers`.
- [x] 2.2 Give `hid::transport::open_interface` a non-Windows stub and add one `hid::open_device`; replace the 26 per-driver `open_hid` functions. Verify the Windows tests and the portable Linux build.
- [x] 2.3 Add `ensure_open(closed, id)` beside `check_frame_len` and replace the 14 `check_open()` copies.
- [x] 2.4 Promote `corsair::test_util` to `crate::test_util` (`#[cfg(test)]`): one shared recording transport and `candidate(vid, pid, ifaces)` builder; delete the 6 copies.
- [x] 2.5 Add `DeviceInfo::new(..)` with `with_*` setters and convert the 64 literals in `orlum-drivers`. Verify golden tests are unchanged.
- [x] 2.6 Add `Rgb::to_array()` and a `ChannelOrder` packer (reuse `pack/render.rs` logic); convert the 14 hand-written packings. Move the 5 hex formatters to `orlum_core::hex`.
- [x] 2.7 One shared mDNS browser (`net::mdns`) for WLED, Hue, Elgato and Nanoleaf, and one `ureq` agent/status mapper (`net::http_util`).
- [x] 2.8 Add ast-grep rules that keep 2.1, 2.5 and 2.6 from regressing (`use-candidate-as-hid`, `deviceinfo-constructor`, `use-rgb-pack`).

## 3. Engine frame path

- [x] 3.1 `worker.rs`: stop cloning the current frame in `apply_current`; encode into a reused pair of buffers so the `last_encoded` comparison still works. Verify with a counting allocator test that a steady effect allocates nothing per frame after warm-up.
- [x] 3.2 `effects/host.rs`: hand spent frame Vecs back to the host for reuse instead of `to_vec()` per member per tick.
- [x] 3.3 Add the `criterion` benches deferred in `mvp-04-effects-profiles` 3.7 and 5.7 to measure the change.

## 4. Observability

- [x] 4.1 Open an `info_span!("device", device_id, bus, driver)` in `worker::run` and around `detector.open` (`engine.rs`); remove the hand-repeated fields from events inside. Verify the log of a virtual daemon run shows the fields on every device event.
- [x] 4.2 Bring `ast-grep/device-event-fields` to zero and make the rule an error.

## 5. Errors

- [x] 5.1 Add `orlum_core::reason` constants for every reason code in `openspec/config.yaml`; replace the string literals. Add an ast-grep rule against new literal reasons.
- [x] 5.2 Replace formatted causes with `.with_source(e)` and bring `ast-grep/keep-error-source` down (start with `orlum-support`, `orlumd`).
- [x] 5.3 Rename `HueForarParams` to `HueForgetParams` (Rust type name only; the wire shape is unchanged).
- [x] 5.4 Fold `PacketError` and `ReassembleError` into `orlum_core::Error`; replace the 29 `Result<T, String>`.

## 6. Splits and layering

- [x] 6.1 Split `orlum-proto/src/types.rs` by area and generate the method list, renames, `method()` and decode match from one `methods!` table.
- [x] 6.2 Split `os/nvapi`, `os/adlx.rs` and `os/gpu_i2c/gigabyte.rs` into `ffi`, `probe`, data tables and `tests` modules.
- [x] 6.3 Turn `engine/src/config.rs` into `config/` with one file per section and typed field helpers replacing the 20 hand-written loaders.
- [x] 6.4 Move `effects/src/host.rs` and `config.rs` into `orlum-engine`; `orlum-effects` depends on `orlum-core` only. Verify the portable Linux job.
- [x] 6.5 Make driver modules used only inside `orlum-drivers` `pub(crate)`; remove the dead code this reveals; lower the `unreachable_pub` baseline.

## 7. Windows app

- [x] 7.1 Split `DevicePage` into one panel per device kind behind a common interface, plus a shared `UiFactory` (Surface, Heading, `S()`); remove the duplicated swatch palette, scene-name dialog and throttle setup.
- [x] 7.2 Device-page preview: render once per frame into reused buffers; cache the layout per zone signature.
- [x] 7.3 One `CancellationTokenSource` per page, cancelled in `OnNavigatedFrom`; a generation guard in `LightingStore.RefreshAsync`.
- [x] 7.4 Move `EffectPreview`, `DeviceSectionPlanner`, `KeyboardLayouts`, `NavigationModel`, `CatalogSvg`, `ColorThrottle` and `DevicePreview` into a portable `Orlum.App.Core` and add tests.
- [x] 7.5 Replace the string `"Ls..."` resource lookups with typed constants (`Res.*`), renaming the prefix.

## 8. Keep going down

- [x] 8.1 Each change that touches a crate lowers at least one of its ratchet counts. Move a lint to the enforced tier when it reaches zero everywhere. (Ongoing. So far `unreachable_pub`, `unwrap_used`, `panic` and `unnecessary_wraps` reached zero and were promoted; the empty `deviceinfo-constructor`/`use-rgb-pack` entries left the baseline.)
