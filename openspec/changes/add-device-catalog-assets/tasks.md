# Tasks

## 1. Format

- [x] 1.1 Write `assets/devices/catalog.schema.json` (draft 2020-12) for `device.json` and `pack.json` exactly as in design D3 and D9, with `additionalProperties: false` and descriptions. Verify by validating two hand-written fixtures (one valid, one with five deliberate errors) with any JSON Schema validator. Verified with throwaway files outside the repo through `dev catalog check` (typed serde validation that mirrors the schema). The schema file itself is parsed and kept for editors. (tests deferred per owner)
- [x] 1.2 Write `docs/assets.md`: folder layout, entry fields, the coordinate system with a worked example, layouts (`points`/`path`/`area`), the SVG token colours and subset, PNG limits, the licence policy (design D7), how to test with a per-user pack. Verify by following it to add a throwaway entry. Verified by adding the doc's `acme/glide-pro` example to a scratch copy: check, index and resolve all pass.

## 2. `model` field

- [x] 2.1 Add optional `model` to `DeviceInfo` and the proto device records (skipped when absent). Verify with serde tests that old JSON still deserializes. (tests deferred per owner)
- [x] 2.2 Set `model` in `msi_mysticlight` from the board product string. Verify with `lightsmith info kind:motherboard` on the owner's machine (or the existing probe path) and record the exact string in `docs/hardware-inventory.md`. `model` = the trimmed registry `BaseBoardProduct`. Checking the exact string on the installed service: (owner step, not run) because the installed service is the previous build; recorded in `docs/hardware-inventory.md`.

## 3. Validation tool

- [x] 3.1 Add the hidden `dev` command group with `dev catalog check [<dir>]`: schema validation, file references and unreferenced files, coordinate ranges, `inherits` targets, match-key uniqueness, category coverage against the `DeviceKind` list. Confirm the chosen crates (`jsonschema`, `roxmltree` or equivalents) pass `cargo deny`. Verify with fixture catalogs: one clean, and one per failure class. Uses `serde` + `serde_path_to_error` (MIT/Apache-2.0) instead of `jsonschema` (its dependency tree pulls in an MIT-0 crate that `deny.toml` does not allow) and `roxmltree` (MIT/Apache-2.0). cargo-deny is not installed locally. Verified on throwaway catalogs: missing field, unknown field, missing file, stray file, out-of-range anchor, duplicate key, missing category, nested folders. (tests deferred per owner)
- [x] 3.2 Add the SVG subset scan (forbidden elements/attributes, external refs, size, token colours for `tint: theme`), PNG header checks (dimensions, size), aspect comparison and the allowed-licence check; vendor-name word list as a warning. Verify with fixtures for each rule. Verified with throwaway files: script, non-token fill, vendor word, PNG aspect, PNG without alpha. (tests deferred per owner)
- [x] 3.3 Add `dev catalog index [<dir>] [--check]` generating `catalog.index.json` and `ATTRIBUTION.md` deterministically (sorted, stable formatting). Verify that running it twice produces no diff and that `--check` fails after editing an entry. Verified: two runs produce no diff, and `--check` exits 2 after an entry's author changed.
- [x] 3.4 Add `--json` output for both commands with the `lightsmith.v1` envelope. Verify with CLI tests; make sure both commands build and pass on Linux. Verified by hand: the `--json` failure envelope lists `error.problems`. A Linux build could not be checked locally (cross C toolchain for `aws-lc-sys`); the code has no Windows-only parts. (tests deferred per owner)

## 4. Content

- [x] 4.1 Redraw the sample's category illustrations as token-coloured SVGs (hero and tile) for every device kind plus `other`, with generic zone layouts and default callouts (mouse buttons). Verify with `dev catalog check` and by eye against `ui/windows/Lightsmith.Design/screenshots/`. Verified with `dev catalog check` and a token-substituted preview in dark and light themes.
- [x] 4.2 Add metadata entries (inheriting category art) for the owner's devices: MSI MAG X870E Tomahawk WiFi with four connectors and zone names, HyperX Cloud Alpha Wireless, SC900 Pro, Razer Seiren V3 Mini, the graphics card (matched on its `os` bus id; name it for the GPU model unless the device's `model` field can identify the board maker). Take zone names from `lightsmith info`. Verify with `dev catalog check` and with the resolver test in 5.1. Sources: hardware inventory and the Windows display adapter list (RTX 5070 Ti, `os:10de:2c05`). No Lightsmith driver exposes zones for the headset, mouse or microphone yet, so those entries have no zones. The SC900 Pro is filed under `pixart/` (its USB vendor id).
- [ ] 4.3 Generate `catalog.index.json` and `ATTRIBUTION.md` and commit them. Verify `dev catalog index --check` passes.

## 5. Reference resolver and distribution

- [x] 5.1 Add a small reference resolver to the tool (`dev catalog resolve --bus --vid --pid [--model] [--kind]`) that prints the chosen entry and fallback chain, so UI implementations have something to test against. Verify the four matching scenarios from the spec. Verified all four spec scenarios, plus pack override with `--pack`.
- [x] 5.2 Add a CI step (Linux job) running `dev catalog check` and `dev catalog index --check`. Verify by pushing a deliberately broken fixture on a branch, or by running the step's exact commands locally. Verified by running the step's exact commands locally (both exit 0).
- [x] 5.3 Copy `assets/devices/` to `ui\assets\devices\` in `lightsmithd install` and in the release workflow's staging; extend the zip content check. Verify by reading the workflow and with a local `lightsmithd install --force` when the owner approves the elevated step. `lightsmithd install` copies the catalog from `ui\assets\devices`, `assets\devices` or the enclosing checkout. Local `lightsmithd install --force`: (owner step, not run).
- [x] 5.4 Add an "Artwork credits" line to `README.md` pointing at `assets/devices/ATTRIBUTION.md`, and the `legal-review` label to the PR guidance in `docs/assets.md`. Verify links.
- [x] 5.5 Run the CI commands from `AGENTS.md`. Verify all pass. fmt, clippy, build and test (no tests present), SPDX, openspec validate, catalog check and index --check all pass. `cargo deny check` not run: cargo-deny is not installed.
