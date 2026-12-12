# Deepcool protocol notes

Deepcool's USB-attachable hardware falls into two groups. The first and by far the
best-documented is the **DIGITAL display family** (AK/LS/AG/CH/LD/LP/LQ/MYSTIQUE/ASSASSIN coolers
and CH-series cases, VID `3633`, plus the CH510 MESH DIGITAL case at VID `34d3`): 64-byte HID
output reports that push numeric or bitmap frame data to a small on-device display, mostly with a
trailing sum-checksum. Several display variants exist, but all are simple fixed-layout frames and
map perfectly onto a data-driven protocol pack. The second group — RGB lighting controllers and
the older Castle/Captain AIO coolers — has **no public protocol documentation** in any of the
consulted open-source projects: DeepCool's RGB fans, strips and the GH-01/A-RGB hubs are plain 5 V
or 12 V analogue ARGB/RGB accessories (motherboard header or button-controlled hub, no USB), and
neither liquidctl nor OpenRGB implements any Deepcool device (`grep` for "deepcool"/"3633" across
both trees returns nothing). Recommended priority: the AK/LS-style numeric displays (largest
installed base), then the LQ/G2 telemetry displays, then CH510 text protocol; skip the analogue
RGB ecosystem entirely.

## Sources

Open-source code (fetched from GitHub raw URLs in this session; file contents read directly):

- Nortank12/deepcool-digital-linux — https://github.com/Nortank12/deepcool-digital-linux — GPL-3.0
  (repo licence file). Primary source for every display protocol below. Files used:
  - `device-list/README.md` — VID/PID/model table (VID 13875 decimal = `0x3633`; 13523 = `0x34d3`)
  - `device-list/tables/ak-series.md`, `ls-series.md`, `lq-series.md`, `mystique-series.md`
  - `src/devices/ak_series.rs` — AK DIGITAL / SE display frame
  - `src/devices/ls_series.rs` — LS520/LS720 SE DIGITAL (same frame family as AK)
  - `src/devices/ch_series.rs` — CH560/CH360 DIGITAL, MORPHEUS (dual-display variant)
  - `src/devices/ch_series_gen2.rs` — CH170/CH270/CH690 DIGITAL (referenced via device list)
  - `src/devices/ch510.rs` — CH510 MESH DIGITAL ASCII protocol
  - `src/devices/lq_series.rs` — LQ240/LQ360, ASSASSIN IV VC VISION, AK G2 NYX full-telemetry frame
  - `src/devices/ld_series.rs` — LD240/LD360 telemetry frame with init sequence
  - `src/devices/lp_series.rs` — LP240/LP360 14x14 dot-matrix frame
  - `src/devices/ag_series.rs` — AG300/AG400/AG500/AG620 DIGITAL two-digit frame
  - `src/devices/ak400_pro.rs`, `src/devices/ak620_pro.rs` — AK DIGITAL PRO frame
- aSel1x/deepcool-digital-windows — https://github.com/aSel1x/deepcool-digital-windows — GPL-3.0.
  Fork of the above adding MYSTIQUE-series work; used only as a cross-reference (same device list).
- Algorithm0/deepcool-digital-info — https://github.com/Algorithm0/deepcool-digital-info — MIT.
  Python implementation of the AK-series frame (`devices.json5`, `deepcool-digital-info.py`);
  confirms the same `0x10`-report-id layout.
- samehfido/DeepCool-AK400-digital-cooler — https://github.com/samehfido/DeepCool-AK400-digital-cooler
  (licence not checked) — C# implementation confirming AK400 mode bytes (19 °C / 35 °F / 76 usage)
  and digit packing.
- mymymy1303/qt-deepcool — https://github.com/mymymy1303/qt-deepcool (licence not checked) —
  `deepcooldevice.cpp` VID/PID-to-name mapping table (used as cross-check for PID semantics).
