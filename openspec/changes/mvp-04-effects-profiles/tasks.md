# Tasks

## 1. Wire types and dependencies

- [ ] 1.1 Add the latest major versions of `palette` to `lightsmith-effects`, and `insta`, `criterion` and `tempfile` as dev-dependencies where used (edition 2024, workspace dependency table). Verify that `cargo build --workspace` and `cargo deny check licenses` pass.
- [ ] 1.2 Depend on mvp-01's core wire types as they are: `ParamSpec`/`ParamKind`, `ParamValue` (`Bool`, `Number`, `Color`, `ColorList`, `Enum`), `EffectInfo`, `LinearRgb` and `LedPos`, and the sRGB ↔ linear conversions. Define none of them in this change (design D5). Verify with a compile-level test in `lightsmith-effects` that builds an `EffectInfo` with every `ParamKind` from `lightsmith_core` and round-trips it through JSON and TOML.

## 2. Effect trait, registry and parameter validation

- [ ] 2.1 Define the `Effect` trait (`info`, `set_param`, `is_animated`, `render`) and an effect `Registry` (id → constructor) in `lightsmith-effects`. Verify with a unit test that registers a dummy effect and constructs it by id.
- [ ] 2.2 Implement `validate(&EffectInfo, raw params) -> NormalizedParams`. It rejects unknown keys, wrong types, out-of-range numbers, bad enum values and bad color-list lengths, snaps numbers to their step, and fills in defaults. Verify with a table-driven unit test, one case per error path, each checking the error message names the key and the range.
- [ ] 2.3 Add string coercion for color, number and bool values using the shared color input parser (`warm white`, `ff0080`, `2700k`). Verify with unit tests, including that an unparseable color is rejected.

## 3. Built-in effects

- [ ] 3.1 Implement `static`, and a shared snapshot test harness. It renders a fixed layout (a 16-LED strip plus a 4×3 matrix) at given times and quantizes to hex strings for stable `insta` snapshots. Verify that the `static` snapshot is accepted and that `is_animated()` is false.
- [ ] 3.2 Implement `breathing` (Oklab/linear luminance scaling with `min_level`). Verify with insta snapshots at t = 0, ¼, ½ and ¾ of the period, plus a unit test that the min and max scale over a period are 0.2 and 1.0 (±0.01).
- [ ] 3.3 Implement `spectrum-cycle` (HSV hue → linear, design D3). Verify with insta snapshots at 3 time points, and a unit test that all LEDs are equal within a frame.
- [ ] 3.4 Implement `rainbow-wave` with `period_s`, `wavelength` and `direction`. Verify with insta snapshots for each direction, and a unit test that at t = 0 with wavelength 1 the hue rises monotonically from left to right across one full cycle.
- [ ] 3.5 Implement `gradient` (Oklab interpolation, `direction`, `speed`, animated only when speed > 0). Verify with insta snapshots, and a unit test that the red→blue midpoint equals the Oklab midpoint (within 1/255).
- [ ] 3.6 Register all five built-ins in the default registry. Verify with a unit test that the ids are exactly `static`, `breathing`, `spectrum-cycle`, `rainbow-wave` and `gradient`, and that every default lies within its spec range. Also verify determinism: rendering twice gives bit-identical output.
- [ ] 3.7 Add the `criterion` bench `lightsmith-effects/benches/render.rs`, which renders each built-in over 500 LEDs. Verify that `cargo bench -p lightsmith-effects` runs and reports per-effect times.

## 4. Layout and effect host

- [ ] 4.1 Implement `layout::build(devices, layout_order)` in `lightsmith-engine` (design D4). It returns `LedPos`s plus per-device ranges. Verify with insta snapshots for two strips, a matrix keyboard plus a single-LED mouse, and a `layout_order` override, plus a unit test that a shuffled input order gives an identical layout.
- [ ] 4.2 Implement effect groups keyed by (effect id, normalized params), with an epoch-preserving membership update (design D2). Verify with unit tests: join extends the layout without changing the epoch, leave rebuilds the layout, and the last leave drops the group.
- [ ] 4.3 Implement the `lightsmith-effects` host thread (design D1). It blocks on `recv()` when idle, uses a deadline tick loop when animated, renders non-animated groups once at command time, and skips missed ticks. It exposes a render counter for tests. Verify with unit tests using a fake frame sink: no renders while idle for 2 s, exactly one render for `static`, and no backlog after an injected slow render.
- [ ] 4.4 Add a tick-rate test: run an animated group for 10 s at 60 fps and assert that 600 ± 12 frames were rendered, and run it again at fps 30 (300 ± 6). If it fails on Windows, implement the high-resolution waitable-timer `Ticker` fallback from design D1 and re-run.
- [ ] 4.5 Implement mvp-02's `EffectProvider` trait on the host and write frames through each device's `FrameSink` (worker latest-frame slot). On device removal, remove the member. Verify with an engine test on virtual devices: applying an effect makes the workers receive frames within two ticks, and unplugging a virtual device keeps the others animating.

## 5. Brightness, IPC and CLI for effects

