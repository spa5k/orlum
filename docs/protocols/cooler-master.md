# Cooler Master protocol notes

Cooler Master (USB vendor id `2516`) splits into several small protocol worlds rather than one family. The LED strip controllers come in three generations — the legacy 4-port ARGB controller (`2516:1011`) and the small/RGB variants (`2516:1000`, `2516:004f`, `2516:1007`) which all speak simple 65-byte HID command packets with a `page/command` header, and the newer ARGB Gen 2 A1 family (`2516:0173`, `2516:01c9`, `2516:01cb`) which speaks a tidy request/response protocol with read/write operations, Gen1/Gen2 port generations, a 3-packet 180-byte realtime RGB frame format and an explicit save-to-flash command. Keyboards come in three sub-protocols (MasterKeys Pro "V1", CK/SK "V2", wireless CK721/MK721/CK351 "V3"), mice in two (MM711-style and MM530/MM720/MM730-style, plus the entirely different MM712), the MP750 mousepad, AMD Wraith Prism cooler and Radeon RX 6000 GPU boxes all reuse the same `0x41/0x51/0x52` opcode skeleton with a `0x50 0x55` flash-save command, and the ARGB monitors/desks use a 7-packet colour-dump format. The official MasterPlus+ app carries a readable JSON device database (`config/DeviceList.cfg`) that confirms dozens of PIDs, and Cooler Master distributes a proprietary keyboard/mouse SDK (`SDKDLL.dll`) for third-party lighting apps — the SDK download host was unreachable at research time. Best first implementations for Lightsmith: the ARGB controller `2516:1011` and Gen 2 A1 (both fully documented and porting-legal), then MM711/MM712 mice, MP750 and the V2 keyboards; the vendor SDK is an optional bridge, never a primary path.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df`, 2026-12-12); every file below was checked for its SPDX tag in the first 15 lines — **all of them are `GPL-2.0-or-later`**, so Lightsmith may port from them. The task brief expected several Cooler Master files to be GPL-2.0-only; in the current upstream master **none are** — the whole folder carries `GPL-2.0-or-later`:

- `Controllers/CoolerMasterController/CoolerMasterControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later` (all PIDs, interface/usage-page registrations)
- `Controllers/CoolerMasterController/CMARGBController/CMARGBController.cpp` / `.h` — `GPL-2.0-or-later` (2516:1011 protocol)
- `Controllers/CoolerMasterController/CMARGBGen2A1Controller/CMARGBGen2A1Controller.cpp` / `.h` — `GPL-2.0-or-later` (Gen 2 A1 protocol, very complete)
- `Controllers/CoolerMasterController/CMSmallARGBController/CMSmallARGBController.cpp` / `.h` — `GPL-2.0-or-later` (2516:1000)
- `Controllers/CoolerMasterController/CMRGBController/CMRGBController.cpp` / `.h` — `GPL-2.0-or-later` (2516:004f)
- `Controllers/CoolerMasterController/CMKeyboardController/CMKeyboardDevices.h` / `.cpp`, `CMKeyboardAbstractController.cpp` / `.h`, `CMKeyboardV1Controller.cpp` / `.h`, `CMKeyboardV2Controller.cpp` / `.h`, `CMKeyboardV3Controller.cpp` / `.h`, `RGBController_CMKeyboardController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CoolerMasterController/CMMMController/CMMMController.cpp` / `.h` — `GPL-2.0-or-later` (MM530/MM720/MM730)
- `Controllers/CoolerMasterController/CMMM711Controller/CMMM711Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CoolerMasterController/CMMM712Controller/CMMM712Controller.cpp` / `.h` and `MM712protocol.txt` — `GPL-2.0-or-later` (the `.txt` is an exceptionally clean standalone protocol description; its header line "PID 0x2516, VID 0x0169" is a typo — VID is `0x2516`, PID `0x0169`)
- `Controllers/CoolerMasterController/CMMP750Controller/CMMP750Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CoolerMasterController/CMR6000Controller/CMR6000Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CoolerMasterController/CMMonitorController/CMMonitorController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CoolerMasterController/CMGD160Controller/CMGD160Controller.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/AMDWraithPrismController/AMDWraithPrismController.cpp` / `.h` / `AMDWraithPrismControllerDetect.cpp` / `RGBController_AMDWraithPrism.cpp` / `.h` — `GPL-2.0-or-later` (Wraith Prism, VID `2516` PID `0051`, Cooler Master-made AMD box cooler)
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

liquidctl (https://github.com/liquidctl/liquidctl, GPL-3.0-or-later; read-only clone checked): **has no Cooler Master driver at all** — no file under `liquidctl/driver/` references VID `2516`, and `docs/developer/protocol/` contains only MSI CoreLiquid, not Cooler Master MasterLiquid. The task brief's expectation that liquidctl documents the Wraith Prism is wrong; the OpenRGB `AMDWraithPrismController` is the only open-source driver for it.

Cooler Master official software (MasterPlus+):

- Product page: https://www.coolermaster.com/en-global/masterplus.html and https://masterplus.coolermaster.com/
- Download (linked from the official page; Cooler Master's official Egnyte share): https://coolermaster.egnyte.com/dd/7JJChJYKdWfy → `Installer_MasterPlus_v1.9.7.zip` (368,012,862 bytes, downloaded and statically unpacked)
- Device database inside the installer: `config/DeviceList.cfg` (JSON, 76,698 bytes, 90 entries with VID/PID/interface/category)
- Cooler Master SDK (proprietary): historically distributed from https://templates.coolermaster.com/ with a direct zip link `https://templates.coolermaster.com/assets/sdk/coolermaster-sdk.zip` (as referenced by RGB.NET, https://RGB.NET.Devices.CoolerMaster on nuget.org). **That host did not resolve (DNS) at research time (2026-12-13)**; `SDKDLL.dll` is *not* shipped inside MasterPlus+ 1.9.7. Export names below are from the MIT-licensed Rust wrapper https://github.com/FrankvdStam/cooler_master_sdk (SDK v2.8 contains `SDK/x64/SDKDLL.dll`, ~2 MB). The SDK header traditionally carries the notice that `SDKDLL.h/.dll/.lib` "belong to Cooler Master RGB SDK, do not remove or edit" (see https://github.com/CalcProgrammer1/KeyboardVisualizer/pull/232); no redistributable licence text was found — treat as proprietary, load-at-runtime-only.