- liquidctl (https://github.com/liquidctl/liquidctl, GPL-3.0-or-later, local clone
  `D:\LightsmithRE\_src\liquidctl` @ `292dc561361cfbc0cdee155c26662131fe160989`) and OpenRGB
  (https://gitlab.com/CalcProgrammer1/OpenRGB, local clone `D:\LightsmithRE\_src\OpenRGB` @
  `fbe93df29f3362c0b9b787700989ee6106deb1b6`) — searched for Deepcool/Castle/Captain/3633: **no
  Deepcool device is implemented in either project** (relevant negative result). liquidctl's
  `asetek.py` documents the generic Asetek 690LC USBXpress protocol (`2433:b200` — Corsair/EVGA/
  NZXT rebrands only), which the brief's Castle/Captain hint alludes to, but no source ties any
  Deepcool USB id to it.
- Web pages:
  - https://www.deepcool.com/downloadpage/Entrance.shtml — official download centre (DeepCreative
    version history, sizes)
  - https://deepcool.com/download/DeepCool_DIGITAL_Setup.zip — official DIGITAL product setup
    (downloaded)
  - https://downloads.deepcool.com/ — official DeepCreative host
  - https://github.com/Nortank12/deepcool-digital-linux/issues/90 — `lsusb`/hid output for
    `3633:0001` confirming report id `0x10` traffic
- Vendor app (static inspection only, no execution): DeepCool Digital 1.1.7 installer contents —
  `resources/app.asar` → `main.js` (device table `deviceList`, report senders `sendReport001`..
  `sendReport006`). Used to confirm frame layouts, report-family names (`rp001`-`rp006`), the
  `2e3c:4382` CH560 variant id, and the HWiNFO sensor SDK dependency.

## Device table

VID `3633` is registered to DeepCool; PIDs are small sequential integers. "Display protocol" refers
to the families in the next section.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| AK400 DIGITAL / AK400 DIGITAL SE | cooler | 3633:0001 | HID (64-byte output) | AK numeric | deepcool-digital-linux device-list + ak_series.rs |
| AK620 DIGITAL / AK620 DIGITAL SE | cooler | 3633:0002 | HID | AK numeric | device-list + ak_series.rs |
| AK500 DIGITAL | cooler | 3633:0003 | HID | AK numeric | device-list + ak_series.rs |
| AK500S DIGITAL / AK500S DIGITAL SE | cooler | 3633:0004 | HID | AK numeric | device-list + ak_series.rs |
| CH560 DIGITAL (case) | other | 3633:0005 | HID | CH dual numeric | device-list + ch_series.rs |
| CH560 DIGITAL (case, variant USB id) | other | 2e3c:4382 | HID | CH dual numeric | DeepCool Digital app device table (main.js, vid 11836 / pid 17282) |
| LS520 SE DIGITAL / LS720 SE DIGITAL | cooler | 3633:0006 | HID | LS numeric (AK layout) | device-list + ls_series.md/ls_series.rs |
| MORPHEUS | cooler | 3633:0007 | HID | CH dual numeric | device-list (mapped to ch-series table) |
| AG300/AG400/AG500/AG620 DIGITAL | cooler | 3633:0008 | HID | AG two-digit | device-list + ag_series.rs |
| MYSTIQUE 240 / MYSTIQUE 360 | cooler | 3633:0009 | HID | unknown (reverse engineering in progress) | device-list (mystique table empty) |
| LD240 / LD360 | cooler | 3633:000a | HID | LD telemetry | device-list + ld_series.rs |
| LP240 / LP360 | cooler | 3633:000c | HID | LP dot-matrix | device-list + lp_series.rs |
| LQ240 / LQ360 | cooler | 3633:000d | HID | LQ telemetry | device-list + lq_series.rs/lq-series.md |
| ASSASSIN IV VC VISION | cooler | 3633:000f | HID | LQ telemetry | device-list (mapped to lq-series table) |
| AK400 DIGITAL PRO | cooler | 3633:0010 | HID | AK PRO telemetry | device-list + ak400_pro.rs |
| AK500 DIGITAL PRO | cooler | 3633:0011 | HID | AK PRO telemetry | device-list + ak620_pro.rs |
| AK620 DIGITAL PRO | cooler | 3633:0012 | HID | AK PRO telemetry | device-list + ak620_pro.rs |
| CH170 DIGITAL (case) | other | 3633:0013 | HID | CH gen2 | device-list (ch-series-gen2 table) |
| CH360 DIGITAL (case) | other | 3633:0015 | HID | CH dual numeric | device-list + ch_series.rs |
| CH270 DIGITAL (case) | other | 3633:0016 | HID | CH gen2 | device-list |
| CH690 DIGITAL (case) | other | 3633:001b | HID | CH gen2 | device-list |
| ASSASSIN IV VC VISION (variant PID) | cooler | 3633:001f | HID | LQ telemetry | device-list |
| AK620 G2 DIGITAL NYX | cooler | 3633:0029 | HID | LQ telemetry (G2) | device-list (mapped to lq-series table) |
| AK700 DIGITAL NYX | cooler | 3633:002a | HID | LQ telemetry (G2) | device-list |
| AK400 G2 DIGITAL NYX | cooler | 3633:002b | HID | LQ telemetry (G2) | device-list |
| AK500 G2 DIGITAL NYX | cooler | 3633:002c | HID | LQ telemetry (G2) | device-list |
| CH510 MESH DIGITAL (case) | other | 34d3:1100 | HID | CH510 ASCII | device-list + ch510.rs |