- [ ] 5.1 Check that effect frames reach mvp-02's worker as linear frames and are scaled by the entry's `brightness` there, with no brightness math in `lightsmith-effects`. Verify with an engine test: `static` `#ffffff` applied with `brightness: 0.5` records 188 per 8-bit channel on a virtual device.
- [ ] 5.2 Implement the `state.set_effect` handler. It validates everything first (`not_found` for an unknown effect, `invalid_params` for params, mvp-02's `invalid_params` for brightness outside 0.0–1.0, `unsupported` for a `zone:` selector), then applies through the desired-state store (design D9) with the optional `brightness`, reports devices without Direct mode with outcome `skipped` and busy/offline devices with `deferred`, and fails with `unsupported` when none support Direct mode. It emits `state.changed`. Verify with IPC integration tests against virtual devices, one per spec scenario, including the error paths.
- [ ] 5.3 Implement the `effects.list` handler, install the provider so hello advertises `state.effect` and `effects`, and add the `lightsmith-client` calls for both methods. Verify with an integration test that hello lists both capabilities and the result lists the five effects with their params.
- [ ] 5.4 Add `lightsmith effect list` (table and `--json`). Verify with a CLI integration test that checks the JSON envelope and exit code 0.
- [ ] 5.5 Add `lightsmith effect apply <effect> <selector> [--param k=v]... [--brightness B]` (0.0–1.0). A malformed `--param` gives exit 2. Verify with CLI tests for success, `invalid_params` → 2, unknown effect → 3, a device without Direct mode → 8, and `--brightness 1.5` → 2.
- [ ] 5.6 Add `lightsmith --standalone effect run ...`, which blocks until Ctrl+C, then stops the host, releases the mutex and exits 0. Make `effect run` without `--standalone` and `effect apply` with `--standalone` exit 2 with hints. Verify with CLI tests that send a console Ctrl+C event to a child process, plus an `ownership_conflict` → 7 test while a `lightsmithd run` test instance holds the mutex.
- [ ] 5.7 Add the `criterion` bench `lightsmith-engine/benches/tick.rs` for a full tick (render, brightness and slicing into 5 virtual worker slots, 500 LEDs). Verify that the median is ≤ 150 µs for every built-in in release mode.
- [ ] 5.8 Add an `#[ignore]` perf test that runs `lightsmithd run --virtual` with 500 virtual LEDs on `rainbow-wave` for 30 s and asserts that process CPU time is < 1% of the available CPU. Document how to run it in `docs/` (the perf section of the testing notes). Verify with a manual run on the dev machine.

## 6. File schema, atomic writes and config

- [ ] 6.1 Implement `atomic_write(path, bytes)` (temp file in the same directory, `sync_all`, then rename over the target, no explicit security descriptor so the ACL is inherited; design D12). Verify with tests: the target content is replaced, no `.tmp` is left over, a simulated failure before the rename leaves the old content intact, and on Windows the new file's DACL equals the directory's inheritable ACEs.
- [ ] 6.2 Implement versioned loading for state and profile files (design D8). Parse to `toml::Value`, require `schema`, run the migration chain, then deserialize, with errors for a missing or newer schema. Verify with unit tests for missing, current and newer schema.
- [ ] 6.3 Add the `[effects]` section (`fps` 1–240 default 60, `layout_order` list of device ids default empty) to mvp-02's config loader, using its validation and error reporting. Verify with loader tests: a missing section gives the defaults, `fps = 1000` gives a `config_invalid` warning naming `effects.fps`, 1000 and 1–240 with fps 60 used, and `layout_order = "a,b"` gives a `config_invalid` warning naming the expected type with the default used.
- [ ] 6.4 Wire config into the daemon. `effects.fps` and `layout_order` feed the host. Verify with an integration test that `fps = 30` gives 300 ± 6 frames in 10 s.
- [ ] 6.5 Take the data directory from mvp-02's resolution (service `%ProgramData%\Lightsmith`, `run`/standalone `%LOCALAPPDATA%\Lightsmith`, `LIGHTSMITH_HOME` override) and pass it to the state and profile stores. Verify with a test that a `LIGHTSMITH_HOME` instance writes only under that directory.

## 7. State persistence

- [ ] 7.1 Define the `state.toml` model: devices map with `brightness` (0.0–1.0 float) and the core `kind`-tagged `source` (off, static, hardware_mode with `mode_name`, effect with `effect_id`). Static colors collapse to one entry when uniform. Verify with a round-trip test covering all four source kinds, and an insta snapshot of the serialized TOML.
- [ ] 7.2 Implement the `StateStore` writer thread on mvp-02's desired-state persistence hook (1 s debounce as a constructor argument, 10 s max delay, flush when mvp-02's shutdown sequence calls it, retry on failure; design D7). Verify with tests using a short debounce and a temp dir: a burst of 20 changes gives 1 write, continuous changes give a write in every 10 s window, shutdown flushes, and a write error keeps the old file.
- [ ] 7.3 Seed restored entries into mvp-02's desired-state store so absent devices get them on `device.added`, and carry `brightness` with each entry (design D9). Verify with an engine test: an entry for an absent virtual device is applied when it's hot-added, `state.get` reports it, and the entry survives an autosave while the device is absent.
- [ ] 7.4 Implement restore at daemon start, before devices are published, in both service and `run` mode. Verify with a daemon integration test (`lightsmithd run` test instance with `LIGHTSMITH_HOME`): apply `rainbow-wave` to all, restart the daemon, and check that the same source, params and brightness are restored with no client call. Also check that a missing state.toml starts empty with no warning.
- [ ] 7.5 Implement corrupt-file handling. Rename to `state.toml.<YYYYMMDD-HHMMSS>.bak`, keep 5 backups, start empty, skip invalid entries with warnings, and back up before the first overwrite. Verify with tests for garbage TOML, a newer schema, one unknown effect id, and backup rotation at 6 files.
- [ ] 7.6 Add the warning codes `state_restore_failed`, `state_entry_skipped` and `state_save_failed` to mvp-02's `daemon.status` `warnings[{code, message}]` (design D11). Verify with an integration test that a corrupt state.toml shows `state_restore_failed` in `daemon.status`.
- [ ] 7.7 Make sure standalone mode never constructs the `StateStore` or reads state.toml. Verify with a CLI test: `--standalone color all red` leaves an existing state.toml byte-identical.

