# code-health Specification

## Purpose

Keeps the codebase from getting worse while it is being improved: CI enforces a strict lint
policy, and lints the code does not meet yet can only ever trend down.

## Requirements

### Requirement: Enforced lint policy
CI SHALL run `cargo clippy --workspace --all-targets -- -D warnings` with the lint levels in
`[workspace.lints]` of the root `Cargo.toml`, and SHALL build the Windows app with
.NET analyzers in `Recommended` mode and warnings treated as errors. Lint suppressions in Rust
SHALL use `#[expect(lint, reason = "...")]`.

#### Scenario: A new pedantic violation fails CI
- **WHEN** a change adds code that triggers an enforced lint, such as `clippy::manual_let_else`
- **THEN** the clippy step fails

### Requirement: Lint ratchet
For every lint in `tools/lint-baseline.json`, CI SHALL count the violations per crate with
`tools/lint-ratchet.ps1` and SHALL fail when a count differs from the baseline. Running the
script with `-Update` SHALL write lower counts and SHALL refuse higher counts unless
`-AllowIncrease` is given.

#### Scenario: New unwrap in a driver
- **WHEN** a change adds `.unwrap()` to non-test code in `orlum-drivers`
- **THEN** the ratchet step fails and names `clippy::unwrap_used` in `orlum-drivers`

#### Scenario: Fixed violations lower the baseline
- **WHEN** a change removes three `indexing_slicing` sites from `orlum-engine` without updating the baseline
- **THEN** the ratchet step fails and asks for `-Update`
- **AND** after `-Update` the baseline for that crate is three lower and the step passes

### Requirement: Project convention rules
CI SHALL run `ast-grep test` and `ast-grep scan` with the rules in `tools/ast-grep/rules/`.
Error-level rules SHALL fail CI on any hit; warning-level rules SHALL be counted by the lint
ratchet. Library crates SHALL NOT print to stdout, call `process::exit`, or define their own
error types.

#### Scenario: println in a library crate
- **WHEN** a change adds `println!` to non-test code in `orlum-engine`
- **THEN** the ast-grep step fails with rule `no-stdout-in-libs`