Other:

- OpenRGB wiki / supported devices list: https://openrgb.org/devices.html (general background)

## Device table

VID/PID are 4-digit lowercase hex. "OpenRGB Detect" = `CoolerMasterControllerDetect.cpp` (or the Wraith Prism detector); "MP 1.9.7" = MasterPlus+ `DeviceList.cfg` (adds PIDs OpenRGB does not detect — treat these as *known ids*, not as *working recipes*).

### LED / lighting controllers

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Cooler Master ARGB LED Controller (4+1 ports) | led_strip | 2516:1011 | HID iface 0, UP `FF00` | ARGB classic | OpenRGB Detect + MP 1.9.7 |
| Cooler Master RGB LED Controller (4-port RGB) | led_strip | 2516:004f | HID iface 1, UP `FF00` | RGB classic (opcode) | OpenRGB Detect + MP 1.9.7 |
| Cooler Master A-RGB Small Controller | led_strip | 2516:1000 | HID iface 0, UP `FF00` | Small ARGB | OpenRGB Detect + MP 1.9.7 |
| Cooler Master ARGB2 LED Controller | led_strip | 2516:1007 | HID iface 0 | Unknown (unresearched) | MP 1.9.7 only |
| Cooler Master ARGB Gen 2 A1 | led_strip | 2516:0173 | HID iface 1, UP `FF01` | Gen 2 A1 | OpenRGB Detect + MP 1.9.7 |
| Cooler Master ARGB Gen 2 A1 (rev 2) | led_strip | 2516:01c9 | HID iface 1, UP `FF01` | Gen 2 A1 | OpenRGB Detect + MP 1.9.7 |
| Cooler Master ARGB Gen 2 A1 Mini (1 port) | led_strip | 2516:01cb | HID iface 1, UP `FF01` | Gen 2 A1 | OpenRGB Detect + MP 1.9.7 |
| Cooler Master H500M case controller | led_strip | 2516:1001 | HID | Unknown | MP 1.9.7 only |
| AMD Wraith Prism (Cooler Master) | cooler | 2516:0051 | HID iface 1, UP `FF00` | Wraith Prism | OpenRGB Detect |

### Keyboards

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MasterKeys Pro L | keyboard | 2516:003b | HID iface 1, UP `FF00` | Keyboard V1 | OpenRGB (libcmmk) |
| MasterKeys Pro L (white) | keyboard | 2516:0047 | HID iface 1, UP `FF00` | Keyboard V1 | OpenRGB (libcmmk) |
| MasterKeys Pro S | keyboard | 2516:003c | HID iface 1, UP `FF00` | Keyboard V1 | OpenRGB (libcmmk) |
| MK850 | keyboard | 2516:0069 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| MK730 | keyboard | 2516:008f | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| MK750 | keyboard | 2516:0067 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| CK530 | keyboard | 2516:009f | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| CK530 V2 | keyboard | 2516:0147 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| CK550 V2 / CK550 V1 / CK552 | keyboard | 2516:007f | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| CK550 V2 | keyboard | 2516:0145 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| CK720 | keyboard | 2516:016b | HID iface 1 | Unknown (unsupported in OpenRGB) | MP 1.9.7 |
| CK721 | keyboard | 2516:016d | HID iface 3, UP `FF00` | Keyboard V3 | OpenRGB Detect + MP 1.9.7 |
| CK721 (2.4 GHz dongle) | keyboard | 2516:0183 | HID iface 3, UP `FF0A` | Keyboard V3 (dongle, 33-byte reports) | OpenRGB Detect |
| CK721 LINE FRIENDS | keyboard | 2516:01ee | HID iface 3, UP `FF00` | Keyboard V3 | OpenRGB Detect + MP 1.9.7 |
| CK721 LINE FRIENDS dongle | keyboard | 2516:01f2 | HID iface 3, UP `FF0A` | Keyboard V3 (dongle) | OpenRGB Detect |
| CK351 | keyboard | 2516:014f | HID iface 3, UP `FF00` | Keyboard V3 (CK351 variant) | OpenRGB Detect + MP 1.9.7 |
| CK570 (SF6 Chun-Li) | keyboard | 2516:01e8 | HID iface 1 | Unknown (unsupported) | MP 1.9.7 |
| MK721 | keyboard | 2516:016f | HID iface 3, UP `FF00` | Keyboard V3 | OpenRGB Detect + MP 1.9.7 |
| MK721 dongle | keyboard | 2516:01c3 | HID iface 3, UP `FF0A` | Keyboard V3 (dongle) | OpenRGB Detect |
| MK770 | keyboard | 2516:01d5 | HID iface 3, UP `FF00` | Keyboard V3-family (unsupported) | OpenRGB (listed), MP 1.9.7 |
| SK620 (space grey) | keyboard | 2516:0157 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK620 (silver) | keyboard | 2516:0159 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK622 (space grey) | keyboard | 2516:0149 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK622 (silver) | keyboard | 2516:014b | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK630 | keyboard | 2516:0089 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| SK631B | keyboard | 2516:008b | HID iface 1 | Unknown (unsupported) | OpenRGB (listed), MP 1.9.7 |
| SK631W | keyboard | 2516:0125 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB (libcmmk) |
| SK650 | keyboard | 2516:008d | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect |
| SK651B | keyboard | 2516:0091 | HID iface 1 | Keyboard V2 (registered; OpenRGB unsupported list) | OpenRGB (listed), MP 1.9.7 |
| SK651W | keyboard | 2516:0127 | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB (libcmmk) |
| SK652 | keyboard | 2516:015d | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK653 | keyboard | 2516:01ab | HID iface 1, UP `FF00` | Keyboard V2 | OpenRGB Detect + MP 1.9.7 |
| SK653 (variant) | keyboard | 2516:015b | HID iface 1 | Keyboard V2 (unregistered id) | MP 1.9.7 |

