# Design

## Context

The repository holds only `docs/PLAN.md` and `openspec/`. No Rust code exists yet. The shared contracts (crate names, error codes, the id format, device status, the core wire types, selectors, color input, the Source model, paths and licensing) are fixed in `openspec/config.yaml`. This change turns them into types and traits. PLAN §4 and §5 sketch the model and driver traits. §18b items 6, 7, 8 and 16 change them: desired-state `Source`, `keepalive_interval`, the stable id scheme, and linear-float rendering with RGBW output. §18c then overrides §18b: the project is GPL-3.0-or-later, the daemon is a LocalSystem service with data in `%ProgramData%`, and the toolchain and crates track the latest stable releases. The four sibling changes are written in parallel and depend on the names chosen here. Everything that crosses a change boundary is therefore specified in `specs/device-model`.

## Goals / Non-Goals

**Goals:**
- Downstream changes add behavior without changing a `lightsmith-core` type signature.
- Every pure function (color, id, selector, zone, source validation) is unit-tested with no I/O.
- The `virtual` driver is good enough that mvp-02's engine and CLI integration tests need no other test double.
- CI is green on the first commit, and its gates match the commands in `AGENTS.md`.

**Non-Goals:**
- Loading the whole `config.toml`. This change only defines the `[virtual]` table type, which mvp-02 embeds.
- Selector *resolution*, worker threads, pacing enforcement and keepalive scheduling (all mvp-02).
- Any `lightsmith-proto` message types. The crate is an empty stub here.
- A stable public crates.io API. The crates are `publish = false` for the MVP.

## Decisions

### D1. Color representation: sRGB `u8` at the edges, linear `f32` inside, quantize in the worker

- `Rgb { r, g, b: u8 }` is sRGB-encoded. User input, serde, IPC, `state.toml` and static colors all use it.
- `LinearRgb { r, g, b: f32 }` is what effects render (mvp-04). It serializes as a plain `{r, g, b}` float table, because it is a wire type but never user input.
- Conversion uses the exact sRGB piecewise EOTF/OETF. Decoding uses a 256-entry `const` lookup table. Encoding computes the curve and rounds to nearest. This makes the lossless round trip in the spec testable for all 256 values.
- `Rgbw` and `OutputFormat { Rgb, Rgbw }` live in core. `Device::write_frame` takes a `Frame<'_>` enum (`Rgb(&[Rgb]) | Rgbw(&[Rgbw])`), so the format is checked at the trait boundary.

Alternatives considered:
- *Only `u8` RGB, as in PLAN §4.* Blending and fading in gamma space looks wrong (muddy midpoints), and §18b.16 rejects it.
- *Store `palette::Srgb`/`LinSrgb` in the public types.* It ties the shared contract to a third-party crate's serde shape and version. `palette` can still be used inside `lightsmith-effects` and converted at the boundary.
- *Linear `f32` everywhere, including static colors.* Floats round-trip badly through TOML and JSON (`0.21586050011389923`), and they invite precision diffs in `state.toml`.
- *Driver-chosen generic pixel type.* It breaks object safety (see D3).

RGBW white extraction is the simple `w = min(r,g,b)` in linear space. Per-device white-point calibration can come later as a Caps field without breaking the API.

### D2. Color parsing: a hand-written front end, with `csscolorparser` for functional and named forms

`parse_color` trims the input and lowercases it for matching. It then dispatches in this order:
1. `off`
2. `<digits>k` (Kelvin)
3. `#` hex
4. bare 6-hex
5. `rgb(`/`rgba(`/`hsl(`/`hsla(`
6. named

Steps 5 and 6 delegate to `csscolorparser` (MIT/Apache-2.0). Then any alpha ≠ 1.0 is rejected, and any other function prefix is rejected *before* delegation, so `hwb()`, `lab()` and so on never slip through. Kelvin uses the Tanner Helland blackbody approximation, which is cheap, well known and monotonic. It is clamped to 1000–40000 K and tested by property (r ≥ g ≥ b below 6600 K), not exact values. Exact values would make the algorithm a contract.

