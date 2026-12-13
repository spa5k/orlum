# SteelSeries protocol notes

SteelSeries (USB vendor id `1038`) spans five distinct protocol worlds: (1) the legacy "Rival" mouse protocol — 9-byte report-id-0 output reports on the default mouse interface (Rival 100/105/106/110, Rival 300 and its many editions, Rival 600/650, Rival 700/710) plus the 65-byte `0x5B`-command feature-report variant (Sensei/Rival 310/Sensei 310/Sensei TEN) — all with an explicit `0x09`/`0x59` SAVE-TO-EEPROM command that Lightsmith must never send; (2) the newer "software-mode" mouse protocol on a vendor HID interface (usage page `FFC0`) — Rival 3, Rival 3 Wireless, Aerox 3/5/9 wired and wireless, Rival 5 — plain `[00 cmd ...]` output reports (or 64-byte feature reports on Rival 5) with `0x21`-family colour commands, a `0x40` OR-flag for wireless-mode packets and save commands `0x11` (Aerox) / `0x09` (Rival 3) that write flash; (3) Apex keyboards in three generations: Gen1 direct-mode 643-byte feature reports with packet id `0x3A`, Gen2/Gen3 "2023" reports with packet ids `0x40`/`0x61` (plus `0x4B` init, `0x41` onboard), and the simpler Apex 3 / Apex 3 TKL / Apex M750 / Apex OG zone protocols; (4) headsets, where lighting is only part of the story — Arctis battery, sidetone, chatmix and auto-off are clean 31- or 64-byte vendor-HID request/response protocols known from HeadsetControl, and Siberia 350/Arctis 5/Arctis Nova 3 have their own lighting packet formats; and (5) the QcK Prism mousepads (525-byte feature report + 65-byte commit). Independent of all hardware, SteelSeries GameSense is an unauthenticated local HTTP JSON API exposed by SteelSeries GG (`coreProps.json` → `/bind_game_event` + `/game_event`) that a third-party program can use to drive RGB on GG-supported devices when GG is installed. Best first implementations for Lightsmith: the new-generation mouse family (simple, no keep-alive, many devices), Apex Gen2/Gen3 direct mode (single feature report, well documented), QcK Prism, and the HeadsetControl-style headset properties (battery/sidetone). Avoid all `save`/flash commands; use hardware-mode packets only for whole-device static colour.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`); every file listed below was checked for its SPDX tag in the first 15 lines — **all are `GPL-2.0-or-later`**, so Lightsmith may port from any of them:

- `Controllers/SteelSeriesController/SteelSeriesControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesDevices.h` — `GPL-2.0-or-later` (VID 0x1038 and every PID quoted below)
- `Controllers/SteelSeriesController/SteelSeriesMouseController/SteelSeriesMouseController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesRivalController/SteelSeriesRivalController.cpp` / `.h`, `RGBController_SteelSeriesRival.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesRival3Controller/SteelSeriesRival3Controller.cpp` / `.h`, `RGBController_SteelSeriesRival3.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesRival5Controller/SteelSeriesRival5Controller.cpp` / `.h`, `RGBController_SteelSeriesRival5.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesSenseiController/SteelSeriesSenseiController.cpp` / `.h`, `RGBController_SteelSeriesSensei.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesAerox3Controller/SteelSeriesAerox3Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesAerox5Controller/SteelSeriesAerox5Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesAeroxWirelessController/SteelSeriesAeroxWirelessController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApexBaseController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApexController/SteelSeriesApexController.cpp` / `.h`, `RGBController_SteelSeriesApex.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApexRegions.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApex3Controller/SteelSeriesApex3Controller.cpp` / `.h`, `RGBController_SteelSeriesApex3.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApexTZoneController/SteelSeriesApexTZoneController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApex8ZoneController/SteelSeriesApex8ZoneController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesApexMController/SteelSeriesApexMController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesOldApexController/SteelSeriesOldApexController.cpp` / `.h`, `RGBController_SteelSeriesOldApex.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesQCKMatController/SteelSeriesQCKMatController.cpp` / `.h`, `RGBController_SteelSeriesQCKMat.cpp` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesArctis5Controller/SteelSeriesArctis5Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesArctisNova3Controller/SteelSeriesArctisNova3Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/SteelSeriesController/SteelSeriesSiberiaController/SteelSeriesSiberiaController.cpp` / `.h` — `GPL-2.0-or-later`
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

rivalcfg — MIT licence (read upstream; not cloned locally, fetched raw files):

- `rivalcfg/devices/rival100.py`, `rivalcfg/devices/rival3.py`, `rivalcfg/devices/rival310.py`, `rivalcfg/devices/aerox3.py` — MIT; confirm DPI tables, polling-rate commands and the save/firmware commands
- Upstream: https://github.com/flozz/rivalcfg (licence: https://github.com/flozz/rivalcfg/blob/master/LICENSE, MIT)

HeadsetControl — GPL-3.0 (read-only clone at `D:\LightsmithRE\_src\HeadsetControl`; `license` file = GPLv3):

- `lib/devices/protocols/steelseries_protocol.hpp` — legacy (31-byte) and Nova (64-byte) SteelSeries headset protocol bases
- `lib/devices/steelseries_arctis_7.hpp` (Arctis 7 / 7 2019 / Pro / Pro GameDAC), `steelseries_arctis_1.hpp` (Arctis 1 / 7X / 7P), `steelseries_arctis_9.hpp`, `steelseries_arctis_7_plus.hpp`, `steelseries_arctis_nova_7.hpp`, `steelseries_arctis_nova_3.hpp`, `steelseries_arctis_nova_5.hpp`, `steelseries_arctis_nova_pro_wireless.hpp`, `steelseries_arctis_pro_wireless.hpp`, `steelseries_arctis_gamebuds.hpp`
- Upstream: https://github.com/Codextream/HeadsetControl

SteelSeries GameSense API (official SDK docs):

- Sending game events (`coreProps.json`, `/game_event`): https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md
- Writing handlers (`/bind_game_event` JSON): https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/writing-handlers-in-json.md
- Developer portal: https://developers.steelseries.com/gamesense-api

SteelSeries GG installer (static inspection only; downloaded from steelseries.com, see §Vendor software):

