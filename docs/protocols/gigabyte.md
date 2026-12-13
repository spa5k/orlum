# Gigabyte protocol notes

Gigabyte (and its gaming brand AORUS) splits into seven protocol worlds: (1) **RGB Fusion 2 "Blackwell" GPU lighting over I²C** — a 64-byte block protocol on I²C address `0x75` behind the GPU's SMBus master, used by RTX 50 / RX 9000 cards (this is the family of the project owner's Gigabyte RTX 5070 Ti, subsystem `1458:4183`); (2) the **older RGB Fusion 2 GPU** 8-byte block protocol on addresses `0x47`–`0x73` (Turing through early Blackwell); (3) the **first-generation RGB Fusion GPU** byte-protocol (`0x40`/`0x88`/`0xAA`); all three are reached on Windows through NVIDIA's `NvAPI_I2CWriteEx`/`NvAPI_I2CReadEx` (port 1 of the GPU) or through AMD GPU bus drivers on Radeon cards; (4) **RGB Fusion 2 USB** on ITE Tech IT8297 / IT5702 / IT5711 / IT8950 motherboard controllers (VID `048d`, PIDs `8297`/`5702`/`5711`/`8950`) plus the GC-USB dongle (`0414:a100`) — 64-byte HID feature reports with report id `0xCC`, usage page `FF89`, with per-zone effect packets (`0x20..0x27`, `0x90..0x92`), addressable-strip data packets (`0x58`/`0x59`, and `0x62`–`0x65` on IT5711), an apply command (`0x28`), a Gen2 strip scanner (`0x38`–`0x3F`), calibration (`0x33`), LED-count (`0x34`) and flash-save (`0x5E`); (5) **RGB Fusion SMBus motherboards** (gen 1 at `0x28`, Fusion 2 at `0x68`, Fusion 2 DRAM at `0x67`); (6) AORUS **Super I/O** RGB (x87/55/55 entry, registers `0xB0..0xC5`); and (7) AORUS **USB peripherals** over Holtek/Gigabyte HID (`1044:*` and `0414:*`): ATC800 cooler, Waterforce X II 360 AIO ("Castor3"), M2 mouse, C300 Glass case, Aorus laptop keyboards. Best first implementations for Lightsmith: the Blackwell GPU protocol (well documented, covers the owner's card — but note `0x4183` is missing from every published detection table and needs a capture to assign a layout), then RGB Fusion 2 USB (rich, data-driven, but many board-specific layouts), then Fusion 2 SMBus/DRAM, then the AORUS USB peripherals; the legacy gen-1 families are low priority.

## Sources