Decision on `off`: it parses to `#000000`, so parsing stays a pure value function. Turning a device off as a *state* is `Source::Off` and `state.off`, which mvp-02 owns. `lightsmith color all off` may map to either, but both darken the LEDs.

Alternatives considered:
- *Fully hand-written CSS parser.* About 150 named colors and two functional syntaxes is error-prone busywork.
- *`csscolorparser` alone.* It accepts many forms outside the contract (hwb, lab, lch, oklab, `transparent`). Agents would come to depend on undocumented inputs.
- *Bare 3-digit hex.* Rejected by the contract. It is also ambiguous against future short names.

### D3. Drivers are trait objects (`Box<dyn Device>`), not generics

`Device: Send` is object-safe:
- no generic methods
- `Frame<'_>` is a concrete enum
- defaults for `resize_zone` and `save_to_flash` return `unsupported`

The engine stores a heterogeneous set of devices, each moved into its own worker thread (PLAN §5). A vtable call per frame (≤ 60 Hz per device) costs nothing measurable.

Alternatives considered:
- *A generic `Worker<D: Device>`.* Each driver monomorphizes the whole worker, and the registry still needs type erasure.
- *An enum of all drivers.* Every driver addition edits a central enum, which conflicts with feature-gated buses.
- *Async trait methods.* hidapi and SMBus I/O are blocking. A dedicated thread per device is simpler and isolates slow devices.

`Detector: Sync` and `Bus: Send + Sync` are also used as `&'static dyn` (see D4).

### D4. Detector registration: explicit static tables per bus, plus a pure `detect` function

Each bus module exposes `pub static DETECTORS: &[&dyn Detector]` (PLAN §5). `Bus::detectors()` returns that table, and `lightsmith_drivers::buses(&DriversConfig)` returns the enabled buses, each behind its cargo feature (`virtual` now, `hid`/`net` in mvp-03). `detect(&[&dyn Bus]) -> DetectReport { devices, failures }` gives each candidate to the first detector whose `matches` returns true. That is the order of precedence. It catches errors per candidate and per bus. The function is pure apart from calling the traits, so mvp-02's engine and its tests share it.

`Candidate` is a `#[non_exhaustive]` enum. This change has `Candidate::Virtual(VirtualCandidate)`, and mvp-03 adds `Hid(..)`/`Net(..)` variants behind features (there is no `Usb` variant in the MVP; raw USB through `nusb` is post-MVP). Detectors match on their own variant only.

Alternatives considered:
- *`inventory`/`linkme` distributed slices.* Linker-dependent, not greppable, order not deterministic. PLAN §5 rejects it.
- *A runtime `register()` call in `main`.* Easy to forget, and it needs global mutable state.
- *A `Candidate` struct with optional fields for every bus.* It grows into a bag of `Option`s that detectors must defensively check.

### D5. Device id stability: the format is enforced by a type, the discriminator is derived by a pinned hash

`DeviceId` is a newtype with private fields (`bus`, `vid`, `pid`, `disc`, `ordinal`). It can only be built through a validating constructor or `FromStr`, so a malformed id cannot exist in memory. `Display` produces the canonical form, and serde goes through the string.
- The reserved bus names (`all`, `kind`, `name`, `zone`) keep the selector grammar unambiguous.
- `/` and `,` are excluded from discriminators for the same reason.
- `discriminator_from(bytes)` uses the serial verbatim when it already matches `[A-Za-z0-9._-]{1,64}`. Otherwise it uses FNV-1a 64 over the raw bytes, shown as the first 12 hex characters.
- FNV is implemented inline: about 10 lines, no dependency, and pinned by golden tests. `std`'s `DefaultHasher` is explicitly not used because its output may change between Rust releases. The same function is exposed as `stable_hash_hex(bytes)` so every driver hashes identically: HID container IDs and port chains (mvp-03) go through `discriminator_from`, and manually configured network devices use `h` + `stable_hash_hex(host)`.
- 48 bits is ample for the handful of devices on one machine.
- The `#n` ordinal starts at 2: the first sibling has no suffix. Ids for the common single-device case are then unaffected when a second identical device is plugged in later.
- Network ids need no special case: `net:0000:0000:a8032a112233` (MAC) and `net:0000:0000:h3f9a0c11d2e4` (hashed host) both fit the general grammar. A spec scenario pins that.