- Installer `SteelSeriesGGSetup.exe` 125.0.0.0 (NSIS-3 Unicode; contains `apps\engine\deviceSpecifications\*.edevice`, `apps\engine\HIDDLL.dll`, `apps\engine\SSEdevice.dll`)

libratbag — MIT (read-only clone at `D:\LightsmithRE\_src\libratbag`), used to cross-check PIDs/DPI lists:

- `data/devices/steelseries-rival-100.device`, `steelseries-rival-310.device`, `steelseries-rival-600.device`, `steelseries-rival-650-wireless.device`, `steelseries-sensei-310.device`, `steelseries-rival.device`, `steelseries-kinzu-v2*.device`, `steelseries-sensei-raw.device`
- Upstream: https://github.com/libratbag/libratbag

## Device table

Kind values follow the Lightsmith device-kind table. All VID `1038` unless noted. PIDs are from the OpenRGB detector and `SteelSeriesDevices.h` quoted above; headset PIDs from HeadsetControl. Transports: the byte under "Transport" is the HID interface number (usage page `FFC0` = vendor page unless noted).

### Mice — legacy Rival protocol (interface 0)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Rival 700 / Rival 710 | mouse | 1038:1700 | HID 0 (feature 578 B) | Rival legacy (700) | OpenRGB detect |
| Rival 100 | mouse | 1038:1702 | HID 0 | Rival legacy (100) | OpenRGB detect; rivalcfg |
| Rival 100 Dota 2 | mouse | 1038:170c | HID 0 | Rival legacy (100) | OpenRGB detect |
| Rival 100 Dell China | mouse | 1038:170a | HID 0 | Rival legacy (100) | rivalcfg |
| Rival 105 | mouse | 1038:1814 | HID 0 | Rival legacy (100) | OpenRGB detect |
| Rival 106 | mouse | 1038:1816 | HID 0 | Rival legacy (100) | OpenRGB detect |
| Rival 110 | mouse | 1038:1729 | HID 0 | Rival legacy (100) | OpenRGB detect |
| Rival 300 | mouse | 1038:1710 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 300 CS:GO Fade (old fw) | mouse | 1038:1394 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 300 CS:GO Fade (STM32) | mouse | 1038:1716 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 300 CS:GO Hyperbeast | mouse | 1038:171a | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 300 Dota 2 | mouse | 1038:1392 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 300 HP Omen | mouse | 1038:1718 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Acer Predator Rival 300 | mouse | 1038:1714 | HID 0 | Rival legacy (300) | OpenRGB detect |
| Rival 600 | mouse | 1038:1724 | HID 0 | Rival 600 | OpenRGB detect |
| Rival 600 Dota 2 | mouse | 1038:172e | HID 0 | Rival 600 | OpenRGB detect |
| Rival 650 | mouse | 1038:172b | HID 0 | Rival 650 | OpenRGB detect |
| Rival 650 Wireless | mouse | 1038:1726 | HID 0 | Rival 650 | OpenRGB detect |

### Mice — Sensei family (interface 0, 65-byte 0x5B feature)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Sensei 310 | mouse | 1038:1722 | HID 0 | Sensei | OpenRGB detect; rivalcfg |
| Rival 310 | mouse | 1038:1720 | HID 0 | Sensei | OpenRGB detect; rivalcfg |
| Rival 310 CS:GO Howl | mouse | 1038:171e | HID 0 | Sensei | OpenRGB detect |
| Rival 310 PUBG | mouse | 1038:1736 | HID 0 | Sensei | OpenRGB detect |
| Sensei TEN | mouse | 1038:1832 | HID 0 | Sensei | OpenRGB detect |
| Sensei TEN CS:GO Neon Rider | mouse | 1038:1834 | HID 0 | Sensei | OpenRGB detect |

### Mice — new generation (interface 3, usage page FFC0)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Rival 3 (fw ≥ 0.37) | mouse | 1038:184c | HID 3 | Rival 3 | OpenRGB detect; rivalcfg |
| Rival 3 (old firmware) | mouse | 1038:1824 | HID 3 | Rival 3 | OpenRGB detect |
| Rival 3 Wireless | mouse | 1038:1830 | HID 3 | Aerox wireless | OpenRGB detect |
| Rival 5 | mouse | 1038:183c | HID 0 (FFC0:1) | Rival 5 | OpenRGB detect |
| Aerox 3 | mouse | 1038:1836 | HID 3 | Aerox wired | OpenRGB detect; rivalcfg |
| Aerox 3 Wireless (2.4 GHz) | mouse | 1038:1838 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 3 Wireless (wired) | mouse | 1038:183a | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 3 CS2 Dragonlore Wireless | mouse | 1038:1878 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 3 CS2 Dragonlore Wired | mouse | 1038:187a | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 3 Wireless Gen 2 | mouse | 1038:1890 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 | mouse | 1038:1850 | HID 3 | Aerox wired | OpenRGB detect |
| Aerox 5 Wireless (2.4 GHz) | mouse | 1038:1852 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 Wireless (wired) | mouse | 1038:1854 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 Destiny 2 Wireless | mouse | 1038:185c | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 Destiny 2 Wired | mouse | 1038:185e | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 Diablo IV Wireless | mouse | 1038:1860 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 5 Diablo IV Wired | mouse | 1038:1862 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 9 Wireless (2.4 GHz) | mouse | 1038:1858 | HID 3 | Aerox wireless | OpenRGB detect |
| Aerox 9 Wireless (wired) | mouse | 1038:185a | HID 3 | Aerox wireless | OpenRGB detect |

