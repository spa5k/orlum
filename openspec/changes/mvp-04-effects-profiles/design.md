# Design

## Context

See proposal.md for the motivation. Requirements are in `specs/effects/spec.md` and
`specs/state-persistence/spec.md`. The pieces this design builds on:

- **mvp-01** provides `lightsmith-core`: `DeviceInfo`, `Zone` and `ZoneShape`
  (`Single | Linear | Matrix{w,h,map}`), `Caps` (incl. `direct`), the `Source` enum
  (serde-tagged by `kind`), `LinearRgb`, `ParamValue`, and the color input parser.
  Per config.yaml, `ParamSpec`, `ParamValue`, `EffectInfo`, `LinearRgb`, `LedPos` and
  `DeviceStatus` all live in core.
- **mvp-02** provides `lightsmith-engine` and `lightsmithd`:
  - the **in-memory** desired-state store (one `{source, brightness}` entry per device,
    brightness 0.0–1.0, plus the `active_profile` slot reported by `state.get`; entries kept for
    absent devices, applied when a device is published), a **persistence hook** to
    seed it at start and observe changes, selector resolution and IPC dispatch
  - per-device worker threads with a latest-frame slot (taking linear f32 frames),
    plus brightness in linear light, the sRGB OETF, quantization and unchanged-frame
    skipping
  - `state.changed`, and the **`EffectProvider` trait with `FrameSink` handles**: the
    engine starts and stops effects for sets of devices through the provider
  - the wire shapes of `state.set_effect`, `effects.list`, `profiles.*` and the
    per-device mutation result `{devices:[{id, outcome, code?, message?}]}` (outcomes
    `applied|deferred|skipped|absent|failed`), plus `daemon.status` warnings and hello
    capabilities
  - the config.toml loader and validation, the data-directory resolution, the Windows
    service (LocalSystem), `lightsmithd install` (which creates the data directories
    with ACLs), on-exit behavior and suspend/resume reapply
  - the CLI envelope, exit codes and `--standalone`, which runs the same request
    handler in-process (PLAN §18b.17)
- **mvp-03** provides real devices and hotplug (`device.added` / `device.removed`).

There is no code yet (greenfield). PLAN §6 and §7 describe effects, profiles and
config before the review. PLAN §18b items 6 and 16 (the Source model, linear float)
and §18c (service, `%ProgramData%` data dir, latest crate majors) take precedence
where they differ.

## Goals / Non-Goals

**Goals:**
- One render thread for all effects, with no wakeups at all when nothing animates.
- A layout that is deterministic and needs no user input, but is still good enough
  that a wave visibly travels across devices.
- Persisted files that a user can hand-edit, that never get half-written, and that
  fail safe when they're corrupt.
- One code path for "apply desired state to a device", used by IPC calls, restore,
  profile load and hotplug alike.

**Non-Goals:**
- Sub-device (zone) effect targeting, layering, and per-LED user placement.
- Exactly matching frame timing to the device refresh. Workers already pace per
  device (`min_frame_interval`).
- Multi-process access to state files. The hardware-owner mutex guarantees a single
  owner, and under the service only the service process writes them.
- General config.toml loading/validation, data-directory creation and ACLs, on-exit
  behavior, suspend/resume reapply (all mvp-02).

## Decisions

### D1. The effect host runs on a dedicated OS thread, not a tokio task

