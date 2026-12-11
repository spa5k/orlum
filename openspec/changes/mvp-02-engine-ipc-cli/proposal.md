# Proposal

## Why

After mvp-01, Lightsmith has a shared device model, driver traits and a `virtual` driver, but nothing drives devices and nothing can talk to it. This change is phase P1 (docs/PLAN.md §15, as amended by §18b and §18c). It builds the engine that owns devices, the `lightsmithd` Windows service that hosts it (§18c: LocalSystem from the MVP onward), the JSON-RPC protocol over a hardened named pipe, and the `lightsmith` CLI (daemon client or `--standalone`). Every later change (real hardware, effects/profiles, MCP, UIs) plugs into these pieces, so their contracts must be fixed first and proven against virtual devices only.

## What Changes

- **New `lightsmith-engine` library:**
  - A device registry that scans buses, opens devices concurrently and publishes each one as soon as it is open. Driver-classified open failures (`busy`, `access_denied`, ...) are published with a status and hint.
  - One worker thread per device, with a latest-frame slot, a bounded ordered command queue, `min_frame_interval` pacing, a keepalive timer, unchanged-frame skipping, and error state with backoff reopen.
  - Selector resolution against live devices, with atomic validation for explicit targets and `skipped` outcomes for devices matched by broad selectors.
  - The desired-state model: one entry per device (`Source` plus `brightness` 0.0–1.0), defined transitions, kept **in memory only**. Workers apply brightness in linear light before encoding. A state persistence provider hook lets mvp-04 add `state.toml` autosave/restore.
  - Per-device mutation results `{devices:[{id, outcome, code?, message?}]}` with outcomes `applied`, `deferred`, `skipped`, `absent` and `failed`.
  - Change attribution (`<kind>:<name>`, method, time) per device, for `daemon.status`.
  - An `Effect` source hook, defined as an interface only. mvp-04 supplies the implementation.
  - One request handler, `handle(Request) -> Response`, shared by the daemon and standalone mode.
  - The `Global\Lightsmith.HardwareOwner` ownership mutex (no fallback name).
  - The `config.toml` loader and validator, with warnings instead of startup failures. This change defines the `[buses]`, `[engine]`, `[daemon]` and `[on_exit]` tables, embeds mvp-01's `[virtual]` table, and lets later changes register their own sections.
- **New `lightsmith-proto` library:**
  - u32-LE length framing with a 1 MiB cap.
  - The JSON-RPC 2.0 envelope.
  - The `daemon.hello` handshake and version negotiation.
  - Typed params and results for every contract method and notification, including `daemon.status` with `clients`, `last_changes` and `warnings`, `state.get` with `brightness` and `active_profile?`, the optional `brightness` on `state.set_color`/`set_mode`/`set_effect`, `effects.list → {effects:[EffectInfo]}`, and `profiles.save {name, overwrite, selector?} → {name, overwritten}`.
  - Error-code mapping (including `already_exists` and `rate_limited`) and forward-compatibility rules.
  - `events.subscribe` semantics with bounded per-subscriber queues.
