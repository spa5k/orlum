# Glorious protocol notes

Glorious hardware spans two protocol worlds. The mice that open-source projects actually support — Model O / O- / D / D- wired and their Wireless variants — are Sinowealth-based and use a documented HID feature-report "configuration blob" protocol (wired) and a three-packet mode protocol (wireless); both are well understood from OpenRGB and libratbag and are the best implementation targets. The GMMK keyboards are the opposite: stock firmware (GMMK 1, GMMK Pro, GMMK 2, GMMK 3) is proprietary and has no published host protocol; the useful path is QMK + VIA firmware, which Glorious itself supports/recommends for the GMMK Pro and which exists for the GMMK 2 — once flashed, those boards behave exactly like the QMK/VIA family in [qmk-via.md](qmk-via.md). Nothing here was tested on hardware.

## Sources

| Source | URL | Licence / SPDX | Used for |
| --- | --- | --- | --- |
| OpenRGB `Controllers/SinowealthController/SinowealthController/SinowealthController.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/SinowealthController/SinowealthController/SinowealthController.cpp | `SPDX-License-Identifier: GPL-2.0-or-later` | Wired mouse config-blob protocol: read command `05 11`, write flag `0x7B` at offset 3, per-mode field offsets, 50 ms post-write wait |
| OpenRGB `Controllers/SinowealthController/SinowealthController/SinowealthController.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Report sizes (config 520, command 6), mode/speed/brightness/direction enums |
| OpenRGB `Controllers/SinowealthController/SinowealthControllerDetect.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | VID `0x258A`, all Glorious PIDs, usage page `0xFF00`, detection probe `05 11 00 00 00 00` + feature report `0x04` of 520 bytes |
| OpenRGB `Controllers/SinowealthController/SinowealthController/RGBController_Sinowealth.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Mode list exposed (single LED zone) |
| OpenRGB `Controllers/SinowealthController/SinowealthGMOWController/SinowealthGMOWController.cpp` / `.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Model O/D Wireless protocol: 65-byte feature reports, three-packet sequence, mode ids, speed/brightness scales |
| libratbag `src/driver-sinowealth.c` | https://github.com/libratbag/libratbag/blob/master/src/driver-sinowealth.c | MIT (per-file header: "Permission is hereby granted, free of charge...") | Complete config-blob field layout (sensor, report rate, DPI slots, per-effect blocks), command table incl. debounce/LOD/DFU, DPI encodings, colour-order RGB vs RBG per device, poll-rate map, 3 profiles |
| Glorious Model O Software v1.0.9 `app/Cfg.ini` (downloaded, see Vendor software) | https://downloads.gloriousgamingservices.com/download/ModelO_1-0-9.zip | vendor data (facts only) | VID/PID/sensor table (`VID=0x258A`, `PID=0x0036`, `Sensor=0x3360`), default DPI list, effect table, colour-order hint `RGBIndex=0,2,1` |
| VIA keyboards repo, `src/gmmk/` and `v3/gmmk/` | https://github.com/the-via/keyboards | GPL-3.0-or-later | GMMK Pro / GMMK 2 / GMMK Numpad QMK VID:PID pairs and lighting menus |
| Glorious support & guides (web pages) | https://www.gloriousgaming.com/blogs/guides-resources/step-by-step-guide-to-configuring-your-gmmk-pro-using-via and https://glorious.ladesk.com/385785-GMMK-PRO---Reverting-to-default-Glorious-CORE-Firmware | vendor pages (facts) | GMMK Pro: official VIA/QMK flashing path, Glorious CORE `.bin` revert files, Rev 1 (fw v0045) vs Rev 2 (fw v0008) |
| GMMK Numpad product guide | https://gloriousgaming.com/en-eu/pages/guide-numpad | vendor page (facts) | GMMK Numpad is "fully compatible with QMK Firmware" |

OpenRGB files relied on: all six listed above are **GPL-2.0-or-later**. (Other files in the same `SinowealthController` folder — the ZUOYA/Genesis/FL·ESports keyboard sub-controllers — carry **no SPDX tag** and were not used.)

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Glorious Model O / O- (wired) | mouse | 258a:0036 | HID feature reports, usage page 0xFF00, 3 collections | sinowealth_blob | OpenRGB detect + libratbag + vendor Cfg.ini |
| Glorious Model D / D- (wired) | mouse | 258a:0033 | HID feature reports, usage page 0xFF00 | sinowealth_blob | OpenRGB detect + libratbag |
| Everest GT-100 RGB (same platform) | mouse | 258a:0029 | HID feature reports, usage page 0xFF00 | sinowealth_blob | OpenRGB detect |
| Glorious Model O / O- Wireless (dongle) | mouse | 258a:2022 | HID feature reports, interface 1 | sinowealth_gmow | OpenRGB detect |
| Glorious Model O / O- Wireless (cable) | mouse | 258a:2011 | HID feature reports, usage page 0x0000 | sinowealth_gmow | OpenRGB detect |
| Glorious Model D / D- Wireless (dongle) | mouse | 258a:2023 | HID feature reports | sinowealth_gmow | OpenRGB detect |
| Glorious Model D / D- Wireless (cable) | mouse | 258a:2012 | HID feature reports, usage page 0x0000 | sinowealth_gmow | OpenRGB detect |
| GMMK Pro (QMK firmware) | keyboard | 320f:5044 | USB HID (VIA raw HID) | QMK VIA (VIA def has no lighting menu) | VIA keyboards repo |
| GMMK 2 65 ANSI (QMK firmware) | keyboard | 320f:5045 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| GMMK 2 65 ISO (QMK firmware) | keyboard | 320f:504a | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| GMMK 2 96 ANSI (QMK firmware) | keyboard | 320f:504b | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| GMMK 2 96 ISO (QMK firmware) | keyboard | 320f:505a | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| GMMK Numpad (QMK firmware) | keyboard | 320f:5088 | USB HID (VIA raw HID) | QMK VIA | VIA keyboards repo |
| GMMK 1 (stock) | keyboard | not confirmed | USB HID (proprietary) | gmmk_stock (unpublished) | — (row kept for family clarity; PID deliberately omitted) |

Not listed: Model I / I2 / H / D2 / BAMF wireless and other current CORE-era devices — no open-source protocol documentation found and no confirmed PIDs; the GMMK 3 (Westberry WB32FQ95 MCU, vendor QMK branch, community "gmmk3linux" project) — VIA definition not present in the snapshot used.

## Protocol families

### 1. `sinowealth_blob` — Model O/O-, D/D- wired (and Everest GT-100)

A read-modify-write configuration blob over HID feature reports. The mouse exposes several top-level collections sharing usage page `0xFF00`; OpenRGB opens **two** handles ("cmd" and "data") and must claim all collections on that interface.

Identification: send feature report `05 11 00 00 00 00` (6 bytes), then read feature report id `0x04` with a 520-byte buffer — success identifies the platform.

**Reports**

| Report id | Size (bytes) | Direction | Purpose |
| --- | --- | --- | --- |
| `0x04` | 520 (167 meaningful, ≥123 required; "short" mice 123, "long" mice 137-167) | in (get) / out (set) | Configuration blob |
| `0x05` | 6 | out (feature) | Command channel |

**Command report** (`0x05`, 6 bytes: `[05, cmd, p0, p1, p2, p3]`):

| Command | Meaning |
| --- | --- |
| `01` | Firmware version (reply: ASCII version string starts at byte 2 of the 520-byte/6-byte readback) |
| `02` / `02 n` | Query active profile / switch to profile n+1 |
| `11` / `21` / `31` | Select config of profile 1/2/3 for the following `0x04` read |
| `12` / `22` / `32` | Select button-remap table (88 bytes, report id `0x04`) of profile 1/2/3 |
| `1a` | Debounce time (works only on devices with the long 137-byte config; valid 4-16 ms in 2 ms steps) |
| `1b` | Angle snapping + lift-off distance (only on `CONFIG_LONG` devices, report id `0x06`) |
| `30` | Macro data upload (515-byte payload) |
| `75` | Enter DFU/bootloader mode (never send) |

**Configuration blob** (report id `0x04`, offsets into the 520-byte report; packed):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0x00 | 1 | Report id (`0x04`, or `0x06` on CONFIG_LONG devices) |
| 0x01 | 1 | Profile config command echo (`0x11`/`0x21`/`0x31`) |
| 0x02 | 1 | Unknown |
| 0x03 | 1 | **Write flag**: `0x00` = read; on write: config_size − 8 (e.g. `0x7B` for a 131-byte config; OpenRGB uses `0x7B`) |
| 0x04-0x08 | 5 | Unknown |
| 0x09 | 1 | Sensor id (`0x06` PMW3360, `0x08` PMW3212, plus PMW3327/PAW3325/PMW3389 codes) |
| 0x0A | 1 | Low nibble: polling rate (`1`=125 Hz, `2`=250, `3`=500, `4`=1000); high nibble: flags (bit 3 `0b1000` = X/Y DPI independent) |
| 0x0B | 1 | Low nibble: active DPI slot (1-based); high nibble: DPI slot count (up to 8) |
| 0x0C | 1 | Disabled-DPI-slot bitmask (bit set = disabled) |
| 0x0D-0x1C | 16 | 8 DPI slots: either `u8[8]` (shared X/Y) or `u8[16]` as (X,Y) pairs. DPI encoding: `raw = DPI/100`, minus 1 on PMW3327/3360/PAW3325 sensors (so 800 DPI = `0x04` on a 3360) |
| 0x1D-0x34 | 24 | Per-slot colour, 3 bytes each (DPI indicator LED) |
| 0x35 | 1 | Active effect id (see table) |
| 0x36 | 1 | Rainbow mode: `(brightness<<4) | speed` |
| 0x37 | 1 | Rainbow direction (`0x00` down, `0x01` up) |
| 0x38 | 1 | Static ("single") mode byte |
| 0x39-0x3B | 3 | Static colour (device-dependent order, see below) |
| 0x3C | 1 | Breathing7 mode byte |
| 0x3D | 1 | Breathing7 colour count (OpenRGB writes `0x07`) |
| 0x3E-0x52 | 21 | Breathing7 colours, 7 × 3 bytes |
| 0x53 | 1 | Tail mode byte |
| 0x54 | 1 | Spectrum-cycle mode byte (libratbag labels this block "breathing") |
| 0x55 | 1 | Constant-colour mode byte |
| 0x56-0x67 | 18 | Constant-colour per-LED colours, 6 × 3 bytes |
| 0x68-0x73 | 12 | Unknown |
| 0x74 | 1 | Rave mode byte |
| 0x75-0x7A | 6 | Rave colours, 2 × 3 bytes |
| 0x7B | 1 | Random mode byte |
| 0x7C | 1 | Wave mode byte |
| 0x7D | 1 | Breathing1 (single-colour breathing) mode byte |
| 0x7E-0x80 | 3 | Breathing1 colour |
| 0x81 | 1 | Lift-off distance (`0x01`=2 mm, `0x02`=3 mm; `0xFF` = set via command `0x1b` — never overwrite `0xFF`) |
| 0x82 | 1 | Unknown |
| 0x83-0xA6 | 36 | Unknown (long-config tail) |

Mode-byte encoding: high nibble brightness (0x1/0x2/0x3/0x4), low nibble speed (0x1/0x2/0x3).

Effect ids at 0x35: `0x01` rainbow, `0x02` static colour, `0x03` spectrum breathing (7 colours), `0x04` tail, `0x05` spectrum cycle, `0x06` constant colour (per-LED, not in vendor software), `0x07` rave, `0x08` random (not in vendor software), `0x09` wave, `0x0A` breathing (1 colour), `0xFF` no-LED devices.

- Colour byte order: **device-dependent RGB or RBG**. libratbag defaults to RBG (byte0=R, byte1=B, byte2=G) unless the device database says RGB; the vendor `Cfg.ini` for Model O has `RGBIndex=0,2,1`, which is consistent with RBG. This is the classic "Glorious colours look swapped" trap.
- Checksum: none.
- Keep-alive: none. After a write, **wait ≥50 ms** before the next read: reads immediately after a write return zeros from offset 0x2C onward, and writing those zeros back corrupts the config.
- **Save to flash:** the blob write updates the active profile in the mouse; no explicit save command is known (libratbag and OpenRGB just write the blob). Whether/when the mouse commits it to non-volatile storage is unverified — treat every blob write as potentially persistent and always write back the blob read at open. Commands `0x75` (DFU) and `0x30` (macro upload) must never be sent.
- Non-lighting features: DPI slots/counts/colours (blob), polling rate (blob), debounce (cmd `0x1a`), LOD and angle snapping (cmd `0x1b`), profiles (cmd `02`), firmware version (cmd `01`), button remap (report via `0x12`-`0x32`, 88 bytes).

Sequence to set one static colour: read blob (`05 11` on cmd handle → get `0x04` 520 B on data handle) → set `blob[3] = 0x7B`, `blob[6] = 0`, `blob[0x35] = 0x02`, `blob[0x38] = (bright<<4)`, colour at `0x39-0x3B` (R, B, G on RBG devices) → send feature report `0x04` (520 B) → sleep 50 ms.

Per-LED direct colours: **not available** — the platform exposes one abstract LED zone (OpenRGB creates a single LED); the "constant colour" effect (0x06) writes up to 6 per-LED colours at 0x56-0x67 and is the closest thing, but it is not exposed by the vendor software and its per-LED semantics (which LED is which) are unverified.

### 2. `sinowealth_gmow` — Model O/D Wireless (dongle `2022`/`2023`, cable `2011`/`2012`)

Also HID **feature reports**, but 65-byte buffers (report id byte `0x00` + 64 bytes) on a single handle; no blob. Three packets per update, each preceded by a 50 ms sleep:

1. **Mode packet**: `buf[3]=0x02, buf[5]=0x02, buf[7]=0x01, buf[8]=0xFF`, then:
   - `buf[9]` = effect id,
   - `buf[4]` = payload length code: `0x05` for simple effects, `n*3+5` for multi-colour effects,
   - `buf[0x0B]` = speed,
   - `buf[0x0C] = 0xFF` marks spectrum cycle,
   - colours start at `buf[0x0C]` as R, G, B triples (pure black is rewritten as `01 00 00` — the device treats black as off).

2. **Wired brightness packet**: `buf[3..6]=0x02, buf[7]=0x01`, `buf[8]` = brightness (0x00-0xFF).
3. **Wireless ("less") brightness packet**: same as 2 but `buf[7]=0x00`.

Effect ids: `0x00` off, `0x01` rainbow wave, `0x02` spectrum cycle, `0x03` custom breathing (up to 7 colours), `0x04` static, `0x05` breathing (1 colour), `0x06` tail, `0x07` rave (2 colours), `0x08` wave.

Speed scale (wireless): 0x01 fastest → 0x14 slowest (OpenRGB maps min 0x14 / mid 0x0B / max 0x01).

- Colour byte order: **RGB**.
- Checksum: none. Keep-alive: none.
- **Save to flash:** none of these packets is documented as persistent; the vendor app writes the same way. Treat as volatile but unverified.
- Non-lighting: firmware version via feature `[04]=0x03, [06]=0x81` (reply bytes 7-10 as `d.d.d.d`); battery level / polling rate of the wireless pair is not covered by the OpenRGB driver.

### 3. GMMK keyboards — stock vs QMK

**Stock firmware (GMMK 1, GMMK Pro, GMMK 2, GMMK 3): proprietary, no public protocol.** No OpenRGB controller, no libratbag driver, no published capture. The GMMK 1 editor ships an `OemDrv.exe`-style engine (see Vendor software) but no device database was recoverable from it. Do not target stock GMMK.

**QMK firmware path (documented by Glorious themselves for the GMMK Pro):**

- GMMK Pro: Glorious publishes a step-by-step VIA guide and official "Glorious CORE compatibility" `.bin` revert files (Rev 1 = fw v0045, Rev 2 = fw v0008). Bootloader: STM32 DFU (hold Esc on QMK firmware, `Space+B` or `Fn+\`/`Fn+Backspace` to enter). Once flashed, the board is a normal QMK device; the VIA definition exists (`320f:5044`) but declares **no lighting menu** — lighting must be controlled by other means (e.g. QMK rgb_matrix through a custom menu, or keycodes), so VIA-based lighting is not guaranteed on this model.
- GMMK 2: VIA definitions exist for all four variants (`320f:5045/504a/504b/505a`) with `qmk_rgblight`; community flashing guides exist (QMK Toolbox, `Space+B` into bootloader). When QMK/VIA firmware is installed, lighting = the standard VIA rgblight channel 2 (underglow-style HSV) — see [qmk-via.md](qmk-via.md).
- GMMK Numpad: marketed as "fully compatible with QMK Firmware", VIA def `320f:5088`.
- GMMK 1: rev 2/3 boards can take SonixQMK (community); stock has no protocol.

VIA protocol summary (identical to [qmk-via.md](qmk-via.md)): usage page `0xFF60`/usage `0x61`, 32-byte reports, channels 2/3 for lighting, all writes `*_noeeprom` (volatile), command `0x09` = EEPROM save (**never send**).

## Vendor software

- **Glorious Model O Software v1.0.9** — downloaded `ModelO_1-0-9.zip` (2,564,553 bytes) from `https://downloads.gloriousgamingservices.com/download/ModelO_1-0-9.zip` (official Glorious downloads domain). Contains a firmware updater exe and `02 SOFTWARE/Glorious_Software_Setup_V1.0.9.exe` (Inno Setup, extracted statically with innoextract — never run). Installed layout: `app/OemDrv.exe` (2,450,944 B, the actual driver engine), `app/Cfg.ini` (device database: `[MS] VID=0x258A PID=0x0036 Sensor=0x3360`, 6 default DPIs 400-10000, per-slot colours, `LedOpt1..9` effect table with RGB triples, `RGBIndex=0,2,1`, `PSD=0x56,0x31,0x30,0x33`), `app/text.xml` (UI strings; web link pcgamingrace.com), `InitSetup.dll`, `Lowerdev.dll`, `MenuEx.dll`, `skins/` PNG skin assets. **No redistributable SDK DLL with documented exports** was found; the protocol lives inside `OemDrv.exe` (not analysed beyond data files per the brief's no-disassembly rule).
- **Glorious CORE 2.1.24** — downloaded `GloriousCORE_2.1.24_Setup.zip` (391,185,769 bytes) from `https://gloriouscore.nyc3.digitaloceanspaces.com/CORE2/app/GloriousCORE_2.1.24_Setup.zip` (official CDN link on gloriousgaming.com). Inno Setup loader ("This installation was built with Inno Setup", CompanyName "Glorious, LLC"); **extraction failed** with the available innoextract (2020, "Unexpected setup loader revision: 2") and 7-Zip shows only the PE loader — the compressed payload is inaccessible with the provided tools. The downloaded files were deleted after the failure. CORE is the vendor app for all current devices (Model O Wireless, Model I, GMMK 2/3); macOS build `GloriousCore21.dmg` also exists.
- **GMMK 1 keyboard editor** — downloaded `GMMK1 FS ANSI software.zip` (4,704,801 bytes, official domain) containing `GMMK Keyboard Editor.exe` (5,434,300 B); PE with InstallShield/WiX markers, **not unpackable** with 7-Zip or the available innoextract. Skipped per the brief.
- Legacy download index (all on `downloads.gloriousgamingservices.com`): `GloriousCore.zip` (CORE v1), per-layout GMMK 1 software zips (Compact/TKL/FS × ANSI/ISO), `ModelD_1-0-3.zip`, `GloriousPairingUtility.zip`.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| `sinowealth_blob` report ids, sizes, command set, field offsets | High | Two independent GPL/MIT implementations (OpenRGB, libratbag) agree, plus vendor Cfg.ini corroboration |
| Write flag = config_size − 8 (`0x7B`) and 50 ms post-write wait | High | Explicit in both code bases (OpenRGB comment documents the zero-return bug) |
| Colour order is RBG on Model O/D wired (not RGB) | Medium-High | libratbag default + vendor `RGBIndex=0,2,1`; per-device exceptions exist in libratbag's database |
| Effect ids and per-mode parameter offsets | High | Identical tables in OpenRGB and libratbag |
| `sinowealth_gmow` three-packet layout and mode ids | Medium-High | OpenRGB-only implementation; thesilanator's driver is widely used but no second source |
| No explicit flash-save command exists on Sinowealth mice | Medium | Neither project sends one; persistence behaviour unverified on hardware |
| GMMK Pro/2 VIA PIDs and lighting menus | High | VIA keyboards repo (the data VIA uses) |
| GMMK Pro VIA def has no lighting menu | High | `src/gmmk/pro/gmmk_pro.json` says `"none"` |
| Stock GMMK firmware protocol unknown | High | No public implementation exists (absence of evidence, actively searched) |
| Newer CORE-era mice (Model I etc.) unsupported | Medium | Not found in any open-source project; may exist somewhere unindexed |