Deliberately left out: DeepCool's analogue RGB accessories (RGB 100PLUS/200EX/200PRO/350/360
controllers, RGB CONVERTOR, RGB LED strips, GH-01 A-RGB hub, FH-04/FH-10 fan hubs) — they have no
USB interface or no public USB protocol; and the Castle 240EX/280EX, Captain and LE-series AIO
coolers — no open-source USB implementation or USB id documentation could be found in liquidctl,
OpenRGB or any other consulted project (see Confidence).

## Protocol families

All families: USB HID, interrupt out endpoint, **64-byte output reports**, no input/report-id
numbering except where noted, and no reads at all (the devices are write-only displays). None of
them carry lighting data — the pump/fan RGB on these products is a separate 5 V ARGB path.

### 1. AK numeric displays (AK400/500/500S/620 DIGITAL, LS520/LS720 SE DIGITAL)

Frame (64 bytes, offsets 0-based within the report; SE hardware variants omit the report id and
therefore shift every byte by -1 — detected at runtime by the HID product string, e.g. "AK400"
vs "A400"):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` (absent on SE variants) |
| 0x01 | 1 | display mode | `0xaa` (170) = status-bar animation/init frame; `0x13` (19) = temperature °C; `0x23` (35) = temperature °F; `0x4c` (76) = CPU usage |
| 0x02 | 1 | status bar value | 1-10 (usage/10 rounded; floor 1 while in use) |
| 0x03 | 1 | digit: hundreds (`0` = blank) | 0-9 |
| 0x04 | 1 | digit: tens | 0-9 |
| 0x05 | 1 | digit: ones | 0-9 |
| 0x06 | 1 | alarm flag | `1` at/above limit (AK `0x5a`/90 °C or 194 °F; LS `0x55`/85 °C) |
| 0x07..0x3f | 57 | unused (zero) | |

- LS-series DIGITAL (liquid coolers): identical layout; mode `0x4c` switches the display to
  **power** (watts) rather than usage, frame byte-identical. Alarm byte values observed in the
  vendor app: `1` for the °C threshold (90), `2` for the °F threshold (194).
- The official DeepCool Digital app itself (v1.1.7, see Vendor software) sends exactly these frames
  from its `sendReport003`/`sendReport004` functions and names the families `rp003` (AK) and
  `rp004` (LS SE); it opens the HID device, writes one frame and closes it on every cycle,
  confirming there is no persistent session and the display lives on periodic writes.
- Static colour / one value for the whole device: set mode + 3 digit bytes (temperature or usage);
  the display has no per-LED capability at all.
- Colour byte order: n/a (numeric display, no colours).
- Checksum: none. Keep-alive: the host must keep sending frames at ~1 s intervals (the official app
  and every open-source clone loop continuously; a silent bus leaves the display on its last frame
  or blank on SE hardware). Flash/EEPROM: none — everything is volatile display state.
- Init: one frame with mode `0xaa` at startup.

### 2. CH dual numeric displays (CH560/CH360 DIGITAL, MORPHEUS)

Same 64-byte frame and report id `0x10` as AK, but two displays:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x01 | 1 | CPU display mode | `0x13` °C / `0x23` °F / `0x4c` usage |
| 0x02 | 1 | CPU status bar | 1-10 |
| 0x03-0x05 | 3 | CPU digits | hundreds/tens/ones |
| 0x06 | 1 | GPU display mode | same encoding as CPU |
| 0x07 | 1 | GPU status bar | 1-10 |
| 0x08-0x0a | 3 | GPU digits | hundreds/tens/ones |

- Init frame: `0xaa` at offset 1. No checksum; continuous ~1 s resend required.

### 3. LQ telemetry displays (LQ240/LQ360, ASSASSIN IV VC VISION, AK G2 DIGITAL NYX)

Full sensor frame with checksum (device shows power/temperature/usage/frequency, cycled on-device):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01-0x06 | 6 | fixed header | `0x68 0x01 0x08 0x0c 0x01 0x02` (104, 1, 8, 12, 1, 2) |
| 0x07-0x08 | 2 | power consumption, **u16 big-endian** (W) | 0-65535 |
| 0x09 | 1 | temperature unit | `0x00` °C, `0x01` °F |
| 0x0a-0x0d | 4 | temperature, **f32 big-endian** | IEEE-754 |
| 0x0e | 1 | utilization | 0-100 (%) |
| 0x0f-0x10 | 2 | frequency, **u16 big-endian** (MHz) | |
| 0x11 | 1 | checksum | (sum of bytes 0x01..0x10) mod 256 |
| 0x12 | 1 | termination byte | `0x16` (22) |
| 0x13..0x3f | 45 | unused (zero) | |

- Hard-coded device thresholds: warning 80 °C/176 °F, limit 90 °C/194 °F.

### 4. LD telemetry displays (LD240/LD360)

Same checksum/termination scheme as LQ, with an init sequence and a slightly shorter frame:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01-0x03 | 3 | header | `0x68 0x01 0x01` |
| 0x04-0x07 | 4 | init bytes | init frame 1: `0x02 0x03 0x01 0x70` (112), terminator `0x16` at 0x08; init frame 2 (format): `0x02`/`0x00` at 0x05, `0x6f`/`0x6e` at 0x07 (show/hide leading zeros) |
| 0x04-0x07 (data frames) | 4 | header | `0x0b 0x01 0x02 0x05` (11, 1, 2, 5) |
| 0x08-0x09 | 2 | power, u16 big-endian | |
| 0x0a | 1 | temperature unit | `0x00`/`0x01` |
| 0x0b-0x0e | 4 | temperature, f32 big-endian | |
| 0x0f | 1 | utilization | 0-100 |
| 0x10 | 1 | checksum | sum bytes 0x01..0x0f mod 256 |
| 0x11 | 1 | termination byte | `0x16` |

- Device limit: 85 °C / 185 °F.

### 5. AK DIGITAL PRO displays (AK400/500/620 DIGITAL PRO)

Same checksum/termination scheme as LD data frames, fixed header, no init sequence known:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01-0x07 | 7 | fixed header | `0x68 0x01 0x02 0x0b 0x01 0x02 0x05` (104, 1, 2, 11, 1, 2, 5) |
| 0x08-0x09 | 2 | power, u16 BE | |
| 0x0a | 1 | temperature unit | |
| 0x0b-0x0e | 4 | temperature f32 BE | |
| 0x0f | 1 | utilization | |
| 0x10 | 1 | checksum | sum 0x01..0x0f mod 256 |
| 0x11 | 1 | termination | `0x16` |

- Warning 80 °C/176 °F, limit 90 °C/194 °F (hard-coded in device).

### 6. LP dot-matrix displays (LP240/LP360)

Two-digit bitmap display, 14x14 pixel frame with checksum:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01-0x05 | 5 | fixed header | `0x68 0x01 0x05 0x1d 0x01` (104, 1, 5, 29, 1) |
| 0x06-0x21 | 28 | 14x14 bitmap, column-major in two interleaved planes | 14 bytes = odd rows (bits `0x10 0x20 0x40 0x80 0x01 0x02 0x04` = row pairs 0/1..12/13), 14 bytes reversed for even rows |
| 0x22 | 1 | checksum | sum bytes 0x01..0x21 mod 256 |
| 0x23 | 1 | termination | `0x16` |

- Host draws 3x5 digit glyphs and 5x5 unit glyphs (%/°C/°F/W) into the bitmap; rotation (90/180/270)
  supported by transforming the matrix before packing.

### 7. AG two-digit displays (AG300/AG400/AG500/AG620 DIGITAL)

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01 | 1 | mode | `0x13` °C / `0x4c` usage (no Fahrenheit support) |
| 0x02 | 1 | unused | |
| 0x03 | 1 | digit tens (only 2 digits shown; values are clamped to 99 by the official app) | |
| 0x04 | 1 | digit ones | |
| 0x05 | 1 | alarm flag | `1` at >= 90 °C |
| 0x06..0x3f | 58 | unused (zero) | |

### 8. CH510 MESH DIGITAL (34d3:1100) — ASCII protocol

- The HID output reports carry plain ASCII text (zero-padded to 64 bytes):
  `HLXDATA(<usage>,<temperature>,0,0,<C|F>)\r\n`
  e.g. `HLXDATA(37,54.0,0,0,C)\r\n`. Either CPU or GPU values are sent depending on the selected
  source. No report id, no checksum. Continuous resend required.

### 9. MYSTIQUE 240/360 (3633:0009)

- Not yet documented in the open-source project used here (its `mystique-series.md` mapping table
  is a placeholder). Reverse engineering is in progress upstream; excluded from Lightsmith scope
  for now.

## Vendor software

Downloaded (no installation, no execution — static inspection only):

- **DeepCool DIGITAL setup** — `DeepCool_DIGITAL_Setup.zip`, 68,923,553 bytes (~66 MB), from the
  official host `https://deepcool.com/download/DeepCool_DIGITAL_Setup.zip`. Contains one file:
  `deepcool-digitalSetup1.1.7.exe` (68,981,032 bytes, NSIS installer, 2024-05-16).
  - **Correction during research:** an earlier pass inspected a partially downloaded copy (20 MB /
    35 MB carve) that 7-Zip could not open; the complete archive unpacks cleanly. The unpacking
    chain is: NSIS → `$PLUGINSDIR/app-64.7z` (68.4 MB) → Electron app (305 files, ~218 MB
    unpacked, main executable `deepcool-digital.exe`, 136.9 MB).