### Keyboards

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Apex 3 | keyboard | 1038:161a | HID 3 | Apex 3 (T-zone) | OpenRGB detect |
| Apex 3 TKL | keyboard | 1038:1622 | HID 1 (FFC0) | Apex 3 (8-zone) | OpenRGB detect |
| Apex 5 | keyboard | 1038:161c | HID 1 | Apex (Gen1) | OpenRGB detect |
| Apex 7 | keyboard | 1038:1612 | HID 1 | Apex (Gen1) | OpenRGB detect |
| Apex 7 TKL | keyboard | 1038:1618 | HID 1 | Apex (Gen1) | OpenRGB detect |
| Apex Pro | keyboard | 1038:1610 | HID 1 | Apex (Gen1) | OpenRGB detect |
| Apex Pro TKL | keyboard | 1038:1614 | HID 1 | Apex (Gen1→3 by fw) | OpenRGB detect |
| Apex Pro TKL 2023 | keyboard | 1038:1628 | HID 1 | Apex (Gen2/Gen3) | OpenRGB detect |
| Apex Pro TKL 2023 Wireless | keyboard | 1038:1630 / 1632 | HID 3 (FFC0) | Apex (Gen3 wireless) | OpenRGB detect |
| Apex Pro TKL Gen 3 | keyboard | 1038:1642 | HID 1 | Apex (Gen3) | OpenRGB detect |
| Apex Pro TKL Gen 3 Wireless | keyboard | 1038:1644 / 1646 | HID 3 (FFC0) | Apex (Gen3 wireless) | OpenRGB detect |
| Apex 9 TKL | keyboard | 1038:1634 | HID 1 | Apex (Gen2, 513 B) | OpenRGB detect |
| Apex 9 Mini | keyboard | 1038:1620 | HID 1 | Apex (Gen2, 513 B) | OpenRGB detect |
| Apex Pro 3 | keyboard | 1038:1640 | HID 1 | Apex (Gen3) | OpenRGB detect |
| Apex M750 | keyboard | 1038:0616 | HID 2 | Apex M750 | OpenRGB detect |
| Apex (OG) / Apex Fnatic | keyboard | 1038:1202 | HID 0 | Apex old (5 zones) | OpenRGB detect |
| Apex 350 | keyboard | 1038:1206 | HID 0 | Apex old (5 zones) | OpenRGB detect |

### Headsets (lighting + battery/sidetone)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Siberia 350 | headset | 1038:1229 | HID 3 | Siberia 350 | OpenRGB detect |
| Arctis 5 / Arctis 5 2019 | headset | 1038:1250 / 12aa | HID 5 | Arctis 5 | OpenRGB detect |
| Arctis Nova 3 | headset | 1038:12ec | HID 4 (FFC0) | Arctis Nova 3 | OpenRGB detect; HeadsetControl |
| Arctis 7 | headset | 1038:1260 | HID 5 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 7 2019 | headset | 1038:12ad | HID 5 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis Pro 2019 | headset | 1038:1252 | HID 5 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis Pro GameDAC | headset | 1038:1280 | HID 5 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 1 | headset | 1038:12b3 | HID 3 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 1 Xbox | headset | 1038:12b6 | HID 3 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 7X | headset | 1038:12d7 | HID 3 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 7P | headset | 1038:12d5 | HID 3 (FF43:0202) | Arctis legacy (31 B) | HeadsetControl |
| Arctis 9 | headset | 1038:12c2 / 12c4 | HID 0 | Arctis 9 | HeadsetControl |
| Arctis 7+ | headset | 1038:220e | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis 7+ PS5 / Xbox / Destiny | headset | 1038:2212 / 2216 / 2236 | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova 7 (Gen1) | headset | 1038:2202 / 2206 / 223a / 227a / 22a4 | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova 7 (2026 fw, % battery) | headset | 1038:22a1 / 22a9 / 22a5 | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova 7 Wireless Gen 2 | headset | 1038:227e / 2258 / 229e / 22ad | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova 3P / 3X Wireless | headset | 1038:2269 / 226d | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova 5 / 5X base station | headset | 1038:2232 / 2253 | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |
| Arctis Nova Pro Wireless base | headset | 1038:12e0 / 12e5 | HID 4 | Arctis Nova (64 B) | HeadsetControl |
| Arctis Pro Wireless | headset | 1038:1290 | HID 0 | Arctis legacy (31 B) | HeadsetControl |
| Arctis GameBuds | headset | 1038:230a | HID 3 (FFC0) | Arctis Nova (64 B) | HeadsetControl |

### Mousepads

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| QcK Prism Cloth M | mousepad | 1038:150a | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth XL | mousepad | 1038:150d | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth XL Destiny | mousepad | 1038:151e | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth XL CS:GO Neon Rider | mousepad | 1038:1514 | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth XL CS:GO Neo Noir | mousepad | 1038:151c | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth XL Destiny 2 Lightfall | mousepad | 1038:1520 | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth 3XL | mousepad | 1038:1516 | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth 4XL | mousepad | 1038:1518 | HID 0 (feature) | QcK Prism | OpenRGB detect |
| QcK Prism Cloth 5XL | mousepad | 1038:151a | HID 0 (feature) | QcK Prism | OpenRGB detect |

## Protocol families

Byte offsets below are given after the HID report id byte where OpenRGB builds packets that way; "report id" is the first byte of the HID report as written to the device. Colour byte order is **R, G, B** everywhere in this brand unless noted. No SteelSeries peripheral protocol uses a checksum; the only exceptions are the 16-bit sum in the Vulcan-style keyboards (not this brand) and the signed/encrypted GG device descriptors.

### 1. Rival legacy mice (Rival 100/300/600/650/700)

- Transport: HID **output** reports on the boot/mouse interface (interface 0), **report id `0x00`**, padded to 9 bytes total unless noted. Usage page/usage: standard mouse collection; the control interface is the same one.
- (a) Static colour, whole device:
  - Rival 100 family: `00 05 00 R G B 00 00 00`
  - Rival 300 (2 zones, logo + wheel): `00 08 (zone+1) R G B 00 00 00` for zone ids 0 and 1
- (b) Per-zone colours: same packets with per-zone command ids as above; zones are single LEDs.
- Effect command: `00 07 (zone+1) effect ...`; effect values (rivalcfg): steady `0x01`, breath `0x03`.
- Firmware version: `00 10 00` then read 2 bytes (little-endian version number).
- DPI (rivalcfg): preset 1 `00 03 01 code`, preset 2 `00 03 02 code`; codes `250→0x08, 500→0x07, 1000→0x06, 1250→0x05, 1500→0x04, 1750→0x03, 2000→0x02, 4000→0x01`.
- Polling rate: `00 04 00 code` with `125→0x04, 250→0x03, 500→0x02, 1000→0x01`.
- **SAVE TO FLASH: `00 09 00 00 00 00 00 00 00`** (rivalcfg `save_command`; OpenRGB "SaveMode"). Lightsmith must never send this.
- Rival 600 (per-LED, 6-LED strip): **7-byte output, no report-id prefix**: `1C 27 00 (1 << zone) R G B` — one packet per zone; no save command used by OpenRGB.
- Rival 650: four 60-byte output reports (report id `00`): `03 ... 30 10 27 ... R G B at 0x1F-0x21 (and mirrored at 0x2E-0x30)`, then apply `03 30 2C`, then zone bind `05 (zone) FF ... 5C`, then commit `1C 55 46`. Zone ids `0x10`–`0x17` (8 LEDs).
- Rival 700/710: **HID feature report, 578 bytes total, report id `0x00`**: `00 05 zone R G B 00 00 00 00 00 zone 01 ...` (zone colour at offsets 1–5, zone id repeated at 0x0B with `0x01` at 0x0C). Firmware: output `00 10 00`, read 2 bytes.
- Keep-alive: none.
- Battery/DPI reads: no battery (wired); DPI/polling are write-only commands.

