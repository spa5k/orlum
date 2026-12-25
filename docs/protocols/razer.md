# Razer protocol notes

Almost every RGB-capable Razer device (keyboards, mice, mousepads, laptop matrices, most accessories, the Seiren Emote microphone) is driven by a single HID **feature-report protocol with a fixed 90-byte packet**: an 8-byte header, 80 argument bytes, an XOR checksum and one reserved byte. Inside that protocol there are two lighting dialects - **standard matrix** (command class `0x03`, ids `0x0A`/`0x0B`) and **extended matrix** (command class `0x0f`, ids `0x02`/`0x03`) - plus a handful of side command classes for device info (`0x00`), DPI (`0x04`), battery (`0x07`) and Blade laptop brightness (`0x0e`). Every device additionally has a per-device **transaction id** (`0x1f`, `0x3f`, `0x9f` or `0xff`), which is the single most important per-model constant. Outside the 90-byte world live: the Chroma Addressable RGB controller (a second, 320-byte feature-report format for ARGB fan/strip channels), the Kraken headset line (three successive output-report protocols with RAM/EEPROM addressing), the Hanbo Chroma AIO, and genuinely legacy or device-specific commands for pre-Chroma hardware. Recommended order of implementation: extended matrix first (covers the majority of devices in the table), standard matrix and one-row "linear" pads second, the ARGB controller and the battery/DPI/polling reads as quick wins; Kraken headsets and the ARGB controller need their own small drivers. Orlum note: the owner's Razer Seiren V3 Mini has **no addressable lighting at all** (only a red/green mute LED), so there is nothing to drive on it beyond exposing mute state via its consumer-control HID interface.

## Sources

