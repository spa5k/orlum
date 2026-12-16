# Design

## D1. Three lint tiers instead of "fix everything first"

Turning on `pedantic`, `nursery` and selected `restriction` lints at once produced 10,312
warnings on 2026-12-15. After auto-fixing the machine-applicable ones and exempting tests
(`clippy.toml`), each remaining lint was put in one tier:

- **Enforced** (`warn`, and CI uses `-D warnings`): everything at or near zero after the
  auto-fix, fixed by hand the same day.
- **Ratchet** (`allow` in `Cargo.toml`, counted by `tools/lint-ratchet.ps1`): valuable lints
  with hundreds of sites, such as `indexing_slicing`, `unreachable_pub`,
  `cast_possible_truncation`, and `unwrap_used`/`expect_used` outside tests.
- **Off** (`allow` with a comment): lints that do not fit an internal, unpublished workspace
  with vendor protocol tables (`must_use_candidate`, `missing_errors_doc`,
  `unreadable_literal`, `match_same_arms`, ...).

## D2. The ratchet counts per crate, not per file

Per-file counts would break every time a file is split (task group 6), which is exactly the
refactoring we want. Per-crate counts survive moves inside a crate, and a lint can still not
"move" between crates without the baseline diff showing it.

The ratchet fails on a count that falls as well as on one that rises, so the baseline always
equals reality and fixed violations cannot be spent later. `-Update` refuses increases;
`-AllowIncrease` is the reviewed escape hatch.

Command-line `-W` flags come after Cargo's `[lints]` flags, so the script can switch the
ratcheted lints on without touching `Cargo.toml`.

## D3. ast-grep for conventions, clippy for code quality

Clippy cannot know that stdout is reserved for `--json` and MCP stdio, that errors must be
`orlum_core::Error`, or that device events need three structured fields. Those are ast-grep
rules with tests. Rules at zero hits are `error`; rules with existing hits are `warning` and
join the ratchet as `ast-grep/<id>`.

## D4. Suppressions use `#[expect]`

`#[expect(lint, reason = "..")]` fails once the lint stops firing, so suppressions do not go
stale. Existing `#[allow]`s are counted by the ratchet (`allow_attributes`).

## D5. C#

`AnalysisMode=Recommended` with warnings as errors. `AnalysisMode=All` was rejected: it
would produce 1,000+ warnings dominated by `CA2007` (ConfigureAwait), which is wrong for UI
code. `CA2007` is on for `Orlum.Client` only.