## Implementation recommendation

- **Data-driven HID pack candidates:** the `sinowealth_blob` protocol is almost ideal for a Lightsmith "protocol pack": fixed 520-byte feature-report template, colour bytes at fixed offsets (0x39-0x3B, 0x3E-0x52, 0x56-0x67, 0x75-0x7A), per-mode mode bytes, no checksum, no keep-alive. Required beyond plain templates: the read-modify-write cycle (read blob, patch, write), the 50 ms post-write wait, and the configurable R/B/G byte order. One pack covers Model O/O-, D/D- (two PIDs) and Everest GT-100.
- **Real code, small:** `sinowealth_gmow` (three fixed 65-byte feature reports per frame, brightness scaling, black→1 clamp) — a compact driver, still template-friendly but with enough sequencing logic to prefer code.
- **Reuse VIA driver:** GMMK 2 / Numpad after the user flashes QMK+VIA (VIA def `qmk_rgblight`); GMMK Pro once it has QMK (but expect no lighting menu — verify per unit). Nothing new to write beyond [qmk-via.md](qmk-via.md).
- **Avoid:** stock GMMK keyboards (no protocol), DFU command `0x75`, macro command `0x30`, and never write a blob that was not fully read from the device first (the zero-blob incident class).

## Corrections found while writing the packs (round 3)