### Mice

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MM530 | mouse | 2516:0065 | HID iface 1, UP `FF00` | Mouse MM (5xx opcode `0x2C`) | OpenRGB Detect |
| MM531 | mouse | 2516:0097 | HID iface 1, UP `FF00` | Mouse MM (5xx) — detector commented out, mapping unverified | OpenRGB Detect (commented) |
| MM710 | mouse | 2516:012f | HID iface 1 | Mouse MM (7xx, unresearched) | MP 1.9.7 |
| MM711 | mouse | 2516:0101 | HID iface 1, UP `FF00` | Mouse MM711 | OpenRGB Detect + MP 1.9.7 |
| MM712 | mouse | 2516:0169 | HID iface 3, UP `FF0A` | Mouse MM712 | OpenRGB Detect + MP 1.9.7 |
| MM712 (wired mode) | mouse | 2516:01df | HID iface 0 | Mouse MM712 (unverified variant) | MP 1.9.7 |
| MM712 LINE FRIENDS | mouse | 2516:01f0 | HID iface 1 | Mouse MM712 variant | MP 1.9.7 |
| MM720 | mouse | 2516:0141 | HID iface 1, UP `FF00` | Mouse MM (7xx opcode `0x2B`) | OpenRGB Detect + MP 1.9.7 |
| MM730 | mouse | 2516:0165 | HID iface 1, UP `FF00` | Mouse MM (7xx opcode `0x2B`) | OpenRGB Detect + MP 1.9.7 |
| MM731 | mouse | 2516:0167 | HID iface 1 | Mouse MM (unresearched) | MP 1.9.7 |
| MM830 | mouse | 2516:006b | HID iface 1 | Mouse MM (unresearched) | MP 1.9.7 |
| MM831 | mouse | 2516:011b | HID iface 1 | Mouse MM (unresearched) | MP 1.9.7 |
| MM310 | mouse | 2516:015f | HID iface 1 | Mouse MM (unresearched) | MP 1.9.7 |
| MM311 | mouse | 2516:0161 | HID iface 1 | Mouse MM (unresearched) | MP 1.9.7 |

### Mousepads, headsets, stands, audio

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MP750 Medium | mousepad | 2516:0105 | HID, UP `FF00` | MP750 | OpenRGB Detect + MP 1.9.7 |
| MP750 Large | mousepad | 2516:0107 | HID, UP `FF00` | MP750 | OpenRGB Detect + MP 1.9.7 |
| MP750 XL | mousepad | 2516:0109 | HID, UP `FF00` | MP750 | OpenRGB Detect + MP 1.9.7 |
| MP751 Medium | mousepad | 2516:0137 | HID | MP750-family (unresearched) | MP 1.9.7 |
| MP751 Large | mousepad | 2516:0139 | HID | MP750-family (unresearched) | MP 1.9.7 |
| MP751 XL | mousepad | 2516:013b | HID | MP750-family (unresearched) | MP 1.9.7 |
| GS750 headset stand | other | 2516:010d | HID iface 1 | Unknown | MP 1.9.7 |
| CH331 headset stand | other | 2516:01c7 | HID iface 1 | Unknown | MP 1.9.7 |
| MH650 headset stand | headset | 2516:0111 | HID iface 1 | Unknown | MP 1.9.7 |
| MH670 headset stand | headset | 2516:0113 | HID iface 1 | Unknown | MP 1.9.7 |
| MH752 headset stand | headset | 2516:0093 | HID iface 1 | Unknown | MP 1.9.7 |
| G7000 speaker | speaker | 2d99:0027 | HID iface 0 | Unknown (different VID!) | MP 1.9.7 |
| ControlPad G | other | 2516:012d | HID iface 1 | Unknown | MP 1.9.7 |
| ControlPad C | other | 2516:007b | HID iface 1 | Unknown | MP 1.9.7 |

### Coolers, GPUs, monitors, furniture, PSUs

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MasterLiquid ML240P | cooler | 2516:0155 | HID iface 1 | Unknown (no open-source driver found) | MP 1.9.7 |
| MasterLiquid ML360 | cooler | 2516:020a | HID iface 1 | Unknown (no open-source driver found) | MP 1.9.7 |
| Radeon RX 6000 ARGB GPU block | gpu | 2516:014d | HID iface 1 | R6000 GPU | OpenRGB `CMR6000Controller.h` |
| Radeon RX 6900 ARGB GPU block | gpu | 2516:015b* | HID iface 1 | R6000 GPU (dual-colour variant) | OpenRGB `CMR6000Controller.h` |
| GM27-FQS ARGB monitor | other | 2516:01bb | HID iface 0, UP `FF00` | Monitor/desk | OpenRGB Detect + MP 1.9.7 |
| GM34-CWQ ARGB monitor | other | 2516:01bf | HID iface 0, UP `FF00` | Monitor/desk | OpenRGB Detect + MP 1.9.7 |
| GD160 ARGB desk | light | 2516:01a9 | HID iface 0, UP `FF00` | Monitor/desk | OpenRGB Detect + MP 1.9.7 |
| GD120 ARGB desk | light | 2516:01a7 | HID iface 1 | Monitor/desk-family (unverified) | MP 1.9.7 |
| MOTION 1 desk | light | 2516:01c5 | HID iface 1 | Unknown | MP 1.9.7 |
| ORB X desk | light | 2516:0153 | HID iface 1 | Unknown | MP 1.9.7 |
| SL600M case | other | 2516:1006 | HID | Unknown | MP 1.9.7 |
| HAF 700 EVO case | other | 2516:01c1 | HID iface 1 | Unknown | MP 1.9.7 |
| MasterWatt PSU | other | 2516:0030 | HID | Unknown (PSU monitoring) | MP 1.9.7 |
| V550/650/750/850 GOLD i (PSUs) | other | 2516:018d–019b (step 2) | HID | Unknown | MP 1.9.7 |
| V Platinum i / FANLESS 1300 (PSUs) | other | 2516:019d–01a5 (step 2) | HID | Unknown | MP 1.9.7 |
| XG650/750/850 Platinum (PSUs) | other | 2516:0179/017b/017d | HID iface 1 | Unknown | MP 1.9.7 |

\* `0x015b` is registered by OpenRGB as the RX 6900 GPU PID; MasterPlus 1.9.7 lists the same PID for the "SK653" keyboard — one of the two databases is wrong for a given unit, treat both rows cautiously.

The GPU PIDs are defined explicitly in OpenRGB's `CMR6000Controller.h` (`COOLERMASTER_RADEON_6000_PID` = `0x014D`; `COOLERMASTER_RADEON_6900_PID` = `0x015B`). The remaining MP-1.9.7-only rows are confirmed ids but have no published protocol.

