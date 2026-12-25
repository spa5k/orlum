# Proposal

## Why

Orlum is meant to be driven by agents, and most of its 104 protocol packs wait for someone with
the hardware to try them. A check of the CLI, the agent docs and the contribution path on
2026-12-16 found what stands in the way:

- **No skills.** An agent has to find and read a 767-line page to use Orlum well.
- **A dead end for the most common "add my device" case.** `support enumerate` says a device is
  `known` without saying that its driver is experimental and off, so an agent tells the user it
  already works.
- **A starting point nobody can reach.** Protocol packs are the way to add a device without
  code, but an installed Orlum cannot show the ones it has.
- **A check that does not check.** `dev pack check` accepts a lighting pack with no test
  vectors, and a user pack with wrong vectors still loads.
- **Hints that lead nowhere.** The Dynamic Lighting warning names a command that cannot turn it
  off; `profile save` answers CLI users with IPC syntax; `scene load "Movie night"` fails on
  characters, though that is the name the app shows.
- **No way to report back.** There is no form for "I tried this experimental driver".

## What Changes

- Two skills in `skills/`, built into `orlum.exe`, and `orlum skill list|show|install`.
- A contributor skill for this repository.
- `support enumerate` fills the existing `orlum.status` field: `verified` or `experimental`.
- `orlum dev pack list|show`. Lighting packs need test vectors, and user packs are checked
  against theirs when they load.
- Scenes load by name or display name.
- Corrected hints, an aligned `profile list`, and no more warning from `scene starter` about
  devices without lights.
- `CONTRIBUTING.md` starts from what the contributor has; a Driver report form; a pull request
  template.

### Out of scope

- Adding a device while Orlum runs, without administrator steps by hand. That design is in
  `add-runtime-device-packs`.
- Publishing a release or making the repository public.