### 2. Sensei-family mice (Sensei 310/Rival 310/Sensei TEN)

- Transport: HID **feature** reports, 65 bytes total, report id `0x00`, command byte at offset 1.
- (a) Static colour (per zone, 0 = logo, 1 = wheel): `00 5B 00 zone 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 01(static flag @0x13) ... colour count 01 @0x1B ... R G B @0x1C-0x1E, R G B (repeat) @0x1F-0x21`.
- (b) Effects (breathing/rainbow): same `0x5B` command with duration bytes at 0x03–0x04 (big-endian ms: 10 s = `27 10`, 5 s = `13 88`, 2.5 s = `09 C4`), colour count at 0x1B (`0x03` breathe, `0x07` rainbow), colours from 0x1C, per-colour dwell percentages (`0x7F`/`0x2B` of `0xFF`).
- Firmware: output report `00 90 00` (rivalcfg: `[0x90, 0x00]`, 2-byte response).
- DPI: output `00 53 00 preset code 00 42`, value `dpi/100` clamped to `0x00`–`0x77` (100–12000 DPI); polling rate output `00 54 00 code` (codes as above).
- **SAVE TO FLASH: `00 59 00`** (9-byte padded output; rivalcfg `save_command [0x59, 0x00]`; OpenRGB `Save()`). Never send.
- Keep-alive: none.

### 3. Rival 3 (wired)

- Transport: HID **output** reports, interface 3 (vendor collection, usage page `FFC0`), report id `0x00`, 8-byte packets.
- (a) Static colour per zone: `00 05 00 zone R G B brightness`; zones (rivalcfg): `0x01` strip top, `0x02` strip middle, `0x03` strip bottom, `0x04` logo (`0x00` = all); brightness `0x00`–`0x64`.
- (b) Whole-device static: one packet with zone `0x00`.
- Effect: `00 06 00 effect`; effects: rainbow-shift `0x00`, breath-fast `0x01`, breath `0x02`, breath-slow `0x03`, steady `0x04`, rainbow-breath `0x05`, disco `0x06` (rivalcfg).
- Firmware: `00 10 00`, read 2 bytes.
- DPI: `00 0B 00 (count) (dpi/100 bytes ...)` up to 5 presets (TrueMove Core, 200–8500 in steps of 100 → code = dpi/100).
- Polling rate: `00 04 00 code` (codes as above).
- **SAVE TO FLASH: `00 09 00`** (rivalcfg `save_command`). Never send.
- Keep-alive: none.

### 4. Aerox wired family (Aerox 3 / Aerox 5)

- Transport: HID interface 3 (usage page `FFC0`, usage 1). Mixed report styles: init/firmware/DPI use **feature reports**, colour/brightness use **output** reports; both 65 bytes total, report id `0x00`.
- Init (required once after open): feature `00 2D ...` — puts the mouse in "software mode"; byte 3 = preset count (0–5), bytes 4–8 = DPI values (`dpi/50`, `0x04`–`0xC7`).
- (a) Static colour: output `00 21 (1 << zone) R G B` — zone bitmask at offset 2, colour for that zone at offset `3 + zone*3` (3 zones: front/middle/rear; Aerox 5 adds zones, same layout).
- (b) Per-LED direct: one packet per zone as above (zones set independently).
- Rainbow: output `00 22 FF`; brightness: output `00 23 b` (`0x00`–`0x64`); reactive colour: output `00 26 (R G B)` (openrgb/rivalcfg); default lighting at boot: output `00 27 (rainbow?)(reactive?)`.
- Firmware version: feature `00 90 00`, then read until report whose byte 0 = `0x90`; bytes 1–16 are an ASCII version string.
- DPI: feature `00 2D` (above). Polling rate: output `00 2B code` (codes as above).
- **SAVE TO FLASH: `00 11 00`** (rivalcfg aerox3.py `save_command [0x11, 0x00]`; OpenRGB notes the packet is verified but "not confirmed as working"). Never send.
- Keep-alive: none.

### 5. Aerox wireless family (Aerox 3/5/9 Wireless, Rival 3 Wireless)

- Transport: HID interface 3 (usage page `FFC0`, usage 1), **64-byte output reports**, report id `0x00`.
- Wireless flag: command byte (offset 1) is OR-ed with **`0x40`** in wireless mode (e.g. `0x21 → 0x61`); every write is followed by a read-back of the same report (the dongle echoes).
- Init: feature `00 2D ...` (same as Aerox wired).
- (a/b) Static/per-zone colour (Aerox 3/5/9 wireless & wired-mode PIDs): `00 (0x21|0x40) 01 zone R G B`; Aerox 9 has a 4th "Reactive" zone addressed with command `0x26` and zone `0x00`. Rival 3 Wireless uses `00 (0x13|0x40) zone R G B` (single scroll-wheel zone).
- Brightness: `00 (0x23|0x40) b`, 10 steps (`brightness/10`).
- Rainbow: `00 (0x22|0x40) FF`.
- Firmware: feature `00 90 00` + read, as Aerox wired.
- Save: **`0x11` save packet exists but OpenRGB refuses to send it to Rival 3 Wireless** (EEPROM ops disabled for that device). Lightsmith should not send save to any wireless member.
- Keep-alive: none; but wireless writes must consume the echo read or the stream desynchronises.

### 6. Rival 5

