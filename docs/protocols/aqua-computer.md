# Aqua Computer protocol notes

Aqua Computer devices (USB VID `0C70`) share one HID model: a **status report** (id `0x01`)
pushed on interrupt IN every second with all sensor readings, and a large **config feature
report** (id `0x03`, ~682-1666 bytes) that holds the device's whole persistent configuration —
fan curves *and* lighting — protected by a trailing **CRC-16/USB**. The official software
commits every config write with a constant 11-byte "save" feature report (id `0x02`). Lighting
is therefore not a packet stream but a set of fields inside the flash-backed config store:
**a write of report `0x03` alone applies live but is not persisted; adding the save report
persists it to EEPROM** — this is the only known "volatile" lighting path, and it is whole-device
(state/HSV/effect), not per-LED. Only two devices have publicly mapped lighting fields — the
**D5 Next** pump (brightness/on-off/effect/hue/saturation offsets plus a 14-entry effect table,
reverse-engineered from 21 public USB captures and verified live) and the **High Flow Next**
flow meter (eight LED-group blocks of `[hue16][sat][value]` records, decoded live) — plus the
**Quadro**, where only brightness and on/off are known. For farbwerk, farbwerk 360, Octo and
Leakshield no lighting layout is public at all. No volatile per-LED path exists in any public
source: per-LED RGBpx addressing is undocumented for every device. Recommended priority: D5 Next
first (best-documented, capture-verifiable), High Flow Next second, Quadro brightness/on-off
third; treat the whole brand as real-code drivers, never as a colour-template pack, because
every write is a full read-modify-write of shared fan/pump configuration.

## Sources

Open-source code and protocol documents:

- liquidctl `liquidctl/driver/aquacomputer.py` — https://github.com/liquidctl/liquidctl
  (local clone `D:\LightsmithRE\_src\liquidctl` @ `292dc56`; file header
  **`SPDX-License-Identifier: GPL-3.0-or-later`**). Driver for D5 Next, Farbwerk, Farbwerk 360,
  Octo, Quadro: USB ids, status-report offsets/lengths, ctrl-report sizes, fan-ctrl substructure,
  CRC-16/USB checksum via crcmod's `crc-16-usb`. `set_color` is explicitly `NotSupportedByDriver`.
