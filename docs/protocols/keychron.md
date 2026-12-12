# Keychron protocol notes

Keychron splits into two very different worlds. The current Q / V / K Pro / K Max / C / S series boards run QMK firmware with VIA support over the standard QMK raw-HID channel (vendor id `3434`), which the existing `qmk_via` driver already speaks (see [qmk-via.md](qmk-via.md)); these are the boards to implement first and the existing driver covers most of the catalogue with no new protocol code. A smaller older world exists: pre-Pro K-series boards (K2/K4/K6/K8 "v1/v2" era) run proprietary Sonix SN32 firmware with no published host protocol, and a handful of optical-switch boards (K3 v2 optical etc.) use a Keychron-specific 64-byte feature-report protocol that OpenRGB reverse engineered and that *does* support per-key direct colours. Nothing in this file was tested on hardware.

## Sources

| Source | URL | Licence / SPDX | Used for |
| --- | --- | --- | --- |
| VIA keyboards definitions repo (local clone of `the-via/keyboards`, commit `9f7d32a` "Add safeguard firmware version") | https://github.com/the-via/keyboards | GPL-3.0-or-later (repo `LICENSE`) | Keychron and other vendors' VIA definitions: names, vendorId, productId, lighting menu classification |
| VIA specification | https://www.caniusevia.com/docs/specification | VIA project (open source) | v3 definition format (`menus`, `id_qmk_*` references) |
| QMK VIA protocol details | see [qmk-via.md](qmk-via.md) sources | GPL-2.0-or-later | Command ids, channels, value ids (not repeated here) |
| OpenRGB `Controllers/KeychronKeyboardController/KeychronKeyboardController.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/KeychronKeyboardController/KeychronKeyboardController.cpp | `SPDX-License-Identifier: GPL-2.0-or-later` | K3-v2-optical feature-report protocol, command table, 18-packet effect-area transaction |
| OpenRGB `Controllers/KeychronKeyboardController/KeychronKeyboardController.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Packet constants, command values, effect mode values |
| OpenRGB `Controllers/KeychronKeyboardController/KeychronKeyboardControllerDetect.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | VID `0x05AC`, PID `0x024F`, interface 0 / usage page 0x0001 / usage 0x0006 detection |
| OpenRGB `Controllers/KeychronKeyboardController/RGBController_KeychronKeyboard.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | LED matrix layouts, LED sequence positions, effect list, `MODE_FLAG_AUTOMATIC_SAVE` |
| SonixQMK documentation FAQ | https://github.com/SonixQMK/SonixDocs/blob/develop/FAQ.md | open source (repo docs) | Non-Pro K series = Sonix SN32 MCUs; community QMK fork; OpenRGB support requires flashing `sn32_master_orgb` firmware with `OPENRGB_ENABLE = YES` |
| SonixQMK firmware fork | https://github.com/SonixQMK/qmk_firmware | GPL-2.0-or-later (QMK fork) | Community firmware for non-Pro K boards (K2, K4 v1/v2, K6, K8, C series, optical switch support) |
| Keychron official QMK fork | https://github.com/Keychron/qmk_firmware | GPL-2.0-or-later (QMK fork) | Keychron publishes board sources (incl. newer K HE / Max boards) in their fork |
| Lightsmith scan script + outputs | `D:\LightsmithRE\qmk\scan_via_keyboards.py` (own work, not in repo) | GPL-3.0-or-later (own) | Definition scan, counts, board table below |

Files relied on that were **not** used for protocol facts: none.

## Device table