- Transport: HID **feature** reports, 64 bytes total, report id `0x00`, on interface 0 with usage page `FFC0` usage 1.
- (a) Static colour / (b) per-LED direct (10 zones): `00 21 FF 03 R1 G1 B1 R2 G2 B2 ... R10 G10 B10` (colours from offset 4, 3 bytes per zone).
- Rainbow: `00 22 FF 03`; reactive: `00 26 on (00) R G B`; brightness: `00 23 b` where `b` is quantised by the driver to `0x00/0x0C/0x19/0x32/0x64` (device accepts `0x00`–`0x64`).
- Firmware: none exposed. Save: none — **the device saves state automatically** (OpenRGB comment); treat every lighting packet as persistent-safe but avoid spamming.
- Keep-alive: none.

### 7. Apex keyboards Gen1 (Apex 5/7/Pro/Pro TKL, 2019–2022)

- Transport: HID interface 1; control channel = 65-byte **output** reports (report id `0x00`); direct lighting = **feature** reports.
- Packet ids (byte 1 of the report): firmware `0x90`, serial `0xFF`, profile `0x89`, brightness set `0x23`, brightness get `0xA3`, direct `0x3A`, onboard `0x3B`.
- (a/b) Per-key direct colours: **feature report, 643 bytes total**: `00 3A count (key R G B)*count`, key = 1-byte logical key code (a fixed 111-key list starting `0x04, 0x05, ... 0xFB`; OpenRGB stores it in `SteelSeriesApexController.cpp`), up to 160 keys fit. Whole-device static = set every key to the same colour.
- Onboard mode (release to hardware lighting): output `00 3B 00 ...`; firmware version: output `00 90 (01 = LED fw, Gen1)`, read 64 bytes, ASCII `X.Y` → `X.Y.0`. Serial (Gen1): output `00 FF`, first 19 bytes ASCII.
- Brightness: set output `00 23 b` (0–10); get output `00 A3`, read back `[A3 00 b]` (unsupported models answer status `0xFF`).
- No flash-save command is used by OpenRGB on these models; hardware profiles are selected, not written.
- Keep-alive: none required.

### 8. Apex keyboards Gen2/Gen3 "2023" (Apex 9, Apex Pro TKL 2023, Gen 3, Apex Pro 3)

- Transport: HID interface 1 (wired) or interface 3 usage `FFC0` (wireless), same 65-byte control reports.
- Packet ids: init `0x4B` (feature, sent once on open for Gen3), onboard `0x41`, direct wired `0x40`, direct wireless `0x61`, region read `0xF5`, brightness `0x23`/`0xA3`, firmware `0x90`.
- (a/b) Per-key direct: **feature report 643 bytes** (`Apex 9` models: **513 bytes** — the shorter length is mandatory, the keyboard stalls the control transfer otherwise): `00 40 count (key R G B)*` wired; `00 61 count (key R G B)*` wireless. Gen3 firmware threshold: fw ≥ 1.19.7 switches a Gen1-looking PID to the `0x40`/`0x61` protocol.
- Init: `00 4B 00 ...` feature; onboard/deinit: `00 41 00 ...`.
- Keep-alive: none.

### 9. Apex 3 family (Apex 3 full = 10 T-zones; Apex 3 TKL = 8 zones)

- Transport: HID output reports, interface 3 (Apex 3 full) / interface 1 usage `FFC0` (Apex 3 TKL), report id `0x00`.
- Apex 3 full (10 zones): brightness `00 0A 00 b` (`0x00`–`0x64`, 33-byte report); colours `00 0B 00 (R G B)*10` (33-byte report). **SAVE TO FLASH: two packets `00 06 00 08` then `00 09 00 00`** (OpenRGB TZone `Save()`; the `0x09` family is the same EEPROM-save id as the mice). Never send.
- Apex 3 TKL (8 zones): colours `00 (0x21 + mode) FF (R G B)*8` (65-byte report); brightness `00 23 b` (`0x00`–`0x10`); brightness get `00 A3` → `[A3 b]`. No save command.
- Keep-alive: none.

### 10. Apex M750

- Transport: HID interface 2, **feature** reports, 513 bytes, report id `0x00`.
- Init (LED control on): three feature reports `00 00 00 00 01 00 85`, `00 00 00 00 03 01 00 FF`, `00 00 00 00 01 00 85` (offsets 4–6 carry the values).
- (a/b) Per-key direct: `00 00 00 01 8E 01 03 06 16 (R G B)*keys` — colours start at offset 9, one RGB triple per key in a fixed 132-key matrix order (OpenRGB `keys_m[]`); no key codes are sent, the position is implicit. Whole-device static = fill all triples.
- Keep-alive: none.

### 11. Apex OG / Apex 350 (5 zone keyboards)

- Transport: HID output reports, interface 0, 32 bytes, report id `0x00` (OpenRGB prefixes a `00` to a 31-byte payload).
- (a/b) Zone colours: `00 07 00 (QWERTY R G B A) (tenkey R G B A) (function R G B A) (MX keys R G B A) (logo R G B A)` — five RGBA zones (`0x01` byte = zone mask, `0x00` = all).
- Keep-alive: none.

### 12. QcK Prism mousepads

- Transport: HID interface 0; lighting = **feature report 525 bytes, report id `0x00`** + a 65-byte **output** commit.
- (a/b) Two-zone colour (two LED strips, edge 1 and edge 2): feature `00 0E 00 02 00 00 R1 G1 B1 FF 32 C8 00 01 <pad> R2 G2 B2 FF 32 C8 00 01 01 01 ...` — zone 1 colour at offsets 5–7, zone 2 colour at 17–19 (0x11–0x13); fixed bytes `FF 32 C8` (speed/duration of the built-in "color shift" that this static write overrides) at 8–10 and 20–22 (0x14–0x16); flags `0x01` at 0x0E, 0x13, 0x1A, 0x1C. Then commit with output `00 0D 00 ...` (65 bytes).
- Keep-alive: none observed.

### 13. Siberia 350 (lighting)

- Transport: HID output reports, interface 3, **16-byte** packets, report id `0x01`.
- Framing: `[01 00 cmd len payload...]` where `len` = payload length.
- Static colour sequence: `01 00 95 02 80 BF ...` → `01 00 80 02 52 20 ...` → `01 00 83 03 R G B` → `01 00 93 02 03 80 ...` (commands 0x95/0x80 are fixed preambles, `0x83` carries RGB, `0x93 03` applies).
- Keep-alive: none.