## Protocol families

All Cooler Master HID devices below use 65-byte output reports on Windows where byte 0 is the hidapi report-number placeholder (`0x00`, no numbered report ids) and the payload starts at byte 1. Colour byte order is **RGB** everywhere except where noted. Every write is typically followed by a short interrupt-IN read (ACK/echo) with a 250 ms timeout; the devices tolerate writes without reads but queued responses can mis-align later transactions. No CRC/checksum exists in any of these protocols.

### Family 1 — ARGB LED Controller classic (`2516:1011`, plus `2516:1000`/`1007` style)

Transport: HID output reports (report id 0), interface 0, usage page `FF00`, usage 1. Report length 65 bytes total. Every command repeats the header `[0]=page, [1]=command, [2]=function`.

Command packet layout (offsets are payload offsets, i.e. absolute byte = offset+1):

| Offset | Length | Meaning | Values |
| --- | --- | --- | --- |
| 0 | 1 | Page | `0x80` for control/status, `0x00`+packet counter for RGB data |
| 1 | 1 | Command | `0x01` mode control, `0x04` RGB-port mode, `0x07` direct RGB data, `0x0A` RGB-port status, `0x0B` ARGB mode/status, `0x0D` LED count, `0x10` (Small ARGB direct) |
| 2 | 1 | Function | `0x01` apply, `0x02` passthrough (mode cmd) / `0x01` read, `0x02` write (data cmd) |
| 3 | 1 | Zone / port id | `0x01` `0x02` `0x04` `0x08` = ARGB ports 1–4 (bitmask), `0xFE` = RGB port |
| 4 | 1 | Mode / LED count | see mode table |
| 5 | 1 | Speed | `0x00` slowest … `0x04` fastest |
| 6 | 1 | Colour index | `0x00` random colours, `0x10` fixed colour |
| 7 | 1 | Brightness | `0x00`–`0xFF` |
| 8–10 | 3 | Static colour | R,G,B |

ARGB port modes: `0x01` spectrum, `0x02` reload, `0x03` recoil, `0x04` breathing, `0x05` refill, `0x06` demo, `0x08` fill flow, `0x09` rainbow, `0x0A` static, `0x0B` off, `0xFE` direct (per-LED), `0xFF` motherboard passthrough. RGB port modes: `0x01` mirage, `0x02` flash, `0x03` breathing, `0x05` static, `0x06` off, `0xFF` passthrough. RGB-port packets reuse the same layout shifted by −2 bytes (mode at offset 3, speed at 5, brightness at 6, colour at 7–9).

**(a) Static colour for one port** — send two reports:
- `80 01 F1|F2|F3|F4 <port-id>` (function `0x01` normal / `0x02` passthrough) — enters software control;
- `80 0B 02 <port-id> <mode=0x0A static> <0x00|0x10> <speed> <brightness> <R> <G> <B>` (RGB port uses command `0x04` and shifted offsets instead).

**(b) Per-LED direct colours** — first send `80 01 01 02` (function `0x01`, zone `0x02`) to enter direct mode. Then stream data frames: `[0]=packet counter (0,1,2…; last packet OR `0x80`), [1]=`0x07`, [2]=port index 0–3 (not the bitmask!), [3]=LED count, [4…]=R,G,B triplets, 60 bytes of colour per packet`. LED count per port is set beforehand with `80 0D 02 <port-id> <led-count> 01`. No keepalive is required; nothing here is written to flash.

Firmware gate: the HID serial string must be `A202011171238` (fw "0023") or `A202105291658` (fw "0028"); other serials are treated as unsupported by OpenRGB. The same firmware gate applies to `2516:1000` with serial `A202104052336` (fw "0012"). This device is one of the few where an unsupported firmware really is unsupported — do not blind-write.

`2516:1000` (Small ARGB) is nearly identical: single zone, status read `80 01 01`-style then `0B 01 01`; mode set `80 01 01|02` + `80 0B 02 01 <mode> <speed> <rand?> <brightness> <R> <G> <B>`; direct data uses command `0x10` (`00 <count|0x80-last> 10 02 <led-count> <RGB…>`).

### Family 2 — ARGB Gen 2 A1 (`2516:0173`, `2516:01c9`, `2516:01cb`)

Transport: HID output reports, 65-byte frames, interface 1, usage page `FF01`, usage 1. Byte 0 is the transport/report byte; bytes 1–64 are the logical packet. Requests use `[1]=page 0x80`, `[2]=command`, `[3]=operation` (`0x01` read, `0x02` write), `[4…]=payload`. Responses echo `page, command, 0x03, payload…` on the input pipe (150 ms timeout). Multi-chunk commands use pages `0x80`/`0x81` for continuation. No checksum. The A1 has 3 outer ports (mask `1<<n`); A1 Mini has 1.

| Cmd | Name | Write payload | Read payload / response |
| --- | --- | --- | --- |
| `0x01` | Realtime mode on/off | `[0x01]` on / `[0x00]` off | ack |
| `0x03` | Effect get/set | outer, subtarget, mode, speed, brightness, R,G,B, random, 0 | 8-byte effect record (mode, speed, brightness, R,G,B, random, smode) |
| `0x04` | Stored effect (bank slot) | outer, subtarget, slot | effect record |
| `0x06` | Gen1 geometry | outer, device count, LEDs/device | outer, count, leds |
| `0x07` | Gen2 topology | outer | outer, count, then (mask, led-count) pairs |
| `0x08` | Custom RGB (per-LED, persisted until changed) | chunked: `[3]=0x02 write, [4]=outer, [5]=subtarget, [6…]=59 RGB bytes/page` | ack per packet |
| `0x09` | Realtime RGB frame | 3 reports, see below | none |
| `0x0A` | Identify (blink) | outer, subtarget | echo |
| `0x0B` | Port generation get/set | outer [, generation `0x00`=Gen2 `0x01`=Gen1] | outer, generation |
| `0x0C` | Effect bank (10 slots, 2 pages) | outer, subtarget | 7+3 effect records |
| `0x0D` | Gen2 subport remap | outer + 5×(old,new) masks | echo |
| `0x10` | Overlay table (6 phases × 5 subports) | outer + 30 bytes | table |
| `0x11` | Overlay mode | enabled, interval (unit 100 ms) | echo |
| `0xB0` | **SAVE TO FLASH** | — | ack |
| `0xB1` | Reset (`0x00` all, `0x01` LED, `0x02` fan) | type | echo |
| `0xB2` | Refresh port(s) | outer / `0xFF` all | echo |
| `0xB4` | Firmware version | — | 16-bit LE version |
| `0xB5` | UID get/set | 32 bytes | echo |
| `0xC0` | Multilayer mode (`0x00` global, `0x01` independent) | mode | echo |