VIA-defined Keychron boards (vendor id `3434`). The repo snapshot contains 217 Keychron definitions covering 129 distinct VID:PID pairs; every RGB-capable pair is listed. PID pattern: `+0 RGB` / `+3 White` / `+1 ISO` / `+2 JIS` variants within a series block.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Keychron Q1 V1 ANSI/ISO (+Knob) | keyboard | 3434:0100-0103 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q1 V2 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0106-010b | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q2 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0110-0115 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q3 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0120-0125 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q0 / Q0 Plus (numpad) | keyboard | 3434:0130, 3434:0131 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q4 ANSI/ISO | keyboard | 3434:0140, 3434:0142 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q5 ANSI/ISO (+Knob) | keyboard | 3434:0150-0153 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q6 ANSI/ISO (+Knob) | keyboard | 3434:0160-0163 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q7 ANSI/ISO | keyboard | 3434:0170, 3434:0172 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q8 ANSI/ISO (+Knob) | keyboard | 3434:0180-0183 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q9 ANSI/ISO (+Knob), Q9 Plus | keyboard | 3434:0190-0194 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q10 ANSI/ISO Knob | keyboard | 3434:01a1, 3434:01a3 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q65 | keyboard | 3434:01b1 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q60 | keyboard | 3434:01c0 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q12 ANSI/ISO Knob | keyboard | 3434:01d1, 3434:01d3 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron Q11 ANSI/ISO Knob | keyboard | 3434:01e0, 3434:01e1 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V1 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0310-0315 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V2 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0320-0325 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V3 ANSI/ISO/JIS (+Knob) | keyboard | 3434:0330-0335 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V4 ANSI/ISO | keyboard | 3434:0340, 3434:0342 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V5 ANSI/ISO (+Knob) | keyboard | 3434:0350-0353 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V6 ANSI/ISO (+Knob) | keyboard | 3434:0360-0363 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V7 ANSI/ISO | keyboard | 3434:0370, 3434:0372 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V8 ANSI/ISO (+Knob) | keyboard | 3434:0380-0383 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron V10 ANSI/ISO Knob | keyboard | 3434:03a1, 3434:03a3 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron S1 ANSI RGB (White: 0411) | keyboard | 3434:0410 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron C3 Pro ANSI RGB (Red: 0430) | keyboard | 3434:0433 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron C1 Pro ANSI/V2 RGB (White 0513/0519) | keyboard | 3434:0510, 3434:0516 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron C2 Pro ANSI/V2 RGB (White 0523/0529) | keyboard | 3434:0520, 3434:0526 | USB HID (VIA raw HID) | QMK VIA (rgb_matrix) | VIA keyboards repo |
| Keychron K2 Pro ANSI/ISO RGB | keyboard | 3434:0220, 3434:0221 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K3 Pro ANSI/ISO RGB | keyboard | 3434:0230, 3434:0231 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K4 Pro ANSI RGB | keyboard | 3434:0240 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K6 Pro ANSI/ISO/JIS RGB | keyboard | 3434:0260-0262 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K7 Pro ANSI RGB | keyboard | 3434:0270 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K8 Pro ANSI/ISO/JIS RGB | keyboard | 3434:0280-0282 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K10 Pro ANSI RGB | keyboard | 3434:02a0 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron Q1 Pro ANSI/ISO RGB Knob | keyboard | 3434:0610, 3434:0611 | USB HID (VIA raw HID) | QMK VIA (rgblight) | VIA keyboards repo |
| Keychron K3 v2 Optical RGB | keyboard | 05ac:024f | USB HID feature reports, interface 0, usage page 0x0001 usage 0x0006 | Keychron proprietary (`keychron_k3_optical`) | OpenRGB KeychronKeyboardController |

Not listed because no PID could be confirmed: K Pro white-backlight variants (each has a `+3` PID, e.g. `3434:02a3`, defined with no lighting menu), Max-series boards (K2/K4/K6/K8 Max, Q1/Q2 Max, V1/V3 Max — released after this repo snapshot; QMK+VIA out of the box, same VID `3434`, PIDs unverified), K-series HE (hall-effect, Keychron QMK fork only), older non-Pro K2/K4/K6/K8 (Sonix; PIDs not in any source used here), and Keychron mice/input devices.

## Protocol families

### 1. QMK VIA raw HID (`qmk_rgblight` / `qmk_rgb_matrix`) — all `3434:` boards above

Covered in detail by [qmk-via.md](qmk-via.md); only Keychron-specific points are repeated here.

- Transport: USB HID raw-HID top-level collection, usage page `0xFF60`, usage `0x61`, 32-byte output/input reports, no report id (33-byte hidapi buffer with report id `0`).
- Lighting menu per VIA definition: Q-series, V-series, C-series, S1 and Q9 Plus/Q10/Q11/Q12 use `qmk_rgb_matrix` (per-key RGB matrix, VIA channel 3); K Pro and Q1 Pro use `qmk_rgblight` (underglow, channel 2); white-backlight PIDs define no lighting menu at all.
- Colour model: hue/saturation/value via channel value ids 1/2/4; the firmware applies `*_noeeprom` setters, so **nothing Lightsmith sends through VIA persists**. VIA command `0x09` (lighting save) writes to EEPROM and must never be sent.
- Per-key direct colours: **not available** through the standard VIA channels — the standard lighting values are one global HSV colour for effect 1 (solid). True per-key direct on a QMK board requires a custom (channel 0) implementation, which Keychron boards do not define in VIA.
- Keep-alive: none needed.
- Keychron-specific extension: K Pro / Q1 Pro definitions add an `underglowEffects` list (23 named QMK RGB-matrix effect names) used by their custom "next underglow effect" keycodes; it does not change the VIA protocol.