### 14. Arctis 5 (lighting)

- Transport: HID output reports, interface 5, **37-byte** packets, report id `0x06`.
- Sequence per colour change (two earcup zones, zone id 1 or 2):
  1. `06 81 43 01 22 ...` (37 bytes) — enter lighting config
  2. `06 81 43 01 23 ...` — continue config
  3. `06 8A 42 20 41 00 R G B FF 32 C8 C8 ...` — colour data at offsets 7–9
  4. `06 8A 42 20 41 08 zone 01 ...` — bind colour to zone
  5. `06 8A 42 20 60 zone ...` — select zone
  6. `06 8A 42 20 05 ...` — apply
- Keep-alive: none.

### 15. Arctis Nova 3 (lighting)

- Transport: HID interface 4, usage page `FFC0`, usage 1. Effect packets are 521-byte output reports, report id `0x06`; zone select/apply are 64-byte output reports.
- (a/b) Static colour per earcup (zone 0 = left, 1 = right): effect `06 AA zone ... R G B @0x2D-0x2F, FF @0x30, fixed 98 3A @0x0D-0x0E, 55 @0x15, 96 @0x17, 01 @0x1D, 02 @0x25`; then `06 A5 (01=left / 02=right) 0A` (zone select, state `0x0A` = custom colour on) and apply `06 A3` (left) / `06 09` (right).
- Breathing: same frame, mode byte `0x25 = 0x03`, colour at 0x29–0x2B plus mirrored stops at 0x31–0x34 with `0x7F` dwell bytes; speed bytes at 0x0D–0x0E (10 speed levels, e.g. `30 75` … `94 02`).
- Off: select with state `0x00`, apply.
- Apply (`0xA3`/`0x09`) doubles as the save-to-device command (OpenRGB calls it `Save()`); it writes the headset's active setting — Lightsmith can use direct frames without worrying about EEPROM wear, but should not re-apply per frame.
- Battery/sidetone (HeadsetControl, Nova-class 64-byte protocol): see family 17.

### 16. Arctis legacy headsets — 31-byte protocol (Arctis 1/7/7X/7P/7+/Pro Wireless/GameBuds-class)

- Transport: HID vendor collection on the base station/receiver interface (Arctis 7 family: **interface 5**, usage page `FF43` usage `0x0202`; Arctis 1 family: **interface 3**, same usage page). All packets are **31-byte output reports**, request/response.
- Battery:
  - Arctis 7 / Pro: request `06 18`, read 8 bytes, **response[2] = percent (0–100 directly)**. No status byte.
  - Arctis 1 / 7X / 7P: request `06 12`, read 8 bytes, response[2] = status (`0x01` = offline, `0xFF` = charging), response[3] = percent.
- Sidetone: `06 35 01 00 level` with level `0x00`–`0x12` (0–18); off = `06 35`.
- Inactive time (auto-off): `06 51 minutes` (Arctis 7, 0–90) or `06 53 minutes` (Arctis 1).
- Lights on/off: `06 55 01 02` (on) / `06 55 01 00` (off).
- Chatmix: request `06 24`, read 8 bytes; response[2] = game (191–255), response[3] = chat (191–255); 255 = neutral, 191 = max. Map to −64…+64 around 64.
- **SAVE TO FLASH: `06 09`** — sent by HeadsetControl after *every* sidetone/inactive/lights change (the device persists these settings). Lightsmith must **not** follow this pattern for polling loops; only send settings when the user changes them (or not at all).
- Battery response arrives asynchronously; clients read with a short timeout and must drain stale reports.

### 17. Arctis 9 and Nova-class headsets — 64-byte protocol (Arctis 9, 7+, Nova 3/5/7/Pro)

- Arctis 9 (interface 0): battery request `00 20`, read 12 bytes; response[3] = raw battery `0x64`–`0x9A` → map to 0–100 %, response[4] = status (`0x01` charging, `0xFF` offline). Sidetone: `06 00 level`, exponential scale `0xC0`–`0xFD` (level = 2^(value/100) mapping from the 0–128 UI range). Inactive time: `04 00 time-hi time-lo` (seconds).
- Nova-class (Arctis 7+/Nova 7 etc., interface 3, usage `FFC0` usage 1, 64-byte reports):
  - Status read: write `00 B0`, read 128 bytes; **[2] = battery** (Gen 1 firmware: discrete 0–4 → map ×25; 2026+ firmware/Gen 2 PIDs: direct 0–100), **[3] = connection/charge** (`0x00` offline, `0x01`/`0x02` charging, else available).
  - Audio settings read: write `00 20`, read 64-byte frames with report id `0x20` (skip async `0xB0` frames); Nova 7 Gen 2 keeps the sidetone level at [2], Nova 5 keeps ten EQ bands from [0] and level at [62].
  - Sidetone set: `00 39 level` (0–3 discrete levels encoded `0/43/85/128` in HeadsetControl).
  - Inactive time: `00 A3 minutes`; mic LED brightness: `00 AE b`; ANC/transparent toggles: `00 37`, `00 3A`; Bluetooth: `00 B2`; volume limiter: `00 B3 vol`.
  - **SAVE TO FLASH: `00 09` / `06 09`** — same persistence warning as family 16.
- Keep-alive: none; but asynchronous `0xB0` status frames must be drained while waiting for replies.

### 18. GameSense / SteelSeries GG local HTTP API