Effect modes: `0x00` spectrum, `0x01` static, `0x02` reload, `0x03` recoil, `0x04` breathing, `0x05` refill, `0x06` demo, `0x07` fill flow, `0x08` rainbow, `0x09` off, `0xC0` custom (per-LED via `0x08`), `0xFE` multilayer. Speed `0x00`–`0x04`, brightness `0x00`–`0xFF`, Gen2 target max 60 LEDs.

**(a) Static colour for a port** — CMD `0x03` write: `80 03 02 <outer> <subtarget=0xFF Gen1|0xFF all Gen2> 01 <speed> <brightness> <R> <G> <B> <random> 00`, then settle ~5 ms. For a "custom" static pattern use CMD `0x08` chunked writes instead.

**(b) Per-LED direct colours** — realtime streaming: enter realtime (CMD `0x01` on, two global black frames, CMD `0x01` on again, five black frames, ~104 ms pause), then per active target every ~40 ms send a 180-byte frame as three reports: `00 09 <outer> <subtarget> 3C` + 59 RGB bytes, then `01 09` + 62 bytes, then `82 09` + 59 bytes, ~2 ms between reports. Exit with CMD `0x01` off (retry once if the ack is missed). The realtime loop must run on a scheduler thread; misses are fine (it is streaming, not latched).

SAVE TO FLASH: CMD `0xB0` persists effects/configuration. Lightsmith must never send it; everything else is volatile except the explicitly noted generation/geometry/UID/remap/overlay writes, which are configuration persistence too — treat `0xB0`, `0x0B` (set), `0x06` (set), `0x0D`, `0x10`, `0xB5` (set) as flash-class.

### Family 3 — Keyboards

All keyboards: 65-byte HID reports (interface 1, usage page `FF00`, usage 1) for wired V1/V2; V3 wireless use interface 3 with usage page `FF00` (usage 2) or `FF0A` (usage 1) for dongles. RGB order. Response to a command arrives as one 65-byte input report.

**V1 (MasterKeys Pro L/S).** Control mode select: `41 <mode>` with `0x00` firmware, `0x01` effect, `0x02` manual, `0x03` custom profile, `0x05` custom profile v2, `0x80` direct. Read: `52 <type>`; write: `51 <type> …`. Key commands:

| Command | Bytes |
| --- | --- |
| Set active effect | `51 28 00 00 <effectId>` |
| Read active effect | `52 28` → byte 4 |
| Set effect (full) | `51 2C 00 00 <id> <p1> <p2> <p3> FF FF <R1 G1 B1> <R2 G2 B2>` + 48 bytes `0xFF` (3-bit/LED enable mask) |
| Set all LEDs (direct) | 8 packets: `C0 02 <i*2> 00` + 16 RGB triplets (LEDs 16i…16i+15) |
| Set single LED | `C0 01 01 00 <led> <R> <G> <B>` |
| Firmware version | `01 02` → ASCII string from byte 4, format `<layout>.<minor>.<major>` |
| **Save profile** | `50 55` (writes to onboard flash) |

Effect ids (V1): `0x00` static, `0x01` breathing, `0x02` spectrum cycle (id also used for direct by OpenRGB), `0x03` reactive punch, `0x04` wave, `0x05` ripple, `0x06` cross, `0x07` raindrops, `0x08` stars, `0x09` snake. Speeds are 5 discrete values per effect (e.g. breathing `0x46…0x27`, wave `0x48…0x2A`), direction encoded in `p2` (`0x00` left, `0x04` right, `0x06` up, `0x02` down).

**V2 (CK/SK/MK730/750/850).** Same control-mode concept but mode `0x05` = custom profile (software), `0x80` = direct. Per-model init sequences are required (e.g. SK620: "magic command" `56 81 00 00 01 00 00 00 09 00 00 00 BB BB BB BB`; SK630/SK650: set active profile `0x0C` then extra-`FF` fill mode; CK530: profile `0x05` + magic `0x0A`; CK552: control mode `0x80` + magic `0x01`; default: `56 81 … BB BB BB`). Direct colour upload: first packet `56 83 00 00 01 00 00 00 80 01 00 C1 00 00 00 00 FF FF FF FF 00 00 00 00` + 40 colour bytes, then 9 packets `56 83 <i> 00` + 60 colour bytes each (0xC1 = 193 LEDs max), then apply `51 28 00 00 FF`. Hardware effect set uses a ~27-byte `56 83 …` config block per effect (effect family byte at offset 8: `0x30` breathe, `0x31` cycle, `0x32` wave, `0x34` circle spectrum; multi-effect ids `0x0D`/`0x0C`/`0x0B` for stars/raindrops/cross/reactive), preceded by `56 81 …` effect-family select and followed by `FF`-fill continuation packets. Firmware version: `12 20` in firmware mode → UTF-16 string at byte 8 (`Vx.yy.zz`). Active profile read `52 00`, set `51 00 00 00 <id>`. **Save: `50 55`.**