Alternatives considered:
- *A `String` with ad-hoc validation.* Every consumer would re-validate.
- *SHA-256 truncated.* It adds a dependency for no benefit, because collisions are not adversarial. Using it in one driver and FNV in another would also give two hash schemes for the same purpose.
- *Ordinal starting at `#1` for all siblings.* Plugging in a second keyboard would rename the first, breaking `state.toml` and profiles.
- *Lowercasing serials.* Serials are opaque, and case can matter.

Virtual ids use synthetic serials (`strip0`, `kbd0`, `dimm0`..`dimm3`, `mouse0`). They exercise the "serial present" path and stay readable in test assertions.

### D6. Zone geometry in LED-pitch units, validated at construction

`Zone` fields are private. `Zone::single`, `Zone::linear(name, n, resizable)` and `Zone::matrix(name, w, h, map, led_names)` validate the invariants in the spec and generate the LED positions. Generated positions are in LED-pitch units (not normalized 0..1), so a 104-key keyboard and a 60-LED strip keep their real aspect ratio if a later canvas places them with a per-device scale. `resize` exists only on resizable linear zones and regenerates positions. Matrix zones are never resizable, because ARGB headers are linear.

`Zone::linear_at(name, leds: Vec<(String, LedPos)>)` takes driver-supplied positions verbatim (finite values only) and is never resizable. mvp-03's LampArray driver needs it: lamps report arbitrary positions, which it normalizes to 0..1. `Led { name, local_pos: LedPos }` uses the same `LedPos { x, y: f32 }` type that mvp-04's layout outputs, so there is one position type on the wire.

Alternatives considered:
- *Normalized positions.* They lose aspect, and every matrix needs a correction factor.
- *Public fields.* Downstream code could build invalid matrices that later panic in the effect slicer.

### D7. Modes: `ModeInfo` + `ModeParams` (schema) and `ModeSettings` (values); Source stores the mode *name*

`ModeParams`:
- `speed: Option<RangeInclusive<u32>>`
- `brightness: Option<RangeInclusive<u32>>`
- `colors: RangeInclusive<u8>`
- `directions: Vec<Direction>`

`ModeSettings`:
- `speed: Option<u32>`
- `brightness: Option<u32>`
- `colors: Vec<Rgb>`
- `direction: Option<Direction>`

`ModeParams::validate(&ModeSettings)` produces the spec's errors. `Device::set_mode` takes an index (cheap, unambiguous at runtime). `Source::HardwareMode` persists the mode **name**, because indices can shift between driver versions, and `state.toml` and profiles must survive upgrades.

### D8. `Source` and the effect wire types live in core

`Source` uses `#[serde(tag = "kind", rename_all = "snake_case")]`, which gives TOML-friendly tables. The variants and field names are the config contract's: `Off`, `Static { colors: Vec<Rgb> }`, `HardwareMode { mode_name: String, params: ModeSettings }`, `Effect { effect_id: String, params: BTreeMap<String, ParamValue> }` and `External`. `BTreeMap` gives deterministic output order in saved files. `External` exists for forward compatibility but fails validation with `unsupported`.