- Discovery: read `%PROGRAMDATA%\SteelSeries\SteelSeries Engine 3\coreProps.json` (the folder name "SteelSeries Engine 3" is still used by current GG builds); it contains `{"address": "127.0.0.1:<port>"}` with a random per-boot port.
- **Yes — a third-party program can drive lighting through SteelSeries GG.** The API is plain HTTP POST on localhost, no authentication, no signing. Endpoints (all `POST`, `Content-Type: application/json`):
  - `/game_metadata` — register the game: `{"game":"LIGHTSMITH","game_display_name":"Lightsmith","developer":"..."}`
  - `/bind_game_event` — bind an event to handlers: `{"game":"LIGHTSMITH","event":"STATUS","min_value":0,"max_value":100,"icon_id":16,"handlers":[{"device-type":"keyboard","zone":"function-keys","mode":"percent","color":{"gradient":{"zero":{"red":255,"green":0,"blue":0},"hundred":{"red":0,"green":255,"blue":0}}}}]}`. `device-type` values include `rgb-1-zone`/`rgb-2-zone`/`rgb-3-zone` (mice), `rgb-zoned`, `rgb-per-key`, `screened` (OLED), `tactile`; `mode` values `percent`, `count`, `colors`, `screen`, `bitmap`; fixed colour via `"color":{"red":..,"green":..,"blue":..}`.
  - `/game_event` — send values: `{"game":"LIGHTSMITH","event":"STATUS","data":{"value":75}}`; colour lists via `"data":{"colors":[{"red":..,"green":..,"blue":..}, ...]}`
  - `/game_heartbeat` — `{"game":"LIGHTSMITH"}` every ~10 s or GG de-registers the game
  - `/remove_game_event`, `/remove_game` — cleanup