**V3 (CK721/MK721/CK351 + dongles).** Register-oriented protocol. Wired: 65-byte reports, 62-byte payload; dongle: 33-byte reports, 20-byte payload, 20 ms inter-packet delay. Frame: `[1]=command, [2]=0x80|packet-count on first packet else packet index, [3…]=data`. Commands: `0x01` write register, `0x02` read register, `0x0A` write custom RGB. Register payload: `[0-1]=address LE, [2-3]=length LE, [4…]=data`. Custom RGB payload: `[0-1]=address 0x0000, [2-3]=length LE (leds*4), [4…]=per LED R,G,B,0xFF` (71 LEDs CK721/MK721, 104 CK351). Profile registers: active profile at `0x324` (CK351: `0x244`), 4 profiles of `0xC9` bytes each (CK351: `0x91`); effect-mode register `profile*0xC9+0xC8`; per-effect config `profile*0xC9 + effect*10` bytes: brightness, background brightness, `speed|direction<<4|background<<6`, R,G,B, background R,G,B (CK351 adds a 9th byte: colour index). Effect ids: `0x00` static, `0x01` wave, `0x02` cross, `0x03` reactive fade, `0x04` custom, `0x05` stars, `0x06` snow, `0x07` cycle, `0x08` breathe, `0x09` ripple, `0x0A` reactive punch, `0x0B` heartbeat, `0x0C` fireball, `0x0D` circle spectrum, `0x0E` reactive tornado, `0x0F` water ripple, `0x13` off (CK351 uses its own permuted ids). No save command is known for V3; effect writes land in the volatile active profile.

### Family 4 — Mice

**MM711 (`2516:0101`)** — interface 1, UP `FF00`, 65-byte reports:
- Init/software control: `41 80`
- Read colour config: `52 2B` → brightness [9], R [10], G [11], B [12] (payload offsets −1 of the table below)
- Read zoned colours: `52 A8` → wheel RGB at bytes 4–6, logo RGB at 7–9
- Read mode: `52 28` → mode at byte 4
- Set config: `51 2B 00 00 <mode> <speed> 20 FF FF <brightness> <R> <G> <B>` then apply `51 28 00 00 <mode>`. Modes: `0x00` static, `0x01` breathing, `0x02` spectrum, `0x03` stars, `0x04` indicator, `0xB0` custom, `0xE0` multilayer, `0xFE` off; speeds `0x3C 0x37 0x31 0x2C 0x26`.
- Direct (2 zones only): `51 A8 00 00 <wheel R,G,B at 5–7> <logo R,G,B at 8–10>` (field table offsets 5/8, i.e. MODE_BYTE…BRIGHTNESS_BYTE positions reused as colour bytes)
- **Save to flash: `50 55`**

**MM530/MM720/MM730 (and MM731 family)** — same skeleton, command byte `0x2C` for MM530, `0x2B` for MM7xx. Config packet `51 <cmd> 00 00 <mode> <speed> <nfi> FF FF <brightness> <R> <G> <B> <skyR> <skyG> <skyB> FF…` (indexes 5–16). Zoned devices (MM720/730): direct = `51 A8 00 00` with three RGB triples placed at role-dependent offsets (buttons/logo/wheel positions differ between 5xx and 7xx layouts: 7xx uses [5-7]=buttons, [8-10]=logo, [11-13]=wheel), preceded by zoned-mode select `51 30 00 00 [01]` and followed by apply `51 28 00 00 <mode>`. **Save: `50 55`.**

