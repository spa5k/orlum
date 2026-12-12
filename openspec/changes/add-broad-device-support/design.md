# Design

## Context

See the proposal. The owner is not available for questions during this change; decisions are
made here and summarised in `docs/PLAN.md` §18g. No device is written to while developing.
Correctness comes from golden bytes: every pack carries `[[example]]` vectors taken from the
protocol notes, and code drivers are tested on `RecordingTransport`.

## Decisions

### D1. Stability lives on the detector, the gate lives on the bus

```rust
pub enum Stability { Verified, Experimental }

pub trait Detector: Sync {
    fn stability(&self) -> Stability { Stability::Verified }   // new, defaulted
    ...
}

pub struct DriverGate {             // from [drivers]
    pub experimental: bool,
    pub enable: BTreeSet<String>,
    pub disable: BTreeSet<String>,
}
impl DriverGate { pub fn allows(&self, d: &dyn Detector) -> bool }

pub enum Claim { Open(&'static dyn Detector), Gated(&'static dyn Detector) }
pub fn find_claim(bus: &dyn Bus, c: &Candidate) -> Option<Claim>;
pub fn gated_error(d: &dyn Detector, id: &DeviceId) -> Error;   // unsupported + reason + hint
```

`Bus::gate(&self) -> &DriverGate` is a new defaulted method (default: a static allow-all gate).
`DriversConfig` gains `gate: DriverGate`; each bus constructor stores a clone. `find_claim`
returns the first allowed match, else the first switched-off match as `Gated`. `find_detector`
stays and returns only allowed detectors. The engine's open path and `detect()` use
`find_claim`; for `Gated` they do not call `open`, they publish the candidate through the
existing classified-failure path with `gated_error` (`reason` = `experimental_disabled`;
`classify_open_error` maps it to `DeviceStatus::Unsupported`). A gated device is not retried on
a timer; a rescan or config change re-evaluates it.

Alternative considered: gate inside each driver's `open`. Rejected, because every driver would
repeat it and a switched-off driver could still hide a device from a later verified detector.

### D2. `[drivers]` config

```toml
[drivers]
experimental = false      # true: allow every experimental driver
enable = ["razer_chroma"] # allow these experimental drivers
disable = []              # never use these drivers (verified ones too)
user_packs = false        # load <data_root>\protocols\*.toml
```

Loaded and validated in `lightsmith-engine` `config.rs` like `[sensors]`. Changes take effect
on daemon restart (same as every other section). Names that match no known driver give a
config warning, not an error (packs may come and go).

### D3. Protocol pack format (schema 1)

A pack describes one protocol family. Top level:

| Key | Type | Meaning |
| --- | --- | --- |
| `schema` | int | `1` |
| `id` | string | driver name, `[a-z][a-z0-9_]*`, at most 40 chars |
| `name`, `vendor` | string | shown in docs; `vendor` is the default device vendor |
| `status` | string | `experimental` or `verified` |
| `notes` | string | repository path of the protocol notes |
| `min_frame_interval_ms` | int | default 33, minimum 10 |
| `keepalive_ms` | int | optional: resend the last frame this often |
| `[interface]` | table | default interface filter: any of `usage_page`, `usage`, `number` |
| `[params]` | table | default parameters: name to integer `0..=65535` |
| `[[device]]` | tables | at least one |
| `[[zone]]` | tables | default zones for devices that list none |
| `[direct]` | table | optional direct-frame description |
| `[[mode]]` | tables | optional hardware modes |
| `[[property]]` | tables | optional read-only properties |
| `[[example]]` | tables | golden vectors, checked by tests and `dev pack check` |

`[[device]]`: `name`, `kind` (a `DeviceKind`), `vid`, `pid` (integers; TOML hex allowed),
optional `vendor`, `model`, `interface` (overrides the pack filter), `params` (merged over the
pack's), `zones` (array of zone tables; replaces the pack's).

