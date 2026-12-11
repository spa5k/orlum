# Spec Delta

## Purpose

Defines how the Lightsmith repository is laid out, licensed, built, checked and contributed to: workspace and toolchain, licensing and attribution, CI gates, dependency policy, contributor and agent docs, and the shared file-path and logging conventions.

## ADDED Requirements

### Requirement: Cargo workspace with contract crates
The repository root SHALL be a Cargo workspace whose members under `crates/` are exactly the contract crates:
- libraries: `lightsmith-core`, `lightsmith-drivers`, `lightsmith-effects`, `lightsmith-engine`, `lightsmith-proto`, `lightsmith-client`, `lightsmith-mcp`
- binary crates: `lightsmith-cli` (binary `lightsmith`) and `lightsmithd` (binary `lightsmithd`)

All members SHALL use edition 2024 and license `GPL-3.0-or-later`.

#### Scenario: Workspace builds
- **WHEN** `cargo build --workspace` runs on a clean Windows checkout
- **THEN** the build succeeds and produces `lightsmith.exe` and `lightsmithd.exe`

#### Scenario: Stub binaries report version
- **WHEN** `lightsmith --version` or `lightsmithd --version` runs
- **THEN** it prints the crate version and exits with code 0

#### Scenario: Unknown arguments on a stub
- **WHEN** a stub binary is run with an unknown argument
- **THEN** it prints a "not yet implemented" message to stderr and exits with code 2

### Requirement: Pinned stable toolchain
The repository SHALL pin the stable Rust channel, with the `rustfmt` and `clippy` components, in `rust-toolchain.toml`. The workspace `rust-version` (MSRV) SHALL equal the current stable release at the time it is set, and it MAY be raised to the new stable release at any time; older toolchains are not supported. Nightly-only features MUST NOT be used.

#### Scenario: Toolchain selected automatically
- **WHEN** a contributor runs `cargo` in the repository with rustup installed
- **THEN** the stable toolchain with rustfmt and clippy is used

#### Scenario: Old toolchain refused
- **WHEN** the workspace is built with a Rust release older than the declared `rust-version`
- **THEN** cargo refuses to build and names the required version

### Requirement: Latest dependency majors
Workspace dependencies SHALL be declared once in `[workspace.dependencies]`, at the latest major version published on crates.io when they are added. A dependency MAY stay on an older major only with a comment in `Cargo.toml` giving the reason.

#### Scenario: Older major needs a reason
- **WHEN** a reviewer finds a workspace dependency that is not on its latest major version
- **THEN** the `Cargo.toml` line has a comment explaining why, or the dependency is upgraded

### Requirement: Workspace lint policy
Workspace lints SHALL deny warnings in CI. They SHALL forbid `unsafe` code in `lightsmith-core`, `lightsmith-proto` and `lightsmith-effects`, and SHALL require a `// SAFETY:` comment on every `unsafe` block elsewhere.

#### Scenario: Unsafe in core rejected
- **WHEN** an `unsafe` block is added to `lightsmith-core`
- **THEN** compilation fails

#### Scenario: Undocumented unsafe rejected
- **WHEN** an `unsafe` block without a `// SAFETY:` comment is added to `lightsmith-drivers`
- **THEN** `cargo clippy -- -D warnings` fails

### Requirement: License files
The project SHALL be licensed GPL-3.0-or-later. The repository SHALL contain:
- `LICENSE` with the full, unmodified GNU GPL version 3 text
- `LICENSES/GPL-3.0-or-later.txt` with the same text, so SPDX tooling can resolve the identifier
- a "License" section in `README.md` stating `GPL-3.0-or-later`

#### Scenario: Licensing is discoverable
- **WHEN** a reader opens `LICENSE`
- **THEN** it is the GNU General Public License version 3 text, and the README states that the project is GPL-3.0-or-later

### Requirement: SPDX headers on source files
Every Rust source file and build script SHALL begin with `// SPDX-License-Identifier: GPL-3.0-or-later`, followed by a copyright line. Ported files use the same identifier (see the porting rule). A header check SHALL run in CI. It MUST fail and list each offending path when a header is missing or carries another identifier.