config.yaml puts `ParamSpec`, `ParamValue`, `EffectInfo`, `LinearRgb` and `LedPos` in core, because `lightsmith-proto` must not depend on effect implementations. This change defines all of them, with the shapes mvp-04's design D5 expects:
- `ParamValue` is `#[non_exhaustive] { Bool(bool), Number(f64), Color(Rgb), ColorList(Vec<Rgb>), Enum(String) }` with untagged serde (the config contract's five variants). Deserializing is deterministic without a spec: a `#rrggbb` string is a color, any other string is an enum value, an array is a color list (every element must pass `parse_color`). That makes `Source` round-trip exactly through `state.toml`, because colors are always written as `#rrggbb`. A string that should be a color (`"warm white"`) or a number (`"3"`) arrives as `Enum` and is coerced by mvp-04's `validate`, which knows the spec.
- `ParamSpec { key, label, description: Option, default: ParamValue, kind: ParamKind }`, with `kind` flattened and `ParamKind` tagged `#[serde(tag = "type", rename_all = "snake_case")]`: `Color`, `ColorList { min_len, max_len }`, `Number { min, max, step, unit: Option<String> }`, `Enum { options }`, `Bool`. `ParamSpec::check()` validates the spec itself (bounds, step, options, default), so a bad built-in spec fails a unit test rather than a client.
- `EffectInfo { id, name, description, animated, params: Vec<ParamSpec> }` is the `effects.list` element.

Checking a supplied value against a spec stays in `lightsmith-effects` (mvp-04), because it includes coercion and step snapping that are effect-engine policy.

Alternatives considered:
- *The engine owns `Source`.* The CLI, client and MCP crates would then depend on the engine just for a data type.
- *`Int(i64)` and `Float(f64)` variants.* Every number parameter is a float range with a step, and TOML would turn `4` and `4.0` into different variants. One `Number(f64)` avoids that.
- *A tagged `ParamValue` (`{"type":"color","value":..}`).* Unambiguous, but noisy in hand-edited TOML. mvp-04 rejected it for the same reason.
- *Leaving the wire types to mvp-04.* mvp-02's `effects.list` and `Source` need them first, and two changes would define them in parallel.

### D9. One error type with a code enum, not per-crate error enums

```rust
pub struct Error { code: ErrorCode, message: String, hint: Option<String>, reason: Option<String>, source: Option<Box<dyn std::error::Error + Send + Sync>> }
```

It uses `thiserror` for `Display`/`source`, and constructors like `Error::invalid_params(msg).with_hint(h)` and `.with_reason("untrusted_server")`. `reason` carries the contract's optional `data.reason`, so IPC (mvp-02) maps it without a second error type. `ErrorCode` has the eleven contract codes, including `AlreadyExists` (exit 9, for example saving over an existing profile without `overwrite`) and `RateLimited` (exit 10, the MCP limiter in mvp-05). `ErrorCode::as_str()`, `FromStr` (unknown → `Internal`) and `exit_code()` implement the contract table. Every crate returns `lightsmith_core::Result<T>`. Binaries may use `anyhow` only at the outermost layer, and they map to `internal`.

Alternatives considered:
- *A `thiserror` enum per crate, mapped at the edge.* The mapping is duplicated in the CLI, IPC and MCP, and codes drift.
- *`anyhow` everywhere.* The code is lost.
- *Per-consumer error types (`ProtoError`, an MCP error type).* Acceptable as thin wire envelopes, but each must convert losslessly from and to `lightsmith_core::Error` rather than define its own code list.

### D10. Selector grammar: a hand-written single-pass parser producing `Vec<Selector>`

`Selector { All, Kind(DeviceKind), Name(NameGlob), Device(DeviceId), Zone(DeviceId, String) }`. The scanner splits on commas outside quotes, then matches the reserved prefixes, then tries `DeviceId`. Each error carries the 1-based element index and the character offset. `NameGlob` compiles `*`/`?` into a small backtracking matcher over Unicode-lowercased chars (no regex dependency). Formatting quotes a value only when it contains `,`, `"`, `\` or leading/trailing whitespace, so round trips are exact. Resolution against a device list is deliberately absent: mvp-02 resolves the union and returns `not_found` when it matches nothing. `NameGlob::matches` is exposed so mvp-02 does not reimplement glob matching.

Alternatives considered:
- *A parser combinator crate (`nom`/`winnow`).* Overkill for five productions, and its error messages are worse for agents.
- *Regex globs.* An extra dependency and escaping pitfalls.

### D11. Virtual driver module is `virt`; the bus name is `"virtual"`

`virtual` is a reserved Rust keyword, so the module is `lightsmith_drivers::virt` (not `r#virtual`), behind cargo feature `virtual` (feature names may be keywords). `VirtualConfig` derives `Deserialize` with `deny_unknown_fields`, and has `validate()` for the cross-field rules. mvp-02 embeds it as the `virtual` field of its config struct. Recording uses `Arc<Mutex<VecDeque<RecordedEvent>>>` per device, held in a process-global `OnceLock<Mutex<HashMap<DeviceId, Recording>>>` registry. `virt::recording(&DeviceId)` lets tests reach a device that has moved into an engine worker. The ring is capped at 4096 events. Fault injection is a `VirtualFault` enum on the config entry (`OpenFails`, `WriteFails`, `WriteFailsAfter(n)`, `WriteFailsNext(n)`). Its write counters live in the same per-id registry entry, so an engine's close-and-reopen cycle does not reset them; that is what makes "fail the next 2 writes, then recover" testable. `open_delay_ms` and `write_latency_ms` are plain `thread::sleep`s, and `direct = false` builds the device without the direct cap or `Direct` mode. Together these cover the test doubles mvp-02's design asks for (open delay, open failure, write latency, transient failures, no Direct mode, keepalive). The keyboard's 104-key matrix comes from a fixed 6×22 ANSI layout table in the module.

Alternatives considered:
- *Returning the recorder from `open()`.* The `Detector::open` signature is shared by all drivers and can't carry test-only handles.
- *Writing frames to a file.* Slow, and leaves debris in tests.
- *Virtual enabled by default.* Real users would see 7 fake devices. mvp-02 tests and `AGENTS.md` dev instructions set `enabled = true` explicitly.

### D12. Paths and logging live in `lightsmith-core` behind small modules

`paths::Paths::resolve(Scope)` takes `Scope::Service` or `Scope::User`. It reads `LIGHTSMITH_HOME` first for either scope. Otherwise, on Windows (`cfg(windows)`), the service scope uses `%ProgramData%\Lightsmith` and the user scope `%LOCALAPPDATA%\Lightsmith` (§18c). Elsewhere it falls back to `directories::ProjectDirs` for the user scope and a fixed system path for the service scope, which keeps Linux and macOS open without designing them. The caller picks the scope: the service entry point of `lightsmithd` uses `Service`, while `lightsmithd run` and `lightsmith --standalone` use `User` (mvp-02). The library only creates directories; the service-root ACLs are set by `lightsmithd install` (mvp-02).

Alternative considered: *detecting the scope automatically (for example "running as LocalSystem → service").* It hides a decision that the binaries already know, and it would make `LIGHTSMITH_HOME`-free tests depend on the test runner's account. The `logging` module is behind the core feature `logging` (so drivers don't pull in tracing-subscriber). It offers `init(LogOptions { app: &'static str, console: bool, file: bool })`, built on `tracing-subscriber` `EnvFilter` with `LIGHTSMITH_LOG` and a `tracing-appender` daily roller with `max_log_files(7)`. The console layer writes to `std::io::stderr` only. A test captures stdout to prove the "never stdout" rule. Library crates only emit `tracing` events; only binaries call `init`.

