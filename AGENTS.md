# AGENTS.md

Guide for coding agents working in Lightsmith (GPL-3.0-or-later Rust RGB lighting controller for Windows 11).

## CI Commands (run in order)

Run these commands in CI order before finishing a change:

```pwsh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
pwsh tools/check-spdx.ps1
```

Portable crates must also build and test on Linux (`ubuntu-latest` CI job), with Windows-only code behind `cfg(windows)`:

```bash
for crate in lightsmith-core lightsmith-proto lightsmith-effects lightsmith-support; do
  cargo build -p "$crate"
  cargo test -p "$crate"
done
cargo build -p lightsmith-drivers --no-default-features --features virtual
cargo test -p lightsmith-drivers --no-default-features --features virtual
```

## Crate Map

All ten workspace members live under `crates/` (edition 2024, `license = "GPL-3.0-or-later"`):

| Crate | Kind | Responsibility |
| --- | --- | --- |
| `lightsmith-core` | lib | Shared model, errors, colors, selectors, paths, logging |
| `lightsmith-drivers` | lib | Driver traits (`Device`, `Detector`, `Bus`, `Transport`) and virtual/HID/WLED drivers |
| `lightsmith-effects` | lib | `Effect` trait and built-in effects |
| `lightsmith-engine` | lib | Per-device workers, registry, desired state, request handler |
| `lightsmith-proto` | lib | IPC wire types, framing, and JSON-RPC session |
| `lightsmith-client` | lib | Named-pipe and embedded client backends |
| `lightsmith-cli` | bin (`lightsmith`) | CLI binary (`--json`, `--standalone`, `mcp` subcommand) |
| `lightsmithd` | bin (`lightsmithd`) | Windows service and foreground dev daemon |
| `lightsmith-mcp` | lib | MCP server library, invoked via `lightsmith mcp` |
| `lightsmith-support` | lib | Device support kit: passive enumeration, sessions, capture control, pcap analyzer, redaction, bundling, replay, scaffolding |

Lint rules: `#![forbid(unsafe_code)]` in `lightsmith-core`, `lightsmith-proto`, `lightsmith-effects`, and the portable modules of `lightsmith-support`; every `unsafe` block elsewhere requires a `// SAFETY:` comment (`clippy::undocumented_unsafe_blocks = "deny"`).

## Shared Contracts

All shared contracts come from `openspec/config.yaml` (crate names, IPC methods and notifications, wire shapes, error codes, selectors, color input, paths, licensing). Use those names verbatim; do not invent aliases.

## Error Codes

Every crate returns `lightsmith_core::Result<T>` (`lightsmith_core::Error` with `ErrorCode`). Do not add per-crate error enums. Binaries may use `anyhow` only at the outermost layer and map unhandled failures to `internal`.

| `ErrorCode` (`error.data.code`) | CLI Exit Code |
| --- | --- |
| *(success)* | `0` |
| `internal` | `1` |
| `invalid_params` / usage | `2` |
| `not_found` | `3` |
| `daemon_unavailable` | `4` |
| `permission_denied` | `5` |
| `device_io` | `6` |
| `ownership_conflict` | `7` |
| `unsupported` | `8` |
| `already_exists` | `9` |
| `rate_limited` | `10` |

## Logging Conventions

- Use `tracing` only. Library crates emit `tracing` events; only binaries initialize logging (`lightsmith_core::logging::init`).
- **Never log to stdout.** Stdout is reserved for CLI `--json` output and MCP stdio. Console logs go to `stderr` only.
- Filter levels via `LIGHTSMITH_LOG` (default `info`). Invalid directives fall back to `info` with a warning.
- File logs roll daily under `<data_root>\logs\`, keeping 7 files.
- Device events must include structured fields `device_id`, `bus`, and `driver`.

## Data Paths

Resolved by `lightsmith_core::paths::Paths::resolve(Scope)`:

- **Service scope** (`lightsmithd` Windows service): `%ProgramData%\Lightsmith\`
- **User scope** (`lightsmithd run`, `lightsmith --standalone`): `%LOCALAPPDATA%\Lightsmith\`
- **Override** (tests and custom environments): `LIGHTSMITH_HOME` overrides both scopes.

Layout under the resolved root: `config.toml` (admin-writable only in service scope), `state.toml`, `profiles\<name>.toml`, `logs\`.

## Vendor and System Libraries

Working hardware is the goal. Any vendor or system library, SDK or driver that makes a device work may be used (NVML, NVAPI, AMD ADL/ADLX, vendor HID/USB SDK DLLs, PawnIO, and similar). Prefer loading the copy installed on the user's system at run time; bundle a vendor binary only if its licence allows redistribution. Never drop or defer a feature just because it needs such a library. See "Vendor and system libraries" in `openspec/config.yaml`.

## Licensing, SPDX Headers, and OpenRGB Porting

- License: `GPL-3.0-or-later` (see `LICENSE` and `LICENSES/GPL-3.0-or-later.txt`).
- Every `.rs` file and `build.rs` must start on line 1 with:
  `// SPDX-License-Identifier: GPL-3.0-or-later`
  followed by a copyright line. Enforced by `pwsh tools/check-spdx.ps1`.
- **OpenRGB porting rule:**
  - Port code **only** from upstream OpenRGB files tagged `GPL-2.0-or-later`.
  - Files tagged `GPL-2.0-only` or untagged **must not** be ported; reimplement from protocol docs or USB captures instead.
  - Translating C++ into Rust still counts as porting.
  - Ported files keep `// SPDX-License-Identifier: GPL-3.0-or-later` on line 1, followed by:
    `// Ported from OpenRGB: <path> @ <40-hex-commit> (upstream GPL-2.0-or-later)`
    and the upstream copyright lines.

## Virtual Devices

Virtual devices are disabled by default. Enable them for local development or testing either by adding to `config.toml`:

```toml
[virtual]
enabled = true
```

or by running the foreground daemon with:

```pwsh
lightsmithd run --virtual
```

## OpenSpec Workflow

All changes go through OpenSpec under `openspec/changes/<name>/`:

- Planning artifacts: `proposal.md`, `design.md`, `specs/<capability>/spec.md`, and `tasks.md`.
- Apply tasks in order from `tasks.md` and check off each task (`- [x]`) as it is completed and verified.
- Check `openspec/config.yaml` before adding or renaming any cross-crate symbol or contract.