The host is one `std::thread` named `lightsmith-effects`. It owns every effect
instance and group. Its `EffectProvider` implementation (mvp-02's trait) turns the
engine's start/stop calls into commands sent through a `std::sync::mpsc` channel, and
it writes frames through the `FrameSink` handle of each device. The commands are: `UpsertMember`, `RemoveMember`, `SetFps`,
`SetLayoutOrder` and `Shutdown`.

- **Idle:** with zero animated groups it blocks in `recv()`. That's zero wakeups and
  zero CPU.
- **Active:** the loop is:
  1. Drain commands with `try_recv`.
  2. Render each animated group at time `t = deadline - group.epoch`.
  3. Slice each group's output per device and push it to the worker slots.
  4. Advance `deadline += period`. If `now > deadline`, skip forward to the next
     future multiple, because missed ticks are dropped.
  5. `thread::sleep(deadline - now)`.

  The engine pushes a no-op command so the host reacts within one tick.
- **Non-animated groups** (`static`, or `gradient` with speed 0) render inside the
  command handler when they're created, changed or re-laid-out. They never take part
  in ticks.

Alternatives considered:
- **A tokio `interval` task.** Rendering is CPU-bound and would steal time from
  runtime workers serving IPC. tokio's timer has 1 ms granularity anyway, and on
  Windows it's further limited by the system timer. `lightsmith-engine` should also
  stay usable without a runtime, for standalone mode and tests.
- **`spawn_blocking`.** That pool is meant for finite jobs, and a forever-loop
  occupies a slot with no benefit over a named thread.
- **A thread per group.** More threads and harder fps coordination, and groups are
  cheap. Rejected.

**Timer precision on Windows.** Rust's `std::thread::sleep` uses a high-resolution
waitable timer on Windows 10 1803+. A tick-jitter test (task 4.4) checks that 60 Hz
holds within the spec tolerance. If it doesn't, the fallback is an explicit
`CreateWaitableTimerExW(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)` behind a cfg'd
`Ticker` trait. We avoid `timeBeginPeriod`, because it's process-wide and costs
power.

### D2. Effect groups keyed by (effect id, normalized params)

A group is the set of devices whose `Source::Effect` has the same `effect_id` and the
same parameters after validation and normalization (defaults filled in, numbers
snapped to step, colors canonical). The key needs no persisted group id, so restore
and profile load rebuild groups for free, and "apply the same effect to another
device" extends the wave (spec: Effect groups).

When membership changes, the layout is rebuilt and the clock (`epoch`) is kept. The
group is dropped when its last member leaves, including when the member's device is
removed, since the host keeps members only for present devices.

Alternatives considered:
- **A group id per `set_effect` call.** Applying an effect in two calls would give
  two unsynchronized waves, and the id would have to be persisted.
- **One global group per effect id, ignoring params.** Two different colors of
  `static` couldn't coexist.

### D3. Color pipeline: linear f32 out, Oklab for interpolation, HSV for hue effects

- Effects write `LinearRgb { r, g, b: f32 }`, in [0, 1] and clamped by the host.
- Color parameters arrive as sRGB (the user-facing hex). They're converted to linear
  once in `set_param`, never per frame.
- `gradient` and `breathing` interpolate in **Oklab** (`palette::Oklab`), which is
  perceptually even and avoids the muddy midpoints of linear-RGB mixing. Breathing
  scales luminance in linear light.
- `spectrum-cycle` and `rainbow-wave` compute the hue in **HSV (sRGB primaries)** at
  full saturation and value, then convert it to linear. Oklch hue sweeps at constant
  chroma leave the sRGB gamut and get clipped unevenly. HSV gives the vivid "classic
  rainbow" users expect.
- **Brightness and encoding (worker, mvp-02):** `linear * brightness` (0.0–1.0), then
  the sRGB OETF, then quantization to the device format. This matches PLAN §18b.16.
  Effects never apply brightness themselves; they hand linear frames to mvp-02's
  worker, which does it for every source.

Alternatives considered:
- **Rendering in 8-bit sRGB (PLAN §6).** Rejected by review item 16, since blending
  and brightness would be wrong.
- **Interpolating in HSL or linear RGB.** Uneven perceived steps.
- **Hand-written Oklab math.** `palette` is MIT/Apache, already listed in PLAN §16,
  and well tested.

### D4. Layout auto-generation algorithm

The layout is built per group by `layout::build(&[&DeviceInfo], &layout_order) -> GroupLayout`:

1. **Order.**
   1. Devices whose id appears in `effects.layout_order`, in that order.
   2. The rest by ascending device id.

   This is independent of arrival order.
2. **Device cell.** Device k of N occupies x ∈ [k·(1+g), k·(1+g)+1] with gap
   g = 0.1. Afterwards, all x values are divided by N + (N−1)·g, so the group spans
   [0, 1].
3. **Zone bands.** A device's zones are stacked top to bottom in their declared
   order. Each zone gets a band height proportional to its row count (Matrix: `h`;
   Linear and Single: 1). The device's y range is [0, 1].
4. **LED positions within a zone.**
   - Linear zone of n LEDs: `x = (i + 0.5)/n`, `y = band center`.
   - Matrix zone: for each mapped cell (c, r) → LED index,
     `x = (c + 0.5)/w`, `y = band_top + (r + 0.5)/h · band_height`.
   - Single zone: `(0.5, band center)`.
5. **Output.** A flat `Vec<LedPos>` in device order, then zone order, then LED order,
   plus `ranges: Vec<(DeviceId, Range<usize>)>`. The host renders into one buffer
   and slices it per device with no copy before handing off.

Equal-width cells mean a 1-LED mouse gets as much of the wave as a keyboard. That's
predictable, and it is what "left to right" suggests.

Alternatives considered:
- **Width proportional to LED count.** Small devices would get only a sliver of the
  hue range.
- **Using the driver's `Led.local_pos`.** Drivers fill it inconsistently today. It
  can be adopted later by the canvas-editor change without a spec change.
- **Order by device kind.** Arbitrary, and `layout_order` covers the need.

### D5. Effect, parameter and wire types

- **Wire-visible data types** live in `lightsmith-core` (shared contract), so
  `lightsmith-proto` doesn't depend on effect implementations. That means
  `ParamSpec`, `ParamKind`, `ParamValue`, `EffectInfo` (`id`, `name`, `description`,
  `animated`, `params`), `LinearRgb` and `LedPos`. All of them are defined by mvp-01
  (`ParamValue` has the variants `Bool`, `Number`, `Color`, `ColorList` and `Enum`);
  this change uses them unchanged.
- **`lightsmith-effects`** owns the `Effect` trait:

  ```rust
  fn info(&self) -> &EffectInfo
  fn set_param(&mut self, key: &str, v: ParamValue) -> Result<(), ParamError>
  fn is_animated(&self) -> bool
  fn render(&mut self, t: Duration, leds: &[LedPos], out: &mut [LinearRgb])
  ```

  It also owns a `Registry` (id → constructor) and
  `validate(&EffectInfo, raw params) -> Result<NormalizedParams, ParamError>`.
- **Validation is separate from `set_param`,** so IPC can validate before mutating
  anything. That gives the spec's all-or-nothing behavior for `set_effect` and
  profile load.
- **`ParamValue` is untagged in JSON and TOML:** a color is `"#rrggbb"`, a color list
  is an array of those, plus number, string (`Enum`) and bool. The type is recovered
  from the spec on input. String inputs (`Enum` values) for color/number/bool params
  are coerced by the engine, so the CLI's `--param k=v` passes strings verbatim and needs no
  `effects.list` round trip.
- **Effect ids are kebab-case,** and parameter keys are snake_case with units in the
  name (`period_s`).

Alternatives considered:
- **All types in `lightsmith-effects`.** That would force `proto` and `client` to
  depend on effect code.
- **A tagged `ParamValue` (`{"type":"color","value":...}`).** Noisier for humans
  hand-editing TOML.

### D6. Built-in parameter sets

| id | params (default) |
|---|---|
| `static` | `color` (#ffffff) |
| `breathing` | `color` (#ffffff), `period_s` 0.5–30 step 0.1 (4), `min_level` 0–1 step 0.01 (0) |
| `spectrum-cycle` | `period_s` 1–120 step 0.5 (10) |
| `rainbow-wave` | `period_s` 0.5–60 step 0.1 (5), `wavelength` 0.1–4 step 0.05 (1.0), `direction` left/right/up/down (right) |
| `gradient` | `colors` color_list 2–8 (#ff0000, #0000ff), `direction` horizontal/vertical (horizontal), `speed` 0–2 step 0.05 cycles/s (0) |

### D7. Persistence store: one writer thread, debounce plus a max-delay, temp + rename

`lightsmith-engine::persist::StateStore` is a thread that plugs into mvp-02's
desired-state persistence hook. At start it seeds the in-memory store from
`state.toml`. Afterwards it receives "dirty" notifications with a snapshot taken under
the store's lock. mvp-02 stays free of any file format.

- **Timing:** it writes when the debounce (1 s) has elapsed since the last
  notification, or 10 s since the first unsaved one. On `Shutdown` (called from
  mvp-02's shutdown sequence) it writes immediately and joins. The debounce is a
  constructor argument so tests can shorten it, but it is not a config.toml key: the
  `[persistence]` section was dropped, because config.yaml gives this change only
  `[effects]`.
- **Writes:**
  1. Serialize to TOML.
  2. Write `state.toml.tmp` and call `sync_all`.
  3. `std::fs::rename` onto `state.toml`. On Windows that's `MoveFileExW` with
     `MOVEFILE_REPLACE_EXISTING`, which is atomic on NTFS for same-volume renames.

  The same `atomic_write(path, bytes)` helper is used for profiles.
- **Shared by** lightsmithd only, in both service and `run` mode. In standalone mode
  the store isn't constructed
  (spec: Standalone mode does not touch state.toml), so a quick
  `--standalone color` never clobbers the daemon's saved scene.

Alternatives considered:
- **Writing synchronously on every change.** It blocks IPC and wears the disk during
  slider drags.
- **A tokio task.** Fine too, but the engine must work without a runtime (D1
  rationale).
- **Persistence inside mvp-02's engine** (the earlier split). config.yaml now assigns
  state.toml to this change, and keeping the format next to the profile format avoids
  two TOML schemas for the same structure.
- **SQLite or a binary format.** Not hand-editable, and overkill.

### D8. TOML schema versioning

`state.toml` and every profile start with `schema = <u32>`, currently 1. config.toml
is not covered here: its loader and any versioning belong to mvp-02.

- **Loading** is two-phase: parse into `toml::Value`, read `schema`, then run the
  migration chain `migrate_v1_to_v2`, and so on (empty for now). After that,
  deserialize into the typed struct.
- **A missing `schema` field is an error**, not "assume 1", so a random TOML file
  dropped in by mistake isn't misread.
- **A newer schema** returns `unsupported` for profiles. For state.toml it counts as
  corrupt and is backed up, never overwritten in place.
- **Writers** always emit the current schema.

Alternatives considered:
- **A version per section.** More granular but more complex. Sections are small.
- **A semver string.** Not needed for an integer sequence.
- **No version at all, relying on serde defaults.** It can't distinguish "old file"
  from "corrupt file", and it can't migrate renamed fields.

State file shape (`source` uses core's `kind`-tagged `Source` serde, so the file and
the type cannot drift):

```toml
schema = 1
[devices."hid:1532:0084:abc123"]
brightness = 0.8
source = { kind = "effect", effect_id = "rainbow-wave", params = { period_s = 5.0, wavelength = 1.0, direction = "right" } }
[devices."hid:046d:c339:def456"]
brightness = 1.0
source = { kind = "static", colors = ["#ff0080"] }   # one entry = uniform color
```

Profile files use the same shape (`schema` plus `[devices.*]`) plus an optional
`description`, so a profile is literally a snapshot of the state structure.

### D9. One apply path for set_effect, restore, profile load and hotplug

All four go through mvp-02's desired-state store, which already applies an entry when
its device is published:

1. Store the state as desired (`Source` plus `brightness`, the mvp-02 entry).
2. If the device is present, check its capabilities (Direct mode needed for `Effect`)
   and drive it: the worker command for Off/Static/HardwareMode, or the effect
   provider's start for Effect (which becomes the host's `UpsertMember`).
3. If it isn't present, the entry waits in the store, and mvp-02's publish path
   applies it on `device.added`. In results it is reported with outcome `absent`.

**Restore** is just seeding the map through the persistence hook before devices are
published. Devices pick up their entries as they appear (PLAN §18b.11).

**Profile load and set_effect** both validate everything first, then apply all of
it. That gives the all-or-nothing guarantee for validation errors, while per-device
capability mismatches show up as outcome `skipped` with a `code`. `absent`,
`deferred`, `skipped` and `failed` are the contract outcomes that mvp-02 defines; the
CLI exit code follows the contract rule (0 if any device is `applied` or `deferred`).

**Active profile.** A successful `profiles.load` sets the store's `active_profile` to
the profile name (reported by `state.get`). Any later successful `state.*` mutation
clears it, as does deleting that profile. Saving does not set it. It is not persisted
in `state.toml`, so it is absent after a restart.

Alternatives considered:
- **Separate per-outcome device-id arrays in the result** (the earlier draft). That
  contradicts the contract's per-device result `{devices:[{id, outcome, code?,
  message?}]}`.
- **Persisting `active_profile`.** It would claim a profile is active after a restart
  that may have restored a later, different state. Rejected.

### D10. Error code choices

| Situation | Code |
|---|---|
| Unknown effect id | `not_found` (it's an id lookup, exit 3) |
| Profile exists and `overwrite` is false | `already_exists` (exit 9), hint `use --force or overwrite:true` (shared contract) |
| Corrupt profile content | `invalid_params` (the named resource can't be used as given). The message carries the profile name and the TOML error position, not the full `%ProgramData%` path. |
| Newer-schema profile | `unsupported` |
| `zone:` selector in `set_effect` | `unsupported` (a feature limit, not a malformed request) |
| `profile save` with `--standalone` | `usage` (exit 2): standalone has no persisted state to snapshot |
| Invalid `[effects]` value | `config_invalid` warning in `daemon.status` and the default used, by mvp-02's lenient config loader |

### D11. Warnings surfaced through `daemon.status`

`daemon.status` carries a `warnings: [{code, message}]` list (shared contract, defined
by mvp-02). This change adds the codes `state_restore_failed`, `state_entry_skipped`
and `state_save_failed`. They're also logged via `tracing`. Config problems are
reported by mvp-02's loader, so the earlier `config_invalid` and
`config_unknown_key` codes are dropped here.

### D12. Data directory, service writes and ACLs

The data directory is resolved by mvp-02 (service: `%ProgramData%\Lightsmith\`;
`run` and standalone: `%LOCALAPPDATA%\Lightsmith\`; `LIGHTSMITH_HOME` overrides
both) and handed to the `StateStore` and `ProfileStore` at construction.

- **Who writes.** Under the service, every `state.toml` and profile write happens in
  the LocalSystem service process, including profiles that a standard interactive
  user saves over IPC. Users never need write access to the data directory.
- **ACLs.** `lightsmithd install` (mvp-02) creates the directories with their ACLs.
  This change creates files and the `profiles\` subdirectory with default
  inheritance and never sets explicit security descriptors. The temp file is created
  in the target's directory, so after the rename the target carries the inherited
  ACL.
- **Path safety.** Because SYSTEM writes on behalf of users, the profile path is built
  only from a validated name (`[a-z0-9][a-z0-9_-]{0,63}`, no reserved names) joined
  to the profiles directory. Nothing else from a request reaches a path.
- **Standalone** uses `%LOCALAPPDATA%\Lightsmith\profiles\`, so it does not see
  profiles saved through the service unless `LIGHTSMITH_HOME` points both at one
  directory. This is accepted for the MVP: standalone is a development and
  recovery tool.

Alternatives considered:
- **Per-user profile directories** under the service. More isolation, but profiles
  describe machine-wide hardware, and the tray app (post-MVP) expects one shared set.
- **Explicit per-file ACLs.** Duplicates the install step and risks drifting from it.

## Risks / Trade-offs

- **[Risk]** Windows timer jitter makes 60 Hz uneven.
  → Tick-jitter test (task 4.4), and a high-resolution waitable timer fallback (D1).
- **[Risk]** The 1% CPU target is environment-dependent and flaky in CI.
  → The criterion per-frame budget is the hard gate. The process-CPU test is
  `#[ignore]` and run manually or in a nightly job.
- **[Trade-off]** state.toml keeps entries for every device ever seen.
  → Entries are small. Pruning (a `lightsmith state forget <id>`) can come later.
- **[Trade-off]** Profile load leaves unlisted devices unchanged, rather than turning
  them off. A partial profile can't express "everything else off".
  → Save a full profile (no selector) to capture everything.
- **[Risk]** Equal-width layout cells look odd with very unequal devices.
  → `layout_order` lets users reorder. The canvas editor (post-MVP) replaces this.
- **[Risk]** An unknown effect id in state.toml after a downgrade loses that entry.
  → The original file is backed up before the first overwrite (spec: Corrupt state
  file handling).
- **[Risk]** Overlap with mvp-02 on the persistence hook or `daemon.status` warnings.
  → mvp-02 owns the hook, brightness and the warnings list; tasks 7.2 and 7.6 only
  plug into them.
- **[Risk]** Any interactive user can fill `%ProgramData%` through repeated
  `profiles.save` calls, since the service writes on their behalf.
  → Accepted: agent and client policy is advisory (config.yaml), profile files are
  small, and every local user already controls the lighting. A profile-count cap can
  be added later without a wire change.

## Migration Plan

This is greenfield: there are no existing files to migrate. The schema 1 files are
created on first save in the data directory. Rollback means stopping the service and
deleting `state.toml` (as an administrator under `%ProgramData%\Lightsmith\`),
after which the daemon starts with empty state.

## Open Questions

- Should `effects.layout_order` become part of `devices.toml` once that file exists
  (canvas-editor change)? This doesn't affect the MVP specs.
