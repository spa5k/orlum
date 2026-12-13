# Compx protocol notes

Compx (Shenzhen Compx Technology, USB VID **3554**) is the ODM silicon behind most Chinese ultralight wireless gaming mice and a family of "BY" (SinoWealth/Beken) wireless keyboards: ATK, VGN/VXE, Attack Shark, Dark Project, MCHOSE, LAMZU, Scyrox, Zaopin, Kysona, IO Aurora, EWEADN, Taidu, Kreo, Akko, HATOR, Monka and others all ship Compx mice or receivers, and the owner's **keyboard receiver `3554:fa09`** ("Compx 2.4G Wireless Receiver", a Beken BK3632 radio) is the shared dongle of the AULA F75 / H108 / LEOBOG Hi75C Pro class of keyboards (see `aula.md` for its keyboard-config protocol). There are five protocol families worth implementing: (1) the **17-byte report-0x08 register protocol** on usage page `ff02:0002` (mice on cable or dongle, plus battery on the *older-generation* fa09 keyboard receivers — some F75 batches and the LEOBOG Hi75C Pro answer it); (2) the newer **64-byte `0x72`-tagged protocol** on `ff05:0001` (ATK A9 Pro Max 2.0, NearLink R1 NK, ATK Zero); (3) the **keyboard battery frames** on the fa09 receiver — two classes decided by the dongle firmware, which the descriptor shows: a 20-byte report 0x13 collection speaks the BY keyboard relay protocol (`13 4a …` battery, and the full config/lighting vocabulary documented in `aula.md` — the owner's F75 is this class), a 17-byte report 0x08 collection answers the Compx query; (4) the **ATK magnetic-switch keyboards** ("gtech" 64-byte protocol, ATK68 family) and ATK "Evision" keyboards (`ff1c:0092`); (5) the SinoWealth G5KB keyboard config protocol, which runs over the keyboard's *cable* interface only — the fa09 dongle does not relay the 520-byte feature frames (documented in `aula.md`). Implement first: the 17-byte protocol (dozens of mice) and the 20-byte fa09 battery variant (the owner's receiver), then the gtech keyboard protocol if an ATK magnetic keyboard appears.

## Sources