### D13. CI layout: one workflow, two jobs; the portable crate list is one env var

`.github/workflows/ci.yml` has these jobs:
- `windows` (fmt → clippy → test → deny → spdx)
- `portable` on ubuntu, running `cargo build`/`test` with `-p` for each entry in `PORTABLE_CRATES`, and `lightsmith-drivers` with `--no-default-features --features virtual`

It uses `Swatinem/rust-cache` and `EmbarkStudios/cargo-deny-action`. The SPDX check is `tools/check-spdx.ps1`. PowerShell 7 exists on both runner images, and it is the dev shell on Windows. macOS is dropped from the MVP matrix (PLAN §14 listed it, and config.yaml puts macOS out of MVP).

Alternative considered: *an `xtask` crate for the header check.* It would add a workspace member outside the contract crate list.

### D14. GPL-3.0-or-later and the license policy (PLAN §14, §18b.1, §18c)

The project is GPL-3.0-or-later (§18c), so `LICENSE` is the plain GPLv3 text with no binary-licensing preamble, and every file's SPDX header is `GPL-3.0-or-later`.

**Ported OpenRGB code.** Only upstream files tagged `GPL-2.0-or-later` may be ported, and translating C++ to Rust counts as porting. GPL-2.0-only code cannot be combined with GPLv3. A ported file takes the upstream "or later" option and carries the project header, plus `Ported from OpenRGB: <path> @ <commit> (upstream GPL-2.0-or-later)` and the upstream copyright lines. The check script requires all three parts of the port line.

