# Corsair protocol notes

Corsair (USB vendor id `1B1C`) covers six quite different protocol worlds: (1) the legacy "ckb-style" peripheral protocol over HID interface 1 / usage page `FFC2` used by the K55/K65/K68/K70/K95/Strafe keyboards, most wired mice, the MM800 mousepad and the ST100 headset stand; (2) the newer "Bragi" V2 peripheral protocol (65- or 1025-byte framed vendor reports, transaction/block-write model) used by K55 RGB PRO, K57, K60/K65/K70/K100 keyboards, most Slipstream-era mice and the MM700 mousepad; (3) the Lighting Node / Commander Pro family (Commander PRO, Lighting Node PRO/Core, LS100, LT100, 1000D), a simple 65-byte command/response HID protocol with per-channel direct colour planes and a mandatory periodic commit keep-alive; (4) the Commander Core / Commander ST / Commander Core XT family (bundled with Elite Capellix AIOs), an endpoint-based command protocol over a `FF42` HID interface; (5) the iCUE LINK System Hub, a 512-byte frame protocol with colour and control endpoints; and (6) Hydro coolers in three generations (legacy "Coolit" bulk-USB, Platinum/Pro XT/Elite with a CRC-8 PEC on every 65-byte report, and iCUE LINK pumps). Vengeance/Dominator RGB DRAM is a completely separate SMBus/I²C protocol. The official iCUE SDK (CUESDK DLL) is not a hardware protocol at all: it is an IPC client that requires a running iCUE. Best first implementations for Lightsmith: Lighting Node/Commander Pro (simple, well documented), Hydro Platinum/Pro XT/Elite (CRC-8 fully known), Vengeance/Dominator DRAM (if an SMBus backend exists), then Bragi V2 peripherals and Commander Core; legacy peripherals are worth doing via a data-driven pack; iCUE SDK is an optional bridge, never a primary path.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`); every file listed below was checked for its SPDX tag in the first 15 lines — **all of them are `GPL-2.0-or-later`**, so Lightsmith may port from them:

- `Controllers/CorsairPeripheralController/CorsairPeripheralController.cpp` / `.h` / `CorsairPeripheralControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later`
- `Controllers/CorsairPeripheralController/CorsairK55RGBPROXTController.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2Controller.cpp` / `.h` / `CorsairPeripheralV2ControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2Devices.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2SoftwareController.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2HardwareController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CorsairLightingNodeController/CorsairLightingNodeController.cpp` / `.h` / `CorsairLightingNodeControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairCommanderCoreController/CorsairCommanderCoreController.cpp` / `.h` / `CorsairCommanderCoreControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairICueLinkController/CorsairICueLinkController.cpp` / `CorsairICueLinkProtocol.h` / `.cpp` / `CorsairICueLinkControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairHydroPlatinumController/CorsairHydroPlatinumController.cpp` / `.h` / `CorsairHydroPlatinumControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairHydro2Controller/CorsairHydro2Controller.cpp` / `CorsairHydro2ControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairHydroController/CorsairHydroController.cpp` / `CorsairHydroControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairDRAMController/CorsairDRAMController.cpp` / `.h` / `CorsairDRAMDevices.cpp` / `.h` / `CorsairDRAMControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairVengeanceController/CorsairVengeanceController.cpp` / `.h` — `GPL-2.0-or-later`
- `Controllers/CorsairVoidController/CorsairVoidController.cpp` / `.h` / `CorsairVoidControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/CorsairController/CorsairDeviceGuard.cpp` (system-wide Corsair HID mutex idea) — `GPL-2.0-or-later`
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

liquidctl — GPL-3.0-or-later project; protocol documents under `docs/developer/protocol/` (read-only clone at `D:\LightsmithRE\_src\liquidctl`):

- `docs/developer/protocol/lighting_node_rgb.md` — Commander Pro / Lighting Node Pro command tables
- `docs/developer/protocol/commander_core.md` — Commander Core / Core XT / ST command tables
- `docs/developer/protocol/vengeance_rgb.md` — SMBus device addresses and RGB register map
- `docs/developer/protocol/coolit.md` — H110i GT "Coolit" bulk protocol (neighbouring family)
- Upstream: https://github.com/liquidctl/liquidctl

HeadsetControl — GPL-3.0 (read-only clone at `D:\LightsmithRE\_src\HeadsetControl`):

- `lib/devices/corsair_device.hpp` (common sidetone/battery/lights packets), `corsair_virtuoso_xt.hpp` (Bragi property protocol on headsets), `corsair_void_v2w.hpp` (VOID/Virtuoso MAX/HS80 MAX wireless receivers), `corsair_void_rich.hpp` (older Void PIDs)
- Upstream: https://github.com/ckb-next ... (HeadsetControl upstream: https://github.com/Codextream/HeadsetControl)

ckb-next is referenced by the OpenRGB PID list comments (PIDs "taken from ckb-next"): https://github.com/ckb-next/ckb-next

Corsair official — iCUE SDK:

- Documentation site: https://corsairofficial.github.io/cue-sdk (protocol version 18)
- Repository / releases: https://github.com/CorsairOfficial/cue-sdk — release `v4.0.84`, asset `iCUESDK_4.0.84.zip` (347,521 bytes)
- Header `src/include/iCUESDK.h` (fetched from the v4.0.84 tag) and `include/iCUESDK/iCUESDK.h` in the release zip
- SDK EULA ("iCUE SDK - Overview and Reference.pdf", 38 pages): proprietary, royalty-free non-exclusive *use* licence, no reverse engineering; no express redistribution clause was found (the package has a `redist/` folder and the official Python/Node wrappers ship the DLL under MIT wrapper licences)
- cue-sdk-python: https://github.com/CorsairOfficial/cue-sdk-python (MIT) — ships the DLLs on PyPI
- cue-sdk-rust wrapper: https://github.com/scottroemeschke/cue-sdk-rust (MIT) — documents that iCUE must be running

Other:

- Elgato-adjacent Corsair facts cross-checked against public captures in `adamesch/elgato-key-light-api` are not used here; all Corsair facts come from the sources above.
- OpenRGB wiki (general background): https://gitlab.com/CalcProgrammer1/OpenRGB/-/wikis

## Device table

Kind values follow the Lightsmith device-kind table. VID/PID are from the OpenRGB detectors quoted above (keyboard/mouse legacy PIDs originate from ckb-next). DRAM rows use the SMBus PID reported by the module's device-information buffer (transport SMBus, VID `1b1c`).

### Keyboards — legacy peripheral protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair K55 RGB | keyboard | 1b1c:1b3d | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K65 RGB | keyboard | 1b1c:1b17 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K65 LUX RGB | keyboard | 1b1c:1b37 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K65 RGB RAPIDFIRE | keyboard | 1b1c:1b39 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K68 RGB | keyboard | 1b1c:1b4f | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB | keyboard | 1b1c:1b13 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 LUX RGB | keyboard | 1b1c:1b33 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB RAPIDFIRE | keyboard | 1b1c:1b38 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB MK.2 | keyboard | 1b1c:1b49 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB MK.2 SE | keyboard | 1b1c:1b6b | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB MK.2 LP | keyboard | 1b1c:1b55 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K70 RGB PRO Optomechanical | keyboard | 1b1c:1bc6 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K95 RGB | keyboard | 1b1c:1b11 | HID iface 1, UP `FFC2` | Legacy peripheral (K95 map) | OpenRGB Detect |
| Corsair K95 RGB Platinum | keyboard | 1b1c:1b2d | HID iface 1, UP `FFC2` | Legacy peripheral (K95 Plat map) | OpenRGB Detect |
| Corsair K95 RGB Platinum XT | keyboard | 1b1c:1b89 | HID iface 0, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Strafe MK.2 | keyboard | 1b1c:1b48 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair K55 RGB PRO XT | keyboard | 1b1c:1ba1 | HID iface 1, UP `FF42` | K55 PRO XT (V2-adjacent) | OpenRGB Detect |

### Keyboards — Bragi V2 protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair K55 RGB PRO | keyboard | 1b1c:1ba4 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K57 RGB Wireless (wired) | keyboard | 1b1c:1b6e | HID, 65-byte frames | Bragi V2 (wired cmd `0x80`) | OpenRGB V2 |
| Corsair K60 RGB Pro | keyboard | 1b1c:1ba0 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K60 RGB Pro SE | keyboard | 1b1c:1b8d | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K60 RGB Pro Low Profile | keyboard | 1b1c:1bad | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K60 RGB Pro TKL (black) | keyboard | 1b1c:1bc7 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K60 RGB Pro TKL (white) | keyboard | 1b1c:1bed | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K65 RGB Mini | keyboard | 1b1c:1baf | HID, 1025-byte frames | Bragi V2 (ctrl reg `0x6E`) | OpenRGB V2 |
| Corsair K70 Core RGB | keyboard | 1b1c:1bfd | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 Core RGB TKL | keyboard | 1b1c:2b01 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 Pro Mini Wireless (black) | keyboard | 1b1c:1bb6 | HID, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 Pro Mini Wireless (white) | keyboard | 1b1c:1bd3 | HID, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 RGB PRO | keyboard | 1b1c:1bc4 | HID, 129-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 RGB PRO (rev, "V2") | keyboard | 1b1c:1bb3 | HID, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 PRO OPX (white) | keyboard | 1b1c:1bd4 | HID, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 RGB TKL | keyboard | 1b1c:1b73 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K70 RGB TKL Champion Series | keyboard | 1b1c:1bb9 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K100 RGB Optical (v1) | keyboard | 1b1c:1b7c | HID, 1025-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K100 RGB Optical (v2) | keyboard | 1b1c:1bc5 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair K100 RGB MX Speed (Red) | keyboard | 1b1c:1b7d | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |

### Mice — legacy peripheral protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair Glaive RGB | mouse | 1b1c:1b34 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Glaive RGB PRO | mouse | 1b1c:1b74 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Harpoon RGB | mouse | 1b1c:1b3c | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Harpoon RGB PRO | mouse | 1b1c:1b75 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Ironclaw RGB | mouse | 1b1c:1b5d | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair M65 | mouse | 1b1c:1b12 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair M65 PRO | mouse | 1b1c:1b2e | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair M65 RGB Elite | mouse | 1b1c:1b5a | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Nightsword RGB | mouse | 1b1c:1b5c | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Scimitar RGB | mouse | 1b1c:1b1e | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Scimitar PRO RGB | mouse | 1b1c:1b3e | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Scimitar Elite RGB | mouse | 1b1c:1b8b | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Sabre RGB | mouse | 1b1c:1b2f | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |
| Corsair Sabre RGB Optical | mouse | 1b1c:1b32 | HID iface 1, UP `FFC2` | Legacy peripheral | OpenRGB Detect |

### Mice — Bragi V2 protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair Dark Core RGB / SE | mouse | 1b1c:1b4b | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Dark Core RGB Pro / SE | mouse | 1b1c:1b7e | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Harpoon RGB Wireless | mouse | 1b1c:1b5e | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Ironclaw RGB Wireless | mouse | 1b1c:1b4c | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Ironclaw RGB Wireless SE | mouse | 1b1c:2b32 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Katar Pro | mouse | 1b1c:1b93 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Katar Pro XT | mouse | 1b1c:1bac | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair Katar Pro Wireless | mouse | 1b1c:1bba | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair M55 RGB Pro | mouse | 1b1c:1b70 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair M65 RGB Ultra (wired) | mouse | 1b1c:1b9e | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair M65 RGB Ultra Wireless | mouse | 1b1c:1bb5 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair M75 (wired) | mouse | 1b1c:1bf0 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair M75 Wireless | mouse | 1b1c:1bf1 | HID via Slipstream, 65-byte frames | Bragi V2 (wireless cmd) | OpenRGB V2 |
| Corsair Scimitar Elite RGB (V2 rev.) | mouse | 1b1c:1be3 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair SLIPSTREAM receiver (a) | other | 1b1c:1ba6 | HID, 65-byte frames | Bragi V2 (wireless cmd `0x09`) | OpenRGB V2 |
| Corsair SLIPSTREAM receiver (b) | other | 1b1c:1b65 | HID, 65-byte frames | Bragi V2 (wireless cmd) | OpenRGB V2 |
| Corsair SLIPSTREAM receiver (c) | other | 1b1c:1b66 | HID, 65-byte frames | Bragi V2 (wireless cmd) | OpenRGB V2 |
| Corsair SLIPSTREAM M75 receiver | other | 1b1c:1bdc | HID, 65-byte frames | Bragi V2 (wireless cmd) | OpenRGB V2 |
| Corsair SLIPSTREAM Ironclaw SE receiver | other | 1b1c:2b00 | HID, 65-byte frames | Bragi V2 (wireless cmd) | OpenRGB V2 |

### Mousepads and headset stands

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair MM800 RGB Polaris | mousepad | 1b1c:1b3b | HID UP `FFC2` | Legacy peripheral (mousemat) | OpenRGB Detect |
| Corsair MM700 | mousepad | 1b1c:1b9b | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair MM700 3XL | mousepad | 1b1c:1bc9 | HID, 65-byte frames | Bragi V2 | OpenRGB V2 |
| Corsair ST100 RGB headset stand | other | 1b1c:0a34 | HID UP `FFC2` | Legacy peripheral (mousemat variant) | OpenRGB Detect |

### Headsets

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair VOID Pro Wireless | headset | 1b1c:0a14 | HID UP `FFC5` usage 1 | Void lighting (`0xC8`/`0xCB`) | OpenRGB Void |
| Corsair VOID Pro Wireless (v2 fw) | headset | 1b1c:0a1a | HID UP `FFC5` usage 1 | Void lighting | OpenRGB Void |
| Corsair VOID Pro USB | headset | 1b1c:0a17 | HID UP `FFC5` usage 1 | Void lighting | OpenRGB Void |
| Corsair VOID Pro USB (v2 fw) | headset | 1b1c:0a1d | HID UP `FFC5` usage 1 | Void lighting | OpenRGB Void |
| Corsair Virtuoso SE (wired) | headset | 1b1c:0a3d | HID UP `FF42` report `0x02` | Bragi headset properties | HeadsetControl |
| Corsair Virtuoso SE (receiver) | headset | 1b1c:0a3e | HID UP `FF42` report `0x02`, iface 3/4 | Bragi headset properties | HeadsetControl |
| Corsair Virtuoso XT (wired) | headset | 1b1c:0a62 | HID UP `FF42` report `0x02` | Bragi headset properties | HeadsetControl |
| Corsair Virtuoso XT (receiver) | headset | 1b1c:0a64 | HID UP `FF42` report `0x02` | Bragi headset properties | HeadsetControl |
| Corsair VOID Wireless V2 (receiver) | headset | 1b1c:2a08 | HID iface 4, unnumbered reports | Bragi headset properties | HeadsetControl |
| Corsair Virtuoso MAX Wireless (receiver) | headset | 1b1c:2a02 | HID iface 4 | Bragi headset properties | HeadsetControl |
| Corsair HS80 MAX Wireless (receiver) | headset | 1b1c:0a97 | HID iface 4 | Bragi headset properties | HeadsetControl |

### Fan hubs, lighting controllers, cases

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair Commander PRO | fan_hub | 1b1c:0c10 | HID UP `FFC2` (fan/LED cmd set) | Lighting Node | OpenRGB Detect + liquidctl |
| Corsair Lighting Node PRO | fan_hub | 1b1c:0c0b | HID UP `FFC2` | Lighting Node | OpenRGB Detect + liquidctl |
| Corsair Lighting Node CORE | fan_hub | 1b1c:0c1a | HID UP `FFC2` (1 channel) | Lighting Node | OpenRGB Detect |
| Corsair LS100 Ambient Lighting Kit | led_strip | 1b1c:0c1e | HID UP `FFC2` | Lighting Node | OpenRGB Detect |
| Corsair LT100 Smart Lighting Tower | led_strip | 1b1c:0c23 | HID UP `FFC2` (2 channels) | Lighting Node | OpenRGB Detect |
| Corsair Obsidian 1000D case hub | fan_hub | 1b1c:1d00 | HID UP `FFC2` (2 channels) | Lighting Node | OpenRGB Detect |
| Corsair SPEC-OMEGA RGB case hub | fan_hub | 1b1c:1d04 | HID UP `FFC2` (2 channels) | Lighting Node | OpenRGB Detect |
| Corsair Commander Core | fan_hub | 1b1c:0c1c | HID iface 0, UP `FF42` usage 1 | Commander Core | OpenRGB + liquidctl |
| Corsair Commander Core (rev) | fan_hub | 1b1c:0c1d | HID iface 0, UP `FF42` | Commander Core | OpenRGB Detect |
| Corsair Commander Core (rev) | fan_hub | 1b1c:0c3c | HID iface 0, UP `FF42` | Commander Core | OpenRGB Detect |
| Corsair Commander Core (rev) | fan_hub | 1b1c:0c3d | HID iface 0, UP `FF42` | Commander Core | OpenRGB Detect |
| Corsair Commander Core (rev) | fan_hub | 1b1c:0c3e | HID iface 0, UP `FF42` | Commander Core | OpenRGB Detect |
| Corsair Commander ST (Core rev.) | fan_hub | 1b1c:0c32 | HID iface 0, UP `FF42`, 65-byte frames | Commander Core (v3 packet) | OpenRGB + liquidctl |
| Corsair Commander Core XT | fan_hub | 1b1c:0c2a | HID iface 0, UP `FF42`, 385-byte frames | Commander Core XT | OpenRGB + liquidctl |
| Corsair iCUE LINK System Hub | fan_hub | 1b1c:0c3f | HID iface 0, UP `FF42`, 512/513-byte frames | iCUE LINK | OpenRGB Detect |

### Coolers

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Corsair H100i v2 | cooler | 1b1c:0c09 | USB bulk EP `0x02`/`0x82` | Hydro legacy (v2) | OpenRGB Hydro2 |
| Corsair H100i PRO RGB | cooler | 1b1c:0c15 | USB bulk EP `0x01`/`0x81` | Hydro legacy (Coolit-era) | OpenRGB Hydro |
| Corsair H115i PRO RGB | cooler | 1b1c:0c13 | USB bulk EP `0x01`/`0x81` | Hydro legacy | OpenRGB Hydro |
| Corsair H150i PRO RGB | cooler | 1b1c:0c12 | USB bulk EP `0x01`/`0x81` | Hydro legacy | OpenRGB Hydro |
| Corsair H100i Platinum | cooler | 1b1c:0c18 | HID, 65-byte reports | Hydro Platinum (CRC-8) | OpenRGB Detect |
| Corsair H100i Platinum SE | cooler | 1b1c:0c19 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H115i Platinum | cooler | 1b1c:0c17 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H60i Pro XT | cooler | 1b1c:0c29 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H100i Pro XT | cooler | 1b1c:0c20 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H100i Pro XT v2 | cooler | 1b1c:0c2d | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H115i Pro XT | cooler | 1b1c:0c21 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H150i Pro XT | cooler | 1b1c:0c22 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H100i Elite RGB | cooler | 1b1c:0c35 | HID, 65-byte reports | Hydro Platinum (no RGB fans) | OpenRGB Detect |
| Corsair H115i Elite RGB | cooler | 1b1c:0c36 | HID, 65-byte reports | Hydro Platinum (no RGB fans) | OpenRGB Detect |
| Corsair H150i Elite RGB | cooler | 1b1c:0c37 | HID, 65-byte reports | Hydro Platinum (no RGB fans) | OpenRGB Detect |
| Corsair H100i Elite RGB (white) | cooler | 1b1c:0c40 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| Corsair H150i Elite RGB (white) | cooler | 1b1c:0c41 | HID, 65-byte reports | Hydro Platinum | OpenRGB Detect |
| iCUE LINK H100i/H115i/H150i/H170i RGB, TITAN 240–420, XD5/XD6 ELITE, XC7 ELITE, XG3/XG7, QX/RX/LX fans (types `0x01`–`0x19`, see family table) | cooler / fan_hub / led_strip | 1b1c:0c3f (via hub) | HID 512-byte frames | iCUE LINK | OpenRGB iCueLink |

### DRAM (SMBus; PID = the module's reported product id)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Vengeance RGB (original, DDR4) | dram | 1b1c:(n/a) | SMBus `0x18..0x1F`+slot | Vengeance RGB (regs `0xA4..0xB2`) | OpenRGB Vengeance |
| Vengeance RGB Pro DDR4 | dram | 1b1c:0100 / 0101 | SMBus `0x58..0x5F` / `0x18..0x1F` | Corsair DRAM | OpenRGB DRAM |
| Dominator Platinum RGB DDR4 | dram | 1b1c:0200 / 0201 | SMBus | Corsair DRAM (reversed LED order, 12 LEDs) | OpenRGB DRAM |
| Vengeance RGB Pro SL DDR4 | dram | 1b1c:0300 / 0301 | SMBus | Corsair DRAM | OpenRGB DRAM |
| Vengeance RGB RS DDR4 | dram | 1b1c:0400 / 0401 | SMBus | Corsair DRAM (6 LEDs) | OpenRGB DRAM |
| Dominator Platinum RGB DDR5 | dram | 1b1c:0600 / 0601 | SMBus | Corsair DRAM | OpenRGB DRAM |
| Vengeance RGB DDR5 | dram | 1b1c:0700 / 0701 / 0900 / 0901 / 0910 / 0911 | SMBus | Corsair DRAM | OpenRGB DRAM |
| Dominator Titanium RGB DDR5 | dram | 1b1c:0800 / 0801 / 0810 / 0811 | SMBus | Corsair DRAM | OpenRGB DRAM |
| Vengeance Shugo Series DDR5 | dram | 1b1c:0a00 / 0a01 / 0a10 / 0a11 | SMBus | Corsair DRAM | OpenRGB DRAM |
| Vengeance RGB RS DDR5 | dram | 1b1c:0b00 / 0b01 | SMBus | Corsair DRAM | OpenRGB DRAM |

## Protocol families

### 1. Legacy peripheral protocol (K55/K65/K68/K70/K95/Strafe, wired mice, MM800, ST100)

- **Transport:** HID output reports on interface **1**, vendor usage page **`0xFFC2`**. All packets are 65 bytes; byte 0 is the report id (always `0x00`).
- **Command bytes:** `[1]` = command: `0x07` WRITE, `0x0E` READ, `0x7F` STREAM. `[2]` = property. Data from `[5]` on.
- **Property ids:** `0x01` firmware info (READ), `0x02` reset, `0x04` "special function", `0x05` lighting control, `0x13` hardware profile, `0x22` submit mouse/mousemat colours, `0x25` submit keyboard 3-zone colours, `0x27` submit keyboard colours (9-bit packed), `0x28` submit keyboard colours (24-bit).
- **Device discovery:** READ firmware info; reply byte `[0x14]` tells the type: `0xC0` keyboard, `0xC1` mouse, `0xC2` mousepad/headset stand; `[0x0E..0x0F]` = big-endian PID; `[0x17]` = physical layout (`0x00` ANSI, `0x01` ISO, `0x02` ABNT, `0x03` JIS, `0x04` Dubeolsik). On cold boot some keyboards (K70 MK.2) answer zeros for a few seconds — retry up to ~10 times with 1 s reads.

**(a) Static colour (whole keyboard):** the K55 has only 3 zones. WRITE property `0x25`: `[3]=0x00`, `[4]=0x00`, then three RGB triplets at `[5..7]` (left), `[8..10]` (centre), `[11..13]` (right), RGB byte order.

**(b) Per-key "direct" colours (full-size keyboards):**
1. Optional init for K55/K95 Platinum/K70 MK.2/K68: WRITE `0x04` with `[3]=0x02` (special-function control), then WRITE `0x05` `[3]=0x02` `[5]=0x03` (lighting control, software; byte `[5]` is 3 for keyboards/headset stands, 1 for mice, 4 for mousemats), then four WRITE `0x40` `[3]=0x1E` packets each carrying 30 `(identifier, 0xC0)` pairs at `[5+2i]`/`[5+2i+1]` — a key-map transfer that skips region-specific identifiers (ISO skip lists exist in the OpenRGB source).
2. Build three planes: 144/168/216 bytes of R, G, B values indexed by a per-model key table (`keys[]` for generic 6x19ish, `keys_k70_mk2[]`, `keys_k95_plat[]`, `keys_k95[]`).
3. STREAM packets `[1]=0x7F`, `[2]=packet id` (1..4), `[3]=data length` (60 per packet; last shorter), data at `[5]`.
4. WRITE property `0x28` per plane: `[3]` = colour channel (`1`=R, `2`=G, `3`=B), `[4]` = packet count (3, or 4/5 for K95 layouts), `[5]` = finish flag (`1`,`1`,`2` for R/G/B).

- **Colour byte order:** RGB, plane-separated (all reds, then all greens, then all blues), not per-LED triplets.
- **Mice:** WRITE `0x22`, `[3]` = zone count, then per zone: `[5+4i]`=zone index, `[6+4i..8+4i]`=R,G,B.
- **Mousemats (MM800) / ST100:** same `0x22` property but `[3]`=LED count and plain RGB triplets at `[5]` (no zone prefix); ST100 uses this with a 9-entry remap so the logo LED is last.
- **Checksum/CRC:** none.
- **Keep-alive:** none observed; colours persist until changed.
- **Flash/EEPROM:** WRITE `0x02` resets. The `0x13` "hardware profile" property is the on-device profile store — do not write it. Switching back to hardware lighting is a single WRITE `0x04` `[3]=0x01` (hand rendering back to firmware).
- **Hardware modes (K70 MK.2 only in OpenRGB):** WRITE brightness `0x05` `[3]=0x02` `[5]=brightness` (0–3); WRITE a file-name packet `0x17` `[3]=0x05` carrying the ASCII string `lght_00.d` at `[5..13]`; STREAM one 13-byte payload `[2]=0x01` `[3]=0x0D` with `[5]`=mode id, `[6]`=speed (or `[9]`=speed for the per-key mode), `[7]`=colour mode (`0x01` random, `0x03` two fixed colours at `[10..17]` as RR GG BB FF pairs), `[8]`=direction; then two WRITE `0x17` packets (`[3]=0x09` then `[3]=0x08`) to stop/commit. Mode ids: colour shift `0x00`, colour pulse `0x01`, spiral `0x02`, rainbow wave `0x03`, colour wave `0x04`, visor `0x05`, rain `0x06`, per-key static `0x08`, ripple `0x09`.
- **Other features:** firmware version from the discovery reply (`[0x08]`, `[0x09]` = major.minor); DPI/polling not implemented in OpenRGB for this family (vendor-only).

### 2. Bragi "V2" peripheral protocol (K55 PRO, K57, K60/K65/K70/K100, Slipstream mice, MM700)

- **Transport:** HID vendor collection. Frame size is per-device: **65 bytes** for most, **1025 bytes** for K65 Mini / K70 Pro Mini Wireless / K70 RGB PRO "V2" (`1b1c:1bb3`) / K70 PRO OPX / K100 Optical v1, and **129 bytes** for K70 RGB PRO (`1b1c:1bc4`). Byte 0 = report id `0x00`.
- **Write command id:** `[1]` = `0x08` when wired, `0x09` when the target is behind a Slipstream receiver (receiver PIDs `1ba6`, `1b65`, `1b66`, `1bdc`, `2b00`; the wired K57 uses `0x80` instead and skips reads). The real device PID is fetched with GET address `0x12` (retry: freshly enumerated receivers answer 0 or an error).
- **Commands:** `[2]` = `0x01` SET, `0x02` GET, `0x05` STOP transaction, `0x06` block-write first packet, `0x07` block-write continuation, `0x0D` START transaction. Value/command selectors at `[3]`, endpoint/options at `[4]`, payload from `[5]`.
- **Lighting endpoints:** `[4]` = `0x01` (light ctrl 1) or `0x22` = 34 (light ctrl 2). Most devices answer on both; OpenRGB probes endpoint 1 first and falls back, except the K100 variants, K70 Pro Mini, K70 RGB PRO V2, K65 Mini and K70 PRO OPX, which are pinned to `0x22` (the K100 only renders software direct through endpoint 2).
- **Render mode:** SET value 3 (`0x03`): `[3]=0x03`, `[5]`=mode — `0x01` = hardware (onboard effects), `0x02` = software (host-controlled). Send this on open and, importantly, send `0x01` on close: some devices (K70 Core) stop generating onboard input events (volume knob) while left in software mode, and the mode persists until the next USB re-enumeration otherwise.
- **Lighting init:** GET on the device's `light_ctrl_reg` (`0x5F`, K65 Mini uses `0x6E`): `[2]=0x02`, `[3]=reg`, `[5]=0x00`, then read the reply.
- **GET arbitrary address:** `[2]=0x02`, `[3]=address`; reply value is a 32-bit LE at `[3..6]`, status at `[2]` (`0` ok, `1` invalid value, `3` failed, `5` unsupported). Keyboard layout = address `0x41` (`0x01` ANSI, `0x02` ISO, `0x03` ABNT, `0x04` JIS).

**(a) Static colour (whole device):** not a separate command family — set mode `0x0012` (direct) with all-LED colours, or push a hardware mode (below).

**(b) Per-LED direct colours:** transaction + block write:
1. START transaction: `[2]=0x0D`, `[3]=0x01`, `[4]`=lighting endpoint.
2. First packet: `[2]=0x06`, `[3]=0x01`, `[4..5]` = total payload length (16-bit LE), payload from `[8]` (53 usable bytes at 65-byte frames).
3. Continuation packets: `[2]=0x07`, payload from `[4]` (61 usable bytes), paced **2 ms** apart; the device does not ACK them (K100 drops back-to-back packets — wait for the transaction response before continuing when reads are allowed).
4. STOP transaction: `[2]=0x05`, `[3]=0x01`, `[4]=0x00`.

Payload shape depends on endpoint:
- **Software controller** (endpoint 2 devices when in SW mode): three plane-separated arrays — all R, then all G, then all B (one byte per LED each).
- **Hardware-controller "colour block"** variant (endpoint 1 devices): identical plane-separated layout.
- **Hardware-controller "triplet"** variant (endpoint 2 pinned devices such as K100/K70 PRO OPX): payload starts with the 16-bit LE direct-mode id `0x0012` at offsets 0–1, followed by per-LED RGB triplets from offset 2.

- **Colour byte order:** RGB.
- **Checksum:** none.
- **Keep-alive:** yes — re-send the last frame if the device has been idle for more than **30 s** (OpenRGB polls every 12.5 s and resends); devices otherwise return to onboard effects.
- **Flash/EEPROM:** no save command is exercised. Hardware modes are transient; nothing in this protocol family writes profiles to flash.
- **Hardware modes:** OpenRGB records a 16-bit mode-id table but its hardware-mode upload is commented out/unimplemented. Known ids: static `0x207E`, flashing `0xAD4F`, breathing `0xA5FA`, spectrum `0x7BFF`, rainbow `0xB94C`, rain `0xA07E`, spiral `0xAB87`, watercolour `0x0022`, reactive `0xB1F9`, ripple `0x09A2`, visor `0x90C0`. Colour spec byte: `0x01` fixed colours, `0x02` random. Treat these as low-confidence until reproduced.
- **Zone layouts** (for zone addressing, from the device table): e.g. Dark Core = 6 zones (scroll, side buttons ×4, rear L/R, logo, DPI ×4); K55 RGB PRO = 1 linear zone of 6; K57 = 7×22 key matrix; K100 = 12×24 matrix plus 44 underglow + 8 wheel + 3 logo LEDs.
- **Other features:** none implemented beyond layout/PID queries; battery/DPI are not covered by this driver.

### 3. K55 RGB PRO XT (`1b1c:1ba1`) — V2-flavoured variant

65-byte frames on interface 1 / usage `FF42`, write command `[1]=0x08`:
- Init: SET value 3 (`[2]=0x01`,`[3]=0x03`,`[5]=0x02`) → software mode; lighting init GET `0x5F` (`[2]=0x02`); open endpoint `[2]=0x0D`,`[4]=0x01`.
- **Direct colours:** 105-key RGB, stored in three planes of 137 bytes indexed by a fixed key table. First packet `[2]=0x06`, length word `[4]=0x9B`,`[5]=0x01` (0x019B = 411), plane data from `[12]` (53 bytes); then six continuation packets `[2]=0x07` with 61 bytes from `[4]`.
- **Hardware modes:** open a `0x616D`-tagged endpoint, then a block-write packet `[2]=0x06`,`[3]=0x01`,`[4]=0x78` with `[8..9]`=16-bit LE mode id, `[10]`=colour spec, `[11]`=speed, `[12]`=direction, `[14]`=colour count, then per colour `[15+4i]`=0xFF, `[16+4i..18+4i]`=B,G,R — followed by a fixed 122-byte "filler" payload split across two `[2]=0x07` packets (the filler bytes are published in the OpenRGB source and appear to be a required config blob), closed with `[2]=0x05`,`[3]=0x01`,`[4]=0x01`. Mode ids mirror the V2 set (rainbow wave, colour wave, rain, spiral, visor, watercolour…).
- No checksum; no keep-alive; nothing written to flash.

### 4. Lighting Node / Commander PRO family

PIDs: Commander PRO `0x0C10`, Lighting Node PRO `0x0C0B`, Lighting Node CORE `0x0C1A` (1 channel), LS100 `0x0C1E`, 1000D `0x1D00`, SPEC-Omega `0x1D04`, LT100 `0x0C23`.

- **Transport:** HID; **write 65 bytes** (`[0]=0x00` report id), **read 17 bytes**, 15 ms read timeout. Usage page `0xFFC2` (Commander Pro is detected via interface 1).
- **Packet layout:** `[0]=0x00`, `[1]`=packet id, `[2]`=channel (0/1), `[3..]`=arguments.
- **Packet ids:** `0x02` firmware (reply `[1..3]` = X.Y.Z), `0x32` direct colours, `0x33` commit, `0x34` begin effect, `0x35` effect config, `0x36` temperature write, `0x37` channel reset, `0x38` port state, `0x39` brightness, `0x3A` LED count, `0x3B` protocol.

**(a) Static colour via direct mode:**
1. Port state: `0x38`, channel, `0x02` (software control).
2. Direct packets `0x32`: `[2]`=channel, `[3]`=start LED index, `[4]`=count (≤50 per packet), `[5]`=colour channel (`0x00` R, `0x01` G, `0x02` B), then `[6..]` = 50 bytes of that plane.
3. Commit: `0x33`, `[2]=0xFF`.

**(b) Hardware effects:** reset `0x37` → begin `0x34` → port state `0x38` = `0x01` (hardware) → effect config `0x35` (`[3]`=count 0, `[4]`=attached device type: SP fan `0x01`, ML fan `0x02`, LED strip `0x0A`, HD fan `0x0C`; `[5]`=mode, `[6]`=speed (0 fast/1 med/2 slow), `[7]`=direction, `[8]`=random flag, `[0x0A..0x12]`=three RGB colours, `[0x13..0x18]`=temperatures) → commit `0x33`. Modes: rainbow wave `0x00`, colour shift `0x01`, colour pulse `0x02`, colour wave `0x03`, static `0x04`, temperature `0x05`, visor `0x06`, marquee `0x07`, blink `0x08`, sequential `0x09`, rainbow `0x0A`.

- **Colour byte order:** RGB (plane-separated per channel packet).
- **Checksum:** none.
- **Keep-alive:** **required** — Lighting Node PRO reverts to rainbow within ~20 s; send commit `0x33 FF` at least every **5 s**.
- **Flash:** none exercised.
- **Non-lighting (Commander PRO only, from liquidctl docs):** temperatures `0x10`/`0x11` (value/100 °C), voltages `0x12` (rails 12/5/3.3 V, value/1000), fan modes `0x20` (0 disconnected / 1 DC / 2 PWM), RPM `0x21` (16-bit BE, MSB first), fixed duty `0x23`, fan curve `0x25` (6 temp/rpm points, 16-bit values). These are reads/sets over the same 65-byte command channel.

### 5. Commander Core / Commander ST / Commander Core XT

PIDs `0x0C1C` (+ revisions `0x0C1D`, `0x0C3C`, `0x0C3D`, `0x0C3E`), Commander ST `0x0C32`, Core XT `0x0C2A`. Detected on HID interface 0, usage page `0xFF42`, usage `0x01`.

- **Frame sizes:** firmware v1: **1025**; v2: **97**; Commander ST (`0x0C32`): **65**; Core XT: **385**. Command response region = frame − 4, read from offset 3.
- **Command frame:** `[0]=0x00` (report id), `[1]=0x08`, `[2..3]`=command (e.g. `0x01 0x03`, `0x02 0x13`, `0x0D 0x00`, `0x05 0x01`, `0x06 0x00`, `0x07 0x00`, `0x08 0x00`), data from `[4]`. Read responses until `[0]==0x00`.
- **Key commands:** wake/sleep `01 03` with data `00 02` (wake) / `00 01` (sleep); firmware `02 13` (reply = major, minor, patch); open endpoint `0D 00` + endpoint word; close endpoint `05 01`; write first `06 00`; write more `07 00`; read `08 00`.
- **Endpoint/data-type pairs:** lighting `endpoint 0x22 0x00`, data type `0x12 0x00`; fan mode `0x1E 0x00` / type `0x0D 0x00`; LED amount `0x1D 0x00` / `0x0C 0x00`; LED counts read `0x20 0x00`.
- **Write payload format:** 16-bit LE length (= data + 2), 2 zero bytes, then the 2-byte data type, then data.
- **RGB data:** per-port fixed **34-LED slots** — port's colours as RGB triplets, then the writer skips `3 × (34 − count)` bytes to reach the next slot; total buffer 699 bytes (Core) or 1224 bytes (Core XT, 7 ports incl. external strip). Throttle: **≥33 ms** between frames.
- **Init:** force "6×QL fan" mode so every port exposes 34 LEDs: write endpoint `0x1E`, buffer `[0]=0x07`, `[1]=0x01`,`[2]=0x08` (AIO mode; Core XT uses `[1..2]=0x00` for ports-only or `0x01 0x01` to enable the external RGB port), then per port the pair `0x01,0x06`. Re-wake (`01 03`, `00 02`) afterwards. XT LED count for a port can be set via endpoint `0x1D` (`[0]=0x07`, `[1]`=count).
- **Keep-alive:** **required** — resend colours or send firmware query `02 13` every **10 s**, or the hub falls back to onboard effects.
- **Checksum:** none. **Flash:** none exercised.
- **Status/telemetry (liquidctl tables):** speeds mode `0x17` (type `0x06 0x00`, 16-bit LE RPM per port); connected speed devices `0x1A` (type `0x09 0x00`, state `0x07` connected); connected LEDs `0x20` (type `0x0F 0x00`); temperatures `0x21` (type `0x10 0x00`, value = °C × 10, little-endian 16-bit); hardware fan modes `60 6d` (type `0x03 0x00`; `0x00` fixed %, `0x02` curve); fixed speeds `61 6d` (type `0x04 0x00`, % per port); curves `62 6d` (type `0x05 0x00`, per port: sensor id, point count, then 7 × (temp ×10 LE, speed % LE)).

### 6. iCUE LINK System Hub (`1b1c:0c3f`)

- **Transport:** HID interface 0, usage `0xFF42`; **writes are 513 bytes** (report id + 512), reads 512 bytes. Command bytes start at offset 3; write frames set `[2]=0x01`.
- **Commands (byte sequences at offset 3):** open control endpoint `{0x0D,0x01}`; open colour endpoint `{0x0D,0x00}`; close endpoint `{0x05,0x01,0x01}` (endpoint appended); firmware `{0x02,0x13}`; software mode `{0x01,0x03,0x00,0x02}`; hardware mode `{0x01,0x03,0x00,0x01}`; write `{0x06,0x01}`; write-colour first `{0x06,0x00}`; write-colour next `{0x07,0x00}`; read `{0x08,0x01}`; get device mode `{0x01,0x08,0x01}`.
- **Modes:** enumerate devices `{0x36}` (data type `{0x21,0x00}`), temperatures `{0x21}` (`{0x10,0x00}`), speeds `{0x17}` (`{0x25,0x00}`), set speed `{0x18}` (`{0x07,0x00}`), set colour `{0x22}` (`{0x12,0x00}`).
- **Payload framing (same idea as Commander Core):** 16-bit LE length (= data + 2) at offsets 0–1, data type at offset 4, then data.
- **Colour writes:** open colour endpoint → send payload in ≤**508-byte** chunks (first `{0x06,0x00}`, remaining `{0x07,0x00}`) → close endpoint. Payload = packed per-LED RGB triplets for all endpoints concatenated.
- **Device enumeration:** reply contains a channel count plus per-endpoint 8-byte metadata records (type at [2], model at [3]) followed by a length-prefixed endpoint id string. Known type/model pairs: QX RGB fan `0x01/0x00` (34 LEDs), LX RGB `0x02/0x00` (18), RX RGB `0x0F/0x00` (8), RX RGB MAX `0x03/0x00` (8), H100i/H115i/H150i/H170i RGB `0x07/0x00..0x05` (20), TITAN 240–420 `0x11/0x00..0x05` (20), XD5 ELITE `0x0C/0x00` (22), XD5 ELITE LCD `0x0E/0x00` (internal), XD6 ELITE `0x19/0x00` (22), XC7 ELITE `0x09/0x00` (24), XG3 HYBRID `0x0A/0x00`, XG7 RGB `0x0D/0x00` (16), RX `0x13/0x00`, RX MAX `0x04/0x00`, pump LCD `0x06/0x00` (24), 9000D/5000T case nodes `0x05/0x00..0x02`, VRM cooler module `0x10/0x00`.
- **Keep-alive/flash:** none documented in OpenRGB (software mode + periodic writes is the current practice); nothing writes to flash.

### 7. Hydro Platinum / Pro XT / Elite coolers (HID, CRC-8)

PIDs: H100i Platinum `0x0C18`, Platinum SE `0x0C19`, H115i Platinum `0x0C17`, H60i Pro XT `0x0C29`, H100i Pro XT `0x0C20` (+v2 `0x0C2D`), H115i Pro XT `0x0C21`, H150i Pro XT `0x0C22`, H100i/H115i/H150i Elite RGB `0x0C35/0C36/0C37` (white `0x0C40/0x0C41`; Elite models have no RGB fans).

- **Transport:** HID feature-style 65-byte reports, `[0]=0x00` report id.
- **Frame:** `[1]=0x3F` prefix; `[2] = (sequence << 3) | command`; 61 bytes payload at `[3..63]`; `[64] = CRC-8` computed over bytes `[2..63]` (62 bytes).
- **CRC-8:** polynomial `0x07`, init `0x00`, no reflection, no final XOR (CRC-8/ATM "SM-Bus style"); the 256-entry table is published in the OpenRGB source.
- **Sequence number:** increments 1..31, shifted `<<3`.
- **Commands (low 3 bits of `[2]`):** magic/config tables 1, 2, 3; set-lighting 4, 5, 6.
- **Init:** send MAGIC_1, MAGIC_2, MAGIC_3 (fixed 61-byte tables; documented in OpenRGB). The first reply carries firmware: `[2]` high nibble = major, low nibble = minor, `[3]` = patch. Insert a **5 ms** delay after every packet (avoids soft-locking the pump MCU).
- **(a) Static colour:** one set-lighting command with all LEDs as **BGR** triplets from offset 3 (`+0`=B, `+1`=G, `+2`=R); up to 20 LEDs per command; >20 LEDs continue with commands 5 and 6 (40, then 48 LEDs). All-zero colours need the dedicated "off" handling on v2 coolers (see below) but on Platinum a 0-colour set simply darkens.
- **(b) Per-LED direct:** the protocol *is* per-LED — send all 20/40/48 LED colours in one pass per update; there is no other direct mode.
- **On close (return to hardware):** send the hardware magic tables in the order 2, 3, 4 (lighting), 1 — restoring onboard lighting.
- **Keep-alive:** none needed. **Flash:** none exercised.

### 8. H100i v2 (legacy, `1b1c:0c09`) — USB bulk

- **Transport:** libusb bulk, OUT endpoint `0x02`, IN endpoint `0x82`; Windows needs a WinUSB/UsbDk-class driver (OpenRGB uses UsbDk).
- **Init:** `libusb_reset_device`, then four control transfers: `bmRequestType 0x40, bRequest 0x00, wValue 0xFFFF`; `bRequest 0x02, wValue 0x0002`; `bRequest 0x01, wValue 0x0002`; `bRequest 0x04, wValue 0x0002`. Re-send after USB sleep (a 32-byte bulk read that returns short indicates the device reset).
- **Set colour (whole device, single colour):** 19-byte bulk packet: `[0]=0x10`, `[1..3]` = B,G,R, `[4]=0x00`, `[5..9]=0xFF`, `[10]=0x00`, `[11]=0x0A`, `[12]=0x05`, `[13]`=LED enable (`0x01`, or `0x00` when the colour is black — required to actually turn LEDs off), `[18]=0x01`. Then read 32 bytes from `0x82`.
- No checksum, no keep-alive, no flash writes, no per-LED addressing.

### 9. H100i/H115i/H150i PRO RGB (older legacy, `0x0C12/0C13/0C15`) — USB bulk

- **Transport:** libusb bulk OUT `0x01`, IN `0x81`; init = control transfers `0x40/bRequest 0x00 wValue 0xFFFF` and `bRequest 0x02 wValue 0x0002`.
- **Colours:** bulk `0x56`, `[1]`=colour count, then RGB triplets from `[2]` (the firmware needs ≥2 colours — duplicate a single colour); read 3-byte ack.
- **Modes:** speed `0x53` (byte); apply shift/fixed `0x55 0x01` (fixed = shift with two identical colours), pulse `0x52 0x01`, blink `0x58 0x01`.
- **Firmware:** `0xAA`, reply bytes 3–6 = X.Y.Z.W.
- No checksum; no keep-alive.

### 10. Corsair DRAM (SMBus/I²C) — Vengeance RGB Pro / Dominator Platinum / Titanium / Vengeance DDR5

- **Bus:** motherboard SMBus (PCI-addressed bus, e.g. via an I²C/PawnIO backend on Windows). Candidate addresses `0x58..0x5F` (DDR4) and `0x18..0x1F` (DDR5).
- **Probe:** read register `0x43` — a Corsair module answers `0x1A`, `0x1B` or `0x1C`; then `0x44` must be `0x01`, `0x03` or `0x04`.
- **Registers:** `0x0B` reset buffer (write 0), `0x20` write byte to buffer, `0x21` start transfer (write 0), `0x23` bootloader/normal switch, `0x30` status (bit 3 = busy), `0x31`/`0x32` direct-colour buffer block writes, `0x40` read buffer byte, `0x42` checksum read, `0x61` select device-info buffer, `0x63` select config buffer, `0x82` write/apply configuration by buffer id (0 = command list, 1 = effect configuration, 2 = colour data).
- **Identity:** write `0x61`=0, `0x21`=0, read 32 bytes via `0x40`; VID at bytes 0–1, PID at 2–3 (LE), firmware at 8–11, protocol version at byte 28. Verify with CRC-8 (poly `0x07`) read from `0x42`.
- **(a) Static colour / per-LED direct (protocol version ≥ 4):** packet = `[0]`=LED count, `[1..]`=RGB triplets, last byte = CRC-8 over everything before it. Write first 32 bytes as an SMBus block write to `0x31`, remainder to `0x32`. LED counts per module: Vengeance Pro 10, Dominator Platinum 12 (reversed order), Pro SL 10, RS 6, DDR5 variants 6–12 as per the table above. If block writes fail, a word-write fallback exists (registers `0x90`/`0xA0` with nibble-packed addressing) — documented in OpenRGB.
- **(b) Hardware effects:** write a 20-byte effect record via `0x20` byte writes: `[0]`=mode (colour shift `0x00`, colour pulse `0x01`, rainbow wave `0x03`, colour wave `0x04`, visor `0x05`, rain `0x06`, marquee `0x07`, rainbow `0x08`, sequential `0x09`, static `0x10`), `[1]`=speed (0 slow/1 med/2 fast), `[2]`=colour source (`0x00` random, `0x01` custom), `[3]`=direction (0 up, 1 down, 2 left, 3 right), `[4..6]`=RGB colour 1, `[7]`=brightness, `[8..10]`=RGB colour 2, `[11]`=brightness; verify the device-side checksum at `0x42`, then apply with `0x82` = 1 (effect configuration). Poll `0x30` until busy bit clears.
- **Keep-alive:** none. **Flash:** the `0x82` apply writes runtime configuration, not user flash; never touch buffer id 0 (command list).
- **Older single-zone Vengeance RGB DDR4 (non-Pro):** I²C at `0x18 + slot`; registers `0xA4` fade time, `0xA5` hold time, `0xA6` mode (`0x00` single colour, `0x01` fade, `0x02` pulse), `0xB0`/`0xB1`/`0xB2` = R/G/B. One LED per module.

### 11. VOID headsets — two protocol generations

**Void Pro lighting (`0x0A14/0A17/0A1A/0A1D`)** — vendor usage page `0xFFC5`, usage `0x01`:
- Lighting ownership: 3-byte report `C8 01` (host control) / `C8 00` (firmware). The mic-mute LED only works under firmware control, so release before closing; a wireless headset that powers off/on drops host control — re-request periodically (OpenRGB re-requests every 1 s while sending colours).
- Colour write: 20-byte report `CB <count>` followed by `(register, value)` pairs; registers: left R `0x1C`, left G `0x16`, left B `0x17`, right R `0x1D`, right G `0x18`, right B `0x19`.
- Battery (HeadsetControl): write `C9 64`, read 5 bytes: `[2]` = level 0–100 with bit 7 = mic-boom-up flag, `[4]` = status (`1` normal, `2` low, `4`/`5` charging, `0` offline).
- Sidetone (legacy Corsair headsets): 64-byte feature report `FF 0B 00 FF 04 0E FF 05 01 04 00 <level>`; level range 0–128 mapped to device range 200–255.
- Lights toggle: `C8 00` (on) / `C8 01` (off) — inverted relative to the ownership report.

**Bragi headset property protocol (Virtuoso XT/SE `0x0A3D/0A3E/0A62/0A64`, and the V2 wireless receivers `0x2A08` VOID V2 / `0x2A02` Virtuoso MAX / `0x0A97` HS80 MAX):**
- Framed on the vendor collection (usage page `0xFF42`; Virtuoso on report id `0x02` OUT / `0x01` IN; the V2 receivers use unnumbered reports on interface 4).
- Request (64 bytes, zero-padded): `[0]`=report id, `[1]`=target (`0x08` = the device itself, `0x09` = headset behind a receiver), `[2]`=command (`0x01` SET, `0x02` GET), `[3]`=property id, `[5..]`=little-endian value.
- Reply: `[1]`=relay flag, `[2]`=command echo, `[3]`=status (`0x00` ok, `0x05` no such property, `0x09` write refused), `[4..]`=LE value. Unsolicited volume events arrive on report `0x0E` — skip them.
- Writes are refused unless software mode is on: property `0x03` = `0x02` (software) / `0x01` (hardware). Bracket writes with a mode guard because settings persist.
- Lighting: property `0x02` = brightness (0–1000); 0 turns the LEDs off while leaving the user's onboard effect intact. On the XT, brightness 0 survives power cycles.
- Battery: GET property `0x0F` → 1–1000, divide by 10 for percent (retry while the receiver reports the paired-headset id instead of a level).
- Sidetone: SET property `0x47` with a 16-bit LE value 0–1000 in steps of 10; toggling requires ANC off (property `0xD1`) and sidetone enable (property `0x46`); range 0–128 maps to 0–1000.
- Idle timer: property `0x0D` (enable flag) and `0x0E` (millisecond LE timeout, ≤90 min).
- Mic mute query: GET property `0xA6` (`0x01` = muted; boom up).
- Handshake without taking audio over: firmware query (`02 13` style GET) + heartbeat property `0x12`, per target endpoint.

### 12. iCUE SDK (CUESDK) — IPC, not hardware

- **What it is:** a C API DLL (`iCUESDK.x64_2019.dll` in SDK ≥4; older `CUESDK.x64_2019.dll`) that a third-party process loads; it talks to a **running iCUE** over a local IPC channel. It cannot drive hardware by itself and gives no access when iCUE is closed (`CE_NotConnected`).
- **Requirements (from the SDK doc):** iCUE ≥ 4.31; Windows 7–11; SDK client and iCUE must run with identical elevation (both normal or both admin); RDP sessions are unsupported; third-party control must be enabled in iCUE settings; Win+L is survived (connection-lost → connected); protocol version 18 as of SDK 4.0.84.
- **Exported functions** (verified against the DLL export strings of `iCUESDK_4.0.84`): `CorsairConnect`, `CorsairDisconnect`, `CorsairGetSessionDetails`, `CorsairGetDevices`, `CorsairGetDeviceInfo`, `CorsairGetDevicePropertyInfo`, `CorsairReadDeviceProperty`, `CorsairWriteDeviceProperty`, `CorsairFreeProperty`, `CorsairGetLedPositions`, `CorsairGetLedLuidForKeyName`, `CorsairSetLedColors`, `CorsairSetLedColorsBuffer`, `CorsairSetLedColorsFlushBufferAsync`, `CorsairGetLedColors`, `CorsairSetLayerPriority`, `CorsairSubscribeForEvents`, `CorsairUnsubscribeFromEvents`, `CorsairConfigureKeyEvent`, `CorsairRequestControl`, `CorsairReleaseControl`.
- **Model:** `CorsairConnect` → session states (closed/connecting/timeout/refused/lost/connected); `CorsairGetDevices` with a `CorsairDeviceType` mask (keyboard, mouse, mousemat, headset, headset stand, fan LED controller, LED controller, memory module, cooler, motherboard, GPU, touchbar, game controller); LEDs addressed by 32-bit Luid = (group << 16) | index; colours are `CorsairLedColor {luid, r, g, b, a}`. Shared clients get a layer priority (default 128; iCUE itself is 127); exclusive access via `CorsairRequestControl` (`CAL_ExclusiveLightingControl` …). Device properties include mic/surround/sidetone/EQ, keyboard layouts, macro keys, battery level, per-channel LED/device counts.
- **Licence:** the package ships `include/`, `lib/`, `redist/` (32- and 64-bit DLLs), examples, and a PDF whose EULA is a proprietary, royalty-free, non-exclusive *use* licence that forbids reverse engineering; there is no express redistribution grant, although the folder is literally named `redist` and Corsair's own MIT-licensed Python/Node wrappers ship the DLLs to PyPI/npm. For Lightsmith (GPL) treat bundling as questionable: prefer locating an iCUE-installed copy of the DLL on the user's system at run time and load it dynamically (the same policy the repository already applies to vendor SDKs generally).

## Vendor software

What was downloaded (all from official vendor hosts, nothing executed):

- **iCUE 5 Windows installer** — file `Install iCUE.exe`, 3,392,688 bytes, FileVersion `1.22.16` (the installer bootstrap, not the iCUE version itself), from `https://www3.corsair.com/software/CUE_V5/public/modules/windows/installer/Install%20iCUE.exe` (linked from https://www.corsair.com/us/en/s/downloads). Packaging: plain 64-bit PE GUI app (7-Zip sees no embedded archive; innoextract does not apply). Static inspection shows: a WPF/XAML UI, an EULA string block, the registry path `SOFTWARE\Corsair\iCUE5\Privacy`, and the module base URL `https://www3.corsair.com/software/CUE_V5/public/modules` — i.e. **iCUE 5 is an online installer** that fetches versioned modules at install time. The module manifest URL is not a static JSON at any obvious path (four likely paths returned 404), so **the iCUE device database could not be inspected statically**; on an installed system it lives under the Corsair program-data tree, which was not available on this machine.
- **iCUE SDK v4.0.84** — file `iCUESDK_4.0.84.zip`, 347,521 bytes, from `https://github.com/CorsairOfficial/cue-sdk/releases/download/v4.0.84/iCUESDK_4.0.84.zip` (Corsair's official GitHub). Contents: `doc/iCUE SDK - Overview and Reference.pdf` (531,469 bytes; protocol v18; EULA inside), `include/iCUESDK/iCUESDK.h` + `iCUESDKGlobal.h` + `iCUESDKLedIdEnum.h`, `lib/x64/iCUESDK.x64_2019.lib`, `redist/x64/iCUESDK.x64_2019.dll` (509,992 bytes; PDB path `CUE_SDK4_master`). Export table: the 21 `Corsair*` functions listed above. Loadable by any third-party program at run time, but functionally useless unless iCUE is running (see family 12).
- **Elgato-owned Corsair apps are covered in `elgato.md`** (Control Center, Stream Deck) — not duplicated here.

Vendor DLLs/SDKs a third-party program could load at run time:

| DLL | Where | Licence terms | Needs iCUE running? |
| --- | --- | --- | --- |
| `iCUESDK.x64_2019.dll` (also 32-bit `iCUESDK.x86_2019.dll`) | shipped in the SDK `redist/` folder; not installed system-wide by iCUE | Proprietary Corsair SDK EULA (use granted, reverse engineering forbidden, no express redistribution clause) | **Yes** — all calls fail with `CE_NotConnected` otherwise; identical elevation required |

The iCUE device database (names, PIDs, effect metadata) ships inside the downloaded iCUE modules; versioned module files were not retrievable without running the installer, so no database formats are documented here.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Legacy peripheral packet layout (65-byte, cmds `07/0E/7F`, properties 0x22/0x25/0x27/0x28) | high | Read directly from OpenRGB driver source; matches liquidctl/ckb-next lineage |
| Bragi V2 framing (write cmd 8/9, transaction 0x0D, blocks 0x06/0x07, plane vs triplet payloads) | high | Read from the current OpenRGB V2 driver (Aug–Dec 2022+ revisions, includes K100 pacing notes) |
| V2 hardware-mode ids (`0x207E` etc.) | low | Table exists in OpenRGB but the hardware-mode upload is commented out; untested |
| Lighting Node / Commander Pro packet ids and 5 s commit keep-alive | high | OpenRGB driver + liquidctl protocol doc agree |
| Commander Core endpoint commands, 34-LED slots, 10 s keep-alive, 33 ms throttle | high | OpenRGB driver (2025 refresh) + liquidctl doc agree |
| Commander Core XT external-port enable and 385-byte frames | medium | Single implementation in OpenRGB; liquidctl confirms the XT PID |
| iCUE LINK commands and device type table | medium | One OpenRGB driver (2025); device LED counts partially warn-annotated upstream |
| Hydro Platinum CRC-8 + BGR order + magic tables + 20-LED batching | high | Full implementation read; CRC polynomial and init verified from code |
| H100i v2 bulk packet and init control transfers | medium | Small OpenRGB driver; single source, marked "untested" pieces nearby |
| DRAM registers, CRC-8, direct packet format, PIDs | high | OpenRGB DRAM driver + liquidctl vengeance doc (logic-analyzer derived) |
| Original Vengeance RGB register map (`0xA4..0xB2`) | high | Two independent sources (OpenRGB driver, liquidctl protocol doc) |
| VOID Pro `C8`/`CB` reports and registers | high | OpenRGB Void driver (2026) with explicit comments |
| Bragi headset property framing, software-mode gating, battery/sidetone properties | high | HeadsetControl device classes describe reply status codes and tested behaviour (XT "tested on hardware" per upstream comments) |
| Legacy sidetone feature report and battery `C9` format | high | HeadsetControl shared Corsair device class |
| iCUE SDK exports, session model, iCUE-must-run requirement | high | Official SDK header/PDF + DLL export strings inspected directly |
| K55 PRO XT filler payload semantics | low | Fixed byte blob reproduced in OpenRGB without explanation; treated as opaque required data |
| Nothing here has been executed against hardware in this task | — | Research-only constraint; all facts are from code/docs, not measurements |

## Implementation recommendation

- **Generic data-driven HID "protocol pack" candidates** (fixed packet templates, colour bytes at fixed offsets, no checksum):
  - Legacy peripheral keyboards/mice/mousemats: one template per logical layout (K55 zones; generic 144-key; K70 MK.2 168-key; K95 Platinum 216-key) + per-device key-index tables; the zone/mouse/mousemat variants differ only in the property byte and payload shape.
  - Bragi V2 direct mode: a single driver with per-device parameters (frame size 65/129/1025, write cmd `0x08`/`0x09`, lighting endpoint `0x01`/`0x22`, payload style plane/triplet, `light_ctrl_reg`, pinned-endpoint flag). This is exactly the shape of OpenRGB's `corsair_v2_device` table — highly portable to a JSON/TOML protocol pack.
  - Lighting Node family: one driver for seven PIDs, parameterised by channel count.
  - Hydro Platinum/Pro XT/Elite: template + CRC-8 (pure function, no per-device data except LED count and PID list).
  - Commander Core/ST/XT: one driver with frame-size and port-count parameters.
- **Needs real code:**
  - iCUE LINK hub (endpoint sessions, chunked colour writes, per-endpoint device discovery).
  - DRAM (SMBus backend, CRC-8, block-write fallback, probe heuristics) — needs a Windows SMBus access layer (e.g. PawnIO) before anything else.
  - H100i v2 / PRO RGB legacy coolers (libusb/WinUSB bulk claims and control-transfer init — and on Windows this needs a driver story: WinUSB via WinUSBNet/libusb or UsbDk).
  - Headsets (two protocols; keep the "release lighting to firmware on close" rule — it is user-visible behaviour).
  - The Corsair-wide `CorsairDeviceGuard` idea: a process-wide/global mutex serialising access to Corsair HID devices is worth porting because several Corsair devices break under concurrent writes.
- **Avoid:** the `0x13` hardware-profile property on legacy peripherals (profile store), DRAM configuration buffer 0 (command list), and leaving V2 peripherals in software mode on close (volume-knob freeze). Always return devices to hardware mode on shutdown.
- **iCUE SDK:** only as an optional integration bridge for users who insist on running iCUE; never the primary driver path (requires iCUE running, equal elevation, and third-party control enabled).

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- MM800 is matched by usage page `ffc2` only, not by "interface 1".
- HeadsetControl's upstream is `Sapd/HeadsetControl`.
- Void V2 receivers: HeadsetControl opens interface 4 with no usage, not usage page FF42.
- Virtuoso SE receiver: interface 3.

## Corrections found while writing the code drivers (round 3)

Found while writing `corsair_bragi`, `corsair_commander_core` and `corsair_icue_link`
against OpenRGB @ `fbe93df29f3362c0b9b787700989ee6106deb1b6`, liquidctl and (facts only)
OpenLinkHub, whose source files say "GPL-3.0 or later". Where this section and the sections
above disagree, this section wins.

Bragi (family 2):

- Every Bragi PID, the K95 RGB Platinum XT included, is matched on USB interface 1, usage
  page `FF42`. The K95 Platinum XT row above ("iface 0") is wrong.
- The endpoint probe tries `0x22` first: START (`0D`, `[3]=0x00`, `[4]=0x22`). A non-zero
  reply status, or no reply at all, falls back to `0x01`, then STOP. It does not try
  endpoint 1 first. The K57 (wired) has no probe: it always uses endpoint 1, write command
  `0x80`, and no reply is ever read.
- Continuation packets keep `[3]=0x01`: `[1]=cmd`, `[2]=0x07`, `[3]=0x01`, data from `[4]`.
- The payload style comes from the controller class the detector registers, not from the
  endpoint. "Software" devices always get colour planes. "Hardware" devices get planes on
  endpoint `0x01`, and `0x0012` LE plus RGB triplets on endpoint `0x22`. This applies to
  every hardware device that answers on `0x22`, not only the pinned ones. Receivers have
  their own class: `1ba6` and `1bdc` are hardware, `1b65`, `1b66` and `2b00` software.
- `1bf1` is the M75 Wireless plugged in by cable (wired command `0x08`). Its receiver is
  `1bdc`. `1bba` is the "Katar Pro V2", not "Katar Pro Wireless". `1b62` (K57 wireless) is
  defined upstream but no detector registers it.
- The keyboard key tables give each key a wire slot (its HID usage). The frame is
  `highest slot + 1` LEDs long, and unused slots are sent black: 123 for the full-size, TKL
  and 60 % tables, 137 for the K57, 142 for the K70 RGB PRO family, 129 for the K70 RGB TKL,
  156 for the K95 Platinum XT and 193 for the K100. The K100's underglow, wheel and logo
  LEDs are slots in the same table, not separate zones.
- Upstream sends the receiver's PID query (GET `0x12`, command `0x09`) with its
  1025-byte default buffer, before it knows the paired device. Lightsmith sends it as a
  65-byte report (unverified).
- The open sequence also reads the keyboard layout (GET `0x41`). Only upstream's matrix
  layout needs it, so Lightsmith does not send it.

Commander Core / ST / Core XT (family 5):

- The 34-LED slots exist only because OpenRGB writes endpoint `1E` (data type `0D 00`) at
  open. That forces every port into "QL fan" mode, one `01 06` pair per port. It is the port
  configuration iCUE writes, not a lighting command. OpenRGB never pads the pump channel.
  OpenLinkHub instead packs each port's colours back to back by the count the device
  reports. Lightsmith does the same and never writes `1E`.
- The LED count reply (open `0D 00 20 00`, read `08 00`, close `05 01`) is laid out as:
  data type `0F 00` at bytes 3–4, channel count at 5, then per channel a mode word
  (`2` connected, `3` disconnected) and an LED count word, both LE. Channel 0 is the
  pump on the Core and ST, and the external RGB header on the XT. OpenRGB ignores the mode
  word. liquidctl reads with `08 00 01` and marks its own driver "broken".
- Firmware 1.x with 1025-byte reports applies to PID `0c1c` only. The other Core revisions
  use 97 bytes.

iCUE LINK (family 6):

- Enumeration reply: channel count at byte 6, records from byte 7. Each channel has an
  8-byte record (type at 2, model at 3, id length at 7), followed by an id string of that
  length. An empty channel is the 8-byte record with id length 0.
- A read closes the endpoint first: `05 01 01 <ep>`, `0D 01 <ep>`, `08 01`, re-reading up
  to 5 times until reply byte 4 is the data type, then `05 01 01 <ep>`. Colour writes use
  `0D 00 22` to open.
- OpenRGB does keep the hub alive: its controller re-sends the colours after 5 s without
  an update.
- Colours of all children go back to back. Children with 0 LEDs (adapter, RX, RX MAX, VRM
  module, ORIGIN OA) and the "internal" XD5 ELITE LCD add nothing. The pump LCD (type
  `0x06`, 24 LEDs) is placed right after the AIO (type `0x07` or `0x11`), wherever its
  channel is. The case nodes are `0x05/0x01` 9000D (22 LEDs) and `0x05/0x02` 5000T
  (160 LEDs). The XG3 HYBRID count is unresolved: OpenRGB says 0, OpenLinkHub says 22.
- OpenLinkHub also lists the XC7 ELITE model 1 (24), the Commander DUO `0x1B` (0) and the
  HX1000i/1200i/1500i PSUs `0x0B/0..2` (0). Its `0x1A` "v2" children take their LED count
  from a model reply.

General:

- OpenRGB's `CorsairDeviceGuard` is a named Windows mutex, shared across processes. The
  Lightsmith drivers use a lock inside the Lightsmith process only.

## Corrections found while writing the packs (round 3)

Checked against OpenRGB (`fbe93df29f3362c0b9b787700989ee6106deb1b6`, `GPL-2.0-or-later`),
liquidctl (`292dc561361cfbc0cdee155c26662131fe160989`, `GPL-3.0-or-later`) and ckb-next
(`GPL-2.0-only`, facts only):

- **ST100 RGB (`1b1c:0a34`)** is matched by `usage_page = 0xffc2` only (single HID interface,
  USB interface 0), not interface 1, and its init sends `07 04 02` followed by `07 05 02 00 03`.
- **Legacy peripheral keyboard table** omits six PIDs present in OpenRGB's
  `CorsairPeripheralControllerDetect.cpp`: `1b1c:1b82` (K95 RGB Platinum SE — note OpenRGB's
  `ReadFirmwareInfo` switch omits `0x1B82`), `1b1c:1b20` (Strafe RGB), `1b1c:1b44` (Strafe Red),
  `1b1c:1b36` (K70 LUX non-RGB), `1b1c:1b3f` (K68 RED) and `1b1c:1ba5` (K68 RED SHADOW).
- **Legacy peripheral discovery reply (`0E 01`)**: PID bytes `[0x0E..0x0F]` are little-endian on
  the wire (OpenRGB's keyboard branch reads BE without `+ offset`, which only matches when the
  feature-report fallback sets `offset = 1` and VID/PID share high byte `0x1B`), and firmware
  version is `[0x09].[0x08]` (major.minor, not `[0x08].[0x09]`).
- **Legacy peripheral per-key planes (`0x7F` + `0x07 0x28`)**: OpenRGB's 24-bit path uses a
  168-byte buffer per plane and always sends 3 stream packets per plane (`60 + 60 + 24` = 144
  bytes for Normal/K70 MK.2/K68, `60 + 60 + 48` = 168 bytes for K95/K95 Platinum) with
  `packet_count = 3` (never 4 or 5; 216 bytes in 4 packets is the 9-bit nibble-packed `0x27`
  format across all 3 planes combined).
- **Legacy peripheral K55 / K95 Platinum / K70 MK.2 / K68 init**: `SetupK55AndK95LightingControl`
  is required for those models in OpenRGB (not optional), first sends `[0x00, 0x07, 0x05, 0x08,
  0x00, 0x01]` before the four `0x07 0x40` (`FIELD_KEYINPUT`) key-input-routing packets, and
  branches on `physical_layout` (`ANSI` vs `ISO`) from the `0E 01` reply. K70 MK.2 hardware modes
  (`0x17` `lght_00.d`) are flagged `MODE_FLAG_AUTOMATIC_SAVE` in OpenRGB (onboard storage).
- **Legacy peripheral mice (`0x07 0x22`)**: OpenRGB writes `[4] = 0x00` with 15 zero-based zone
  entries (`0..14`), whereas ckb-next (facts only) writes `[4] = 0x01` with 6 one-based entries
  (`1..6`, and only `{1, 2, 6}` on Glaive to avoid corrupting DPI LEDs); `07 04 02` also disables
  hardware DPI/sniper buttons until `07 04 01` is sent. Dark Core wired (`1b35`/`1b4b`) is not in
  OpenRGB's legacy detector (`1b4b`/`1b7e` are Bragi V2; `1b35` uses `0x07 0xAA` in ckb-next).
- **K55 RGB PRO XT (`1b1c:1ba1`)**: has **111** mapped keys (not 105) in a 137-byte bank, a
  **113-byte** hardware-mode `filler` table (not 122), an intermediate `[2]=0x09, [3]=0x01` packet
  before `[2]=0x06` in `SetHardwareMode` (which writes Bragi file `0x6D61`), and **requires a
  50-second keep-alive** (`RGBController_CorsairK55RGBPROXT::KeepaliveThread`, not "no
  keep-alive"). It is a Bragi V2 software-mode keyboard.
- **Hydro Platinum / Pro XT / Elite (Family 7)**: uses **HID output reports and input reports**
  (`hid_write` / `hid_read_timeout`), NOT feature reports. `liquidctl` (the Linux daily driver)
  reports `fan_leds = 0` (**16 LEDs** total, pump only) for all Pro XT and Elite models, 24 LEDs
  for H100i/H115i Platinum, and 48 LEDs for H100i Platinum SE (`0c19`) — whereas OpenRGB exposes a
  0..32 fan header on Pro XT as well and adds `0c2d` (H100i Pro XT v2). Both drivers advance a
  rolling `1..31` sequence counter on every packet (liquidctl persists it across runs because
  constant sequence numbers can hang the cooler), and OpenRGB serializes HID I/O with Windows
  mutex `Global\CorsairLinkReadWriteGuardMutex`.

## Corrections found while writing the legacy and Hydro Platinum code drivers (round 3)

Found while writing `corsair_legacy` and `corsair_hydro_platinum` against OpenRGB
(`fbe93df29f3362c0b9b787700989ee6106deb1b6`, files tagged `GPL-2.0-or-later`) and liquidctl
(`292dc561361cfbc0cdee155c26662131fe160989`, `GPL-3.0-or-later`). Where this section and the
sections above disagree, this section wins. Nothing here was checked on hardware.

Legacy peripherals (family 1):

- Only the K55, K68 RGB (`1b4f`), the K70 MK.2 group and the K95 Platinum get special
  function `07 04 02` and the `07 05 08 00 01` + key-input set-up. Every other keyboard gets
  lighting control `07 05 02 00 03` alone. Mice get `07 04 02` (sent from inside the firmware
  read) and then `07 05 02 00 01`.
- Upstream's K70 MK.2 group is `1b38` (K70 RGB RAPIDFIRE), `1b49`, `1b6b`, `1b55` and `1b48`
  (Strafe MK.2). The K70 LUX RGB (`1b33`) has its own type, which only changes upstream's LED
  index table. The K95 RGB (`1b11`) 48-byte last stream packet is marked "untested" upstream.
- Because the keyboard branch reads the reply PID big-endian (see the section above), upstream
  ends up with the plain keyboard type on the input-report path. Lightsmith picks the type from
  the enumerated PID, and takes the K95 RGB PLATINUM SE (`1b82`, missing from upstream's
  switch) as a K95 Platinum (unverified).
- Key-input routing: four `07 40 1E` reports of 30 `(id, 0xC0)` pairs, ids counting up from 0.
  ANSI (and every non-ISO layout) skips `31 3F 41 42 51 53 55 6F 7E 7F 80 81`; ISO skips
  `3F 41 42 50 53 55 6F 78 7E 7F 80 81`; ISO K70 MK.2 skips
  `3F 41 42 50 53 55 6F 78 79 7A 7B 7C 7D 7E 7F 80 81`.
- K95 Platinum light bar: 19 LEDs at plane slots `144 145 146 158 160 147 148 149 150 151 152
  153 154 155 159 162 161 156 157` (Light Bar 1 to 19).
- Mice: upstream always sends 15 tuples, ids 0..14, `[4] = 0`. Its LED names: M65 RGB Elite and
  Ironclaw RGB id 2 Logo, 3 DPI, 4 Scroll Wheel; Sabre RGB id 1 Underglow, 2 Logo, 3 DPI,
  4 Scroll Wheel; Harpoon RGB PRO id 3 Logo. Lightsmith publishes those as zones, sends the
  other ids black, and gives the other mice one 15-LED zone.
- Firmware info: when no input report arrives, upstream re-sends the query as a feature report
  and reads the answer as a feature report (every reply byte then sits one later). There is
  no pause between attempts, so a keyboard that answers zeros at once uses up all ten attempts
  quickly; Lightsmith waits 200 ms between attempts.

K55 RGB PRO XT (`1b1c:1ba1`, family 3):

- START `08 0D 00 01` is sent once at open and never stopped; frames are a bare block write.
- The first block-write report is `08 06 00 9B 01` (byte 3 = `0x00`, not `0x01`), bytes 8 to 11
  zero, colour data from byte 12; the six continuation reports are `08 07 00` with data from
  byte 4. Upstream copies 8 bytes past its 411-byte colour bank into the last report;
  Lightsmith sends zeros there.
- Upstream reads no reply at all on this keyboard.
- Upstream's "back to hardware" report is `00 01 03 00 01` (byte 1 = `0x00`, not the write
  command `0x08`), which looks like a slip. Lightsmith sends `08 01 03 00 01`, the render-mode
  SET every other Bragi device gets.

Hydro Platinum / Pro XT / Elite (family 7):

- liquidctl reads the low 3 bits of byte 2 as a feature and byte 3 as its sub-command for
  cooling: feature 0 sub-command `0x14` sets pump mode, fan modes, duties and curves; feature
  3 sub-command `0x14` carries the third fan; feature 0 sub-command `0xFF` reads status. The
  lighting set-up tables use commands 1, 2 and 3 with data from byte 3; table 3 shares
  feature 3 but starts with `0x28`, and none of the lighting tables starts with `0x14`. The
  lighting path never needs the cooling report.
- The fourth hardware table sent on close (command 4) is a BGR colour report (a 12-colour
  palette), not a configuration table.
- OpenRGB reads a reply only after the set-up and hardware tables, not after colour reports.
  liquidctl reads after every report and warns when the reply's CRC (bytes 1..64 of the 64-byte
  reply) is not 0. liquidctl sends the set-up tables once after each `initialize`.
- OpenRGB sends only as many colour reports as the LED count needs (one up to 20 LEDs, two up
  to 40, three up to 48). Its sequence counter is an uninitialised `std::atomic` member.
- Upstream matches the coolers on VID:PID only (no interface or usage page).