#### Scenario: Missing header fails CI
- **WHEN** a `.rs` file without an SPDX header is committed
- **THEN** the header check fails and prints that file's path

#### Scenario: Wrong identifier fails CI
- **WHEN** a `.rs` file declares `SPDX-License-Identifier: MIT` or `SPDX-License-Identifier: GPL-2.0-or-later`
- **THEN** the header check fails and prints that file's path

### Requirement: OpenRGB porting and attribution
Code SHALL be ported from OpenRGB only from upstream files tagged `GPL-2.0-or-later`; translating into Rust is still porting. Other files MUST NOT be ported, only reimplemented from docs or captures. A ported file SHALL carry the project SPDX header, then `Ported from OpenRGB: <path> @ <commit> (upstream GPL-2.0-or-later)` and the upstream copyright lines. The header check MUST fail on a port line lacking the path, a 40-hex commit or the upstream note.

#### Scenario: Incomplete port attribution fails
- **WHEN** a file contains `Ported from OpenRGB:` without a commit hash
- **THEN** the header check fails and prints that file's path

#### Scenario: Port line without upstream license fails
- **WHEN** a file's port line has a path and commit but no `(upstream GPL-2.0-or-later)` note
- **THEN** the header check fails and prints that file's path

#### Scenario: Rule documented
- **WHEN** a contributor reads `CONTRIBUTING.md` or `AGENTS.md`
- **THEN** both state the upstream SPDX requirement, the attribution header format, that translation to Rust does not change the rule, and that files tagged GPL-2.0-only or untagged are not ported

### Requirement: Dependency license policy
A `deny.toml` SHALL make `cargo deny check` pass only when every dependency license is on this GPL-3.0-compatible allow list:
- MIT, BSD-2-Clause, BSD-3-Clause, ISC, Zlib
- Apache-2.0, Apache-2.0 WITH LLVM-exception, MPL-2.0, Unicode-3.0
- GPL-2.0-or-later, GPL-3.0-or-later, LGPL-2.1-or-later, LGPL-3.0-or-later

Anything else fails, including GPL-2.0-only. Workspace crates count as `GPL-3.0-or-later`. Only crates.io sources are allowed; advisories are checked.

#### Scenario: Disallowed license fails
- **WHEN** a dependency licensed only GPL-2.0-only is added
- **THEN** `cargo deny check licenses` fails and names the crate

#### Scenario: Unknown git source fails
- **WHEN** a dependency is added from a git repository
- **THEN** `cargo deny check sources` fails