**MM712 (`2516:0169`, interface 3, UP `FF0A`)** — a different protocol (documented in OpenRGB's `MM712protocol.txt`, quoted here as facts):
- Init normal state: `44 81 02` → response `45 81 02 …`; init direct state: `5A 81 02` → `5B 81 02`; direct colour set: `5A 81 03 <R> <G> <B>` (no response); leave direct: `5A 81 01`.
- Read stored config for mode n: `4C 81 03 <n>` → `4D 81 03 <brightness> <speed> <R> <G> <B>` (n=0 static, 1 breathing, 2 cycle, ≥3 off); read mode: `4C 81 07` → `4D 81 07 <mode>`; set mode: `4C 81 08 <mode>`; set colour/speed/brightness: `4C 81 04 <mode> <n/a> <brightness> <speed> <R> <G> <B>`.
- Profile switch: `44 81 01 <0–4>`.
- **Save to flash: `54 81 01`** (saves mode + colours for all modes).
- 64-byte payloads after the report-id byte; all responses echo command+1 in byte 1.

### Family 5 — MP750 mousepad (`2516:0105/0107/0109`)

65-byte reports, no read-back handshake documented. Packet: `[1]=mode, [2]=0x04, [3]=R, [4]=G, [5]=B, [6]=speed` for static/breathing; for cycle modes `[3]=speed value, colour ignored`. Modes: `0x00` off, `0x01` static, `0x02` blinking, `0x03` breathing, `0x04` colour cycle, `0x05` colour breathing. Speed table: `FF E0 C0 A0 80 60 40 20 00` (index 0 = slowest … 8 = fastest). Status read: report `07` → response `80 05 <mode> <R> <G> <B> <speed>`. No save command, no keepalive known. The MP751 series presumably reuses this (unverified).

### Family 6 — Radeon RX 6000 GPU blocks (`2516:014d`, `2516:015b`)

65-byte reports, opcode skeleton as keyboards: enable `41 80`; off `41 43`; config `51 2C 01 00 <mode> <speed> <random> .. <brightness@0x0A> <R> <G> <B>` with a mode-specific option byte at `0x08` (`0x03` breathe, `0x05` rainbow, `0xC3` chase, `0x4A` swirl, `0xFF` default); colour map `51 A0 01 00 00 03 00 00 05 06` + mode repeated over `0x0B–0x1A`; second colour (6900 only) `51 9C 01 00 <R1 G1 B1> <R2 G2 B2>`; apply `51 28 00 00 E0`. Modes: `0x00` direct, `0x01` breathe, `0x02` colour cycle, `0x07` rainbow, `0x08` bounce, `0x09` chase, `0x0A` swirl, `0xFF` off. Direct mode shows a fixed colour (not per-LED). No save, no keepalive documented. Byte detail (OpenRGB `CMR6000Controller.cpp` @ `fbe93df2`): the config packet is pre-filled with `0xFF`, so byte `0x09` is `0xFF` and bytes after `0x10` are `0xFF`; bytes `0x0E–0x10` are `0x00`; enable, colour map and apply are each followed by one 250 ms reply read; Direct uses speed `0xFF`, random `0x00`, option `0xFF`, brightness `0xFF`. Lightsmith pack: `assets/protocols/coolermaster/coolermaster_radeon_rx6000.toml` (`014d` only, experimental).

### Family 7 — Monitors (GM27-FQS/GM34-CWQ) and GD160/GD120 desks

65-byte reports, interface 0, UP `FF00`. Command header: `[1]=0x80, [2]=command, [3]=0x02, [4]=side/target`. Commands: `0x0B` set hardware mode (`[5]=mode`, `[6]=0x08`, `[7]=speed`, `[8]=brightness`, `[9-11]=RGB`; mode `0x06`=off sends command `0x0F`), `0x07` control mode toggle (`[6]=1` software / `0` hardware), `0x10` custom colour dump, `0x11`/`0x18` reset/init (GD160). Per-LED/custom colour upload = 7 reports: first report `[1]=00, [2]=0x10, [3]=02, [4]=side, [5]=0x80, [6]=brightness, [7…64]=58 colour bytes`; reports 1–5 carry 63 colour bytes each at offset 2; last report `[1]=0x86` + 63 bytes — 436 colour bytes total (RGB). GD160 doubles this per side (front `[4]=1`, back `[4]=2`, 2× LED sets). Direct mode = the same 7-report dump with `[2]=0x07, [5]=0x01, [6]=0x80`. Modes: `0x00` spectrum, `0x01` reload, `0x02` recoil, `0x03` breathing, `0x04` refill, `0x06` off, `0xFE` custom, `0xFF` direct. No save, no keepalive.

### Family 8 — AMD Wraith Prism (`2516:0051`)

HID interface 1, usage page `FF00`; 65-byte writes, 64-byte reads. Commands: firmware `12 20` (ASCII from byte 8); enable `41 80` (`41 83` for direct); effect channel update `51 2C 01 00 <channel> <speed> <flags> <mode> .. <brightness@0x0A> <R> <G> <B>` where flags = direction bit 0 | random bit 7, channels `0x05` logo, `0x06` fan; channel remap `51 A0 01 00 00 03 00 00 <logo> <fan> <ring×15 at 0x0B–0x19>`; direct LED packet `C0 01 <count> 00` + per-LED `<ledId> <R> <G> <B>` (4 bytes/LED); apply `51 28 00 00 E0`. Ring modes use mapped hardware values (`0x03` breathing, `0x05` rainbow, `0xC3` chase, `0x4A` swirl). 8 ring LEDs + logo + fan. No keepalive; effects set this way are volatile (the stock firmware modes return after power cycle — nothing observed writes flash).

## Vendor software

Downloaded and statically inspected (nothing was executed):

- **MasterPlus+ v1.9.7** — `Installer_MasterPlus_v1.9.7.zip`, 368,012,862 bytes, from Cooler Master's official Egnyte share linked on https://www.coolermaster.com/en-global/masterplus.html / https://masterplus.coolermaster.com/. The zip contains one Delphi-packaged Inno Setup installer (`Installer_MasterPlus_v1.9.7.exe`, 368 MB, setup data version 6.1.0 unicode); unpacked with innoextract. The app is Qt5-based (`MasterPlusApp.exe` + dozens of per-device `*Wid.dll` widget plugins). **Device database: `config\DeviceList.cfg`** — plain JSON with `VID`/`PID`/`INTERFACE`/`deviceCategory`/`deviceName`/port ranges/image links per device (90 entries; the PIDs above are quoted from it). Loadable helper DLLs (export tables read only): `CfgFile.dll` (76 C++-mangled exports — per-device profile config read/save classes: `ICK530V2ProfileCfg`, `IMM711ProfileCfg`, `IMP750ProfileCfg`, `IXG750ProfileCfg`, …), `ParseSdk.dll` (per-device profile parsers: `IParseCK530V2`, `IParseMM710`, `IParseMM831`, `IParseSK631`, `IParseSK651`, …), `FWAutoUpdateSDK.dll` (`executeFirmwareUpdate`, `getDownloadHTTPFileInfo`, `getFirmwareUpdateRequirement[List]`). **`SDKDLL.dll` is not part of MasterPlus+ 1.9.7.**
- **Cooler Master SDK** — `SDKDLL.dll` + `SDKDLL.h` (v2.8, ~2 MB x64+x86), distributed historically from https://templates.coolermaster.com/ (`assets/sdk/coolermaster-sdk.zip`); **that hostname did not resolve at research time**, so the zip itself could not be fetched and its EULA text could not be read. Known exported C API (from the MIT-licensed Rust FFI wrapper `FrankvdStam/cooler_master_sdk` and RGB.NET's provider): `GetCM_SDK_DllVer`, `EnableLedControl(bool, DeviceIndex)`, `IsDevicePlug(DeviceIndex)`, `GetDeviceLayout(DeviceIndex)`, `SetFullLedColor(r,g,b, DeviceIndex)`, `SetAllLedColor(ColorMatrix[8][24], DeviceIndex)`, `SwitchLedEffect(EffectIndex, DeviceIndex)`, `EnableKeyInterrupt(bool, DeviceIndex)`. DeviceIndex covers SK621/SK630/SK650-class keyboards and MM-class mice. It is a direct HID writer (it opens the same devices itself, it is not an IPC client like iCUE's SDK) and it requires MasterPlus' driver layer installed. Licence: proprietary; the SDK header files carry Cooler Master's "these files belong to Cooler Master RGB SDK" notice; no redistribution grant found — Lightsmith should at most LoadLibrary an installed copy.
- The installer also bundles C-Media USB audio drivers (`cm_drv_installer\cmedia_108b\…`) and Realtek-style audio station drivers for the MH-series headsets — irrelevant for lighting, do not touch.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| ARGB controller `2516:1011` packet layouts & firmware gate | high | Read directly from complete OpenRGB driver; logic simple and self-consistent |
| Gen 2 A1 command table, realtime framing, `0xB0` save | high | Very complete, recently maintained OpenRGB driver with matched read/write/ack handling |
| Keyboard V1/V2/V3 layouts | high (V1/V2), medium (V3 dongle timing) | Full driver source; V3 recently revised (2026) with dongle-specific sizes |
| MM711/MM712/mice layouts | high for MM711/MM712; medium for MM530/720/730 zoned offsets | Dedicated protocol txt plus driver; MM531 detection is commented out upstream as unverified |
| MP750 / R6000 / monitor-desk layouts | medium–high | Straightforward drivers, but less community testing than keyboards |
| Wraith Prism layout | high | Long-standing stable OpenRGB driver |
| Device table rows sourced only from MasterPlus `DeviceList.cfg` | medium | Confirms ids/categories but not protocols; some PIDs conflict between sources (0x015b) |
| MasterLiquid (ML240P/ML360) controllability | low | PIDs known; **no open-source protocol documentation found anywhere** (liquidctl has nothing) |
| SDK export list & licence status | medium | Function names from MIT wrapper + RGB.NET; the SDK zip itself was unreachable, EULA unread |
| Nothing here tested on hardware | — | This is static research only; byte layouts may still contain errors |

## Implementation recommendation

Data-driven HID "protocol pack" candidates (fixed templates + colour offsets + no checksum): MP750 mousepad; MM711/MM712 mice (two templates); CM monitors/desks (fixed 7-packet dump with fixed header bytes and colour offsets); R6000 GPU; Wraith Prism effect channel update (though its channel-remap dance and per-LED direct packet need ~50 lines of code); Gen 2 A1 *effect writes* (CMD `0x03`) could almost be templated, but the realtime path must not be.

Needs real code: Gen 2 A1 (request/response with ack matching, 3-packet streaming frames, 40 ms scheduler, topology discovery, flash-save avoidance), ARGB controller `2516:1011` direct streaming (packet counter + last-packet flag) and the firmware-gate check, keyboards V2/V3 (per-model init sequences, chunked colour uploads, register maps, dongle packetisation), and any future MasterLiquid work (unknown protocol — needs captures via the device-support kit first).

Avoid entirely in v1: `0xB0` save on Gen 2 A1, `50 55` save on keyboards/mice, `54 81 01` save on MM712 — all persist state to flash. None of the documented families need a keepalive except Gen 2 A1's realtime scheduler (a soft 40 ms cadence, not a liveness requirement).

## Corrections found while writing the packs (round 3)

A second pass over OpenRGB while checking the LED controllers and the Wraith Prism for protocol
packs found these errors in the sections above. Where the two disagree, this section wins. None
of the LED controllers or coolers fits the pack format; the keyboards and mice are covered at
the end of this section.

- Small ARGB (family 1, `2516:1000`): the direct data packet is
  `00 <packet | 0x80 on the last> 10 02 FF <led count> <RGB...>`; the layout above omits the
  `FF` zone byte. Like the `2516:1011` controller, the first packet carries 59 colour bytes and
  every later one 63, with a running packet counter and a last-packet flag.
- ARGB LED controller (family 1, `2516:1011`): the direct data packets are not uniform either.
  The first has a 5-byte header and 20 LEDs, every later one a 2-byte header and 21 LEDs.
- RGB LED controller (`2516:004f`, family 1 intro and the LED controller table): every mode
  change in OpenRGB's driver, including the per-port "Custom" colours, ends with `00 50 55`.
  That is the command OpenRGB's Cooler Master keyboard and mouse drivers send from their
  `SaveActiveProfile` / `SaveProfile` functions (the save command listed under the keyboards
  and mice above), so no volatile per-port colour path is known for this device.
- Wraith Prism (family 8): the ring has 15 LEDs, not 8 (ids `0x08` to `0x02`, then `0x10` to
  `0x09`). The direct packets carry `<id> <R> <G> <B>` for each LED (4 bytes per LED) in two
  packets, logo and fan first, then the ring. Every write is followed by a blocking `hid_read`
  with no timeout, and the hardware effects take their speed bytes from per-effect lookup
  tables.
- Gen 2 A1 (family 2): OpenRGB's driver is a stateful client. It discovers a topology per port
  (Gen1 or Gen2 with subports), acknowledges every command, switches port generation with
  delays, and enters realtime mode with a preamble of acknowledged commands and black frames
  before a 40 ms scheduler thread takes over. None of its colour paths fits fixed templates.
- liquidctl (sources): confirmed, it has no Cooler Master or Wraith Prism driver at all.

Keyboards and mice, checked against the same OpenRGB commit while writing
`coolermaster_masterkeys_v1.toml`, `coolermaster_mastermouse.toml`, `coolermaster_mm711.toml`,
`coolermaster_mm712.toml` and `coolermaster_mp750.toml`:

- Keyboard ids: the detector creates controllers for Pro L, Pro L White, Pro S (V1), SK620
  Black / White (`0157`, `0159`), SK622 Black / White (`0149`, `014B`), SK630, SK650, SK652,
  SK653 (`01AB`), MK730, MK750, CK530, CK530 V2, CK550 V2 and CK550 V1 / CK552 (`007F`) (V2),
  and CK351, CK721, CK721 LINE, MK721 with their dongles (V3). `CMKeyboardDevices.h` marks
  CK570 V2, CK720, MK770, SK631B and SK651B "unsupported"; MK850 is registered but the V2
  detector's switch does not create it; SK631W, SK651W, the SK653 variant `015B` and the
  MasterKeys Pro M are not in the detector.
- V2 keyboards: the colour frame is not uniform. Packet 0 is a 24-byte header plus 40 colour
  bytes, packets 1-9 carry 60 bytes each (the red byte of LED 13 sits at the end of packet 0),
  so it needs engine support like the Ducky One 2 frame. The per-model start sequence switches
  the active profile on CK530, CK530 V2, CK550 V2, MK730 (`51 00 00 00 05`) and SK630, SK650
  (`0C`), and every effect speed comes from a five-entry table, so the effects were left out too.
- V3 keyboards: the custom colour write is a register write of `R, G, B, 0xFF` per LED, split
  into packets with a `0x80 | count` / index byte at offset 2, and the effect registers sit at
  `profile x profile size + register`, with the profile read back from the device. Not a pack.
- MasterKeys Pro (V1): the key tables map keys onto scattered LED slots and the frame always
  paints 128 slots, so the pack uses one linear zone of 128 LEDs. Speeds are raw bytes (OpenRGB
  passes `speed` straight through; its speed_min is larger than speed_max on most effects).
- MM720 / MM730 have two zones (scroll wheel, logo), MM530 three (buttons, logo, scroll wheel);
  the MM530 writes them in the order buttons, logo, wheel and uses command `2C` instead of `2B`.
  The MM711 shares the `51 A8` packet but writes only wheel and logo and has its own speeds
  (`5F` slowest, `38` normal, `20` fastest). The MM712 detector pins interface 3, usage page
  `FF0A`, usage 2.
- MP750: the speed byte is written in every mode, also in Static and Off, where OpenRGB sends
  its default index 0 (`FF`); in Off the colour bytes repeat whatever colour was last read.