- **New `lightsmithd` daemon:**
  - The Windows service `Lightsmith` (LocalSystem, automatic start, restart on failure) via the `windows-service` crate, handling stop, shutdown, power and session-change events. Session changes are forwarded to the engine for mvp-03's console-user tracking.
  - `lightsmithd install|uninstall|start|stop`, which require an elevated prompt (`permission_denied`, exit 5, otherwise). `install` copies `lightsmithd.exe` and `lightsmith.exe` to `%ProgramFiles%\Lightsmith\`, adds that folder to the machine PATH, creates `%ProgramData%\Lightsmith\` with ACLs, runs the install hooks of later changes (mvp-03's mDNS firewall rule), registers the service from there and starts it. An existing service gives `already_exists` (exit 9); `install --force` upgrades in place. `uninstall` reverses all of it and keeps the data directory unless `--purge` is given.
  - `lightsmithd run`: foreground development mode as the current user, with `%LOCALAPPDATA%\Lightsmith\` and an owner-only pipe.
  - The pipe `\\.\pipe\lightsmith` with FIRST_PIPE_INSTANCE, REJECT_REMOTE and a DACL of SYSTEM/Administrators full and Interactive Users read/write.
  - Startup order: mutex, then IPC, then scan. Single hardware owner.
  - Graceful shutdown that applies each device's on-exit behavior, and suspend/resume reapply.
  - Rolling logs under the data directory's `logs\`.
- **New `lightsmith-client` library:** an async client that verifies the server is LocalSystem or the same user (`untrusted_server` otherwise) and handles the handshake, calls and event streams. It also has an optional embedded backend that calls the engine handler in-process.
- **New `lightsmith-cli` (binary `lightsmith`):**
  - Commands: `devices`, `info`, `color`, `mode`, `off`, `state`, `watch` and `daemon status`.
  - The `--json` envelope with optional `warnings`, contract exit codes (0–10), selectors and color input.
  - No prompts.
  - `--standalone`, which never reads or writes `state.toml`.
- **Integration test harness:** starts `lightsmithd run` on an isolated test instance with virtual devices only, drives it through `lightsmith-client` and the `lightsmith` binary, and exercises the service host through injected control events (plus a CI-only real service install).

### Out of scope

- Real hardware buses and drivers, hotplug notifications, Dynamic Lighting and vendor-software conflict detection (mvp-03). `diagnostics.conflicts` is specified on the wire here, but returns `unsupported` until mvp-03 implements it.
- `state.toml` autosave/restore, profiles and `profile.changed` (mvp-04, capability `state-persistence`). This change only provides the persistence hook and the wire shapes; `profiles.*` return `unsupported`.
- Effect implementations, the render loop, `effects.list` content and `state.set_effect` behavior (mvp-04). This change fixes their wire shapes and the engine hook only. Per-device brightness and its worker encoding are in this change.
- The CLI commands `fix dynamic-lighting` and the mDNS firewall rule itself (mvp-03), `effect` and `profile` (mvp-04), and `lightsmith mcp`, MCP rate limiting and release packaging (mvp-05).
- Setting and clearing `active_profile` (mvp-04). This change defines the field and never sets it.
- Per-user features through a user-session helper or tray app, an MSI, code signing, SMBus/PawnIO, OpenRGB interop, UIs, the undo stack, `lightsmith schema`, Windows Event Log output, config hot reload, and Linux/macOS transports. The design keeps a Unix-socket transport possible behind a trait.

## Capabilities

### New Capabilities

- `device-engine`: config loading and validation, the device registry, per-device workers, selector resolution, the in-memory desired-state model, the persistence and effect hooks, change attribution, the shared request handler, and the hardware-ownership mutex (`lightsmith-engine`).
- `ipc-protocol`: framing, the JSON-RPC 2.0 envelope, the handshake and versioning, method and notification schemas (including `daemon.status`), error mapping, size limits, forward-compat rules and event subscriptions (`lightsmith-proto`).
- `daemon`: `lightsmithd` as the `Lightsmith` Windows service and in `run` mode. Covers service install/uninstall/start/stop and elevation checks, data-directory ACLs, pipe creation and hardening, client-side server verification, startup order, single ownership, shutdown and on-exit behavior, suspend/resume, logging and test instances.
- `cli`: the `lightsmith` command-line client and the `lightsmith-client` library. Covers commands, the JSON envelope, exit codes, input forms, no-prompt behavior and `--standalone`.

### Modified Capabilities

None. mvp-01's `device-model` and `virtual-devices` are consumed, not modified.

## Impact

- **New code:** `crates/lightsmith-engine`, `crates/lightsmith-proto`, `crates/lightsmithd`, `crates/lightsmith-client` and `crates/lightsmith-cli`. These fill the mvp-01 stubs. Edition 2024, latest stable toolchain.
- **Dependencies** (latest major version of each at implementation time):
  - `serde`, `serde_json` (proto), `serde_ignored` (config unknown keys)
  - `tokio` (features `rt`, `net`, `io-util`, `sync`, `time`, `macros`, `signal`) in `lightsmithd`, `lightsmith-client` and `lightsmith-cli`. `lightsmith-engine` stays runtime-free.
  - `windows-service` (service host and SCM control) in `lightsmithd` and `lightsmith-client` (service state for hints)
  - `windows` (Pipes, Security, Authorization, Threading, Power, Services, Shell)
  - `clap`, `toml`, `crossbeam-channel`, `tracing`, `tracing-appender`
  - dev-only: `assert_cmd`, `tempfile`, `insta`
- **System state:** the `Lightsmith` service registration, `%ProgramFiles%\Lightsmith\` (`lightsmithd.exe` and `lightsmith.exe`) on the machine PATH, and `%ProgramData%\Lightsmith\` (`config.toml` read-only to the service and users, `logs\` written). Run mode and standalone use `%LOCALAPPDATA%\Lightsmith\`. This change writes no `state.toml`.
- **Downstream:**
  - mvp-03 registers real buses with the registry, uses the open-failure classification, implements `diagnostics.conflicts`, consumes the forwarded session-change events, adds the `fix dynamic-lighting` CLI command, and registers the mDNS firewall rule as an install/uninstall hook.
  - mvp-04 implements the effect hook and the persistence hook (`state.toml`), `effects.list` and `profiles.*`, registers the `[effects]` config section, adds warning codes, sets and clears `active_profile`, and adds the CLI `effect`/`profile` commands.
  - mvp-05 builds `lightsmith mcp` on `lightsmith-client` and the embedded backend, reads attribution from `daemon.status`, and packages the binaries whose README tells users to run `lightsmithd install` elevated.
- **Docs:** `docs/protocol.md` (the wire contract), and a CLI and service section in `README.md`.