- Where the device database lives: **a plain JavaScript array inside `resources/app.asar`**
  (`main.js`, extracted with `npx @electron/asar`). The `deviceList` entries map name → decimal
  VID/PID → report family; the families are named `rp001`..`rp006` in the vendor app and correspond
  exactly to the protocol families documented above:
  - `rp001` = CH510 ASCII (`HLXDATA(...)`), device `13523:4352` (`34d3:1100`)
  - `rp002` = CH dual numeric (`rp002` frame above), devices `13875:5`, `13875:21`, `13875:7`, and
    an extra CH560 variant entry `11836:17282` (`2e3c:4382`) that does not appear in the community
    device lists
  - `rp003` = AK numeric, devices `13875:1..4` (`3633:0001-0004`)
  - `rp004` = LS SE numeric, `13875:6` (`3633:0006`)
  - `rp005` = AG two-digit, `13875:8` (`3633:0008`)
  - `rp006` = LD Series, `13875:10` (`3633:000a`)
- Vendor DLLs / SDKs observed in the package (loadable at run time by a third-party program;
  redistribution terms not stated in the package):
  - `HWiNFO32.dll` / `HWiNFO64.dll` (~1.8 MB each, in the app root) — the HWiNFO shared-memory
    sensor SDK, which is the app's sensor data source. HWiNFO's SDK is available separately under
    its own licence from hwinfo.com; a third-party app can read the same shared memory directly.
  - `Microsoft.Win32.TaskScheduler.dll` (+ localized resources, `resources/lib/`) — autostart
    management (open-source .NET library, MIT).
  - `electron-edge-js` / `edge-cs` node modules (`.NET` bridge used for the LD-series report code)
    and `node-hid` for HID access — both MIT-licensed open source.
