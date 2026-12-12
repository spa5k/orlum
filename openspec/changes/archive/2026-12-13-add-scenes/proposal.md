# Proposal

## Why

The approved UI design calls saved setups **scenes** ("Work", "Evening", "Gaming") and lets people switch them in one click. Under the hood these are the profiles that already exist (`profiles.*`, `profiles\<name>.toml`). The owner decided (docs/PLAN.md §18d #1) that scenes leave the Home page and are switched from a compact control at the bottom of the sidebar. For that control, the tray menu and the Scenes page to look right, a scene needs three things a profile does not have today: a human-readable name (profile names are limited to `a-z 0-9 - _`), an icon and order, and a small colour preview that can be drawn without loading the scene.

## What Changes

- **"Scene" becomes the user-facing word for a profile**, in the UI, CLI help and docs. **Nothing is renamed on the wire:** `profiles.list/load/save/delete`, `profile.changed`, `active_profile`, the `profiles\` folder and the MCP tools `load_profile`/`save_profile` stay exactly as they are.
- **Scene metadata:** optional `[meta]` table in the profile file (`display_name`, `icon`, `order`), a new method `profiles.set_meta {name, display_name?, icon?, order?}`, and the same optional fields on `profiles.save`.
- **Scene previews:** each entry of `profiles.list` gains `preview: {colors, lights_on}`, 1–16 representative colours computed by the daemon from the saved sources.
- **`profile.changed`** is also emitted when metadata changes (action `updated`).
- **CLI alias:** `lightsmith scene list|load|save|delete|edit`, identical JSON to `lightsmith profile ...`; `profile` stays and is not deprecated.
- **MCP:** tool names are unchanged; descriptions say "scene (profile)", and `load_profile`'s `not_found` hint lists display names next to names.
- **Sidebar scene switcher behaviour** is defined here as a data contract (what "current scene" means, what "Custom" means); the control itself is built in `redesign-windows-ui`.
- **Starter scenes:** an explicit, user-triggered way to create "Lights off", "Work", "Evening" and "Gaming" from the current devices. Nothing is created silently.

### Out of scope

- **Automations** (time of day, app launch, idle). Sketched in design D7 as the later change `add-scene-automations`; no requirement here, and the redesigned Scenes page hides that section until then.
- Scenes that carry non-lighting settings (fan presets, DPI). A scene is a snapshot of lighting desired state, as today; adding properties to scenes is revisited after `add-device-capabilities`.
- Renaming a profile's file name (`name`). Only `display_name` changes; rename = save under a new name + delete.
- Per-device or partial scene load, scene folders, import/export, cloud sync.
- Any change to the profile file's existing device/source sections.

## Capabilities

### New Capabilities
- `scenes`: scene vocabulary, metadata, previews, the `scene` CLI alias, starter scenes, and the "current scene" contract UIs rely on.

### Modified Capabilities
<!-- None. state-persistence (mvp-04) is extended with optional fields through the new scenes capability; nothing it requires changes. -->

## Impact

- **`lightsmith-proto`:** optional fields on `ProfileSummary` and `ProfilesSaveParams`; `profiles.set_meta` types; `scene_meta` hello capability; `ProfileAction::Updated`.
- **`lightsmith-engine`:** `[meta]` read/write in the profile store, preview computation, the new handler.
- **`lightsmith-cli`:** `scene` alias group, `scene edit`, display names in human output.
- **`lightsmith-mcp`:** description and hint text only.
- **Docs:** `docs/cli.md`, `docs/protocol.md`, `docs/agents.md` (scene = profile).
- **Compatibility:** old clients ignore the new fields; old profile files without `[meta]` load unchanged; a profile written by the new daemon still loads in an old one (unknown table ignored — to be confirmed by task 1.1).
- **Dependencies:** none. `redesign-windows-ui` depends on this change.
