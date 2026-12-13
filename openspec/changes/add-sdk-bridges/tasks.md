# Tasks

## 1. Contracts

- [ ] 1.1 Add the "SDK bridge contracts" block to `openspec/config.yaml` (methods, capability, client kind, bus name, driver names, `[bridges]`, CLI). Verify with `openspec validate --all --strict`.

## 2. Wire types and client

- [ ] 2.1 Add the `bridge.*` request, response and payload types, the client kind `bridge` and the capability string to `lightsmith-proto`. Verify with serde round-trip unit tests for each method.
- [ ] 2.2 Add `bridge_config`, `bridge_attach`, `bridge_poll` and `bridge_status` to `lightsmith-client`. Verify that the workspace builds.

## 3. Drivers crate: the `sdk` module

- [ ] 3.1 Add `lightsmith-drivers::sdk`: `SdkBackend`, `SdkDevice`, bridge names with their vendor ids and driver names, `Candidate::Sdk`, the proxy `Device` over `SdkLink`, and the loopback backend. Verify with unit tests for the id scheme, the `DeviceInfo` conversion and a proxy write reaching a fake link.

## 4. Engine: hub, bus and ownership

- [ ] 4.1 Add `[bridges.<name>]` to the engine config with warnings for bad values. Verify with config unit tests.
- [ ] 4.2 Add the bridge hub (attach, token, poll with coalescing, staleness, release on shutdown) and the `sdk` bus; route the four methods in the handler. Verify with unit tests for each scenario of the `sdk-bridge-host` spec that does not need a process.
- [ ] 4.3 Add ownership: suppression of bridge devices (`prefer = "native"`), blocking of native HID candidates (`prefer = "bridge"`), `skip` globs, and re-evaluation on rescan and attach. Verify with unit tests for each scenario of the `sdk-bridge-ownership` spec using virtual and fake candidates.
- [ ] 4.4 Add the `bridge_host_missing` warning and the offline hints. Verify with a unit test.

## 5. Host

- [ ] 5.1 Add `lightsmith bridge run` (supervisor and `--worker`), `bridge status` and `bridge autostart enable|disable|status` to the CLI, with `--json`. Verify with an integration test: a `LIGHTSMITH_INSTANCE` daemon, the loopback bridge, a colour set through the CLI arriving in the loopback file, and the device going `offline` after the host is stopped.
- [ ] 5.2 Add the per-bridge thread, the 10 s call watchdog and the reconnect loop. Verify with a unit test on a fake backend that blocks.

## 6. Backends

- [ ] 6.1 `sdk_icue`: run-time loading, session callback, device and LED enumeration, control request, colour writes. Verify struct sizes and the device mapping in unit tests.
- [ ] 6.2 `sdk_chroma`: REST session, heartbeat, one device per class, custom-grid effects. Verify with golden JSON and an in-process fake HTTP server.
- [ ] 6.3 `sdk_logitech`: run-time loading, per-key bitmap and zone calls. Verify the bitmap layout in a unit test.
- [ ] 6.4 `sdk_gamesense`: `coreProps.json` lookup, registration, bitmap and zone events, heartbeat. Verify with golden JSON and an in-process fake HTTP server.
- [ ] 6.5 `sdk_aura`: late-bound COM, enumerate, apply. Verify the device mapping in a unit test.
- [ ] 6.6 `sdk_mysticlight`: run-time loading, SAFEARRAY calls, the elevation hint. Verify the mapping in a unit test.
- [ ] 6.7 `sdk_wooting`: run-time loading, grid write. Verify the grid mapping in a unit test.

## 7. Review and docs

- [ ] 7.1 Independent review of the session-0 design and the hub by Claude Opus; fix what it finds.
- [ ] 7.2 Update `docs/protocol.md`, `docs/cli.md`, `docs/supported-devices.md` and `docs/PLAN.md` §18h. Verify links and run the full CI list from `AGENTS.md`.

## 8. Owner verification (needs the owner)

- [ ] 8.1 Owner runs the loopback check on their machine (isolated instance; no hardware is touched).
- [ ] 8.2 Owner enables one bridge for a vendor app they run (Razer Synapse for the Seiren V3 Mini, MSI Center) and reports the result.
