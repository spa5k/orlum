# Design

## Context

See proposal.md (Why). This change builds on what mvp-01..04 deliver:
- the workspace (edition 2024) and CI, with the `cargo deny` license allowlist
- `lightsmith-engine` with a single request handler, used both by `lightsmithd` and by `lightsmith --standalone`
- `lightsmithd` as the Windows service "Lightsmith" (LocalSystem, automatic start), with `lightsmithd install [--force]|uninstall [--purge]|start|stop` from an elevated prompt and `lightsmithd run` for development (mvp-02). `install` copies both executables to `%ProgramFiles%\Lightsmith`, adds it to the machine PATH, creates the mDNS firewall rule (mvp-03's hook) and starts the service
- the JSON-RPC IPC over `\\.\pipe\lightsmith` (or `\\.\pipe\lightsmith-<instance>` in tests), and `lightsmith-client` with its server trust check
- the CLI with its `--json` envelope, exit codes, selectors and color parsing (all resolved by the engine)
- `daemon.status` with `clients`, `last_changes` and `warnings`; `state.get` with `brightness` and `active_profile?`; the per-device mutation result `{devices:[{id, outcome, code?, message?}]}` (mvp-02, with `active_profile` set by mvp-04)
- HID/WLED devices with conflict detection (mvp-03)
- effects (`static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient`) and profiles (mvp-04)

Agent control is specified in docs/PLAN.md §11.6, trimmed by §18b items 5 and "Deferred past MVP". The process model, data directory and pipe come from §18c, which overrides §18b #3. Licensing is §18c (GPL-3.0-or-later) and the shared contract's "Release zips include THIRD-PARTY-LICENSES".

The binding contracts are the IPC methods, error codes (including `already_exists`/9 and `rate_limited`/10), `daemon.hello` client kinds, selector and color grammar, effect ids, and the CLI envelope, all in `openspec/config.yaml`. This change only consumes them. It adds no IPC fields and no daemon subcommands.

## Goals / Non-Goals

**Goals:**
- A thin MCP adapter. Every tool maps to one or two existing IPC methods, with no lighting logic in `lightsmith-mcp`.
- One error vocabulary across IPC, CLI and MCP, so docs and agents learn it once. MCP uses no code outside the shared table.
- A release a non-developer can install by unzipping and running one elevated command, with no extra runtimes.
- Every documented contract (codes, tools, examples) is checked by a test, so docs cannot silently drift.

**Non-Goals:**
- MCP resources, prompts, undo and policy configuration (deferred; see proposal).
- Any new IPC method or field. The six tools must be expressible with the existing method set.
- Hardening the agent path into a security boundary (§18b.5, §18c "Agent policy").
- Implementing service install/uninstall (mvp-02).

## Decisions

### D1. MCP server as a library crate run by `lightsmith mcp`, not a separate binary
`lightsmith-mcp` is a library exposing `async fn serve_stdio(opts: McpOptions) -> Result<()>`, and `lightsmith-cli` adds the `mcp` subcommand that calls it.
- **Why:** one binary on PATH for users and for the `claude mcp add` line. It shares the CLI's connection, trust check, standalone and version code, and keeps the zip to two exes.
- **Alternative: a `lightsmith-mcp.exe` binary.** Cleaner dependency isolation, but a third exe to ship, version and document, and a setup line that differs from §11.6.
- **Alternative: MCP inside `lightsmithd`.** MCP stdio needs a process spawned by the client, so this would still need a shim. It would also put agent-facing parsing inside a LocalSystem process, widening the privileged attack surface.
- **Cost:** the CLI binary links `rmcp`, roughly +1–2 MB, which is acceptable.

### D2. Talk to the service by default; `--standalone` embeds the engine through the same handler
The server holds a `Backend` enum with two variants:
- `Daemon(lightsmith_client::Client)`, connected lazily to `\\.\pipe\lightsmith` (honoring `LIGHTSMITH_INSTANCE`), with reconnect on failure. The connection goes through `lightsmith-client`, so the server-trust check (server process is LocalSystem or the same user, otherwise `permission_denied` with reason `untrusted_server`) is identical to the CLI's; `lightsmith-mcp` never opens the pipe itself.
- `Embedded(EngineHandle)`, built exactly as the CLI's standalone path builds it

Tools call a small trait (`call(method, params) -> Result<Value, lightsmith_core::Error>`) implemented by both variants, so tool code is backend-agnostic.
- **Why the service by default:** effects keep running after the agent session ends. There is one hardware owner (the mutex), state is persisted and restored at boot, and attribution and `state.changed` events reach other clients.
- **Alternative: always embed.** This conflicts with the running service (ownership_conflict), and effects would die with the MCP process, which MCP clients restart freely.
- **Alternative: a private pipe client in `lightsmith-mcp`.** Rejected: a second implementation of framing and trust verification is a second place to get the squatting defense wrong.
- **Lazy connect:** `initialize` and `tools/list` never touch the pipe, so the server starts cleanly even when the service is stopped. The agent then gets an actionable `daemon_unavailable` tool error instead of a server that failed to start, which MCP clients show poorly.
- **Standalone with a held mutex:** this fails fast at startup (exit 7). The agent cannot fix its own launch arguments, so a human-visible startup failure is the honest signal. With the service installed, the mutex is normally held, so standalone is for machines without the service.

### D3. Client identity comes from MCP `clientInfo`
The service connection is opened after `initialize`, using `clientInfo.name`, sanitized (≤64 chars, no control characters, `unknown` when absent), as `client.name`, with `kind: "mcp"`. On reconnect the same identity is reused. The name is self-declared and therefore advisory. It is used for attribution only, never for authorization.

### D4. Structured content plus a JSON text mirror; errors as JSON text with `isError`
Output types are Rust structs deriving `Serialize` and `JsonSchema`. They are returned through rmcp's structured-output wrapper (`Json<T>` or its current equivalent), which yields `outputSchema` on the tool and `structuredContent` on the result. We also add a text block with the same JSON.
- **Alternative: text only.** Simple, but agents must parse prose, and clients that validate output can't.
- **Alternative: structured only.** Older clients and some hosts only show `content`.
- **Errors:** errors are `CallToolResult::error` with text content `{"ok":false,"error":{code,message,hint}}`, the same object shape as the CLI's stderr envelope minus `schema`. Errors carry no `structuredContent`, because the MCP spec ties structured content to the success `outputSchema`, and mixing shapes would fail client-side validation.
- **Protocol errors** (`ErrorData`) are used only for unknown tools and schema violations, which rmcp's `Parameters<T>` deserialization produces.

### D5. Error mapping and hints live in one table
`lightsmith-mcp::errors` maps `lightsmith_core::Error` (`ErrorCode`, optional reason, message, optional hint) to a tool error. Only codes from the shared contract table are produced. If the engine or client library already supplied a hint, it is kept. Otherwise a per-code default hint is used:
- `daemon_unavailable`: the Lightsmith service is not running; start it with `lightsmithd start` or install it with `lightsmithd install` (both from an elevated prompt), or use `lightsmith mcp --standalone` on a machine without the service; developers can use `lightsmithd run`
- `permission_denied` with reason `untrusted_server`: the pipe is served by a process that is neither the Lightsmith service nor the current user; nothing was sent; check for a rogue process and reinstall the service
- `invalid_params` from selector parsing: the grammar summary, with "did you mean `kind:<x>`" when the bad selector equals a known kind
- `not_found` for a selector: call `list_devices`
- `not_found` for an effect: the list of effect ids
- `not_found` for a profile: the profile names from `profiles.list`, fetched on the error path only
- `already_exists` for a profile: retry with `overwrite: true` only if the user agreed
- `rate_limited`: `retry_after_ms`, and batch targets with comma-separated selectors

Transport errors, IPC timeouts (5 s) and broken pipes all become `daemon_unavailable`, and the client is dropped so the next call reconnects.

### D6. Rate limiting is per MCP session, enforced in `lightsmith-mcp`
A token bucket (capacity 10, refill 10/s) guards `set_color` and `apply_effect` before any IPC request is made. A rejected call returns the shared contract code `rate_limited` (CLI exit 10) with `retry_after_ms` in the hint.
- **Why in the MCP layer:** zero changes to the engine. It is honest about being advisory, since a caller can bypass it through the CLI. Per-session state is trivial.
- **Alternative: per-client-kind limits in the service.** Stronger, but they need a policy config (the deferred `[agents]` section) and they couple the engine to agent concepts. This is post-MVP; when it lands it will reuse the same code.
- **Shared code:** `rate_limited` is in the shared table, so `docs/agents.md` lists it in the one error table with no MCP-only section.
- **Device protection:** the engine's per-device latest-frame workers already protect USB from bursts. The limiter exists to stop runaway agent loops from flooding events and logs.

### D7. Attribution is consumed from mvp-02's `daemon.status`
mvp-02 owns attribution: the service records the last change per device with the connection's hello identity and reports `clients`, `last_changes` and `warnings` in `daemon.status`, with MCP changes attributed as `mcp:<client name>`. This change only:
- sends the right hello identity (D3)
- has `get_state` call `daemon.status` and merge each device's `last_changes` entry into its `last_change`
- verifies the fields end to end in tests and in the acceptance checklist

The entry shape is mvp-02's `{device_id, client, method, at}`; `get_state` maps it to `last_change: {client, method, at}`.
- **Alternative: track attribution inside `lightsmith-mcp`.** Not visible to other clients, and lost when the MCP process exits.

### D8. Annotations are static per tool
MCP annotations are per tool, not per call.
- `save_profile` is marked `destructiveHint: true` because its `overwrite: true` path can destroy data, and hosts use the hint to require confirmation.
- `set_color`, `apply_effect` and `load_profile` are marked `destructiveHint: false`. They change lighting, which is reversible and autosaved, but delete no user data.
- **Alternative:** split `save_profile` into `save_profile` and `overwrite_profile`, which allows precise hints. Rejected because the spec asks for six tools, and the hint plus a refuse-by-default `overwrite` flag (returning `already_exists`) gives the same safety.
- Every tool sets `openWorldHint: false` (a local machine only).

### D9. Tool descriptions are generated partly from code
The selector and color grammar text is a shared `const` in `lightsmith-mcp::text`, reused by the docs drift test. The effect list in `apply_effect`'s description is built at startup from the compiled-in `lightsmith-effects` registry (`static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient`, with `ParamSpec` ranges and defaults). That registry is identical in service and embedded engines, so descriptions are accurate even before any connection.
- **Alternative: a `list_effects` tool.** Deferred, to keep exactly six tools.

### D10. In-process tests over `tokio::io::duplex`
The tests run three pieces in one process:
1. Start the engine/IPC server in `run` mode with only `virtual` devices on a test-unique instance (`LIGHTSMITH_INSTANCE`, the test seam mvp-02 provides). In `run` mode the server runs as the current user, so the client trust check passes through its same-user branch.
2. Serve the MCP server over one end of a `tokio::io::duplex`.
3. Connect an `rmcp` client (dev-dependency feature `client`) on the other end.

The cases cover every tool and the error paths in the spec: service killed mid-session, untrusted server (via the client library's injectable trust-check seam), malformed selector, 11 rapid calls, profile exists. The rate-limit test uses tokio's paused clock, so it is deterministic. There are no child processes, so the tests are fast and run in CI on windows-latest without installing a service.
- **Alternative: spawn `lightsmith mcp` as a child process.** Kept as a single smoke test, so the stdio wiring and the clean stdout guarantee are tested end to end.
- **Alternative: install the real service in CI.** Needs elevation and leaves machine state; covered instead by the manual acceptance checklist.

### D11. Install location comes from `lightsmithd install`, so the release just says "unzip anywhere"
`lightsmithd install` (mvp-02) copies `lightsmithd.exe` and `lightsmith.exe` into `%ProgramFiles%\Lightsmith`, registers the service from there, and puts that folder on the machine PATH. The service therefore never runs from the folder the zip was unpacked into, and the old "don't unzip into a user-writable folder" warning is moot. The release docs say: verify the checksum, unzip anywhere, run `lightsmithd install` from an elevated prompt, then delete the unzip folder if you like. Upgrades are `lightsmithd install --force` from the new zip; removal is `lightsmithd uninstall` (`--purge` also deletes `%ProgramData%\Lightsmith`).
- **Alternative: document a manual copy to Program Files.** Error-prone, and redundant now that install does it.
- **Alternative: have the release ship an installer script.** Duplicates mvp-02's install semantics; an MSI is post-MVP.
- `lightsmith.exe` needs no elevation and is on PATH in new terminals after install.

### D12. A hand-written release workflow and zip, not cargo-dist
`.github/workflows/release.yml` runs on `push: tags: ['v*']` on windows-latest:
1. Check that the tag matches the version (from `cargo metadata`).
2. Run `cargo test --workspace --locked`.
3. Run `cargo build --release --locked --target x86_64-pc-windows-msvc -p lightsmith-cli -p lightsmithd`, with `RUSTFLAGS=-C target-feature=+crt-static`, so no VC++ redist is needed.
4. Generate `THIRD-PARTY-LICENSES` with `cargo about generate` (D13).
5. Stage the 5 files, then `Compress-Archive` and `Get-FileHash`.
6. `gh release create` (with `--prerelease` if the tag contains `-`) and upload the assets, with `GITHUB_TOKEN` scoped `contents: write`.

- **Alternative: cargo-dist.** It generates installers and shell scripts and handles the matrix, but §18b defers it. It also adds generated CI we'd have to review, and offers little for one target and one zip. We'll revisit when Linux/macOS or MSI arrive.
- **Version embedding:** `CARGO_PKG_VERSION` plus a `build.rs` in `lightsmith-core` (or a tiny `lightsmith-version` module) that runs `git rev-parse --short HEAD` and `git status --porcelain`, falling back to `unknown`. It is exported as one `VERSION_STRING` used by both binaries and by `daemon.hello`.

### D13. Third-party licenses generated with cargo-about
The zip carries `LICENSE` (the repository's GPL-3.0-or-later license file from mvp-01) and `THIRD-PARTY-LICENSES`, a plain-text file listing every crate linked into the two release binaries with its license text, generated by `cargo about generate --locked -o THIRD-PARTY-LICENSES about.hbs` for the release target.
- `about.toml`'s `accepted` list mirrors `deny.toml`'s allowlist, so a license cargo-deny accepts cannot make cargo-about fail, and vice versa.
- The file name has no extension, matching `LICENSE` and the shared contract's name; the content is UTF-8 text.
- **Alternative: `cargo-bundle-licenses`.** Similar output, less widely used, no template control.
- **Alternative: link to crates.io instead of bundling.** Does not satisfy the Apache-2.0/MIT notice requirements for binary distribution.

## Risks / Trade-offs

- **[rmcp API churn: macro attribute names and structured output wrappers have changed between releases]** → Use the latest rmcp release at implementation time, locked by `Cargo.lock`. Isolate rmcp types in `lightsmith-mcp::server`, so the tool logic uses our own types. Task 1.3 verifies the current annotations syntax against docs.rs before writing tools.
- **[Clients that ignore `outputSchema` or `annotations`]** → The text mirror and the descriptions carry the same information. `save_profile` refuses overwrite by default (`already_exists`), regardless of host confirmation UX.
- **[Self-declared client names allow spoofing attribution]** → Accepted and documented as advisory (§18c).
- **[Service binary in a user-writable folder is a privilege escalation]** → `lightsmithd install` (mvp-02) copies the binaries into `%ProgramFiles%\Lightsmith` and registers the service only from there; the acceptance checklist unzips into Downloads and checks the registered path.
- **[SmartScreen and antivirus flag unsigned new binaries, and a LocalSystem service raises the stakes]** → Publish checksums and document verifying before unblocking. Code signing (for example SignPath OSS) is a post-MVP change.
- **[Stray stdout writes corrupt the MCP stream]** → `lightsmith mcp` installs a stderr-only tracing subscriber before anything else, and a child-process smoke test asserts that every stdout line is valid JSON-RPC.
- **[Rate limit too strict for legitimate multi-device scenes]** → The hint tells agents to batch with comma-separated selectors. The limit is a constant, easy to tune after dogfooding.
- **[cargo-about fails on a new dependency license]** → It runs in the release workflow before packaging, and `about.toml` mirrors `deny.toml`, so the regular CI `cargo deny` gate catches it first.

## Migration Plan

This is a greenfield first release, so there is no data migration. Rollback for users is `lightsmithd uninstall` from an elevated prompt, which removes the service, `%ProgramFiles%\Lightsmith`, the PATH entry and the firewall rule; `%ProgramData%\Lightsmith\` (state, profiles, logs) is kept unless `--purge` is given (mvp-02). A bad release tag is handled by deleting the GitHub Release and tag, then re-tagging with a bumped patch version. Published versions are never re-used. Upgrading means unzipping the new release anywhere and running `lightsmithd install --force` from it, elevated (mvp-02: stop, replace binaries, start, data kept); the README documents this.

## Open Questions

None. Resolved:
- Third-party license bundle: included as `THIRD-PARTY-LICENSES`, generated with cargo-about (D13).
- The rainbow effect id is `rainbow-wave` (shared contract effect ids).