OpenRGB read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB` (HEAD commit `fbe93df`, post-release_1.1). Every file below had its first 15 lines read for the SPDX tag; the tag is shown per file. Files marked **GPL-2.0-or-later** may be ported by Lightsmith; files marked **GPL-2.0-only** may not.

GPU I²C controllers:

- `Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUDefinitions.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2GPUController/GigabyteRGBFusion2GPUController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2GPUController/GigabyteRGBFusion2GPUControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2GPUController/RGBController_GigabyteRGBFusion2GPU.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusionGPUController/GigabyteRGBFusionGPUController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusionGPUController/GigabyteRGBFusionGPUControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusionGPUController/RGBController_GigabyteRGBFusionGPU.cpp` / `.h` — `GPL-2.0-or-later`

I²C transport:

- `i2c_smbus/Windows/i2c_smbus_nvapi.cpp` — `GPL-2.0-or-later` (NvAPI I²C bridge; port 1, `NvAPI_I2CWriteEx`/`ReadEx`)
- `i2c_smbus/Windows/i2c_smbus_nvapi.h` — `GPL-2.0-or-later`
- `dependencies/NVFC/nvapi.h` (NV_I2C_INFO_V3 layout, interface ids), `dependencies/NVFC/nvapi.cpp` (QueryInterface ids) — bundled headers in the OpenRGB repo, no SPDX tag on the struct definitions themselves (project-internal)
- `pci_ids/pci_ids.h` — project-internal id table (no SPDX tag in first 15 lines)

RGB Fusion 2 USB:

- `Controllers/GigabyteRGBFusion2USBController/GigabyteRGBFusion2USBController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2USBController/GigabyteRGBFusion2USBControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2USBController/RGBController_GigabyteRGBFusion2USB.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2USBController/GigabyteFusion2USB_Devices.cpp` — **`GPL-2.0-only`** (549 board layout entries; do not port, reimplement from the facts below)
- `Controllers/GigabyteRGBFusion2USBController/GigabyteFusion2USB_Devices.h` — **`GPL-2.0-only`** (zone index/header-register enum: `HDR_D_LED1_ARGB = 0x58`, `HDR_D_LED2_ARGB = 0x59`, `HDR_D_LED3_ARGB = 0x62`, `HDR_D_LED4_ARGB = 0x63`, `ONBOARD1_ARGB = 0x64`, `ONBOARD2_ARGB = 0x65`; these are facts, safe to use)

Historical versions of the same controller fetched from upstream tags (for the legacy layouts; both untagged in 2020–2023, i.e. no SPDX line, and `GPL-2.0-only` in release_candidate_1.0rc2):

- tag `release_0.8` and `release_0.9`: `Controllers/GigabyteRGBFusion2USBController/GigabyteRGBFusion2USBController.cpp` / `.h` — untagged (no SPDX line at that time)
- tag `release_candidate_1.0rc2`: same files — `GPL-2.0-only`
- (upstream later mass-relabelled to `GPL-2.0-or-later` in commit `c71cc4f1`, "original LICENSE file includes an or-later clause", 2025-09-28)

SMBus / SuperIO / DRAM:

- `Controllers/GigabyteRGBFusionController/*` (6 files) — all `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2SMBusController/*` (7 files) — all `GPL-2.0-or-later`
- `Controllers/GigabyteRGBFusion2DRAMController/*` (5 files) — all `GPL-2.0-or-later`
- `Controllers/GigabyteSuperIORGBController/*` (5 files) — all `GPL-2.0-or-later`

AORUS USB peripherals:

- `Controllers/GigabyteAorusCPUCoolerController/*` (5 files, ATC800) — all `GPL-2.0-or-later`
- `Controllers/GigabyteCastor3Controller/*` (5 files, Waterforce X II 360 AIO) — all `GPL-2.0-or-later`
- `Controllers/GigabyteAorusMouseController/*` (5 files, Aorus M2) — all `GPL-2.0-or-later`
- `Controllers/GigabyteAorusPCCaseController/*` (5 files, C300 Glass) — all `GPL-2.0-or-later`
- `Controllers/GigabyteAorusLaptopController/*` (5 files) — all `GPL-2.0-or-later`

liquidctl (read-only clone at `D:\LightsmithRE\_src\liquidctl`), project licence GPL-3.0-or-later:

- `liquidctl/driver/rgb_fusion2.py` — `SPDX-License-Identifier: GPL-3.0-or-later` (independent implementation of the IT5702/IT8297 feature-report protocol; confirms report id `0xCC`, init `0x60`, apply `0x28 FF`, channels `led1..led8` = `0x20..0x27`)

Other:

- Upstream OpenRGB: https://gitlab.com/CalcProgrammer1/OpenRGB (raw file URL form `https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/master/<path>`)
- liquidctl upstream: https://github.com/liquidctl/liquidctl ; device guide `docs/gigabyte-rgb-fusion2-guide.md`
- TechPowerUp VGA BIOS collection (subsystem-id → model mapping for Gigabyte RTX 5070 Ti cards): https://www.techpowerup.com/vgabios/ (e.g. `1458 4180` = RTX 5070 Ti EAGLE OC, `1458 4181` = RTX 5070 Ti GAMING OC)
- Gigabyte RGB Fusion download page (vendor software): https://www.gigabyte.com/Press/News/2331 and the utility list under https://www.gigabyte.com/Motherboard/ — the installer used here was fetched from Gigabyte's own CDN (`download.gigabyte.com`), see "Vendor software"

## Device table

GPU rows are `(PCI vendor, PCI device, subsystem vendor 1458, subsystem device)` tuples from the OpenRGB detectors (these are not USB VID:PIDs; the I²C bus is behind the GPU). Kind values follow the Lightsmith device-kind table.

### GPUs — RGB Fusion 2 "Blackwell" protocol (I²C `0x75`, 64-byte blocks)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Gigabyte GeForce RTX 5060 Ti Gaming OC 16G (sub 1458:4191) | gpu | 10de:2d04 | I2C 0x75 | Fusion2 Blackwell (single zone: the upstream detector registers it with the single-zone function despite the name) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5060 Ti Aero OC 16G (sub 1458:4192) | gpu | 10de:2d04 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Aero OC 12G (10de:2f04, sub 1458:4184) | gpu | 10de:2f04 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Eagle OC 12G (10de:2f04, sub 1458:417d) | gpu | 10de:2f04 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Eagle OC ICE 12G (10de:2f04, sub 1458:4185) | gpu | 10de:2f04 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Gaming OC 12G (10de:2f04, sub 1458:4174) | gpu | 10de:2f04 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Ti Eagle OC 16G (10de:2c05, sub 1458:4180) | gpu | 10de:2c05 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Ti Eagle OC ICE 16G (10de:2c05, sub 1458:4182) | gpu | 10de:2c05 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Ti Aero OC 16G (10de:2c05, sub 1458:417f) | gpu | 10de:2c05 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5070 Ti Gaming OC 16G (10de:2c05, sub 1458:4181) | gpu | 10de:2c05 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| **Gigabyte RTX 5070 Ti, subsystem 1458:4183 (project owner's card — model unknown, NOT in any table)** | gpu | 10de:2c05 | I2C 0x75 | Fusion2 Blackwell (layout TBD) | probe-comment signatures; not in OpenRGB Detect |
| Gigabyte GeForce RTX 5080 Aero OC 16G (10de:2c02, sub 1458:4179) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (single zone) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5080 Gaming OC 16G (10de:2c02, sub 1458:4176) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5080 MASTER 16G (sub 1458:4178) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (MASTER 5080 layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5080 MASTER ICE 16G (sub 1458:418c) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (MASTER 5080 layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5080 XTREME WATERFORCE 16G (sub 1458:418a) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (AORUS Waterforce layout) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5080 XTREME WATERFORCE 16G (sub 1458:418b) | gpu | 10de:2c02 | I2C 0x75 | Fusion2 Blackwell (Waterforce layout) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5090 Gaming OC 32G (10de:2b85, sub 1458:416f) | gpu | 10de:2b85 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5090 XTREME WATERFORCE 32G (sub 1458:4171) | gpu | 10de:2b85 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte GeForce RTX 5090 XTREME WATERFORCE WB 32G (sub 1458:4172) | gpu | 10de:2b85 | I2C 0x75 | Fusion2 Blackwell (Waterforce layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5090 MASTER 32G (sub 1458:416e) | gpu | 10de:2b85 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5090 MASTER ICE 32G (sub 1458:4199) | gpu | 10de:2b85 | I2C 0x75 | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |
| Gigabyte AORUS GeForce RTX 5090 D V2 MASTER ICE 24G (10de:2b8c, sub 1458:41ca) | gpu | 10de:2b8c | I2C 0x75 | Fusion2 Blackwell (5090D V2 ICE layout) | OpenRGB Blackwell Detect |
| Gigabyte Radeon RX 9070 XT GAMING OC 16G (Navi48) | gpu | 1002:7550 | I2C 0x75 (AMD GPU bus) | Fusion2 Blackwell (Gaming layout) | OpenRGB Blackwell Detect |

Other AMD rows in the same detector: RX 9060 / 9060 XT GAMING (Navi44, `1002:7590`), RX 9070 GRE / 9070 GAMING OC (Navi48, `1002:7550`), all at `0x75`. The detector matches on `(PCI device, subsystem)` pairs; the transport column names the I²C address constant used.

### GPUs — legacy RGB Fusion 2 protocol (8-byte blocks)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Gigabyte AORUS GeForce RTX 2080 / 2080 Ti / 2080 XTREME (AORUS series) | gpu | 10de:1e87 / 1e07 | I2C 0x50 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte AORUS GeForce RTX 2080 SUPER Waterforce WB | gpu | 10de:1e81 | I2C 0x51 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte AORUS GeForce RTX 2080 SUPER Waterforce | gpu | 10de:1e81 | I2C 0x08 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 3060 Ti GAMING OC / GAMING OC PRO (sub 1458:405a / 405e; GDDR6X variant sub 1458:40cd) | gpu | 10de:2486 / 2489 | I2C 0x62 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 3060 AORUS ELITE (sub 1458:407b) | gpu | 10de:2503 / 2504 / 2487 | I2C 0x70 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 3070 MASTER (sub 1458:4069) | gpu | 10de:2484 / 2488 | I2C 0x66 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte AORUS RTX 3070 Ti MASTER 8G (sub 1458:408e) | gpu | 10de:2482 | I2C 0x70 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte AORUS RTX 3080 / 3080 Ti / 3090 XTREME WATERFORCE (WB) (sub 1458:4037–403a, 4082, 4083) | gpu | 10de:2206 / 2216 / 2208 / 2204 | I2C 0x64 / 0x65 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 3080 Ti / 3090 VISION OC (sub 1458:4087 / 4044) | gpu | 10de:2208 / 2204 | I2C 0x63 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4070 GAMING OC (sub 1458:40c6 / 412b) | gpu | 10de:2786 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4070 Ti GAMING / GAMING OC (sub 1458:40df / 40c6 / 4100) | gpu | 10de:2782 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4070 Ti MASTER / AORUS ELITE (sub 1458:40bb / 40c9) | gpu | 10de:2782 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4070 Ti SUPER GAMING OC / AORUS MASTER / Eagle OC ICE (sub 1458:413c / 4136 / 413e / 414e) | gpu | 10de:2705 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4080 AERO / Eagle / GAMING OC (sub 1458:40c5 / 40be / 40bc) and AORUS 4080 MASTER | gpu | 10de:2704 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4080 SUPER GAMING OC / AERO OC (sub 1458:4140 / 4141) | gpu | 10de:2702 | I2C 0x72 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 4090 AERO / GAMING OC and AORUS 4090 MASTER (sub 1458:40e4 / 40bf / AORUS MASTER id) | gpu | 10de:2684 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte RTX 5080 GAMING OC (sub 1458:4176) / AORUS 5080 MASTER (4178) / MASTER ICE (418c) / RTX 5090 GAMING OC (416f) / AORUS 5090 MASTER (416e) / MASTER ICE (4199) / AORUS 5090 D MASTER (4188) — some units answer the legacy probe instead of 0x75 | gpu | 10de:2c02 / 2b85 / 2b87 | I2C 0x71 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte Radeon RX 6700 XT / 6750 XT GAMING OC (Navi22) | gpu | 1002:73df | I2C 0x62 / 0x63 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte Radeon RX 6800(XT) / 6900 XT GAMING OC (Navi21) | gpu | 1002:73bf | I2C 0x62 / 0x70 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte Radeon RX 7600(XT) GAMING OC (Navi33) | gpu | 1002:7480 | I2C 0x55 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |
| Gigabyte Radeon RX 7700/7800/7900 GAMING OC (Navi32/31) | gpu | 1002:747e / 744c | I2C 0x62 | Fusion2 GPU legacy | OpenRGB Fusion2 GPU Detect |

### GPUs — RGB Fusion (gen 1) protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Gigabyte GTX 1050 / 1060 G1 Gaming / Xtreme (sub 1458:3fff-family) | gpu | 10de:1c81 / 1c03 | I2C 0x47 / 0x48 | Fusion GPU gen 1 | OpenRGB Fusion GPU Detect |
| Gigabyte GTX 1650 / 1660 / 1660(SUPER/Ti) Gaming OC | gpu | 10de:1f82 / 2184 | I2C 0x47 / 0x55 | Fusion GPU gen 1 | OpenRGB Fusion GPU Detect |
| Gigabyte RTX 2060 / 2070 / 2080(Ti/SUPER) GAMING OC / Windforce | gpu | 10de:1f08 / 1f07 / 1e87 / 1e81 / 1e07 | I2C 0x47 | Fusion GPU gen 1 | OpenRGB Fusion GPU Detect |
| Gigabyte RTX 3050 / 3060 / 3060 Ti / 3070 / 3080 / 3080 Ti GAMING/EAGLE/VISION OC (single-side-logo boards) | gpu | 10de:2507 / 2503 / 2504 / 2487 / 2486 / 2489 / 2484 / 2488 / 2482 / 2206 / 2216 / 2208 / 2204 | I2C 0x32 / 0x62 / 0x63 / 0x71 | Fusion GPU gen 1 | OpenRGB Fusion GPU Detect |
| Gigabyte RTX 4060 / 4060 Ti / 4070 Ti SUPER GAMING/AERO/EAGLE OC (legacy-answer units) | gpu | 10de:2882 / 2803 / 2805 / 2705 | I2C 0x55 / 0x71 | Fusion GPU gen 1 | OpenRGB Fusion GPU Detect |

### Motherboards — RGB Fusion 2 USB (ITE controllers)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ITE IT8297 (X570/B450/TRX40/Z390 Aorus boards, e.g. X570 AORUS ELITE, Z390 AORUS MASTER, TRX40 AORUS XTREME) | motherboard | 048d:8297 | HID iface 0, UP `FF89`, usage `CC` | Fusion2 USB | OpenRGB Fusion2 USB Detect |
| ITE IT5702 (B550/Z490/A520-class boards, e.g. Z490 VISION D, B550 AORUS MASTER) | motherboard | 048d:5702 | HID UP `FF89`, usage `CC` | Fusion2 USB | OpenRGB Fusion2 USB Detect |
| ITE IT5711 (Z890/AI TOP-era boards, e.g. AORUS ULTRA Z890i) | motherboard | 048d:5711 | HID UP `FF89`, usage `CC` (also exposes UP `FF89` usage `0010` and a LampArray collection) | Fusion2 USB (4 ARGB headers + 2 onboard zones) | OpenRGB Fusion2 USB Detect; liquidctl issue #759 |
| ITE IT8950 ("IT82950"; H810M/B860M-class boards) | motherboard | 048d:8950 | HID UP `FF89`, usage `CC` | Fusion2 USB | OpenRGB Fusion2 USB Detect |
| Gigabyte GC-USB dongle | led_strip | 0414:a100 | HID UP `FF89`, usage `CC` | Fusion2 USB (GC-USB variant) | OpenRGB Fusion2 USB Detect |

OpenRGB ships a DMI-name matched layout list of ~543 named IT8297/IT8950/IT5702/IT5711 motherboards plus 6 generic fallbacks (549 entries total) — the row above lists the controller chips because the USB VID:PID is the same for dozens of boards; the per-board differences are only zone names/counts.

### Motherboards / DRAM — SMBus families

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Gigabyte RGB Fusion (gen 1) motherboard RGB controller (ITE, X470/B360/Z370-class) | motherboard | — (SMBus) | SMBus addr 0x28 | Fusion SMBus gen 1 | OpenRGB Fusion Detect |
| Gigabyte RGB Fusion 2 motherboard RGB controller (B450/X299/X399/X470-class, DMI whitelist) | motherboard | — (SMBus) | SMBus addr 0x68 | Fusion2 SMBus | OpenRGB Fusion2 SMBus Detect |
| AORUS RGB RAM (6 LEDs per module) | dram | — (SMBus, DDR SPD bus) | SMBus addr 0x67 | Fusion2 DRAM | OpenRGB Fusion2 DRAM Detect |
| Gigabyte Super I/O RGB (IT8xxx SIO, Z690/Z790-era boards) | motherboard | — (port I/O) | SuperIO LDN regs 0xB0–0xC5 | Gigabyte SuperIO RGB | OpenRGB SuperIO Detect |

### AORUS USB peripherals

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Gigabyte AORUS ATC800 cooler | cooler | 1044:7a42 | HID iface 0, UP `FF01`, usage `01`, 9-byte feature reports | Aorus ATC800 | OpenRGB ATC800 Detect |
| Gigabyte AORUS Waterforce X II 360 AIO (Castor3 MCU; LCD not controlled) | cooler | 0414:7a5e | HID, report id `0x99`, OUT 6144 B, IN 255 B | Aorus Castor3 | OpenRGB Castor3 |
| Gigabyte AORUS M2 mouse | mouse | 1044:7a40 | HID iface 3, UP `FF01`, usage `01`, 8-byte feature reports | Aorus mouse | OpenRGB Aorus Mouse Detect |
| Gigabyte AORUS C300 GLASS case | other | 1044:7a30 | HID iface 0, UP `FF01`, usage `01`, 9-byte feature reports | Aorus PC case | OpenRGB PCCase Detect |
| Gigabyte Aorus 17X keyboard | keyboard | 0414:7a3f | HID iface 3, UP `FF01`, usage `01`, 8-byte feature reports | Aorus laptop keyboard | OpenRGB Aorus Laptop Detect |
| Gigabyte Aorus 17X backlight strip | light | 0414:7a42 | HID iface 3, UP `FF01`, usage `01` | Aorus laptop keyboard | OpenRGB Aorus Laptop Detect |
| Gigabyte Aorus 15BKF keyboard / backlight | keyboard | 0414:7a43 / 0414:7a44 | HID iface 3, UP `FF01`, usage `01` | Aorus laptop keyboard | OpenRGB Aorus Laptop Detect |
| Gigabyte Aorus 16X keyboard / backlight | keyboard | 0414:8005 / 0414:8012 | HID iface 3, UP `FF01`, usage `01` | Aorus laptop keyboard | OpenRGB Aorus Laptop Detect |

Note the PID collision `7a42`: on the ATC800 it is interface 0 of the cooler; on the Aorus 17X it is interface 3 of the laptop — match on interface + usage page, not PID alone.

## Protocol families

### 1. RGB Fusion 2 "Blackwell" GPU (RTX 50 / RX 9000) — I²C via NvAPI

Transport: SMBus/I²C behind the GPU. On Windows the bus is reached through `nvapi64.dll` (installed with the display driver into System32; never bundle or search other directories). `nvapi64.dll` exports exactly one symbol, `nvapi_QueryInterface(unsigned int id)`; every function is resolved by id at run time. Relevant ids:

| Function | QueryInterface id |
| --- | --- |
| `NvAPI_Initialize` | `0x0150E828` |
| `NvAPI_Unload` | `0xD22BDD7E` |
| `NvAPI_EnumPhysicalGPUs` | `0xE5AC921F` |
| `NvAPI_GPU_GetPCIIdentifiers` | `0x2DDFB66E` |
| `NvAPI_I2CWriteEx` | `0x283AC65A` |
| `NvAPI_I2CReadEx` | `0x4D7B0709` |

`NvAPI_I2CWriteEx(NV_PHYSICAL_GPU_HANDLE gpu, NV_I2C_INFO_V3 *info, NV_U32 *unknown)` takes the versioned struct. On x64 (natural alignment, no `#pragma pack` in OpenRGB's header; NVIDIA's SDK uses pack 8, same result) it is **64 bytes** and the version word is `NV_STRUCT_VERSION(NV_I2C_INFO_V3, 3)` = `(3 << 16) | 64` = **`0x00030040`**. (An earlier revision of this note said 56 bytes / `0x00030038`; that omitted the padding before the two pointers and at the end. OpenRGB computes the word with `sizeof`, so it sends `0x00030040` on x64.) Offsets are asserted at compile time in `crates/lightsmith-drivers/src/os/nvapi/i2c.rs`.

| Offset | Field | Type | Meaning |
| --- | --- | --- | --- |
| 0 | `version` | u32 | `0x00030040` |
| 4 | `display_mask` | u32 | 0 |
| 8 | `is_ddc_port` | u8 | **0** — the RGB controller is not on the DDC port |
| 9 | `i2c_dev_address` | u8 | target chip address **shifted left by 1** (`addr << 1`) |
| 16 | `i2c_reg_address` | u8* | pointer to the register byte (NULL for raw block writes) |
| 24 | `reg_addr_size` | u32 | 1 with a register, 0 for raw block |
| 32 | `data` | u8* | payload |
| 40 | `size` | u32 | payload length |
| 44 | `i2c_speed` | u32 | `0xFFFF` (use default) |
| 48 | `i2c_speed_khz` | u32 | 0 (`NVAPI_I2C_SPEED_DEFAULT`) |
| 52 | `port_id` | u8 | **1** — GPU port 1 is where RGB controllers hang |
| 56 | `is_port_id_set` | u32 | 1 |

Padding: bytes 10–15, 28–31, 53–55 and 60–63.

A "write block" is therefore: `i2c_reg_address = NULL`, `reg_addr_size = 0`, `data` = the full 64-byte packet whose **first byte is the register/command code**, `size` = 64. Reads (`NvAPI_I2CReadEx`) return up to 64 bytes the same way. On Radeon cards OpenRGB instead uses the AMD GPU i²c bus drivers (kernel i2c on Linux; on Windows it filters non-GPU buses out). No checksum exists anywhere in this protocol; there is no keep-alive; writes to register `0x12` are rate-limited by the firmware to ~9/second (use `0x16` for fast/direct updates).

Detection/handshake at address `0x75`: write 64 bytes `{0x10, 0x01, 0x00…}`, then read 4 bytes. Known answers: RTX 5070 Ti Eagle OC / Gaming OC, RTX 5070 Gaming OC → `01 01 01 00`; RTX 5080 AORUS MASTER → `01 01 01 10`; RX 9070 XT GAMING OC → `01 02 01 00`. Accept if `[0]==0x01 && ([1]==0x01 || [1]==0x02) && [2]==0x01`. (Byte 1 distinguishes NVIDIA `0x01` from AMD `0x02`.)

**Static colour for one zone (mode packet, 64 bytes):**

| Offset | Len | Meaning |
| --- | --- | --- |
| 0 | 1 | register: `0x12` (hardware modes, ≤9 writes/s) or `0x16` (direct/intelligent, fast) |
| 1 | 1 | constant `0x01` |
| 2 | 1 | mode (see below) |
| 3 | 1 | speed: `0x01` slowest, `0x03` normal, `0x06` fastest |
| 4 | 1 | brightness: `0x01`–`0x0A` (breathing forces `0x0A`) |
| 5 | 1 | red |
| 6 | 1 | green |
| 7 | 1 | blue |
| 8 | 1 | `0x00` |
| 9 | 1 | zone index (0–5) |
| 10 | 1 | colour count `SZ` (0–8) |
| 11/12 | 3×SZ | RGB triples. Start at **offset 11** for AORUS MASTER 5080 and AORUS 5090D V2 MASTER ICE layouts, otherwise **offset 12** |

Colour byte order: RGB. Modes (`byte[2]`): `0x00` direct/off, `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` dual flashing, `0x05` colour cycle, `0x06` wave, `0x07` gradient, `0x08` colour shift, `0x09` tricolour, `0x0A` dazzle, `0x0C` claws (AORUS 5080 MASTER only). For direct mode the driver sends `0x16` with mode `0x00`; for "off" it sends `0x12` with mode `0x00`. Every zone update repeats this packet per zone (a Gaming-layout card gets 6 writes even though only 4 zones exist — replicate the vendor behaviour).

**Per-zone mapping by card layout** (hardware zones 0–5):

| Layout | Zones |
| --- | --- |
| Single zone (Eagle/Aero 5060 Ti–5080) | 1 zone: 0 = "Side" |
| Gaming (Gaming OC 5070/5080/5090) | UI: 0 Right fan, 1 Left fan, 2 Center fan, 3 Side; 6 packets written |
| Waterforce (XTREME WATERFORCE) | 0 Waterblock, 1 Backplate, third packet duplicates |
| AORUS Waterforce (XTREME WATERFORCE AORUS) | HW 0 unused; 1 Bottom Logo, 2 Radiator Fans, 3 Top Logo, 4 Side Logo |
| AORUS MASTER 5080 | 3 fans × 8 LEDs (linear zones) + Side Logo + Top Logo; HW zones 4 and 5 both map to the Side/Top logo UI zone |
| AORUS 5090D V2 MASTER ICE | 3 fans (single) + Backplate + Side Logo (5 UI zones, 6 packets) |

**Save to flash**: write 64 bytes `{0x13, 0x01, 0x00…}`. This is the only flash command; Lightsmith must never call it automatically (OpenRGB exposes it as a manual "Save" action).

The owner's card (`1458:4183`) is absent from the table. Its probe answer (expected `01 01 01 00`) and layout can be established with one capture: probe first, then send a Gaming-layout static packet to zones 0–3 and a single-zone packet and compare which lights move. Known 5070 Ti subsystems for reference: `4180` Eagle OC, `417f` Aero OC, `4181` Gaming OC, `4182` Eagle OC ICE (TechPowerUp BIOS collection).

Upstream details the tables above leave implicit (OpenRGB controller and RGBController code): direct-mode packets carry speed `0x00` and brightness `0x0A`; the per-LED triple list (byte 10 = count) is used only when a zone's LEDs differ (only the AORUS MASTER 5080 fans have more than one LED); the AORUS 5090D V2 MASTER ICE layout turns "direct" into static mode `0x01`, so its frames go to the rate-limited register `0x12`; packets per update are 1 (single zone), 6 (Gaming: hardware zones 4 and 5 repeat the side colour), 3 (Waterforce: zone 2 repeats the backplate), 4 (AORUS Waterforce: hardware zones 1–4) and 6 (both AORUS MASTER layouts: zone 5 repeats zone 4). OpenRGB never sends register `0x12` with mode `0x00`; its "off" is a black colour.

#### What Lightsmith does (experimental driver `gigabyte_gpu`, unverified on hardware)

- **Where**: the protocol is `crates/lightsmith-drivers/src/os/gpu_i2c/gigabyte.rs` (portable, written against the shared `I2cBus` trait so an AMD bus can reuse it); the NVAPI transport is `os/nvapi/i2c.rs`; the Windows glue is `os/gigabyte_gpu.rs`. The lighting zones are merged into the NVML GPU device `os:10de:<pid4>:gpu<n>`; no second device is created.
- **Gating**: I2C is touched only when `[drivers]` allows `gigabyte_gpu` (`enable = ["gigabyte_gpu"]` or `experimental = true`, and not in `disable`), `[sensors] nvapi = true`, and the card is claimed (below). Otherwise no NVAPI I2C function is called, not even a read. A claimed Gigabyte card whose driver is switched off gets a status hint naming the driver and the `[drivers]` line that enables it.
- **Which cards**: PCI subsystem vendor `1458` and either a row of the upstream Blackwell table (22 NVIDIA and 10 AMD rows; ids from `pci_ids.h`), or another board of the same generation (PCI device `2b85`, `2b87`, `2b8c`, `2c02`, `2c05`, `2d04`, `2d05`, `2f04`, `7550`, `7590`). `1458:4188` (AORUS 5090 D MASTER, listed only by the legacy detector) is excluded. The subsystem id comes from NVML (`nvmlPciInfo_t.pciSubSystemId`, vendor in the low 16 bits), so the decision needs no NVAPI call.
- **Unknown cards** (such as `1458:4183`) get the layout `all_zones`: one Lightsmith zone "All zones" whose colour is written to hardware zones 0–5 (six packets, as the vendor software writes six zone packets even to four-zone cards). Writing a zone a card lacks is what the vendor tool already does on Gaming cards, so this is the most conservative layout that still lights every zone. Only the modes every layout supports are offered (no wave). The device carries a hint saying so.
- **Config override**: `[gigabyte_gpu.layout]` maps a subsystem id to a layout: `"1458:4183" = "gaming"`. Values: `all_zones`, `single`, `gaming`, `waterforce`, `aorus_waterforce`, `aorus_master_5080`, `aorus_master_5090d_v2_ice`, or `none` (driver off for that card). An entry wins over the table and also claims a card outside the generation list.
- **Precedence**: if `nvapi_illum` is allowed and NVAPI reports at least one controllable illumination zone, those zones are used and `gigabyte_gpu` sends nothing. Otherwise `gigabyte_gpu` is tried.
- **Detection** (read-only): the PCI match above, then one plain 4-byte read at `0x75` on GPU port 1 through the read-only bus view, to see that something acknowledges. No acknowledgement: no lighting zones, a log line, a hint, nothing written.
- **Open**: the handshake: one 64-byte write `10 01 00…` and one 4-byte read. Accepted replies: `01 01 01 xx` and `01 02 01 xx`. Anything else: no lighting zones, a warning log line with the bytes, a hint; nothing further is sent.
- **Frames** (mode "Direct"): one 64-byte packet per hardware zone of the layout, `16 01 00 00 0a R G B 00 <zone> 00 …` (per-LED triples only for the AORUS MASTER 5080 fans). Minimum frame interval 100 ms. Black is "off". The AORUS 5090D V2 MASTER ICE layout writes `12 01 01 00 0a R G B 00 <zone> 00 …` instead, paced (720 ms frame interval).
- **Hardware modes**: Static (`0x01`, brightness 1–10, one colour), Breathing (`0x02`, speed 1–6, brightness forced `0x0A`, one colour), Flashing (`0x03`), Double flashing (`0x04`) (speed, brightness, one colour), Spectrum cycle (`0x05`) and, on multi-zone layouts, Wave (`0x06`) (speed, brightness, no colour). One `0x12` packet per hardware zone; writes to `0x12` are spaced at least 120 ms apart (under 9 per second). Gradient, colour shift, tricolour, dazzle and claws are not offered.
- **Never sent**: save to flash (`13 01 …`), `0x12` with mode `0x00`, any other register. `save_to_flash` is unsupported. Nothing is written at close.
- **Probe**: `cargo run -p lightsmith-drivers --example gigabyte-gpu-probe` lists the GPUs and does one plain 4-byte read at `0x75` on each Gigabyte GPU (no write); `-- --handshake` adds the handshake write and read. It prints every transfer it made.

### 2. RGB Fusion 2 GPU legacy (Turing → early Blackwell) — I²C, 8-byte blocks

Same NvAPI transport as above (AMD buses for Radeon). Addresses are per-model constants (`0x50`, `0x51`, `0x08`, `0x62`, `0x63`, `0x64`, `0x65`, `0x66`, `0x70`, `0x71`, `0x72`, `0x73`, `0x55`, `0x32`). Handshake: write 8 bytes `{0xAB, 0x00…}`, read 4 bytes; accept when `data[0] == 0xAB` and the answer is not an all-`0xAB` echo. Note some cards (RTX 4080 AORUS MASTER) expose **two** writable I²C addresses — the second controls the LCD; some Waterforce cards expose three buses where only one answers `0xAB`.

Mode packet (write-block 8 bytes to register `0x88`): `[0x88, mode, speed, brightness, mystery, zone+1, 0x00, 0x00]`. Modes: `0x01` static, `0x02` breathing, `0x03` colour cycle, `0x04` flashing, `0x05` gradient, `0x06` colour shift, `0x07` wave, `0x08` dual flashing, `0x0B` tricolour. Speeds `0x00`/`0x02`/`0x05`, brightness `0x00`–`0x63`. `mystery` is `0x08` for gradient/tricolour, or the colour count (≤8) for colour shift.

Colour packets (8 bytes each): zones 0/1 (left/middle fans) → `[0xB0, mode, R0,G0,B0, R1,G1,B1]`; zone 2 (right fan) → `[0xB1, mode, R,G,B, 0,0,0]`; zone 3+ (side logo) → `[0x40, R, G, B, zone+1, 0,0,0]`. Colour-shift/tricolour palettes use four consecutive banks at `0xB0 + zone*4 … +3`, each `[bank, mode, RGB×2]`. Byte order RGB. **Save to flash**: `[0xAA, 0x00…]` — manual save only.

### 3. RGB Fusion GPU gen 1 (Pascal/Turing single-logo boards)

Same transport. Registers: colour `0x40` (then `R`,`G`,`B` as three separate single-byte writes; boards at address `0x62` need four extra `0x00` padding bytes), mode `0x88` (`mode`, `speed`, `brightness`), save `0xAA` (+ padding). Modes: `0x01` static, `0x02` breathing, `0x04` flashing, `0x08` dual flashing, `0x10` colour cycle, `0x11` spectrum cycle. Speeds `0x00`/`0x05`/`0x09`, brightness `0x00`–`0x63`. No checksum, no keep-alive.

### 4. RGB Fusion 2 USB (IT8297 / IT5702 / IT5711 / IT8950, GC-USB)

Transport: HID **feature** reports, 64 bytes total, report id `0xCC` in byte 0. The control collection is the vendor-defined top-level collection with **usage page `0xFF89`, usage `0xCC`** (interface 0 on typical boards; IT5711 also exposes a `FF89`/`0x10` collection and a HID LampArray collection — ignore both, and consider sending command `0x48 0x00` at open time to switch LampArray mode off if `support_cmd_flag & 0x02`). Every command is `[0xCC, cmd, a, b, 0x00…]` unless stated. No checksum. No keep-alive is required; sending static/apply once is enough.

Register map (byte 1 of the packet):

| Register | Direction | Meaning |
| --- | --- | --- |
| `0x20`–`0x27` | write | hardware-effect header for zones LED1–LED8 (see effect packet below); writing with `0x00 0x00` args resets the zone |
| `0x90`–`0x92` | write | effect headers for LED9–LED11 (IT5711 only) |
| `0x28` | write | **apply/commit**. Fast form: `0x28 0xFF 0x00` (or `0x28 0xFF 0x07` on IT5711). Full form: 64-byte packet `{0xCC, 0x28, zone_sel0 (u32 LE), zone_sel1 (u32 LE)}` selecting the zones changed since the last apply |
| `0x31` | write | audio "beat" mode, arg `0x01`/`0x00` (send `0x31 0x00` at open) |
| `0x32` | write | built-in-effect disable bitmask (`0x01` = D_LED1 strip, `0x02` = D_LED2, `0x08`/`0x10` = D_LED3/4, `0x20`/`0x40` = onboard 1/2); send after pushing strip colours so the hardware animation stops |
| `0x33` | write | RGB **channel-order calibration** (see below) |
| `0x34` | write | addressable-strip **LED count**: byte2 = `(count1 << 4) | count0`, byte3 = `(count3 << 4) | count2`, byte4 = `(count5 << 4) | count4`; counts are division codes `0=32, 1=64, 2=256, 3=512, 4=1024` LEDs |
| `0x38`–`0x3F` | write+read | **Gen2 strip scan/info**: per slot s (0–3) scan command `0x38 + delta[s]` with `delta = {4,5,0,1}` → `0x3C, 0x3D, 0x38, 0x39`; info command is scan+2 → `0x3E, 0x3F, 0x3A, 0x3B`. After scan sleep ~700 ms, send info, then GET-FEATURE 64 bytes: byte1 = segment count (≤15), bytes 2.. = u16 LE LED count per segment |
| `0x47` | write | **persistent lighting** enable (`0x01`) / disable (`0x00`) — makes the controller resume the last static state after power loss; supported when `support_cmd_flag & 0x01` |
| `0x48` | write | LampArray (HID LampArray) mode enable/disable |
| `0x53` | write | **not present in any open-source driver** (OpenRGB master and v0.8/v0.9/rc2 and liquidctl all lack it). Reported in tasking as an addressable-strip command; treat as vendor-software-only until a capture proves otherwise. The strip data registers the open-source stack uses are `0x58`/`0x59` (+`0x62`–`0x65`), below |
| `0x58` / `0x59` | write | **addressable strip data** for D_LED1 / D_LED2 (arbitrary header register values exist per board in the GPL-2.0-only devices file: `0x58`, `0x59`, `0x62`, `0x63`, `0x64`, `0x65`) |
| `0x60` | write+read | **info read**: send `0xCC 0x60 0x00`, then GET-FEATURE(`0xCC`) → device report (below) |
| `0x61` | write+read | extra calibration read (IT5711 only): strips 2–5 |
| `0x5E` | write | **save calibration/lighting state to flash** — Lightsmith must never send this automatically |

Device info report (GET feature `0xCC` after `0x60`), 64 bytes:

| Offset | Len | Meaning |
| --- | --- | --- |
| 0 | 1 | report id `0xCC` |
| 1 | 1 | product code |
| 2 | 1 | device number (0 = primary; boards with two controllers return 1 for the second) |
| 3 | 1 | strip-detect flag (`0x01` when Gen2 detection hardware is present) |
| 4 | 4 | firmware version u32 LE (bytes = version quadruple; byte 3 = firmware family id) |
| 8 | 1 | ARGB count slots 0/1 (packed nibbles, division codes) |
| 9 | 1 | slots 2/3 |
| 10 | 1 | slots 4/5 |
| 11 | 1 | `support_cmd_flag`: bit0 = persistent lighting/Gen2 capable, bit1 = LampArray capable |
| 12 | 28 | ASCII product string, NUL-padded (e.g. `IT5702-GIGABYTE V1.0.10.0`) |
| 40 | 4 | calibration spare 0 (u32) |
| 44 | 4 | calibration D_LED strip 0 (u32, see encoding below) |
| 48 | 4 | calibration strip 1 |
| 52 | 4 | onboard/mainboard RGB calibration |
| 56 | 4 | chip id |
| 60 | 4 | calibration spare 1 |

**Hardware-effect packet** (for zones LED1–8, register `0x20 + n`): `{0xCC, header, zone_mask0 (u32 LE), zone_mask1 (u32 LE), 0x00, effect_type, max_brightness, min_brightness, color0 (u32 LE), color1 (u32 LE), period0..3 (u16 LE each), param0..3 (u8), padding[30]}`. `zone_mask0 = 1 << n` (all-zones init uses `0xFF`, or `0x07FF` on IT5711, with header `0x20`). Effect types: `0x01` static, `0x02` pulse, `0x03` blinking/flash, `0x04` colour cycle, `0x06` wave, `0x08` random, `0x09`–`0x0C` wave1–4, `0x0F` double-flash. Vendor-matching period formulas are documented in the OpenRGB source (pulse 400–1000 ms step 100, then 1000–1600 step 200; wave period = `2.5(s+1)² + 2.5(s+1) + 25` ms; flash hold = `speed*200 + 700` ms; colour-cycle `300 + speed*100` ms fade). Static colour for a whole zone = effect type `0x01`, `max_brightness` 0–255, `color0` = colour; then apply (`0x28`). Brightness 255 = 100 %.

**Addressable strip data packet** (per-LED direct colours), 64 bytes:

| Offset | Len | Meaning |
| --- | --- | --- |
| 0 | 1 | `0xCC` |
| 1 | 1 | header register: `0x58` (D_LED1) / `0x59` (D_LED2) / `0x62`–`0x65` (D_LED3, D_LED4, onboard 1, onboard 2 — IT5711) |
| 2–3 | 2 | `boffset` u16 LE — absolute byte offset of this chunk in the strip's colour buffer |
| 4 | 1 | `bcount` — bytes in this chunk (≤57, = 19 LEDs) |
| 5 | 57 | up to 19 RGB triples, permuted per the strip's channel-order calibration (below) |
| 62–63 | 2 | padding |

Sequence for per-LED direct: set LED count (`0x34`) once, push all chunks (`0x58`/`0x59`…), send `0x32` with the strip's disable bit to stop built-in effects, then apply (`0x28`). Repeat the whole set per frame for animation; each apply takes effect immediately.

**Channel-order calibration** (`0x33` write, 64 bytes): `{0xCC, 0x33, d_strip_c0 (u32), d_strip_c1 (u32), rgb_cali (u32), c_spare0 (u32), c_spare1 (u32), d_strip_c2 (u32), d_strip_c3 (u32), d_strip_c4 (u32), d_strip_c5 (u32), reserved[25]}`. Each u32 encodes the channel permutation of that output as `byte0 | byte1<<8 | byte2<<16 | byte3<<24` where the three low nibble-values (0,1,2) say at which of the three consecutive byte positions R, G and B land (e.g. GRB = `0x02,0x00,0x01`; RGB = `0x02,0x01,0x00`; BGR = `0x00,0x01,0x02`). Reading is done via the `0x60` info report (strips 0/1 + mainboard) and `0x61` (IT5711 strips 2–5). A calibration write is followed by a controller reset (`0x20..0x27` zero writes + fast apply), 20 ms wait, and **`0x5E` flash save** — this family is the flash-dangerous path; Lightsmith should read-only.

### 5. RGB Fusion 2 SMBus (motherboard)

Transport: motherboard SMBus, 7-bit address `0x68` (detector requires Gigabyte subsystem vendor + DMI board name in the whitelist: B450 AORUS family, X299/X399 DESIGNARE, X470 AORUS GAMING 5/7, B360/Z370 AORUS GAMING, etc.). State lives in 10 "slots" of 16 bytes. A slot write is an SMBus **block write of 32 bytes** (two adjacent slots) to register `0x20 + 2*floor(slot/2)`. Slot layout:

| Offset | Meaning |
| --- | --- |
| 0 | (unused/0) |
| 1 | mode |
| 2 | brightness (`0x0F`–`0x64`) |
| 3 | min brightness |
| 4 | blue |
| 5 | green |
| 6 | red |
| 7 | white |
| 8–9 | timer 1, u16 LE, milliseconds |
| 10–11 | timer 2 |
| 12–13 | timer 3 |
| 14 | option 1 |
| 15 | option 2 |

Modes: `0x01` pulse, `0x02` music, `0x03` colour cycle, `0x04` static, `0x05` flashing, `0x08` transition, `0x09` demo, `0x0A` digital wave, `0x0B` star slide, `0x0C` meteor, `0x0D` shaking, `0x0E` explode, `0x0F` recover, `0x10` double meteor, `0x11` colour stack, `0x12` colour rain. Apply = SMBus **word write** of `0x01FF` to register `0x17`. Static whole-device colour = fill every slot with mode `0x04` + RGB + brightness `0x64`, then apply. Per-slot "direct" is not supported (slots are zones, not LEDs). No checksum; no keep-alive; nothing writes to flash by default (the board stores state only while powered — a shutdown loses it).

### 6. RGB Fusion SMBus (gen 1)

Address `0x28`; probe = SMBus quick write, then read register `0xF2` and require `0xC4`. Two channels behind a bank register `0xF0` (write `0` or `1`). Bank 0: channel mode at `0x03` (CH0) / `0x13` (CH1) — written as `mode + 0x10`; timers `0x06..0x09` / `0x16..0x19` (MSB first). Bank 1: colours CH0 `0x00..0x02` = R,G,B (write reg `0x03 = 0x01` to commit), CH1 `0x08..0x0A` (write reg `0x0B = 0x01` to commit). Init sequence: bank 0, write `0x02 = 0x09`. Modes: `0x00` static, `0x01` breathing, `0x02` flashing; speed tables `{0x01E0, 0x00F0, 0x0078}` and `{0x4000, 0x2000, 0x1000}` for slow/normal/fast. No checksum, no keep-alive, no flash writes.

### 7. RGB Fusion 2 DRAM (AORUS RGB RAM)

Transport: the DDR4/DDR5 SPD SMBus, address `0x67`. Probe: quick write; write `0xE1 = 0x01`; read word `0xED` == `0x3282`; read word `0xEB` == `0x0800`. Control block: SMBus **block write, 32 bytes** to register `0x20`. Field offsets are absolute byte positions within that block:

| Offset | Meaning |
| --- | --- |
| 0 | LED enable mask (`0x3F` = all 6 LEDs; `1 << led` targets one) |
| 9 | mode: `0x01` static, `0x02` pulse, `0x03` flash (direct mode reuses pulse) |
| 10 | brightness |
| 12 | blue |
| 13 | green |
| 14 | red |
| 16, 22, 29, 30 | direct-mode hack constants `1, 2, 1, 1` (set on the first direct packet only) |

Direct-mode hack: the four constants above are written once on the first per-LED packet; afterwards only the **first 15 bytes** need resending (truncated block write), which speeds up animation. Apply: byte write `0x28 = 0x0F`. Colour byte order RGB at fixed bytes. No checksum, no keep-alive, no flash writes (state lost on power-off).

### 8. Gigabyte Super I/O RGB

Transport: raw Super I/O port access (enter extended function mode with `0x87 0x01 0x55 0x55` written to the SIO address register; chip-entry writes register `0x01 = 0x00` and `0x55 = 0x00`; LDN select `0x07 = 0x00`; exit `0x02 = 0x01`). Two RGB channels: colours at `0xB3/0xB4/0xB5` (R/G/B) and `0xC3/0xC4/0xC5`. Mode registers `0xB0..0xB2` and `0xC0..0xC2` take mode-specific triples: static `{0x0F, 0x00, 0x20}` / `{0x0F, 0x00, 0x10}`, rainbow `{0x00, 0x00, 0xA0}` + `{0x7F,…,0x90}`, breathing `{0x8F, 0x00, 0x20}`, flashing `{0x0F, 0x08, 0x20}`. Modes: static, rainbow, breathing, flashing only. No checksum, no flash writes. Windows access needs a kernel driver (PawnIO/inpout-class) — lower priority than the USB/I²C families.

### 9. Aorus ATC800 cooler

Transport: HID feature reports, 9 bytes (`[0x00, cmd, …]`), device `1044:7a42` interface 0, usage page `FF01` usage `01`. Commands: `0xBE` disable temp/RPM LED indicator; `0xC9 mode brightness speed mystery zone` set mode (zone `0x00` = top, `0x01` = fans); `0xBC R G B` single colour; `0xCD R G B` gradient colour; `0xB0..0xB3` palette pairs (`flag, mode, R1,G1,B1, R2,G2,B2`, 8 colours across 4 packets); `0xB6` commit ("OK"). Brightness is sent as `(value+1) * 0x0A`. Modes: `0x00` off, `0x01` custom/static, `0x02` breathing, `0x03` spectrum cycle, `0x04` flashing, `0x05` double flashing, `0x06` gradient, `0x07` colour shift, `0x08` rainbow wave, `0x09` radiate, `0x0A` rainbow loop, `0x0B` tricolour. Speeds `0x00`–`0x05`. Static colour = `0xBE`, `0xC9 01 3C 02 00 00` (top) with brightness `3C`, `0BC colour`, `0xB6`. No checksum, no flash writes (off is a real mode; the temp/RPM indicator feature is the only extra).

### 10. Aorus Waterforce X II 360 AIO ("Castor3")

Transport: HID, report id `0x99`, **OUT reports of 6144 bytes** (1 + 6143 payload), IN reports 255 bytes; device `0414:7a5e`. Lighting wire sequence per apply: `C9 [style] [speed*20] [brightness] [b4] [b5]`; then `CD R G B` (single-colour styles); then palette packets `B0..B3` each `[style, RGB1, RGB2, 0x00]` (two colours per packet, up to 8); then `B6` commit. Styles: `0x01` static, `0x02` pulse, `0x03` cycle, `0x04` flash, `0x05` double flash, `0x06` gradient, `0x07` colour shift, `0x08` wave, `0x0A` rainbow, `0x0B` tricolour, `0x0C` spin, `0x0D` switch. Speed 1–5 (wire = ×20), brightness 1–10 direct on the wire. The LCD is a separate interface not covered here. No checksum documented in OpenRGB.

### 11. Aorus M2 mouse

Transport: HID feature reports, 8 bytes, `1044:7a40` interface 3, UP `FF01` usage `01`. Hardware mode: `[0xCC, mode, brightness, R, G, B, speed, 0x00]`; direct: `[0xCD, 0x00, R, G, B, 0, 0, 0]`. Modes: `0x01` static, `0x02` pulse, `0x03` colour cycle, `0x04` flash, `0x05` double flash (direct = the `0xCD` command). Speed field is inverted (larger = slower; range `0x00` fastest – `0x16` slowest); brightness `0x00`–`0x64`. No checksum, no flash writes seen.

### 12. Aorus C300 Glass case

Transport: HID feature reports, 9 bytes, `1044:7a30` interface 0, UP `FF01` usage `01`. Colour: `[0x00, 0x01, 0xC8, R, G, B, 0x08, 0x01, 0x00]`; mode: `[0x00, 0x01, 0xC9, mode, brightness, speed, 0x01, 0x08, 0x00]`; commit: `[0x00, 0x01, 0xB6, 0… ]`. Modes: `0x01` custom/static, `0x02` breathing, `0x03` spectrum, `0x04` flashing, `0x05` double flashing. "Off" = black colour + custom mode with brightness `max+1`. No checksum.

### 13. Aorus laptop keyboards (17X / 15BKF / 16X)

Transport: HID feature reports, 9 bytes on the wire (`[0x00, 0x08, …]`), interface 3, UP `FF01` usage `01`. **Checksum: `0xFF - sum(bytes 1..7)`** (one's complement of the byte sum).

Direct: `[0x00, 0x08, 0x01, R, G, B, brightness, 0x00, checksum]`.
Hardware mode: `[0x00, 0x08, 0x00, mode, speed(1–9), brightness(0–0x32), colour_index, direction, checksum]`. Colour index palette: `01` red, `02` orange, `03` yellow, `04` green, `05` blue, `06` purple, `07` white (nearest colour picked from RGB). Direction: `01` right, `02` left, `03` up, `04` down.
Per-key custom: mode packet with mode `0x33`, then `[0x00, 0x92, 0…, 0x6D]`, a GET-FEATURE, then `[0x00, 0x12, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0xE5]`, then 8× 64-byte **output** reports each holding 4 bytes per key (`00 R G B`). This is the only family with a checksum.

## Vendor software

Downloaded (from Gigabyte's own download CDN, linked from https://www.gigabyte.com/Motherboard):

| File | Version | Size | Notes |
| --- | --- | --- | --- |
| `RGB_Fusion_B26.0923.1.zip` | RGB Fusion 3.26.0923.1 (B26.0923.1) | 100,266,527 B | outer zip; contains an InstallShield launcher (`Setup Launcher Unicode`, InstallShield 22.0.347, "Internal Build Number 158438") and `RGBFusion/UpdPack_B26.0923.1.exe` |
| `UpdPack_B26.0923.1.exe` (extracted with 7-Zip, NSIS) | — | 100,253,400 B | NSIS wrapper containing `InstUpd.exe` (24 KB) and `setup.exe` (101,053,808 B) |

`setup.exe` is an **InstallShield** bootstrapper ("InstallShield Setup.exe", PE x86 with an appended `ISSetupStream` container). 7-Zip 24.09 lists it as a plain PE and cannot unpack the stream; per the no-execution rule the installer was **not** unpacked further, so no device database, config tables or SDK DLLs were extracted for Gigabyte. What the resources alone show: product name "RGB Fusion", version 3.26.0923.1, company Gigabyte, Flexera InstallShield packaging. There is no published Gigabyte lighting SDK comparable to MSI's Mystic Light SDK; RGB Fusion's user-facing configuration data (profiles like `.cled.dat` referenced by the Castor3 driver) lives inside the install payload that could not be statically extracted. Recommendation: treat Gigabyte RGB Fusion as not inspectable here; rely on the OpenRGB-derived protocol notes above, which are recent (Sept–Oct 2026) and actively maintained.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Blackwell GPU packet layout (registers `0x10`/`0x12`/`0x16`/`0x13`, zone/mode/speed/brightness fields, colour offset 11/12) | high | directly read from the OpenRGB driver released after the RTX 50 launch, with per-model detection table and probe comments |
| Probe answer signature `01 01/02 01 xx` at `0x75` | high | in-code comments list five observed cards; consistent guard condition |
| `1458:4183` not covered by any published detection row; layout unknown | high (absence) / low (model identity) | `pci_ids.h` and both detectors checked; TechPowerUp confirms 4180/4181/4182 for other 5070 Ti models; nothing documents 4183 |
| NvAPI I²C transport facts (port 1, `is_ddc_port=0`, addr<<1, interface ids `0x283AC65A`/`0x4D7B0709`) | high | read from `i2c_smbus_nvapi.cpp` and the bundled NVFC header; matches the NVAPI illumination notes already in `docs/protocols/gpu-lighting.md` |
| `NV_I2C_INFO_V3` is 64 bytes on x64, version `0x00030040` | high | field list from the bundled NVFC header, natural alignment; OpenRGB derives the version with `sizeof`; asserted in Lightsmith's tests. Not checked against a live driver |
| Legacy Fusion2 GPU (8-byte `0x88`/`0xB0`/`0xB1`/`0x40` protocol, `0xAA` save) | high | driver + detector read in full; long-standing driver |
| Gen-1 Fusion GPU (`0x40`/`0x88`/`0xAA` byte writes, `0x62` padding) | high | driver read in full |
| Fusion2 USB register map (`0x20..0x27`, `0x90..0x92`, `0x28`, `0x31`, `0x32`, `0x33`, `0x34`, `0x38..0x3F`, `0x47`, `0x48`, `0x5E`, `0x60`, `0x61`, strips `0x58`/`0x59`/`0x62..0x65`) | high | current OpenRGB master (Sept 2026 rewrite) read in full; corroborated by liquidctl for `0x60`/`0x28`/channels and by the rc2-era source for `0x47`/`0x5E` |
| Existence/meaning of strip command `0x53` | low | absent from OpenRGB (all checked revisions) and liquidctl; may be vendor-software-only or a per-board variant; needs a USB capture |
| Calibration u32 encoding of channel order | high | encode/decode functions read in full, six permutations listed |
| "Save to flash" commands (`0x13` Blackwell GPU, `0xAA` legacy GPU, `0x5E` USB, persistence `0x47`) | high for the byte values, medium for real-world permanence | byte sequences are in code; actual flash behaviour untested (no hardware was touched for this document) |
| Fusion2 SMBus slot layout and `0x17 = 0x01FF` apply | high | driver read in full; board list is DMI-whitelisted |
| Fusion2 DRAM probe (`0xE1`/`0xED==0x3282`/`0xEB==0x0800`) and block layout | high | driver read in full |
| SuperIO register map | medium | header read in full, but the .cpp control flow (chip entry on real hardware) was only skimmed |
| ATC800 / C300 / M2 / laptop / Castor3 packet layouts | high | each driver read in full; small packet counts, easy to re-verify |
| Aorus laptop checksum `0xFF - sum` | high | implemented explicitly in `GigabyteAorusLaptopController.cpp` |
| Waterforce X II report sizes (6144-byte OUT) | medium | header claims come from a reverse-engineering reference quoted in the OpenRGB header; not cross-checked elsewhere |
| RGB Fusion installer contents | low (beyond metadata) | InstallShield stream could not be unpacked statically; only version/resource metadata observed |

## Implementation recommendation

- **Generic data-driven HID "protocol pack" material**: ATC800, Aorus C300 case, Aorus M2 mouse, Aorus laptop keyboard hardware/direct modes (all are small fixed 8/9-byte feature reports with colour bytes at fixed offsets; the laptop one additionally needs the `0xFF - sum` checksum hook). Also the Fusion2 USB effect/apply packets fit a template model (fixed 64-byte feature frame, colour at offsets 15–18 of the effect packet, apply `0x28`), provided the board-layout table (zone names per DMI board) is data, not code.
- **Needs real code**: everything I²C (NvAPI loading, `NV_I2C_INFO_V3` marshalling, probe/retry logic, the 64-byte Blackwell packet builder with its per-layout colour offset and the 6-packets-per-update quirk); the Fusion2 USB strip path (chunking at 19 LEDs/57 bytes, channel-order permutation, `0x32` disable, Gen2 scan with its 700 ms sleeps); the Fusion2 SMBus 32-byte slot writer and DRAM direct-mode truncation hack.
- **Priority order for Lightsmith**: (1) Blackwell GPU over NvAPI — highest value, one code path covers the owner's RTX 5070 Ti and every RTX 50/RX 9000 Gigabyte card (now the experimental `gigabyte_gpu` driver, see §1 "What Lightsmith does"; `1458:4183` defaults to the `all_zones` layout until a capture or the owner's config assigns one); (2) Fusion2 USB (single driver covers hundreds of Gigabyte boards via IT8297/IT5702/IT5711/IT8950); (3) Fusion2 GPU legacy and SMBus families; (4) AORUS USB peripherals via protocol pack; (5) SuperIO — only if a kernel I/O helper exists anyway. Never wire flash-save (`0x13`, `0xAA`, `0x5E`, `0x47` on, calibration `0x33`) into automatic flows.

- **Priority order for Lightsmith**: (1) Blackwell GPU over NvAPI — highest value, one code path covers the owner's RTX 5070 Ti and every RTX 50/RX 9000 Gigabyte card; treat `1458:4183` as "Gaming OC layout" candidate pending capture; (2) Fusion2 USB (single driver covers hundreds of Gigabyte boards via IT8297/IT5702/IT5711/IT8950); (3) Fusion2 GPU legacy and SMBus families; (4) AORUS USB peripherals via protocol pack; (5) SuperIO — only if a kernel I/O helper exists anyway. Never wire flash-save (`0x13`, `0xAA`, `0x5E`, `0x47` on, calibration `0x33`) into automatic flows.

## Corrections found while writing the packs (round 3)

Verified against OpenRGB (`GigabyteRGBFusion2USBController.cpp` / `.h` @ `fbe93df29f3362c0b9b787700989ee6106deb1b6`) and `liquidctl/driver/rgb_fusion2.py` (`@ 292dc561361cfbc0cdee155c26662131fe160989`):

- **Effect packet colour offsets and wire order**: `PktEffect::Effect` (`#pragma pack(push, 1)`) places `color0` at bytes **14–17** (not 15–18 as stated in Implementation recommendation), in **B, G, R, 0x00** wire order (`RGBToBGRColor` stored little-endian, matching `liquidctl`'s `(b, g, r)` at indices 14–16).
- **Per-chip ARGB max LED count**: `GigabyteRGBFusion2USBController.h` caps IT57xx/IT8950 strips at **256 LEDs** (`RGBFUSION2_57XX_LEDS_MAX = 256`), whereas IT8297 (`048d:8297`) and GC-USB (`0414:a100`) allow up to **1024 LEDs** (`RGBFUSION2_DLED_LEDS_MAX = 1024`).
- **Strip direct path works in schema-1 packs**: 19-LED `0x58`/`0x59`/`0x62`/`0x63` direct chunks (with default GRB order and static `0x34` max-class init) and per-zone `0x20..0x27`/`0x90..0x92` + `0x28` static writes both fit `assets/protocols/gigabyte/gigabyte_rgb_fusion2_usb.toml` using the generic fallback layouts; only runtime `0x60`/`0x61` channel-order calibration, DMI board layout selection, and Gen2 strip scanning require engine/code support.