### 2. Keychron proprietary optical protocol (K3 v2 Optical, `05ac:024f`)

Reverse engineered in OpenRGB (all facts below from the GPL-2.0-or-later files listed in Sources).

- Transport: USB HID **feature reports**. Reports are 64 bytes plus a hidapi report-id prefix byte of `0x00` (65-byte buffers). The detection interface is interface 0 with usage page `0x0001` / usage `0x0006` (the boot-keyboard-like collection), unusual for a vendor protocol.
- Every write is followed by a `hid_get_feature_report` read (the device echoes state into feature input) and a 10 ms sleep.
- Packet framing: byte 0 is always the header `0x04`; byte 1 is the command.

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | Header, always `0x04` |
| 1 | 1 | Command |
| 2.. | 15 | Command data (see below) |

Commands (value in byte 1): `0x02` communication end; `0x05` get basic info; `0x10`/`0x11` read/write key definition area; `0x12`/`0x13` read/write LED effect definition area; `0x14`/`0x15` read/write macro area; `0x16`/`0x17` read/write game-mode area; `0x18` turn customization on; `0x19` turn customization off; `0xF0` LED effect start (apply); `0xF1`/`0xF2`/`0xF3` LED sync start/stop; `0xAB` random packet start.

Static colour / full update sequence (the only transaction the OpenRGB driver implements, 19 packets):

1. `04 18` — turn customization on (or `04 19` off when leaving custom mode).
2. `04 13 xx` with packet count `0x12` (18) in byte 8 — open the LED effect area for writing; then send exactly 18 payload packets:
   - Packets 1-5: four 16-byte effect-page entries each (20 effect slots total, skipping slot 0 = custom). Entry layout:

     | Entry offset | Meaning |
     | --- | --- |
     | 0 | Effect id (see table) |
     | 1..3 | R, G, B (only when the entry uses a fixed colour) |
     | 8 | Colour mode: `0` full colour, `1` monochrome |
     | 9 | Brightness, 0x00-0x0F |
     | 10 | Speed, 0x00-0x0F |
     | 11 | Direction (0x00 left→right, 0x01 right→left, 0x02 down→up, 0x03 up→down) |
     | 14-15 | Check code `0xAA 0x55` |

   - Packets 6-8: empty (all zero).
   - Packets 9-17: custom colour buffer, 9 × 64 bytes = 576 bytes = 144 slots × 4 bytes. Slot layout: byte 0 marker `0x80`, bytes 1-3 R, G, B. The logical key → physical slot mapping ("LED sequence positions") differs from the visual matrix and is tabulated per layout in OpenRGB (84 LEDs on the K3 layout, 70 on the default 17x5 layout).
   - Packet 18: copy of the 16-byte entry of the effect that should become active.
3. `04 02` — communication end.
4. `04 F0` — LED effect start (device applies the uploaded area).

Effect ids: `0x00` custom/off-frame, `0x01` static, `0x02` keystroke light-up, `0x03` keystroke dim, `0x04` sparkle, `0x05` rain, `0x06` random colours, `0x07` breathing, `0x08` spectrum cycle, `0x09` ring gradient, `0x0A` vertical gradient, `0x0B` horizontal gradient/wave, `0x0C` around edges, `0x0D` keystroke horizontal lines, `0x0E` keystroke tilted lines, `0x0F` keystroke ripples, `0x10` sequence, `0x11` wave line, `0x12` tilted lines, `0x13` back and forth, `0x80` lights off.

- Colour byte order: **RGB** at the offsets given above.
- Checksum: fixed two-byte marker `AA 55` per effect entry (not a computed CRC).
- Keep-alive: none.
- **Save to flash:** OpenRGB marks every mode `MODE_FLAG_AUTOMATIC_SAVE` — the transaction writes a "LED effect definition area", i.e. the keyboard's persistent lighting config, and the customization on/off command implies persistence. Treat the whole transaction as potentially flash-writing; if Lightsmith implements this, always write back the state read at open when closing, and never expose it as a "volatile" device.
- Non-lighting features: commands `0x05` (basic info), `0x10`-`0x17` (keymap, macros, game mode) exist but are undocumented in the OpenRGB driver.

