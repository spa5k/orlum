# Proposal

## Why

After mvp-01..04, Lightsmith has a Windows service (`lightsmithd`), a JSON CLI, real devices, effects and profiles. AI agents still cannot drive it natively, and nobody can install it without building from source. This change finishes the MVP (phase P4 plus release, docs/PLAN.md §11.6 and §15, trimmed by §18b and overridden by §18c). It adds an MCP server so "make my keyboard a sunset gradient" works from Claude Code, docs that teach agents the contract, and a downloadable Windows zip, with a documented elevated service install, that passes a written acceptance checklist.

## What Changes

- **New crate `lightsmith-mcp`** (library), run as the `lightsmith mcp` subcommand of `lightsmith-cli`. It is a stdio MCP server built on the latest `rmcp` release (the official Rust MCP SDK), edition 2024, with `schemars` input/output schemas.
- **Exactly six MVP tools**: `list_devices`, `get_state`, `set_color`, `apply_effect`, `load_profile`, `save_profile`. Each has:
  - a JSON-Schema input and structured output
  - MCP tool annotations (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`)
  - an LLM-oriented description that includes the selector grammar and the accepted color forms
- **Service client by default.** The MCP server connects through `lightsmith-client` to the service pipe `\\.\pipe\lightsmith`, which verifies the server's trust exactly as the CLI does (LocalSystem or the same user, otherwise `permission_denied` / `untrusted_server`). It sends `daemon.hello` with client kind `mcp` and the MCP client's self-reported name. `lightsmith mcp --standalone` embeds the engine through the same in-process request handler the CLI uses.
- **Contract shapes passed through.** Lighting tools return the contract's per-device result `{devices:[{id, outcome, code?, message?}]}`, `get_state` includes `brightness` and `active_profile` from `state.get`, `set_color`/`apply_effect` take the optional desired-state `brightness` (0.0–1.0), and `save_profile` returns `{name, overwritten}`.
- **Agent-friendly errors.** Every failure (service down, bad selector, bad color, `rate_limited`, `already_exists`, ...) comes back as a tool result with `isError: true` and a structured `{code, message, hint}`, using only the shared contract error codes. Protocol errors are reserved for malformed MCP requests.
- **Advisory bounds:**
  - `set_color` and `apply_effect` share a per-session rate limit of 10 calls/s, reported with the shared `rate_limited` code.
  - There is no per-LED streaming tool.
  - Changes are attributed to `mcp:<client-name>` through the hello identity; mvp-02's `daemon.status` (`clients`, `last_changes`, `warnings`) reports them. This change verifies those fields end to end.
  - All of this is advisory, not a security boundary. If a user points their agent at Lightsmith, what it does is up to them.
- **`docs/agents.md`** and an agent quickstart in `README.md`. They cover the CLI JSON envelope, exit codes, selectors, colors, MCP setup (`claude mcp add lightsmith -- lightsmith mcp`) and worked examples.
- **Release:**
  - Version embedding (`lightsmith --version`, `lightsmithd --version`, `daemon_version` in `daemon.hello`).
  - A GitHub Actions workflow on `v*` tags that builds x86_64-pc-windows-msvc release binaries and publishes a zip (`lightsmith.exe`, `lightsmithd.exe`, the GPL-3.0-or-later `LICENSE`, `THIRD-PARTY-LICENSES` generated with `cargo-about`, `README.md`) plus SHA256 checksums to a GitHub Release.
  - README install documentation: verify and unzip anywhere (for example Downloads), then run `lightsmithd install` from an elevated prompt. mvp-02's install copies both executables to `%ProgramFiles%\Lightsmith`, puts that folder on the machine PATH, adds the mDNS firewall rule and starts the service, so the unzip folder can be deleted afterwards. It covers using `lightsmith` from a normal prompt, upgrading with `lightsmithd install --force` from the new zip, and removing with `lightsmithd uninstall` (`--purge` to delete data).
  - A manual MVP acceptance checklist for a clean Windows 11 machine.

### Out of scope

- MCP resources, MCP prompts, and the tools `describe_layout`, `set_leds`, `set_mode`, `list_effects`, `set_effect_param`, `list_profiles`, `delete_profile`, `undo` and `rescan` (deferred by §18b or post-MVP).
- The undo stack, the `lightsmith schema` command, the installable Claude Code agent skill (`packaging/agent-skill/`), and the `[agents]` section in `config.toml`.
- The streamable-HTTP MCP transport and any non-stdio transport.
- The service itself and `lightsmithd install|uninstall|start|stop` (owned by mvp-02). This change only documents and exercises them.
- `daemon.status` fields `clients`, `last_changes` and `warnings`, and the attribution log line (owned by mvp-02). This change only consumes and verifies them.
- An MSI installer, MSIX, `cargo-dist`, code signing (unsigned binaries trigger a SmartScreen warning, which is documented), winget/scoop manifests, and Linux/macOS release artifacts. Copying into Program Files, PATH and the firewall rule are done by mvp-02's `lightsmithd install`, not by anything in this change.
- `AGENTS.md` for coding agents working on the repo (owned by mvp-01-foundation).
- Any change to the IPC method set, error codes, selector grammar or color grammar (owned by mvp-02). This change only consumes them.

## Capabilities

### New Capabilities
- `mcp-server`: the `lightsmith mcp` stdio MCP server. Covers its six tools, schemas, annotations, error mapping, service/standalone connection and trust check, client identity for attribution, rate limiting and tests.
- `agent-docs`: the user-facing documentation contract for agents. Covers `docs/agents.md` and the README agent quickstart.
- `release`: version embedding, the tagged GitHub release workflow and zip artifact (including license files), the service install documentation, and the MVP acceptance checklist.

### Modified Capabilities
<!-- None. Capabilities from mvp-01..04 are consumed, not modified. -->

## Impact

- **New crate:** `crates/lightsmith-mcp` (edition 2024), with dependencies `rmcp` at its latest release (features `server`, `macros`, `transport-io`, `schemars`; `client` in dev), `schemars`, `tokio`, `serde_json` and `lightsmith-client`/`lightsmith-engine`.
- **`lightsmith-cli`:** a new `mcp` subcommand, and `--version` output that includes the git commit.
- **`lightsmithd`:** only `--version` wiring. No new subcommands or IPC fields; install and attribution come from mvp-02.
- **Licensing:** binaries ship as GPL-3.0-or-later. `rmcp` is Apache-2.0, which is GPL-3.0-compatible; the `cargo deny` allowlist must accept it. The zip carries `THIRD-PARTY-LICENSES` for all bundled dependencies.
- **New files:** `.github/workflows/release.yml`, `about.toml` and `about.hbs` (cargo-about config and template), `docs/agents.md`, `docs/release-checklist.md`, and an updated `README.md`.
- **Users:** a first downloadable release with a one-time elevated install (unzip anywhere, `lightsmithd install`), plus a one-line MCP setup for Claude Code.
