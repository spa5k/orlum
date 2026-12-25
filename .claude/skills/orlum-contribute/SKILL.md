---
name: orlum-contribute
description: Make a change to the Orlum code base that can be merged - pick the kind of contribution, set up, test without hardware, run the right checks and open the pull request. Use when working in an Orlum checkout on a bug fix, feature, protocol pack, driver, docs or the Windows app, or when someone asks how to contribute.
---

# Contribute to Orlum

`AGENTS.md` holds the binding rules (contracts, licensing, lints, logging). Read it first. This
skill is the short path through them.

## Pick the smallest change that does it

| Goal | Change |
| --- | --- |
| A device speaks a protocol Orlum knows | One TOML file in `assets/protocols/<vendor>/`. No Rust. See `docs/protocol-packs.md`. |
| A driver was confirmed on real hardware | `status = "verified"`, with who tested which model in the pull request |
| A device needs state, a handshake or encryption | A Rust driver. Start with `orlum dev new-driver`; see `docs/device-support/maintainers.md`. |
| A bug | A test that fails, then the fix |
| A new command, IPC method or setting | An OpenSpec change first, and the name in `openspec/config.yaml` |

A bug fix, a pack or a docs fix needs no OpenSpec change. New behaviour does:
`openspec/changes/<name>/` with `proposal.md`, `design.md`, `specs/` and `tasks.md`.

## Try it without touching real devices

A named instance sees virtual devices only, and has its own pipe and data folder:

```pwsh
$env:ORLUM_HOME = "$env:TEMP\orlum-dev"; $env:ORLUM_INSTANCE = "dev"
cargo run -p orlumd -- run --virtual        # terminal 1
cargo run -p orlum-cli -- devices           # terminal 2, same two variables
```

Never stop or replace the installed Orlum service to test, unless the user asks for it.

## A protocol pack

1. Copy the closest pack to `assets/protocols/<vendor>/<id>.toml`. Keep
   `status = "experimental"`.
2. Say at the top where every byte comes from. From OpenRGB, only files marked
   `GPL-2.0-or-later`, with the path and the commit.
3. Take the `[[example]]` bytes from that source, not from what the pack renders.
4. Describe the protocol in `docs/protocols/`, and name that file in `notes`.
5. Check it, then refresh the device list:

```pwsh
cargo run -p orlum-cli -- pack check
cargo test -p orlum-drivers pack
python tools/gen-pack-docs.py
```

## Checks

Run the ones your change touches while you work, and all of them before the pull request. The
list is in `AGENTS.md` under "CI Commands". For the Windows app:

```pwsh
dotnet build ui/windows/Orlum.sln
dotnet test --solution ui/windows/Orlum.sln
```

Hosted CI may not run, so do not count on it: put your local results in the pull request.

## Pull request

- Say what changes for the user, and how you know it works.
- Say what you did not test. "Not tried on real hardware" is fine; leaving it out is not.
- Never include captures, serial numbers or bundles that the owner has not reviewed.
- If an agent wrote it, say so.