- ClickSync — https://github.com/Nuitfanee/ClickSync — **GPL-2.0-only** (LICENSE states version 2 with no "or later"; facts only, no porting). `src/protocols/protocol_api_atk.js` — complete WebHID implementation recovered from ATK HUB; `src/protocols/protocol_api_{chaos,crdrkao,ninjutso,rapoo}.js` identify the non-Compx siblings.
- compx-pair — https://github.com/a-simeshin/compx-pair — **no licence file (facts only)**. `docs/protocol.md` — opcode table from the hub.atk.pro `SZt` enum, receiver interface map, pairing procedure, hardware verification on a Dark Project ME5 Pro.
- atk-control — https://github.com/NasirA1991/atk-control — **MIT**. `docs/PROTOCOL.md` — register map, 0xFF05 64-byte protocol, model notes (CID/MID families), hardware verification matrix, EEPROM/commit behaviour.
- OpenMouse Project — https://github.com/OpenMouse-Project/mouse-protocol — **AGPL-3.0-or-later (facts only)**. `src/atk/index.ts` — DPI encodings per sensor family, ATK_COMPX_COMMAND table, R1 profile banks, macro slot format; `captures/vxe-r1-pro/` — ATK HUB receiver sessions.
- atk68 — https://github.com/bsdrop/atk68 — **MIT**. `PROTOCOL.md` — the ATK68/gtech magnetic keyboard protocol, reverse-engineered from the ATK HUB bundle and verified on firmware 1.25.
- atk-hub-linux — https://github.com/Kamrulhasan12345/atk-hub-linux — **no licence file (facts only)**. `linux/atkhub.py` — 0xFF05 mouse protocol implementation (lighting command, memory map, dongle version); `linux/models.py` — the ATK HUB CID/MID → model/sensor table.
- atk-tool — https://github.com/noosxe/atk-tool — **MIT** (protocol notes referenced by atk-control PR #15 for the A9 Pro Max battery query).
- HaloBattery — https://github.com/HeyOkay/HaloBattery — **GPL-3.0-or-later**. `docs/protocols.md` (the single richest source: byte layouts for every Compx keyboard variant, hardware-confirmed per issue; its keyboard section states the 20-byte collection "belongs to" the G75 Pro/F99 class and that its MCHOSE provider only writes to an `fa09` collection whose Windows-reported output report is 20 bytes, leaving the 17-byte F75 / Hi75C Pro units to the Pulsar reader), `src/HaloBattery.Core/Providers/Vendors/Shared/CompXProtocol.cs` (17-byte frame exactly), `Providers/Vendors/PulsarProvider.*` (17-byte reader + CID/MID model read), `Providers/Vendors/MchoseProvider.*` (20-byte `13 4A` keyboard frame), issue #360 (AULA F87 Pro on fa09).
- Wireless-Device-Battery-Monitor (BatteryHub) — https://github.com/ferloom/Wireless-Device-Battery-Monitor and https://github.com/krisgfx9/Wireless-Device-Battery-Monitor — **GPL-3.0-or-later**. README supported/unsupported lists (hundreds of confirmed 3554/373b/3710 ids).
- mouse_tray — https://github.com/Fan4Metal/mouse_tray — **no licence file (facts only)**. `mouse_tray/drivers/chipset/nordic52.py` (17-byte Compx family + model table), `nordic54.py` (ATK Zero 64-byte 0x72 protocol, documented exhaustively).
- WirelessBattery — https://github.com/LargeAkon/WirelessBattery — **MIT**. README family overview (Compx 17-byte page-FF02 coverage across brands; Nordic 54; feature-report-0x83 families).
- Voltide — https://github.com/sdparklab/Voltide — **MIT**. ATK 8K dongle `373b:1278` SET_REPORT transport + checksum note.
- vxe-battery-tray — https://github.com/ivancacic/vxe-battery-tray — **MIT**. `PROTOCOL.md` — byte-exact battery exchange for `373b:1085`, reply layout, robustness notes.
- Vendor web hubs read as data (by the projects above and directly): ATK HUB `https://hub.atk.pro/` (bundle CDN `https://bpcdn.atkgear.com/hub-v3/production/<version>/static/…`; bundle `keyboard-info.util-D8BvmqVT.js` of hub 3.2.29 downloaded to `D:\LightsmithRE\compx\vendor\atk-hub-js\` and read as data — contains the vendor's full VID/PID → keyboard-model map); MCHOSE M HUB `https://www.mchose.com.cn/` (`assets/main-DQZs6ZzX.js`, SHA-256 recorded by HaloBattery); G-Wolves `mouse.xyz` (Compx class); Pulsar web driver `bbb.pulsar.gg/cMouse` (`cfg.json` v1.3.14, `devicename.json`); Lofree Control HUB `https://lofree.tech/home` (`index-BTVblIUr.js`).
- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — **no Compx/3554/373b/3710 support found** (full-tree grep of the local clone); no SPDX tags recorded because no file was used. libratbag, openrazer, liquidctl, HeadsetControl and VIA `keyboards` clones: also no Compx coverage.

## Device table

Receivers are shared across products; a receiver PID names a dongle, not a model (the paired mouse is identified by CID/MID command `0x10`, not by USB id). "Cable" = the mouse plugged in via USB-C.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
|---|---|---|---|---|---|
| Compx 2.4G Wireless Receiver (AULA F75 / H108 / LEOBOG Hi75C Pro dongle), 17-byte class | keyboard | 3554:fa09 | 2.4 GHz receiver, ff02:0002 with **17-byte report 0x08** | G5KB config on the cable + compx17 battery | vendor KB.ini; HaloBattery #247/#257 |
| **Same receiver, 20-byte class (the owner's unit: AULA F75; also F99, MCHOSE G75 Pro/GX87/K87/G98/K99 V2, KZZI K75)** | keyboard | 3554:fa09 | 2.4 GHz, ff02:0002 with **20-byte report 0x13** (+ ff04:0002 8-byte feature id 6, not written) | BY keyboard relay protocol: `13 4a` battery + `13 05` model + `13 88` live frames + config/palette blocks (full frames in `aula.md`) | owner's descriptor read; sanshoku (bench-tested on a real F75 receiver); OpenRGB #5166; M HUB bundle; BatteryHub |
| Same receiver, AULA F87 Pro variant | keyboard | 3554:fa09 | 2.4 GHz, ff02:0002 | own (undocumented) battery command | HaloBattery #360 |
| AULA F65 / some F75 batches / Redragon K673 on the BY receiver | keyboard | 3554:fa09 | 2.4 GHz | none documented (answers nothing) | BatteryHub unsupported list |
| Lofree Flow Lite84 receiver | keyboard | 3554:fa0a and 05ac:024f | 2.4 GHz, ff02:0002 | Lofree 17-byte keyboard-variant battery | HaloBattery #557 |
| VXE R1 Pro Max (dongle) | mouse | 3554:f58a | 2.4 GHz, ff02:0002 | compx17 | OpenMouse drivers/atk; HaloBattery #87 (hardware) |
| VXE R1 Pro Max (cable) | mouse | 3554:f58c; some units 373b:1273 | USB, ff02:0002 | compx17 | HaloBattery #87 |
| VXE R1 SE / SE+ (dongle) | mouse | 3554:f58e | 2.4 GHz, ff02:0002 | compx17 | mouse_tray nordic52.py |
| VXE R1 SE+ (cable) | mouse | 3554:f58f | USB, ff02:0002 | compx17 | mouse_tray nordic52.py |
| VXE R1 SE+ (1K dongle, Beken) | mouse | 373b:1085 | 2.4 GHz, ff02:0002 | compx17 | vxe-battery-tray (byte-exact, hardware) |
| VGN Dragonfly 4K receiver | mouse | 3554:f505 | 2.4 GHz, ff02:0002 | compx17 (4K ceiling) | atk-control hardware; HaloBattery #323 |
| VGN Dragonfly F1 (cable) | mouse | 3554:f506 | USB, ff02:0002 | compx17 | HaloBattery #323 |
| LAMZU Atlantis Pro 1K receiver | mouse | 3554:f50d | 2.4 GHz, ff02:0002 | compx17 | HaloBattery #408 |
| LAMZU Atlantis Pro / Thorn (cable) | mouse | 3554:f50f | USB, ff02:0002 | compx17 | HaloBattery #408; protocol-fixture-evidence |
| LAMZU Thorn 4K receiver | mouse | 3554:f510 | 2.4 GHz, ff02:0002 | compx17 | HaloBattery protocol-fixture-evidence.md |
| VGN F1 Pro (dongle / cable) | mouse | 3554:f503 / 3554:f502 | 2.4 GHz + USB | compx17 | mouse_tray nordic52.py |
| VGN F2 Pro Max (dongle / cable) | mouse | 3554:fb3e / 3554:fb3d | 2.4 GHz + USB | compx17 | mouse_tray nordic52.py |
| Zaopin Z2 Mini ("Compx rebrand", receiver / cable) | mouse | 3554:f524 / 3554:f526 | 2.4 GHz + USB | compx17 | mouse_tray nordic52.py |
| Zaopin Z2 4K receiver | mouse | 3554:f527 | 2.4 GHz, ff02:0002 | compx17 | HaloBattery; BatteryHub (level+charging+mV) |
| Scyrox V8 (dongle / cable) | mouse | 3554:f5f7 / 3554:f5f6 | 2.4 GHz + USB | compx17 | mouse_tray nordic52.py |
| VGN Y2 (dongle / cable) | mouse | 3554:fb56 / 3554:fb57 | 2.4 GHz + USB | compx17 | WirelessBattery profile table |
| Dark Project ME5 Pro (cable) | mouse | 3554:fb2d | USB, ff02:0002 (+ff03/04/05) | compx17 | compx-pair (hardware) |
| Dark Project ME5 1K receiver | mouse | 3554:f5b9 | 2.4 GHz, ff02:0002 | compx17 | compx-pair (hardware) |
| Dark Project ME5 8K receiver | mouse | 3554:f5bc | 2.4 GHz, ff02:0002 (+ff06) | compx17 | compx-pair |
| Dark Project Nexus receiver | mouse | 3554:f53e | 2.4 GHz | compx17 | BatteryHub supported list |
| Attack Shark R5 Ultra 8K receiver | mouse | 3554:fb44 | 2.4 GHz, ff02:0002 | compx17 | HaloBattery `docs/protocols.md` |
| IO Aurora (receiver / cable) | mouse | 3554:fb08 / 3554:fb09 | 2.4 GHz + USB | compx17 | HaloBattery |
| IO Aurora Pro / "BY" receiver | mouse | 3554:fb3f / 3554:fb40 | 2.4 GHz, ff02:0002 | compx17 | BatteryHub lists (fb40 also cited as a BY keyboard receiver id) |
| Kreo Anzu | mouse | 3554:fb5c | 2.4 GHz | compx17 | BatteryHub supported list |
| VGN DragonFly F1 SE | mouse | 3554:fb50 | 2.4 GHz | compx17 | BatteryHub supported list |
| Akko 8K receiver | mouse | 3554:fb2a | 2.4 GHz | compx17 | BatteryHub supported list |
| Monka | mouse | 3554:f5e4 | 2.4 GHz | compx17 | BatteryHub supported list |
| Redragon (Compx) receiver | mouse | 3554:f55d | 2.4 GHz | compx17 | BatteryHub supported list (M916 Pro 1K, M913, G49) |
| Taidu TSG808 receiver | mouse | 3554:f5d5 | 2.4 GHz | compx17 | BatteryHub supported list |
| EWEADN Z7 | mouse | 3554:f515 | 2.4 GHz | compx17 (not yet read by BatteryHub) | BatteryHub unsupported list |
| ATK F1 Ultimate (dongle / cable) | mouse | 373b:1031 / 373b:102e | 2.4 GHz + USB, ff02:0002 | compx17 | mouse_tray nordic52.py; Voltide |
| ATK A9 Ultimate (8K dongle / cable) | mouse | 373b:11d9 / 373b:11b6 | 2.4 GHz + USB, ff02:0002 | compx17 | atk-control issue #11 (hardware) |
| ATK F1 V3 Ultimate+ 8K dongle | mouse | 373b:1278 | 2.4 GHz, ff02:0002 (SET_REPORT transport) | compx17 | HaloBattery #571; Voltide |
| ATK A9 Air+ (cable) | mouse | 373b:12a7 | USB, ff02:0002 | compx17 | HaloBattery #571 |
| ATK X1 Pro 1K dongle | mouse | 373b:101a | 2.4 GHz, ff02:0002 | compx17 | HaloBattery #230 (hardware) |
| ATK Fire X 8K | mouse | 373b:101b | 2.4 GHz, ff02:0002 | compx17 | HaloBattery |
| ATK X1 Ultimate (dongle / cable) | mouse | 373b:11a7 / 373b:103d | 2.4 GHz + USB | compx17 | Voltide |
| ATK MAD R / VXE MAD R (8K dongle / cable) | mouse | 373b:1040 / 373b:104c | 2.4 GHz + USB, ff02:0002 | compx17 | mouse_tray; atk-control hardware |
| VXE MAD R (dongle / cable) | mouse | 373b:104d / 373b:103f | 2.4 GHz + USB | compx17 | mouse_tray nordic52.py |
| ATK X1 Pro Max (receiver / cable captures) | mouse | 373b:108c / 373b:108b | 2.4 GHz + USB | compx17 | HaloBattery protocol-fixture-evidence |
| ATK/VXE 1K receivers (shared NANO dongle) | mouse | 373b:1216 | 2.4 GHz | compx17 + ff05 | atk-control; HaloBattery; OpenMouse BITMOUSE codec |
| NK mouse 8K NANO dongle | mouse | 373b:11dc | 2.4 GHz, ff05:0001 | compx ff05 (64-byte) | atk-control; BatteryHub |
| ATK A9 Pro Max 2.0 NK (cable) | mouse | 373b:1264 | USB, ff05:0001 | compx ff05 (64-byte) | atk-control |
| VXE R1 NK NearLink (cable / NANO dongle) | mouse | 373b:124c / 373b:1216 | USB + 2.4 GHz, ff05:0001 | compx ff05 (64-byte) | atk-control (command-by-command mapped) |
| ATK Zero (cable) | mouse | 373b:1154 | USB, ff05:0001 | nordic54 (0x72 battery) | mouse_tray nordic54.py |
| ATK Zero ("8k dongle-L1" / "L0" receivers) | mouse | 373b:1155 / 373b:124f | 2.4 GHz, ff05:0001 | nordic54 (0x72 battery) | mouse_tray nordic54.py |
| ATK Dragonfly A9 NB Ultra | mouse | 373b:11f4 | 2.4 GHz | compx17 family | BatteryHub supported list |
| ATK Z87 dongle | keyboard | 373b:1012 | 2.4 GHz, ff1c:0092 | atk evision keyboard battery | HaloBattery (BatteryHub drivers) |
| ATK V75X ("ATK V75X 2.4G Dongle") | keyboard | 320f:5088 | 2.4 GHz, ff1c:0092 | atk evision keyboard battery | HaloBattery (hardware-confirmed) |
| ATK V75X (cable) | keyboard | 320f:5055 | USB, ff1c:0092 | atk evision keyboard battery | HaloBattery PR #368 (hardware) |
| VGN N75 Pro (alias on the same dongle) | keyboard | 320f:5088 | 2.4 GHz, ff1c:0092 | atk evision keyboard battery | HaloBattery |
| ATK68 / ATK75 gtech magnetic keyboards | keyboard | 1a81:207e / 1a81:2075 / 1a81:2082 / 1a81:2083 / 1a81:2087 | USB (also dongles), ff01 vendor interface | gtech (ATK68 protocol) | atk68 (hardware); ATK HUB bundle map |
| ATK RS6/RS7/RS8, kb_60/68/87/100/108, a87, a98, A87/A98/V75X Ultra (hub model map) | keyboard | dozens of PIDs under 373b (0x1005, 0x1012, 0x1013, 0x1112, 0x111e, 0x114d, 0x1241–0x1255, …) | USB + 2.4 GHz | ATK HUB keyboard families | ATK HUB `keyboard-info.util` bundle (vendor data) |
| ATK A87 Ultra 8K receiver | keyboard | 372e:106c | 2.4 GHz | ATK HUB keyboard family | ATK HUB bundle map (`vendorId 14126`) |
| ATK N9 V2 Ultimate headset | headset | 373b:1262 | 2.4 GHz | own 64-byte report 0x55 | Voltide |
| MCHOSE K87 receiver ("MCHOSE 2.4G") | keyboard | 41e4:2001 | 2.4 GHz, ff02:0002 (20-byte) | BY 20-byte relay (battery `13 4a` confirmed; same vocabulary as fa09) | HaloBattery #378; M HUB bundle |
| MCHOSE G98 Pro | keyboard | 41e4:2004 | 2.4 GHz, ff02:0002 (20-byte) | BY 20-byte relay | HaloBattery #378; M HUB bundle |
| MCHOSE "BY" receiver (F75/F87 Pro/F99/MCHOSE keyboards) | keyboard | 3554:fb40 (also cited) | 2.4 GHz | MCHOSE/AULA battery reads | BatteryHub README |
| VXE/VGN R1 Pro family dongles on Pulsar-style silicon | mouse | 3710:5406 (8K dongle), 3710:5502 (LED 8K dongle), 3710:3414 (cable) | 2.4 GHz + USB, ff02:0002 | compx17 | HaloBattery #164/#660 (hardware) |
| Pulsar X2 V3 family (Sonix silicon) | mouse | 3710:5402 / 3710:5403 / 3710:3402 | 2.4 GHz + USB | sonix family (not Compx) | BatteryHub |
| Royal Kludge RK98 Compx-family receiver | keyboard | 25a7:fa70 | 2.4 GHz | none documented (Areson 25A7) | HaloBattery #179 |
| Dareu A950 Air / Wing (Areson silicon, Compx-style 17-byte reads) | mouse | 260d:1175/1193, 260d:1154/1196 | 2.4 GHz + USB | compx17-style | mouse_tray nordic52.py; BatteryHub |

## Protocol families

### compx17 — the 17-byte report-0x08 register protocol (usage page `ff02`, usage `0002`)

- **Transport:** HID output + input reports, report id **0x08**, 17 bytes on the wire (report id + 16-byte payload). No feature reports. Windows: write a 17-byte output report, read a 17-byte input report; pick the interface-1 collection with `usagePage == 0xFF02 && usage == 0x0002` — the first collection on that interface is often a different one that never answers. Some dongles (e.g. `373b:1278`) **refuse WriteFile** and need the frame sent as `HidD_SetOutputReport` (SET_REPORT) with the reply read from the same handle; try the normal write first, fall back to SET_REPORT.
- **Frame layout (16-byte payload):**

| Offset | Length | Meaning |
|---|---|---|
| 0 | 1 | OP (operation code) |
| 1 | 1 | CTX, always 0x00 |
| 2 | 1 | ADDR_H — register address high byte |
| 3 | 1 | ADDR_L — register address low byte |
| 4 | 1 | LEN — data length (0 for a pure query, ≤ 10 for writes) |
| 5–14 | 10 | DATA |
| 15 | 1 | CHK |

- **Checksum rule (stated precisely):** `CHK = (0x4D − (sum of payload bytes 0..14)) & 0xFF`. Equivalently, **the 17 on-wire bytes (report id counted in) sum to 0x55 mod 256**, i.e. `CHK = (0x55 − 0x08 − sum(bytes 1..15)) & 0xFF`. Replies use the same rule and must be verified; replies whose checksum fails are refused, never displayed.
- **Operation codes** (`SZt` enum from the hub.atk.pro bundle): `0x03` GetWirelessMouseOnline (link state + radio id), `0x04` GetBatteryLevel, `0x05` SetWirelessDonglePair, `0x06` GetWirelessDonglePairResult, `0x07` SetEEPROM (register write), `0x08` GetEEPROM (register read), `0x09` restoreFactory, `0x0d` enterUsbUpgradeMode, `0x0e`/`0x0f` GetCurrentConfig/SetCurrentConfig (4 onboard profile banks), `0x10` GetMouseCIDMID, `0x12` GetMouseVersion, `0x13` DongleExitPair, `0x14` receiver LED effect, `0x16` long-range mode, `0x1d` GetDongleVersion, `0x5a`/`0x5b` upgrade status reports. Control ops use ADDR=0.
- **Reply layout:** `08 <op echo> <status 00=ok> <addr echo> … <len> <data…> <chk>`; reply data effectively starts at byte 6 of the 17-byte frame. Match replies by operation code in byte 1 (and address for register reads).
- **Value pairs:** single settings travel as `[val, (0x55 − val) & 0xFF]`; 4-byte words travel as `[b0, b1, b2, (0x55 − b0 − b1 − b2) & 0xFF]` ("Sum55 words").
- **Register map:**

| Address | Meaning | Layout |
|---|---|---|
| 0x0000 | system row (6 bytes) | polling pair @0, DPI slot-count pair @2, active-stage pair @4 |
| 0x000A | lift-off distance (2 bytes, pair) | vendor level index; `1`=1 mm, `2`=2 mm, `3`=0.7 mm (0.7 mm only on PAW3950/DM); some units store an unmapped level 6+ — show "level N (unmapped)" rather than guessing |
| 0x000C | DPI stages, 8 bytes each | per stage: 4-byte DPI word (X lo, Y lo, mode nibbles, sum-55 ck) + 4-byte aux word |
| 0x002C / 0x0034 | DPI stage colours | two per 8-byte block: `[r, g, b, sum55-ck]` each (stage 1+2 @0x002C, 3+4 @0x0034, 5+6 @0x003C) |
| 0x004C | DPI indicator LED (8 bytes) | `[mode, ck, 0x80, 0xd5, speed?, ck, tail…]`; mode 0 off / 1 steady / 2 breathing (firmware-recognised canned blocks observed) |
| 0x0060–0x0074 | button assignments | 4-byte records per button; class 0 = that slot's factory default |
| 0x0100 | shortcut/key-seq slots (32 bytes each) | R1 shortcut base |
| 0x00A9 | advanced params (10 bytes) | `[debounce pair, motionSync pair, sleep pair (unit 10 s), straight-line/linear pair, ripple pair]` |
| 0x00B5 / 0x00B9 | sensor performance mode | 0 Basic, 1 Competitive, 2 Competitive MAX, 3 Competitive MAX 13K |
| 0x00BD | sensor rotation | `[angle pair (signed), enable pair]`; often unprogrammed — read-only |
| 0x0300 | R1 macro slots | 384-byte slots × 12; 31-byte header + 4-byte steps, max 70 actions |

- **Polling codes:** `08`=125, `04`=250, `02`=500, `01`=1000, `10`=2000, `20`=4000, `40`=8000 Hz.
- **DPI word encoding:** axis value = 16-bit code with a 4-bit mode nibble. ≤ 10000 DPI: `code = dpi/10 − 1`. Above 10050: step-50 encoding `code = (dpi − 10050)/50` with mode bit 1 set. DPI > 30000 uses a ×2 double flag (mode bit 0), dividing by 2 before encoding. The 4-byte word is `[x_lo, y_lo, (y_nibble<<4)|x_nibble, sum55-ck]`. The sensor family decides the valid DPI ladder — always decode against the model's sensor table (PAW3395SE, PAW3950Ultra "ultra" encoding, PAW3955MASTER, PAW3315 origin-is-min, …); the same bytes decode differently per sensor.
- **Battery (op 0x04):** reply byte 6 = percent 0–100, byte 7 = charging/on-cable flag (non-zero = charging), bytes 8–9 = pack voltage **big-endian** in millivolts. Example from a VXE R1 SE+: `08 04 00 00 00 02 5f 00 10 00 … d8` = 95 %, not charging, 4096 mV. A sleeping mouse does not answer — one wiggle wakes it; treat timeouts as "asleep", never as a stale 0 %. An older variant command `0x17` (battery = byte 5 × 2, capped 100) exists on some models but returns non-battery data on others — do not use it blindly.
- **Identity:** op `0x10` returns `[status, …, cid @6, mid @7, …]` (customer id / model id). The model comes from the (cid, mid) table, never from USB ids — ATK HUB's table is reproduced in atk-hub-linux `models.py` (e.g. `2,8` = VXE R1 NK/PAW3395SE, `2,31` = VXE R1 SE+/PAW3315, `1,3` = ATK Ghost Ultimate/PAW3950Ultra, `2,54` = MAD R+). Op `0x12` returns the mouse firmware version (only after the mouse is awake).
- **Lighting/RGB:** there is **no per-LED direct-colour command** in this family. Colour control = the four/six DPI stage colours at 0x002C+ (`[r,g,b,ck]` RGB order) and the DPI LED effect at 0x004C; receiver LED effect via control op `0x14` (0–3). Setting one static colour for the device is not possible; only stage colours.
- **Keep-alive:** none.
- **Flash/EEPROM:** command names say SetEEPROM, but per atk-control's hardware testing the writes update the **active working profile** and are not necessarily in flash; the firmware flushes the working profile when the active profile changes. The vendor tool commits by switching profile away and back. Lightsmith should treat writes as volatile and never try to force a flash write.
- **Pairing (mouse ↔ receiver):** read cid/mid (0x10, cable required once), send op `0x05` with `[cid, mid]` to the receiver, unplug the cable, hold left+right+wheel ~3 s, poll op `0x06` (status 1 waiting + countdown, 3 paired, 2 failed). Real success is the mouse answering `0x04` through the receiver.

### compx-ff05 — the 64-byte `0x72` protocol (usage page `ff05`, usage `0001`)

Used by newer ATK/VXE mice (A9 Pro Max 2.0 family, NearLink R1 NK, A9 Plus 3.0, VXE Dragonfly R2) and, in a battery-only variant, by the ATK Zero (nordic54). Distinct from the Incott 9-byte ff05 feature protocol used by the SC900 Pro (`aula.md`).

- **Frame (64 bytes incl. report id):** `08 <checksum> 72 <param_len> <sn> <target> <command> <cmd_len> <data…>`, where `checksum = sum(frame[2..63]) & 0xFF` (excludes the report id and itself). Writes are output reports; replies are input reports `08 72 <status> <sn> <target> <command> <len> <data…>`. Status `0xff` = error; `0x73` = unsolicited device event (ignore while a command is in flight). `target` = 1 for a mouse behind the receiver, 0 for the dongle itself / wired mouse.
- **Commands:** polling `0x01`, DPI `0x02`, LOD `0x03`, buttons `0x05`, macro `0x06`, battery `0x07`, config `0x09`, profile `0x0a`, angle snap `0x0b`, ripple `0x0c`, motion sync `0x0d`, charging `0x0f`, reset `0x13`, **lighting `0x14`** (`param_len 6`, sub 3, data `[mode, brightness, speed]`; modes 0 off / 1 breathing / 2 steady, brightness 0–255, speed 10–20), sleep `0x15`, debounce `0x16`, read memory `0x17` (≤ 10 bytes per chunk), firmware `0x1c`, sensor mode `0x1f`, identity `0x4a`, receiver online `0x81`, dongle version `0x88` (`0x136` decimal in the atk-hub-linux listing).
- **Memory map (read memory cmd 0x17):** DPI block 1–66, sensor mode 74, LED 76–78, buttons 82–111.
- **Battery reply:** charge percentage followed by pack voltage **little-endian** in millivolts (`52 c6 0f` = 82 %, 4038 mV) — note the endianness flip versus compx17. Settings write directly to the active profile; no profile bounce needed.
- **Quirks:** DPI table size byte always reads 8 (trim unused zero slots); a button slot written back to its factory default reads as class 0; LOD is a **level** (config byte 5, `+1` on read, `−1` on write), not a distance; the receiver's own firmware answers dongle command `0x88` (e.g. 1.0.19 vs mouse 1.0.14); after a firmware update the dongle's manufacturer string changed from `ATK` to `MADLIONS`, so never key on strings.
- **ATK Zero battery variant (nordic54, hardware-documented):** `08 7d 72 02 00 00 07 01 00 …` — byte 2 = command 0x72, byte 5 = link index (0 cable, 1 dongle; wrong index = stale answer flagged by status), byte 6 = sub-index 7 (battery). Reply: byte 2 status (0 answered / 1 not), byte 3 payload length, byte 7 percent (0x64 = 100 %), bytes 8–9 cell voltage **little-endian** mV on the cable only (junk over the air). Byte 1 of the request is ignored by the device.

### Keyboard battery frames on the Compx "BY" receiver (`3554:fa09` and friends)

The owner's receiver exposes interface 0 = boot keyboard (`0001:0006`), interface 1 = combined mouse/consumer/system collections **plus the vendor collections `ff02:0002` and `ff04:0002`**. Which battery frame works is decided by the **dongle firmware class**, and the descriptor shows which: a `ff02:0002` collection with Windows-reported **20-byte output/input report id 0x13** is the BY keyboard relay class; one with a **17-byte report id 0x08** is the older Compx register class. Pick by descriptor, stop at the first valid, checksum-checked reply, and never send a frame to a collection whose Windows-reported output length does not match it:

1. **20-byte BY keyboard relay frame (the owner's unit — AULA F75, current batches; also AULA F99/F99 Pro, MCHOSE G75 Pro / K87 / G98 / GX87 / K99 V2, KZZI):** output `13 4a <total> <idx> 00 … <chk>` — command `0x4a`, body empty; the measured variants are `13 4a 00 … 5d` (total/idx zeroed, sanshoku) and `13 4a 01 00 00 … 5e` (vendor app, M HUB template; `5e` = sum of bytes 0..18). Reply `13 4a 01 00 02 <level> <state> 00 … <chk>`: **level at byte 5** (1–100), **state at byte 6** (`0x01` = on battery, `0x10` = on cable — the level pins at 100 there, so report charging with no level), checksum = sum of bytes 0–18 mod 256; the reply's command echo may carry bit 7 (mask `& 0x7f` when matching), and the receiver pushes unsolicited `0x0a` status frames on the same report — skip anything that is not the expected reply. A keyboard just switched to 2.4 GHz misses the first question: retry once after ~200 ms. Hardware-confirmed: sanshoku bench on a real F75's receiver (Windows, 2026-10-07), BatteryHub's supported list (F75/F87 Pro/F99), OpenRGB issue 5166 captures (F99), HaloBattery G75 Pro capture (`13 4a 01 00 02 2f 01 … 90` = 47 %). The same channel also carries the model query (`13 05`, model byte at reply byte 10 — `0xCD` F75), live lighting frames (`13 88`) and the config/palette blocks: the full protocol is in `aula.md`.
2. **17-byte Compx query (older F75 batches, H108, LEOBOG Hi75C Pro):** output `08 04 00 00 … 00 49` — command 0x04, all-zero body, final byte `0x49` (chk = `0x4d − 0x04` = `0x55 − 0x0c`). Reply: 17-byte input report, level byte 6, charging byte 7, mV bytes 8–9. The collection's Windows-reported **output report length is exactly 17** on these units; HaloBattery #247/#257 read such F75/Hi75C Pro units — the owner's unit is *not* one of them.
3. **AULA F87 Pro:** answers a **different command entirely** (HaloBattery #360); the frame is not public yet. AULA F65, some F75 batches and Redragon K673 answer nothing documented — do not guess commands at them.
4. **Lofree-style keyboard variant (`3554:fa0a`, `05ac:024f`):** 17-byte frame, report id 08, **keyboard flag `0x80` at index 5**, full-frame sum 0x55; op `03` (online check) must report online before op `04` returns percent at index 6 / charging at index 7.
5. Some keyboards push unsolicited battery frames by themselves (BatteryHub "listens" for them); a listen-only capture is the safe first step before writing anything.

Sleeping keyboards do not answer; idle keyboards may wake on the query itself and deliver a phantom keystroke to the desktop — rate-limit reads to shortly-after-input windows like HaloBattery does.

### ATK "gtech" magnetic keyboard protocol (ATK68 family)

- **Transport:** 64-byte in/out reports, **report id 0**, on the vendor usage-page `0xFF01` collection (pick `usage_page >= 0xFF00`). No feature reports, **no checksum**. Frame: byte 0 command id (echoed in the reply), byte 1 length, byte 2 selector/first data byte (request) or result code (reply, 0 = ok), byte 3+ data. Request and reply data start one byte apart — check both.
- **Commands (`UTt` enum):** info `0x12`, online `0x13`, N-key-rollover `0x14`, one-key action `0x15/0x16`, all-key action `0x17/0x18`, WASD switch `0x19/0x1a`, win/mac `0x1b/0x1c`, win lock `0x1d/0x1e`, **save storage `0x21`** (⇒ flash commit, use sparingly), **reset storage `0x22`** (factory reset — avoid), report rate `0x23/0x24` (index 0–6 = 125…8000 Hz; a real change can re-enumerate the device — apply last), key debounce `0x25/0x26`, low latency `0x27/0x28`, bottom trigger `0x29/0x2a`, profile `0x2b/0x2c`, actuation `0x40–0x43`, **lighting `0x44/0x45`**, macro `0x46/0x47`, async data `0x48`, custom light `0x49/0x4a`, all-key actuation `0x4b/0x5c`, rapid trigger `0x4c–0x5b`, dynamic keystroke `0x4e/0x4f`, mod-tap `0x50/0x51`, toggle key `0x52/0x53`, SOCd `0x61/0x62`, OKS `0x63/0x64`.
- **Lighting:** GET body **must be length 0** (`[0,0]`; length 1 errors with result 0xff); reply data `[enabled, mode, brightness, speed, r, g, b, colorful]`. SET body `[len=8, enabled, mode, brightness, speed, r, g, b, 0, colorful]`; brightness 0–8, speed 0–4. Modes: 0 spectrum cycle, 1 static, 2 wave L→R, 3 breathing, 4 snake, 5 reactive, 6 rotate, 7 wave-to-centre, 8 fountain, 9 laser, 10 custom. Static colour = mode 1 + RGB bytes (**RGB order**); mode 10 + custom light (`0x49/0x4a`) is the per-key path. Verified on hardware (firmware 1.25).
- **Keep-alive:** none. **Flash:** only `0x21`/`0x22` touch storage; skip them.

### ATK "Evision" keyboard battery (`ff1c:0092`)

ATK Z87 dongle (`373b:1012`, product string must match "ATK Z87 Dongle"), V75X dongle/cable (`320f:5088` / `320f:5055`), VGN N75 Pro alias: send output report `04` followed by 31 bytes — a little-endian request id, command `1a`, then zeros. The input report echoes id and command; **payload bytes 7 and 8 are percentage and charge state** (`1` = charging; `2` = vendor-documented charging variant; `ff` command byte = keyboard asleep). No handshake needed; confirmed on real V75X hardware (receiver and cable). Rate-limit: the query can wake an idle keyboard, so only poll shortly after real input.

### Hardware check of the owner's receiver (2026-12-13)

**Measured on the owner's receiver (AULA F75, 2026-12-13).** Interface 1 collections: `ff02:0002` with one 20-byte report, **id 0x13**, input and output (no report 0x08, no feature reports); `000c:0001` (input 0x05, 3 B); `0001:0080` (input 0x03, 2 B); `0001:0006` (input 0x04, 21 B); `0001:0002` (input 0x07, 8 B); `ff04:0002` (feature 0x06, 8 B). Interface 0 is the boot keyboard (9 B in, 2 B out). So this F75 is of the **20-byte class**, and the 17-byte `08 04` frame below never reached it: Windows pads a short write to the collection's report length, so the old pack sent `08 04 00 … 49 00 00 00` with an id the collection does not declare, and got no answer. The 20-byte frame answered at once: `13 4a 01 00 … 00 5e` → `13 4a 01 00 02 64 01 00 … 00 c5` (100 %, flags 0x01 = full, not on the cable; the checksum is the sum of bytes 0..18). A sleeping keyboard answers nothing; it answered again only after typing. Windows also accepts an over-long write and truncates it, so the frame length alone does not protect the other class: the pack engine only sends a property request whose report id and length the opened collection declares in its report descriptor.

## Vendor software

Downloaded / fetched (static inspection only, nothing executed):

- **ATK HUB web driver** — `https://hub.atk.pro/` (login-free WebHID app; HTML fetch returned nothing from this network region, so the bundle was taken from the official CDN path pattern documented by atk68): `https://bpcdn.atkgear.com/hub-v3/production/3.2.29/static/keyboard-info.util-D8BvmqVT.js` (167 881 bytes, saved under `D:\LightsmithRE\compx\vendor\atk-hub-js\`). Read as data: contains the vendor's keyboard **VID/PID → model map** (`"0x373b": {…"0x1005":"atk_68_gtech", "0x1012":"kb_87", "0x1241":"atk_a87_ultra", "0x1247":"atk_v75x_ultra"…}`, `"0x1a81": {…gtech…}`, `"0x372e": {"0x106c": a87 ultra 8K receiver}`), media/key code tables, and the key-class model. The mouse protocol inside the main `index-*.js` bundle (~15 MB, obfuscated) was **not** downloaded; every protocol fact attributed to ATK HUB here was recovered from it by ClickSync, atk68, atk-control and atk-hub-linux, whose extraction notes agree with each other.
- **MCHOSE M HUB** — `https://www.mchose.com.cn/`. The previously cited `assets/main-DQZs6ZzX.js` no longer exists (404 as of this session); the current app bundle was downloaded as data to `D:\LightsmithRE\compx\vendor\mchose-js\` (`main-BJ5gWLeC.js`, 6 311 502 bytes, plus chunks; nothing executed). It confirms the fa09 dongle is matched via its **FF04** collection and driven with 20-byte `13 <cmd>` output/input reports (report id 19), gives the per-command wireless templates (`13 4a` getBattery, `13 05` getPassWord, `13 41/01` keymap, `13 42/02` DIY light, `13 43/03` macros, `13 44/04` config block, `13 49/09` colour table, `06` reset), the 14-byte chunking with per-packet ACK, and the checksum (`crcHandler16` = sum of the frame bytes) — see `aula.md` for the assembled protocol.
- **G-Wolves web driver** (`mouse.xyz`) and **Pulsar web driver** (`bbb.pulsar.gg/cMouse`, `cfg.json` v1.3.14 + `devicename.json`) — cited by HaloBattery as independent confirmations of the compx17 framing (`checksum 0x55 minus the sum`) and the Pulsar CID/MID name table; not downloaded here.
- **Lofree Control HUB** — `https://lofree.tech/home`, bundle `index-BTVblIUr.js` (cited via HaloBattery PR #169; not downloaded).
- **Windows installer side:** no Compx-family vendor ships a Windows driver with an SDK DLL; the ecosystem is web-hub based (WebHID). No vendor binaries were downloaded for this brand. The PIXART vendor tool for the Incott family lives at `incott.net/mouse/` (WebHID, per OpenMouse captures).

## Confidence

| Claim | Confidence | Why |
|---|---|---|
| compx17 frame layout, checksum rule, op table | high | Three independent implementations agree byte-for-byte (ClickSync, compx-pair, HaloBattery `CompXProtocol.cs`); hardware-verified on ME5 Pro, R1 Pro, R1 SE+, MAD R+, Pulsar X2N |
| Battery reply layout (level 6, charging 7, mV 8–9 big-endian) | high | vxe-battery-tray example, HaloBattery parsers, multiple owner confirmations |
| Register map incl. 0x00a9/0x004c/0x002c semantics | high | Reads/writes verified with read-back on R1 Pro (1K + 4K receiver) and MAD R+ (atk-control hardware evidence) |
| DPI encodings per sensor family | high | OpenMouse `src/atk` sensor tables cross-checked against ATK HUB's model table and owner hardware reports |
| 0xFF05 64-byte protocol frame, checksum, command list | high | atk-control + atk-hub-linux agree; command-by-command verified on VXE R1 NK; A9 Pro Max writes confirmed to survive power cycle |
| ATK Zero nordic54 battery framing (link index, sub-index 7, mV LE) | high | mouse_tray `nordic54.py` documents it as measured on hardware |
| fa09 = AULA F75/H108 dongle (KB.ini evidence); F75 dongles come in **two classes** | high | Vendor `KB.ini` states `VID_Wireless=0x3554 PID_Wireless=0xfa09`; HaloBattery #247/#257 read 17-byte-class F75 units; the owner's unit measures as the 20-byte `0x13` class (descriptor read), on which sanshoku bench-tested the `13 4a` battery and `13 88` frames on a real F75 |
| 20-byte `13 4a` battery frame and reply layout (level byte 5, state byte 6: `0x01` battery / `0x10` cable; checksum = sum of bytes 0..18) | high | Four independent sources agree byte-for-byte: sanshoku (measured on an F75), HaloBattery captures (F99 Pro, G75 Pro), OpenRGB issue 5166 captures (F99), and the M HUB vendor bundle's own templates/parser (`getBattery`, `crcHandler16`) |
| F99 Pro answers the 20-byte `13 4a` frame; G75 Pro receiver reports are 20-byte | high | HaloBattery #636 and the G75 Pro measurement; checksums in the captured frames self-verify |
| F87 Pro on fa09 uses a different command | high (fact) / low (bytes) | HaloBattery #360 confirms behaviour; the frame is not published |
| CID/MID → model table completeness | medium | Table is a snapshot of ATK HUB 3.2.29; new mice appear constantly; unknown models must stay read-only |
| EEPROM writes are volatile until profile switch | medium | atk-control tested two mice; not proven universal across Compx firmware generations |
| `05ac:024f` shared with Apple | high | HaloBattery documents real collisions (F108 Pro dongle vs Lofree vs Apple keyboards) |

## Implementation recommendation

- **Generic data-driven HID pack:** the compx17 battery query and register reads/writes are pure fixed templates (report id 0x08, 16-byte payload, one checksum function) — a protocol pack with per-model capability flags (polling codes, DPI sensor table, LOD codes, register availability) covers every mouse and 17-byte-class keyboard battery. The 20-byte `13 4a` battery variant (the owner's F75 class) is equally templatable — one request, one checksum, two reply bytes — and belongs in the keyboard battery pack as a second variant selected by the Windows-reported report length (20 vs 17 bytes). Same for the ATK Evision `04…1a` keyboard frame and the Lofree variant (one flag byte difference).
- **Small real-code modules:** the DPI stage word codec (sensor-aware, ~60 lines), the 20-byte BY relay channel beyond battery (model query `13 05`, live `13 88` frames, config/palette blocks — stateful: numbered packets, per-packet ACKs, 14-byte chunking; the full protocol lives in `aula.md`), the 0xFF05 `0x72` protocol (stateful: target byte, sequence number, status handling), and pairing (op 05/06/13 flow).
- **Real code required:** the gtech magnetic-keyboard protocol (command/response mux with shifted offsets, actuation matrices, per-key rapid trigger) — worth it only if an ATK magnetic keyboard is in scope.
- **Safety:** verify every reply checksum and length before use; write only to `ff02:0002` collections whose Windows-reported output length matches the frame (17 vs 20 bytes disambiguation); never write to `05ac:024f` devices whose product string is not a known Compx dongle; never send undocumented commands to non-answering fa09 keyboards (F65 / some F75 / Redragon K673); treat unknown CID/MID models as read-only; avoid op `0x09` restoreFactory, gtech `0x21/0x22` storage commands, and any `0x0d` upgrade-mode entry.