**Dependency licenses.** `deny.toml` uses an allow list only, holding GPL-3.0-compatible licenses. In cargo-deny v2 anything unlisted is denied, so GPL-2.0-only and LGPL-2.1-only fail without an explicit deny list. `Unicode-3.0` is added beyond PLAN §14, because `unicode-ident` (pulled in by `proc-macro2`, which almost every crate depends on) uses it, and it is GPL-compatible. `confidence-threshold = 0.9`. Workspace crates are covered as `GPL-3.0-or-later`.

Alternatives considered:
- *Keep `GPL-2.0-or-later` headers on ported files.* Legally fine, but the header check would need two accepted identifiers and the `LICENSES/` folder two texts, for no benefit to users of a GPLv3 program.
- *Source GPL-2.0-or-later with GPL-3.0 binaries (the earlier plan).* Superseded by §18c, and confusing for contributors.

### D15. Device status in core, with a provisional id for failed opens

`DeviceStatus { Ok, Offline, Busy, AccessDenied, Unsupported, Error }` serializes snake_case. A `StatusInfo { status, hint: Option<String> }` (hint skipped when `None`) is the piece every device record embeds; mvp-02 owns the record itself. Deserialization is lenient: an unknown status string from a newer peer becomes `Error`, with the string kept in the hint, matching the "unknown values never crash older peers" rule used for `ErrorCode`.

A device that fails to open must still be listed with `busy` or `access_denied` (mvp-03). So `Detector` gains a default method `identify(&Candidate) -> Option<DeviceId>` (default `None`), computed from enumeration data, and `DetectFailure` carries `device_id: Option<DeviceId>` alongside the bus, detector name, candidate label and error. Mapping an open error to a status stays in the driver or engine, since only the driver knows the OS error.

Alternatives considered:
- *Status as a free string.* Typos in drivers would leak onto the wire.
- *Failures without an id.* The engine could not publish the device, or each bus would invent its own side channel.

### D16. Wire enums use snake_case everywhere

Every core enum that is serialized uses `rename_all = "snake_case"`, and its `FromStr` accepts the same strings. A single test serializes one value of each enum and checks the casing, so a new enum cannot slip through with Rust casing.

## Risks / Trade-offs

- [Types chosen here are wrong for real hardware found in mvp-03] → Key types are `#[non_exhaustive]` (`Candidate`, `ParamValue`, `DeviceKind`, `Caps`). Fields are private behind constructors, so additions are non-breaking.
- [Parallel sibling changes use slightly different names] → Every cross-change name is in `specs/device-model`, and the shared ones come verbatim from config.yaml. Reviewers diff sibling specs against this one before apply.
- [The Kelvin approximation differs from what users expect] → Only monotonic properties are specified. The algorithm can be swapped without a spec change.
- [The global recording registry leaks between tests in one process] → Recordings are keyed by device id. Tests use unique serials, or call `virt::clear_recordings()`.
- [`csscolorparser` behavior changes on upgrade] → The accepted and rejected forms are pinned by the spec scenarios as tests, and Dependabot PRs run them.
- [A 48-bit hash collision between two devices on one machine] → Negligible probability. On collision the `#n` sibling ordinal still disambiguates.
- [MSRV = current stable excludes contributors on older toolchains] → `rust-toolchain.toml` makes rustup fetch the right one automatically; this is the owner's "latest by default" decision (§18c).
- [Latest crate majors bring churn] → Dependabot raises major bumps as separate PRs, and CI gates them.
- [Two changes defining the same wire type] → `ParamSpec`, `ParamValue`, `EffectInfo`, `LinearRgb`, `LedPos` and `DeviceStatus` are defined only here; later changes consume them.

## Migration Plan

Greenfield, so there is nothing to migrate. Land the change as one PR. Once CI is green, enable branch protection on `main` requiring the `windows` and `portable` jobs. This is a manual GitHub setting, recorded in a task.

## Open Questions

None. (The `rust-version` value is no longer open: it is the current stable release at implementation time, per §18c.)