- No proprietary SDK DLL for device control exists in the package — device writes go through plain
  `node-hid` calls, which is further confirmation that the HID protocol has no authentication or
  handshake beyond the frames documented above.
- **DeepCreative** (DeepCool's current "2nd-gen global control software", successor to
  "DeepCool Digital") — listed at https://www.deepcool.com/downloadpage/Entrance.shtml as version
  1.2.17 (2026-12-03), 419-420 MB, Windows 10/11, hosted at https://downloads.deepcool.com/.
  **Not downloaded**: at 420 MB it would have pushed the total download budget to ~2.1 GB of the
  2.5 GB cap, and its device coverage (the same DIGITAL displays) is already fully documented by
  the GPL-3.0 sources above plus the vendor app inspected here.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| AK/LS numeric frame layout (`0x10` report id, mode bytes 19/35/76/170) | high | Four independent sources agree (deepcool-digital-linux, deepcool-digital-info, DeepCool-AK400-digital-cooler, and the official DeepCool Digital 1.1.7 app's own JS senders) |
| Device table PIDs 1-10 for AK/CH/LS/AG/LD | high | Community device list and the official app's `deviceList` agree |
| SE variants omit the report id (shift by -1) | high | Explicit branch in ak_series.rs, keyed on the HID product string |
| LQ/G2 telemetry frame (header, f32 temp, sum checksum, `0x16` terminator) | high | Implementations + device-list mapping table agree |
| LD/AK-PRO frames | high | Directly from their dedicated Rust modules |
| LP dot-matrix bit packing | medium | Single implementation; the interleaved two-plane packing is intricate but well-commented |
| CH510 ASCII `HLXDATA` protocol | high | Open-source implementation and the vendor app's `sendReport001` agree |
| AG two-digit frame | high | Open-source implementation and the vendor app's `sendReport005` agree |
| CH dual-display frame | high | Open-source implementation and the vendor app's `sendReport002` agree byte-for-byte |
| MYSTIQUE (3633:0009) protocol | low | Explicitly undocumented upstream |
| PID-to-model mapping for PIDs >= 0x0019 | medium | Upstream marks untested entries as possibly incorrect PIDs |
| Deepcool Castle/Captain AIO coolers have no public USB protocol | high (negative claim) | No Deepcool device in liquidctl or OpenRGB; the Asetek 690LC drivers cover only Corsair/EVGA/NZXT USB ids (`1b1c`/`3842`/`1e71`/`2433`); no third-party protocol write-up found |
| DeepCool RGB fans/hubs are analogue ARGB without USB control | medium | Product catalogue (accessory list) plus absence of any USB RGB implementation; individual newer products could differ |
| Displays require ~1 s periodic updates | high | Every open-source implementation loops continuously, and the vendor app itself opens the HID device, writes one frame, and closes it on every cycle |

Nothing in this file has been tested on hardware by the author.

## Implementation recommendation

- **Generic data-driven HID "protocol pack"** — the whole DIGITAL family is an ideal fit: every
  variant is one fixed 64-byte output template with (a) mode/header constants, (b) numeric fields
  (digits, u16 BE, f32 BE), (c) an optional bitmap region, and (d) an optional
  `sum(range) mod 256` checksum plus `0x16` terminator. Suggested pack structure per device:
  `report_id`, `init_frame`, `frame_header`, field list (offset/length/encoding), `checksum_range`,
  `terminator`, `update_interval_ms`.
  - AK/LS numeric (`3633:0001-0004`, `0006`) — trivial; include the SE no-report-id variant flag.
  - LQ/ASSASSIN/G2 telemetry (`3633:000d`, `000f`, `001f`, `0029-002c`) and LD (`000a`) and AK PRO
    (`0010-0012`) — same pack shape with f32/u16 fields + checksum.
  - AG (`0008`) and CH dual numeric (`0005`, `0007`, `0015`) — digit fields only.
  - CH510 (`34d3:1100`) — template with a string payload (`HLXDATA(...)`).
- **Real code needed**:
  - LP dot-matrix (`3633:000c`): a small glyph renderer/packer (14x14 bitmap, interleaved planes)
    — a modest, isolated module.
  - Sensor plumbing (CPU/GPU temperature, usage, power via RAPL, frequency) is Lightsmith-side work
    independent of the protocol.
- **Not recommended**: any Deepcool RGB lighting support (nothing to implement against), and
  Castle/Captain coolers until someone publishes a capture-derived protocol.
