# EVGA protocol notes

Research notes for Lightsmith (clean-room, written from open-source drivers and public
documents only; nothing here has been tested on hardware, and no EVGA software was
downloaded or run for this file). EVGA (PCI subsystem vendor `3842`, USB vendor id `3842`)
splits into five protocol worlds: (1) **GPU lighting over I²C** in four controller
generations — v1 (Pascal), GP102, v2 (Turing), v3 (Ampere) — plus an ACX 30 controller on
EVGA **motherboards**, all reached through the GPU/motherboard SMBus (on Windows through
NVAPI; see `docs/protocols/gpu-lighting.md` for the NVAPI loading model and
`docs/protocols/gigabyte.md` §1 for the exact `NvAPI_I2CWriteEx`/`NvAPI_I2CReadEx` struct);
(2) **Z15/Z20 keyboards** over USB HID feature reports (report ids `0x04`/`0x06`/`0x07`/`0x08`,
frame header `EA 02`, one's-complement-sum checksum); (3) **X20 and X12 mice** over USB HID
feature reports (65-byte unnumbered reports and a 40-byte report `0x07`); (4) **CLC liquid
coolers** (Asetek 690LC "modern" generation, USB vendor control transfers à la SiLabs
USBXpress, covered by liquidctl); and (5) **PSUs**, for which no public protocol exists —
liquidctl has no EVGA PSU driver and no open-source project documents one, so nothing is
recorded here rather than invented. Best first implementations for Lightsmith: the v2/v3 GPU
register protocols (simple byte writes, biggest detection coverage), then the Z15/Z20
keyboard and X20/X12 mice (clean, data-driven HID packets), then the v1/GP102 GPU variants
and the CLC cooler; the ACX 30 motherboard controller is niche.

## Sources

Open-source files relied on. Every OpenRGB file below was read from a shallow clone of
<https://gitlab.com/CalcProgrammer1/OpenRGB>; the `SPDX-License-Identifier` tag of each file
was read from its header (all of them are `GPL-2.0-or-later`, so porting is allowed under
Lightsmith's licensing rule; no code was copied — facts only).

| Source | Licence / SPDX | Used for |
| --- | --- | --- |
| OpenRGB `Controllers/EVGAPascalGPUController/EVGAGPUv1Controller.h` / `.cpp` | GPL-2.0-or-later | v1 registers, modes, save sequence |
| OpenRGB `Controllers/EVGAPascalGPUController/EVGAPascalGPUControllerDetect.cpp` | GPL-2.0-or-later | v1 detection table, address `0x49` |
| OpenRGB `Controllers/EVGAGP102GPUController/EVGAGP102Controller.h` / `.cpp` | GPL-2.0-or-later | GP102 zones, handshake registers |
| OpenRGB `Controllers/EVGAGP102GPUController/EVGAGP102GPUControllerDetect.cpp` | GPL-2.0-or-later | GP102 zone info table, detection |
| OpenRGB `Controllers/EVGATuringGPUController/EVGAGPUv2Controller.h` / `.cpp` | GPL-2.0-or-later | v2 register map, write-enable, save |
| OpenRGB `Controllers/EVGATuringGPUController/EVGATuringGPUControllerDetect.cpp` | GPL-2.0-or-later | v2 detection table, address `0x49` |
| OpenRGB `Controllers/EVGAAmpereGPUController/EVGAGPUv3Controller.h` / `.cpp` | GPL-2.0-or-later | v3 register map, init packet, per-mode blocks |
| OpenRGB `Controllers/EVGAAmpereGPUController/EVGAAmpereGPUControllerDetect.cpp` | GPL-2.0-or-later | v3 detection table, address `0x2D` |
| OpenRGB `Controllers/EVGASMBusController/EVGAACX30SMBusController.h` / `.cpp` | GPL-2.0-or-later | ACX 30 motherboard registers, lock/unlock |
| OpenRGB `Controllers/EVGASMBusController/EVGASMBusControllerDetect.cpp` | GPL-2.0-or-later | ACX 30 probe at `0x28` |
| OpenRGB `Controllers/EVGAUSBController/EVGAKeyboardController/EVGAKeyboardController.h` / `.cpp` | GPL-2.0-or-later | Z15/Z20 report formats, key map, checksum |
| OpenRGB `Controllers/EVGAUSBController/EVGAKeyboardController/EVGAKeyboardControllerDetect.cpp` | GPL-2.0-or-later | Z15/Z20 PIDs, HID interface/usage |
| OpenRGB `Controllers/EVGAUSBController/EVGAMouseController/EVGAMouseController.h` / `.cpp` | GPL-2.0-or-later | X20 report layout, activate/resend behaviour |
| OpenRGB `Controllers/EVGAUSBController/EVGAMouseController/EVGAMouseControllerDetect.cpp` | GPL-2.0-or-later | X20 wired/wireless PIDs, HID interface/usage |
| OpenRGB `Controllers/EVGAUSBController/EVGAX12Controller/EVGAX12Controller.h` / `.cpp` | GPL-2.0-or-later | X12 report `0x07` layout, verify-on-write |
| OpenRGB `Controllers/EVGAUSBController/EVGAX12Controller/EVGAX12ControllerDetect.cpp` | GPL-2.0-or-later | X12 PID, HID interface/usage |
| OpenRGB `pci_ids/pci_ids.h` | GPL-2.0-or-later | NVIDIA device ids, EVGA subsystem ids (`EVGA_SUB_VEN 0x3842`) |
| liquidctl `liquidctl/driver/asetek.py` | GPL-3.0-or-later | CLC (Asetek 690LC) USB protocol, EVGA CLC matching |
| liquidctl `liquidctl/driver/nvidia.py` | GPL-3.0-or-later | EvgaPascal SMBus driver (cross-check of v1) |
| liquidctl README / `docs/nvidia-guide.md` | GPL-3.0-or-later | supported-device lists (EVGA CLC, EVGA GPUs; no PSU) |
| liquidctl issue #355 (github.com/liquidctl/liquidctl) | n/a (discussion) | EVGA CLC 280 reports USB `2433:b200`, firmware `2.10.0.0`; Flow Control settings persist |

Web (facts only): EVGA product pages for device names (PSU families have monitoring software
but no published USB protocol; no open-source driver exists — liquidctl's supported-device
table confirms). Vendor software downloads were **skipped** for this task (see
`## Vendor software`).

## Device table

VID/PID are 4-digit lowercase hex. GPU rows use the PCI device id plus the PCI
subsystem (`EVGA 3842` + subsystem device id) that the OpenRGB detector matches. All USB
rows share vendor id `3842`.

### GPU lighting (I²C/SMBus on the card)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| GeForce GTX 1070 FTW DT Gaming | gpu | 10de:1b81 (sub 3842:6274) | GPU SMBus @0x49 | EVGA GPU v1 | OpenRGB Pascal detect |
| GeForce GTX 1070 FTW | gpu | 10de:1b81 (sub 3842:6276) | GPU SMBus @0x49 | EVGA GPU v1 | OpenRGB Pascal detect |
| GeForce GTX 1070 FTW Hybrid | gpu | 10de:1b81 (sub 3842:6278) | GPU SMBus @0x49 | EVGA GPU v1 | OpenRGB Pascal detect |
| GeForce GTX 1070 Ti FTW2 | gpu | 10de:1b06 (sub 3842:6775) | GPU SMBus @0x49 | EVGA GPU v1 | OpenRGB Pascal detect |
| GeForce GTX 1080 FTW | gpu | 10de:1b80 (sub 3842:6286) | GPU SMBus @0x49 | EVGA GPU v1 | OpenRGB Pascal detect |
| GeForce GTX 1070 FTW2 Gaming | gpu | 10de:1b81 (sub 3842:6676) | GPU SMBus @0x4A | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 FTW2 Gaming | gpu | 10de:1b80 (sub 3842:6686) | GPU SMBus @0x4A | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 FTW2 11G | gpu | 10de:1b80 (sub 3842:6687) | GPU SMBus @0x4A | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 FTW2 DT | gpu | 10de:1b80 (sub 3842:6684) | GPU SMBus @0x4A | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 Ti SC2 Gaming | gpu | 10de:1b06 (sub 3842:6593) | GPU SMBus @0x4F | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 Ti FTW3 | gpu | 10de:1b06 (sub 3842:6696) | GPU SMBus @0x4F | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 Ti FTW3 Hybrid | gpu | 10de:1b06 (sub 3842:6698) | GPU SMBus @0x4F | EVGA GP102 | OpenRGB GP102 detect |
| GeForce GTX 1080 Ti K\|NGP\|N | gpu | 10de:1b06 (sub 3842:6798) | GPU SMBus @0x2A + 0x4A | EVGA GP102 | OpenRGB GP102 detect |
| GeForce RTX 2070 XC Black | gpu | 10de:1f02 (sub 3842:2071) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 XC Gaming | gpu | 10de:1f07 (sub 3842:2172) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 XC OC | gpu | 10de:1f07 (sub 3842:2173) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 FTW3 Ultra OC | gpu | 10de:1f07 (sub 3842:2277) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 SUPER XC Gaming | gpu | 10de:1e84 (sub 3842:3172) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 SUPER XC Ultra | gpu | 10de:1e84 (sub 3842:3173) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 SUPER XC Ultra+ | gpu | 10de:1e84 (sub 3842:3175) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 SUPER FTW3 Ultra | gpu | 10de:1e84 (sub 3842:3277) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2070 SUPER FTW3 Ultra+ | gpu | 10de:1e84 (sub 3842:3377) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Black | gpu | 10de:1e82 (sub 3842:2081) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 XC Black | gpu | 10de:1e87 (sub 3842:2082) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 XC Gaming | gpu | 10de:1e87 (sub 3842:2182) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 XC Ultra Gaming | gpu | 10de:1e87 (sub 3842:2183) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 XC Hybrid Gaming | gpu | 10de:1e87 (sub 3842:2184) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER XC Gaming | gpu | 10de:1e81 (sub 3842:3182) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER XC Ultra | gpu | 10de:1e81 (sub 3842:3183) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER XC Hybrid Gaming | gpu | 10de:1e81 (sub 3842:3188) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER FTW3 Ultra | gpu | 10de:1e81 (sub 3842:3287) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER FTW3 Hybrid OC | gpu | 10de:1e81 (sub 3842:3288) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 SUPER FTW3 Ultra Hydro Copper | gpu | 10de:1e81 (sub 3842:3289) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti Black | gpu | 10de:1e04 (sub 3842:2281) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti XC Ultra | gpu | 10de:1e07 (sub 3842:2383) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti XC Hybrid Gaming | gpu | 10de:1e07 (sub 3842:2384) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti XC Hydro Copper | gpu | 10de:1e04 (sub 3842:2389) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti FTW3 Ultra | gpu | 10de:1e07 (sub 3842:2487) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 2080 Ti FTW3 Ultra Hydro Copper | gpu | 10de:1e07 (sub 3842:2489) | GPU SMBus @0x49 | EVGA GPU v2 | OpenRGB Turing detect |
| GeForce RTX 3060 Ti FTW3 Gaming | gpu | 10de:2486 (sub 3842:3665) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3060 Ti FTW3 Ultra | gpu | 10de:2486 (sub 3842:3667) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3060 Ti FTW3 Ultra LHR | gpu | 10de:2489 (sub 3842:4667) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3060 Ti FTW3 Ultra Gaming LHR | gpu | 10de:2489 (sub 3842:4567) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 XC3 Black | gpu | 10de:2484 (sub 3842:3751) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 XC3 Gaming | gpu | 10de:2484 (sub 3842:3753) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 XC3 Ultra | gpu | 10de:2484 (sub 3842:3755) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 XC3 Ultra LHR | gpu | 10de:2488 (sub 3842:4755) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 XC3 Ultra Gaming | gpu | 10de:2488 (sub 3842:4455) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 FTW3 Ultra | gpu | 10de:2484 (sub 3842:3767) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 FTW3 Ultra LHR | gpu | 10de:2488 (sub 3842:4767) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 FTW3 Ultra LHR (alt) | gpu | 10de:2488 (sub 3842:4467) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 Ti XC3 Gaming | gpu | 10de:2482 (sub 3842:3783) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 Ti XC3 Ultra | gpu | 10de:2482 (sub 3842:3785) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 Ti XC3 Ultra v2 | gpu | 10de:2482 (sub 3842:3485) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 Ti FTW3 Ultra | gpu | 10de:2482 (sub 3842:3797) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3070 Ti FTW3 Ultra v2 | gpu | 10de:2482 (sub 3842:3497) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Black | gpu | 10de:2206 (sub 3842:3881) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Black LHR | gpu | 10de:2216 (sub 3842:4881) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Gaming | gpu | 10de:2206 (sub 3842:3883) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Gaming LHR | gpu | 10de:2216 (sub 3842:4883) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra | gpu | 10de:2206 (sub 3842:3885) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra LHR | gpu | 10de:2216 (sub 3842:4885) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra Hybrid | gpu | 10de:2206 (sub 3842:3888) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra Hybrid LHR | gpu | 10de:2216 (sub 3842:4888) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra Hydro Copper | gpu | 10de:2206 (sub 3842:3889) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Gaming | gpu | 10de:2206 (sub 3842:3895) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra | gpu | 10de:2206 (sub 3842:3897) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra LHR | gpu | 10de:2216 (sub 3842:4897) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra v2 LHR | gpu | 10de:2216 (sub 3842:4297) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra Hybrid | gpu | 10de:2206 (sub 3842:3898) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra Hybrid LHR | gpu | 10de:2216 (sub 3842:4898) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra Hybrid Gaming LHR | gpu | 10de:220a (sub 3842:4878) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra Hydro Copper | gpu | 10de:2206 (sub 3842:3899) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 XC3 Ultra 12G | gpu | 10de:220a (sub 3842:4865) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra 12GB | gpu | 10de:220a (sub 3842:4877) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 FTW3 Ultra Hydro Copper 12G | gpu | 10de:220a (sub 3842:4879) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti XC3 Gaming | gpu | 10de:2208 (sub 3842:3953) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti XC3 Ultra Gaming | gpu | 10de:2208 (sub 3842:3955) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti XC3 Gaming Hybrid | gpu | 10de:2208 (sub 3842:3958) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti XC3 Gaming Hydro Copper | gpu | 10de:2208 (sub 3842:3959) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti FTW3 Ultra | gpu | 10de:2208 (sub 3842:3967) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti FTW3 Ultra Hybrid | gpu | 10de:2208 (sub 3842:3968) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3080 Ti FTW3 Ultra Hydro Copper | gpu | 10de:2208 (sub 3842:3969) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 XC3 Black | gpu | 10de:2204 (sub 3842:3971) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 XC3 Gaming | gpu | 10de:2204 (sub 3842:3973) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 XC3 Ultra | gpu | 10de:2204 (sub 3842:3975) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 XC3 Ultra Hybrid | gpu | 10de:2204 (sub 3842:3978) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 XC3 Ultra Hydro Copper | gpu | 10de:2204 (sub 3842:3979) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 FTW3 Ultra | gpu | 10de:2204 (sub 3842:3987) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 FTW3 Ultra v2 | gpu | 10de:2204 (sub 3842:3982) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 FTW3 Ultra v3 | gpu | 10de:2204 (sub 3842:3387) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 FTW3 Ultra Hybrid | gpu | 10de:2204 (sub 3842:3988) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 FTW3 Ultra Hydro Copper | gpu | 10de:2204 (sub 3842:3989) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 K\|NGP\|N Hybrid | gpu | 10de:2204 (sub 3842:3998) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 K\|NGP\|N Hydro Copper | gpu | 10de:2204 (sub 3842:3999) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 Ti FTW3 Black | gpu | 10de:2203 (sub 3842:4981) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 Ti FTW3 Gaming | gpu | 10de:2203 (sub 3842:4983) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 Ti FTW3 Ultra Gaming | gpu | 10de:2203 (sub 3842:4985) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |
| GeForce RTX 3090 Ti FTW3 Ultra Hybrid Gaming | gpu | 10de:2203 (sub 3842:4988) | GPU SMBus @0x2D | EVGA GPU v3 | OpenRGB Ampere detect |

### Motherboard

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| EVGA motherboards with ACX 30 RGB controller (subsystem vendor 3842) | motherboard | n/a (PCI subsystem vendor only) | motherboard SMBus @0x28 | EVGA ACX 30 | OpenRGB EVGA SMBus detect |

### Keyboards and mice (USB HID, VID `3842`)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Z15 keyboard (ANSI) | keyboard | 3842:2608 | HID feature reports (iface 1, usage page 0x0008, usage 0x4B) | EVGA Z keyboard | OpenRGB EVGA keyboard detect |
| Z15 keyboard (ISO) | keyboard | 3842:260e | HID feature reports (iface 1, usage page 0x0008, usage 0x4B) | EVGA Z keyboard | OpenRGB EVGA keyboard detect |
| Z20 keyboard (ANSI) | keyboard | 3842:260a | HID feature reports (iface 1, usage page 0x0008, usage 0x4B) | EVGA Z keyboard | OpenRGB EVGA keyboard detect |
| Z20 keyboard (UK) | keyboard | 3842:2610 | HID feature reports (iface 1, usage page 0x0008, usage 0x4B) | EVGA Z keyboard | OpenRGB EVGA keyboard detect |
| X20 gaming mouse (wired) | mouse | 3842:2420 | HID feature reports (iface 2, usage page 0xFFFF, usage 0) | EVGA peripheral mouse | OpenRGB EVGA mouse detect |
| X20 USB wireless receiver | mouse | 3842:2402 | HID feature reports (iface 2, usage page 0xFFFF, usage 0) | EVGA peripheral mouse (wireless) | OpenRGB EVGA mouse detect |
| X12 gaming mouse | mouse | 3842:2422 | HID feature reports (iface 1, usage page 0x0008, usage 0x4B) | EVGA X12 | OpenRGB X12 detect |

### Coolers and PSUs

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| CLC 120 (CL12) / 240 / 280 / 360 liquid cooler | cooler | 2433:b200 | USB (vendor control + bulk, non-HID) | Asetek 690LC (modern) | liquidctl `asetek.py`; issue #355 confirms CLC 280 |

PSUs: no row. EVGA SuperNOVA supplies ship with Windows monitoring software, but no USB RGB
protocol is publicly documented and liquidctl (which supports every other EVGA device above)
has no EVGA PSU driver. Per the brief's "never invent ids" rule, nothing is recorded.

## Protocol families

### 1. EVGA GPU v1 (Pascal) — I²C

Transport: GPU SMBus (I²C). On Windows the bus is reached through `nvapi64.dll`
(`NvAPI_I2CWriteEx`/`NvAPI_I2CReadEx`, GPU port 1, 7-bit address shifted left by 1 in the
NVAPI struct — see `docs/protocols/gpu-lighting.md` and `docs/protocols/gigabyte.md` §1 for
the loading model, function ids and struct layout). OpenRGB only probes the bus attached to
PCI port 1. Device address: `0x49`. No report ids (not HID). No checksum, no CRC, no
keep-alive. Byte writes are `write byte data` (register, value).

Register map:

| Register | Length | Meaning |
| --- | --- | --- |
| `0x09` | 1 | red |
| `0x0A` | 1 | green |
| `0x0B` | 1 | blue |
| `0x0C` | 1 | mode |
| `0x23` | 1 | save trigger (write `0xE5`) — **persists to flash** |

Mode values: `0x00` off, `0x01` custom/static, `0x02` rainbow, `0x05` breathing.

Static colour for the whole device: write mode `0x01` to `0x0C`, then write R, G, B to
`0x09`, `0x0A`, `0x0B`. Per-LED "direct" colours: **not supported** — the controller has one
RGB set (the RGB order is R, G, B). Reads: same registers via read byte data. liquidctl's
`EvgaPascal` driver uses exactly these registers, modes and the `0x23 ← 0xE5` persist.

**Flash-save behaviour:** writing `0xE5` to `0x23` saves the lighting config to the card's
non-volatile memory (liquidctl only does it with `--non-volatile`). Lightsmith must never
write `0x23`.

### 2. EVGA GP102 (GTX 1080 Ti FTW3/K|NGP|N era) — I²C

Transport: GPU SMBus. One card has **multiple** lighting I²C devices; each "zone" is its own
7-bit address with its own handshake constants:

| Zone | Address | Colour registers | resp_ready (`0x0E` after `0xE9`) | resp_clear (`0x0E` after `0xE0`) |
| --- | --- | --- | --- | --- |
| Nameplate | `0x4A` | `0x09`, `0x0A`, `0x0B` | `0x03` | `0x00` |
| Backplate (1080 Ti K\|NGP\|N) | `0x2A` | `0x30`, `0x31`, `0x32` | `0xE9` | `0xE0` |
| Backplate (1080 Ti FTW3) | `0x4F` | `0x30`, `0x31`, `0x32` | `0x03` | `0x00` |

Common registers on every zone: mode `0x0C` (values `0x00` off, `0x01` custom; other LEDSync
modes undocumented), command `0x0E`, validity `0x04`.

Presence check: read `0x04` three times; a zone is valid if the value is `0x1F` or `0x91`.

Set colour sequence (per zone, byte writes):

1. `0x0E ← 0xE5` (begin)
2. `0x0E ← 0xE9` (color command)
3. read `0x0E`; retry until it equals the zone's `resp_ready` value (command acknowledged)
4. write R, G, B to the zone's three colour registers (R, G, B order)
5. `0x0E ← 0xE0` (end)
6. read `0x0E`; it should equal the zone's `resp_clear` value (command completed)

No checksum, no keep-alive. No known flash-save write (a save attempt via `0x21`/`0x22` was
tested by the OpenRGB author and did not work — treat as unknown and avoid).

### 3. EVGA GPU v2 (Turing) — I²C

Transport: GPU SMBus, address `0x49`, port 1 only. Byte writes; no checksum; no keep-alive.

Registers (write-enable required before any of these changes):

| Register | Length | Meaning |
| --- | --- | --- |
| `0x0E` | 1 | command/write-enable register (sequences below) |
| `0x08` | 1 | write `0x01` when disabling writes |
| `0x19` | 1 | rainbow speed (OpenRGB writes `0x11` in rainbow mode) |
| `0x60` | 1 | mode: `0x00` off, `0x01` static, `0x0F` rainbow, `0x22` breathing |
| `0x61` | 1 | OpenRGB writes `0x01` in breathing/pulse |
| `0x62`/`0x63` | 2 | A→B speed, u16 little-endian |
| `0x64`/`0x65` | 2 | B→A speed, u16 little-endian |
| `0x66`/`0x67` | 2 | colour A on-time, u16 little-endian |
| `0x68`/`0x69` | 2 | colour B on-time, u16 little-endian |
| `0x6A`/`0x6B` | 1 | OpenRGB writes `0x00` in breathing/pulse |
| `0x6C`–`0x6F` | 4 | colour A: R, G, B, brightness (R, G, B order; brightness `0x01`–`0x64`, default `0x64`) |
| `0x70`–`0x73` | 4 | colour B: R, G, B, brightness |
| `0x74`/`0x75` | 2 | speed u16 little-endian (written first in OpenRGB's speed block) |
| `0x1F` | 1 | save trigger (write `0xE5`) — **persists to flash** |
| `0x23` | 1 | save trigger (write `0xE5`) — **persists to flash** |

Enable write: `0x0E ← 0xE5`, `0xE9`, `0xF5`, `0xF9` (four consecutive byte writes).
Disable write: `0x08 ← 0x01`, then `0x0E ← 0xF0`, `0x0E ← 0xE0`.

Static colour (whole device): enable write → `0x60 ← 0x01` → write colour A block
`0x6C–0x6F` → disable write. Per-LED direct: not supported (two colour slots A/B, one
brightness; RGB order R, G, B). Breathing/pulse: mode `0x22`, both colour blocks written,
speed = slider × 10 as u16 in `0x62–0x75` (pulse sets B→A/A→B to 0), plus the `0x61`,
`0x6A`, `0x6B` constants. Note: mode `0x0F`/`0x22` on read distinguish rainbow from
breathing (read-back returns `0xFF` right after a save; retry the read).

**Flash-save behaviour:** `0x1F ← 0xE5` and `0x23 ← 0xE5` inside the enable/disable sequence
persist the config. Lightsmith must not send them.

### 4. EVGA GPU v3 (Ampere, RTX 30) — I²C

Transport: GPU SMBus, address `0x2D`, port 1 only. Uses I²C **block** read/write
(`i2c_smbus_read_i2c_block_data` / write), first byte of every write block is a
length/count, `0xFF` fills unused bytes. No checksum, no keep-alive. Requires an unlock
packet before the card answers (it also re-syncs the card after standby, so send it before
every mode change).

Control registers:

| Register | Length | Meaning |
| --- | --- | --- |
| `0xB1` | 6 (block read) | firmware version block; major at byte 4, minor at byte 5 |
| `0xB2` | 5 (block write) | unlock/init: bytes `04 C6 EB EA 15` |
| `0xC0` | 10 (block read/write) | mode block (below) |
| `0xC1` + zone | 5 (block) | static block, per zone |
| `0xC5` + zone | 10 (block) | breathing block (register base = `0xC1 + (mode-1)*4 + zone`) |
| `0xC9` + zone | 4 (block) | rainbow block |
| `0xCD` + zone | 31 (block) | colour-cycle block |
| `0xD1` + zone | 31 (block) | rainbow-wave block |
| `0xD5` + zone | 7 (block) | wave block |
| `0xD9` + zone | 31 (block) | star block |
| `0xDD` + zone | 31 (block) | colour-stack block |
| `0xE5` | 5 (block) | colour-cycle colour count per zone (byte 0 = count-1 marker `0x04`, byte zone+1 = count) |
| `0xE6` | 5 (block) | colour-stack colour count per zone |
| `0xEB` | 5 (block) | colour-stack direction per zone |
| `0x90` | 5 (block write) | save: bytes `04 9E EB 00 90` — **persists to flash** (PX1 sends it on close) |

Mode block (`0xC0`, 10 bytes): `[09, mode_z1, mode_z2, mode_z3, mode_z4, leds_z1, leds_z2,
leds_z3, leds_z4, sync]`. Zone mode values: `0x00` off, `0x01` static, `0x02` breathing,
`0x03` rainbow, `0x04` colour cycle, `0x05` rainbow wave, `0x06` wave, `0x07` star,
`0x08` colour stack. Zone LED counts 1–60 (an ARGB header can be resized with a mode block
whose zone-mode bytes are `0xFF`, byte 8 = new size). `sync` = zone sync flag.

Mode-specific blocks (byte 0 = length-1; brightness `0x00`–`0xFF`, default `0xFF`; speeds
are u16 little-endian; generic speed range 1000–20000, wave 10–355, star 500–10000):

| Block | Layout after the length byte |
| --- | --- |
| static (5) | brightness, R, G, B |
| breathing (10) | brightness, R1, G1, B1, R2, G2, B2, speed LSB, speed MSB (colour 2 all-zero = single colour) |
| rainbow / rainbow wave / star (4) | brightness, speed LSB, speed MSB |
| wave (7) | brightness, R, G, B, speed LSB, speed MSB |
| colour cycle / colour stack (31) | per colour: brightness, R, G, B (4 bytes each, up to 7 colours), then speed LSB/MSB at bytes 29/30 (1-based inside block, i.e. offset 29/30 of the 31-byte array) |

Static colour for a zone: send the unlock packet, set the mode block, then write the 5-byte
static block at `0xC1 + zone`. Per-LED direct: not supported (zones are single-colour; the
four zones are set independently). RGB order R, G, B.

**Flash-save behaviour:** the `0x90` block is an explicit save command (the vendor app sends
it when it closes). Lightsmith must never write `0x90`.

### 5. EVGA ACX 30 motherboard controller — SMBus

Transport: motherboard SMBus, address `0x28`, detected on buses whose PCI subsystem vendor
is `3842`. Presence probe: quick write to `0x28`, then read register `0x01`; the controller
is present if bit 0 is set. Byte writes; no checksum; no keep-alive.

| Register | Meaning |
| --- | --- |
| `0x01` | status/probe (bit 0 set) |
| `0x03` | ptype byte (read as part of version string) |
| `0x04`/`0x05` | firmware version low/high |
| `0x09`/`0x0A`/`0x0B` | red / green / blue |
| `0x0C` | mode: `0x00` off, `0x01` static, `0x02` spectrum cycle, `0x05` breathing |
| `0x0E` | lock register (sequences below) |
| `0x19` | effect speed (`0x00` slowest … `0xFF` fastest, default `0x04`) |
| `0x21`/`0x22` | mode gate bytes (below) |

Unlock: `0x0E ← 0xE5`, `0x0E ← 0xE9`, read `0x0E`. Lock: `0x0E ← 0xE0`, read `0x0E`.
Set mode: for off write `0x21 ← 0xE7`, `0x22 ← 0xCE`; for any other mode write
`0x21 ← 0xE5`, `0x22 ← 0xE7`; then `0x0C ← mode`. Set colour: write `0x09/0x0A/0x0B` (R, G, B
order). No known flash-save register (avoid `0x21`/`0x22` outside the mode gate pattern
above).

### 6. EVGA Z15 / Z20 keyboard — USB HID feature reports

Transport: HID feature reports (interface 1, usage page `0x0008`, usage `0x4B`). Four report
ids with fixed total sizes:

| Report id | Total size (bytes) | Use |
| --- | --- | --- |
| `0x04` | 17 | NFI / profile packets, flash-save |
| `0x06` | 792 | direct per-key colour frame |
| `0x07` | 136 | mode set / colour set / status read-back |
| `0x08` | 1597 | "current mode" status query |

Byte 0 of every report is the report id; byte 1 is `0xEA` ("header"), byte 2 is `0x02`.
Offsets below are indexes into the hidapi buffer (byte 0 = report id).

Common fields (report `0x07`):

| Offset | Length | Meaning |
| --- | --- | --- |
| 3 | 1 | command: `0x0C` mode/colour set (+ mode id), `0x03` sleep timer, `0x12` in report `0x04` = flash save, `0x33`/`0x06` NFI packets in report `0x04` |
| 8 | 1 | "zone" byte: for `SendMode` it carries the mode id; for colour packets `0x80` = all-keys zone (bitmask: `01` numpad, `02` function keys, `04` number keys, `08` arrows, `10` WASD, `80` all) |
| 9 | 1 | direction value |
| 11/12 | 1 | direction bytes for spiral (`11`) / rainbow & trigger (`12`) |
| 24 | 2 | speed, u16 little-endian (slider × 100; × 10 for trigger) — `0x05` fastest … `0x64` slowest, `0x32` normal |
| 26 | 1 | colour count (modes with fixed colour slots overwrite it) |
| 24+ | 4 per colour | brightness, R, G, B (static: entries start at 24; breathing: 5-byte entries `0x0A`, brightness, R, G, B from 26; pulse/spiral/rainbow/trigger: brightness, R, G, B from 27 or 33) |
| 7 | 1 | checksum (below), covering bytes 8 … end of report |

Checksum: `sum = Σ bytes[8..end] mod 256`; byte at offset 7 = `(256 − sum) mod 256` (a
negated 8-bit sum; there is no CRC polynomial).

Direct per-key frame (report `0x06`, 792 bytes): bytes 3 = `0x01`; each key has a 4-byte
slot at `8 + 4·key_index`: brightness (`0xFF` forced by OpenRGB), R, G, B. The key index for
each LED comes from a fixed 132-entry table (standard 108-key TKL layout plus 24 Z20 macro
keys; indices run 0–117 and 160–184 with the media/G/M/R rows interleaved). One report
carries every key. Colour order R, G, B.

Mode ids: `0x00` off, `0x01` static, `0x02` breathing, `0x03` pulse, `0x04` spiral,
`0x05` rainbow wave, `0x06` starry night, `0x07` key-reactive (trigger), `0xFF` direct.
Mode set = report `0x07` with command `0x0C`, mode id at offset 8, direction at 9.
Trigger mode decrements the command byte (`0x0B`) and star mode increments it (`0x0D`) —
quirk of the firmware. Static colour: send "hardware modes init" (report `0x06`, header
only `06 EA 02`), then the mode packet, then the colour packet.

Reading state: report `0x07` (`EA 02 0C 0C+mode …` wait — the query writes command
`0x0C + mode` and then `hid_get_feature_report` returns the same 136-byte buffer with
brightness/colours/speed), and the "current mode" query is report `0x08`
(`08 EA 02 01 FE …`, 1597 bytes; the mode byte sits at index 1289) — OpenRGB sends two
report `0x04` NFI packets first (`04 EA 02 33 00 00 00 01` and `04 EA 02 06 01`).

Keep-alive: none observed for lighting. **Flash-save behaviour:** report `0x04`
`04 EA 02 12` saves the current mode to the keyboard's memory — Lightsmith must never send
it. The keyboard also has an LED sleep timer (`0x07` report, command `0x03`, minutes ×
`0xEA`, up to 300 min in the vendor app; OpenRGB writes 0) — safe, but Lightsmith should
leave it alone.

Z20 differences: 24 extra macro keys and 3 extra lighting zones beyond the Z15's 108 keys;
same report formats.

### 7. EVGA X20 mouse (wired and via USB receiver) — HID feature reports

Transport: HID feature reports on interface 2 (usage page `0xFFFF`, usage `0`); **65-byte**
hidapi buffers (byte 0 = report id `0x00`, i.e. an unnumbered 64-byte feature report).
Offsets below are buffer indexes. No checksum. No keep-alive, but the device sends
status packets that must be consumed (below).

Request layout:

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | report id `0x00` |
| 1 | 1 | `0x00` normally; `0xA1` to "activate" a colour/mode packet |
| 2 | 1 | `0x00` |
| 3 | 1 | connection type: `0x00` wired, `0x02` wireless receiver |
| 4 | 1 | `0x1D` (constant) |
| 5 | 1 | `0x02` |
| 6 | 1 | command: `0x81` set mode, `0x00` set colours, `0x80` read state |
| 7 | 1 | sub-command: `0x01` for set-mode, `0x02` for set-colours/read |
| 8 | 1 | LED index: `0` front, `1` wheel, `2` logo |
| 9 | 1 | mode: `1` static, `2` breathing, `3` rainbow, `4` pulse, `6` trigger |
| 10 | 1 | brightness 0–100 |
| 11 | 1 | speed 0–100 |
| 13 | 1 | effect duration (immediate / on press / on release) — unused by OpenRGB |
| 14 | 1 | colour count (vendor UI max 7) |
| 15 + 3·i | 3 | colour i as R, G, B |

Set static colour for one LED: send the colour packet (bytes 5–7 = `02 00 02`) with
mode/brightness/speed/count/colours, then read the response. Setting a mode for which
colours must activate requires the packet to be sent twice — second copy with byte 1
`0xA1` (OpenRGB calls this "SetLedAndActivate"). Whole device = repeat per LED index.

Responses: the device answers with the same structure; byte 1 `0xA0` = "response not
ready" (retry up to ~100 reads; further writes silently fail until a valid packet
arrives), byte 1 `0xA4` = device asleep. In wireless mode pace writes ≥ 10 ms apart or
packets are silently dropped. State read: request `02 80 02` then read; the response
carries mode/brightness/speed/count/colours at the same offsets.

Non-lighting features: DPI, polling rate and battery are in other interfaces and are **not**
covered by this RGB protocol in OpenRGB — no packet documented here reads them.

### 8. EVGA X12 mouse — HID feature report `0x07`

Transport: HID feature reports, interface 1, usage page `0x0008`, usage `0x4B`; report id
`0x07`, total 40 bytes. No checksum. No keep-alive.

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | report id `0x07` |
| 1 | 1 | header `0xEA` |
| 2 | 1 | direction: `0x01` get, `0x02` set |
| 3 | 1 | command: `0x01` mode, `0x02` static colour |
| 4–7 | 4 | per firmware slot mode (slot 0 head-left, 1 head-right, 2 wheel, 3 logo) |
| 4 + 4·slot | 4 | static: brightness, R, G, B per slot |
| 20–23 | 4 | activation flags, write `0x01` per slot |

Set static colour + activate: write report `0x07` with command `0x02`, brightness/RGB per
slot at `4 + 4·slot`, `0x01` at bytes 20–23; sleep ~5 ms; write the mode report
(command `0x01`, mode `1` = static in every slot). Writes are retried and verified by
reading command `0x02` back and comparing the colour slots (up to 3 write attempts; reads
retry 5× with 5 ms delays). Modes: `0` off, `1` static. Head-right is writable/readable but
has no physical emitter (it drives both side lights via head-left semantics).

### 9. EVGA CLC coolers (Asetek 690LC, modern) — USB

Transport: plain USB (not HID): vendor control transfers (`bmRequestType`
`OUT|vendor|device`, request `0x02` — SiLabs USBXpress-style: value `0x01` flush buffers,
`0x02` clear-to-send, `0x04` not-clear-to-send, `0x08` get part number), writes to endpoint
`0x02`, reads from endpoint `0x82` (32 bytes). Every transaction: flush buffers → write
command → read 32-byte response. EVGA CLC 120 (CL12)/240/280/360 enumerate as `2433:b200`
(release `0x0100`, serial `CCVI_1.0`).

Commands (first byte of the written payload):

| Byte | Payload | Meaning |
| --- | --- | --- |
| `0x10` | 16 bytes | configure lighting/alert: colour1 RGB, colour2 RGB, colour3 RGB (alert colour), alert temp, interval1, interval2, not-blackout, fading, blinking, enable-alert, `0x00`, `0x01` |
| `0x23` | 1 byte | rainbow mode + speed (byte `0x00` = off/normal; `0x01`–`0x06` speed) |
| `0x11` | 13 bytes | fan profile: `0x00`, then 6 temps (°C) and 6 duties (%); unused points padded with (60, 100) |
| `0x12` | 1 byte | fixed fan duty (conflicts with profiles; liquidctl uses a flat profile instead) |
| `0x13` | 1 byte | pump duty as level `0x32`–`0x42` (maps to 50–100 %) |
| `0x14` | 3 bytes `00 00 00` | status read |
| `0x21` | — | **persist settings to flash** |
| `0x22` | — | external temperature (unused) |

Status response (32 bytes): fan rpm at bytes 0–1 (u16 big-endian), pump rpm at bytes 8–9,
liquid temperature `msg[10] + msg[14]/10` °C, firmware `msg[0x17..0x1B]` (four bytes, dotted).

Static colour: write `0x10` with colour1 = target RGB, fading/blinking = 0, then `0x23 0x00`.
Per-LED direct: not supported (single RGB ring around the pump block; colour order R, G, B).
Keep-alive: none. **Flash-save behaviour:** `0x21` persists to the device's non-volatile
memory — Lightsmith must never send it. Note that the vendor app (EVGA Flow Control) does
persist; a device configured by Flow Control keeps its settings across power cycles.

### 10. EVGA PSUs — no public protocol

EVGA supplies (SuperNOVA families) ship with Windows-only monitoring software, but no
public documentation of a USB protocol exists and no open-source project (liquidctl
included) implements one. Nothing to record beyond "skip".

## Vendor software

Per the task instructions, **no vendor installers were downloaded or inspected for this
file** (section B of the brief was skipped; open-source and public documentation only).
For reference, the relevant vendor packages would be: EVGA Flow Control (coolers), EVGA
Unleash RGB (keyboards/mice), Precision X1 (GPUs) — all Windows executables whose device
databases were not examined here, and whose DLLs are therefore unknown to these notes.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| v1 registers/modes/save byte | High | two independent drivers (OpenRGB, liquidctl) agree |
| v2/v3/GP102 register maps and sequences | High | single OpenRGB driver each, but detailed, commented and community-tested |
| v3 unlock packet `04 C6 EB EA 15` | High | OpenRGB copied the observed `NvAPI_I2CWriteEx` trace into a comment |
| v3 save packet meaning | Medium | OpenRGB comment says PX1 sends it on close; the block's semantics are inferred |
| ACX 30 motherboard registers | Medium | single OpenRGB driver, 2024, few users |
| Z15/Z20 report layout, key-index table, checksum | High | detailed OpenRGB implementation with per-mode packets |
| X20 layout, `0xA1` activation, wireless 10 ms pacing | High | OpenRGB implementation documents the failure modes |
| X12 layout and verify-on-write | Medium | recent (2026) OpenRGB driver, single-source |
| CLC protocol (Asetek 690LC) | High | liquidctl driver, long history, issue #355 confirms PID and behaviour |
| EVGA PSUs have no public USB protocol | High | liquidctl supported-device list has no EVGA PSU entry |
| `0x23`/`0x1F`/`0x90`/report `0x04 12` really write flash | Medium | inferred from naming, vendor-app behaviour and comments; not observed on hardware |
| I²C addresses work via NVAPI on Windows | Medium | OpenRGB runs this path on Windows in production, but Lightsmith's NVAPI I²C layer is unproven (see `gpu-lighting.md`) |

## Implementation recommendation

- **Data-driven HID "protocol pack" fits:** Z15/Z20 keyboard (fixed 17/136/792-byte
  templates, colour bytes at computable offsets, fixed key-index table, the negated-sum
  checksum), X12 mouse (40-byte templates), X20 mouse (65-byte templates with the
  two-packet activate quirk and the wireless pacing rule). All are feature reports with
  static layouts — a template engine plus one checksum function covers them.
- **Small real-code drivers:** the five I²C GPU families. Each is a register table plus a
  short sequence (v1/GP102/v2 are byte writes; v3 needs block writes, an unlock packet and
  per-mode block builders). Detection is a data table of (pci device, pci subsystem device,
  address, family). The NVAPI I²C transport itself (per `gpu-lighting.md` /
  `gigabyte.md` §1) is the shared real-code part.
- **Real code, dedicated driver:** the CLC cooler (USB control transfers + transaction
  framing, not HID) — do not force it into the HID pack.
- **Never implement:** every flash-save path found above (`0x23` v1, `0x1F`/`0x23` v2,
  `0x90` v3, report `0x04` command `0x12` keyboard, Asetek `0x21`), and the keyboard sleep
  timer.