- liquidctl `docs/developer/protocol/aquacomputer.md` — same project, **GPL-3.0-or-later**
  (docs licence follows the repo). Protocol write-up: shared report philosophy, fan sensor and
  ctrl substructures, curve-type values, full example report dumps for D5 Next / Farbwerk 360 /
  Octo / Quadro, save-report note ("devices seem to work fine without it, but the official
  software always sends it").
- Linux kernel `drivers/hwmon/aquacomputer_d5next.c`
  (https://raw.githubusercontent.com/torvalds/linux/master/drivers/hwmon/aquacomputer_d5next.c)
  — reference only. Header: **`// SPDX-License-Identifier: GPL-2.0+`** (= GPL-2.0-or-later;
  portable under Lightsmith's rule, but used here as a spec, not ported). Authoritative device
  table (all PIDs), sensor/ctrl offsets for every device incl. High Flow Next, Leakshield,
  Aquaero, CRC-16/USB comment ("Init and xorout value for CRC-16/USB is 0xffff"), save/secondary
  report bytes, 200 ms ctrl-report pacing, Leakshield dual-interface caveat.
- hirparak/aquapx — https://github.com/hirparak/aquapx — **GPL-3.0** (repo licence file). Go
  implementation (CoolerControl plugin + CLI) and `re/PROTOCOL.md`: D5 Next RGB field map,
  CRC coverage and parameters, effect table, save-report semantics (`NoSave` = applies live,
  not persisted), High Flow Next block layout, concurrency hazard. Reverse-engineered from the
  OpenRGB captures and verified live on hardware; liquidctl issue
  https://github.com/liquidctl/liquidctl/issues/922 documents the same protocol.
- OpenRGB GitLab issue #2111 "[New Device] D5 Next Pump (aquabus?)"
  (https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/2111) — 21 USBPcap captures of aquasuite
  driving the D5 Next (per-colour, per-mode, brightness extremes, report descriptor). Primary
  capture evidence for the D5 Next lighting map.
- leoratte/aquacomputer-quadro-control — https://github.com/leoratte/aquacomputer-quadro-control
  — **GPL-3.0**. Python Quadro config editor; `data/quadro.hexpat` (ImHex pattern) maps the
  Quadro config report incl. `RGB { brightness; pad; rgb_off }` at `0x1CA`; README states full
  RGB control is *not* implemented; CRC properties: CRC-16/USB.
- leoratte/aquacomputer_quadro-hwmon — https://github.com/leoratte/aquacomputer_quadro-hwmon
  (**GPL-2.0-only** per the repo licence file, despite being "based on aquacomputer_d5next";
  superseded by the in-kernel driver) — historical cross-check for Quadro sensor offsets. Under
  Lightsmith's porting rule this specific repository must not be ported; used as a source of
  facts only.
- OpenRGB (local clone `D:\LightsmithRE\_src\OpenRGB` @ `fbe93df`, 2026-12-12): grep for
  `aqua`/`Aqua` across `Controllers/` returns **no matches** — OpenRGB implements no Aqua
  Computer device (relevant negative result).
- Web pages:
  - https://shop.aquacomputer.de / product pages (e.g. Aquatuning D5 Next listing) — hardware
    facts: D5 Next integrates an "RGBpx effect controller for 64 individually addressable LEDs";
    its RGBpx output can alternatively act as **aquabus** interface to an aquaero 5/6.
  - https://forum.aquacomputer.de/...p1474226-questions-about-the-rgb-support-of-aquacomputer-s-products —
    SignalRGB supports D5 Next + High Flow Next; OpenRGB supports none; Leakshield has no
    addressable-lighting passthrough even in aquasuite.
  - https://github.com/liquidctl/liquidctl/issues/922 — protocol announcement and verification
    notes ("sensors and pump/fan config confirmed undisturbed by lighting writes").

## Device table

All devices share VID `0C70` (Aqua Computer GmbH & Co. KG; HID product strings e.g.
"Aqua Computer GmbH & Co. KG OCTO"). Status/config/sensor facts below are per the kernel driver
and liquidctl.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| D5 Next pump/cooling controller (OLED, 1 fan header, RGBpx) | cooler | 0c70:f00e | USB HID (interrupt IN status `0x01`; feature config `0x03`, 809 B; save `0x02`); plus a non-HID WinUSB vendor interface | AQC config + D5 Next lighting (HSV + effects) | kernel + liquidctl + aquapx + OpenRGB #2111 |
| Farbwerk (original RGBpx controller) | led_strip | 0c70:f00a | USB HID (status `0x01`, 182 B) | AQC sensors only; lighting unmapped | kernel + liquidctl |
| Farbwerk 360 RGBpx controller | led_strip | 0c70:f010 | USB HID (status `0x01`, 182 B; config `0x03`, 1666 B) | AQC sensors; lighting unmapped | kernel + liquidctl |
| Quadro fan/flow/RGBpx controller | fan_hub | 0c70:f00d | USB HID (status `0x01`, 220 B; config `0x03`, 961 B per kernel / up to 1025 B captured) | AQC sensors + fan ctrl + RGB brightness/on-off; per-LED unmapped | kernel + liquidctl + leoratte |
| Octo fan controller (8 PWM, 4 RGBpx) | fan_hub | 0c70:f011 | USB HID (status `0x01`, 327 B; config `0x03`, 1631 B) | AQC sensors + fan ctrl; lighting unmapped | kernel + liquidctl |
| High Flow Next flow/quality sensor (8-LED RGBpx) | other | 0c70:f012 | USB HID (status `0x01`, ≥101 B; config `0x03`, 682 B; save `0x02`) | AQC config + HFN LED-group colour records | aquapx (live RE) + kernel (sensors) |
| Leakshield pressure/leak protection | other | 0c70:f014 | USB HID, two interfaces (one acts as a keyboard — pick the sensor one; status `0x01`, ≥315 B) | AQC sensors only; no lighting documented | kernel + forum |
| Aquaero 5/6 fan controller (RGBpx/aquabus host) | fan_hub | 0c70:f001 | USB HID, three HID collections ("keyboard/mouse", "System Control", real "Device"); config report id `0x0B`, 2707 B, **no checksum** | AQC sensors + fan ctrl; lighting unmapped | kernel |

Other confirmed Aqua Computer USB ids without any lighting relevance (kernel driver only, listed
for detection completeness): Aquastream Ultimate `0c70:f00b`, Aquastream XT `0c70:f0b6`,
Poweradjust 3 `0c70:f0bd`, High Flow USB / MPS Flow `0c70:f003` (legacy: status pulled via
feature request, not pushed).

"RGBpx" is not a device: it is Aqua Computer's 5 V addressable-LED standard (their name for
ARGB). RGBpx appears as physical outputs on farbwerk (4), farbwerk 360 (4), Quadro (4), Octo (4),
Aquaero, and as the D5 Next's integrated 64-LED controller; the USB side of those channels is
the config report of the hosting device.

## Protocol families

### 1. AQC config-report family (shared umbrella; sensor + fan + lighting writes)

Transport: USB HID. Two report channels:

- **Status report, id `0x01`** — pushed by the device on interrupt IN approximately every
  second; no initialization or keep-alive is needed to receive it (liquidctl reads it directly;
  the kernel driver just parses incoming reports). Offsets below are relative to the buffer as
  delivered by hidapi/hidraw, i.e. byte 0 is the report id `0x01`.
- **Config report, id `0x03`** (Aquaero: id `0x0B`) — a HID *feature* report, read with
  GET_REPORT and written with SET_REPORT (control transfer `bmRequestType=0x21 bRequest=0x09`,
  `wValue=0x0303`, `wIndex=<HID interface>`). Always handled as read-modify-write of the whole
  report.
- **Save/secondary report, id `0x02`** — 11 bytes, constant across all devices:
  `02 00 00 00 02 00 00 00 00 34 C6` (the last two bytes are the payload's own CRC). The
  official software sends it after every config write.

Shared substructures (all values u16 big-endian unless noted):

Fan *sensor* block (status report, base offsets per device):

| Rel. offset | Length | Meaning | Encoding |
| --- | --- | --- | --- |
| +0x00 | 2 | fan speed setting | percent 0-100 |
| +0x02 | 2 | voltage | centi-volt (×0.01 V) |
| +0x04 | 2 | current | milli-amp |
| +0x06 | 2 | power | centi-watt (×0.01 W) |
| +0x08 | 2 | speed | RPM |

Fan *control* block (config report):

| Rel. offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| +0x00 | 1 | curve type | `0` manual/direct percent, `1` PID, `2` fan curve |
| +0x01 | 2 | speed | centi-percent, u16 BE (0-10000) |

Temperature sensors: u16 BE centi-degrees; `0x7FFF` = sensor disconnected/not connected.
Serial number: two u16 BE at offsets `0x03` and `0x05` (format `part1-part2`, zero-padded to 5
digits); firmware version u16 BE at `0x0D`; power-cycle count u32 BE at `0x18` (D5 Next, Octo,
Quadro, High Flow Next).

**Checksum: CRC-16/USB**, stated precisely: width 16, polynomial `0x8005` (processed
LSB-first via the reflected polynomial `0xA001`), initial value `0xFFFF`, final XOR `0xFFFF`,
input/output reflection true — the standard catalogue CRC-16/USB (check value `0xB4C8` over the
ASCII string `123456789`, verified computationally in this research). Coverage: report bytes
from offset `0x01` (after the report id) through `length − 3` inclusive; result stored
**big-endian** in the last two bytes (`length − 2`, `length − 1`). **Aquaero is the exception:
its config report carries no checksum.**

Pacing and safety: wait ≥ **200 ms** between config-report operations (kernel
`CTRL_REPORT_DELAY`; liquidctl sleeps 0.2 s — Octo/Quadro/Aquaero reject reports in quick
succession). Do not run concurrent feature-report operations on one handle: two overlapping
GET_FEATUREs made devices fail with EPIPE and stay wedged until a USB reset (aquapx, learned on
hardware) — serialize whole read-modify-write cycles.

**Persistence semantics (critical for Lightsmith):**

- Writing config `0x03` alone = **volatile**: the change applies immediately but is not
  persisted across power loss (aquapx `NoSave` mode, used deliberately to avoid EEPROM wear;
  liquidctl: "the devices seem to work fine without it").
- Writing `0x03` followed by save report `0x02` = **persistent configuration write** (what
  aquasuite does; commits the config store including fan curves to the device).
- There is **no separate volatile lighting packet** and **no volatile per-LED path** anywhere in
  the public record (see the per-device families below).

### 2. D5 Next lighting (0c70:f00e) — the best-documented family

Config report `0x03`, **809 bytes** (0x329). The device exposes one HID interface (sensor +
config) and one additional non-HID WinUSB vendor interface (`USB\VID_0C70&PID_F00E&MI_00`,
interrupt endpoints `0x02` OUT / `0x81` IN) which is *not* used by any documented lighting
packet. The pump integrates an RGBpx controller rated for up to 64 individually addressable
LEDs, but every public capture of aquasuite's lighting writes a single colour/effect state —
no per-LED array has been decoded.

Field map (byte offsets in the 809-byte report):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x03` |
| 237 (0xED) | 1 | master brightness | 0x00 off … 0xFF full |
| 239 (0xEF) | 1 | on/off flag | `0x00` on, `0x02` off |
| 663 (0x297) | 1 | effect selector | see table |
| 674-689 | 16 | effect parameters | speed/direction etc., per-mode, unmapped |
| 706 (0x2C2) | 2 | hue, u16 BE | scale 1536 = 360°: red `0x0000`, green ≈ `0x01FF`, blue ≈ `0x03FF` |
| 708 (0x2C4) | 1 | saturation | `0xFF` full colour, `0x00` white |
| 807 (0x327) | 2 | CRC-16/USB | over bytes [1:807], big-endian |

Effect selector values decoded from the 21 captures:

| Value | Effect | Value | Effect |
| --- | --- | --- | --- |
| `0x01` | static / fixed colour | `0x0A` | wave |
| `0x02` | breathing | `0x0B` | colour sequence |
| `0x03` | rainbow (self-coloured) | `0x0C` | colour shift |
| `0x04` | blinking | `0x0E` | flame (self-coloured) |
| `0x05` | colour change | `0x0F` | rain |
| `0x07` | sequence | `0x13` | swiping rainbow |
| `0x08` | scanner | — | (`0x06`, `0x0D`, `0x10`-`0x12` exist but were not captured) |
| `0x09` | laser | | |

- Colour model is **HSV**: to set an arbitrary RGB, convert RGB→HSV; hue goes to 706 (scale
  `round(h/360·1536) mod 1536`), saturation to 708 (`s·255`), brightness (= HSV value) to 237.
  There is no RGB byte order on the wire.
- (a) **One static colour for the whole device**: GET feature `0x03` (809 B) → verify its CRC
  (guards against a bad read and confirms the layout matches this unit) → patch only offsets
  237, 663 (`0x01`), 706, 708 and set 239 to `0x00` → recompute CRC-16/USB over [1:807] → SET
  feature `0x03`. Live-applied; append SET `0x02` (11-byte save report) only if persisting is
  wanted. ~200 ms pacing applies.
- (b) **Per-LED direct colours: not documented** — no per-LED field map exists; aquapx
  speculates direct/AMBIENTpx addressing would go through the vendor WinUSB interface. Do not
  attempt.
- Keep-alive: none (config store holds state; status report arrives on its own every second).
- SAVE TO FLASH: the `0x02` save report is the flash commit — Lightsmith must not send it in
  normal operation; write `0x03` only.
- Non-lighting on the same family: coolant temp at `0x57`; pump/fan sensor blocks at `0x6C` /
  `0x5F`; 8 software temp sensors from `0x3F`; +12 V rail at `0x37`, +5 V at `0x39`; pump/fan
  PWM via ctrl blocks at `0x96`/`0x41` (percent u16 at `0x97`/`0x42`).

### 3. High Flow Next lighting (0c70:f012)

Config report `0x03`, **682 bytes**; CRC-16/USB over [1:680], big-endian at 680-681; same
save-report flow. Reverse-engineered live on hardware (no captures existed); the onboard effect
(the rotating flow indicator whose speed tracks flow rate) is *not* selectable via any decoded
byte — lighting writes recolour it.

- Layout: **eight LED-group blocks** at offsets **98, 168, 238, 308, 378, 448, 518, 588**
  (stride 70, ~70 bytes each).
- Within each block the **colour window starts at +40** and holds six 4-byte records at stride
  4: **`[hue u16 BE][saturation][value]`** — same 1536/360° hue scale as the D5 Next.
- Gotchas documented by the implementation: (1) saturation must be written — white is hue-less
  (`sat=0`); writing hue alone renders hue 0 = red; (2) two layers exist — a base/background
  colour in the earlier slots and effect-palette entries `[hue16][0xffff]` pairs — both must be
  written or you get e.g. a blue spinner over red LEDs; (3) per-record *value* is brightness
  contrast that renders the spinner — scale each record's own value rather than overwriting
  uniformly.
- Static colour sequence: GET `0x03` → CRC self-check → write hue/sat/value into all 48 records
  → recompute CRC → SET `0x03` (→ optional `0x02` save). Writes verified not to disturb sensors.
- Per-LED addressing: the 8 groups × 6 records are the finest documented granularity, and they
  are effect-palette slots, not a direct framebuffer; **no volatile per-LED path**.

### 4. Quadro lighting (0c70:f00d) — brightness and on/off only

Config report `0x03`; kernel/liquidctl use **961 bytes** (0x3C1) and this works on hardware;
leoratte's captured full report is **1025 bytes** with the checksum in the final two bytes —
an unresolved size discrepancy (flag: possibly a longer declared report; the captured layout
places brightness at offsets that fit both). Documented lighting fields (leoratte
`quadro.hexpat`):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x1CA | 1 | RGB brightness | 0-255 |
| 0x1CB | 1 | padding | |
| 0x1CC | 1 | RGB off flag | off flag (0 = on in captures) |
| 0x3FF/0x400 (captured layout) | 2 | checksum | CRC-16/USB (last two bytes of the report) |

- The Quadro's four RGBpx outputs are fully controllable in aquasuite (per-LED editor), but
  **no per-LED colour layout is public**; leoratte's README explicitly lists "full rgb control"
  as not implemented. Sequence for what *is* known: read-modify-write of brightness/on-off with
  CRC recompute, as in family 1.
- Non-lighting: flow sensor ticks config at `0x46` (ticks-per-litre + correction), 4 fan ctrl
  blocks at `0x36/0x8B/0xE0/0x135` (percent at `0x37/0x8C/0xE1/0x136`), temp-sensor correction
  offsets from `0x0A`, flow reading in status at `0x6E` (dL/h).

### 5. Octo (0c70:f011), Farbwerk 360 (0c70:f010), Farbwerk (0c70:f00a) lighting — unmapped

- Octo: config `0x03`, **1631 bytes** (0x65F); 8 fan ctrl blocks at `0x5A + 0x55·i`; flow-pulse
  config at `0x06`; temp correction at `0x0A`. Its four RGBpx outputs are configured in
  aquasuite only — **no lighting bytes are publicly documented**.
- Farbwerk 360: config `0x03`, **1666 bytes** (0x682); temp correction at `0x08`; 4 temp sensors
  at `0x32` + 16 software sensors at `0x3A`. Lighting layout unmapped.
- Farbwerk (original): the kernel driver uses no config report at all (sensor-only support:
  4 sensors from `0x2F`, status 182 B); its lighting protocol is entirely undocumented.
- No volatile or persistent lighting sequence can be given for these three devices; treat as
  unsupported until a capture campaign exists.

### 6. Leakshield (0c70:f014) — no lighting

Sensor-only in every public source: pressure (adjusted/min/target/max around offsets
265-295), two temperatures (265, 287), pump RPM in (101), flow in (111), reservoir
volume/fill (311/313). **Two HID interfaces: one enumerates as a keyboard** (kernel explicitly
skips it) — detection must select the sensor interface. A community forum report states the
Leakshield has no addressable-lighting passthrough even in aquasuite; treat as a
non-lighting device for Lightsmith.

### 7. Aquaero (0c70:f001) — lighting unmapped, special transport rules

Config report id **`0x0B`**, 2707 bytes, **no checksum**; a different secondary report
(`0x06`, 7 bytes `06 00 02 00 00 00 00`); fan ctrl blocks at `0x20C/0x220/0x234/0x248` with
min/max-power and source fields; presets at `0x55C`. Three HID collections are enumerated
("aquaero keyboard/mouse", "aquaero System Control", and the real "aquaero Device") — only the
one whose second top-level collection is absent or of type 0 is the sensor device. Lighting
output configuration is not publicly mapped. Listed for detection safety, not as a Lightsmith
target.

## Vendor software

No vendor software was downloaded in this session (per task scope: public documentation only).
Facts from public pages:

- **aquasuite** — Aqua Computer's official Windows configuration/monitoring software for all
  devices above, distributed from the vendor's own site (shop.aquacomputer.de / aquacomputer.de
  download section). It edits the *device-side* config store (the `0x03` reports documented
  above), drives every lighting feature (per-LED RGBpx editors on Quadro/Octo/farbwerk 360),
  and can export sensor data. The devices keep their config on-board, so aquasuite is not
  required at runtime after configuration.
- Device database: none published as data files; device capability data is compiled into
  aquasuite. Nothing to mine statically without downloading (out of scope here).
- Vendor SDK/DLL: an **aquasuite plugin SDK** exists on the vendor's GitHub
  (https://github.com/aquacomputer/plugin_sdk) — per the vendor forum it targets aquasuite 2017
  and is not current. No vendor lighting SDK DLL with documented exports is known; all
  open-source implementations talk plain HID. SignalRGB (proprietary) supports D5 Next and
  High Flow Next lighting.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| VID `0C70` and all PID assignments in the table | high | Kernel driver and liquidctl agree; independent live work (aquapx, leoratte) uses the same ids |
| Status report `0x01` pushed ~1 Hz, sensor substructures and offsets | high | Kernel + liquidctl + documented example dumps agree byte-for-byte |
| Config report sizes (809/1631/961/1666) and fan-ctrl offsets | high | Kernel and liquidctl independently agree; liquidctl drives real hardware through them |
| CRC-16/USB parameters (poly 0x8005, init 0xFFFF, xorout 0xFFFF, reflected; coverage [1:len-3]; big-endian store) | high | Kernel comment + liquidctl crcmod `crc-16-usb` + aquapx; check value 0xB4C8 reproduced computationally in this research |
| Save report `0x02` bytes and "sent after every config write" | high | Constant bytes in kernel driver and aquapx captures |
| `0x03`-without-`0x02` is volatile (not persisted) | medium-high | aquapx states it explicitly (NoSave mode used to avoid EEPROM wear on a live unit); liquidctl corroborates ("work fine without it"); not independently re-verified |
| D5 Next lighting field map + 14-entry effect table | high | 21 public captures + live-verified implementation + independent write-up (liquidctl #922) |
| Hue scale 1536/360°, HSV colour model | high | Same evidence chain |
| High Flow Next block/record layout and layer gotchas | medium-high | Single live reverse-engineering, self-published with explicit method; no captures to cross-check |
| Quadro brightness `0x1CA` / off `0x1CC` | medium | Single hexpat from one captured unit; consistent with its capture files |
| Quadro config length 961 vs 1025 bytes | low-medium | Two sources disagree; the shorter length is the one proven on hardware by kernel/liquidctl |
| Octo / Farbwerk 360 / Farbwerk / Aquaero lighting unmapped | high (negative) | No public source maps them; liquidctl/OpenRGB/aquapx/leoratte all stop short |
| No volatile per-LED path exists on any Aqua Computer device | medium-high (negative) | Consistent across all sources; only speculation places per-LED addressing on the undocumented vendor interface |
| Leakshield has no lighting | medium | Kernel/liquidctl sensor-only + one forum report; absence of evidence |
| 200 ms pacing and concurrency wedging | high | Kernel constant + liquidctl sleep + aquapx hardware incident |

Nothing in this file has been tested on hardware by the author.

## Implementation recommendation

- **Not suitable for the generic data-driven HID colour-template pack.** Every lighting change
  is a read-modify-write of a 682-1666-byte CRC-checked config report that *also* carries fan
  and pump curves; a template engine cannot safely express that. Build real drivers.
- **Real code needed (recommended order):**
  1. **D5 Next** (`0c70:f00e`) — feature-report driver: GET `0x03` (809 B) → mandatory CRC
     self-check → patch offsets 237/663/706/708 (+239 for on/off) → CRC recompute → SET `0x03`.
     Colour model is HSV, so the driver converts RGB→HSV internally. Map the 14 decoded effects
     onto Lightsmith hardware modes; expose only the colour-less ones as effects. Never send
     `0x02` in normal operation; write ≤ once per user action, not per animation frame (the
     store is flash-backed even when volatile).
  2. **High Flow Next** (`0c70:f012`) — same driver shape with the 48-record block/record
     writer (hue+sat+value into all records, two layers, scale per-record value).
  3. **Quadro** (`0c70:f00d`) — brightness/on-off only, exposed as a device property rather
     than a colour channel.
- **Sensors**: the status reports make every device a strong `get_properties` source
  (temperatures, fan RPM/power/voltage/current, flow, pressures, voltages, firmware, serial,
  power cycles) with the offsets above — separate workstream from lighting, no writes involved.
- **Mandatory safety rules for any Aqua Computer driver**: re-read and CRC-verify the config
  before every write (never write a cached config); serialize all feature-report access behind
  one mutex per device; keep ≥200 ms between config operations; patch only documented offsets;
  refuse to write if the read CRC fails (layout mismatch = refuse, as aquapx does); never write
  fan-curve regions from Lightsmith's lighting path; never send the save report automatically.
- **Do not implement**: per-LED writes anywhere (undocumented), Octo/Farbwerk/Farbwerk 360/
  Aquaero lighting (nothing to implement against), Leakshield lighting (none exists per public
  sources), and any write to the D5 Next's WinUSB vendor interface (undocumented).
