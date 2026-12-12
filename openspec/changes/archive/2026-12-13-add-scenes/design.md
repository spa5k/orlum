# Design

## Context

Profiles are named snapshots of desired lighting state (mvp-04 `state-persistence`; `openspec/config.yaml` "Desired-state model"). `profiles.list` returns `{name, modified, device_count?, valid?, error?}` (`crates/lightsmith-proto/src/types.rs` `ProfileSummary`). `state.get.active_profile` is set by `profiles.load` and cleared by any later `state.*` mutation. The design sample (`ui/windows/Lightsmith.Design/State.cs`, `Screens/ScenesScreen.cs`, `screenshots/10-scenes-*.png`) shows scenes with a name, glyph, description line and a strip of colour dots. Owner decision: docs/PLAN.md §18d #1.

## Goals / Non-Goals

**Goals:** scenes that read well to non-technical users everywhere (sidebar, tray, Scenes page, CLI); zero wire breakage; previews without loading.

**Non-Goals:** automations, non-lighting scene content, a rename of the profile concept in code or protocol.

## Decisions

### D1. A user-facing rename only
Code, crates, IPC methods, notifications, file paths and MCP tool names keep "profile". UI strings, CLI help and docs say "scene" and explain once that a scene is a profile. This keeps every existing script, agent prompt and saved file working.
*Alternative:* add `scenes.*` methods as aliases. Rejected: two names for one thing on the wire, forever.

### D2. Metadata lives in the profile file
```toml
[meta]
display_name = "Evening"
icon = "moon"
order = 20
```
All optional. `display_name`: 1–48 characters after trimming, no control characters. `icon`: one id from a fixed list (below). `order`: integer; lists sort by `order` then `name`; missing order sorts last. Keeping it in the same file means copy/backup of a profile carries its look, and `profiles.delete` needs no second cleanup.
Icon ids (the UI maps each to a Fluent glyph; unknown ids fall back to `scene`): `scene`, `power`, `work`, `moon`, `sun`, `game`, `film`, `music`, `focus`, `party`, `sleep`, `heart`.
*Alternative:* a separate `scenes.toml` index. Rejected: can drift from the files.

### D3. `profiles.set_meta`, plus optional meta on save
`profiles.set_meta {name, display_name?, icon?, order?}`: fields present are set, `null` clears, absent fields are untouched; returns the updated summary; `not_found` if the profile does not exist; `invalid_params` for a bad value. `profiles.save` accepts the same three optional fields; on overwrite, omitted fields keep their stored values (so re-saving "Work" from the UI does not lose its icon). `profile.changed` fires with action `updated`.
No elevation: metadata is as sensitive as saving a profile, which is already open to interactive users.

### D4. Previews computed by the daemon
`preview: {colors: ["#rrggbb" × 1–16], lights_on: bool}` on each list entry, computed when the list is built (cached per file mtime):
- `static` → the zone colours, sampled evenly down to 16 across all devices in the profile, in device-id order.
- `effect` → a fixed sample of the effect at t = 0 across 16 positions using the stored params (the real effect code, so the preview is honest).
- `hardware_mode` → the mode's colour params if any, else a neutral grey.
- `off` or no lit device → `colors: ["#000000"]`, `lights_on: false`.
Brightness is applied. Invalid profiles get no preview.
*Alternative:* let each client compute it. Rejected: it would need `profiles.get` plus a C# copy of every effect.

### D5. "Current scene" contract for UIs
- Current scene = `state.get.active_profile` (kept fresh via `state.changed` / `profile.changed`).
- `null` means the lighting was changed by hand or by another client since the last load. UIs show this as **Custom** and offer "Save as scene…".
- Switching = `profiles.load`. Per-device outcomes are shown only when something `failed`; `absent` devices are normal (unplugged headset) and not an error.
- Scene lists show `display_name` (fallback: `name`), the icon, and the preview dots.
This is what the sidebar switcher, tray menu and Scenes page all implement; the control itself is in `redesign-windows-ui`.

### D6. Starter scenes are opt-in
`lightsmith scene starter [--force]` and a button on an empty Scenes page create four scenes from the connected lighting devices: `lights-off` (all `off`), `work` (static soft white `#fff1dc` at 0.7), `evening` (`breathing` warm amber `#ffb05c` at 0.35), `gaming` (`rainbow-wave` at 1.0), with matching display names, icons and order 10–40. Implemented client-side in the CLI (and reused by the UI through the same sequence of `state.*` + `profiles.save` calls, then restoring the previous state) so no new daemon method is needed. Existing names are skipped unless `--force`.
*Alternative:* seed at install. Rejected: silently changing or adding user data.

### D7. Automations (later change `add-scene-automations`, sketch only)
Triggers wanted by the design: time of day, an app starting/stopping, idle. App and idle detection only exist in the user's session, and the service is LocalSystem, so the evaluator belongs in the per-user tray process (`Lightsmith.UI --tray`), which then calls `profiles.load` like any client (attribution `ui`). Rules would live in `%LOCALAPPDATA%\Lightsmith\ui\automations.json`. Known limits to settle in that change: nothing fires while the tray app is not running; "go back to the earlier scene" needs a remembered previous scene; conflicts between rules need a priority order. Until then the Scenes page shows no automation section rather than mock rows.

### D8. CLI
`lightsmith scene ...` is a clap alias group over the profile commands with scene wording in help and human output; `--json` output is byte-identical to `profile ...`. New: `scene edit <name> [--display-name S] [--icon ID] [--order N] [--clear display-name|icon|order]` → `profiles.set_meta`; `scene save` gains `--display-name/--icon/--order`. `scene list` prints display name, name, active marker and whether lights are on.

## Risks / Trade-offs

- **Two words for one thing** in docs → one glossary line everywhere it matters ("A scene is a saved profile").
- **Old daemons** ignore `[meta]` and lack `set_meta` → the UI checks the `scene_meta` hello capability and hides editing when it is absent.
- **Preview cost** for many profiles → cached by mtime; effect sampling is 16 positions once.
- **Display-name collisions** ("Work" twice) are allowed; `name` stays the unique key and UIs show it as a secondary label when display names collide.
