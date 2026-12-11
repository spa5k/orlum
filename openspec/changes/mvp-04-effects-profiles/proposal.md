# Proposal

## Why

After mvp-02 and mvp-03, Lightsmith can set static colors and hardware modes on real
devices, but it cannot animate anything itself, and everything is forgotten when the
daemon restarts. Phase P3 (docs/PLAN.md §15) makes Lightsmith useful day to day: a
rainbow wave runs across all devices, the lighting survives a reboot, and named
profiles can be saved and loaded. mvp-05 (agent/MCP) builds its effect and profile
tools on top of this, so it has to land first.

## What Changes

- **Effect framework** in `lightsmith-effects`: an `Effect` trait (typed parameter
  specs, parameter setting, rendering into linear f32 RGB over LED positions) and five
  built-in effects: `static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient`.
- **Effect host** in `lightsmith-engine`: implements mvp-02's `EffectProvider` hook
  and pushes frames through its `FrameSink` handles. A dedicated render thread ticks at a configurable rate (default 60 Hz)
  only while at least one device has an `Effect` source, and sleeps with no wakeups
  otherwise. Devices running the same effect with the same parameters share one
  instance, so a wave flows across them.
- **Auto-generated layout**: every device gets a 1-D or 2-D layout derived from its
  zones. Devices are laid out left to right in a stable order. There is no canvas
  editor.
- **Brightness** is not added here: mvp-02 owns the desired-state `brightness`
  (0.0–1.0), its wire field on `state.set_color/set_mode/set_effect`, and the worker
  encoding in linear light. Effect frames go through that same path, and this change
  persists brightness in `state.toml` and profiles.
- **IPC**: `state.set_effect {selector, effect_id, params?, brightness?, wait?}` and
  `effects.list → {effects:[EffectInfo]}` (wire shapes fixed by mvp-02) are
  implemented. The hello result advertises `state.effect`, `effects` and
  `profiles`. Parameter validation returns `invalid_params`, an unknown effect returns
  `not_found`, and a device without Direct mode returns `unsupported`.
- **State persistence** (this change owns it; mvp-02 keeps desired state in memory
  only and exposes a persistence hook): `state.toml` is autosaved (debounced, atomic
  temp + rename), restored at daemon start, and devices that are absent at restore keep
  their entries and get them applied on hotplug. A corrupt file is backed up, and the
  daemon starts with empty state and a warning.
- **config.toml `[effects]` section** (`fps`, `layout_order`), added to and validated
  through mvp-02's config loader. This change does not load or validate config.toml
  in general.
- **Profiles**: `profiles\<name>.toml` in the data directory holds named snapshots of
  the state structure. It adds `profiles.list/load/save/delete`, name validation,
  `profiles.save {name, overwrite, selector?} → {name, overwritten}` with
  `already_exists` (exit 9) when the name is taken and `overwrite` is false,
  `profile.changed` notifications, and the `active_profile` field of `state.get`
  (defined by mvp-02): set by `profiles.load`, cleared by any later `state.*`
  mutation.
- **Files written by the service**: under the service, `state.toml` and profiles are
  written by the LocalSystem service into `%ProgramData%\Lightsmith\`, including
  profiles saved by any interactive user over IPC. They inherit the data directory's
  ACL, which `lightsmithd install` (mvp-02) sets.
- **CLI**: `lightsmith effect list`, `lightsmith effect apply <effect> <selector>
  [--param k=v]... [--brightness B]`, `lightsmith --standalone effect run ...` (blocks
  until Ctrl+C), and `lightsmith profile list|load|save [--force]|delete`.
- **Performance budget**: < 1% CPU at 60 fps with about 500 LEDs, guarded by
  `criterion` benchmarks.

### Out of scope

- Canvas editor, manual device placement, `devices.toml` overrides, per-LED
  `local_pos`-based layouts
- Layers, blend modes, per-zone masks. In this change an effect applies to whole
  devices.
- Audio, screen-ambient, keypress-reactive and other input-driven effects. WASM
  effect plugins.
- Profile auto-switching (schedule, app launch, lock/unlock) and the undo stack
- MCP tools (mvp-05) and any UI
- On-exit device behavior and suspend/resume reapply (owned by mvp-02)
- Loading and validating config.toml in general, the data-directory layout and its
  ACLs, and service install (owned by mvp-02). This change only adds the `[effects]`
  section.
- An "active profile" indicator in `daemon.status` (only `state.get` carries it)
- Brightness storage in memory, its wire fields and worker encoding (owned by mvp-02)
- Per-device gamma curves other than the standard sRGB transfer function. RGBW
  output stays with the worker/driver work of mvp-02/mvp-03.

## Capabilities

### New Capabilities
- `effects`: the software effect framework, the built-in effects, the auto-generated
  layout, the engine's effect host and render tick, `state.set_effect` and
  `effects.list`, the `lightsmith effect` CLI commands, and the
  effect performance budget.
- `state-persistence`: `state.toml` autosave, restore and corruption handling, the
  `[effects]` config keys, named profiles (`profiles.*` IPC, `profile.changed`,
  setting and clearing `active_profile`, the `lightsmith profile` CLI commands).

### Modified Capabilities
<!-- None: the capabilities of mvp-01..03 are consumed, not changed. -->

## Impact

- **Crates:**
  - `lightsmith-effects`: trait, param specs and built-ins.
  - `lightsmith-engine`: effect host, layout, the persistence store and the profile
    store.
  - `lightsmith-proto`: request and result types for `state.set_effect`,
    `effects.list`, `profiles.*` and the `profile.changed` payload.
  - `lightsmith-client`: typed calls for those methods.
  - `lightsmith-cli`: the `effect` and `profile` commands.
  - `lightsmith-core`: the shared wire types `ParamSpec`, `ParamValue`, `EffectInfo`,
    `LinearRgb` and `LedPos` live here (config.yaml contract), defined by mvp-01. This
    change uses them as they are and defines none of them.
  - `lightsmithd`: restores at start and flushes at shutdown, in both service and
    `run` mode.
- **Dependencies** (latest majors, edition 2024): `palette` (Oklab/HSV), `toml` and
  `serde` (already in the workspace), and dev-only `insta`, `criterion` and
  `tempfile`.
- **Files** (in the data directory: `%ProgramData%\Lightsmith\` for the service,
  `%LOCALAPPDATA%\Lightsmith\` for `lightsmithd run` and standalone,
  `LIGHTSMITH_HOME` overrides both): `state.toml` and `profiles\<name>.toml`, written
  by this change, plus timestamped `state.toml.*.bak` files after corruption.
  `config.toml` is only read (admin-writable, owned by mvp-02's loader).
- **Relies on:**
  - mvp-01's core types (`DeviceInfo`, `Zone`, `ZoneShape`, `Caps`, the `Source`
    model, `ParamSpec`, `ParamValue`, `EffectInfo`, `LinearRgb`, `LedPos`, the color
    parser)
  - mvp-02's engine (in-memory desired-state store and its persistence hook,
    `EffectProvider`/`FrameSink`, worker latest-frame slot that takes linear frames
    and applies brightness, the per-device mutation result and `active_profile` field,
    selector resolution, IPC dispatch and capability advertisement, `state.changed`,
    `daemon.status` warnings, the config loader, the data-directory resolution and
    ACLs, the CLI envelope and exit codes)
  - mvp-03's real devices and hotplug (`device.added`)