### 3. Non-QMK K series (older K2/K4/K6/K8), K-series HE, and everything else

What is known, honestly:

- Pre-Pro K-series RGB boards (K2, K4 v1/v2, K6, K8) use **Sonix SN32F24x** MCUs with proprietary stock firmware. There is no public host-side RGB protocol for stock firmware.
- The community **SonixQMK** fork supports flashing many of these boards to QMK (losing Bluetooth on some models); its `sn32_master_orgb` fork builds with an OpenRGB-compatible raw-HID lighting protocol (`OPENRGB_ENABLE = YES`) — but that only helps people who flash third-party firmware, which is out of scope for Lightsmith.
- Keychron's own **QMK fork** (github.com/Keychron/qmk_firmware) publishes board code for newer boards (including the K-series HE hall-effect models and Max series); their HE/Max boards still present VIA/QMK or Keychron-specific raw HID, but the HE-specific host protocol (Keychron Launcher / web launcher) is not documented in any source used here.
- The newer K Pro / Max / V / Q families are all covered by family 1 above.

## VIA keyboards-repository scan (all vendors)

The scan script `D:\LightsmithRE\qmk\scan_via_keyboards.py` (kept outside the repository) parsed **3516** definitions (`src/` v1/v2 format: 1484, `v3/` format: 2032) and classified each lighting menu. Primary classification of the whole repository:

| Lighting menu | Definitions |
| --- | --- |
| `none` / undefined | 2459 |
| `qmk_rgblight` (incl. legacy string form `qmk_backlight_rgblight` counted separately) | 561 |
| `qmk_backlight_rgblight` (legacy combined backlight+underglow string) | 213 |
| `qmk_rgb_matrix` (v3 `menus` references to `id_qmk_rgb_matrix_*`, plus `extends`) | 163 |
| `qmk_backlight` (single-colour) | 82 |
| `wt_rgb_backlight` / `wt_mono_backlight` (wilba.tech custom channels, e.g. RAMA WORKS) | 31 / 7 |

Note: the `wt_*` tags are **wilba.tech** firmware custom lighting (RAMA WORKS boards, VID `5241`), not Wooting.

RGB-capable definitions by vendor directory (top 15 of 100+ vendors): keychron 197/217, keebio 32/101, mechlovin 28/80, other 22/84, wilba_tech 22/123, yiancardesigns 22/96, cannonkeys 19/108, kbdfans 17/68, 1upkeyboards 15/26, idobao 15/30, fjlabs 13/41, hineybush 13/28, work_louder 12/12, 4pplet 11/39, nasp 11/26.

The 150 most relevant RGB-capable boards across all vendors (deduplicated by VID:PID, Keychron first, then per-key RGB matrix boards before underglow boards, alphabetical per vendor):