### Requirement: Continuous integration on Windows
A GitHub Actions workflow SHALL run on every push and pull request to `main`, on `windows-latest`:
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo deny check`
- the SPDX header check

Any failing step MUST fail the workflow.

#### Scenario: Formatting violation
- **WHEN** a pull request contains unformatted Rust code
- **THEN** the Windows job fails at the fmt step

#### Scenario: Clippy warning
- **WHEN** a pull request introduces a clippy warning
- **THEN** the Windows job fails at the clippy step

#### Scenario: Green build
- **WHEN** a pull request passes all steps
- **THEN** the workflow reports success

### Requirement: Portability check on Linux
The CI workflow SHALL run a job on `ubuntu-latest` that builds and tests only the portable crates. The list is held in one place in the workflow. Initially it is `lightsmith-core`, `lightsmith-drivers` (with only the `virtual` feature), `lightsmith-effects` and `lightsmith-proto`. Windows-only code in those crates MUST be behind `cfg(windows)`.

#### Scenario: Windows API leak caught
- **WHEN** a portable crate calls a Windows-only API without `cfg(windows)`
- **THEN** the Ubuntu job fails to build

#### Scenario: Non-portable crates skipped
- **WHEN** the Ubuntu job runs
- **THEN** it does not build `lightsmithd`, `lightsmith-cli`, `lightsmith-client`, `lightsmith-engine` or `lightsmith-mcp`

### Requirement: Dependabot
The repository SHALL configure Dependabot to check weekly for Cargo and GitHub Actions updates. Cargo minor and patch updates SHALL be grouped into one pull request.

#### Scenario: Dependabot config valid
- **WHEN** `.github/dependabot.yml` is parsed by GitHub
- **THEN** it declares the `cargo` and `github-actions` ecosystems on a weekly schedule

### Requirement: Issue templates
The repository SHALL provide GitHub issue forms for:
- a bug report: version, Windows build, steps to reproduce, expected and actual behavior, and logs from the contract logs directory
- a device request: vendor and model, the VID and PID, `lightsmith --json devices` output, whether OpenRGB supports it, and an optional USB capture

Blank issues SHALL be disabled.

#### Scenario: Device request needs VID and PID
- **WHEN** a user submits the device request form without VID and PID
- **THEN** GitHub refuses the submission because those fields are required

### Requirement: Agent and contributor guides
The repository root SHALL contain `AGENTS.md` for coding agents and `CONTRIBUTING.md` for humans. Together they SHALL state:
- the build, test, lint and header-check commands
- the crate layout and each crate's responsibility
- that shared contract names come from `openspec/config.yaml`
- error-code usage, logging conventions, SPDX and porting rules
- that changes go through OpenSpec

#### Scenario: Agent finds the commands
- **WHEN** a coding agent reads `AGENTS.md`
- **THEN** it finds the exact commands that CI runs, in the same order

### Requirement: Standard file locations
The core library SHALL resolve the data root for a scope: **service** (the Windows service) uses `%ProgramData%\Lightsmith\`, and **user** (`lightsmithd run`, standalone) uses `%LOCALAPPDATA%\Lightsmith\`. `LIGHTSMITH_HOME` SHALL override both. The root holds `config.toml`, `state.toml`, `profiles\<name>.toml` and `logs\`. Directories SHALL be created on demand, without setting ACLs. Profile names with path separators, `..` or reserved Windows device names MUST be rejected.

#### Scenario: Service root
- **WHEN** service-scope paths are resolved on Windows without `LIGHTSMITH_HOME`, and `ProgramData` is `C:\ProgramData`
- **THEN** the logs directory is `C:\ProgramData\Lightsmith\logs`

#### Scenario: User root
- **WHEN** user-scope paths are resolved on Windows without `LIGHTSMITH_HOME`, and `LOCALAPPDATA` is `C:\Users\a\AppData\Local`
- **THEN** the logs directory is `C:\Users\a\AppData\Local\Lightsmith\logs`

#### Scenario: Override for tests
- **WHEN** `LIGHTSMITH_HOME` is set to a temporary directory
- **THEN** every path resolves under that directory, for both the service and user scopes

#### Scenario: Unsafe profile name
- **WHEN** the profile path for `..\evil` or `CON` is requested
- **THEN** the request fails with code `invalid_params`

#### Scenario: Missing base variable
- **WHEN** user-scope paths are resolved on Windows with neither `LIGHTSMITH_HOME` nor `LOCALAPPDATA` set (or service-scope paths with neither `LIGHTSMITH_HOME` nor `ProgramData`)
- **THEN** resolution fails with code `internal`, and the message names both variables

### Requirement: Logging conventions
The shared logging setup SHALL use `tracing`, with:
- the level filter from `LIGHTSMITH_LOG` (default `info`)
- optional daily-rolling files under the resolved data root's `logs\`, keeping 7 files
- optional human-readable stderr output

It MUST NEVER write to stdout, which is reserved for CLI JSON and MCP stdio. Device events SHALL use the fields `device_id`, `bus` and `driver`.

#### Scenario: Stdout stays clean
- **WHEN** logging is initialized with console output, and events at every level are emitted
- **THEN** nothing is written to stdout

#### Scenario: Rolling file created
- **WHEN** logging is initialized with file output for `lightsmithd` and a given data root
- **THEN** a file prefixed `lightsmithd` appears in that root's logs directory, containing the emitted events

#### Scenario: Invalid filter
- **WHEN** `LIGHTSMITH_LOG` holds an unparsable directive
- **THEN** initialization falls back to `info` and logs one warning naming the bad directive
