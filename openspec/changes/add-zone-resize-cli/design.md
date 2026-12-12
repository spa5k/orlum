# Design

## Context

`Device::resize_zone(zone, len)` already exists in `crates/lightsmith-drivers/src/lib.rs` and is implemented by `msi_mysticlight` and the virtual strip, but no IPC method reaches it. `crates/lightsmith-engine/src/config.rs` reads `[hid.msi_mysticlight]` (zone name → count) at start. `openspec/config.yaml` said "No MVP method needs elevation" and "config.toml lives in an admin-writable directory, and changes take effect on service restart"; this change adds the first exception and records it there ("Zone resize"). Owner decision: docs/PLAN.md §18d #3.

## Goals / Non-Goals

**Goals:** lights work out of the box on ARGB headers; one deliberate, scriptable, admin-only way to correct a count; no restart.

**Non-Goals:** a UI or agent path to change counts; general remote config editing; detecting strip length.

## Decisions

### D1. Method name and shape: `devices.resize_zone`
`{id, zone, led_count}` or `{id, zone, default: true}`; exactly one of `led_count` and `default` (otherwise `invalid_params`). `id` is an exact device id, not a selector: a resize is never a bulk operation. `zone` matches the zone name case-insensitively, like `zone:` selectors. Result: `{id, zone, led_count, previous, source}` with `source` `config` or `default`.
*Alternatives:* a `zones.*` namespace (one method does not justify a namespace); a selector (bulk resizes are how mistakes spread); folding it into a general `config.set` (too broad a privilege to hand to the pipe).

### D2. Persist in a generic `[zones."<device-id>"]` table
```toml
[zones."hid:0db0:0076:1a2b3c4d"]
"JARGB 1" = 30
"JAF" = 54
```
Generic across drivers, keyed by the stable device id, so a future WLED or hub driver needs no new section. `default: true` removes the key (and the table when empty). The daemon edits the file with `toml_edit` so comments and unrelated sections survive, writes to a temp file in the same directory and renames it over `config.toml`.
`[hid.msi_mysticlight]` stays readable as a fallback (precedence in D4) and is never written. The config loader warns once when both name the same zone.
*Alternative:* keep writing `[hid.msi_mysticlight]`. Rejected: driver-specific, and it is keyed by zone name only, so two boards could not differ.
*Alternative:* `state.toml`. Rejected: LED counts are machine configuration, not desired lighting state, and `--standalone` never touches `state.toml`.

### D3. Privilege: elevated Administrators in service scope
The service handler asks the transport for the caller's token (`ImpersonateNamedPipeClient` → `OpenThreadToken` → `CheckTokenMembership` against the Administrators SID with the token as-is, so a filtered UAC token fails) and reverts immediately. Not elevated → `permission_denied`, reason `not_elevated`, hint "Run this from an elevated terminal". In `lightsmithd run` (owner-only pipe) and `--standalone` the current user owns the data directory, so no check applies. The engine gets a `CallerPrivilege {elevated: bool}` value with each request; only this method reads it.
*Why admin-only:* `config.toml` is admin-writable by contract, and a wrong count is a persistent, machine-wide change. It also keeps the "what a user's agent does is up to them" boundary honest: an unprivileged agent cannot change it.
*Alternative:* let any interactive user resize. Rejected by the owner (admin-only in service scope).

### D4. Count precedence and driver defaults
At device open and after a resize, the engine resolves each resizable zone's count from, in order: `[zones."<id>"]`, the legacy driver section, the driver default, the controller-reported count. The result is clamped to the zone's `resizable` range.

`Device` gains nothing new; `Zone` gains `default_led_count: Option<u32>` filled by the driver (not serialized on the wire). Defaults:

| Driver | Zone(s) | Default | Why |
| --- | --- | --- | --- |
| `msi_mysticlight` (761) | `JAF`, `JARGB 1`, `JARGB 2`, `JARGB 3` | 60 | Value proven in the live smoke test. The per-LED report is a fixed 727 bytes whatever the count, so a count above the real strip costs nothing on the wire; lights beyond 60 stay dark until resized. |
| `virtual` strip | its strip zone | unchanged (current length) | Already has a length. |
| `wled` | — | not resizable | The WLED device reports its own count. |
| `lamparray` | — | not resizable | The device reports its lamps. |

The controller-reported count is last because on the 761 variant it is only what the previous program left in volatile memory (0 on the owner's board), not a fact about the strip.
*Alternative considered:* default to the maximum (240) so every light is lit. Rejected: spatial effects are laid out over the configured length, so a 30-light strip would show only the first eighth of a wave.

### D5. Applying a resize live
The handler sends a `Resize` command through the device's ordered command queue (mvp-02), so it cannot interleave with a frame. The worker calls `resize_zone`, then the engine refits desired state: a `static` source's per-LED colour list for that zone is truncated, or padded by repeating its last colour; `effect` sources recompute LED positions; `hardware_mode` and `off` are untouched. The device record changes, so `device.changed` is emitted. If the device is offline, the config is still written and the count applies at the next open (result is the same; the CLI prints a note from `warnings`).
If writing `config.toml` fails, nothing is applied and the call fails with `internal` (hint names the path): config and live state never disagree.

### D6. CLI
`lightsmith zone resize <device> <zone> <count>` and `... --default`. `<device>` is an exact id, or a selector that matches exactly one device (resolved with `devices.list`; more than one match is `invalid_params` with the ids in the hint). Human output: `JARGB 1: 60 -> 30 lights (saved)`. JSON `data` is the method result. `zone` is a new command group so later zone commands have a home; `info` keeps listing zones.

### D7. No MCP tool, no UI
Decided conservatively: a resize is rare, persistent and admin-only, and MCP sessions are normally not elevated. `list_devices` already returns per-zone `led_count`. `docs/agents.md` gains a short "wrong number of lights" recipe telling agents to give the user the command rather than attempt it.

## Risks / Trade-offs

- **Default of 60 is wrong for many builds** → documented in `supported-devices.md`; the UI's info link and the device `hint` name the command.
- **Daemon now writes `config.toml`** → only the `[zones]` tables, atomic replace, format-preserving; a parse failure of the existing file fails the call without writing.
- **Token check mistakes** would either lock admins out or let users in → unit-test the decision function with fake privilege values; one manual check from an elevated and a normal terminal against the installed service.
- **A saved scene made at another length** → refit rule D5 applies on `profiles.load` too.