| # | Board | Vendor dir | VID:PID | Lighting menu |
| --- | --- | --- | --- | --- |
| 1 | Keyboard 81 Pro/Q1 Pro ANSI RGB Knob | keychron | 3434:0610 | qmk_rgblight |
| 2 | Keychron C1 Pro ANSI RGB | keychron | 3434:0510 | qmk_rgb_matrix |
| 3 | Keychron C1 Pro V2 ANSI RGB | keychron | 3434:0516 | qmk_rgb_matrix |
| 4 | Keychron C2 Pro ANSI RGB | keychron | 3434:0520 | qmk_rgb_matrix |
| 5 | Keychron C2 Pro V2 ANSI RGB | keychron | 3434:0526 | qmk_rgb_matrix |
| 6 | Keychron C3 Pro ANSI RGB | keychron | 3434:0433 | qmk_rgb_matrix |
| 7 | Keychron K10 Pro ANSI RGB | keychron | 3434:02a0 | qmk_rgblight |
| 8 | Keychron K2 Pro ANSI RGB | keychron | 3434:0220 | qmk_rgblight |
| 9 | Keychron K2 Pro ISO RGB | keychron | 3434:0221 | qmk_rgblight |
| 10 | Keychron K3 Pro ANSI RGB | keychron | 3434:0230 | qmk_rgblight |
| 11 | Keychron K3 Pro ISO RGB | keychron | 3434:0231 | qmk_rgblight |
| 12 | Keychron K4 Pro ANSI RGB | keychron | 3434:0240 | qmk_rgblight |
| 13 | Keychron K6 Pro ANSI RGB | keychron | 3434:0260 | qmk_rgblight |
| 14 | Keychron K6 Pro ISO RGB | keychron | 3434:0261 | qmk_rgblight |
| 15 | Keychron K6 Pro JIS RGB | keychron | 3434:0262 | qmk_rgblight |
| 16 | Keychron K7 Pro ANSI RGB | keychron | 3434:0270 | qmk_rgblight |
| 17 | Keychron K8 Pro ANSI RGB | keychron | 3434:0280 | qmk_rgblight |
| 18 | Keychron K8 Pro ISO RGB | keychron | 3434:0281 | qmk_rgblight |
| 19 | Keychron K8 Pro JIS RGB | keychron | 3434:0282 | qmk_rgblight |
| 20 | Keychron Q0 | keychron | 3434:0130 | qmk_rgb_matrix |
| 21 | Keychron Q0 Plus | keychron | 3434:0131 | qmk_rgb_matrix |
| 22 | Keychron Q1 Pro ISO RGB Knob | keychron | 3434:0611 | qmk_rgblight |
| 23 | Keychron Q10 ANSI Knob | keychron | 3434:01a1 | qmk_rgb_matrix |
| 24 | Keychron Q10 ISO Knob | keychron | 3434:01a3 | qmk_rgb_matrix |
| 25 | Keychron Q11 ANSI Knob | keychron | 3434:01e0 | qmk_rgb_matrix |
| 26 | Keychron Q11 ISO Knob | keychron | 3434:01e1 | qmk_rgb_matrix |
| 27 | Keychron Q12 ANSI Knob | keychron | 3434:01d1 | qmk_rgb_matrix |
| 28 | Keychron Q12 ISO Knob | keychron | 3434:01d3 | qmk_rgb_matrix |
| 29 | Keychron Q1V1 ANSI | keychron | 3434:0100 | qmk_rgb_matrix |
| 30 | Keychron Q1V1 ANSI Knob | keychron | 3434:0101 | qmk_rgb_matrix |
| 31 | Keychron Q1V1 ISO | keychron | 3434:0102 | qmk_rgb_matrix |
| 32 | Keychron Q1V1 ISO Knob | keychron | 3434:0103 | qmk_rgb_matrix |
| 33 | Keychron Q1V2 ANSI | keychron | 3434:0106 | qmk_rgb_matrix |
| 34 | Keychron Q1V2 ANSI Knob | keychron | 3434:0107 | qmk_rgb_matrix |
| 35 | Keychron Q1V2 ISO | keychron | 3434:0108 | qmk_rgb_matrix |
| 36 | Keychron Q1V2 ISO Knob | keychron | 3434:0109 | qmk_rgb_matrix |
| 37 | Keychron Q1V2 JIS | keychron | 3434:010a | qmk_rgb_matrix |
| 38 | Keychron Q1V2 JIS Knob | keychron | 3434:010b | qmk_rgb_matrix |
| 39 | Keychron Q2 ANSI | keychron | 3434:0110 | qmk_rgb_matrix |
| 40 | Keychron Q2 ANSI Knob | keychron | 3434:0111 | qmk_rgb_matrix |
| 41 | Keychron Q2 ISO | keychron | 3434:0112 | qmk_rgb_matrix |
| 42 | Keychron Q2 ISO Knob | keychron | 3434:0113 | qmk_rgb_matrix |
| 43 | Keychron Q2 JIS | keychron | 3434:0114 | qmk_rgb_matrix |
| 44 | Keychron Q2 JIS Knob | keychron | 3434:0115 | qmk_rgb_matrix |
| 45 | Keychron Q3 ANSI | keychron | 3434:0120 | qmk_rgb_matrix |
| 46 | Keychron Q3 ANSI Knob | keychron | 3434:0121 | qmk_rgb_matrix |
| 47 | Keychron Q3 ISO | keychron | 3434:0122 | qmk_rgb_matrix |
| 48 | Keychron Q3 ISO Knob | keychron | 3434:0123 | qmk_rgb_matrix |
| 49 | Keychron Q3 JIS | keychron | 3434:0124 | qmk_rgb_matrix |
| 50 | Keychron Q3 JIS Knob | keychron | 3434:0125 | qmk_rgb_matrix |
| 51 | Keychron Q4 ANSI | keychron | 3434:0140 | qmk_rgb_matrix |
| 52 | Keychron Q4 ISO | keychron | 3434:0142 | qmk_rgb_matrix |
| 53 | Keychron Q5 ANSI | keychron | 3434:0150 | qmk_rgb_matrix |
| 54 | Keychron Q5 ANSI Knob | keychron | 3434:0151 | qmk_rgb_matrix |
| 55 | Keychron Q5 ISO | keychron | 3434:0152 | qmk_rgb_matrix |
| 56 | Keychron Q5 ISO Knob | keychron | 3434:0153 | qmk_rgb_matrix |
| 57 | Keychron Q6 ANSI | keychron | 3434:0160 | qmk_rgb_matrix |
| 58 | Keychron Q6 ANSI Knob | keychron | 3434:0161 | qmk_rgb_matrix |
| 59 | Keychron Q6 ISO | keychron | 3434:0162 | qmk_rgb_matrix |
| 60 | Keychron Q6 ISO Knob | keychron | 3434:0163 | qmk_rgb_matrix |
| 61 | Keychron Q60 | keychron | 3434:01c0 | qmk_rgb_matrix |
| 62 | Keychron Q65 | keychron | 3434:01b1 | qmk_rgb_matrix |
| 63 | Keychron Q7 ANSI | keychron | 3434:0170 | qmk_rgb_matrix |
| 64 | Keychron Q7 ISO | keychron | 3434:0172 | qmk_rgb_matrix |
| 65 | Keychron Q8 ANSI | keychron | 3434:0180 | qmk_rgb_matrix |
| 66 | Keychron Q8 ANSI Knob | keychron | 3434:0181 | qmk_rgb_matrix |
| 67 | Keychron Q8 ISO | keychron | 3434:0182 | qmk_rgb_matrix |
| 68 | Keychron Q8 ISO Knob | keychron | 3434:0183 | qmk_rgb_matrix |
| 69 | Keychron Q9 ANSI | keychron | 3434:0190 | qmk_rgb_matrix |
| 70 | Keychron Q9 ANSI Knob | keychron | 3434:0191 | qmk_rgb_matrix |
| 71 | Keychron Q9 ISO | keychron | 3434:0192 | qmk_rgb_matrix |
| 72 | Keychron Q9 ISO Knob | keychron | 3434:0193 | qmk_rgb_matrix |
| 73 | Keychron Q9 Plus ANSI Knob | keychron | 3434:0194 | qmk_rgb_matrix |
| 74 | Keychron S1 ANSI RGB | keychron | 3434:0410 | qmk_rgb_matrix |
| 75 | Keychron V1 ANSI | keychron | 3434:0310 | qmk_rgb_matrix |
| 76 | Keychron V1 ANSI Knob | keychron | 3434:0311 | qmk_rgb_matrix |
| 77 | Keychron V1 ISO | keychron | 3434:0312 | qmk_rgb_matrix |
| 78 | Keychron V1 ISO Knob | keychron | 3434:0313 | qmk_rgb_matrix |
| 79 | Keychron V1 JIS | keychron | 3434:0314 | qmk_rgb_matrix |
| 80 | Keychron V1 JIS Knob | keychron | 3434:0315 | qmk_rgb_matrix |
| 81 | Keychron V10 ANSI Knob | keychron | 3434:03a1 | qmk_rgb_matrix |
| 82 | Keychron V10 ISO Knob | keychron | 3434:03a3 | qmk_rgb_matrix |
| 83 | Keychron V2 | keychron | 3434:0320 | qmk_rgb_matrix |
| 84 | Keychron V2 ANSI Knob | keychron | 3434:0321 | qmk_rgb_matrix |
| 85 | Keychron V2 ISO | keychron | 3434:0322 | qmk_rgb_matrix |
| 86 | Keychron V2 ISO Knob | keychron | 3434:0323 | qmk_rgb_matrix |
| 87 | Keychron V2 JIS | keychron | 3434:0324 | qmk_rgb_matrix |
| 88 | Keychron V2 JIS Knob | keychron | 3434:0325 | qmk_rgb_matrix |
| 89 | Keychron V3 ANSI | keychron | 3434:0330 | qmk_rgb_matrix |
| 90 | Keychron V3 ANSI Knob | keychron | 3434:0331 | qmk_rgb_matrix |
| 91 | Keychron V3 ISO | keychron | 3434:0332 | qmk_rgb_matrix |
| 92 | Keychron V3 ISO Knob | keychron | 3434:0333 | qmk_rgb_matrix |
| 93 | Keychron V3 JIS | keychron | 3434:0334 | qmk_rgb_matrix |
| 94 | Keychron V3 JIS Knob | keychron | 3434:0335 | qmk_rgb_matrix |
| 95 | Keychron V4 ANSI | keychron | 3434:0340 | qmk_rgb_matrix |
| 96 | Keychron V4 ISO | keychron | 3434:0342 | qmk_rgb_matrix |
| 97 | Keychron V5 ANSI | keychron | 3434:0350 | qmk_rgb_matrix |
| 98 | Keychron V5 ANSI Knob | keychron | 3434:0351 | qmk_rgb_matrix |
| 99 | Keychron V5 ISO | keychron | 3434:0352 | qmk_rgb_matrix |
| 100 | Keychron V5 ISO Knob | keychron | 3434:0353 | qmk_rgb_matrix |
| 101 | Keychron V6 ANSI | keychron | 3434:0360 | qmk_rgb_matrix |
| 102 | Keychron V6 ANSI Knob | keychron | 3434:0361 | qmk_rgb_matrix |
| 103 | Keychron V6 ISO | keychron | 3434:0362 | qmk_rgb_matrix |
| 104 | Keychron V6 ISO Knob | keychron | 3434:0363 | qmk_rgb_matrix |
| 105 | Keychron V7 ANSI | keychron | 3434:0370 | qmk_rgb_matrix |
| 106 | Keychron V7 ISO | keychron | 3434:0372 | qmk_rgb_matrix |
| 107 | Keychron V8 ANSI | keychron | 3434:0380 | qmk_rgb_matrix |
| 108 | Keychron V8 ANSI Knob | keychron | 3434:0381 | qmk_rgb_matrix |
| 109 | Keychron V8 ISO | keychron | 3434:0382 | qmk_rgb_matrix |
| 110 | Keychron V8 ISO Knob | keychron | 3434:0383 | qmk_rgb_matrix |
| 111 | 1up Slider8 | 1upkeyboards | 6f75:5611 | qmk_rgb_matrix |
| 112 | 1upocarina | 1upkeyboards | 6f75:5607 | qmk_rgb_matrix |
| 113 | pi40 | 1upkeyboards | 6f75:5600 | qmk_rgb_matrix |
| 114 | pi40 | 1upkeyboards | 6f75:5606 | qmk_rgb_matrix |
| 115 | pi60 | 1upkeyboards | 6f75:5604 | qmk_rgb_matrix |
| 116 | Super16 V3 | 1upkeyboards | 6f75:5610 | qmk_rgb_matrix |
| 117 | ak84bt | abko | 369b:0031 | qmk_rgb_matrix |
| 118 | Adafruit MacroPad RP2040 | adafruit | 239a:0108 | qmk_rgb_matrix |
| 119 | AkemiPad | adpenrose | 4450:0004 | qmk_rgb_matrix |
| 120 | Akko 5108 | akko | fffe:000d | qmk_rgb_matrix |
| 121 | Akko ACR87 | akko | fffe:0010 | qmk_rgb_matrix |
| 122 | Akko Top40 | akko | fffe:000e | qmk_rgb_matrix |
| 123 | Alpaca WFEclipse | alpaca | 308f:0038 | qmk_rgb_matrix |
| 124 | Ashwing66 | ashwing66 | 7372:6f64 | qmk_rgb_matrix |
| 125 | Binepad BNK8 | binepad | 4249:4e41 | qmk_rgb_matrix |
| 126 | BNK9 | binepad | 4249:4e39 | qmk_rgb_matrix |
| 127 | The Q | boardsource | 4273:7552 | qmk_rgb_matrix |
| 128 | Bubble Studio Bubble75 | bubble75 | 4242:5a4c | qmk_rgb_matrix |
| 129 | CHOSFOX CF81 | chosfox | fffe:0012 | qmk_rgb_matrix |
| 130 | EC 980C | cipulot | 6369:6bbe | qmk_rgb_matrix |
| 131 | Coban Pad 9A | coban | cb3a:cc9a | qmk_rgb_matrix |
| 132 | DOIO | doio | d010:3001 | qmk_rgb_matrix |
| 133 | DOIO KB12-01 | doio | d010:1201 | qmk_rgb_matrix |
| 134 | KB03-01 | doio | d010:0301 | qmk_rgb_matrix |
| 135 | DYMIUM65 | dotmod | 5678:5058 | qmk_rgb_matrix |
| 136 | dp3000 | dp3000 | 4450:6470 | qmk_rgb_matrix |
| 137 | CHICKPAD | era | 4552:0015 | qmk_rgb_matrix |
| 138 | FAve65S | era | 4552:0011 | qmk_rgb_matrix |
| 139 | Tomak | era | 4552:0006 | qmk_rgb_matrix |
| 140 | Frooastboard Walnut | frooastboard | 4642:776e | qmk_rgb_matrix |
| 141 | Geekboards Macropad v2 | geekboards | 0483:a372 | qmk_rgb_matrix |
| 142 | Theseus75 | haverworks | 6877:0001 | qmk_rgb_matrix |
| 143 | Handwired K552 Kumara | horrortroll | 7516:5104 | qmk_rgb_matrix |
| 144 | KB83 | inland | fffe:0007 | qmk_rgb_matrix |
| 145 | MK47 | inland | fffe:0002 | qmk_rgb_matrix |
| 146 | KM113 | jidouhun | 3555:3671 | qmk_rgb_matrix |
| 147 | Adam64 | kbdcraft | 586a:b001 | qmk_rgb_matrix |
| 148 | Linworks Fave PadA | linworks | 4c58:000b | qmk_rgb_matrix |
| 149 | CRKBD Pro | mechboards | 7171:0003 | qmk_rgb_matrix |
| 150 | Lily58 Pro | mechboards | 7171:0002 | qmk_rgb_matrix |