## 8. Profiles

- [ ] 8.1 Implement profile name validation and normalization (lowercase, `[a-z0-9][a-z0-9_-]{0,63}`, reject Windows reserved names) and the only name-to-path function (design D12). Verify with a table-driven unit test including `../evil`, `a\b`, `CON`, `Gaming` → `gaming`, and 65 characters.
- [ ] 8.2 Implement `ProfileStore` save (snapshot of the desired state, optional selector, required `overwrite` boolean, `already_exists` when the name is taken and `overwrite` is false, `{name, overwritten}` result, creates `profiles\` if missing, `atomic_write`) and list (sorted, `modified`, `device_count`, `valid: false` with `error` for broken files, empty list if the directory is missing). Verify with temp-dir unit tests for each spec scenario.
- [ ] 8.3 Implement profile load. Validate the whole file first (schema, effect ids, params). Then apply each listed device (source and brightness) through the desired-state store, leaving unlisted devices unchanged, and return the per-device result `{devices:[{id, outcome, code?, message?}]}` with `applied`, `deferred`, `absent` and `skipped` outcomes. Set `active_profile` on success; clear it on any later `state.*` mutation and when that profile is deleted. Verify with engine tests: a missing device has outcome `absent` and is applied on hotplug, a device without Direct mode is skipped, an unknown effect id applies nothing and keeps the previous `active_profile`, `state.get` reports `active_profile` after a load and omits it after a `state.set_color`, and a restart leaves it unset.
- [ ] 8.4 Implement delete (`not_found` if missing, state unchanged). Verify with a unit test.
- [ ] 8.5 Use mvp-02's `profiles.*` types in `lightsmith-proto` (`profiles.save {name, overwrite, selector?}` → `{name, overwritten}` is already defined there) and add only the optional list-entry fields `device_count`/`valid`/`error`, install the profile store so hello advertises `profiles`, and add handlers, `profile.changed {name, action}` notifications that are sent only on success, and `lightsmith-client` calls. Verify with IPC integration tests: a subscriber receives `saved`, `loaded` and `deleted`, a failed save sends no notification, `not_found` for a missing profile, `unsupported` for a schema-2 file, `already_exists` for overwrite without the flag, and hello listing `profiles`.
- [ ] 8.6 Add `lightsmith profile list|load|save [--force] [--selector]|delete` (`save` sends `overwrite: false` unless `--force`; `load` uses the contract exit rule), with `--json`, working against the daemon and with `--standalone` (except `save`, which exits 2 in standalone). Verify with CLI tests for the exit codes (0, 9 `already_exists` for overwrite without `--force` with the `--force` hint, 3 for not found, 2 for standalone save) and the JSON envelope.

## 9. End-to-end checks and docs

- [ ] 9.1 Run an end-to-end scenario on virtual devices: apply `rainbow-wave` to `all`, save profile `wave`, apply `static` red, load `wave`, restart the daemon, and confirm that the wave is restored and spans every device left to right. Verify that it passes in CI.
- [ ] 9.2 Manual hardware check with the mvp-03 devices and the installed service: a rainbow wave across all real devices, a profile saved from a non-admin account (file appears under `%ProgramData%\Lightsmith\profiles\` with the inherited ACL), a service restart that restores the wave, and an unplug/replug during an effect. Record the results in the change's PR description.
- [ ] 9.3 Document the `effect` and `profile` CLI commands, the parameter tables (design D6), the config.toml `[effects]` keys and the data-directory locations in `docs/` (the CLI reference). Verify that every documented example command runs against a virtual-device daemon.

## Workflow follow-up

- Archive the change after review, once mvp-05 confirms that the `effects.list` and `profiles.*` result shapes meet its MCP tool needs.
