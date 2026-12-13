# HyperX protocol notes

HyperX (founded under Kingston Technology, sold to HP Inc. in 2021) is one of the largest PC-gaming accessory brands, and after the acquisition its USB devices moved from Kingston's vendor id `0951` to HP's `03f0` (both ids appear on devices sold in overlapping periods; the same product often has both a Kingston-era and an HP-era PID, and both must be matched). The families are: wireless and wired headsets (the largest line, controlled over HID vendor collections with several distinct command sets), per-key RGB keyboards (Alloy Elite/Elite 2/FPS RGB, Alloy Origins/Core/60/65, Origins 2 65, Eve 1800), mice (Pulsefire Surge/FPS Pro/Core/Dart/Raid/Haste), RGB mousepads (Fury Ultra, Pulsefire Mat), USB microphones (QuadCast S, DuoCast, QuadCast 2/2 S) and RGB DDR4 DRAM (covered here only briefly; the modern FURY DDR4/DDR5 protocol is in [kingston-fury.md](kingston-fury.md)). The highest-value targets are (1) the Cloud Alpha Wireless headset 03f0:098d - the project owner's device, with a fully mapped battery/charging/connection/mic/sidetone/auto-off command set and no RGB - (2) the Alloy Origins keyboard family, whose direct-mode protocol is a trivially templatable 65-byte feature-report stream, and (3) the Pulsefire mice, which need only one or two packets each. None of the protocols use checksums or CRCs. Explicit save-to-flash commands exist on the Pulsefire Dart (0xde 0xff) and the wired Cloud 3 (feature 0x20 command 0x87 0x01), and set-and-forget writes on several headsets persist settings, so Lightsmith must restrict itself to runtime reports.

## Sources

