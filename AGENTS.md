# AGENTS.md

Guide for coding agents working in Orlum (GPL-3.0-or-later Rust RGB lighting controller for Windows 11 and macOS).

New here? The `orlum-contribute` skill (`.claude/skills/`, `.agents/skills/`) is the short path: which
kind of change to make, how to test without hardware, and what a pull request needs. The skills
in `skills/` are a product feature: they ship inside the `orlum` binary (`orlum skill`) for users' agents.
Keep them true when you change a command they name.

## CI Commands (run in order)

Run these commands in CI order before finishing a change:

```pwsh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
pwsh tools/check-spdx.ps1
ast-grep test --skip-snapshot-tests
ast-grep scan
pwsh tools/lint-ratchet.ps1
```

On macOS (no `pwsh` needed), run the same without the two `pwsh` steps, then the Swift package (the `macos` CI job runs clippy, test and both Swift commands):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
ast-grep test --skip-snapshot-tests
ast-grep scan
tools/check-windows.sh
(cd ui/macos && swift build && swift test)
```

The lint policy is strict and documented in `docs/linting.md`. In short:

- Lints live in `[workspace.lints]` in `Cargo.toml`, in three tiers (enforced, ratchet, off).
- Suppress with `#[expect(lint, reason = "...")]`, never `#[allow]`.
- If you fix ratcheted violations, run `pwsh tools/lint-ratchet.ps1 -Update` and commit the lower `tools/lint-baseline.json`. Never raise a count to make CI pass; fix the new code.
- The Windows app builds with analyzers on and warnings as errors (`ui/windows/Directory.Build.props`, `ui/windows/.editorconfig`).

Portable crates must also build and test on Linux (`ubuntu-latest` CI job), with Windows-only code behind `cfg(windows)`:

```bash
for crate in orlum-core orlum-proto orlum-effects orlum-support; do
  cargo build -p "$crate"
  cargo test -p "$crate"
done
cargo build -p orlum-drivers --no-default-features --features virtual
cargo test -p orlum-drivers --no-default-features --features virtual
```

## Crate Map

All ten workspace members live under `crates/` (edition 2024, `license = "GPL-3.0-or-later"`):

| Crate | Kind | Responsibility |
| --- | --- | --- |
| `orlum-core` | lib | Shared model, errors, colors, selectors, paths, logging |
| `orlum-drivers` | lib | Driver traits (`Device`, `Detector`, `Bus`, `Transport`) and virtual/HID/WLED drivers |
| `orlum-effects` | lib | `Effect` trait and built-in effects |
| `orlum-engine` | lib | Per-device workers, registry, desired state, request handler |
| `orlum-proto` | lib | IPC wire types, framing, and JSON-RPC session |
| `orlum-client` | lib | Named-pipe (Windows), Unix-socket (macOS) and embedded client backends |
| `orlum-cli` | bin (`orlum`) | CLI binary (`--json`, `--standalone`, `mcp` subcommand) |
| `orlumd` | bin (`orlumd`) | Windows service, macOS launchd agent, and foreground dev daemon |
| `orlum-mcp` | lib | MCP server library, invoked via `orlum mcp` |
| `orlum-support` | lib | Device support kit: passive enumeration, sessions, capture control, pcap analyzer, redaction, bundling, replay, scaffolding |

Lint rules: `#![forbid(unsafe_code)]` in `orlum-core`, `orlum-proto`, `orlum-effects`, and the portable modules of `orlum-support`; every `unsafe` block elsewhere requires a `// SAFETY:` comment (`clippy::undocumented_unsafe_blocks = "deny"`). The macOS platform code has `unsafe` only in the IOKit module `crates/orlum-drivers/src/hid/iokit.rs`; keep it there.

## Shared Contracts

All shared contracts come from `openspec/config.yaml` (crate names, IPC methods and notifications, wire shapes, error codes, selectors, color input, paths, licensing). Use those names verbatim; do not invent aliases.

## Error Codes

Every crate returns `orlum_core::Result<T>` (`orlum_core::Error` with `ErrorCode`). Do not add per-crate error enums. Binaries may use `anyhow` only at the outermost layer and map unhandled failures to `internal`.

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

- Use `tracing` only. Library crates emit `tracing` events; only binaries initialize logging (`orlum_core::logging::init`).
- **Never log to stdout.** Stdout is reserved for CLI `--json` output and MCP stdio. Console logs go to `stderr` only.
- Filter levels via `ORLUM_LOG` (default `info`). Invalid directives fall back to `info` with a warning.
- File logs roll daily under `<data_root>\logs\`, keeping 7 files.
- Device events must include structured fields `device_id`, `bus`, and `driver`.

## Data Paths

Resolved by `orlum_core::paths::Paths::resolve(Scope)`:

- **Service scope** (`orlumd` Windows service): `%ProgramData%\Orlum\`
- **User scope** (`orlumd run`, `orlum --standalone`): `%LOCALAPPDATA%\Orlum\`
- **macOS** (always user scope: the launchd agent runs `orlumd run`): `~/Library/Application Support/Orlum/`. The socket (`orlum[-<instance>].sock`) and the ownership lock (`orlum[-<instance>].lock`) live there too, and do not follow `ORLUM_HOME`.
- **Override** (tests and custom environments): `ORLUM_HOME` overrides both scopes.

Layout under the resolved root: `config.toml` (admin-writable only in service scope), `state.toml`, `profiles\<name>.toml`, `logs\`, `devices.toml` (cache of each device's last kind, name and model).

## macOS

macOS support came with `openspec/changes/add-macos-app` (contracts: "macOS contracts" in `openspec/config.yaml`). The daemon is a per-user launchd agent (`io.github.spa5k.orlum.daemon`) that runs `orlumd run`; clients use a Unix socket instead of the pipe; ownership is a file lock instead of the mutex. The SwiftUI app is the Swift package `ui/macos`.

- **Develop:** `cargo run -p orlumd -- run --virtual --instance dev` in one terminal, `ORLUM_INSTANCE=dev cargo run -p orlum-cli -- devices` in another. The app: `ORLUM_INSTANCE=dev swift run Orlum` in `ui/macos`. `orlumd install|uninstall|start|stop` manage the agent and need no elevation.
- **Check Windows from the Mac.** macOS work adds `cfg(target_os = "macos")` / `cfg(unix)` siblings next to the Windows code and does not restructure code that Windows compiles. After any change to a crate, run `tools/check-windows.sh` (needs `rustup target add x86_64-pc-windows-msvc`): it runs clippy for the Windows target over the whole workspace with warnings as errors. It type-checks only; linking and the tests run in the `windows` CI job.
- **Windows-only features** (SMBus, SDK bridges, the `os` sensor bus, Dynamic Lighting, capture control) fail with `unsupported` or a `daemon.status` warning on macOS; they never stop the daemon.
- **Input Monitoring.** Opening a keyboard or mouse collection needs the user to allow `orlumd` under System Settings > Privacy & Security > Input Monitoring. With ad hoc signing the grant is lost when the binary changes. HID on macOS is not yet tested on real hardware.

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
orlumd run --virtual
```

## OpenSpec Workflow

All changes go through OpenSpec under `openspec/changes/<name>/`:

- Planning artifacts: `proposal.md`, `design.md`, `specs/<capability>/spec.md`, and `tasks.md`.
- Apply tasks in order from `tasks.md` and check off each task (`- [x]`) as it is completed and verified.
- Check `openspec/config.yaml` before adding or renaming any cross-crate symbol or contract.