Checked against OpenRGB `fbe93df29f3362c0b9b787700989ee6106deb1b6` and libratbag
`f77322f9c8fa3d6ef27685628a5bed8080954ac9` while looking for Glorious protocol packs. Where
this section and the text above disagree, this section wins. No Glorious device got a pack.

- Model O / O- Wireless and Model D / D- Wireless (`SinowealthGMOWController`): every mode of
  OpenRGB's controller carries `MODE_FLAG_AUTOMATIC_SAVE` and the device table says
  `@save :white_check_mark:`, so the three 65-byte feature reports (mode, wired brightness,
  wireless brightness) are saved by the mouse. That contradicts "treat as volatile" above; the
  family has no known volatile colour path. The reports would fit fixed templates otherwise.
- The detector does not use "interface 1" or "usage page 0x0000" for the wireless mice: the
  dongle ids `2022` / `2023` are matched by usage 1 on any usage page, the cable ids `2011` /
  `2012` by usage 0.
- Wired Model O / O-, Model D / D- (`SinowealthController`): `SetMode` copies the 167
  configuration bytes read earlier, patches the lighting fields and writes the whole report
  with the write flag `0x7B` (a read-modify-write that also carries DPI, polling rate and
  lift-off distance); the detector needs three collections with usage page `0xFF00` and opens
  two of them. `258a:0029` (Everest GT-100) shares the driver but is not a Glorious device.
