# Tasks

## 1. Profile store

- [ ] 1.1 Confirm the current profile loader ignores an unknown `[meta]` table (so a new file loads in an old daemon); if it rejects unknown tables, record that in design "Risks" and in the release notes. Verify with a test that loads a profile containing `[meta]` using the pre-change parser path.
- [ ] 1.2 Add `[meta]` (`display_name`, `icon`, `order`) to the profile store: parse with validation (bad values dropped with a warning, profile still valid), write, and keep on overwrite when fields are omitted. Verify with unit tests for each field, each invalid value and the overwrite-keeps-meta case.
- [ ] 1.3 Implement preview computation (design D4) for `static`, `effect`, `hardware_mode` and `off`, with brightness applied and an mtime cache. Verify with tests for the four spec scenarios and that no device write occurs (recording transport stays empty).
- [ ] 1.4 Sort `profiles.list` by `order` then `name`. Verify with a test mixing ordered and unordered profiles.

## 2. Protocol and handler

- [ ] 2.1 Extend `ProfileSummary` (`display_name`, `icon`, `order`, `preview`) and `ProfilesSaveParams` (three optional fields), add `profiles.set_meta` types, `ProfileAction::Updated` and the `scene_meta` hello capability. Verify with serde round-trips and that old JSON without the fields still deserializes.
- [ ] 2.2 Implement the `profiles.set_meta` handler (set / null-clears / absent-untouched, `not_found`, `invalid_params`, `profile.changed` with `updated`, active profile untouched). Verify with integration tests on a test instance.
- [ ] 2.3 Pass metadata through `profiles.save`. Verify the two "Metadata on save" scenarios.

## 3. CLI

- [ ] 3.1 Add the `scene` command group as an alias of `profile` with scene wording in help and human output. Verify that `--json` output of `scene list|load|save|delete` is identical to the `profile` forms.
- [ ] 3.2 Add `scene edit` and the metadata flags on `scene save`; list valid icon ids in the `invalid_params` hint; return `unsupported` when the daemon lacks `scene_meta`. Verify with CLI tests.
- [ ] 3.3 Implement `scene starter [--force]` (design D6): snapshot state, create the four scenes via `state.*` + `profiles.save`, restore the snapshot, report created/skipped. Verify against virtual devices that the end state equals the start state and that `--force` overwrites.
- [ ] 3.4 Make the same commands work with `--standalone`. Verify with `lightsmith --standalone --virtual scene list`.

## 4. MCP and docs

- [ ] 4.1 Update `load_profile`/`save_profile` descriptions and the `not_found` hint to include display names. Verify with the MCP tool-list snapshot test and the hint test.
- [ ] 4.2 Update `docs/cli.md` (scene commands, icon ids), `docs/protocol.md` (`profiles.set_meta`, new fields, `[meta]`), `docs/agents.md` ("a scene is a profile"). Verify the examples against a dev daemon.
- [ ] 4.3 Run the CI commands from `AGENTS.md` and the portable-crate Linux build. Verify all pass.
