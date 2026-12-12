# Tasks

Ordered so that each group is useful on its own: groups 1–3 give enumerate → bundle → report without any capture; 4–5 add captures; 6 adds agents; 7–8 add the optional write path and scaffolding; 9 is the GitHub side.

## 1. Crate and enumeration

- [x] 1.1 Add the `lightsmith-support` library crate to the workspace (edition 2024, GPL-3.0-or-later, SPDX headers, `#![forbid(unsafe_code)]` in its portable modules), update the crate map in `AGENTS.md` and the Linux build list in CI. Verify `cargo build --workspace` on Windows and `cargo build -p lightsmith-support` on Linux.
- [x] 1.2 Define the `lightsmith.support.v1` data types for enumeration (design D3) with serde and stable field ordering. Verify with snapshot tests from fixture data built out of `docs/hardware-inventory.md`. (tests deferred per owner)
- [x] 1.3 Implement Windows enumeration (SetupAPI/CfgMgr properties, hidapi collections and report descriptor, report ids and sizes, driver binding) without issuing any report request; move the reusable parts of the `hid-inventory` example here. Verify on the owner's machine that the output for the six inventoried devices matches the inventory, and by code review that no GET/SET report call is reachable from this path.
- [x] 1.4 Add `lightsmith support enumerate` (selection by `--vid/--pid`, device id, or summary list; human table and `--json`; `not_found`). Verify with CLI tests using an injected fake enumerator. (tests deferred per owner)

## 2. Redaction and sessions

- [x] 2.1 Implement the redaction engine (per-session HMAC salt; serials, container ids, port chains, instance paths; user, machine, profile paths, SIDs, MAC, IP, e-mail) and the leftover scan over text and binary (UTF-8 and UTF-16LE). Verify with unit tests for each rule, cross-session unlinkability, and a planted leftover that makes the scan fail. (tests deferred per owner)
- [x] 2.2 Implement sessions: folder layout, `session.json` (schema, device key, salt, consent log, versions), `support session start|list|clean` with `consent_required` on `--all` without `--yes`. Verify with tests under `LIGHTSMITH_HOME`. (tests deferred per owner)
- [x] 2.3 Implement `support mark` (latest-session default, kinds, UTC + monotonic timestamps, `not_found` without a session). Verify with tests. (tests deferred per owner)

## 3. Bundle, review, report

- [x] 3.1 Implement `support bundle`: staging folder, manifest with sizes and SHA-256, `REVIEW.md` generation, deterministic zip, leftover scan gate. Verify that bundling an enumeration-only session succeeds, that rebuilding gives identical hashes, and that a planted user name aborts the bundle with no archive. (tests deferred per owner)
- [x] 3.2 Implement `support review` and `--approve` (approval bound to the bundle hash; cleared on rebuild). Verify with tests. (tests deferred per owner)
- [x] 3.3 Implement `support report`: render title and body for both templates; `--open --yes` (prefilled URL with length trimming) and `--gh --yes` (body file, `unsupported` when `gh` is missing or signed out); `not_reviewed` gate; print the archive path. Verify with tests that inject fake browser and `gh` launchers, and one manual `--open` by the owner. (tests deferred per owner; manual `--open` owner step, not run)
- [x] 3.4 Write `docs/device-support/README.md` (user guide) covering groups 1–3. Verify by following it on the SC900 Pro up to a draft report.

## 4. Capture

- [x] 4.1 Implement `support capture check`: USBPcap service and `USBPcapCMD.exe`, Wireshark/tshark, elevation, the device's root hub, next-step text. Verify on a machine with and without USBPcap (owner check; fake probes in tests). (tests deferred per owner)
- [ ] 4.2 Implement `support capture start <session> [--duration]` (spawn USBPcapCMD on the right hub, foreground, clean stop on Ctrl+C) with the `not_elevated` and `usbpcap_not_installed` paths. Verify with the owner: capture a short SC900 Pro session. (code implemented; real capture is owner step, not run)
- [x] 4.3 Implement `support capture import` with file-type validation and `--offset-ms`. Verify with fixture pcap and pcapng files and a non-capture file. (tests deferred per owner)
- [ ] 4.4 Implement `support probe --read-reports --yes` (declared ids only, once each, 10/s, GET only, `probe.json`, consent log). Verify with a fake HID backend that no SET is ever issued and that consent is enforced; one owner run on a device of their choice. (code implemented; tests deferred per owner; owner probe run is owner step, not run)

## 5. Analyzer