Open-source code (local read-only clones under `D:\LightsmithRE\_src\`):

| File | SPDX tag | Used for |
| --- | --- | --- |
| openrazer `driver/razercommon.h` | GPL-2.0-or-later | 90-byte `razer_report` struct, transaction/command id bit unions, status codes, LED ids |
| openrazer `driver/razercommon.c` | GPL-2.0-or-later | USB control-transfer details (SET_REPORT 0x21/0x09 wValue 0x0300), CRC algorithm, response flow, 320-byte ARGB report |
| openrazer `driver/razerchromacommon.c` | GPL-2.0-or-later | every command builder: standard/extended matrix effects, custom frames, DPI, polling, battery, serial, firmware |
| openrazer `driver/razerkbd_driver.c` / `.h` | GPL-2.0-or-later | per-keyboard effect switches, transaction ids, PID macros |
| openrazer `driver/razermouse_driver.c` / `.h` | GPL-2.0-or-later | per-mouse effect switches (mouse-extended `0x03`/`0x0d`, Naga Trinity, Basilisk Mobile specials) |
| openrazer `driver/razeraccessory_driver.c` / `.h` | GPL-2.0-or-later | accessory effects (Base Station, Mouse Dock, Mug, Laptop Stand, case) |
| openrazer `driver/razerkraken_driver.c` / `.h` | GPL-2.0-or-later | Kraken classic report struct, EEPROM/RAM addresses |
| openrazer `daemon/openrazer_daemon/hardware/*.py` | GPL-2.0-or-later | device classes, kinds, USB PIDs |
| openrazer `pylib/openrazer/_fake_driver/*.cfg` | (generated data, GPL-2.0-or-later project) | device names, PIDs, exposed feature lists |
| OpenRGB `Controllers/RazerController/RazerDevices.cpp` | GPL-2.0-or-later | per-device matrix type, transaction id, matrix rows/cols (202 devices) |
| OpenRGB `Controllers/RazerController/RazerDevices.h` | GPL-2.0-or-later | PID macros, `razer_device` struct |
| OpenRGB `Controllers/RazerController/RazerControllerDetect.cpp` | GPL-2.0-or-later | per-PID HID interface / usage page / usage of the control interface (209 detectors) |
| OpenRGB `Controllers/RazerController/RazerController/RazerController.cpp` / `.h` | GPL-2.0-or-later | hidapi `hid_send_feature_report`/`hid_get_feature_report` usage, CRC, keepalive thread, ARGB report builder, response polling |
| OpenRGB `Controllers/RazerController/RazerController/RGBController_Razer.cpp` / `.h`, `RGBController_RazerAddressable.cpp` / `.h` | GPL-2.0-or-later | matrix zone mapping, ARGB controller zones |
| OpenRGB `Controllers/RazerController/RazerKrakenController.cpp`/`.h`, `RGBController_RazerKraken*` | GPL-2.0-or-later | Kraken classic/V3/V4 report formats |
| OpenRGB `Controllers/RazerController/RazerHanboController.cpp`/`.h` | GPL-2.0-or-later | Hanbo Chroma AIO reports |
| OpenRGB `Controllers/RazerController/RazerDeviceGuard.cpp`/`.h` | GPL-2.0-or-later | exclusive-access guard (not protocol) |

All OpenRGB RazerController files carry `SPDX-License-Identifier: GPL-2.0-or-later` (none are GPL-2.0-only or untagged), so Orlum may port from any of them. All OpenRazer driver files are GPL-2.0-or-later as well.

Web sources:

- OpenRazer repository: https://github.com/openrazer/openrazer (issue #2652 requesting Seiren V3 Mini Pro 1532:056a support, closed as duplicate - no Seiren support exists in OpenRazer).
- OpenRGB repository: https://gitlab.com/CalcProgrammer1/OpenRGB
- linux-hardware.org device entry for the Seiren V3 Mini: https://linux-hardware.org/?id=usb%3A1532-056a (confirms 1532:056a, USB audio class).
- Razer Seiren V3 Mini product page: https://www.razer.com/streaming-microphones/razer-seiren-v3-mini (LED status indicator, red = muted, green = active; no RGB zone).
- LanOC review of Seiren V3 Chroma and Mini: https://lanoc.org/review/audio/razer-seiren-v3-chroma-and-mini (Mini spec table: lighting = "LED Indicator (for Mute/Un-mute)"; Chroma model is the V3 Chroma).
- yterry/razer-seiren-macos (MIT): https://github.com/yterry/razer-seiren-macos - independent macOS app; drives the Seiren V3 Pro 12-LED Chroma ring over HID and explicitly states the V3 Mini has no Chroma zone (lighting menu hidden for the Mini).
- SignalRGB supported devices: https://signalrgb.com/devices/ - lists Razer Seiren V3 and Seiren V3 Chroma microphones; the Mini is not listed.
- Razer Chroma SDK REST documentation: https://assets.razerzone.com/dev_portal/REST/html/index.html and https://assets.razerzone.com/dev_portal/REST/html/md__r_e_s_t_external_01_init.html
- Razer Chroma SDK C++ documentation (package contents, LoadLibrary/GetProcAddress model): https://assets.razerzone.com/dev_portal/docs/index.html and https://assets.razerzone.com/dev_portal/C++/en/index.html
- RzChromaSDK.h export list: https://assets.razerzone.com/dev_portal/docs/_rz_chroma_s_d_k_8h_source.html and https://assets.razerzone.com/dev_portal/C++/en/_rz_chroma_s_d_k_8h.html
- Razer Chroma SDK changelog (SDK 3.00 Synapse integration): https://developer.razer.com/works-with-chroma/chroma-sdk-changelog/
- Razer "Works With Chroma" setup guide (distribution via Chroma Workshop): https://developer.razer.com/works-with-chroma/setting-up/

## Device table

312 rows (311 PIDs from the OpenRazer/OpenRGB union plus the owner's Seiren V3 Mini). Transport column: "HID feature 90 B" = the 90-byte feature-report protocol described below; `iface` values quoted in the protocol-family section are per-device and shown in `D:\LightsmithRE\razer\razer_devices_full.tsv` (201 rows carry interface/usage data from OpenRGB detectors). Transaction ids per device are also in that file.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Razer Orochi 2011 | mouse | 1532:0013 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga | mouse | 1532:0015 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder 3.5G | mouse | 1532:0016 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga Epic | mouse | 1532:001f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Abyssus 1800 | mouse | 1532:0020 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Mamba 2012 (Wired) | mouse | 1532:0024 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Mamba 2012 (Wireless) | mouse | 1532:0025 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer DeathAdder 3.5G Black | mouse | 1532:0029 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga 2012 | mouse | 1532:002e | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Imperator 2012 | mouse | 1532:002f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Ouroboros | mouse | 1532:0032 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Taipan | mouse | 1532:0034 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Naga Hex (Red) | mouse | 1532:0036 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder 2013 | mouse | 1532:0037 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder 1800 | mouse | 1532:0038 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Orochi 2013 | mouse | 1532:0039 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Naga Epic Chroma | mouse | 1532:003e | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Naga Epic Chroma Dock | other | 1532:003f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Naga 2014 | mouse | 1532:0040 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Naga Hex | mouse | 1532:0041 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Abyssus 2014 | mouse | 1532:0042 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder Chroma | mouse | 1532:0043 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Mamba (Wired) | mouse | 1532:0044 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Mamba (Wireless) | mouse | 1532:0045 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Mamba Tournament Edition | mouse | 1532:0046 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Orochi (Wired) | mouse | 1532:0048 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Diamondback Chroma | mouse | 1532:004c | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer DeathAdder 2000 | mouse | 1532:004f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Naga Hex V2 | mouse | 1532:0050 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Naga Chroma | mouse | 1532:0053 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer DeathAdder 3500 | mouse | 1532:0054 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Lancehead (Wired) | mouse | 1532:0059 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Lancehead (Wireless) | mouse | 1532:005a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Abyssus V2 | mouse | 1532:005b | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder Elite | mouse | 1532:005c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Abyssus 2000 | mouse | 1532:005e | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer DeathAdder 2000 | mouse | 1532:005f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Lancehead Tournament Edition | mouse | 1532:0060 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Atheris (Receiver) | mouse | 1532:0062 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Basilisk | mouse | 1532:0064 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk Essential | mouse | 1532:0065 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga Trinity | mouse | 1532:0067 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Firefly Hyperflux | mousepad | 1532:0068 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mamba Hyperflux (Wired) | mouse | 1532:0069 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Abyssus Elite (D.Va Edition) | mouse | 1532:006a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Abyssus Essential | mouse | 1532:006b | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mamba Elite | mouse | 1532:006c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder Essential | mouse | 1532:006e | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Lancehead Wireless (Receiver) | mouse | 1532:006f | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Lancehead Wireless (Wired) | mouse | 1532:0070 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder Essential (White Edition) | mouse | 1532:0071 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mamba Wireless (Receiver) | mouse | 1532:0072 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mamba Wireless (Wired) | mouse | 1532:0073 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Pro Click (Receiver) | mouse | 1532:0077 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper | mouse | 1532:0078 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Viper Ultimate (Wired) | mouse | 1532:007a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Viper Ultimate (Wireless) | mouse | 1532:007b | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder V2 Pro (Wired) | mouse | 1532:007c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder V2 Pro (Wireless) | mouse | 1532:007d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mouse Dock | other | 1532:007e | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Pro Click (Wired) | mouse | 1532:0080 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Basilisk X HyperSpeed | mouse | 1532:0083 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V2 | mouse | 1532:0084 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V2 | mouse | 1532:0085 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk Ultimate (Wired) | mouse | 1532:0086 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk Ultimate (Receiver) | mouse | 1532:0088 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Viper Mini | mouse | 1532:008a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder V2 Mini | mouse | 1532:008c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga Left-Handed Edition 2020 | mouse | 1532:008d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga Pro (Wired) | mouse | 1532:008f | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga Pro (Wireless) | mouse | 1532:0090 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Viper 8KHz | mouse | 1532:0091 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga Classic | mouse | 1532:0093 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Orochi V2 (Receiver) | mouse | 1532:0094 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Orochi V2 (Bluetooth) | mouse | 1532:0095 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga X | mouse | 1532:0096 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer DeathAdder Essential (2021) | mouse | 1532:0098 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 | mouse | 1532:0099 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Pro Click Mini (Receiver) | mouse | 1532:009a | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V2 X HyperSpeed | mouse | 1532:009c | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper Mini Signature Edition (Wired) | mouse | 1532:009e | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper Mini Signature Edition (Wireless) | mouse | 1532:009f | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V2 Lite | mouse | 1532:00a1 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Cobra | mouse | 1532:00a3 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Mouse Dock Pro | other | 1532:00a4 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Viper V2 Pro (Wired) | mouse | 1532:00a5 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V2 Pro (Wireless) | mouse | 1532:00a6 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga V2 Pro (Wired) | mouse | 1532:00a7 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Naga V2 Pro (Wireless) | mouse | 1532:00a8 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro (Wired) | mouse | 1532:00aa | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro (Wireless) | mouse | 1532:00ab | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro (Bluetooth) | mouse | 1532:00ac | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Cobra Pro (Wired) | mouse | 1532:00af | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Cobra Pro (Wireless) | mouse | 1532:00b0 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder V3 | mouse | 1532:00b2 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer HyperPolling Wireless Dongle | mouse | 1532:00b3 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga V2 HyperSpeed (Receiver) | mouse | 1532:00b4 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 Pro (Wired) | mouse | 1532:00b6 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 Pro (Wireless) | mouse | 1532:00b7 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V3 HyperSpeed | mouse | 1532:00b8 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Basilisk V3 X HyperSpeed | mouse | 1532:00b9 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathAdder V4 Pro (Wired) | mouse | 1532:00be | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V4 Pro (Wireless) | mouse | 1532:00bf | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V3 Pro (Wired) | mouse | 1532:00c0 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V3 Pro (Wireless) | mouse | 1532:00c1 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 Pro (Wired) | mouse | 1532:00c2 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 Pro (Wireless) | mouse | 1532:00c3 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 HyperSpeed (Wired) | mouse | 1532:00c4 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer DeathAdder V3 HyperSpeed (Wireless) | mouse | 1532:00c5 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Pro Click V2 Vertical Edition (Wired) | mouse | 1532:00c7 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Pro Click V2 Vertical Edition (Wireless) | mouse | 1532:00c8 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Basilisk V3 35K | mouse | 1532:00cb | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro 35K (Wired) | mouse | 1532:00cc | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro 35K (Wireless) | mouse | 1532:00cd | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Pro Click V2 (Wired) | mouse | 1532:00d0 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Pro Click V2 (Wireless) | mouse | 1532:00d1 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Basilisk Mobile (Wired) | mouse | 1532:00d3 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Basilisk Mobile (Receiver) | mouse | 1532:00d4 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Basilisk V3 Pro 35K Phantom Green Edition (Wired) | mouse | 1532:00d6 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro 35K Phantom Green Edition (Wireless) | mouse | 1532:00d7 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Basilisk V3 Pro 35K Phantom Green Edition (Bluetooth) | mouse | 1532:00d8 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Cobra HyperSpeed (Wired) | mouse | 1532:00da | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Cobra HyperSpeed (Wireless) | mouse | 1532:00db | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Viper V3 Pro SE (Wired) | mouse | 1532:00de | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V3 Pro SE (Wireless) | mouse | 1532:00df | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Orochi V2 2026 (Receiver) | mouse | 1532:00e0 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Basilisk V4 Pro (Wired) | mouse | 1532:00e2 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Basilisk V4 Pro (Wireless) | mouse | 1532:00e3 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Viper V4 Pro (Wired) | mouse | 1532:00e5 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Viper V4 Pro (Wireless) | mouse | 1532:00e6 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Naga Pro V3 (Wired) | mouse | 1532:00e7 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Naga Pro V3 (Wireless) | mouse | 1532:00e8 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Mouse Dock V2 Pro | other | 1532:00f1 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow Ultimate 2012 | keyboard | 1532:010d | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow Stealth Edition | keyboard | 1532:010e | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Anansi | keyboard | 1532:010f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Nostromo | keyboard | 1532:0111 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Orbweaver | keyboard | 1532:0113 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Deathstalker (Essential) | keyboard | 1532:0118 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow Ultimate 2013 | keyboard | 1532:011a | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow Stealth | keyboard | 1532:011b | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow Tournament Edition 2014 | keyboard | 1532:011c | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Tartarus | keyboard | 1532:0201 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Deathstalker Expert | keyboard | 1532:0202 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow Chroma | keyboard | 1532:0203 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer DeathStalker Chroma | keyboard | 1532:0204 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Stealth | keyboard | 1532:0205 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Orbweaver Chroma | other | 1532:0207 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Tartarus Chroma | other | 1532:0208 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow Chroma Tournament Edition | keyboard | 1532:0209 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Stealth (QHD) | keyboard | 1532:020f | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Pro (Late 2016) | keyboard | 1532:0210 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow Chroma (Overwatch) | keyboard | 1532:0211 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow Ultimate 2016 | keyboard | 1532:0214 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Core | gpu | 1532:0215 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow X Chroma | keyboard | 1532:0216 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow X Ultimate | keyboard | 1532:0217 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow X Chroma Tournament Edition | keyboard | 1532:021a | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Ornata Chroma | keyboard | 1532:021e | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata | keyboard | 1532:021f | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Blade Stealth (Late 2016) | keyboard | 1532:0220 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow Chroma V2 | keyboard | 1532:0221 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade (Late 2016) | keyboard | 1532:0224 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Pro (2017) | keyboard | 1532:0225 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Huntsman Elite | keyboard | 1532:0226 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman | keyboard | 1532:0227 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow Elite | keyboard | 1532:0228 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Cynosa Chroma | keyboard | 1532:022a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Tartarus V2 | other | 1532:022b | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Cynosa Chroma Pro | keyboard | 1532:022c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Blade Stealth (Mid 2017) | keyboard | 1532:022d | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Pro FullHD (2017) | keyboard | 1532:022f | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Stealth (Late 2017) | keyboard | 1532:0232 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 (2018) | keyboard | 1532:0233 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Pro (2019) | keyboard | 1532:0234 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow Lite | keyboard | 1532:0235 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer BlackWidow Essential | keyboard | 1532:0237 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade Stealth (2019) | keyboard | 1532:0239 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 (2019) Advanced | keyboard | 1532:023a | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 (2018) Base Model | keyboard | 1532:023b | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Cynosa Lite | keyboard | 1532:023f | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 (2018) Mercury | keyboard | 1532:0240 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow 2019 | keyboard | 1532:0241 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman Tournament Edition | keyboard | 1532:0243 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Tartarus Pro | other | 1532:0244 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 (Mid 2019) Mercury White | keyboard | 1532:0245 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 (2019) Base Model | keyboard | 1532:0246 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Stealth (Late 2019) | keyboard | 1532:024a | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Advanced (Late 2019) | keyboard | 1532:024b | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade Pro (Late 2019) | keyboard | 1532:024c | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 Studio Edition (2019) | keyboard | 1532:024d | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow V3 | keyboard | 1532:024e | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade Stealth (Early 2020) | keyboard | 1532:0252 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 Advanced (2020) | keyboard | 1532:0253 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 Base (Early 2020) | keyboard | 1532:0255 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade Pro (Early 2020) | keyboard | 1532:0256 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Huntsman Mini | keyboard | 1532:0257 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V3 Mini HyperSpeed (Wired) | keyboard | 1532:0258 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade Stealth (Late 2020) | keyboard | 1532:0259 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow V3 Pro (Wired) | keyboard | 1532:025a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V3 Pro (Bluetooth) | keyboard | 1532:025b | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer BlackWidow V3 Pro (Wireless) | keyboard | 1532:025c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata V2 | keyboard | 1532:025d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Cynosa V2 | keyboard | 1532:025e | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman V2 Analog | keyboard | 1532:0266 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 Base (Late 2020) | keyboard | 1532:0268 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Huntsman Mini (JP) | keyboard | 1532:0269 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Book 13 (2020) | keyboard | 1532:026a | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Huntsman V2 Tenkeyless | keyboard | 1532:026b | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman V2 | keyboard | 1532:026c | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 Advanced (Early 2021) | keyboard | 1532:026d | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 17 Pro (Early 2021) | keyboard | 1532:026e | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 15 Base (Early 2021) | keyboard | 1532:026f | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 14 (2021) | keyboard | 1532:0270 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow V3 Mini HyperSpeed (Wireless) | keyboard | 1532:0271 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 Advanced (Mid 2021) | keyboard | 1532:0276 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 17 Pro (Mid 2021) | keyboard | 1532:0279 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 Base (2022) | keyboard | 1532:027a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman Mini Analog | keyboard | 1532:0282 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 | keyboard | 1532:0287 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 15 Advanced (Early 2022) | keyboard | 1532:028a | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 17 (2022) | keyboard | 1532:028b | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 14 (2022) | keyboard | 1532:028c | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 Pro | keyboard | 1532:028d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata V3 | keyboard | 1532:028f | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathStalker V2 Pro (Wireless) | keyboard | 1532:0290 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathStalker V2 Pro (Wired) | keyboard | 1532:0292 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 X | keyboard | 1532:0293 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata V3 X | keyboard | 1532:0294 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathStalker V2 | keyboard | 1532:0295 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathStalker V2 Pro TKL (Wireless) | keyboard | 1532:0296 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer DeathStalker V2 Pro TKL (Wired) | keyboard | 1532:0298 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 14 (2023) | keyboard | 1532:029d | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Blade 15 (2023) | keyboard | 1532:029e | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 16 (2023) | keyboard | 1532:029f | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 18 (2023) | keyboard | 1532:02a0 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Ornata V3 | keyboard | 1532:02a1 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata V3 X | keyboard | 1532:02a2 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Ornata V3 Tenkeyless | keyboard | 1532:02a3 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 75%% | keyboard | 1532:02a5 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman V3 Pro | keyboard | 1532:02a6 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman V3 Pro TKL | keyboard | 1532:02a7 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Huntsman V3 Pro Mini | keyboard | 1532:02b0 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Blackwidow V4 Pro 75% (Wired) | keyboard | 1532:02b3 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Blackwidow V4 Pro 75% (Wireless) | keyboard | 1532:02b4 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Blade 14 (2024) | keyboard | 1532:02b6 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 18 (2024) | keyboard | 1532:02b8 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer BlackWidow V4 Mini HyperSpeed (Wired) | keyboard | 1532:02b9 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer BlackWidow V4 Mini HyperSpeed (Wireless) | keyboard | 1532:02ba | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Blade 14 (2025) | keyboard | 1532:02c5 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 16 (2025) | keyboard | 1532:02c6 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 18 (2025) | keyboard | 1532:02c7 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Joro | keyboard | 1532:02cd | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Huntsman V3 Pro 8KHz | keyboard | 1532:02cf | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer BlackWidow V4 Low-profile Tenkeyless HyperSpeed (Wireless) | keyboard | 1532:02d2 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 Low-profile Tenkeyless HyperSpeed (Wired) | keyboard | 1532:02d4 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 Tenkeyless HyperSpeed (Wireless) | keyboard | 1532:02d5 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer BlackWidow V4 Tenkeyless HyperSpeed (Wired) | keyboard | 1532:02d7 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Blade 16 (2026) | keyboard | 1532:02e0 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Blade 18 (2026) | keyboard | 1532:02e1 | HID feature 90 B | chroma-standard (0x03) | OpenRazer |
| Razer Reclusa X Mini 65%% | keyboard | 1532:02e3 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Huntsman V3 HE Magnetic Mini | keyboard | 1532:02e4 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Huntsman V3 HE Magnetic Tenkeyless 8KHz | keyboard | 1532:02ea | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Kraken 7.1 | headset | 1532:0501 | HID output report 0x04/0x05 (iface 3, upage 000c) | kraken-classic (EEPROM/RAM) | OpenRazer |
| Razer Kraken 7.1 Chroma | headset | 1532:0504 | HID output report 0x04/0x05 (iface 3, upage 000c) | kraken-classic (EEPROM/RAM) | OpenRazer+OpenRGB |
| Razer Kraken 7.1 | headset | 1532:0506 | HID output report 0x04/0x05 (iface 3, upage 000c) | kraken-classic (EEPROM/RAM) | OpenRazer |
| Razer Kraken 7.1 V2 | headset | 1532:0510 | HID output report 0x04/0x05 (iface 3, upage 000c) | kraken-classic (EEPROM/RAM) | OpenRazer+OpenRGB |
| Razer Nommo Chroma | speaker | 1532:0517 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Nommo Pro | speaker | 1532:0518 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Kraken Tournament Edition | headset | 1532:0520 | HID feature 90 B | chroma (device-specific cmds) | OpenRazer |
| Razer Kraken Ultimate | headset | 1532:0527 | HID output report 0x04/0x05 (iface 3, upage 000c) | kraken-classic (EEPROM/RAM) | OpenRazer+OpenRGB |
| Razer Leviathan V2 | speaker | 1532:0532 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Kraken V3 HyperSense | headset | 1532:0533 | HID output report 0x40 (iface 3, upage 000c) | kraken-v3 | OpenRGB |
| Razer Kraken V3 X | headset | 1532:0537 | HID output report 0x40 (iface 3, upage 000c) | kraken-v3 | OpenRGB |
| Razer Kraken V3 | headset | 1532:0549 | HID output report 0x40 (iface 3, upage 000c) | kraken-v3 | OpenRGB |
| Razer Leviathan V2 X | speaker | 1532:054a | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Kraken Kitty V2 Pro | headset | 1532:0554 | HID output report 0x40 (iface 3, upage 000c) | kraken-v3 | OpenRGB |
| Razer Kraken Kitty V2 | headset | 1532:0560 | HID output report 0x40 (iface 3, upage 000c) | kraken-v3 | OpenRazer+OpenRGB |
| Razer Kraken V4 (Wired) | headset | 1532:056b | HID in/out report 0x02 (iface 5, upage ff14) | kraken-v4 | OpenRGB |
| Razer Kraken V4 (Wireless) | headset | 1532:056c | HID in/out report 0x02 (iface 5, upage ff14) | kraken-v4 | OpenRGB |
| Razer Kraken Kitty V3 Pro (Wired) | headset | 1532:0587 | HID in/out report 0x02 (iface 5, upage ff14) | kraken-v4 | OpenRGB |
| Razer Kraken Kitty V3 Pro (Wireless) | headset | 1532:0588 | HID in/out report 0x02 (iface 5, upage ff14) | kraken-v4 | OpenRGB |
| Razer BlackWidow V3 Tenkeyless | keyboard | 1532:0a24 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Firefly | mousepad | 1532:0c00 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Goliathus | mousepad | 1532:0c01 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Goliathus Extended | mousepad | 1532:0c02 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Firefly V2 | mousepad | 1532:0c04 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Strider Chroma | mousepad | 1532:0c05 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Goliathus Chroma 3XL | mousepad | 1532:0c06 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Firefly V2 Pro | mousepad | 1532:0c08 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Tiamat 7.1 V2 | headset | 1532:0f03 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Chroma Mug Holder | other | 1532:0f07 | HID feature 90 B | chroma-standard (0x03) | OpenRazer+OpenRGB |
| Razer Base Station Chroma | other | 1532:0f08 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Chroma HDK | other | 1532:0f09 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Laptop Stand Chroma | other | 1532:0f0d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Chroma PC Case Lighting Kit | other | 1532:0f0e | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Raptor 27 | other | 1532:0f12 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Lian Li O11 Dynamic - Razer Edition | other | 1532:0f13 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Tomahawk ATX | other | 1532:0f17 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Kraken Kitty Edition | headset | 1532:0f19 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Core X Chroma | gpu | 1532:0f1a | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Seiren Emote | microphone | 1532:0f1b | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Mouse Bungee V3 Chroma | mouse | 1532:0f1d | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Chroma Addressable RGB Controller | other | 1532:0f1f | HID feature 90 B (iface 0) + 320 B (iface 1) | chroma-argb (addressable) | OpenRazer+OpenRGB |
| Razer Base Station V2 Chroma | other | 1532:0f20 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Thunderbolt 4 Dock Chroma | other | 1532:0f21 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Charging Pad Chroma | other | 1532:0f26 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Raptor 27 (165Hz) | other | 1532:0f28 | HID feature 90 B | chroma-extended (0x0f) | OpenRazer |
| Razer Laptop Stand Chroma V2 | other | 1532:0f2b | HID feature 90 B | chroma-extended (0x0f) | OpenRazer+OpenRGB |
| Razer Hanbo Chroma | cooler | 1532:0f35 | HID feature 90 B (iface 0) + Hanbo report (upage ff00) | hanbo chroma | OpenRGB |
| Razer Thunderbolt 5 Dock Chroma | other | 1532:0f52 | HID feature 90 B | chroma-extended (0x0f) | OpenRGB |
| Razer Seiren V3 Mini | microphone | 1532:056a | HID consumer control (iface 2, upage 000c usage 0001) | none - mute LED only, no Chroma zone | Razer spec + linux-hardware.org |

## Protocol families

### 1. Chroma 90-byte feature-report protocol (main family)

Transport: **HID feature report**, report id `0x00`, exactly **90 bytes**, both for sending and reading responses.

- Windows: open the device's control interface, `HidD_SetFeature()` / `HidD_GetFeature()` with a 90-byte buffer whose first byte is report id `0x00`. OpenRGB uses hidapi `hid_send_feature_report` / `hid_get_feature_report` on the full 90-byte struct.
- Linux/OpenRazer under the hood: USB class control transfer - SET_REPORT `bmRequestType 0x21, bRequest 0x09, wValue 0x0300` (feature, report id 0), `wIndex` = interface number; response GET_REPORT `0xA1, 0x01, 0x0300` on the same or another interface index. On Windows the HID feature-report API is equivalent.
- Interface number of the control interface varies by device family (from OpenRGB's per-PID detectors): keyboards usually interface **2** (usage page `0x0001` usage `0x0002`), BlackWidow V3 generation uses interface **3** with usage page `0x000c` usage `0x0001` (consumer); mice usually interface **0** (`0x0001`/`0x0002`), Basilisk V3 generation uses interface **3** (`0x000c`/`0x0001`); mousepads and most accessories interface **0**; Kraken Kitty headsets interface **1**; Blade laptops interface **2**. Full per-PID list in `razer_devices_full.tsv` (iface/upage/usage columns). A detector should match VID+PID and accept the listed interface, falling back to "any interface with the listed usage".

Packet layout (`razer_report`, 90 bytes):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | status | `0x00` new command (host->dev); `0x01` busy, `0x02` successful, `0x03` failure, `0x04` timeout, `0x05` not supported (dev->host) |
| 1 | 1 | transaction id | bit-packed: bits 0-2 device index, bits 3-7 transaction number; devices use one of `0x1f`, `0x3f`, `0x9f`, `0xff` (per-device; wireless versions often differ from wired, e.g. BlackWidow V3 Pro wired `0x3f` / wireless `0x9f`) |
| 2 | 2 | remaining packets | big-endian, `0x0000` for single-packet commands |
| 4 | 1 | protocol type | always `0x00` |
| 5 | 1 | data size | number of meaningful argument bytes, max 80 (0x50) |
| 6 | 1 | command class | see command table below |
| 7 | 1 | command id | bit 0 = direction (0 host->device, 1 device->host), bits 1-7 command |
| 8 | 80 | arguments | command payload, `data_size` bytes meaningful |
| 88 | 1 | CRC | XOR of bytes 2 through 87 inclusive (start at offset 2, end before offset 88), plain overflow XOR, no table |
| 89 | 1 | reserved | `0x00` |

Colour byte order is **RGB** (red, green, blue) everywhere in this protocol.

Per-device constants (all extracted into `razer_devices_full.tsv`): transaction id, matrix rows x cols (OpenRGB lists 189 devices with dimensions; keyboards are up to 6 rows x 22 columns, mice are 1 row x 1-20 columns, pads 1 x 15-19, Blade laptops 6 x 16-21, Seiren Emote 4 x 16), and whether the device uses standard (`0x03`) or extended (`0x0f`) matrix commands. Of the 311 devices, 162 use extended matrix commands, 104 use standard class `0x03` commands (mostly legacy mice zone LEDs and older keyboards), and 45 are handled by genuinely device-specific commands (pre-Chroma hardware, Orochi 2011, etc.).

Command classes and ids (all "get" ids are the "set" id with bit 7 set):

| Class | Set id | Get id | Meaning | Arguments |
| --- | --- | --- | --- | --- |
| `0x00` | `0x04` | `0x84` | device mode | args[0]: `0x00` normal / `0x03` driver mode (`0x02` is a factory test mode - never send) |
| `0x00` | `0x05` | `0x85` | polling rate (old) | args[0]: `0x01`=1000 Hz, `0x02`=500, `0x08`=125 |
| `0x00` | `0x40` | `0xc0` | polling rate (new, up to 8 kHz) | args[0]: `0x00` then once `0x01` (varstore quirk), args[1]: `0x01`=8000, `0x02`=4000, `0x04`=2000, `0x08`=1000, `0x10`=500, `0x20`=250, `0x40`=125 Hz |
| `0x00` | - | `0x81` | firmware version (2 B) | version bytes in args |
| `0x00` | - | `0x82` | serial (data size `0x16`) | 22-byte string in args |
| `0x03` | `0x00` | `0x80` | LED state (on/off) | args: varstore, led id, `0x01`/`0x00` |
| `0x03` | `0x01` | `0x81` | LED RGB (zone static colour) | args: varstore, led id, R, G, B (data size 5) |
| `0x03` | `0x02` | `0x82` | LED classic effect | args: varstore, led id, effect `0x00` static / `0x01` blinking / `0x02` breathing / `0x04` spectrum |
| `0x03` | `0x03` | `0x83` | LED brightness | args: varstore, led id, brightness |
| `0x03` | `0x0a` | `0x8a` | matrix effect | args[0]=effect: `0x00` none, `0x01` wave (+args[1] dir `1..2`), `0x02` reactive (+args[1] speed `1..4`, args[2..4] RGB), `0x03` breathing (+type/RGB), `0x04` spectrum, `0x05` **custom frame**, `0x06` static (+args[1..3] RGB), `0x19` starlight (+type/speed/RGB) |
| `0x03` | `0x0b` | - | custom frame row (standard) | data size `0x46`: args[0]=`0xff` frame id, args[1]=row index, args[2]=start col, args[3]=stop col (inclusive), args[4..] RGB triplets |
| `0x03` | `0x0c` | - | one-row custom frame (linear pads, e.g. Firefly) | data size `0x32`: args[0]=start col, args[1]=stop col, args[2..] up to 15 RGB triplets |
| `0x03` | `0x0d` | - | mouse "extended" matrix effect (still class `0x03`) | args: varstore, led id, effect, +RGB for static/breathing variants |
| `0x04` | `0x05` | `0x85` | DPI X/Y | data size 7: args[0]=varstore, args[1..2]=dpi_x big-endian, args[3..4]=dpi_y BE, args[5..6]=`0x00`; range 100..50000 |
| `0x04` | `0x01` | `0x81` | DPI (single-byte legacy) | data size 3: args[0]=dpi_x byte, args[1]=dpi_y byte, args[2]=`0x00` |
| `0x04` | `0x06` | `0x86` | DPI stages | data size `0x26`: args[0]=varstore, args[1]=active stage, args[2]=count, then per stage 6 B: stage no, x hi, x lo, y hi, y lo, `0x00`, `0x00` |
| `0x07` | - | `0x80` | battery level | get, data size 2; level 0-255 in args[1] |
| `0x07` | - | `0x84` | charging status | get, data size 2; args[1]: `0x00` discharging, `0x01` charging |
| `0x07` | `0x03` | `0x83` | idle time (power save) | seconds, 60-900 |
| `0x0e` | `0x04` | `0x84` | Blade laptop brightness | data size 2: args[0]=`0x01`, args[1]=brightness |
| `0x0f` | `0x02` | `0x82` | extended matrix effect | args[0]=varstore, args[1]=led id, args[2]=effect: `0x00` none, `0x01` static (data size `0x09`; args[5]=`0x01`, args[6..8] RGB), `0x02` wave (+args[3] dir, args[4]=`0x28` speed), `0x03` breathing, `0x04` spectrum, `0x05` reactive, `0x07` starlight, `0x08` **custom frame** (data size `0x0c`, args `00 00 08 ...`) |
| `0x0f` | `0x03` | - | custom frame row (extended) | data size `0x47`: args[0..1] unused `0x00`, args[2]=row, args[3]=start col, args[4]=stop col (inclusive), args[5..] RGB. Exception: Mamba Elite requires data size = row length + 5 instead of `0x47` |

LED ids used in the varstore/led-id commands: `0x00` main/zero, `0x01` scroll wheel, `0x03` battery, `0x04` logo, `0x05` backlight, `0x07` macro, `0x08` game mode, `0x0f` docked, `0x10` right side, `0x11` left side, `0x1a`-`0x1f` ARGB channels 1-6, `0x20` charging, `0x21` fast charging, `0x22` fully charged.

The first argument byte of most commands is a storage selector: `0x00` = NOSTORE (apply now, do not persist) or `0x01` = VARSTORE (save into the device's onboard profile storage). **Orlum should always send `0x00`** - OpenRGB does exactly this (`RAZER_STORAGE_NO_SAVE`) - because `0x01` persists the effect in device storage (the closest thing to a flash write in this protocol; the only true EEPROM writes are in the Kraken family below).

Response matching: read a 90-byte report and accept it when transaction id, command class and command id match the request and status is neither `0x00` (new) nor `0x01` (busy). Devices behind wireless receivers (e.g. Mouse Dock Pro) report busy while relaying; OpenRGB polls the response for up to ~100 ms (50 x 2 ms). OpenRazer inserts a short sleep (`wait` per message) between control transfers.

Sequences:

(a) **One static colour for the whole device**

- Extended-matrix device (e.g. Huntsman Mini, transaction `0x3f`): send `0x0f 0x02`, data size `0x09`, args = `[varstore=0x00, led=0x05 (backlight), 0x01, 0x00, 0x00, 0x01, R, G, B]`.
- Standard-matrix device (e.g. BlackWidow Chroma, transaction `0x1f` or `0xff`): send `0x03 0x0a`, data size `0x04`, args = `[0x06, R, G, B]`.
- Zone-only device (legacy mouse logo/scroll): per zone send `0x03 0x01`, data size 5, args = `[varstore, led id, R, G, B]`.
- Mice with the mouse-extended dialect (class `0x03` id `0x0d`): send the static variant of the mouse-extended effect command with the RGB in the argument tail.

(b) **Per-LED "direct" colours (custom frame)**

1. Enter custom-frame mode: extended devices send `0x0f 0x02` data size `0x0c` args `[0x00, 0x00, 0x08, 0x00 ...]`; standard devices send `0x03 0x0a` args[0]=`0x05` (some devices also want args[1]=varstore).
2. For each row (rows x cols from the device table): extended devices send `0x0f 0x03` data size `0x47`, args[2]=row, args[3]=start col (`0x00`), args[4]=stop col, args[5..]=RGB triplets; standard devices send `0x03 0x0b` data size `0x46`, args[0]=`0xff`, args[1]=row, args[2]=start, args[3]=stop, args[4..]=RGB. Linear pads use the one-row command `0x03 0x0c`.
3. Frames are applied as sent; no separate "commit" packet exists in the open drivers.

Keep-alive: not needed for the vast majority of devices. OpenRGB runs a keepalive thread only for Blade 14 (2021/2022) laptops, sending a get-device-mode request (`0x00 0x84`, data size 2) every 2.5 s because those devices time out software lighting on their own.

Reading battery / DPI / polling: battery = send get `0x07 0x80` (data size 2), level in response args[1] (0-255); charging = `0x07 0x84`, args[1] 0/1; DPI = `0x04 0x85` (data size 7) with args[0]=varstore, X in response args[1..2], Y in args[3..4] big-endian; polling rate = `0x00 0xc0` (new devices, args[1] code) or `0x00 0x85` (old, args[0] code).

### 2. Chroma Addressable RGB controller (320-byte ARGB reports)

Device: Razer Chroma Addressable RGB Controller 1532:0f1f (also matches the OpenRazer "Chroma ARGB" class; sold as fan/strip controller, up to 6 channels x 80 LEDs; the older Chroma HDK 1532:0f09 is driven as a normal extended-matrix device instead).

Transport: the device exposes two HID interfaces. **Interface 0** carries the ordinary 90-byte feature-report protocol (extended matrix commands, transaction id `0x3f`) used to switch modes and set brightness. **Interface 1** carries a 320-byte feature report for ARGB frame data:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | report id | `0x04` for channels 0-4, `0x84` for channels 5+ |
| 1 | 1 | channel | channel number (written twice) |
| 2 | 1 | channel | (repeat) |
| 3 | 1 | pad | `0x00` |
| 4 | 1 | last index | number of LEDs on the channel - 1 |
| 5 | 315 | colour data | RGB triplets, up to 105 LEDs, byte order RGB |

Channel sizes are configured through an addressable-size report on interface 0 before streaming frames. No CRC on the 320-byte report.

### 3. Kraken classic headsets (EEPROM/RAM addressing)

Devices: Kraken 7.1 (1532:0501 / 0506), Kraken 7.1 Chroma (1532:0504), Kraken 7.1 V2 (1532:0510), Kraken Ultimate (1532:0527).

Transport: HID **output reports** on interface 3, usage page `0x000c` usage `0x0001`. Report id `0x04` for writes, results come back in report id `0x05` input reports. Layout: `report_id, destination, length, addr_h, addr_l, arguments[32]`. Destination `0x20` = read EEPROM, `0x40` = write RAM, `0x00` = read RAM. Lighting lives in RAM/EEPROM registers - LED effect byte at `0x172D` (Kylie generation; bitfield: on/static, single-colour breathing, spectrum, sync, two-/three-colour breathing), custom/static colours at `0x1741...`, custom-effect colour at `0x1189`-`0x118C` (R, G, B, intensity). Wait ~15 ms per write; EEPROM writes persist across power cycles, so Orlum should write RAM only, never EEPROM.

### 4. Kraken V3 headsets

Devices: Kraken Kitty Black Edition V2 (1532:0560), V3 HyperSense (1532:0533), V3 X (1532:0537), V3 (1532:0549), Kitty V2 Pro (1532:0554).

Transport: HID output report id **`0x40`**, interface 3, usage page `0x000c` usage `0x0001`, ~14-byte payload (report id + destination + length + 2 address bytes + 13 argument bytes), `hid_write` only. Per-zone static colours and off/none effects are plain register writes to RAM addresses; no checksum.

### 5. Kraken V4 headsets

Devices: Kraken V4 wired/wireless (1532:056b / 056c), Kraken Kitty V3 Pro wired/wireless (1532:0587 / 0588).

Transport: interface **5**, usage page **`0xff14`** usage `0x0001` (vendor-defined page). Request/response pair with report id `0x02` both ways: `hid_write` the request then `hid_read` the same-sized response. Command/argument layout is a vendor structure (not the 90-byte protocol).

### 6. Hanbo Chroma AIO cooler (1532:0f35)

Transport: the cooler's pump/LED unit sits on interface 0 with usage page **`0xff00`** usage `0x0001`; reports have a small header, report id `0x82` for requests and `0x00` for responses, and 63 argument bytes. The OpenRGB device list also registers it as an extended-matrix LED array (1 row x 70 LEDs across pump + two fan zones, transaction id `0x3f`) on the ordinary 90-byte interface, so both channels are used.

### 7. Microphones

- **Seiren Emote (1532:0f1b)**: ordinary extended-matrix device - 4 rows x 16 columns, transaction id `0x3f`, matched on any interface with usage page `0x000c` usage `0x0001`. Works with the standard 90-byte protocol including custom frames.
- **Seiren V3 Mini (1532:056a) - the owner's device**: per Razer's spec and independent reviews it has **no addressable RGB**: its only light is a fixed red/green mute status LED. The HID interface 2 (usage page `0x000c` usage `0x0001`) is the consumer-control interface for the tap-to-mute sensor and volume commands, not a lighting channel. **No open project drives its lighting** - there is no Chroma zone to drive: OpenRazer has no Seiren support at all (feature request #2652 for 1532:056a was closed as duplicate), OpenRGB only supports the Seiren Emote, SignalRGB supports the Seiren V3 / V3 Chroma but not the Mini, and the MIT-licensed razer-seiren-macos project explicitly hides its lighting feature when a Mini is attached. Recommended Orlum behaviour: list the device (audio), expose mute state via the consumer-control interface if desired, and do not claim lighting control. The lighting-capable siblings (Seiren V3 Chroma) would need fresh protocol work; no open-source implementation exists yet.

### 8. Legacy and device-specific leftovers

Pre-Chroma keyboards (BlackWidow Ultimate 2013/2014 era, 1532:0113-011c...) are single-colour only and are set through older device-specific commands in the `0x03` class (LED state/RGB on the backlight led id with transaction `0xff`). A few odd devices have bespoke packets even inside the 90-byte protocol: Orochi 2011 (own LED command, transaction `0xff`), Naga Trinity (static colour via `0x0f 0x03` data size `0x0e` with effect byte `0x02` and RGB tripled; effects via `0x0f 0x02` size `0x06`-`0x0c`), Basilisk Mobile (similar, size `0x0b`), and Blade keyboards with the `0x0e` brightness class. These need small per-device code paths.

## Vendor software

**Nothing was downloaded** for this brand (vendor-installer download was explicitly deferred; every protocol fact above comes from open-source code, which is the higher-value source here). The following is documented from public vendor materials instead:

- **Razer Synapse 3** (Windows) - the control software. Device database is cloud-backed (profiles in the Razer account), not a local SQLite/JSON file, so there is no local device table to mine.
- **Razer Chroma SDK** - two interfaces:
  - Native DLL `RzChromaSDK64.dll` (32-bit build `RzChromaSDK.dll`), loaded via `LoadLibrary` + `GetProcAddress`. Exports (from the published `RzChromaSDK.h`): `Init` / `InitSDK` (SDK 3.x takes an `APPINFOTYPE`), `UnInit`, `CreateEffect`, `CreateKeyboardEffect`, `CreateMouseEffect`, `CreateHeadsetEffect`, `CreateMousepadEffect`, `CreateKeypadEffect`, `CreateChromaLinkEffect`, `DeleteEffect`, `SetEffect`, `QueryDevice`, `RegisterEventNotification`, `UnregisterEventNotification`. `Init` returns `RZRESULT_SERVICE_NOT_ACTIVE` when the **Razer Chroma SDK service** is not running, so a running Synapse 3 (with the "Chroma Connect" module, SDK 3.00+) is required; since SDK 3.00 game/app effects are only visible while the user is logged into Synapse 3.
  - Local **REST API** on `http://localhost:54235/razer/chromasdk` (an HTTPS twin exists at `https://chromasdk.io:54236/razer/chromasdk`): POST application info, receive a session URI, then PUT effects to the session and heartbeat at least every 15 s. The port is held by Razer's own lighting stack (a kernel-registered HTTP handler), so replacing Synapse with independent software requires stopping Razer's Chroma SDK service first - exactly what the open-chroma project does.
  - Redistribution terms: Razer's EULA grants a "limited, revocable, non-exclusive, non-transferable, non-sublicensable" right for personal non-commercial use and forbids copying/reproducing the software; no separate redistributable licence is published, and apps are distributed through Razer's "Works With Chroma"/Chroma Workshop program instead. Community bindings (Colore, MIT) deliberately ship no Razer binaries and expect the SDK to arrive with Synapse. **Orlum must not redistribute the DLL**; it may `LoadLibrary` it at run time when installed, or preferably speak the REST API, but only when the user actually runs Synapse.
- SignalRGB (closed-source, free tier) supports most current Razer keyboards/mice and the Seiren V3/V3 Chroma via its own plugin system - useful as a compatibility reference, not as a code source.

## Corrections found while writing the packs

A second pass over OpenRazer and OpenRGB while writing `razer_chroma_ext` and
`razer_chroma_std` found these errors in the sections above. Where the two
disagree, this section wins.

- **Report size and id.** On Windows the feature report buffer is 91 bytes (report id plus 90).
  The report id is 0x00, except the Leviathan V2 and V2 X, which use 0x07.
- **BlackWidow V3 Pro wired.** OpenRazer sends frame rows with transaction id 0x1f and the
  effect/apply commands with 0x3f. OpenRGB uses 0x3f for both.
- **Data size "row length + 5".** This is not a Mamba Elite exception. OpenRazer uses it for
  about 15 devices and OpenRGB for all extended-matrix devices.
- **BlackWidow Chroma transaction id.** 0xff in OpenRazer, 0x3f in OpenRGB. Never 0x1f.
- **Standard custom frame.** Both projects send the rows first and the effect second, always
  with `args[1] = 0x00` and data size 2.
- **Firefly, Mamba Chroma/TE, Diamondback, DeathStalker Chroma.** These use the one-row
  command 0x03 0x0c, not the standard matrix command 0x03 0x0b.
- **Transaction-id confidence.** Medium, not high: about 25 devices have different ids in the
  two projects. The packs follow OpenRazer and mark each such device with a comment.
- **Seiren Emote.** The matrix size is unknown; the one public source contradicts itself.

## Mice

72 of the 113 mice have lights; 36 of them got theirs on 2026-12-25. The other 41 have settings
only. How the 36 are lit, in order of preference:

- **Lighting frames** (`razer_chroma_ext.toml`, 23 mice): DeathAdder V2 and Essential, Cobra,
  Cobra Pro, Viper 8KHz, Naga Trinity, X and V2 Pro, Mamba Wireless, Basilisk V3 35K and Mobile,
  Abyssus Essential and others. For some only OpenRGB sends frames; the pack says so.
- **One-row frame** (`razer_chroma_onerow.toml`): Naga Chroma. OpenRazer sends the extended matrix
  frame instead; not settled without hardware.
- **One LED at a time** (`razer_mouse.toml`, 12 mice): Pro Click V2, Cobra HyperSpeed
  (`0x0f 0x02`, effect 1), DeathAdder Chroma, Naga Epic Chroma, Mamba 2012, Abyssus V2
  (`0x03 0x01`, then `0x03 0x02`). Storage 0, so nothing is kept in the mouse.

## Settings

Added by the openspec change `add-logitech-razer-features`. Pointer speed, polling rate, sleep,
low battery warning, scroll wheel (Basilisk V3 family), and on keyboards the polling rate and the
key response of the Huntsman V2. `razer_mouse.toml` has the mice that take no lighting frames
and explains the parameters; the `razer_chroma_*` packs have the same settings for their devices.

| Setting | Read | Write | Stored |
| --- | --- | --- | --- |
| Pointer speed | `0x04 0x85` | `0x04 0x05` `[1, X, Y (BE16)]` | in the mouse |
| Polling rate (1000, 500, 125 Hz) | `0x00 0x85` | `0x00 0x05` `[1, 2 or 8]` | by Orlum |
| Polling rate (up to 8000 Hz) | `0x00 0xc0` | `0x00 0x40` `[storage, code]`; mice twice (0, then 1), keyboards once | by Orlum |
| Sleep | `0x07 0x83` | `0x07 0x03` `[seconds (BE16)]`, 60 to 900 | by Orlum |
| Low battery warning | `0x07 0x81` | `0x07 0x01` `[0x0c to 0x3f]` | by Orlum |
| Wheel mode, acceleration, smart reel | `0x02 0x94`, `0x96`, `0x97` | `0x02 0x14`, `0x16`, `0x17` | by Orlum |
| Key response (typing, gaming) | `0x02 0x82` | `0x02 0x02`, then `0x02 0x15` to store it | in the keyboard |

Every write is confirmed: the answer must have status `0x02` and the same class and command.

**How it was checked.** OpenRazer's own functions (`razermouse_driver.c`, `razerkbd_driver.c`,
`razerchromacommon.c` @ d2ef6275b0a4b8accc30df10993dd0c2ed7f26dd) were compiled with the USB calls
replaced by a recorder and run for every product id. The pack tests compare every setting of every
Razer device (`testdata/razer_settings.txt`), the lighting frame of every keyboard
(`testdata/razer_frames.txt`) and the lights of 25 mice (`testdata/razer_mouse_lights.txt`) with
that recording, byte for byte. This proves Orlum sends what
OpenRazer sends; it does not replace a test on hardware.

**Keyboard matrix sizes.** Where OpenRazer and OpenRGB disagree, the size of OpenRGB's key map is
used, because it was placed LED by LED; the pack says so at the device. Keyboards and laptops only
OpenRazer knows use its size, and the interface its USB index stands for in the devices both know.

Left out: mice whose speed is one byte with its own scale (Naga 2009 to Hex, Abyssus 1800,
DeathAdder 1800 and 2013), mice that cannot be read (DeathAdder 3.5G, Orochi 2011), the Fn row
switch of older Blades (it cannot be read back), the Orbweaver Chroma (no agreed key positions),
and keyboards and Blades with one light for all keys: their only colour command may be stored in
the device.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| 90-byte report layout and CRC (XOR bytes 2-87) | high | stated verbatim in OpenRazer `razercommon.h`/`.c` and reimplemented identically in OpenRGB; two independent projects agree |
| USB feature-report transport on Windows (`hid_send_feature_report`, report id 0) | high | OpenRGB sends exactly this on Windows; OpenRazer's raw control transfer uses the same feature-report selector (wValue `0x0300`) |
| Extended matrix effect/custom-frame command ids (`0x0f 0x02`, `0x0f 0x03`) | high | both projects define identical builders; documented byte examples in OpenRazer comments |
| Standard matrix effect/custom-frame command ids (`0x03 0x0a`, `0x03 0x0b`) | high | same sources; used by both for 2016-era keyboards |
| Mouse-extended effect class `0x03 0x0d` | high | defined in OpenRazer razerchromacommon and used by dozens of mice |
| Per-device transaction ids | high for OpenRazer/OpenRGB-listed devices | extracted mechanically from driver switches (244 PIDs) and OpenRGB device list (202 PIDs); cross-checked where both exist |
| Matrix rows x cols per device | high | read directly from OpenRGB `RazerDevices.cpp` (189 devices with dimensions) |
| Mamba Elite needs data size = row length + 5 | medium | single comment + code path in OpenRazer; untested |
| Kraken classic RAM/EEPROM addresses | medium | from OpenRazer kraken driver comments; addresses are generation-specific ("Kylie" vs others) |
| Kraken V3 report id `0x40` / V4 interface 5 page `0xff14` | high | OpenRGB controllers use exactly these on Windows via hidapi |
| ARGB controller 320-byte report / two interfaces | high | OpenRGB `razer_argb_report` struct, interface split documented in its detector |
| Battery `0x07 0x80` / charging `0x07 0x84` / DPI `0x04 0x85` / polling `0x00 0xc0` | high | defined once in razerchromacommon, used by both projects |
| Keepalive only needed for Blade 14 2021/2022 | medium | OpenRGB code special-cases exactly those PIDs; other devices may also time out but are not special-cased |
| Seiren V3 Mini has no addressable lighting | high | Razer product page + independent review spec table + razer-seiren-macos (independent implementation) all agree |
| Chroma SDK requires Synapse/service; REST on port 54235, 15 s heartbeat | high | official SDK docs and changelog |
| Chroma SDK redistribution forbidden | medium | EULA wording is summarized from community legal analyses and the absence of any published redistributable licence; the EULA text itself was not inspected during this task |
| Interface/usage data per PID | medium-high | mechanically extracted from 209 OpenRGB detector registrations; OpenRazer sometimes accepts other interfaces |

Nothing has been tested on hardware; all conclusions are from reading code, not from device experiments.

## Implementation recommendation

Well suited to a **generic data-driven HID protocol pack** (fixed packet templates + colour offsets + XOR-CRC over bytes 2-87 + per-device transaction id + per-device iface/usage):

- All extended-matrix devices (162 in the table): one template for `0x0f 0x02` effects, one for `0x0f 0x03` custom-frame rows, parameters = transaction id, rows, cols, iface, upage/usage. This covers most modern keyboards, mice, mousepads and accessories.
- All standard-matrix devices (104): one template for `0x03 0x0a` effects, one for `0x03 0x0b` rows, plus the zone templates `0x03 0x01`/`0x03 0x02`.
- One-row linear pads (Firefly, Goliathus variants): the `0x03 0x0c` template.
- Battery/charging/DPI/polling/serial/firmware reads: three generic templates (`0x07`/`0x04`/`0x00` classes), gated per device by the feature lists already extracted from OpenRazer.

Needs real code (small, isolated):

- Mamba Elite packet-length quirk; Naga Trinity and Basilisk Mobile special effect packets; Orochi 2011 and pre-Chroma legacy paths (low value, mostly non-RGB or museum hardware).
- Blade laptops: `0x0e` brightness class plus the optional 2.5 s get-device-mode keepalive.
- Chroma ARGB controller (1532:0f1f): second HID handle on interface 1 and the 320-byte frame format + channel-size configuration; worth a dedicated driver since it unlocks a whole accessory ecosystem.
- Kraken classic/V3/V4 headsets and Hanbo Chroma: each has its own tiny protocol; implement later, per family.
- Response polling for receiver-relayed devices (wait for status != busy) as a shared helper.
- Seiren V3 Mini (1532:056a): enumerate and expose mute state only; no lighting driver. Seen on the owner's device (2026-12-17): each tap sends input report `05 11 01` (muted) or `05 11 00` (not muted), padded to 64 bytes, on interface 2; Windows' own mute doesn't change. GET_REPORT for input report 5 fails. The Windows app reads this (`MuteButton.cs`).

## Corrections found while writing the packs (round 3)

A third pass over OpenRazer and OpenRGB while writing `razer_chroma_onerow` found these
errors in the sections above. Where the two disagree, this section wins.

- One-row command 0x03 0x0c: besides the Mamba (2015) and Diamondback it is also what
  OpenRazer and OpenRGB use for the Firefly (0c00), the Chroma Mug Holder (0f07) and the
  DeathStalker Chroma (0204). Transaction ids in OpenRazer: 0xff for the Firefly, the mug
  holder, the DeathStalker Chroma, the Mamba TE and the Diamondback; 0x80 on the Mamba 2015
  frame rows and on the wireless Mamba 2015 effect (0xff on the wired one). OpenRGB uses
  0x3f for all of them. Data size stays 0x32 even for the Diamondback's 21 LEDs.
- Naga Chroma: OpenRazer drives it with the extended matrix commands (0x0f 0x03 and
  0x0f 0x02, transaction 0x3f, 1 x 3), not the standard matrix; the table row is wrong.
- Mamba 2012, DeathAdder Chroma, Naga Epic Chroma, Naga Epic, Abyssus V2, DeathAdder 3500
  and DeathAdder 2013: OpenRazer sets zone colours with VARSTORE (set LED RGB 0x03 0x01,
  then set LED effect); OpenRGB uses NOSTORE for the Mamba 2012, the DeathAdder Chroma and
  the Naga Epic Chroma only. There is no agreed volatile colour path, and the Mamba 2012
  has no custom frame in OpenRazer.
- Naga Trinity: the OpenRazer daemon has no matrix for it ("device supports matrix, driver
  missing"); it only sets a static colour through 0x0f 0x03.
- Orbweaver Chroma: OpenRazer uses a 5 x 22 matrix with the standard matrix frame
  (transaction 0x3f); OpenRGB shows a 4 x 5 zone and shifts rows and columns by one.
- Seiren: OpenRazer has no Seiren driver and OpenRGB only the Seiren Emote (0f1b). No
  reference source documents the Seiren V3 Mini (056a).
