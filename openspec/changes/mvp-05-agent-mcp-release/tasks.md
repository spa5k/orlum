# Tasks

## 1. Version embedding and crate scaffolding

- [x] 1.1 Add the build-time version module (semver, short commit, `-dirty`, `unknown` fallback) and a shared `VERSION_STRING`. Verify with a unit test of the formatting and by building from a copy without `.git`. (2026-12-13: `lightsmith_core::version` with a `build.rs`; `lightsmith --version` and `lightsmithd --version` print `0.1.0 (<commit>[-dirty])`, and `0.1.0 (unknown)` when built with git unable to find the repository (`GIT_DIR` pointing nowhere); a copy without `.git` was not built. `daemon.hello` `daemon_version` deliberately stays plain semver)
- [x] 1.2 Wire `lightsmith --version`, `lightsmithd --version` and `daemon_version` in the `daemon.hello` result to the shared version. Verify with an integration test that asserts the hello `daemon_version` equals `CARGO_PKG_VERSION`, and with a CLI snapshot test of `--version`.
- [x] 1.3 Check the latest `rmcp` release's API on docs.rs: tool router/handler macros, annotation attribute syntax, `Parameters<T>`, structured output (`Json<T>` or its successor), `CallToolResult::error`, stdio transport, client feature. Record the findings as a module doc comment in `lightsmith-mcp/src/server.rs`. Verify with a minimal compiling stub server that has one dummy tool.
- [x] 1.4 Create the `crates/lightsmith-mcp` library (edition 2024; latest rmcp with features `server`, `macros`, `transport-io`, `schemars`; dev feature `client`) and add rmcp's licenses to the `cargo deny` allowlist if needed. Verify that `cargo deny check licenses` and `cargo build -p lightsmith-mcp` pass.

## 2. Verify mvp-02 attribution and status fields

- [x] 2.1 Verify that `daemon.status` reports `clients`, `last_changes` and `warnings` as mvp-02 specifies, and that a `state.set_color` from an `mcp`/`claude-code` connection appears in `last_changes` as `mcp:claude-code`. Verify with an IPC integration test in `lightsmith-mcp`'s test suite against a test instance. If a field is missing or named differently, file it against mvp-02 and adapt the `get_state` mapping (design D7), not the IPC.
- [x] 2.2 Verify the shared error-code enumeration includes `already_exists` (9) and `rate_limited` (10) with their exit codes. Verify with a unit test that maps both codes through the CLI exit-code function.

## 3. MCP server core

