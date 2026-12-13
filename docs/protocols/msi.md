# MSI protocol notes

MSI (Micro-Star, USB vendor `1462` / `0db0`, SteelSeries-made laptop keyboards under `1038`) covers seven protocol worlds, one of which Lightsmith already drives: the **Mystic Light motherboard USB controller** in its 761-byte variant (`0db0:0076`, report `0x51`, used by X870/B850/Z890-era boards — implemented in Lightsmith). Documented here because they are missing from Lightsmith: (1) the **legacy Mystic Light motherboard variants** — 112-, 162- and 185-byte feature reports with report id `0x52` holding 10-byte per-zone records (JRGB, JPIPE, JRAINBOW, JCorsair, onboard LED zones), a per-LED direct report `0x53` (723 bytes, 240 RGB triples), and the JPIPE zone set on 185/761 boards; (2) **MSI GPUs over I²C** — two register-based ITE controller generations at I²C address `0x68` (GTX 10-series → RTX 30 "v1", RTX 40/50 "v2/ITE9"), reached through `NvAPI_I2CWriteEx` port 0/2; (3) **MSI keyboards** — MS_1565 (1462:1601), Mystic Light 64 (1462:1562/1563/1564), Vigor GK30 combo (0db0:0b30), the 3-zone laptop keyboard (1770:ff00) and the SteelSeries-made MSI laptop per-key keyboards and lightbars (1038:1122 / 1161 / 113a / 114b, 525-byte reports); (4) **MSI mice** — Clutch GM11 (0db0:0d11); (5) **MSI monitors** — Optix legacy and the newer "Gaming Controller" firmware (both on 1462:3fa4, report `0x71`/`0x72`); (6) **MPG CoreLiquid AIO coolers** (0db0:b130 K360, via liquidctl's GPL-3.0-or-later driver — 64-byte `0xD0`-prefixed reports plus the same 185-byte Mystic Light lighting report); and (7) the **Mystic Light SDK** (`MysticLight_SDK.dll`, 19 `MLAPI_*` functions) which is an IPC client for a running MSI Center, not a hardware protocol. Best first implementations for Lightsmith: the legacy 112/162-byte Mystic Light variants (small, close to the implemented 761 path), CoreLiquid lighting (it is literally the 185-byte Mystic Light packet), then GPU v1/v2 I²C, then the keyboards; the SDK is an optional bridge only.

## Sources

OpenRGB read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB` (HEAD `fbe93df`, post-release_1.1). Every file below had its first 15 lines read for its SPDX tag; the tag is shown per file. All are **`GPL-2.0-or-later`** unless noted, so Lightsmith may port from them.

Mystic Light motherboards:

- `Controllers/MSIMotherboardController/MSIMotherboardCommon.h` — `GPL-2.0-or-later` (zone/mode/speed/brightness enums, 112/162/185 packet structs, per-LED `0x53` and 761 `0x51` structs)
- `Controllers/MSIMotherboardController/MSIMotherboardControllerDetect.cpp` — `GPL-2.0-or-later` (variant selection by feature-report length; 122 board PIDs + common `0db0:0076`)
- `Controllers/MSIMotherboardController/MSIMotherboard112Controller/*` (3 files) — `GPL-2.0-or-later`
- `Controllers/MSIMotherboardController/MSIMotherboard162Controller/*` (4 files) — `GPL-2.0-or-later`
- `Controllers/MSIMotherboardController/MSIMotherboard185Controller/*` (4 files) — `GPL-2.0-or-later`
- `Controllers/MSIMotherboardController/MSIMotherboard761Controller/*` (4 files) — `GPL-2.0-or-later` (the variant Lightsmith already implements)

Other MSI controllers (all `GPL-2.0-or-later`):

- `Controllers/MSIGPUController/MSIGPUController/*` (5 files) — MSI GPU v1 (I²C `0x68`)
- `Controllers/MSIGPUController/MSIGPUv2Controller/*` (5 files) — MSI GPU v2 / ITE9 (RTX 40 + RTX 50)
- `Controllers/MSIKeyboardController/MSIKeyboard1565Controller/*` (4 files) — MS_1565 keyboard
- `Controllers/MSIKeyboardController/MSIMysticLight64Controller/*` (4 files) — MS_1562/1563/1564
- `Controllers/MSILaptopController/*` (4 files) — SteelSeries-made MSI laptop keyboards/lightbars (`1038:*`)
- `Controllers/MSI3ZoneController/*` (4 files) — 3-zone laptop keyboard (`1770:ff00`)
- `Controllers/MSIClutchController/MSIClutchGM11Controller/*` (4 files) — Clutch GM11
- `Controllers/MSIMonitorController/*` (5 files) — MSI monitors (`1462:3fa4`, `0x71`/`0x72` layouts)
- `Controllers/MSIOptixController/*` (4 files) — Optix legacy monitor path
- `Controllers/MSIVigorController/*` (4 files) — Vigor GK30 combo
- `Controllers/MSIRGBController/*` (4 files) — Nuvoton NCT6795/NCT6797 Super-IO RGB (DMI-matched board list)
- `Controllers/MSIFunctionLEDSuperIOController/*` (4 files) — X470 Gaming Pro Carbon function LED
- `Controllers/MSIMysticLightSMBusController/*` (4 files) — SMBus Mystic Light (X470 Gaming Pro Carbon, address `0x29`)

liquidctl (read-only clone at `D:\LightsmithRE\_src\liquidctl`), project licence GPL-3.0-or-later:

- `liquidctl/driver/msi.py` — `SPDX-License-Identifier: GPL-3.0-or-later` (MPG CoreLiquid K360 etc.)
- `docs/developer/protocol/coreliquid.md` — CoreLiquid command tables (0xB0/0xB6 firmware, `0x52` lighting report, `0xD0` fan/display commands)

MSI official:

- Mystic Light SDK Reference Documentation v1.0.0.04, Sept. 2019 (PDF, 420,106 bytes), fetched from MSI's Mystic Light SDK page https://www.msi.com/Landing/mystic-light-SDK-for-MSI-partners (downloaded copy at `D:\LightsmithRE\msi\Mystic_Light_Software_Development_Kit.pdf`); document is marked "Confidential"
- MSI Center installer 2.0.77.0 from https://www.msi.com/Landing/MSI-Center (downloaded copy at `D:\LightsmithRE\msi\center\MSI Center_2.0.77.0.exe`)

Other:

- Upstream OpenRGB: https://gitlab.com/CalcProgrammer1/OpenRGB (raw URL form `https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/master/<path>`)
- liquidctl upstream: https://github.com/liquidctl/liquidctl
- bparker06/msi-keyboard (original 3-zone keyboard reverse engineering, referenced by OpenRGB comments): https://github.com/bparker06/msi-keyboard

## Device table

GPU rows are `(PCI vendor, PCI device, MSI subsystem 1462, subsystem device)` tuples from the OpenRGB detectors, not USB ids. Kind values follow the Lightsmith device-kind table.

### Motherboards — Mystic Light USB (legacy 112/162/185 variants and 761)

The detector registers **122 individual board PIDs** under VID `1462` plus the two common rows under `0db0:0076`; a feature-report length probe (112/162/185) or the 761 handshake decides which packet set a board speaks. Representative verified rows:

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI Mystic Light common ("185-byte" boards: many Z390/X470/B450/B550/Z490 boards) | motherboard | 0db0:0076 | HID UP `0001` usage `00` (probe decides variant) | Mystic Light 112/162/185 | OpenRGB Mystic Light Detect |
| MSI Mystic Light X870-generation boards | motherboard | 0db0:0076 | HID UP `FF00` usage `01` | Mystic Light 761 (implemented in Lightsmith) | OpenRGB Mystic Light Detect |
| MSI Mystic Light MS_1720 / MS_7B12 / MS_7B16 / MS_7B17 / MS_7B18 / MS_7B50 / MS_7B85 / MS_7B92 / MS_7B93 (older 112/162/185 boards) | motherboard | 1462:1720 … 1462:7b93 | HID UP `0001` usage `00` | Mystic Light 112/162/185 | OpenRGB Mystic Light Detect |
| MSI Mystic Light MS_7C02–MS_7C98 series (Z490/B550/X570 era) | motherboard | 1462:7c02 … 1462:7c98 | HID UP `0001` usage `00` | Mystic Light 112/162/185 | OpenRGB Mystic Light Detect |
| MSI Mystic Light MS_7D03–MS_7D99 series (Z690/B660 era) | motherboard | 1462:7d03 … 1462:7d99 | HID UP `0001` usage `00` | Mystic Light 112/162/185 | OpenRGB Mystic Light Detect |
| MSI Mystic Light MS_7E01–MS_7E86 / MS_B926 (Z790/B765 + X870/B850/Z890 era) | motherboard | 1462:7e01 … 1462:7e86 | HID UP `0001` usage `00` | Mystic Light 112/162/185 / 761 | OpenRGB Mystic Light Detect |
| MSI boards exposed only via udev rules so far (MS_7E12, MS_7E16, MS_7E24, MS_7E26, MS_7E27, MS_7E49) | motherboard | 1462:7e12 … 1462:7e49 | HID | Mystic Light (variant by probe) | OpenRGB custom udev rules |
| Untested PIDs behind `ENABLE_UNTESTED_MYSTIC_LIGHT` (MS_3EA4, MS_4459, MS_7B10, MS_7B94, MS_7B96, MS_7C42, MS_7C70, MS_7C85, MS_7C88, MS_7C89, MS_7C96, MS_7C99, MS_905D) | motherboard | 1462:3ea4 … 1462:905d | HID UP `0001` usage `00` | Mystic Light (bricking risk noted upstream) | OpenRGB Mystic Light Detect (disabled) |

### Motherboards — other MSI paths

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI X470 GAMING PRO CARBON (MS-7B78) Mystic Light SMBus controller | motherboard | — (SMBus) | SMBus addr `0x29` | Mystic Light SMBus | OpenRGB MysticLightSMBus Detect |
| MSI Nuvoton NCT6795/NCT6797 boards (≈50 DMI-matched boards, e.g. B350 KRAIT GAMING MS-7B08, Z390-A PRO MS-7B98, B450M PRO-VDH MS-7B84-family) | motherboard | — (port I/O) | Super-IO LDN 9, ports `0x2E`/`0x4E` | MSI-RGB SuperIO | OpenRGB MSIRGB Detect |
| MSI X470 Gaming Pro Carbon function LED | motherboard | — (port I/O) | Super-IO `0x4E`, NCT6795 | MSI Function LED SuperIO | OpenRGB FunctionLED Detect |

### GPUs — MSI GPU v1 (I²C `0x68`, GTX 10-series → RTX 30)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI GeForce RTX 3060 Gaming X / Gaming X Trio / Gaming Z Trio | gpu | 10de:2503 / 2504 / 2487 | I2C 0x68 (NvAPI, port ≠ 1) | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3060 Ti Gaming X / Gaming X Trio / SUPER 3X OC | gpu | 10de:2486 / 2489 | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3070 Gaming(X) Trio / Suprim / Suprim X | gpu | 10de:2484 / 2488 | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3070 Ti Gaming X Trio / Suprim X | gpu | 10de:2482 | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3080 Gaming Z/X Trio / Suprim X / 12GB variants | gpu | 10de:2206 / 2216 / 220a | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3080 Ti Gaming X Trio / Suprim X | gpu | 10de:2208 | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GeForce RTX 3090 Gaming X Trio / Suprim / Suprim X / 3090 Ti variants | gpu | 10de:2204 | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI GTX 1660(SUPER/Ti) Gaming / Gaming X (and GTX 1070 Gaming X, RTX 2060/2070/2080(Ti/SUPER) Gaming/Armor/Duke/Sea Hawk — 83 table rows total) | gpu | 10de:1f08-family / 1e07-family | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI Radeon RX 5600 XT / 6600 XT / 6650 XT / 6700 XT / 6750 XT / 6800 / 6800 XT / 6900 XT / 6950 XT Gaming(X/Z) Trio | gpu | 1002:73bf / 73df | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |
| MSI Radeon RX 7900 XTX Gaming X Trio | gpu | 1002:744c | I2C 0x68 | MSI GPU v1 | OpenRGB MSI GPU Detect |

### GPUs — MSI GPU v2 / ITE9 (I²C `0x68`, RTX 40 + RTX 50)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI GeForce RTX 4060 Gaming X (and NV Edition) | gpu | 10de:2882 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4060 Ti Gaming X 8G/16G / Slim / Slim White | gpu | 10de:2803 / 2805 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4070 Gaming X Trio / Gaming X Slim | gpu | 10de:2786 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4070 SUPER Gaming X Slim (and White/MLG) | gpu | 10de:2783 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4070 Ti Gaming X Trio / Slim / Suprim X Trio | gpu | 10de:2782 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4070 Ti SUPER Gaming (X) Slim / Trio White | gpu | 10de:2705 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4080 Gaming X Trio / Slim White / Suprim X | gpu | 10de:2704 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4080 SUPER Gaming X Slim/Trio / Suprim X | gpu | 10de:2702 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 4090 Gaming X Trio / Gaming X Slim / Suprim (Liquid) X / Classic | gpu | 10de:2684 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 5060 / 5060 Ti Gaming(Trio) OC | gpu | 10de:2d04 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 5070 Gaming Trio | gpu | 10de:2f04 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |
| MSI GeForce RTX 5070 Ti Gaming Trio OC Plus | gpu | 10de:2c05 | I2C 0x68 | MSI GPU v2 | OpenRGB MSI GPUv2 Detect |

### Keyboards

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI Keyboard MS_1565 | keyboard | 1462:1601 | HID UP `00FF` usage `01`, 64-byte feature reports | MS_1565 (keyframed zones) | OpenRGB MSIKeyboard1565 Detect |
| MSI Mystic Light MS_1562 / MS_1563 / MS_1564 keyboards | keyboard | 1462:1562 / 1563 / 1564 | HID UP `00FF` usage `01`, 64-byte feature reports | Mystic Light 64 | OpenRGB MysticLight64 Detect |
| MSI Vigor GK30 combo (keyboard side) | keyboard | 0db0:0b30 | HID iface 1, UP `FF01` usage `01`, 8-byte feature reports | Vigor GK30 | OpenRGB Vigor Detect |
| MSI 3-Zone laptop keyboard (GT/GS/GP series, bparker06 protocol) | keyboard | 1770:ff00 | HID output reports, 8 bytes | MSI 3-zone | OpenRGB 3Zone Detect |
| MSI Raider A18 (KLC) per-key laptop keyboard (SteelSeries-made) | keyboard | 1038:1122 | HID feature reports, 525 bytes | MSI laptop KLC | OpenRGB MSILaptop Detect |
| MSI Raider A18 (ALC) lightbar | light | 1038:1161 | HID feature reports, 525 bytes | MSI laptop ALC | OpenRGB MSILaptop Detect |
| MSI GE68HX per-key laptop keyboard (SteelSeries-made) | keyboard | 1038:113a | HID feature reports, 525 bytes | MSI laptop KLC | OpenRGB MSILaptop Detect |
| MSI GE68HX lightbar | light | 1038:114b | HID reports (30-LED packets + 65-byte commit) | MSI laptop ALC lightbar | OpenRGB MSILaptop Detect |

### Mice / monitors / coolers

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| MSI Clutch GM11 | mouse | 0db0:0d11 | HID iface 2, UP `FF00` usage `FF00`, 8-byte packets | Clutch GM11 | OpenRGB Clutch Detect |
| MSI Optix MAG274QRF and siblings (legacy path) | monitor | 1462:3fa4 | HID iface 0, UP `FF00` usage `01`, 168-byte report `0x72` | MSI Optix | OpenRGB Optix Detect |
| MSI Gaming monitors, "Gaming Controller" MCU (MPG 322URX QD-OLED v34 verified; MAG272R, MAG301CR, MPG341QR, MPG321UR, MAG401QR, MAG325CQRF, MPG345CQRD, and ~20 more by firmware version) | monitor | 1462:3fa4 | HID iface 0, UP `0001` usage `00`; reports `0x71` (78 B) or `0x72` (168 B) | MSI Monitor 0x71/0x72 | OpenRGB Monitor Detect |
| MSI MPG Coreliquid K360 | cooler | 0db0:b130 | HID, 64-byte `0xD0` reports + 185-byte feature report `0x52` | CoreLiquid (Mystic Light MCU) | liquidctl msi.py |
| MSI MPG Coreliquid (suspected, e.g. K240/K280/B350-era) — experimental | cooler | 0db0:ca00 / 0db0:ca02 | HID, same command family | CoreLiquid | liquidctl msi.py |

## Protocol families

### 1. Mystic Light motherboard USB — legacy 112/162/185-byte variants (report `0x52`)

Transport: HID **feature** reports. VID/PID: `1462:<board pid>` (~122 PIDs) or the common `0db0:0076`; usage page `0x0001`/usage `0x00` (older rows) or `0xFF00`/`0x01` (newest X870 row). No checksum, no keep-alive. Detection: GET-FEATURE starting at report id `0x52` into a 200-byte buffer; the returned length selects the variant (112 / 162 / 185; ±1 tolerance). If none match, the board is handled by the 761 handshake (below).

The whole device state is one feature report containing 10-byte `ZoneData` records:

| Offset in ZoneData | Len | Meaning |
| --- | --- | --- |
| +0 | 1 | effect/mode (values below) |
| +1 | 3 | colour 1 R,G,B |
| +4 | 1 | speed/brightness flags: bits 0–1 speed (`0`=low,`1`=medium,`2`=high); bits 2–6 brightness level (1–10); bit 7 "sync setting JRGB" |
| +5 | 3 | colour 2 R,G,B |
| +8 | 1 | colour flags: bit 7 = use custom colour (else rainbow/auto); bit 0 = sync onboard; bits 1–5 sync JRAINBOW1/2, JCORSAIR, JPIPE1/2 |
| +9 | 1 | padding |

`RainbowZoneData` (JRAINBOW zones in the 185 packet) appends byte `cycle_or_led_num` (default 100 = percent of strip LEDs). `CorsairZoneData` (JCORSAIR) is 11 bytes: effect, colour, fan flags (default 40), Corsair device quantity, padding[4], individual flag.

Packet maps (report id `0x52`, then zones at 10-byte stride, then the save byte):

| Variant | Zone order (offsets) | Save byte |
| --- | --- | --- |
| 112 | JRGB1@1, JRAINBOW1@11, JCORSAIR@21, JCORSAIR-OUTERLL120@31, onboard LEDs 0–6 @41–101 | 111 |
| 162 | JRGB1@1, JRAINBOW1@11, JCORSAIR@21, OUTERLL120@31, onboard 0–10 @41–141, JRGB2@151 | 161 |
| 185 | JRGB1@1, JPIPE1@11, JPIPE2@21, JRAINBOW1@31(11B), JRAINBOW2@42(11B), JCORSAIR@53(11B), OUTERLL120@64, onboard 0–9 @74–164, JRGB2@174 | 184 |

Mode values (same enum across all Mystic Light MCU devices): `1` static, `2` breathing, `3` flashing, `4` double flashing, `5` lightning, `6` MSI marquee, `7` meteor, `8` water drop, `9` MSI rainbow, `10` pop, `12` jazz, `14` marquee, `15` colour ring, `16` planetary, `17` double meteor, `18` energy, `19` blink, `20` clock, `21` colour pulse, `22` colour shift, `23` colour wave, `25` rainbow, `26` rainbow wave, `27` visor, `28` JRAINBOW, `29`/`30` rainbow flashing/double flashing, `31` random, `34`/`35` colour ring flashing, `36` stack, `37` Corsair iCUE, `38` fire, `39` lava, `0` disable. Zones 13–23 (onboard LEDs) also mirror the previous zone's mode/brightness in the driver because boards chain their onboard LEDs.

**Direct mode (per-LED), 185 variant**: separate feature report `0x53` = `{0x53, 0x25, 0x06, 0x00, 0x00, 240 × RGB}` = 723 bytes, filling the onboard/JRGB zone colours. **112/162 direct mode**: the same `0x52` shape is reused as a "zone-based per-LED" packet where each onboard LED zone gets its own colour (7–11 independent zones), sent instead of the state packet while direct mode is active.

**Save to flash — the danger byte**: the final byte of the `0x52` packet (`save_data`) set to `1` persists the whole configuration to flash. Lightsmith must always send `0`.

**Firmware version** (also used by 761 and CoreLiquid): 64-byte output report `{0x01, 0xB0, 0xCC…}` then 64-byte read → byte 2 = `(hi<<4)|lo`; LDROM variant uses `0xB6`; the 185 detector rejects boards whose APROM is below a per-model minimum.

**JPIPE zone set**: JPIPE1/2 are the 10-byte zones at offsets 11/21 of the 185 packet (enum values 3/4; JPIPE3–5 enum values 5–7 have no packet slot in 112/162). On the 761 generation only `JPIPE_1` exists, as a fifth zone (see below).

### 2. Mystic Light motherboard USB — 761 variant (implemented by Lightsmith; summary for completeness)

Boards: X870/B850/Z890/Z870-era (~44 DMI-matched boards, e.g. MAG X870 TOMAHAWK WIFI MS-7E51, MPG X870E CARBON WIFI MS-7E49, MAG Z890 TOMAHAWK WIFI MS-7E32; EDGE TI models add a 10-LED JPIPE1). Handshake: GET-FEATURE `0x50` (290 B) "enables subsequent reads", then SEND-FEATURE `0x51` (761 B). Before any colour write the driver pushes a **setup report** `0x50` (274 bytes: 16-byte rows for 17 zones — row byte 0 `0x09`, an enable bitmask row `0xFF…`/`0x00`, `0x03`, tail `0x95 0x1E`; inactive zones zeroed), re-sent when zones are resized.

Per-LED colour packets are 728-byte feature reports `0x51`: `{0x51, 0x09, hdr0, hdr1, 0x00, 0x00, led_count, colors[720]}` where `hdr0` selects the header type (`0x08` = JAF/"EZ" connector, `0x04` = JARGB addressable, `0x06` = JPIPE), `hdr1` is the JARGB index (JARGB1=0, JARGB2=1, JARGB3=2) and `led_count` defaults to 240; `colors` holds 240 RGB triples. The driver sends five packets (JAF, JARGB1–3, JPIPE1); hardware modes are not implemented upstream in this variant (direct only). No checksum, no flash-save byte in the `0x51` packets.

### 3. Mystic Light SMBus (X470 Gaming Pro Carbon)

Transport: motherboard SMBus, 7-bit address `0x29`; detector requires DMI `X470 GAMING PRO CARBON (MS-7B78)` + AMD FCH SMBus with MSI subsystem `1462:7b78`; probe reads board id register `0xF1` == `0x78` and signature register `0xF2` == `0x0A`. Register interface (byte writes):

| Register/cmd | Meaning |
| --- | --- |
| `0x80`–`0x83` | zone selection bitmask (4 bytes, LE; analog zones `0x047F`, digital (JRAINBOW) zones bit 11+ = `0xFFFFF800`) |
| `0x88` / `0x89` / `0x8A` | red / green / colour-commit command |
| `0x9F` | mode command (analog: `0x00` global reset, `0x02` static, `0x03` default, `0x90` breathing, `0x91` flashing, `0x92` marquee, `0x93` meteor, `0x94` stack, `0x95` rainbow, `0x96` lightning, `0x99` double flashing) |
| `0xE0`–`0xE5` | per-effect parameter bytes (e.g. breathing `{E0:00, E1:0D}`, flashing `{E0:00, E1:32, E2:64}`) |
| `0x9D` | digital (JRAINBOW) enable; `0x9B` digital preset (`0x02` planetary, `0x03` double meteor, `0x04` energy, `0x05` adagio); `0x8F` digital static; JRAINBOW modes also map to `0xA0`–`0xAA` (blink, clock, colour pulse, colour shift, colour wave, marquee, rainbow, visor) |

Static colour sequence: select zones (`0x80..0x83`), write `0x88`/`0x89` (+ blue via colour command `0x8A`), write mode command `0x9F = 0x02`. No checksum, no keep-alive; nothing writes flash.

### 4. MSI GPUs over I²C (v1 and v2/ITE9)

Transport: GPU SMBus via `NvAPI_I2CWriteEx`/`NvAPI_I2CReadEx` (same marshalling as the Gigabyte notes: `NV_I2C_INFO_V3`, `i2c_dev_address = addr << 1`); address `0x68` for both generations. Important difference from Gigabyte: for NVIDIA cards the OpenRGB detector **skips port 1** — MSI GPU RGB controllers answer on the other ports (`port_id != 1`); AMD cards use the AMD GPU i²c bus. Detection is by PCI subsystem `1462:<sub>` with ~83 v1 rows and ~49 v2 rows.

**v1** (ITE MCU, GTX 1070 → RTX 3090 Ti): single-byte register writes, 20 ms pacing.

| Register | Meaning |
| --- | --- |
| `0x22` | mode (values below) |
| `0x27`–`0x29` | colour 2 R,G,B |
| `0x2A`–`0x2C` | colour 3 R,G,B |
| `0x30`–`0x32` | colour 1 R,G,B |
| `0x36` | brightness (0–5; vendor multiplies by 20) |
| `0x38` | speed (0–2) |
| `0x3F` | save/commit (write `0x00`) |

Modes: `0x01` off, `0x02` flashing, `0x03` double flashing, `0x04` breathing, `0x05` patrolling, `0x06` streaming, `0x07` magic, `0x08` rainbow, `0x09` flowing, `0x0B` rhythm, `0x0D` stack, `0x0F` whirling, `0x11` twisting, `0x13` static, `0x14` fade-in, `0x15` lightning, `0x16` meteor, `0x18` marquee, `0x1A` raindrop, `0x1D` laminating, `0x1F` wave. Static colour = write R1G1B1 (`0x30..0x32`), mode `0x13`, brightness/speed, then commit `0x3F`. The commit (`0x3F`) is the vendor's "save" — treat it as flash-dangerous, manual-only.

**v2 / ITE9** (RTX 40 and RTX 50 series): same registers plus colour **block** writes (`0x27`/`0x28`/`0x29` as 3-byte I²C block writes with on-wire order **B,G,R**), a control register `0x46` (`0x00` right, `0x02` left, `0x01` = non-RGB programming mode), an idle/programming mode `0x1C`, extra modes (`0x0A` flowing v2, `0x0B` rhythm colour, `0x0C` rhythm, `0x21` arrow), brightness 1–5 (×20), speed 0–2, and a mandatory ~20 ms sleep after every register/block write. Commit is still `0x3F`.

### 5. MSI keyboards

**MS_1565** (`1462:1601`, UP `00FF` usage `01`): 64-byte feature reports `{0x02, 0x02, mode, speed_hi, speed_lo, 0x00, 0x00, 0x0F, 0x01, wave_dir, 10 × keyframe(time, R, G, B), padding[14]}`. Speed is a u16 LE of the animation cycle in 1/100 s units (1 s = 100). Modes: `0` off, `1` steady, `2` breathing, `3` cycle, `4` wave (direction byte `0`/`1`). Zones: 1–4 plus "device" (all). Static colour = one keyframe at time 0, mode steady.

**Mystic Light 64** (`1462:1562/1563/1564`, UP `00FF` usage `01`): 64-byte feature reports `{0x02, 0x00, mode, speed(0–2), brightness(1–10), num_colors(≤7), 7 × RGB, padding[37]}`. Modes: `0` off, `1` steady, `2` breathing, `3` pulse, `4` double pulse, `5` cycle, `6` smooth cycle.

**Vigor GK30 combo** (`0db0:0b30`, iface 1, UP `FF01` usage `01`): 8-byte feature reports `{0x07, 0xFF, mode, …}`. Modes are nibble-shifted: `0x00` off, `0x10` static, `0x20` breathing, `0x30` rainbow, `0x40` meteor, `0x50` ripple, `0x60` dimming, `0x70` custom. Brightness 1–3, speed 1–3. Colours use a 7-entry index palette (red, yellow, green, cyan, blue, magenta, white); black selects off. 6 LED zones. No checksum.

**3-zone laptop keyboard** (`1770:ff00`): plain 8-byte **output** reports, one per zone: `{0x01, 0x02, 0x40, 0x01, R, G, B, 0xEC}` (the trailing `0xEC` is a constant terminator, not a checksum). Three zones (left/center/right).

**SteelSeries-made MSI laptop keyboards/lightbars** (`1038:*`): two sub-protocols.
- *KLC per-key keyboard* (Raider A18 `1038:1122`, GE68HX `1038:113a`): 525-byte feature reports `{0x00, 0x0C, 0x00, 0x66, 0x00, 130 × (zone_id, R, G, B)}` — zone ids come from a per-model key matrix (6×23 = up to 138 keys); entries with zone id `0xFF` are ignored.
- *ALC lightbar* (Raider A18 `1038:1161`, GE68HX `1038:114b`): 525-byte feature reports `{0x00, 0x0E, 0x00, count, 0x00, ≤30 × 12-byte entries}` where each entry is `{R, G, B, 0,0,0,0,0, 0x01(enable), 0x00, zone_id}`; followed by a 65-byte **output** report commit `{0x00, 0x0D, 0x00, 0x02, 0x00…}`.
No checksums; no flash saves observed.

### 6. MSI Clutch GM11 mouse

Transport: HID, interface 2, UP `FF00` usage `FF00`, 8-byte packets (`0db0:0d11`). Commands: handshake `0x03`; LED control `0x05` (brightness at reg offset `0x00`); palette prep `0x10` (uploads a 33-entry palette, terminated by `0xD0`, then slot `0x07` = custom); mode trigger `0x85`. Modes: `0x00` off, `0x01` wave, `0x02` static, `0x03` breathing, `0x04` radar, `0x05` horizon, `0x06` ripple, `0x07` reactive. Brightness 0–255, speed 1–3, direction up/down. Packets are paced 5 ms apart. No checksum documented; no flash saves observed (palette upload is volatile).

### 7. MSI monitors (1462:3fa4, two firmware families)

**Optix legacy** (UP `FF00` usage `01`): 168-byte feature reports with report id `0x72`; 12 LEDs; per-LED direct colours start at byte offset 72 (`24*3`); 48-byte colour packets; modes: `0x01` static/direct, `0x02` breathing, `0x03` flashing, `0x04` double flashing, `0x05` lightning, `0x07` meteor, `0x08` stack, `0x0F` rainbow, `0x10` planetary, `0x11` double meteor, `0x12` energy, `0x13` blink, `0x14` clock, `0x15` colour pulse, `0x16` colour shift, `0x17` colour wave, `0x18` marquee, `0x1A` rainbow wave, `0x1B` visor; brightness 0–100, speed 0–2; mode-specific "mysterious flag" `0x80` for some modes. Feature report writes block the control pipe for tens of ms — pace writes ~5 ms apart.

**"Gaming Controller" MCU** (UP `0001` usage `00`): layout version query via 64-byte report `{0x01, 0xB0}` → answer `{0x01, 0x5A, version}`. Version selects the layout:
- `0x71` family (78-byte report): operative block at offset 12, second colour array at offset 50, **store-to-flash byte at offset 77** (never set), LED counts 7–9 (MAG251RX, MAG270CR, MAG272-class).
- `0x72` family (168-byte report): colour array A at offset 23 (24 slots), array B at offset 95, **store-to-flash byte at offset 167** (never set); LED count and fill direction (right-to-left, left-to-right, up-to-down, circle, C-type) from a per-version table (27 rows; only version 34 / MPG 322URX is hardware-verified upstream). Mode values match the motherboard Mystic Light enum.

### 8. MPG CoreLiquid AIO coolers (liquidctl)

Transport: HID. Lighting uses the **same 185-byte Mystic Light feature report `0x52`** as the motherboard family (mode at byte `0x1F`, JRainbow1 colour at `0x20–0x22`, speed bits 0–1 of byte `0x23`, brightness bits 2–6 of byte `0x24`, colour2 at `0x24–0x26`, custom-colour bit 7 of byte `0x27`, JRainbow1 LED count at `0x29`, JRainbow2 count at `0x34`, stripe/fan + fan-type bits of `0x3D`, Corsair quantity bits 2–7 of `0x3E`, JCorsair count `0x3F`, LL120-outer bit of `0x48`, combined-JRGB bit 7 of `0x4E`, sync bits of `0x52`, **save byte at `0xB8`** — never set). Mode numbering is the motherboard enum above. Everything else rides 64-byte reports prefixed `0xD0`: CPU/GPU status feeds (`0x85`/`0x86`, required for fan control), fan duty/temperature curves (`0x40`/`0x41`, `0x32`/`0x33`), live fan status (`0x31`), OLED display (`0x71` hardware monitor, `0x7A` clock, `0x7E` brightness/direction, `0x93` user message), image upload (`0xC0/0xC1` GIF, `0xD0`/`0xD1` banner, checksum `0xC2`/`0xD2`; 240×320 24-bit BMP in 60-byte chunks). Firmware queries reuse the motherboard commands `0xB0`/`0xB6` (plus `0xF1` screen version, `0xB1` model index). Non-lighting properties worth exposing: pump/radiator fan RPM and duty, CPU/GPU status echo, OLED content.

### 9. Super-IO paths (Nuvoton)

**MSI-RGB**: NCT6795/NCT6797 Super-IO at port `0x2E`/`0x4E`, logical device `0x09`; enable `0xE0`, config `0x00`, colour data via index registers (`0x10..0x12`/`0x20..0x22` family), `0xFD` bank bit; a DMI list of ~50 boards decides support and an R/B swap flag for some. Windows access needs a kernel I/O helper (PawnIO-class) — same constraint as the Gigabyte SuperIO family.

**MSI Function LED SuperIO**: X470 Gaming Pro Carbon only, same NCT6795, drives the board's debug/"function" LED strip.

### 10. Mystic Light SDK (`MysticLight_SDK.dll`) — not a hardware protocol

The SDK is a COM-style automation interface over a **running MSI Center + Mystic Light** installation ("MSI Mystic Light related applications must be installed before using the SDK function" — the doc's own words; `MLAPI_NO_IMPLEMENTED = -3` means "MSI application not found or installed version not supported"). Relevant facts:

- DLL: `MysticLight_SDK.dll` (ships inside the MSI Center / Mystic Light feature install, not redistributable on its own; SDK doc v1.0.0.04, Sept 2019, marked Confidential).
- Exports (`MLAPI_*`, all `int` returning status, COM types BSTR/DWORD/SAFEARRAY): `MLAPI_GetErrorMessage`, `MLAPI_Initialize`, `MLAPI_GetDeviceInfo`, `MLAPI_GetDeviceName`, `MLAPI_GetDeviceNameEx`, `MLAPI_GetLedInfo`, `MLAPI_GetLedName`, `MLAPI_GetLedColor`, `MLAPI_GetLedStyle`, `MLAPI_GetLedMaxBright`, `MLAPI_GetLedBright`, `MLAPI_GetLedMaxSpeed`, `MLAPI_GetLedSpeed`, `MLAPI_SetLedColor`, `MLAPI_SetLedColors`, `MLAPI_SetLedColorEx`, `MLAPI_SetLedColorSync`, `MLAPI_SetLedStyle`, `MLAPI_SetLedBright`, `MLAPI_SetLedSpeed`.
- Status values: `MLAPI_OK=0`, `MLAPI_ERROR=-1`, `MLAPI_TIMEOUT=-2`, `MLAPI_NO_IMPLEMENTED=-3`, `MLAPI_NOT_INITIALIZED=-4`, `MLAPI_INVALID_ARGUMENT=-101`, `MLAPI_DEVICE_NOT_FOUND=-102`, `MLAPI_NOT_SUPPORTED=-103`.
- Device addressing is by **type string** (motherboard, vga, keyboard, mouse, headset…) plus LED index; "Direct Lighting Control"/"Direct All Sync" styles are selected via `MLAPI_SetLedStyle` before per-LED colour calls; `Sync` arguments force immediate commit.
- Because it is an IPC client of MSI Center, it inherits MSI Center's elevation requirements (the SDK path needs the app running with its service; practical use needs admin), conflicts with Lightsmith's hardware-ownership model, and covers exactly the devices Lightsmith can drive directly. Recommendation: bridge/optional only, never the primary path.

## Vendor software

| File | Version | Size | How obtained | Notes |
| --- | --- | --- | --- | --- |
| `MSI Center_2.0.77.0.exe` | 2.0.77.0 (build created 2026-05-22) | 596,796,400 B | `https://www.msi.com/` official download (also present as `MSI-Center.zip`, which merely wraps the same exe) | 32-bit PE bootstrapper with ~595 MB appended payload. 7-Zip 24.09 sees only the PE stub; a full-file signature sweep found no ZIP, 7z, RAR or CAB container anywhere in the file, so the payload uses a custom (likely wrapped/encrypted) format that did not yield to static unpacking, and no device database or feature-pack files were extracted. MSI Center's device data normally lives under `%ProgramFiles%\MSI Center` after install (JSON/SQLite feature packs per component) — not inspectable here without violating the no-execution rule. |
| `Mystic_Light_Software_Development_Kit.pdf` | SDK 1.0.0.04 (Sept 2019) | 420,106 B | MSI Mystic Light SDK landing page | Documented above in full: 20 `MLAPI_*` functions, status codes, system requirements (MSI Mystic Light app installed, Windows 7–10, C++/C#). The SDK download bundle (`MLSDK.zip` with headers + `MysticLight_SDK.dll`) was **not** downloaded separately: the landing page links it through MSI Center tooling and no direct official URL could be confirmed; the PDF alone documents the API surface. |

Vendor DLLs a third-party program could load at run time: `MysticLight_SDK.dll` (exports above; requires MSI Center installed and running, effectively admin; proprietary, no redistribution licence found — the doc is marked Confidential). `NvAPI_I2CWriteEx`/`ReadEx` come from the user's own `nvapi64.dll` (see the Gigabyte notes), not from MSI.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Mystic Light 112/162/185 zone records, mode enum, save byte | high | `MSIMotherboardCommon.h` + all three controllers read in full; structure matches liquidctl's independently documented CoreLiquid `0x52` report |
| Per-LED `0x53` 723-byte report (185 variant) | high | struct in `MSIMotherboardCommon.h`, used by the 185 controller's direct mode |
| 761 handshake (`0x50` read-enable + `0x51` send), setup array, 728-byte per-LED packets | high | controller + detector read in full; Lightsmith's existing driver corroborates the same wire behaviour |
| Variant selection by feature-report length (112/162/185 ±1) | high | explicit in `MSIMotherboardControllerDetect.cpp` |
| MSI GPU v1/v2 register maps (`0x22`/`0x30`/`0x3F`, block writes BGR, `0x46` control, 20 ms pacing) | high | both controllers read in full |
| MSI GPUs answer on NvAPI port ≠ 1 | high | explicit guard in the v1 detector |
| Keyboard protocols (MS_1565 keyframes, MysticLight64, GK30, 3-zone, KLC/ALC 525-byte) | high | each driver read in full |
| Clutch GM11 command set | high | header + controller read in full |
| Monitor 0x71/0x72 layouts incl. version table | medium-high | read in full; upstream itself states only version 34 (MPG 322URX) is hardware-verified |
| CoreLiquid `0xD0` command set and `0x52` lighting offsets | high | liquidctl protocol doc + driver, GPL-3.0-or-later, hardware-tested project |
| Mystic Light SMBus (`0x29`, registers/commands) | medium | single-board driver, code read in full but only one board known |
| SuperIO register details | low-medium | headers/registers skimmed; port-I/O path needs a kernel helper anyway |
| Mystic Light SDK function set and requirements | high | read directly from MSI's SDK reference PDF |
| MSI Center payload contents (device DB) | low | installer could not be unpacked statically; claims restricted to packaging metadata |
| "Save" semantics (`0x52` last byte, `0x3F` GPU commit, monitor store bytes) | medium-high for byte locations, medium for real flash permanence | byte positions are explicit in code; no hardware was touched for this document |

## Implementation recommendation

- **Generic data-driven HID "protocol pack" material**: Mystic Light 112/162 (the `0x52` packet is pure data — zone offsets, mode enum, speed/brightness bitfield; a template with a per-board zone map covers dozens of boards); Mystic Light 64 keyboards; MS_1565 (fixed 64-byte frame with a colour-keyframe array); Vigor GK30 (8-byte frame); 3-zone keyboard (8-byte output frames); MSI GPU v1 (a register table plus mode/speed/brightness values); CoreLiquid lighting (the 185-byte `0x52` template again); monitor `0x71`/`0x72` uniform-colour modes.
- **Needs real code**: the GPU I²C transports (NvAPI marshalling, port selection ≠ 1, 20 ms pacing, block writes with BGR order); the 185 per-LED `0x53` direct path and the 112/162 zone-based direct switching; the 761 setup-array + five-packet flow (already implemented in Lightsmith — extend, don't rewrite); SteelSeries laptop KLC/ALC (matrix maps and 30-LED chunking with commit); Clutch GM11 (palette upload state machine); CoreLiquid fan/display features (status feeds are mandatory for fan control).
- **Avoid**: the `0x52` save byte (last byte, 185-family and CoreLiquid `0xB8`), the GPU `0x3F` commit in automatic flows, the monitor store-flash bytes (`0x71` offset 77, `0x72` offset 167), and the disabled "untested" motherboard PID list (upstream documented a bricking risk there).
- **Priority order for Lightsmith**: (1) Mystic Light 112/162/185 motherboard variants (biggest installed base, minimal code once the `0x52` template exists); (2) CoreLiquid K360 lighting (reuses the same template; fans/properties later); (3) MSI GPU v1/v2 I²C; (4) keyboards (GK30 and MysticLight64 via protocol pack, KLC/ALC with real code); (5) Clutch GM11 and monitors; (6) Mystic Light SMBus/SuperIO paths and the SDK bridge last.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- The 3-zone laptop keyboard (1770:ff00) uses feature reports with report id 1, not output reports, and writes regions 1-7 (4 LEDs), not three zones.

## Corrections found while writing the legacy Mystic Light driver

A pass over `MSIMotherboardControllerDetect.cpp`, `MSIMotherboardCommon.h` and the 112, 162
and 185 controllers (OpenRGB `fbe93df`) for the `msi_mysticlight_legacy` driver found these
errors and gaps in family 1 above. Where the two disagree, this section wins.

- The detector registers **109** board PIDs under `1462`, all on usage page `0x0001` usage
  `0x00`, plus the two `0db0:0076` rows. "122" counts the 13 PIDs behind
  `ENABLE_UNTESTED_MYSTIC_LIGHT` as well. The six udev-only PIDs (MS_7E12 … MS_7E49) are not
  registered for detection at all.
- The variant is decided by the length of the `0x52` report for every registered row,
  including the `1462:7Exx` rows; no PID table picks the variant. The report descriptor
  already declares `0x52` with the exact length, so it can be read without any I/O.
- On `0db0:0076` the 185 controller takes the board id from the first four characters of
  the USB serial number (hex). The 112 and 162 controllers use the USB PID as is.
- Onboard records: slot 0 is the sync master; onboard LED `k` is slot `k + 1`. The 112
  report has 7 slots, so only 6 onboard LEDs have their own record (upstream's 7th LED has
  none). Static mode on 112/162 clears the master's onboard-sync bit; on 185 it keeps it.
- Record mapping quirks: on 162 boards JRAINBOW 2 is the onboard slot 10 record (@141). On
  185 boards with board id `>= 0x7D03` ("mixed mode") JRGB 2 is the onboard slot 6 record
  (@134) and onboard slot 6 moves to the OUTERLL120 record (@64). JRAINBOW 3 (a 185 zone
  the table above omits) shares the JCORSAIR record (@53) and needs byte 9 of it set to 4.
  On 185 boards without onboard LEDs, JRGB/JPIPE settings are mirrored into the master
  record with the onboard-sync bit set.
- "112/162 direct mode" is only true for 112: the 162 controller has no direct mode (its
  "Direct" is static mode on the state packet). The 112 packet, and the 185 zone-based
  direct packet used by a few boards, are built from scratch (unused records zeroed), not
  edited from the report read back.
- The 185 per-LED `0x53` report needs an "enable per-LED" `0x52` report first, also built
  from scratch (master mode byte `0x25`, fixed flag bytes, JRAINBOW LED counts 40/200/240).
  `0x25` in the master's mode byte is how upstream recognises a board left in direct mode.
- 185 static writes send two `0x52` reports: the state just read back, then the new state
  ("Windows Mystic Light sends two consecutive reports").
- Only one board row has a minimum firmware: `0x7C56` (MPG B550 GAMING PLUS) needs APROM
  version `0x06` (byte 2 of the answer to `01 b0 cc…`); upstream skips the board below it.
- The 185 JCORSAIR record is 11 bytes: bytes 5-7 are the Corsair device quantity and
  padding, not colour 2. Upstream's static mode writes colour 2 over them; Lightsmith keeps
  them and writes only the mode, colour, speed/brightness and flags bytes.
- `msi_mysticlight_legacy` (experimental) sets every driven zone to a static colour by
  editing the report read back (mode `1`, colour 1 and 2, speed/brightness `0x28`, flags
  bit 7; sync bits cleared on the master as described in the driver) and always sends save
  byte `0`. It uses neither the `0x53` per-LED report nor the scratch-built direct packets.