Zone table: `name`; either `leds = N` (linear, or single when `N = 1`) or `rows` and `cols`
(matrix, row-major, `rows * cols` LEDs); optional `resizable = [min, max]` (linear only);
optional `params` (merged over the device's, for per-zone ids such as a channel number).

Packet template (used by `direct.init`, `direct.packet`, `direct.commit`, `direct.release`,
`mode.packets`, `property.request`):

| Key | Meaning |
| --- | --- |
| `write` | `"output"` (default) or `"feature"` |
| `len` | total report length in bytes including the report id byte at index 0 (`1..=4096`) |
| `pad` | fill byte, default `0` |
| `data` | array of tokens, laid out from index 0; the rest is padding |
| `checksum` | optional `{ algo, from, to, at }` plus algorithm fields; `at` may be 2 bytes wide for 16-bit sums |
| `reply` | optional `{ read = "input" \| "feature", len, timeout_ms }`: read and discard one report after sending (devices that must be drained); a read failure is ignored |
| `delay_ms` | optional pause after the packet, at most 100 |
| `when` | optional expression; the packet is sent only when it evaluates non-zero |

Index 0 is the report id (`0` for devices without report ids), as with hidapi.

Tokens in `data`: an integer `0..=255`, or a string:

- An **expression** giving one byte (low 8 bits of the result): terms joined left to right by
  `+ - * | & ^ << >>`, no precedence, no parentheses. A term is a decimal or `0x` literal, or a
  variable. `"u16le(<expr>)"` and `"u16be(<expr>)"` give two bytes.
- `"colors"` or `"colors:N"`: the chunk's colours, 3 bytes per LED in `direct.order`; with `:N`
  padded with zeros to `N` LEDs.
- `"reds:N"`, `"greens:N"`, `"blues:N"`: one channel of the chunk, padded to `N` bytes.

Variables: every parameter by name (`$` prefix optional); and in direct packets `start` (index
of the chunk's first LED within its scope), `count` (LEDs in the chunk), `end` (`start + count
- 1`), `chunk` (chunk index within the scope), `chunks` (number of chunks in the scope), `last`
(`1` on the final chunk of the frame, else `0`), `row` (matrix row of the chunk, else `0`),
`zone` (zone index), `zone_leds` (LEDs in the zone), `total` (LEDs in the device), and `r`,
`g`, `b` (the chunk's first colour). In mode packets: `c<N>.r`, `c<N>.g`, `c<N>.b` for colour
slot `N`, `speed`, `brightness`, `direction`. An unknown variable is a validation error.

`[direct]`: `order` (a permutation of `rgb`, default `"rgb"`); `scope` = `"device"` (LEDs are
chunked across the whole device, default) or `"zone"` (each zone is chunked on its own, with
the zone's params in scope); `chunk` (LEDs per packet; default: all LEDs of the scope);
`by_row = true` chunks matrix zones one row at a time (then `chunk` is ignored for them);
`skip_unchanged` (default `true`: with `scope = "zone"` an unchanged zone is skipped, with
`"device"` an unchanged frame); `init`, `packet`, `commit`, `release`: arrays of packet
templates. `init` is sent before the first frame after open. `commit` is sent once per scope
after its chunks when `commit_scope = "zone"`, otherwise once per frame.

`[[mode]]`: `name`, `colors` (number of colour slots, default 0), optional `speed = [min,
max]`, `brightness = [min, max]`, `directions = ["left", ...]`, and `packets`. A pack device
lists `Direct` first when the pack has `[direct]`, then the modes. A pack without `[direct]`
whose first mode has `colors >= 1` publishes `direct = false` and is driven by `set_mode`.

`[[property]]`: `id`, optional `label`, `group`, `unit`, `type` (`number` default, `bool`,
`enum`), optional `request` (a packet template), `reply = { read, len, timeout_ms, match =
[[offset, value], ...], skip = N }` (up to `skip` non-matching reports are read and dropped,
default 4) and `value = { offset, len = 1 | 2, endian = "le" | "be", mask, shift, mul, add,
min, max }`; for `bool`, `true_values = [..]`; for `enum`, `map = { "<int>" = "<value>" }`.
Properties sharing an identical `request` are read with one exchange. All pack properties are
`access = read`, `volatile = true`, `persistence = none`.

Checksum algorithms over bytes `from..=to`: `xor`; `sum8`; `neg_sum8` (two's complement of the
sum); `const_minus_sum8` (`value - sum`, field `value`); `crc8` (fields `poly`, `init`, MSB
first, no reflection); `sum16_le`, `sum16_be` (two bytes at `at`).

`[[example]]`: `device` (index into the device list, default 0), `what` = `"frame"` (with
`colors = ["#rrggbb", ...]` or `fill = "#rrggbb"`) or `"mode"` (with `mode`, `colors`, `speed`,
`brightness`), and `expect = ["hex bytes ...", ...]`: the complete packets in send order
(including `init` for the first frame), as hex with optional spaces. A `..` at the end of an
expected string means "the rest is padding".

Rejected alternatives: a scripting language (Lua, WASM) is more power than these protocols
need and much more to review; per-device Rust tables repeat the same code per family.

Limits (v1): one interface per device; no read-modify-write protocols; no device-reported LED
counts (use `resizable`); no property writes. Families that need those get code drivers.

### D4. Pack driver structure

`crates/lightsmith-drivers/src/hid/pack/`: `schema.rs` (serde types, `deny_unknown_fields`),
`expr.rs` (tokens and expressions), `validate.rs`, `render.rs` (pure: pack + device + frame ->
`Vec<Packet>`; no I/O, portable), `device.rs` (the `Device` over a `Transport`), `mod.rs`
(embedded packs, user packs, detectors). `build.rs` walks `assets/protocols/` (path relative to
the crate: `../../assets/protocols`) and writes `packs.rs` with `include_str!` entries into
`OUT_DIR`, with `cargo:rerun-if-changed`. Everything except opening the HID interface builds on
Linux. The HID bus builds its detector table once at construction and leaks it (`&'static`):
code detectors, then one `PackDetector` per pack in id order, then `lamparray`.

### D5. `qmk_via`

One zone "Keyboard" with one LED. `write_frame` converts the colour to HSV and sends VIA
`custom_set_value` for the RGB matrix channel (or rgblight when that is what the firmware
reports): effect = solid colour (once), colour (hue, saturation), brightness. Values are sent
only when they change and at most 20 times per second. Corrected during implementation from
QMK's history: protocol versions 9 and 10 use the legacy lighting value ids, version 11 was
shipped with both layouts and is probed, versions 12 and later use channels; below 9 is
`unsupported`. The save command id is never sent.
Details and command ids: `docs/protocols/qmk-via.md`.

### D6. `logitech_hidpp`

Long reports (`0x11`, 20 bytes) only. Device index `0xFF` for wired devices and `0x01` for the
first paired device of a receiver. Feature indices are looked up once at open. Lighting uses
`0x8070` (set zone effect, fixed colour, non-persistent) or `0x8071`. Software id nibble is
fixed. Each request waits for the matching reply (same feature index and function) for up to
500 ms and drops unrelated reports. Details: `docs/protocols/logitech.md`.

### D7. OpenRGB bridge

`net/openrgb/`: `proto.rs` (portable: header, packet ids, controller-data parser for protocol
versions 0 to 5), `client.rs` (blocking `TcpStream`, 2 s connect and read timeouts), `mod.rs`
(bus, candidates, device). The bus connects at scan time; one shared connection per bus behind
a mutex; a dead connection is dropped and reopened at the next scan (scans are triggered by a
30 s timer through the change notifier while the bus is enabled). Kind mapping from the
OpenRGB device type; unknown types map to `other`.

### D8. NVIDIA illumination

`os/nvapi.rs` loads `nvapi64.dll` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, resolves
`nvapi_QueryInterface` and the functions by id, and matches NVAPI physical GPUs to NVML GPUs by
PCI bus. Struct layouts and ids come from NVIDIA's MIT-licensed public headers, cited in
`docs/protocols/gpu-lighting.md`. The owner's card is a Gigabyte board (subsystem vendor
`1458`); its lighting may not be exposed as illumination zones, in which case the device stays
sensors-only and the partner I2C protocol is future work behind the same experimental name
space (`nvapi_i2c_<partner>`).

### D9. Network lights

Added to the existing `net` bus as further detectors with their own candidate variants.
Blocking sockets with short timeouts; discovery runs on the bus's existing discovery thread
pattern. Rate limits per the specs.

### D10. Catalog entries

Decision changed during implementation: no catalog entry is generated per pack device. The
catalog already falls back to `categories/<kind>` art for any device, and drivers supply the
name, so hundreds of generated entries would add files and no information. Entries are added
by hand only where a device needs its own art or a `model` match (the owner's devices have
them). The list of pack devices is generated instead, by `tools/gen-pack-docs.py`, into
`docs/supported-devices-packs.md`.

## Risks / Trade-offs

- **Wrong bytes reach a device.** Mitigation: experimental by default, examples as golden
  vectors, no flash commands in packs, protocols taken from projects that drive the same
  devices daily. A wrong lighting packet is normally ignored by firmware; the protocol notes
  flag the families where it is not.
- **Unsupported-device clutter.** Many HID devices will now appear as `unsupported` with a
  hint. Accepted: it is how a user learns a driver exists. The UI already groups them.
- **Analyzer notes can be wrong.** They are research by a fast model. Every pack records its
  confidence, and a human or stronger model reviews each pack against a second source before
  it is merged.

## Migration

None. All new behaviour is off by default except the gate itself, which changes nothing for
existing verified drivers.