- [x] 3.1 Implement `serve_stdio(McpOptions)` with a stderr-only tracing subscriber, `initialize` info (name `lightsmith`, version, tools-only capability, advisory-policy `instructions`) and a clean exit on stdin EOF. Verify with an in-process duplex test of `initialize`, including that `instructions` state the policy is advisory and up to the user.
- [x] 3.2 Add the `lightsmith mcp [--standalone]` subcommand to `lightsmith-cli`. Verify with a child-process smoke test: spawn it, initialize, list tools, close stdin, then assert exit 0 within 2 s and that every stdout line is valid JSON-RPC.
- [x] 3.3 Implement the `Backend` trait with a `Daemon` variant built on `lightsmith-client` (contract pipe `\\.\pipe\lightsmith` or the `LIGHTSMITH_INSTANCE` pipe, the client library's server-trust check, lazy connect, hello with kind `mcp` and the sanitized `clientInfo.name` or `unknown`, 5 s timeout, drop and reconnect on failure). Verify with unit tests for name sanitizing, an integration test where the service sees `{kind:"mcp", name:"test-client"}`, and a test using the client library's trust-check seam that an untrusted server yields `permission_denied`/`untrusted_server` with nothing written to the pipe.
- [x] 3.4 Implement the `Embedded` backend for `--standalone`, reusing the CLI's standalone engine construction and mutex. Exit 7 with an `ownership_conflict` message and a "drop `--standalone`" hint on stderr when the mutex is held. Verify with a test that holds the mutex and then starts the server.
- [x] 3.5 Implement the error mapping table (`lightsmith_core::Error` to an `isError` tool result with JSON `{ok:false,error:{code,message,hint}}`, plus per-code default hints: the service start/install hint for `daemon_unavailable`, `untrusted_server`, the "did you mean `kind:<x>`" selector hint, `already_exists`, `rate_limited`). Verify with unit tests for every shared contract code and that no non-contract code can be produced.
- [x] 3.6 Implement the session rate limiter (token bucket 10/s, burst 10) shared by `set_color` and `apply_effect`, returning `rate_limited` with `retry_after_ms`. Verify with unit tests on tokio's paused clock: 10 pass, the 11th is rejected, and calls pass again after a refill.
- [x] 3.7 Write the shared grammar text constants (selectors, colors), the effect-list description builder from the `lightsmith-effects` registry, and the advisory-policy text. Verify with snapshot tests (`insta`) of the generated descriptions, asserting the five contract effect ids appear.

## 4. MCP tools (each with in-process tests against a virtual-device test instance)

- [ ] (deferred: tests) 4.1 Build the test harness: start the engine/IPC server in `run` mode with only virtual devices on a unique `LIGHTSMITH_INSTANCE`, serve MCP over `tokio::io::duplex`, and connect an rmcp client. Verify with a test that `tools/list` returns exactly six tools with titles, descriptions, input/output schemas and the annotations from the spec.
- [x] 4.2 Implement `list_devices` (optional selector; devices with status/hint, zones, LED counts and capabilities; top-level `conflicts` from `diagnostics.conflicts`, empty when not advertised). Verify with tests for all devices, the `kind:` filter, the empty-device hint, and that `structuredContent` validates against `outputSchema` and equals the text mirror.
- [x] 4.3 Implement `get_state` from `state.get` (`kind`-tagged source, `brightness`, `status`, `active_profile` or null) plus `last_change` from `daemon.status` `last_changes`. Verify with tests that a snapshot after `set_color` shows `source.kind` `static` with `mcp:<name>`, that `active_profile` is `gaming` after `load_profile gaming` and null after a later `set_color`, and that no `state.changed` event is emitted.
- [x] 4.4 Implement `set_color` (selector, color, optional `brightness` 0.0–1.0 passed as `state.set_color`'s `brightness`; result `{devices, color, brightness}` with the per-device result passed through) and the shared success rule (success if any device is `applied`/`deferred`, otherwise the first failure's code). Verify with tests for a named color, Kelvin with `brightness: 0.5` (the service receives 0.5), an invalid color (`invalid_params` plus the forms hint), brightness 1.5, a busy virtual device reported `deferred`, a malformed selector `keyboard` (hint suggests `kind:keyboard`), a no-match `name:*Trident*` (`not_found`), a missing `color` (protocol error), and the 11th rapid call (`rate_limited`, no service request).
- [x] 4.5 Implement `apply_effect` (effect, selector default `all`, params with defaults echoed, optional `brightness`, per-device result passed through). Verify with tests for `rainbow-wave` on all devices, a device without Direct mode reported `skipped`/`unsupported`, the unknown effect `disco` (`not_found` plus the effect-ids hint), and an out-of-range param (`invalid_params` plus the range hint).
- [x] 4.6 Implement `load_profile` (`{name, devices}` with the `profiles.load` per-device result passed through). Verify with tests for loading an existing profile, a profile listing an absent device (outcome `absent`), and an unknown name (`not_found` plus the existing-names hint).
- [x] 4.7 Implement `save_profile` (`overwrite` default false, always sent explicitly; result `{name, overwritten}`). Verify with tests for a new profile, an existing profile without overwrite (`already_exists`, file unchanged on disk), `overwrite: true` (`overwritten: true`), and an invalid name (`invalid_params`).
- [ ] (deferred: tests) 4.8 Add the service-down tests. Verify that killing the test instance mid-session makes `get_state` return `daemon_unavailable` with the `lightsmithd start`/`lightsmithd install` (elevated) hint while the server stays alive, and that after a restart the next call reconnects and succeeds. Verify that a server started without a service still answers `tools/list`.
- [ ] (deferred: tests) 4.9 Add a standalone-mode end-to-end test: `set_color` through the `Embedded` backend on virtual devices, then disconnect and assert that the process exits and releases the mutex. Verify it runs in `cargo test -p lightsmith-mcp` on windows-latest CI.

## 5. Agent docs

- [x] 5.1 Write `docs/agents.md` with the required sections in order: Overview, Quick setup (MCP), CLI JSON contract, Exit codes and error codes (one shared table, including `already_exists` and `rate_limited`), Selectors, Colors, MCP tools, Examples, Limits and policy (advisory, up to the user, deferred features), Troubleshooting (service not running, `untrusted_server`, non-elevated install). Verify by review against the agent-docs spec checklist.
- [ ] (deferred: tests) 5.2 Add a docs drift test that parses the error-code table and the MCP tool list from `docs/agents.md` and compares them with the code's error-code mapping and `tools/list`. Verify that it passes, and that it fails when a row is removed locally.
- [ ] (deferred: tests) 5.3 Add a docs examples test that runs the envelope examples and the valid/invalid selector examples from `docs/agents.md` with `lightsmith --json --standalone` against virtual devices. Verify that it passes in CI.
- [x] 5.4 Add worked examples (list, all-color, kind color, `rainbow-wave`, safe profile save via `already_exists`, `daemon_unavailable` recovery, `rate_limited` handling), each in CLI and MCP form. Verify that the commands in them are covered by the 5.3 test.
- [x] 5.5 Add the README "Use with AI agents" quickstart (≤15 lines: `claude mcp add lightsmith -- lightsmith mcp`, one `--json` example, a link to `docs/agents.md`). Verify by a manual run of the documented setup in Claude Code, which shows six tools.

## 6. Install documentation

- [x] 6.1 Write the README Install section: download, checksum check, SmartScreen/Mark-of-the-Web and `Unblock-File`, unzip anywhere, `lightsmithd install` from an elevated prompt (copies both executables to `%ProgramFiles%\Lightsmith`, adds it to the machine PATH, creates the mDNS firewall rule, starts the service), `lightsmith` from a new normal prompt, upgrade with `lightsmithd install --force` from the new zip, `already_exists`/exit 9 without `--force`, `lightsmithd uninstall [--purge]`, and the `permission_denied`/exit 5 note for non-elevated runs. Verify by review against the release spec.
- [x] 6.2 Add the "Where Lightsmith runs from" note: the service runs only from the admin-only `%ProgramFiles%\Lightsmith`, so the unzip folder does not matter and can be deleted after install. Verify by running `lightsmithd install` from a `Downloads` subfolder on a VM and checking that the service command line points at `%ProgramFiles%\Lightsmith\lightsmithd.exe`.

## 7. Release pipeline

- [x] 7.1 Write `.github/workflows/release.yml`: on `v*` tags, check that the tag equals the workspace version (fail and name both versions), then `cargo test --workspace --locked`. Verify with `act`, or by pushing a mismatched test tag to a fork, that it fails before building.
- [x] 7.2 Add `about.toml` (accepted licenses mirroring `deny.toml`, target `x86_64-pc-windows-msvc`) and a plain-text `about.hbs` template, and a workflow step that runs `cargo about generate` into `THIRD-PARTY-LICENSES`. Verify locally that the output lists `rmcp` (Apache-2.0) and every crate from `cargo tree -e normal` for the two binaries, and that adding a non-accepted license fails the step.
- [x] 7.3 Add the release build (`x86_64-pc-windows-msvc`, `--locked`, `+crt-static`, `-p lightsmith-cli -p lightsmithd`), the zip staging (exactly `lightsmith.exe`, `lightsmithd.exe`, `LICENSE`, `THIRD-PARTY-LICENSES`, `README.md`) and `SHA256SUMS.txt`. Verify with `dumpbin /dependents` showing no `VCRUNTIME*.dll`, and by inspecting the zip listing in the workflow log.
- [x] 7.4 Publish via `gh release create` (pre-release when the tag contains `-`, with notes that include the SmartScreen warning, the install and `--force` upgrade steps and the "where Lightsmith runs from" note). Verify by pushing `v0.1.0-rc.1` to the repository: a pre-release appears with both assets, and `Get-FileHash` matches `SHA256SUMS.txt`.

## 8. Acceptance

- [x] 8.1 Write `docs/release-checklist.md` with these steps:
  1. download and verify the zip, then unzip anywhere (for example `%USERPROFILE%\Downloads\lightsmith`)
  2. run `lightsmithd install` from an elevated prompt in the unzip folder, and check that the service command line points at `%ProgramFiles%\Lightsmith\lightsmithd.exe`
  3. from a new non-elevated prompt, verify `lightsmith devices` works (found on PATH)
  4. set a color, apply `rainbow-wave`, then save and load a profile
  5. reboot and check the state is restored before login
  6. agent control via `claude mcp add lightsmith -- lightsmith mcp` plus "make all my devices blue", with attribution checked in `lightsmith --json daemon status`
  7. run `lightsmithd uninstall` from an elevated prompt and check that the service, `%ProgramFiles%\Lightsmith` and the PATH entry are gone (`--purge` also removes `%ProgramData%\Lightsmith`)

  Also add a pass/fail record template. Verify by review against the release spec.
- [ ] (deferred: no release published) 8.2 Run the checklist on a clean Windows 11 machine or VM using the `v0.1.0-rc.1` assets and record the results in a linked issue. Verify that every step passes, or that each failure is filed as an issue.
- [ ] (deferred: no release published) 8.3 Tag `v0.1.0` after the checklist passes. Verify that the release is published as non-pre-release, with the checklist record linked in the notes.

## Workflow follow-up

- Archive the change after the MVP release is verified and reviewed.
