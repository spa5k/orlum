# Linting and code checks

Orlum uses four layers of automated checks. All of them run in CI, and every one can be run
locally with the commands below.

| Layer | Tool | Config | What it catches |
| --- | --- | --- | --- |
| Rust lints | clippy + rustc | `[workspace.lints]` in `Cargo.toml`, `clippy.toml` | Bugs, panics, sloppy casts, style |
| Lint ratchet | `tools/lint-ratchet.ps1` | `tools/lint-baseline.json` | Strict lints the code does not meet yet: counts may only go down |
| Project rules | ast-grep | `sgconfig.yml`, `tools/ast-grep/rules/` | Orlum's own conventions (stdout, errors, logging fields) |
| C# analyzers | .NET analyzers | `ui/windows/Directory.Build.props`, `ui/windows/.editorconfig` | Disposal, culture, async misuse, unused code |

## Commands

```pwsh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
pwsh tools/lint-ratchet.ps1            # fails if a ratcheted count rose, or fell without -Update
ast-grep scan                          # fails on error-level rules
ast-grep test --skip-snapshot-tests    # the rules' own tests
dotnet build ui/windows/Orlum.sln -c Debug -p:Platform=x64   # warnings are errors
```

Install ast-grep with `npm i -g @ast-grep/cli` (or `cargo install ast-grep --locked`).

## Rust lint tiers

Every lint in `Cargo.toml` is in one of three tiers, and the comment above it says which and why.

- **Enforced:** level `warn`. CI runs clippy with `-D warnings`, so a hit fails the build. That
  covers the whole `pedantic` group, a hand-picked set from `nursery` and `restriction`
  (including `unwrap_used` and `panic`, promoted from the ratchet when they reached zero), and
  rustc's `rust_2018_idioms` plus a few rustc lints such as `unused_qualifications` and
  `unreachable_pub` (an item only its own crate uses is `pub(crate)`, so dead code shows up).
- **Ratchet:** level `allow` in `Cargo.toml`, counted per crate by `tools/lint-ratchet.ps1`.
  These are lints worth meeting that the code does not meet yet (`expect_used`,
  `indexing_slicing`, `cast_possible_truncation`, ...).
- **Off:** level `allow`, each with the reason it does not fit this codebase.

`clippy.toml` lets tests unwrap, index, panic and print: a failing assertion is the point of a
test.

### Suppressing a lint

Use `#[expect(lint, reason = "...")]`, never `#[allow]`. An `expect` fails the build once the
code no longer triggers the lint, so stale suppressions cannot pile up. `allow_attributes` and
`allow_attributes_without_reason` are ratcheted, so existing `#[allow]`s are counted and new
ones fail CI.

## The lint ratchet

The ratchet lets us turn on strict lints without fixing thousands of existing sites first.
Each ratcheted lint has a count per crate in `tools/lint-baseline.json`:

- If a count **rises**, CI fails and lists the lint and crate. Fix the new code. To see every
  site of a lint, run `pwsh tools/lint-ratchet.ps1 -Show clippy::expect_used`.
- If a count **falls**, CI also fails until you run `pwsh tools/lint-ratchet.ps1 -Update` and
  commit the lower baseline. A fix therefore stays fixed: nobody can spend the slack later.
- `-Update` refuses to raise a count. `-AllowIncrease` exists for a reviewed exception and
  should show up in code review as a baseline diff that goes up.

When a lint's count reaches zero in every crate, move it from the ratchet tier to the
enforced tier in `Cargo.toml` and delete it from the baseline.

The ast-grep rules with `severity: warning` are ratcheted the same way, under the names
`ast-grep/<rule-id>`.

## ast-grep rules

These rules encode conventions from `AGENTS.md` that clippy cannot know about.

| Rule | Level | Convention |
| --- | --- | --- |
| `no-stdout-in-libs` | error | Library crates never print: stdout is for `--json` output and MCP stdio |
| `no-thread-sleep-in-async` | error | No blocking sleep on a Tokio worker |
| `no-process-exit-in-libs` | error | Only binaries choose exit codes |
| `error-types-live-in-core` | error | No per-crate error enums; use `orlum_core::Error` |
| `no-string-error-result` | error | Return `orlum_core::Result<T>`, not `Result<T, String>` |
| `no-literal-reason` | error | Error reasons come from `orlum_core::reason`, never a string literal |
| `keep-error-source` | error | Attach the cause with `.with_source(e)` instead of formatting it into the message (`Display` still shows `message: cause`) |
| `no-narrowing-len-cast` | ratchet | `len() as u8` silently wraps; check it |
| `device-event-fields` | error | Device events carry `device_id`, `bus` and `driver` together, or run inside a `device` span that does |
| `use-candidate-as-hid` | error | Use `Candidate::as_hid()`/`as_smbus()`, not a match on the variant |
| `deviceinfo-constructor` | error | Build a `DeviceInfo` with `DeviceInfo::new(..)` and `with_*` setters |
| `use-rgb-pack` | error | Use `Rgb::to_array()` or `ChannelOrder`, not a hand-written channel array |

Every rule has a test file in `tools/ast-grep/rule-tests/` with code it must accept and code it
must reject. Add a test case whenever you change a rule or find a false positive.

To add a rule: write `tools/ast-grep/rules/<id>.yml` (start from an existing one), add
`tools/ast-grep/rule-tests/<id>-test.yml`, run `ast-grep test --skip-snapshot-tests`, then
`ast-grep scan`. If the rule has hits, give it `severity: warning` and add it to the ratchet
with `pwsh tools/lint-ratchet.ps1 -Update -AllowIncrease` (in the same change), or fix the
hits and make it an `error`.

## C# (Windows app)

`ui/windows/Directory.Build.props` turns on the .NET analyzers (`AnalysisLevel=latest`,
`AnalysisMode=Recommended`), enforces code style at build time and makes every warning an
error. The `Lightsmith.Samples*` design references are exempt. `ui/windows/.editorconfig`
tunes the analyzers for a WinUI app: `ConfigureAwait` is required in `Orlum.Client` but off in
the app (UI code must resume on the UI thread), and a few rules are advice only. Suppress a
rule with `[SuppressMessage(..., Justification = "...")]`, never with `#pragma` alone.