- Error responses are JSON `{"error":"..."}` with stable numbered messages (documented in writing-handlers-in-json.md).
- This path controls any device supported by GG (including laptops' Engine-only devices), but it requires GG to be installed and running, gives per-zone/handler abstraction rather than per-LED direct control, and GG fights other software for device ownership. Treat it as a bridge, not a primary backend.

## Vendor software

- **Downloaded:** `SteelSeriesGGSetup.exe`, version 125.0.0.0, 438,336,504 bytes (~418 MB), from the official redirect `https://steelseries.com/gg/downloads/gg/latest/windows` (resolves to SteelSeries' own CDN). NSIS-3 Unicode installer, signed by SteelSeries ApS; uncompressed payload ≈ 1.1 GB. Extracted (never executed) with 7-Zip to `D:\LightsmithRE\steelseries\extract`.
- **Packaging:** single NSIS setup that lays out `SteelSeriesGG.exe` (launcher) + `SteelSeriesGGClient.exe` (Electron shell, 180 MB), and per-app payloads: `apps\engine\` (SteelSeriesEngine.exe 16 MB, `prism\SteelSeriesPrism.exe`, `driver\win_driver_installer.exe`, HID driver packages), `apps\sonar`, `apps\moments`, `apps\performanceCoach`, `apps\threeDAT`, `cvgamesense\` (Python-based, `.pyd`), `shared\goose-sqlite.exe`, `updateService\`.
- **Device database:** `apps\engine\deviceSpecifications\` — **489 `*.edevice` files**, one per device (e.g. `aerox-3.edevice`, `apex_7.edevice`, `qck-prism-cloth-xl.edevice`, `arctis_7_plus_rx.edevice`). Format: `-----BEGIN DESCRIPTOR-----` + base64 of an encrypted/obfuscated protobuf descriptor (no readable fields; not decoded — deliberately not attacked). Plain-text companions: `apps\engine\firmware\<id>\version.json` ({"firmware_version", "device_name"} — 300+ files naming devices like `aerox_3_wireless_bluetooth`), `apps\engine\configurationMigrations\*.migration` (Scheme-like config migration scripts keyed by device name), and the SQL migration files under `apps\engine\db\migrations\`.
- **Loadable vendor DLLs:**
  - `apps\engine\HIDDLL.dll` — generic HID helper library; exports (third-party-callable, unsigned usage): `HT_OpenDevice`, `HT_OpenDeviceI`, `HT_CloseDevice`, `HT_FindHidFirstDevice`, `HT_FindHidNextDevice`, `HT_GetDeviceCapabilities`, `HT_GetAttributes`, `HT_GetFeature`, `HT_SetFeature`, `HT_ReadUSB`, `HT_WriteUSB`, `HT_SetUSBCmd`, `HT_GetUSBAck`, `HT_Replug`, `HT_GetFindDevicePath`, `HT_GetConnectStatus`, `HT_SetConnectStatus`, `HT_HidGetLastError`, `HT_HidSetLastError`. No licence terms are stated in the package; treat as proprietary, redistribution not permitted.
  - `apps\engine\SSEdevice.dll` — C++ device/firmware library (`DeviceLib`, `DeviceLibFactory`, `SSECmdLibBase`): `GetDevices`, `FindDeviceByHandle`, `FlashFirmware*` (many per-family variants), `HandleHIDCmd`, `HandleSSECmd`, `ActivateCommandInterfaceEventCallback`, etc. Requires matching Engine state; not a documented SDK.
  - `apps\engine\SSEMouseTracker.dll`, `steelseries-audio-endpoint.dll` — app-internal.
  - There is no public SteelSeries RGB SDK DLL; the sanctioned third-party integration path is the GameSense HTTP API above.
- **Roccat Swarm** (for comparison in the other notes file) — see `docs/protocols/roccat.md`.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Legacy Rival 9-byte packet layouts (0x05/0x07/0x08/0x09/0x03/0x04/0x10) | high | Two independent MIT/GPL sources agree (OpenRGB + rivalcfg device tables) |
| `0x09`/`0x59`/`0x11` = save-to-EEPROM commands | high | rivalcfg `save_command` fields are explicit; OpenRGB comments confirm |
| Rival 600 `1C 27` per-zone packet | high | OpenRGB implementation, corroborated by SignalRGB-derived drivers |
| Rival 650 60-byte four-packet sequence | medium | Single-source (OpenRGB), complex magic bytes without field-level documentation |
| Rival 700 578-byte feature report | medium | Single-source (OpenRGB); report size unusual |
| Sensei `0x5B` feature layout (colour at 0x1C, count at 0x1B) | high | OpenRGB + rivalcfg rgbgradient header agree on offsets |
| Rival 3 / Aerox / Rival 5 command bytes | high | OpenRGB + rivalcfg (Rival 3, Aerox 3) cross-checked; Rival 5 from OpenRGB only |
| Aerox wireless `0x40` flag + mandatory read-back | high | Explicit in OpenRGB `WriteBuffer()` |
| Aerox `0x2D` init = "software mode" gate | medium | OpenRGB comment ("allows software mode??") — semantics inferred from behaviour |
| Apex Gen1 `0x3A` 643-byte direct report + 111-key list | high | OpenRGB + SignalRGB-derived driver comment |
| Apex Gen2/Gen3 `0x40`/`0x61`/`0x4B`/`0x41`, Apex 9 = 513 bytes | high | OpenRGB driver documents the stall behaviour and protocol map |
| Apex 3 TZone save sequence `0x06 0x08` + `0x09` | medium | OpenRGB only; the `0x09` id matches the mouse EEPROM-save byte |
| QcK Prism 525-byte feature + 65-byte commit | high | OpenRGB implementation, simple and self-consistent |
| Arctis 7/1 battery & sidetone packets | high | HeadsetControl, long-maintained; response framing described precisely |
| Arctis 9 battery range 0x64–0x9A | high | HeadsetControl constants |
| Nova battery discrete 0–4 vs percentage PIDs | high | HeadsetControl documents the 2026 firmware split explicitly |
| GameSense API endpoints and coreProps path | high | Official SteelSeries SDK docs on GitHub |
| GG `coreProps.json` still under "SteelSeries Engine 3" folder | medium | Official docs say so; current GG builds were not executed to verify the live path |
| `.edevice` files are encrypted descriptors | high | Direct observation (base64 blob, no plaintext); format intentionally opaque |
| HIDDLL/SSEdevice export lists | high | Read from the PE export tables |

## Implementation recommendation

- **Data-driven "protocol pack" (fixed templates, colour bytes at fixed offsets, no checksum) is enough for:** Rival 100/300 legacy colour packets; Rival 3; Aerox wired and wireless (`0x21`/`0x23`/`0x22` with the `0x40` flag and echo-read as a small per-transport rule); Rival 5; QcK Prism; Apex Gen1/Gen2/Gen3 direct reports (`0x3A`/`0x40`/`0x61` with the per-model report length); Apex 3/3 TKL zone packets; Apex OG zones; Siberia 350; Arctis 5; Arctis Nova 3; all HeadsetControl-style battery/sidetone/status queries. These are all single fixed-layout writes or simple request/response pairs.
- **Needs real code:** Rival 650 (four-packet stateful sequence with mirrored fields), Rival 700 (578-byte feature with repeated zone field), Sensei family RGB-gradient builder (duration/percent encoding), Apex 111-key key-code mapping plus the Gen1→Gen3 firmware-version probe, Arctis Nova chatmix/stateful frame skipping (`0xB0` drain), and wireless read-back synchronisation. None of this is large; one driver module per family suffices.
- **Never implement:** any save command (`0x09` legacy, `0x59` Sensei, `0x11` Aerox, `06 09`/`00 09` headsets, Apex 3 TZone `06 00 08`+`09`) — they write the device's onboard profiles/EEPROM; Lightsmith should drive volatile state only. The Rival 3 Wireless save must be skipped even if a future capture suggests it works.
- **Bridge, not dependency:** GameSense HTTP is the right answer for "any SteelSeries device while GG runs", but Lightsmith's native drivers should claim devices directly; if both are active they will fight over the hardware.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- Sensei TEN / Sensei 310 / Rival 310 colour packets are output reports, not feature reports.
- Aerox 5: the fourth zone is a separate "Reactive" command (0x26), not the layout of the other three.
- Rival 3 is matched by interface 3 only; the source gives no `ffc0` usage page.
- Aerox 3/5/9: OpenRGB sends feature report 0x2d on open. Its own comment says that packet sets DPI presets, so the packs leave it out. If colours do not apply on hardware, look there first.
- HeadsetControl's upstream is `Sapd/HeadsetControl`.
- Arctis 1 and Arctis 9: status byte 0xFF is marked unused by HeadsetControl; it does not mean charging or offline.
- Arctis 7+ and GameBuds are Nova-class, not "legacy 31-byte". The 7+ (offline flag in byte 1), Nova 7 (state in byte 3) and Nova 5 / 3P (level in byte 3, charging in byte 4) have different reply layouts.

## Corrections found while writing the packs (round 3)

A third pass over OpenRGB and HeadsetControl while writing the round 3 packs found these
errors in the sections above. Where the two disagree, this section wins.

- QcK Prism: the fourth `0x01` flag is at offset 0x19, not 0x13 (0x13 is the green byte of
  the second colour). Offsets: colour 1 at 5-7, `FF 32 C8` at 8-10 and 20-22, `0x01` at
  0x0E, 0x19, 0x1A, 0x1C; the commit is a 65-byte output report `00 0D`.
- Arctis 5: the colour report is `06 8A 42 00 20 41 00 R G B FF 32 C8 C8` (byte 3 is zero);
  all six 37-byte reports are sent for each zone change, zone id 0 = left, 1 = right.
- Arctis Nova 3: zone 0 is the right earcup (effect byte `06 AA 01`, select `06 A5 02 0A`,
  apply `06 09`) and zone 1 the left (`06 AA 00`, `06 A5 01 0A`, `06 A3`). HeadsetControl
  sends `06 09` as its save-state command after every settings change on this headset
  (lib/devices/steelseries_arctis_nova_3.hpp), so applying a colour writes the headset's
  settings. No volatile colour path is known.
- Apex 5 / 7 / Pro / 9 / Gen 3: the key table in SteelSeriesApexController.cpp has 112
  entries (the comment in SteelSeriesApexRegions.h says 111); each wire entry is
  `key code, R, G, B`, so the wire order is not row-major. Apex Pro TKL (1614) and the Apex 9
  models switch to the Gen 3 protocol by firmware version (1.19.7 or newer), not by PID.
  Apex Pro 3 (1640) is not listed in `protocol_map`, so OpenRGB drives it with the Gen 1
  protocol (0x3A direct, 0x3B onboard, no 0x4B init).
- Apex M750: the 28 unpopulated matrix positions in `keys_m[]` are written as `FF 32 00`; the
  wire layout is 6 rows x 22 columns from the bottom row up, 104 key positions in all. In
  `EnableLEDControl()`, the third 513-byte feature report keeps byte 7 = 0xFF from the second
  report (`00 00 00 00 01 00 85 FF ...`) because OpenRGB reuses the buffer without clearing it.
- Apex OG / Apex 350: each zone is an RGBA quad whose fourth byte is the active mode value
  (0x08 in OpenRGB's Direct mode); `send_usb_msg(dev, usb_buf, 32)` prefixes report id 0x00
  and writes 33 bytes (not 32).
- Rival 300 Black Ops uses the same PID as the Rival 300 (0x1710 in SteelSeriesDevices.h).