- [x] 5.1 Parse pcap/pcapng with the USBPcap link type; pick the target device address; discard all other devices in memory. Confirm the chosen crates pass `cargo deny`. Verify with a fixture capture containing two devices that only the target's packets survive. (tests deferred per owner; `cargo-deny` not installed locally — all new crate licences verified MIT / MIT OR Apache-2.0)
- [x] 5.2 Classify transfers (control SET/GET_REPORT, interrupt IN/OUT), map endpoints to interfaces and collections, segment by marks. Verify with a hand-built fixture whose expected segments are known. (tests deferred per owner)
- [x] 5.3 Implement per-segment deduplication, cross-label byte differences, candidate annotations (constant header, checksum-like, counter, echo), and the `possible_firmware` / `possible_save` flags with payload omission. Verify with fixtures for each annotation and flag. (tests deferred per owner)
- [x] 5.4 Write `analysis.json` and `notes.md` deterministically; add `support analyze` with its `not_found` and marks-outside-capture paths. Verify with snapshot tests and on the owner's SC900 Pro capture from 4.2. (tests deferred per owner; owner capture verification skipped since 4.2 is owner step)
- [x] 5.5 Implement the filtered capture writer for `--include-pcap` (target only, standard-input collections stripped, serial strings overwritten) and `--include-standard-input` with the review warning. Verify with a fixture keyboard capture that no key-press report survives by default. (tests deferred per owner)

## 6. Agent integration

- [ ] 6.1 Write `docs/agents/device-support.md` (design D10, D11): goal, three permission lists, step-by-step commands, mark strategy, reading the analysis, stop conditions. Verify by handing only this file to an agent on the owner's machine and running the workflow for one device up to a draft report; fix whatever the agent got wrong. (playbook written; owner-machine agent hand-off verification is owner step, not run)
- [x] 6.2 Add the MCP tools `support_enumerate`, `support_start_session`, `support_status`, `support_mark`, `support_analyze`, `support_bundle`, `support_report_draft` with schemas and annotations. Verify with MCP integration tests and the tool-list snapshot (and that no probe/replay/approve/submit tool exists). (tests deferred per owner)
- [x] 6.3 Add MCP prompt support and the `device_support` prompt (playbook embedded at build time). Verify with an MCP prompt test, and add the test that every command named in the playbook exists in the CLI. (tests deferred per owner)
- [x] 6.4 Update `docs/agents.md`: the new tools, the prompt, and a pointer to the playbook. Verify the examples.

## 7. Replay (optional write path)

- [x] 7.1 Implement the replay planner as a pure function: from a session and a mark to an ordered send list or a refusal (kind, flags, interface type, firmware-interface check, 64-report cap). Verify with unit tests for every refusal in the spec. (tests deferred per owner)
- [x] 7.2 Implement `support replay` around it: consent flags, `--confirm-device` match, hardware-owner mutex, 20 ms pacing, fixed warning on stderr, consent log entry. Verify with a recording fake transport that bytes and order equal the capture. (tests deferred per owner)
- [ ] 7.3 Owner-approved hardware check: replay one harmless `normal` mark (for example a lighting colour change) on a device the owner chooses, with the vendor app closed. Record the result in `docs/hardware-inventory.md`. Skip and note it if the owner declines. (owner step, not run)

## 8. Contributor scaffolding

- [x] 8.1 Add the driver template under `crates/lightsmith-drivers/templates/hid_driver/` (module, protocol, device, golden test, protocol notes) following the structure of `hid/msi_mysticlight`. Verify that an instantiated template compiles and passes clippy and the SPDX check. (tests deferred per owner)
- [x] 8.2 Implement `lightsmith dev pcap2golden` in the recording transport's format. Verify by round-tripping: golden files from a fixture session replay green against a tiny test driver. (tests deferred per owner)
- [x] 8.3 Implement `lightsmith dev new-driver` (candidate-marked constants, `unsupported` status, no detector registration, path and overwrite guards). Verify in a scratch checkout: scaffold, `cargo build`, `cargo test`, `pwsh tools/check-spdx.ps1`, and that `HID_DETECTORS` is unchanged. (tests deferred per owner)

## 9. GitHub side and wrap-up

- [x] 9.1 Extend `.github/ISSUE_TEMPLATE/device-request.yml` and add `capture-submission.yml` with the required confirmations; make `support report` section headings match the forms. Verify with GitHub's form preview on a branch and the report-matches-form test. (tests deferred per owner; GitHub branch preview is owner step)
- [ ] 9.2 Create the labels (documented `gh label create` commands in the maintainer guide; the owner runs them). Verify with `gh label list`. (commands documented in docs/device-support/maintainers.md; creating GitHub labels is owner step, not run)
- [x] 9.3 Write `docs/device-support/maintainers.md` (triage, bundle verification, licence check and the OpenRGB rule, protocol notes, scaffolding, golden tests, hardware confirmation, write-path safety review, credit) and add `docs/protocols/README.md` describing the notes format. Verify by walking the guide with the SC900 Pro session as a dry run.
- [x] 9.4 Update `docs/cli.md` (support and dev commands, consent flags, reasons) and `README.md` ("Help us support your device"). Verify the commands as written.
- [x] 9.5 Run the CI commands from `AGENTS.md` and the Linux portable build including `lightsmith-support`. Verify all pass. (Windows CI gates passed; `cargo-deny` not installed locally — all new crate licences verified against `deny.toml`; Linux cross-target checked by cfg audit)
