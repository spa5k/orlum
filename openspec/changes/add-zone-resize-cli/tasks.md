# Tasks

## 1. Defaults and config

- [ ] 1.1 Add `default_led_count: Option<u32>` to the core `Zone` (not serialized) and set it in `msi_mysticlight` (60 for `JAF`, `JARGB 1..3`) and the virtual strip. Verify with a unit test that the default is inside each zone's resizable range.
- [ ] 1.2 Parse `[zones."<device-id>"]` in `lightsmith-engine/src/config.rs` (zone name → count, non-negative integers; unknown ids kept, not errors) and add the precedence resolver from design D4 with the "both sections set" warning and clamping. Verify with unit tests for each precedence level and for clamping.
- [ ] 1.3 Use the resolver at device open instead of the direct `[hid.msi_mysticlight]` lookup. Verify with `lightsmith --standalone --virtual info` and, on the owner's machine, that the Mystic Light headers report 60 with an empty config.

## 2. Protocol and engine

- [ ] 2.1 Add `devices.resize_zone` params/result types and the `zone_resize` hello capability to `lightsmith-proto`. Verify with serde round-trip tests, including "both `led_count` and `default`" rejected.
- [ ] 2.2 Add `CallerPrivilege` to the request-handler entry point and fill it in `lightsmithd` from the pipe client token (design D3); `run` and standalone pass "allowed". Verify with a unit test on the decision function and a manual call from a normal and an elevated terminal against the installed service.
- [ ] 2.3 Implement the config writer with `toml_edit`: set/remove a key under `[zones."<id>"]`, temp file + atomic rename, fail closed on a parse error. Add `toml_edit` to `deny.toml` allowances if needed. Verify with tests that comments and other sections survive and that removing the last key removes the table.
- [ ] 2.4 Implement the handler: validation (`not_found`, `unsupported`, `invalid_params`/`out_of_range`), write config first, then queue a `Resize` command on the device worker, then `device.changed`. Offline devices persist only. Verify with integration tests against virtual devices on a test instance, including the offline and unwritable-config cases.
- [ ] 2.5 Implement the desired-state refit (static truncate/pad, effect re-layout) for resize and for `profiles.load`/state restore onto a different length. Verify with tests for shrink under static and grow under an effect.

## 3. CLI

- [ ] 3.1 Add the `zone resize` subcommand (`<device> <zone> <count> | --default`), single-device resolution, human and `--json` output, exit-code mapping. Verify with CLI integration tests: success, ambiguous selector, non-numeric count, `not_elevated` (simulated privilege).
- [ ] 3.2 Add the same path to `--standalone` (writes the user-scope `config.toml`). Verify with `lightsmith --standalone --virtual zone resize ...` followed by `info`.

## 4. Docs and checks

- [ ] 4.1 Update `docs/cli.md` (command, examples, elevation note), `docs/protocol.md` (method, privilege rule, `[zones]` section), `docs/supported-devices.md` (default counts per driver) and `docs/agents.md` (the "wrong number of lights" recipe; no MCP tool). Verify the commands as written against a dev daemon.
- [ ] 4.2 Run the CI commands from `AGENTS.md` (`fmt`, `clippy`, `test`, `deny`, SPDX) and the portable-crate Linux build. Verify all pass.
- [ ] 4.3 Owner check on hardware: with the service installed, run `lightsmith zone resize <board> "JARGB 3" <real count>` from an elevated terminal and confirm a wave effect spans the cooler correctly; record the result in `docs/hardware-inventory.md`.
