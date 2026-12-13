# Tasks

## 1. Contracts and review

- [x] 1.1 Add the "SDK bridge contracts" block to `openspec/config.yaml`. Verify with `openspec validate --all --strict`.
- [x] 1.2 Independent review of the session-0 design by Claude Opus before code; fold the findings into design.md and the specs.

## 2. Wire types and client

- [x] 2.1 Add the `bridge.*` request, response and payload types, the client kind `bridge` and the capability string to `lightsmith-proto`. Verify with serde round-trip unit tests for each method.
- [x] 2.2 Give `ClientInfo` the daemon-assigned connection id and let the session guard report its end. Verify with a session unit test.
- [x] 2.3 Add `bridge_config`, `bridge_attach`, `bridge_poll` and `bridge_status` to `lightsmith-client`. Verify that the workspace builds.

## 3. Drivers crate: the `sdk` module

- [x] 3.1 Add `lightsmith-drivers::sdk`: bridge names with driver names and vendor ids, `SdkDevice`, the id scheme with collision suffixes, text cleaning and the attach limits. Verify with unit tests.
- [x] 3.2 Add `Candidate::Sdk`, the proxy `Device` over `SdkLink`, `Detector::offline_info`, the `SdkBackend` trait and the loopback backend. Verify with a unit test of a proxy write reaching a fake link and failing `offline` when the link is down.

## 4. Engine

- [x] 4.1 Add `[bridges.<name>]` to the engine config with warnings for bad values. Verify with config unit tests.
- [x] 4.2 Make `Worker::fail` classify write errors (`offline` without `device.error`) and publish first-open failures with `offline_info`. Verify with worker unit tests; existing worker tests pass unchanged.
- [x] 4.3 Add the hub: attach validation and rate limit, connection binding, staleness, pending frames with coalescing and the answer budget, results, last-frame resend, and the `sdk` bus injected in `Engine::new`. Verify with unit tests for the scenarios of "Attach, poll and status methods", "Attach input is validated" and "Devices of a lost host go offline".
- [x] 4.4 Route the four methods in the handler; add the console-session check in service mode (`lightsmithd`) and detach on console session change. Verify with handler unit tests and a pipe test for `bridge_not_attached`.
- [x] 4.5 Add ownership rules R1 to R4 with the 10 s and 30 s delays (injectable clock), re-evaluated on attach, rescan and native add/remove. Verify with unit tests for each scenario of the `sdk-bridge-ownership` spec using virtual and fake candidates.
- [x] 4.6 Add the `bridge_host_missing` warning, the `busy` hint that names `prefer = "bridge"`, and the offline hints. Verify with unit tests.

## 5. Host

- [x] 5.1 Add the worker: connect, config, per-bridge threads with newest-wins queues, attach, poll loop, results, reconnect, release on stop and on daemon loss. Verify with a unit test on a fake backend.
- [x] 5.2 Add the supervisor: job object, heartbeat and call breadcrumbs, terminate on hang, backoff, `--without`, the elevation refusal. Verify with unit tests of the supervisor state machine on a scripted event stream.
- [x] 5.3 Add `lightsmith bridge status` and `bridge autostart enable|disable|status` with `--json`, and the `lightsmith-bridge` launcher binary; install it with `lightsmithd install`. Verify the Run-value text in a unit test (no registry write in tests).
- [x] 5.4 Integration test: a `LIGHTSMITH_INSTANCE` daemon, the loopback bridge, a colour set through the CLI arriving in the loopback file, the device going `offline` after the host is stopped and coming back with its colour after a restart.

## 6. Backends

- [x] 6.1 Vendor library loading helper: absolute path, restricted search, Authenticode signer check. Verify the signer-name comparison and the path rules in unit tests.
- [x] 6.2 `sdk_icue`. Verify struct sizes and the device mapping in unit tests.
- [x] 6.3 `sdk_chroma`. Verify with golden JSON, the loopback rule and an in-process fake HTTP server.
- [x] 6.4 `sdk_logitech`. Verify the bitmap layout in a unit test.
- [x] 6.5 `sdk_gamesense`. Verify with golden JSON, the loopback rule and an in-process fake HTTP server.
- [x] 6.6 `sdk_aura`. Verify the device mapping and key scheme in a unit test.
- [x] 6.7 `sdk_mysticlight`. Verify the mapping and the elevation hint in a unit test.
- [x] 6.8 `sdk_wooting`: dropped (manager decision 2026-12-13). The Wooting RGB SDK is plain HID with no vendor app, so a bridge adds nothing and would fight a native driver; Wooting keyboards get a native driver. The bridge, its brand entry, `[bridges.wooting]` and its contracts were removed (design D6, "Decision: no Wooting bridge").

## 7. Review and docs

- [ ] 7.1 Independent review of the hub, the session check and the host by Claude Opus; fix what it finds.
- [ ] 7.2 Update `docs/protocol.md`, `docs/cli.md`, `docs/supported-devices.md` (including how ownership works and the class-based SDK limit) and `docs/PLAN.md` §18h. Verify links and run the full CI list from `AGENTS.md`.

## 8. Owner verification (needs the owner)

- [ ] 8.1 Owner runs the loopback check on their machine (isolated instance; no hardware is touched).
- [ ] 8.2 Owner enables `sdk_chroma` with Razer Synapse running and reports which Chroma classes appear and whether the Seiren V3 Mini follows one of them.