Open-source projects (read-only shallow clones under `D:\LightsmithRE\_src\`):

- OpenRGB, https://gitlab.com/CalcProgrammer1/OpenRGB - folders `Controllers/HyperXDRAMController`, `Controllers/HyperXKeyboardController` (8 sub-drivers), `Controllers/HyperXMicrophoneController`, `Controllers/HyperXMicrophoneV2Controller`, `Controllers/HyperXMouseController` (5 sub-drivers + detector), `Controllers/HyperXMousematController`, plus `SPDAccessor/SPDCommon.h`. **Licence check (first 15 lines read of every file used): all files listed carry `SPDX-License-Identifier: GPL-2.0-or-later`** - HyperXDRAMController.cpp/.h/Detect, HyperXAlloyElite2Controller.cpp/.h/Detect, HyperXAlloyEliteController.cpp/.h/Detect, HyperXAlloyFPSController.cpp/.h/Detect, HyperXAlloyOriginsController.cpp/.h/Detect, HyperXAlloyOriginsCoreController.cpp/.h/Detect, HyperXAlloyOrigins60and65Controller.cpp/.h/Detect, HyperXOrigins2_65Controller.cpp/.h/Detect, HyperXEve1800Controller.cpp/.h/Detect, HyperXMicrophoneController.cpp/.h/Detect, HyperXMicrophoneV2Controller.cpp/.h/Detect, HyperXMouseControllerDetect.cpp, HyperXPulsefireDartController.cpp/.h, HyperXPulsefireFPSProController.cpp/.h, HyperXPulsefireHasteController.cpp/.h, HyperXPulsefireRaidController.cpp/.h, HyperXPulsefireSurgeController.cpp/.h, HyperXMousematController.cpp/.h/Detect, SPDCommon.h. No GPL-2.0-only or untagged OpenRGB file was used.
- HeadsetControl (GPL-3.0), https://github.com/Sapd/HeadsetControl - `lib/devices/hyperx_cloud_alpha_wireless.hpp`, `hyperx_cloud_alpha_2_wireless.hpp`, `hyperx_cloud_alpha_s.hpp`, `hyperx_cloud_2_wireless.hpp`, `hyperx_cloud_2_wireless_kingston.hpp`, `hyperx_cloud_3.hpp`, `hyperx_cloud_3s_wireless.hpp`, `hyperx_cloud_flight.hpp`, plus `lib/devices/hid_device.hpp` and `lib/hid_utility.cpp` for the transport conventions.
- nogenuity (GPL-3.0), https://github.com/esdedev/nogenuity - `docs/PROTOCOL.md` (byte-level Cloud Alpha S protocol verified on hardware, plus cross-checked command tables for the wireless control set, the `66` set and the wired feature-20 set) and `docs/DEVICES.md` (USB IDs and control-interface/collection map).
- HyperHeadset (MIT), https://github.com/LennardKittner/HyperHeadset - `old_cloud_2_doc/Headset_protocol.md` (Kingston Cloud II Wireless packet template; an alternative, unverified command numbering for the Cloud Alpha Wireless).
- hyperx-alpha-wireless (MIT, packaged in AUR as `hyperx-alpha-wireless-git`), upstream https://github.com/WaffleThief123/HyerpxAlpha-Linux, documented at https://wiki.archlinux.org/title/HyperX_Cloud_Alpha_Wireless (mirror: https://www.biscuithome.top/title/HyperX_Cloud_Alpha_Wireless) - asynchronous notification opcodes (mic attach, mute state, power state) for the Cloud Alpha Wireless.
- hypermicmonitor, https://github.com/acidiclight/hypermicmonitor - independent confirmation of the `21 bb 10 01/00` mic-monitor packets.
- OpenHyperX (GPL-3.0), https://github.com/chase-irql/OpenHyperX - QuadCast 2 endpoint id 03f0:09af and QuadCast S/2/2S feature-report status notes.
- krisgfx9/Wireless-Device-Battery-Monitor, https://github.com/krisgfx9/Wireless-Device-Battery-Monitor (`src/drivers/hyperx.cpp`) - interface/usage matcher notes for the HP headset family (Cloud Flight S 0951:16eb, Stinger 2 Wireless, Cloud Flight for PS 03f0:0c8c unverified).
- HeyOkay/HaloBattery issue #220 and PR #318, https://github.com/HeyOkay/HaloBattery/issues/220 - confirms the Cloud Alpha Wireless control collection is `ff43:0202` on interface 3 (from a user diagnostics capture of 03f0:098d).

Vendor software (downloaded from the official vendor CDN only; see Vendor software section):

- https://hyperx.com/pages/ngenuity (download links to `files.hyperx.com`)
- https://files.hyperx.com/software-installers/Ngenuity_Installer/HyperX_NGENUITY_Installer_2.39.0.0.exe
- https://files.hyperx.com/Firmware_Updates/Headsets/Cloud_Alpha_2_Wireless/HyperX_Cloud_Alpha_2_Wireless_Firmware_Updater_3126_4126_6126.exe

## Device table

Transport abbreviations: `HID fea` = HID feature report (SET_REPORT/GET_REPORT), `HID out/in` = HID output report + interrupt-in read, `HID fea+rw` = feature reports and plain writes mixed. "Iface" is the USB interface number with the HID top-level collection (usage page / usage) in parentheses where known.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Cloud Alpha Wireless dongle | headset | 03f0:098d | HID out/in, 31 B, iface 3 (ff43:0202) | `21 bb` wireless control set | HeadsetControl, nogenuity, ArchWiki, HaloBattery #220 |
| Cloud Alpha Wireless dongle (Kingston rev) | headset | 0951:1743 | HID out/in, 31 B, iface 3 (ff43:0202) | `21 bb` wireless control set | nogenuity DEVICES.md |
| Cloud Alpha Wireless dongle (Kingston rev) | headset | 0951:1765 | HID out/in, 31 B, iface 3 (ff43:0202) | `21 bb` wireless control set | nogenuity DEVICES.md |
| Cloud II Wireless dongle (Kingston) | headset | 0951:1718 | HID out/in, 62/64 B, iface 3 col 3 | `06..bb` classic DSP, 2nd command set | HeadsetControl, nogenuity |
| Cloud II Wireless dongle (HP, DTS) | headset | 03f0:0696 | HID out/in, 52/20 B, iface 3 col 3 (ff90:0303) | `06 ff bb` DTS set | HeadsetControl, nogenuity |
| Cloud II Wireless dongle (HP, newer) | headset | 03f0:018b | HID out/in, 52/20 B, iface 3 col 3 (ff90:0303) | `06 ff bb` DTS set | HeadsetControl, nogenuity |
| Cloud II Wireless DTS (single iface) | headset | 03f0:038b | HID out/in, iface 0 col 2 | `06 ff bb` DTS set | nogenuity |
| Cloud II Wireless DTS (single iface) | headset | 03f0:058b | HID out/in, iface 0 col 2 | `06 ff bb` DTS set | nogenuity |
| Cloud II Wireless (HP, alt dongle) | headset | 03f0:0c8a | HID, iface 3 col 3 | classic DSP family | nogenuity DEVICES.md |
| Cloud II Core Wireless | headset | 03f0:0995 | HID out/in 62 B, iface 3 col 2 | `66` command set | nogenuity |
| Cloud II Core Wireless | headset | 03f0:069f | HID out/in 62 B, iface 3 col 2 | `66` command set | nogenuity |
| Cloud III Wireless dongle | headset | 03f0:0c9d | HID out/in 62 B, iface 3 col 1 | `66` command set | nogenuity |
| Cloud III Wireless dongle | headset | 03f0:05b7 | HID out/in 62 B, iface 3 col 1 | `66` command set | nogenuity |
| Cloud III Wireless (whole-device rev) | headset | 03f0:0e9d | HID out/in 62 B | `66` command set | nogenuity |
| Cloud III Wireless (whole-device rev) | headset | 03f0:06b7 | HID out/in 62 B | `66` command set | nogenuity |
| Cloud 3 (wired) | headset | 03f0:089d | HID feature, 62 B, iface 3 (01c0:0001) | feature `20` set | HeadsetControl, nogenuity |
| Cloud 3 (wired, 2026 rev) | headset | 03f0:03cc | HID feature, 62 B, iface 3 (01c0:0001) | feature `20` set | HeadsetControl |
| Cloud 3 (wired, rev) | headset | 03f0:0ace | HID feature (assumed same as 089d) | feature `20` set | nogenuity |
| Cloud Alpha S (control box) | headset | 0951:16ed | HID fea+rw, 62 B, iface 5 (ff13:0001) | `68 4a 8e` classic DSP | HeadsetControl, nogenuity (verified there on hw) |
| Cloud Alpha S (HP) | headset | 03f0:0c91 | HID fea+rw, 62 B, iface 5 (ff13:0001) | `68 4a 8e` classic DSP | nogenuity DEVICES.md |
| Cloud Flight S | headset | 0951:16ea | HID, iface 5 col 3 (ff13:0001) | classic DSP, 2nd command set | nogenuity, krisgfx9 |
| Cloud Flight S | headset | 0951:16eb | HID, iface 5 col 3 | classic DSP, 2nd command set | krisgfx9 |
| Cloud Flight (old dongle) | headset | 0951:16c4 | HID out/in, 20 B, iface 3 col 3 | `21 ff 05` battery-only set | HeadsetControl, nogenuity |
| Cloud Flight (new dongle) | headset | 0951:1723 | HID out/in, 20 B, iface 3 col 3 | `21 ff 05` battery-only set | HeadsetControl, nogenuity |
| Cloud Flight (HP dongle) | headset | 03f0:0e90 | HID out/in, 20 B, iface 3 col 3 | `21 ff 05` battery-only set | nogenuity |
| Cloud Stinger 2 Wireless | headset | 03f0:0d93 | HID out/in, iface 3 col 3 | `06 ff bb` DTS set | nogenuity, krisgfx9 |
| Cloud Stinger Core Wireless dongle | headset | 0951:170b | HID feature, iface 3 col 3 | feature `ff` battery-only set | nogenuity |
| Cloud Alpha 2 Wireless base station (control MCU) | headset | 03f0:08be | HID out/in, 64 B, iface 2 (ff13:ff00) | `52/50/60` base-station set | HeadsetControl |
| Cloud Alpha 2 Wireless base station (audio) | headset | 03f0:0abe | USB audio (not controlled) | - | HeadsetControl comment |
| Alloy Elite RGB | keyboard | 0951:16be | HID feature, 264 B, iface 2 (ff01) | Alloy Elite/FPS feature set | OpenRGB |
| Alloy FPS RGB | keyboard | 0951:16dc | HID feature, 264 B, iface 2 (ff01) | Alloy Elite/FPS feature set | OpenRGB |
| Alloy Elite 2 | keyboard | 0951:1711 | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Alloy Elite 2 (HP) | keyboard | 03f0:058f | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Alloy Origins | keyboard | 0951:16e5 | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Alloy Origins (HP) | keyboard | 03f0:0591 | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Alloy Origins Core | keyboard | 0951:16e6 | HID out, 65 B (iface per enumeration) | `a2` direct stream | OpenRGB |
| Alloy Origins Core (HP) | keyboard | 03f0:098f | HID out, 65 B | `a2` direct stream | OpenRGB |
| Alloy Origins 60 | keyboard | 0951:1734 | HID feature, 65 B | `04 f2` direct stream | OpenRGB |
| Alloy Origins 60 (HP) | keyboard | 03f0:0c8e | HID feature, 65 B | `04 f2` direct stream | OpenRGB |
| Alloy Origins 65 (HP) | keyboard | 03f0:038f | HID feature, 65 B | `04 f2` direct stream | OpenRGB |
| Origins 2 65 (HP) | keyboard | 03f0:0cc2 | HID out, 65 B | `44` direct stream | OpenRGB |
| Eve 1800 (HP) | keyboard | 03f0:08c2 | HID out, 65 B | `44` direct stream | OpenRGB |
| Pulsefire Surge | mouse | 0951:16d3 | HID feature, 264 B, iface 1 (ff01) | Pulsefire `07` feature set | OpenRGB |
| Pulsefire Surge (HP) | mouse | 03f0:0490 | HID feature, 264 B, iface 1 (ff01) | Pulsefire `07` feature set | OpenRGB |
| Pulsefire FPS Pro | mouse | 0951:16d7 | HID feature, 264 B, iface 1 (ff01) | Pulsefire `07` feature set | OpenRGB |
| Pulsefire Core | mouse | 0951:16de | HID feature, 264 B, iface 1 (ff01) | Pulsefire `07` feature set (FPS Pro driver) | OpenRGB |
| Pulsefire Core (HP) | mouse | 03f0:0d8f | HID feature, 264 B, iface 1 (ff01) | Pulsefire `07` feature set (FPS Pro driver) | OpenRGB |
| Pulsefire Dart Wireless | mouse | 0951:16e1 | HID out, 65 B, iface 2 (ff00) | `d2` packet set (flash save) | OpenRGB |
| Pulsefire Dart Wireless (HP) | mouse | 03f0:068e | HID out, 65 B, iface 2 (ff00) | `d2` packet set (flash save) | OpenRGB |
| Pulsefire Dart Wired | mouse | 0951:16e2 | HID out, 65 B, iface 1 (ff13) | `d2` packet set (flash save) | OpenRGB |
| Pulsefire Dart Wired (HP) | mouse | 03f0:088e | HID out, 65 B, iface 1 (ff13) | `d2` packet set (flash save) | OpenRGB |
| Pulsefire Raid | mouse | 0951:16e4 | HID feature, 264 B, iface 1 (ff01:0001) | Pulsefire `07` feature set | OpenRGB |
| Pulsefire Haste | mouse | 0951:1727 | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Pulsefire Haste (HP) | mouse | 03f0:0f8f | HID feature, 65 B, iface 3 (ff90) | `04 f2` direct stream | OpenRGB |
| Fury Ultra mousepad | mousepad | 0951:1705 | HID feature, 65 B (wrapped detector, iface 0) | `04 f2` direct stream (mousemat variant) | OpenRGB |
| Pulsefire Mat RGB XL (Fury A XL) | mousepad | 0951:1741 | HID feature, 65 B, iface 1 (ff90:ff00) and iface 0 (000c:0001) | `04 f2` direct stream (mousemat variant) | OpenRGB |
| Pulsefire Mat (HP) | mousepad | 03f0:0f8d | HID feature, 65 B, iface 1 (ff90:ff00) | `04 f2` direct stream (mousemat variant) | OpenRGB |
| QuadCast S | microphone | 0951:171f | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:0f8b | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:068c | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:0294 | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:028c | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:048c | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast S (HP rev) | microphone | 03f0:0d8b | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| DuoCast | microphone | 03f0:098c | HID feature, 65 B, iface 0 | QuadCast `04/08/53` register set | OpenRGB |
| QuadCast 2 S | microphone | 03f0:02b5 | HID out/in, 64 B, iface 1 (ff13:ff00) | `44` frame stream | OpenRGB |
| QuadCast 2 | microphone | 03f0:09af | HID (endpoints mapped by OpenHyperX) | mute/polar-pattern reports | OpenHyperX README |
| HyperX Fury RGB DDR4 | dram | SMBus (JEDEC Kingston) | SMBus, controller at 0x27 | legacy HyperX DDR4 SMBus set | OpenRGB (see kingston-fury.md) |
| HyperX Predator RGB DDR4 | dram | SMBus (JEDEC Kingston) | SMBus, controller at 0x27 | legacy HyperX DDR4 SMBus set | OpenRGB (see kingston-fury.md) |

Unverified id not listed above: `03f0:0c8c` "Cloud Flight for PS" (cited from a HeadsetControl device request in a third-party driver; not confirmed, so excluded per the no-invented-ids rule).

## Protocol families

### 1. `21 bb` wireless control set - Cloud Alpha Wireless (the owner's device)

This is the deep-dive family. All communication is plain HID interrupt traffic: a 31-byte output report written with `hid_write` (report id `0x21` as byte 0), the answer arriving as a 31-byte interrupt-in report read with `hid_read` with the same header. There are **no feature reports, no checksums and no sequence counters**. Timeouts of 1-2 s are used by every implementation; a request that is not answered is simply repeated by the caller.

**Hardware check on the owner's dongle (2026-12-13): no answer at all.** The dongle enumerates as described below (interface 3: `ff43:0202` with report 0x21, 31 bytes in and out, no feature reports; `000c:0001` with input report 0x01, 2 bytes; interface 4 is a CDC serial port, COM3, not used). With the headset reported on, `21 bb 03`, `21 bb 0b` and `21 bb 0c` were written as 31-byte output reports both with `WriteFile` (interrupt OUT) and with `HidD_SetOutputReport` (SET_REPORT); every write succeeded, and no input report arrived on either collection within 3 s, not even the `0x01` "headset off" answer to `03` that the dongle alone should give. `HidD_GetInputReport(0x21)` returns only zeros, before and after a request. A 45 s passive listen on both collections saw no traffic. The pack bytes match HeadsetControl's current `lib/devices/hyperx_cloud_alpha_wireless.hpp` (and nogenuity, BatteryHub, HyperXTools) exactly, so the silence is the dongle, not the frame: it accepts writes and sends nothing back. Not yet tried: unplugging and replugging the dongle, and a USB capture with NGENUITY to see whether the vendor software sends something first. Note HyperXTools describes a different descriptor for the same `03f0:098d` (96-byte reports on pages `ff00`/`ffc0`/`ff73`), so dongle firmware revisions differ.

Device: 03f0:098d (also Kingston-era dongles 0951:1743 and 0951:1765 - believed identical protocol, not verified). The dongle enumerates several HID interfaces; the command collection is **interface 3, first collection, usage page `0xFF43`, usage `0x0202`** (confirmed by a user diagnostics capture in HaloBattery issue #220 and by the owner's own enumeration). A second collection on the same interface, usage page `0x000C`, usage `0x0001` (consumer page), carries media/button traffic; the control protocol does not use it. Match by usage page/usage, not by interface index alone.

Report layout (request, 31 bytes, zero-padded):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Report id | `0x21` |
| 1 | 1 | Fixed header byte | `0xBB` |
| 2 | 1 | Command | see table |
| 3 | 1 | Parameter/value | command-dependent |
| 4-30 | 27 | Unused | `0x00` |

The reply repeats the same report id `0x21` and echoes the command at offset 2; the answer value sits at offset 3 (identical geometry to the request). Implementations match replies by `report[0] == 0x21 && report[2] == cmd`.

Command table (`[3]` = value byte of the request; "answer" = reply value at offset 3):

| Cmd | Direction | Meaning | Value / answer |
| --- | --- | --- | --- |
| `0x03` | get | Connection state | `0x01` = headset off/asleep, `0x02` = headset on |
| `0x05` | get | Sidetone (mic monitor) on | `0x01` = on |
| `0x06` | get | Sidetone level | level byte, ignored if > 128; answer format not fully confirmed |
| `0x07` | get | Auto power-off minutes | observed `0x0a`/`0x14`/`0x1e` (10/20/30); NGENUITY offers 0/10/20/30/60 |
| `0x08` | get | Boom mic attached | `0x01` = plugged in |
| `0x09` | get | Voice prompts on | `0x01` = on |
| `0x0A` | get | Microphone muted | `0x01` = muted |
| `0x0B` | get | Battery level | percent 0-100 |
| `0x0C` | get | Charging state | `0x01` = charging |
| `0x10` | set | Sidetone on/off | `0x00`/`0x01` |
| `0x11` | set | Sidetone level | 0-128 (HeadsetControl sends this right after `0x10 01`) |
| `0x12` | set | Auto power-off minutes | 0-255, 0 = never |
| `0x13` | set | Voice prompts | `0x00`/`0x01` |
| `0x15` | set | Microphone mute | `0x00` unmute / `0x01` mute |
| `0x20` | async | Boom mic event | `0x00` disconnected, `0x01` connected |
| `0x22` | async | Mic monitor change echo | `0x00`/`0x01` |
| `0x23` | async | Mic mute state change | `0x00` unmuted, `0x01` muted |
| `0x24` | async | Power state | `0x01` off, `0x02` on |

Asynchronous notifications (`0x20`, `0x22`, `0x23`, `0x24`) arrive unrequested on the interrupt-in endpoint whenever the state changes on the headset itself; a reader loop must tolerate and skip them when waiting for a reply. The set-mic-mute number deserves a warning: HyperHeadset's document lists `0x20` as "set mic mute", but that numbering conflicts with every hardware-observed source (nogenuity cross-checked against HeadsetControl, and the ArchWiki-documented Linux app) and with `0x20` being the boom-attach notification; `0x15` is the better-supported number, but a hardware test should confirm before shipping.

Reading battery robustly (the exact sequence HeadsetControl uses, recommended for Lightsmith):

1. Send `21 bb 03`, read reply. If reply[3] == `0x01`, the headset is off - stop here (connection state).
2. Send `21 bb 0c`, read reply. reply[3] == `0x01` means charging; the percentage is not meaningful while charging.
3. Send `21 bb 0b`, read reply. reply[3] is the percent (0-100; > 100 means offline).

Static colour / direct colour: not applicable - the headset has no RGB. No keep-alive is needed; nothing is sent periodically by any implementation. Persistence: sidetone on/off, mic-monitor level, sleep timer and voice prompts are stored by the headset/dongle itself and survive reconnects (NGENUITY re-reads them once a minute); the mic-monitor level has been observed to reset after a headset power cycle (hypermicmonitor), so treat it as volatile-ish. There is **no known flash-save command** in this set, and none is needed.

Non-lighting features worth exposing are exactly the table above: battery `battery.level`/`battery.charging`, `connection.link`, `mic.mute` (get `0x0A`, set `0x15`, boom attach `0x08`/`0x20`), `mic.monitor` (audio.sidetone on/off, `0x10`/`0x05`) and `audio.sidetone_level` (`0x11`/`0x06`, range 0-128), `power.auto_off_minutes` (`0x12`/`0x07`).

Related but distinct: the **Cloud II Wireless DTS** set (`06 ff bb`) has the same semantic command numbering but a different header and geometry, see family 2b.

### 2a. Classic DSP `68 4a 8e` control-box set - Cloud Alpha S (0951:16ed / 03f0:0c91)

Transport: **HID output report, report id `0x06`, 62 bytes total**, written to interface 5, usage page `0xFF13`, usage `0x0001`; the reply is fetched with **GET_REPORT (input report) for the same id 0x06** (on Windows `HidD_GetInputReport`). Replies acknowledge by echoing the header with bit 7 of byte 5 set (`0x80`). nogenuity verified this family byte by byte on real hardware.

Request layout:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Report id | `0x06` |
| 1 | 1 | Unused | `0x00` |
| 2 | 1 | Command kind | `0x01` most commands, `0x0D` for 7.1/EQ |
| 3 | 1 | Unused | `0x00` |
| 4 | 1 | Marker | `0x9B` |
| 5 | 1 | Value / reserved | toggles ignore it |
| 6 | 1 | Unused | `0x00` |
| 7-9 | 3 | Module id | `68 4A 8E` |
| 10 | 1 | Parameter | `0x09` read status, `0x07` toggle sidetone, `0x02` toggle 7.1 |
| 11-61 | 51 | Unused | `0x00` |

Status reply: byte 12 bit 1 = 7.1 surround on; byte 14 bit 0 = sidetone on; byte 14 bit 1 = microphone muted; bytes 16-17 game attenuation in dB as Q8.8 big-endian (0 = full volume); bytes 20-21 chat attenuation, same encoding. Chat-mix and mic-mute status are read from this one reply; **the sidetone and 7.1 commands toggle**, so a setter must read status first and only send the command when the state differs (a blind write desynchronises the hardware).

Equalizer: one packet per band per channel, module id `30 2B AE`, kind `0x0D`, byte 4 `0x41`, byte 6 = `4` + channel (send each packet twice, channel 0 then 1); bytes 10-13 band index (0-9) int32 LE, 14-17 filter type (0 peaking, 1 low shelf) int32 LE, 18-21 frequency Hz int32 LE, 22-25 Q as Q8.23, 26-29 gain in dB as Q8.23. The EQ lives inside the surround DSP and is **only audible while 7.1 is on**; it is not persisted and is lost on unplug. After toggling 7.1 the DSP takes about 1.5 s before it answers EQ packets.

Timing/locking quirks (from nogenuity's hardware notes): the box refuses every new output report while a reply is unread - a single GET_REPORT for id 0x06 unblocks it. NGENUITY serialises access with a named mutex `Local\Nogenuity-HID`; a Lightsmith driver should also poll GET_REPORT until the reply echoes the request instead of reading once after a fixed delay.

Static colour / direct colour: N/A (no RGB on this headset). Keep-alive: none documented beyond the request/reply discipline. Flash: the EQ is explicitly volatile; sidetone/7.1 toggle states persist in the box. Non-lighting features: sidetone toggle, chat-mix (from status reply), mic mute status, 7.1 toggle, 10-band parametric EQ.

### 2b. Classic DSP wireless variants - Cloud II Wireless (both revisions), Cloud Flight S

**HP/DTS revision (03f0:0696, 03f0:018b, 03f0:038b, 03f0:058b, also 03f0:0c8a, Cloud Stinger 2 Wireless 03f0:0d93):** control collection interface 3, third collection, usage page `0xFF90`, usage `0x0303` (HeadsetControl matcher). Request is a **52-byte output report** `06 FF BB <cmd> <value> ...`; reply is a **20-byte interrupt-in report** whose bytes 0-3 echo `06 FF BB <cmd>`; value at offset 4. Commands: `0x01` connection state (1 or 4 = on), `0x02` battery (percent at reply offset 7, voltage mV big-endian at offsets 5-6), `0x03` charging (1 = charging), `0x05` mic muted, `0x06` sidetone on, `0x07` get auto-off minutes, `0x08` boom attached, `0x20` set mic mute, `0x21` set sidetone on/off, `0x22` set auto-off (reply echoes minutes), `0x23` set sidetone level. HeadsetControl also sleeps 100 ms between write and read.

**Kingston revision (0951:1718) and Cloud Flight S (0951:16ea/16eb):** a 62-byte output report with the fixed header

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Report id | `0x06` |
| 1-3 | 3 | Fixed | `00 02 00` |
| 4 | 1 | Marker | `0x9A` |
| 5-6 | 2 | Fixed | `00 00` |
| 7-9 | 3 | Module id | `68 4A 8E` |
| 10 | 1 | Marker | `0x0A` |
| 11-13 | 3 | Fixed | `00 00 00` |
| 14 | 1 | Sub-command marker | `0xBB` |
| 15 | 1 | Sub-command | see table |
| 16 | 1 | Value | command-dependent |
| 17-61 | 45 | Unused | `0x00` |

Replies arrive on the interrupt-in endpoint as 64-byte reports: `[0]=0x0B, [2]=0xBB, [3]=sub-command`, with the value typically at offset 4 (battery percent at offset 7). Sub-commands: `0x01` connection state (1 = headset on), `0x02` battery, `0x03` charging (0 discharging, 1 charging, 2/3 full-or-error), `0x0C` sidetone volume (Flight S), `0x13` "enable sound" (Flight S), `0x18` set auto power-off (hardware max 30 min; reply echoes minutes), `0x19` set sidetone on/off (binary), `0x1A` request auto power-off. Additional async reports (`BB 04` button events, `BB 08/09` mute, `BB 11` firmware digits, `BB 1D` mic mute) are documented by nogenuity but not verified. Cloud Flight S DSP status uses `06 00 00 00 FF 00 00 68 4A 8E` with byte 12 bit 1 = 7.1 and byte 14 bit 4 = sidetone (bit position unconfirmed - on the Alpha S the equivalent bit turned out to be bit 0).

### 2c. `66` command set - Cloud III Wireless, Cloud II Core Wireless

Transport: **62-byte output report with report id `0x66`** on interface 3 (col 1 for 03f0:0c9d/05b7, col 2 for 03f0:0995/069f). Requests are `66 <command> <value>`; read commands have bit 7 set (`0x82`-`0x8A`), set commands are `0x01`-`0x05`; answers arrive on the interrupt-in endpoint as `66 <command> <value> ...`. Not verified on hardware (HeadsetControl does not implement it). Commands: `0x82` headset on (1 = on), sidetone read `0x84` / set `0x01` + 0/1, auto power-off read `0x85` / set `0x02` + minutes (0 = never), mic mute read `0x86` / set `0x03` + 0/1 (1 = muted), playback mute read `0x87` / set `0x04`, sidetone level read `0x88` / set `0x05` + signed byte -5..+5, battery `0x89` (percent at byte 4; bytes 2-3 zero = no reading), charging `0x8A` (1 = charging). Also referenced but unused: noise gate `0x0F`/`0x8D`, boom `0x8C`, colour `0x8F`, pairing key `0x83`/`0x1E`.

### 2d. Feature `20` set - Cloud 3 wired (03f0:089d / 03f0:03cc / 03f0:0ace)

Transport: **HID feature report** on interface 3, usage page `0x01C0`, usage `0x0001` (a vendor page below the usual FF00 range). HeadsetControl's sidetone command is a 62-byte SET_FEATURE: `[0]=0x20, [1]=0x86, [2]=0x01|0x00` (sidetone on/off). nogenuity adds (unverified): read sidetone `0x06` (1 = on) and read gain `0x05` via GET_FEATURE, value at byte 2; set gain `0x85` + byte (valid range `0xC4`-`0xFA`, plausibly -60..-6 dB); save-to-flash command **`0x87 0x01`** - Lightsmith must not send it. Gain set from the slider is not persisted by the app; it re-applies on connect.

### 2e. Base-station set - Cloud Alpha 2 Wireless (03f0:08be control MCU)

The base station enumerates as two USB devices; commands go to the control MCU 03f0:08be, interface 2, usage page `0xFF13`, usage `0xFF00`, as **64-byte output reports `[cmd][sub][payload...]`**, replies read from the interrupt-in endpoint. Verified by HeadsetControl on Windows hardware:

| Command | Sub | Meaning | Reply |
| --- | --- | --- | --- |
| `0x52` | `0x01` | connection state | `53 01 <connected>` (0 = off) |
| `0x50` | `0x02` | battery | `51 02 <percent> <charge> <temp °C i16 LE> <voltage mV u16 LE> ...` |
| `0x60` | `0x02` | read audio settings | `61 02 <2 bytes> <12-byte settings block>` |
| `0x60` | `0x01` | write audio settings | `60 01 <12-byte block>` |

Audio settings block (12 bytes, taken from reply offset 4 / sent at request offset 2): byte 4 = sidetone on/off, byte 5 = sidetone level 0-20, byte 8 = game/chat balance (`0x7B` all game, `0x80` balanced, `0x85` all chat - 5 steps per side), byte 11 = active EQ preset 1-3; other bytes are unknown and must be read and written back unchanged. NGENUITY writes the whole block from its cached state on every UI change, so it will overwrite host-side changes while it runs. The MCU acknowledges every command (`FF 01`, original command echoed at offset 14), rejects with `FF 02`, and pushes notifications `FB xx` (e.g. `FB 0A 01/00` on link/unlink). Firmware updating (Airoha AB158x DFU) is out of scope for Lightsmith. No RGB.

### 2f. Battery-only sets - Cloud Flight (old/HP) and Cloud Stinger Core Wireless

**Cloud Flight (0951:16c4, 0951:1723, 03f0:0e90):** interface 3 (col 3). A single 20-byte output report `21 FF 05 00...`; the reply (15 or 20 bytes, interrupt-in) starts `21 FF 05` with the battery voltage in mV **big-endian** at bytes 3-4. Charging heuristic: voltage > `0x100B` (HeadsetControl) or in `0x1014`-`0x11FF` (nogenuity) means charging; otherwise percent is estimated from a lithium-cell polynomial. No settable features.

**Cloud Stinger Core Wireless (0951:170b):** interface 3 (col 3), **feature reports with id `0xFF` both directions**. Headset-on request (20 bytes incl. id): `FF 07 00 FD 04 00 00 02 82 03 05 29 0F 00 00 03 68 10 00 00`, answer byte 11 = 1 (3 = headset off). Battery request: `FF 07 00 FD 04 0C F1 02 01 04 F0 0C`; answer byte 9 = charge state (3 not charging, 5 charging, 6 full), bytes 11-12 voltage mV **little-endian**, bytes 13-14 charging current mA little-endian. A GET_FEATURE before the device refreshed returns the previous reply, so poll until the fresh-reply marker (byte 3 = `FE`, bytes 4-5 equal request bytes 5/4) appears.

### 3. Keyboard direct-mode stream `04 f2` - Alloy Elite 2, Alloy Origins, Alloy Origins Core (partial), Origins 60/65, Pulsefire Haste, Fury Ultra / Pulsefire Mat

The common pattern for the modern HyperX "FF90" devices: everything is a **65-byte HID feature report with report id byte 0** (`hid_send_feature_report` with size 65; Haste and Origins Core devices that use the same page also work). No checksum, no sequence numbers.

**Init packet** (enter direct mode):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Report id | `0x00` |
| 1 | 1 | Command | `0x04` |
| 2 | 1 | Sub-command | `0xF2` (apply) |
| 3-8 | 6 | Unused | `0x00` |
| 9 | 1 | Packet count that follows | device-specific, see below |
| 10-64 | 55 | Unused | `0x00` |

Packet-count byte 9: Alloy Origins = `0x09` (9 colour packets), Alloy Origins 60/65 = `0x05`, mousepads = `0x02`, Pulsefire Haste = (uses offset 8 = `0x02` instead; single-zone device), Alloy Elite 2 = omitted (sends zero-valued byte 9 but pads to 9 packets).

**Colour packets** (keyboard/mousepad layout): 65 bytes, report id `0x00`, then up to 16 LEDs, each 4 bytes: `[0x81][R][G][B]` - the `0x81` marks a valid LED slot, colour order is **RGB**. Alloy Origins sends 9 packets covering its 124 keys plus 19 skipped positions (OpenRGB inserts black entries at fixed indices); Elite 2 pads with all-zero packets to exactly 9 packets; Origins 60/65 send 5 packets; mousepads send 2 packets of 16 (Fury Ultra has 15 border LEDs + 5 logo LEDs = 20; Fury A XL only 2). Byte order RGB, no checksum.

Device-specific extras:

- **Pulsefire Haste** (single-zone mouse): setup = `00 04 F2 ... [8]=0x02`; colour = `00 81 <R> <G> <B> ... [8]=0x02` (one RGB triplet, offsets 2-4).
- **Alloy Origins Core** (0951:16e6 / 03f0:098f): does *not* use feature reports. It takes 65-byte plain writes: init `01 A7 00 00 01 <brightness>` sets brightness (0-255), and colour data is streamed as `[0x01][0xA2][seq][0x00][len][payload...]` writes carrying a 380-byte frame buffer in chunks of 60 payload bytes. The frame buffer layout is per-12-LED segments of 48 bytes: positions 0-5 = green, 8-13 = green, 16-21 = red, 24-29 = red, 32-37 = blue, 40-45 = blue (i.e. a per-channel run-length layout where LED i's G sits at `segment + sector + i%6`, R at +16, B at +32, with `segment = (i/12)*48`, `sector = ((i/6) & 1) * 8`). 94 LEDs total. Colour order on the wire is effectively **GRB-run-per-channel**. A keep-alive is required: OpenRGB re-sends the frame whenever 50 ms have elapsed while in direct mode, otherwise the keyboard drops back to its onboard effect.

Static whole-device colour for this family: enter direct mode (init packet) and stream 16-LED packets whose LED entries all carry the same RGB triplet. Per-LED direct: same packets, distinct triplets per LED in index order (OpenRGB's LED index maps to physical keys through a per-layout table not reproduced here). No flash-save commands exist in this family (profiles are stored by the keyboard only via NGENUITY's separate profile commands, which are not documented here). Non-lighting features: brightness (Origins Core `0xA7`; others: not exposed by the direct protocol), firmware/variant query on Origins Core (write `[0x01][0x10]` 65 bytes, read reply, version at bytes 5-6, layout variant byte at 56).

### 4. Alloy Elite / Alloy FPS RGB feature set (0951:16be, 0951:16dc)

Older Kingston-era keyboards. Transport: **264-byte HID feature reports** (65-byte report-id convention does not apply; first byte is a sub-command marker `0x07`, not a HID report id). Interface 2, usage page `0xFF01`. No checksums.

**Select profile**: `[0]=0x07, [1]=0x01, [2]=profile, [6]=0x03, [7]=0x01`, rest zero (264 bytes).

**Set effect** (this is how a static colour is stored to a profile):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Marker | `0x07` |
| 1 | 1 | Packet id | `0x02` (set effect) |
| 2 | 1 | Profile | 1-based |
| 9 | 1 | Has-mode flag | `0x01` |
| 10 | 1 | Mode | 0 wave, 1 static, 2 breathing |
| 13-14 | 2 | Direction | 0 right, 1 left, 2 up, 3 down, 4 in, 5 out |
| 27-34 | 8 | Reactive mode | 3 trigger, 4 explosion, 5 flame, 255 none |
| 41 | 3 | Single colour R,G,B | offsets 0x29/0x41/0x59 |
| 42 | 3 | Dual colour 1 R,G,B | offsets 0x2A/0x42/0x5A |
| 43 | 3 | Dual colour 2 R,G,B | offsets 0x2B/0x43/0x5B |
| 107-111 | 5 | Fixed constants | `09 09 05 05 06 05` at 0x6B-0x70 |
| 113 | 1 | Speed | 0-255 |
| 114 | 1 | Constant | `0x09` |
| 115-122 | 8 | Colour mode | 0 single, 1 dual, 2 spectrum |

**Profile colour upload** (per-channel, used by OpenRGB for full-frame colour): packet id `0x06`, `[2]=profile, [3]=channel` (1 red, 2 green, 3 blue, 4 extended), followed by 106 brightness bytes placed at the scattered offsets of the 106-key map (offsets 0x08-0x95 with gaps; the exact map and the 22-LED "extended" map are per-device tables in OpenRGB's `HyperXAlloyEliteController.cpp`). **Direct mode** uses packet id `0x16` with `[3]=0xA0`, same key maps, sending red, green and blue planes (5 ms apart) plus the extended packet for the 22 underglow/side LEDs. Colour order: planar RGB. No keep-alive documented. No explicit flash-save command in the RGB packets - SetEffect writes the *profile* in RAM; whether it persists across replug is not documented (treat as possibly persistent; avoid using it for runtime lighting and prefer direct mode).

### 5. Origins 2 65 / Eve 1800 `44` stream (03f0:0cc2, 03f0:08c2)

Newest layout, plain 65-byte writes:

- Init (enter direct): `[0]=0x44, [1]=0x01, [2]=0x04, [3]=0x00`, rest zero.
- Colour: `[0]=0x44, [1]=0x02, [2]=sequence (0,1,2,...), [3]=0x00`, then up to 20 RGB triplets starting at offset 4 (`R G B` order). Origins 2 65 sends 4 packets (76 keys); Eve 1800 one packet (10 zones).
- Brightness (Eve 1800): `[0]=0x40, [1]=0x01, [2]=0x00, [3]=0x00, [4]=brightness`.

No checksum, no keep-alive documented, no flash-save command. This is the most protocol-pack-friendly keyboard family in the brand.

### 6. Pulsefire `07` feature set - Surge, FPS Pro, Core, Raid

264-byte HID feature reports on interface 1 (usage page `0xFF01`, usage `0x0001` for Raid), first byte `0x07`:

- **Pulsefire Surge** (32-LED ring + logo): direct packet `[1]=0x14, [3]=0xA0`, red plane at 0x08-0x27 (32 bytes), green at 0x28-0x47, blue at 0x48-0x67, logo RGB at 0x6C-0x6E. Select profile `[1]=0x07, [2]=profile`; brightness `[1]=0x03, [2]=profile, [3]=0x01, [4]=0x01, [5]=0x01, [6]=value`. Hardware modes: 0 solid, 1 spectrum cycle, 2 breathing, 3 wave, 4 trigger.
- **Pulsefire FPS Pro / Core** (single RGB): direct packet `[1]=0x0A, [2]=R, [3]=G, [4]=B, [8]=0xA0`. One packet per frame; OpenRGB sends no keep-alive.
- **Pulsefire Raid** (2 zones): 264-byte feature `[0]=0x07, [1]=0x0A, [2..7]=two RGB triplets, [8]=0xA0` (start marker 0x0A, end marker 0xA0), 10 ms pacing.

Static colour = the direct packet with all entries equal. Colour order RGB. No checksums, no keep-alive, no flash-save command observed (Dart aside, see next). Non-lighting: DPI/polling are configured by NGENUITY through this interface but the command numbers are not documented in any open source examined - out of scope.

### 7. Pulsefire Dart `d2` packet set (0951:16e1/16e2, 03f0:068e/088e)

65-byte plain writes (wireless: interface 2 usage `0xFF00`; wired: interface 1 usage `0xFF13`). Direct packet:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0 | 1 | Report id | `0x00` |
| 1 | 1 | Command | `0xD2` |
| 2 | 1 | LED target | 0 logo, 0x10 scroll wheel, 0x20 all |
| 3 | 1 | Mode | 0 static, 0x12 spectrum cycle, 0x20 breathing, 0x30 reactive |
| 4 | 1 | Payload length | `0x08` |
| 5-7 | 3 | RGB (colour 1) | |
| 8-10 | 3 | RGB (colour 2) | same value in OpenRGB |
| 11 | 1 | Brightness | 0-100 |
| 12 | 1 | Speed | 0 fastest - 100 off (inverted) |

**Flash-save warning**: `[0]=0x00, [1]=0xDE, [2]=0xFF` commits the current settings to on-board memory (wears flash, changes device state after replug). Lightsmith must never send it. Static colour: command `D2` with mode 0 and both colour slots set. No keep-alive. DPI/polling not documented openly.

### 8. QuadCast S / DuoCast register set (0951:171f, 03f0:{0f8b,068c,0294,028c,048c,0d8b}, 03f0:098c)

65-byte **feature reports** (report id byte 0). The device has two RGB zones (top ring, bottom ring), driven frame-wise (NGENUITY plays animations: 8-frame packets).

- Register command: `[1]=0x04, [2]=register, [8]=param1, [9]=param2`. Registers: `0xF2` apply (param1 = number of frames), `0x53` begin save transaction (param1 = packet count), `0x02` stop transaction, `0x23` end-save (param1 = 1).
- Direct colour packet: `[1]=0x81, [2..4]=top R,G,B, [5]=0x81, [6..8]=bottom R,G,B`, rest zero; then send register command `04 F2 (param2=1)` to apply. Colour order RGB, 15 ms pacing.
- Animation frame packet: 8 frames per 65-byte report, each frame 8 bytes: `[0x81][top R G B][0x81][bottom R G B]`.
- End-of-transfer: `[1]=0x08, [0x3C]=0x28, [0x3D]=frame_count, [0x3E]=0x00, [0x3F]=0xAA, [0x40]=0x55` (AA 55 trailer, no arithmetic checksum).
- Save-to-flash sequence (OpenRGB's SaveColors; **Lightsmith must not use**): `53 <packets>` → frame packets → `02` → `23 01` → EOT → `02`.

Static colour: send one direct packet + `04 F2`. Non-lighting: mute button/polar-pattern switches are hardware-controlled on the S; QuadCast 2 (03f0:09af, OpenHyperX) and QuadCast 2 S expose mute/pattern/gain over feature reports not mapped here.

### 9. QuadCast 2 S `44` frame stream (03f0:02b5)

64-byte plain **output reports** (report id `0x44` as byte 0) on interface 1, usage page `0xFF13`, usage `0xFF00`; every write is answered on the interrupt-in endpoint with the original bytes 0-1 echoed at reply offsets 14-15 (match before accepting). 108 LEDs total, 20 LEDs per packet, 6 packets:

- Direct mode: header `44 01 06`, then 6 colour packets `44 02 <packet 0..5> [4 + 3i]=R,G,B`.
- Save sequence (**flash**; avoid): `44 03 01 06`, colour packets with command `04`, then framerate packet `42 02 ... [5]=0xE8 [6]=0x03` (1000 = frame rate), then final `40 01 ... [4]=0xFF`.

Static colour: header packet + 6 packets with all triplets equal. Colour order RGB. No checksum. NGENUITY conflict: if the vendor app holds the device, replies stop matching - OpenRGB pauses updates for 5 s after 10 consecutive errors.

## Vendor software

Downloaded (official vendor CDN `files.hyperx.com`, linked from https://hyperx.com/pages/ngenuity; no third-party mirrors, nothing executed):

| File | Version | URL | Size |
| --- | --- | --- | --- |
| `HyperX_NGENUITY_Installer_2.39.0.0.exe` | 2.39.0.0 | https://files.hyperx.com/software-installers/Ngenuity_Installer/HyperX_NGENUITY_Installer_2.39.0.0.exe | 435,175,216 bytes |
| `HyperX_Cloud_Alpha_2_Wireless_Firmware_Updater_3126_4126_6126.exe` | firmwares 3126/4126/6126 | https://files.hyperx.com/Firmware_Updates/Headsets/Cloud_Alpha_2_Wireless/HyperX_Cloud_Alpha_2_Wireless_Firmware_Updater_3126_4126_6126.exe | 170,908,008 bytes |

Packaging and static inspection findings (no binary was run, no decompiler used - only 7-Zip listing/extraction, PE resource data and printable strings):

- **NGENUITY installer**: a PE-COFF .NET Framework 4.x WPF application (`NGenuityInstaller.exe`, version resource "Hewlett-Packard Development Company, L.P.", "Installation Software for HyperX NGENUITY"). It does **not** contain a conventional NSIS/Inno payload; it sideloads a signed Appx/MSIX package: strings reference package family `33C30B79.HyperXNGenuity`, package name `com.kingston.ngenuity2`, `AppxSignature.p7x`, `AllowAllTrustedApps`, a "sideload" UI page and `ms-settings:developers` - i.e. the new NGENUITY app itself is a packaged app that this installer deploys for offline/enterprise machines; the consumer channel is the Microsoft Store (the "NGENUITY 3" app is Store-only, which was skipped per policy). The Appx payload is stored compressed inside the installer and was not unpacked. Also embedded: `otipci.dll`, `UnloadHyperXRamDrv.exe` / "HyperXRamUtl" (an MFC utility around a HyperX RAM kernel driver - legacy DDR-era code) and the EULA at https://hyperx.gg/eula. No JSON/XML/SQLite device database exists in the installer shell; device knowledge lives inside the compressed Appx.
- **Cloud Alpha 2 Wireless firmware updater**: a .NET 8 (win-x86) single-file WPF application (`CA2WUpdater`; PDB path in strings references HP project `PCTools_HDT588-ECN04_HP-Outlaw-DFUTool`, "Outlaw" being the internal name of the Alpha 2 Wireless). Strings show the vendor stack it drives: `HidSharp.dll` (HID access layer), `SnxHidCtrlLib.dll` / `SnxHidLib` / `SnxHidLib.ini` (Sunplus Innovation MCU ISP library; firmware-image type "SN8", chip family SN8F22E90/SN8F5280/SN8F2267F/SN8F22E88B/SN8F2267D/SN8F2270C/SN8F22E93/SN8F2280B/SN8F2270B/SN8F2250B/SN8F2280/SN8F2270/SN8F2250, checksum helper `SnxISP_GetSN8CheckSum`) and `AirohaHidCoreLib.dll` (Airoha AB158x Bluetooth/2.4 GHz SoC SDK; control modules Common/MMI/PEQ/DSP/FOTA/BtHidFota/LEAFota/RelayFota/LEA/LogDump). No standalone device database file; the model table is compiled in. Firmware images themselves are inside the compressed bundle.
- **Loadable third-party DLLs**: HidSharp (MIT-licensed, openly available - the natural choice if a third-party program wanted a ready-made HID layer; Lightsmith uses its own HID access instead). `SnxHidCtrlLib.dll` and `AirohaHidCoreLib.dll` are proprietary vendor SDKs with undocumented exports, shipped only embedded in HP's packages (no redistribution licence stated) - not candidates for run-time loading. The NGENUITY app exposes no documented plugin/SDK interface.
- Version metadata observed on the download page: older direct installers `HyperX_NGENUITY_Installer_2.35.0.0.exe` and a legacy `ngenuity/stable/2.0.2/HyperX_NGENUITY_Installer.exe` remain on the CDN; `https://support.hyperx.com/Software/NGENUITY/` is referenced as the support page.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Cloud Alpha Wireless command set (`21 bb`, table in family 1) | high | Implemented identically in HeadsetControl (GPL-3.0, shipped) and independently confirmed by hyperx-alpha-wireless, hypermicmonitor, nogenuity and a user diagnostics capture (HaloBattery #220); matches the owner's interface enumeration (3: ff43:0202) |
| Cloud Alpha Wireless mic-mute *get* `0x0A` / *set* `0x15` | medium | Cross-checked across nogenuity + ArchWiki notification map, but not implemented in shipped HeadsetControl; HyperHeadset's conflicting `0x20` numbering lowers trust until a hardware test |
| Cloud Alpha Wireless sidetone level `0x11` accepted (0-128) | medium | HeadsetControl sends it, but hyperx-alpha-wireless reports the firmware only applies on/off; the level read-back (`0x06`) format is unconfirmed |
| `06 ff bb` DTS set (Cloud II Wireless HP) report sizes 52/20 and offsets | high | Shipped HeadsetControl implementation; nogenuity table agrees on every shared command |
| Kingston Cloud II Wireless 62/64-byte template and sub-commands | high | Shipped HeadsetControl implementation, ported from HyperHeadset (MIT) with hardware confirmation noted there |
| Cloud Alpha S `68 4a 8e` layout, toggle semantics, status offsets, EQ packet | high | nogenuity verified byte-by-byte on real hardware (0951:16ed) and HeadsetControl's independent implementation agrees |
| Cloud Alpha S HP id `03f0:0c91` | low | Listed only in nogenuity's table (untested by them) |
| `66` set (Cloud III Wireless / Cloud II Core Wireless) | low | nogenuity's own document marks it "not verified on hardware"; consistent with NGENUITY-derived captures only |
| Cloud 3 wired feature-20 commands beyond `20 86 xx` (gain 85, save 87) | low | nogenuity, unverified; the `20 86 01` sidetone part itself is high confidence (shipped HeadsetControl) |
| Cloud Alpha 2 Wireless base-station command set | high | HeadsetControl implementation verified on Windows hardware by its author |
| Cloud Flight battery report and charging threshold | high | Shipped HeadsetControl implementation; nogenuity adds the HP id |
| Cloud Stinger Core Wireless feature-FF layout | medium | Single-tester verification documented by nogenuity; not cross-checked elsewhere |
| Keyboard `04 f2` direct stream (Elite 2 / Origins / 60/65 / Haste / mousepads) | high | OpenRGB shipped implementations; widely field-tested by the OpenRGB community |
| Origins Core `a2` stream layout and 50 ms keep-alive | high | OpenRGB shipped implementation with explicit keepalive thread |
| Origins 2 65 / Eve 1800 `44` stream | medium | Recent OpenRGB drivers; less community exposure |
| Alloy Elite/FPS 264-byte feature layout and per-key offset maps | high | OpenRGB shipped implementations (2020, long-tested) |
| Pulsefire Surge/FPS Pro/Core/Raid/Haste packets | high | OpenRGB shipped implementations |
| Pulsefire Dart `d2` layout and `de ff` flash-save | high | OpenRGB shipped implementation; save semantics explicit in code |
| QuadCast S register/direct/save sequences | high | OpenRGB shipped implementation |
| QuadCast 2 S `44` stream and echo-at-14/15 replies | high | OpenRGB shipped implementation |
| QuadCast 2 id 03f0:09af and feature-report status commands | low | OpenHyperX README only; protocol not mapped in OpenRGB |
| NGENUITY installer packaging (Appx sideload, package ids) | high | Directly observed in version resources and strings of the downloaded official installer |
| Alpha 2 Wireless updater vendor stack (Airoha AB158x, Sunplus SN8F) | high | Directly observed in strings of the downloaded official updater |
| Legacy HyperX DDR4 DRAM at SMBus 0x27, register map | high | OpenRGB shipped implementation (see kingston-fury.md for details) |

## Implementation recommendation

- **Generic data-driven HID "protocol pack" (fixed templates, colour bytes at fixed offsets, no checksum anywhere in the brand)**: the `04 f2` keyboard/mousepad/mouse family (Alloy Origins, Origins 60/65, Elite 2, Pulsefire Haste, Fury Ultra, Pulsefire Mat - one template: init packet + n × 16-LED `81 R G B` packets, with per-device init/offset/count constants), the Origins 2 65 / Eve 1800 `44` family (init + 20-RGB packets), the Pulsefire Surge/FPS Pro/Core/Raid `07` feature packets (single fixed packets with colour plane offsets), and the Pulsefire Dart `d2` packet (mode/brightness/speed constants; exclude the `de ff` save opcode from the pack schema). The Cloud 3 wired sidetone (`20 86 xx`) could ride the same mechanism but is a property, not lighting.
- **Small dedicated drivers (request/response state machines, still simple)**: the `21 bb` Cloud Alpha Wireless set (the owner's device - implement first; battery/charging/connection/mic-mute/sidetone/auto-off/voice-prompts plus async notification handling), the two classic-DSP wireless revisions (`06 ff bb` and the Kingston 62/64-byte template), the Cloud Alpha S control box (toggle-safe setters, GET_REPORT reply polling, EQ), the Alpha 2 Wireless base station (read-modify-write audio block), and the QuadCast S / QuadCast 2 S microphone streams (transactional save sequence excluded).
- **Real code beyond a simple driver**: Alloy Elite/FPS RGB needs the two per-key offset remap tables as data; the Alloy Origins Core needs its GRB run-length frame packing and a 50 ms keep-alive task; the Cloud Stinger Core Wireless needs the fresh-reply polling discipline.
- **Not recommended early**: headset EQ/7.1 features on the DSP boxes (toggle/DSP-restart pitfalls, NGENUITY interference), QuadCast 2 (unmapped protocol), DRAM (see kingston-fury.md - requires an SMBus access layer, a separate infrastructure decision).
- **Safety**: exclude from any generated protocol pack the opcodes `D2`-companion save `de ff` (Dart), `87 01` (Cloud 3), the QuadCast save transactions (`53`/`23` + EOT), and the QuadCast 2 S save sequence - these write device flash. All other documented traffic is runtime-only.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- The Alloy Origins family is not a simple template: each colour is sent as `81 R G B` and key positions are skipped.
- Alloy Origins 2 65 has 74 LEDs, not 76.
- Cloud II Wireless (03f0:0696 / 018b) is selected by usage ff90:0303; HeadsetControl hints interface 0, not 3.
- Cloud III S Wireless (03f0:02cc) was missing from the device table; HeadsetControl supports its battery read.

## Hardware result (2026-12-13)

On the owner's Cloud Alpha Wireless (`03f0:098d`) the `21 bb 03/0b/0c` queries were first answered by nothing at all. After the dongle was unplugged and replugged, the same queries returned link connected, battery 88 % and not charging. The dongle can stop answering until it is replugged. The pack is now `verified`.

## Corrections found while writing the packs (round 3)

A third pass over OpenRGB while writing the round 3 packs found these errors in the
sections above. Where the two disagree, this section wins.

- QuadCast 2 S: the wire order is the list of LED indexes in OpenRGB's 9 x 12 matrix map,
  so it is not row-major; the microphone is one linear run of 108 LEDs (five reports of 20
  and one of 8). Every report is followed by one input read. OpenRGB re-sends the frame
  after 1000 ms without an update.
- Eve 1800: the colour report is `44 02 00 00` plus ten triplets (byte 2 is zero, not a
  sequence number); interface 2; OpenRGB re-sends the frame after 50 ms without an update.
- Alloy Origins 60 / 65: the init report carries 0x05 in byte 9 and a frame is five reports;
  Windows matches interface 3 with 71 (60%) or 77 (65%) wire LED slots and a 50 ms keepalive.
- Alloy Origins has 107 keys (not 124) plus 19 skipped positions = 126 slots (seven 16-slot
  reports, one 14-slot report, and a ninth padding report whose first entry is `81 00 00 00`);
  Windows matches interface 3 on 0951:16e5 and interface 3 / 0xFF90 on 03f0:0591, with a 50 ms
  keepalive. Alloy Elite 2 has 128 LEDs plus 16 skipped positions = 144 slots (nine full
  16-slot reports, no extra all-zero padding report) and a 1000 ms keepalive.
- Alloy Origins Core: interface 2; the 380-byte frame goes out in reports
  `01 A2 <sequence> 00 <length> <payload>` of up to 60 payload bytes; brightness is
  `01 A7 00 00 01 <brightness>`.
- Fury Ultra / Pulsefire Mat (`03f0:0f8d`, 15 + 5 LEDs) / Pulsefire Mat RGB XL (`0951:1741`,
  2 LEDs): two 16-entry `81 R G B` reports after `04 F2 ... 02` and a 50 ms keepalive.
- QuadCast S / DuoCast: the apply report is `00 04 F2 00 00 00 00 00 00 01`, sent 15 ms
  after the colour report; interface 0, 50 ms keepalive.
- Pulsefire Surge, Alloy Elite RGB and Alloy FPS RGB: OpenRGB runs a 50 ms keepalive thread
  in Direct mode on all three. On Alloy Elite RGB, Static / Wave / Breathing (`0x02` / `0x06`)
  carry `MODE_FLAG_AUTOMATIC_SAVE` (Profile 1); only Direct (`0x16`) is volatile.