(The ranking placed all 110 Keychron VID:PID pairs first; rows 111-150 are the first 40 non-Keychron boards under the stated ordering. 110 Keychron RGB-capable VID:PID pairs exist in total, so the table is Keychron-complete for RGB boards.)

## Vendor software

- Keychron does not ship a Windows configurator for QMK boards: configuration is done through the web-based **Keychron Launcher** (launcher.keychron.com, WebHID, same VIA raw-HID protocol) and for older boards through usevia.app. Nothing to download or unpack; no download attempted for this reason.
- Keychron distributes per-model firmware `.bin` updaters and PDF manuals from keychron.com pages; these were not downloaded (no protocol value, Windows-only updaters).
- No vendor DLL/SDK is known for the host side; the VIA protocol needs no vendor library.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| VIA covers Q/V/K Pro/C/S series with VID `3434` and the listed PIDs | High | VIA keyboards repo definitions (the data VIA itself uses for matching) |
| Lighting menu type per board (rgb_matrix vs rgblight) | High for v3 defs, Medium for older src-only defs | v3 `menus` are explicit; older `src/` defs sometimes label rgb-matrix firmware as `qmk_rgblight` (legacy exposure) |
| VIA writes are volatile; command `0x09` saves to EEPROM | High | QMK `via.c` (see qmk-via.md), same protocol on all QMK boards |
| Max-series boards are QMK+VIA | Medium | Keychron marketing/support pages; not in the definition snapshot used here, PIDs unverified |
| `05ac:024f` K3 v2 optical protocol tables | Medium-High | Full OpenRGB driver (GPL-2.0-or-later), reportedly works for its users; single PID only; not hardware-tested here |
| The optical protocol writes persist (flash) | Medium | `MODE_FLAG_AUTOMATIC_SAVE` + "definition area" wording; not proven on hardware |
| Non-Pro K series = Sonix SN32, no stock protocol | High | SonixQMK docs and QMK issue discussion |
| Physical LED slot order (sequence positions) matches all boards of a series | Low | OpenRGB hard-codes two layouts only; other models likely differ |

## Implementation recommendation

- **Generic data-driven VIA coverage (already exists):** the `qmk_via` driver covers every board in the 150-row table for single-colour solid lighting without new code. Ship it; just extend the VID:PID allowlist (or accept any device that answers the VIA probe) so all `3434:` boards match. No keep-alive, no flash writes — matches the Lightsmith safety model exactly.
- **Real code, small:** the `05ac:024f` optical protocol is worth a dedicated driver (per-key direct colours, the only Keychron family offering them). It needs a small state machine (customization on → open area → 18 packets → end → apply) plus two LED-layout tables; packet templates alone are not enough because of the multi-packet transaction, but it is still simple and offline-safe except that the effect-area write is believed persistent — restore-on-close is mandatory.
- **Skip:** stock non-Pro K-series (Sonix) and HE-series proprietary firmware — no public protocol; only flashable community firmware, which Lightsmith should not depend on.
