# OEM keyboard and mouse chipsets — protocol notes

Budget and enthusiast peripherals across dozens of brands (Redragon, Glorious, Genesis, Royal Kludge, Womier, Aula, NuPhy, Tecware, Ajazz, Epomaker, Endorfy, LEOBOG, Kreo, Anko, AntEsports, and many no-name boards) are built on a handful of OEM controller chips, so one driver per chipset covers very many products. The documented families are: **Sinowealth** (VID 258a — Glorious/Genesis/Everest mice with a 520-byte config feature report; 8051 SH68F88x/SH68F90x "BYK"-labelled MCUs in Aula/LEOBOG/Kreo/Redragon/RK/NuPhy keyboards with an ISP bootloader), **Sonix SN32** (VID 0c45 — ARM Cortex-M0 MCUs, often rebranded EVision VS11K09A* or HFD, running the "Sonix stock firmware" packet protocol found in GMMK/Tecware/Ajazz/Womier/Redragon keyboards, with a USB DFU bootloader), **EVision/Huafenda firmware** variants v1 and v2 (VID 0c45 and 320f, usage page 0xFF1C, checksummed 64-byte packets), **Holtek** (VID 04d9 — cheap mice, mousemats, the Redragon mouse protocol, and the Hexcore Anne Pro 2 keyboard), **Instant Microelectronics / E-Signal** (VID 30fa — nibble-packed mouse RGB), **PixArt reference-firmware mice** (VID 093a — Glorious Model O2/D2/I2, Ninjutso, Wraith, ATK/VXE ecosystem), plus smaller families: **Westberry** (342d, QMK/VIA boards), **Nuvoton/Winbond** (0416, Pulsar/Witmod boards), and **MosArt** (062a, receivers; no lighting protocol known). Worth implementing first: Sinowealth mice, EVision v1/v2 keyboards, Holtek mice, and Instant mice — all four have clean, small protocols with GPL-2.0-or-later reference code. The single biggest hazard is identity collisions: several unrelated keyboards share `05ac:024f` (Keychron K3, Valkyrie VK99, NuPhy Air60) and shared 258a keyboard PIDs have bricked devices when probed blindly.

## Sources

Open-source (read-only clones under `D:\LightsmithRE\_src\`; every OpenRGB SPDX tag below was read from the file's first 20 lines):

- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — `Controllers/`:
  - `SinowealthController/SinowealthControllerDetect.cpp` — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthController/*` (mouse) — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthGMOWController/*` — `GPL-2.0-or-later`
  - `SinowealthController/Sinowealth1007Controller/*` — `GPL-2.0-or-later`
  - `SinowealthController/GenesisXenon200Controller/*` — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthKeyboard10cController/*` — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthKeyboardController/*`, `SinowealthKeyboard16Controller/*`, `SinowealthKeyboard90Controller/*` — **untagged** (facts only; also disabled upstream for PID-collision bricking)
  - `EVisionKeyboardController/EVisionKeyboardController/*` — `GPL-2.0-or-later`
  - `EVisionKeyboardController/EVisionV2KeyboardController/*` — `GPL-2.0-or-later`
  - `HoltekController/HoltekA070Controller/*`, `HoltekA1FAController/*` — `GPL-2.0-or-later`
  - `AnnePro2Controller/*` — `GPL-2.0-or-later`
  - `InstantMouseController/*` — `GPL-2.0-or-later`
  - `KeychronKeyboardController/*` — `GPL-2.0-or-later`
  - `ValkyrieKeyboardController/*` — `GPL-2.0-or-later`
  - `A4TechController/BloodyMouseController/*` — `GPL-2.0-or-later`
  - `WinbondGamingKeyboardController/*`, `WitmodKeyboardController/*` — `GPL-2.0-or-later`
  - `RoyuanKeyboardController/*` (Royuan/Epomaker/Akko/Skyloong) — `GPL-2.0-or-later`
  - `AresonController/*` — `GPL-2.0-or-later`
  - Note: no `SonixController` folder exists in current OpenRGB master; Sonix stock-firmware knowledge comes from the projects below.
- libratbag — https://github.com/libratbag/libratbag — **MIT**: `src/driver-sinowealth.c` (config struct, command ids, effect ids, colour-order caveat), `src/driver-sinowealth-nubwo.c` (Nubwo report ids 0x02/0x03/0x04), `data/devices/glorious-model-o.device`, `glorious-model-d.device`, `sinowealth-0027/0029/0051/1007.device`, `glorious-model-o-eternal.device` (device matches, LED colour order per device, sensor ids)
- rgb_keyboard (dokutan) — https://github.com/dokutan/rgb_keyboard — **GPL-3.0-or-later**: `include/rgb_keyboard.h`, `writers.cpp`, `data.cpp`, `helpers.cpp`, `README.md` (Sonix stock-firmware protocol: packet templates, per-key addressing, control-transfer variant)
- sinowisp, formerly sinowealth-kb-tool (karstx) — https://github.com/karstx/sinowisp — **MIT**: README ISP-bootloader table (Sinowealth SH68F881/SH68F89/SH68F90/SH68F90A/SH68F902A/SH68F903A = BYK801/800/8948/816/901/902/903/916), 60+ keyboard models incl. Redragon K5xx/K6xx, Royal Kludge RK61/RK68/RK84/RK100/RKG68, Aula F75/F87, NuPhy Air60/75/96/Halo65, LEOBOG Hi75/Hi75C Pro, Genesis Thor 300/300 RGB
- SonixQMK — https://sonixqmk.github.io/SonixDocs/ (MCU/rebrand table: EVision VS11K09A(-1) = SN32F248(248B), VS11K13/15/16/17/20A = SN32F268; HFD2201KBA, HFD64KG800 = SN32F248B, HFD48KP500 = SN32F268); https://sonixqmk.github.io/qmk_docs/flashing (SN32-DFU bootloader table); https://github.com/SonixQMK/SonixFlasherC (bootloader VID/PID defaults, `--reboot sonix|evision|hfd`); https://github.com/SonixQMK/sonix-keyboard-bootloader (SN32F26X jumploader note)
- Annemone (manualmanul) — https://github.com/manualmanul/Annemone — Anne Pro 2 direct-LED protocol reverse engineering (credited inside the OpenRGB GPL-2.0-or-later driver)
- k552-studio (MIT) and rgb-keyboard-studio (GPL-3.0 fork of rgb_keyboard) — device/PID cross-checks for 0c45 Redragon/Womier boards
- OpenMouse supported-devices page — https://openmouse.app/supported — PixArt-family (VID 0x093a / 0x320f) Glorious Model D 2 / O 2 / I 2 wired/wireless/BT/receiver IDs
- krisgfx9/Wireless-Device-Battery-Monitor — https://github.com/krisgfx9/Wireless-Device-Battery-Monitor — community drivers documenting Ninjutso Ten (`093a:eb01`/`e020`, feature reports on usage FF01:0001) and Ajazz receivers (`3151`/`093a`)
- Oztturk/WraithLinux — https://github.com/Oztturk/WraithLinux — PixArt W1 Freestyle `093a:522c` confirmation (WebHID configurator ecosystem)
- daugvinasr/apricott — https://github.com/daugvinasr/apricott — WebHID transport notes for PixArt-based Incott mice (feature-report based, sequential queue)
- VIA keyboards repo (clone at `D:\LightsmithRE\_src\keyboards`) — QMK/VIA device database: Dark Project KD87A BFG Edition `342d:e393` (Westberry) and the general VIA raw-HID convention
- usb.ids / linux-hardware.org — MosArt (062a) device list incl. Delux M618 Plus transceiver `062a:4c01`
- Redragon vendor packages (see `redragon.md` Vendor software) corroborate Sinowealth `258a:0049` (K629) and Areson `25a7:fa7b/fa7c` (M914) identities

## Device table

Only IDs confirmed in the surveyed sources. `iface` = HID interface number; u.p. = usage page.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Glorious Model O / O- | mouse | 258a:0036 | HID feature 0x05 cmd + 0x04 config (u.p. 0xFF00) | Sinowealth mouse | OpenRGB; libratbag |
| Glorious Model D / D- | mouse | 258a:0033 | HID feature 0x05 + 0x04 (0xFF00) | Sinowealth mouse | OpenRGB; libratbag |
| Glorious Model O Wireless (dongle) | mouse | 258a:2022 | HID feature 64+1 B (u.p. 0xFFFF iface 1) | Sinowealth GMOW | OpenRGB |
| Glorious Model O Wireless (cable) | mouse | 258a:2011 | HID feature 64+1 B | Sinowealth GMOW | OpenRGB |
| Glorious Model D Wireless (dongle) | mouse | 258a:2023 | HID feature 64+1 B | Sinowealth GMOW | OpenRGB |
| Glorious Model D Wireless (cable) | mouse | 258a:2012 | HID feature 64+1 B | Sinowealth GMOW | OpenRGB |
| Sinowealth generic mouse 0027 (DreamMachines DM5 Blink, G-Wolves Hati, Genesis Xenon 770) | mouse | 258a:0027 | HID feature 0x05 + 0x04 | Sinowealth mouse | libratbag |
| Sinowealth generic mouse 0029 (Machenike M620, Mad Dog GM905, Everest GT-100) | mouse | 258a:0029 | HID feature 0x05 + 0x04 | Sinowealth mouse | OpenRGB; libratbag |
| Sinowealth generic mouse 0051 (T-Dagger Imperial/Lieutenant, Marvo Scorpion G961) | mouse | 258a:0051 | HID feature 0x05 + 0x04 | Sinowealth mouse | OpenRGB; libratbag |
| ZET Fury Pro / Genesis Xenon 200 | mouse | 258a:1007 | HID feature 0x04, 59/154 B (0xFF00 iface 1) | Sinowealth mouse (short config) | OpenRGB |
| Genesis Thor 300 RGB | keyboard | 258a:0090 | HID feature 0x0A, 8 B (0xFF00 iface 1) | Sinowealth keyboard 90 (SH68F90) | OpenRGB; sinowisp |
| Genesis Thor 300 (non-RGB) | keyboard | (SH68F881) | — | Sinowealth ISP family only | sinowisp |
| Redragon K686 Eisa Pro | keyboard | 258a:010c | HID feature 0x06, 520 B (0xFF00 iface 1) | Sinowealth keyboard 10c | OpenRGB |
| AULA F75 / F87 Pro / F99 | keyboard | 258a:010c | HID feature 0x06, 520 B | Sinowealth keyboard 10c | OpenRGB |
| LEOBOG Hi75C Pro | keyboard | 258a:010c | HID feature 0x06, 520 B | Sinowealth keyboard 10c | OpenRGB |
| Kreo Swarm 75 | keyboard | 258a:010c | HID feature 0x06, 520 B | Sinowealth keyboard 10c | OpenRGB |
| FL·ESPORTS F11 | keyboard | 258a:0049 | (protocol disabled upstream) | Sinowealth keyboard (untagged) | OpenRGB disabled detector |
| Royal Kludge RK61 / RK68 / RK84 / RK100 / RKG68 | keyboard | 258a:xxxx | (ISP bootloader confirmed; lighting not publicly documented) | Sinowealth SH68F90A "BYK916" | sinowisp |
| NuPhy Air60 / Air75 / Air96 / Halo65 | keyboard | 05ac:024f (ISP tested) | — | Sinowealth SH68F90A "BYK916" | sinowisp |
| Glorious GMMK / Tecware Phantom | keyboard | 0c45:652f | HID interrupt OUT 64 B | Sonix stock firmware | rgb_keyboard; OpenRGB |
| Ajazz AK33 | keyboard | 0c45:7903 | HID control transfer (SET_REPORT 0x0204) | Sonix stock firmware | rgb_keyboard |
| Warrior Kane TC235 | keyboard | 0c45:8520 | HID interrupt OUT | Sonix stock firmware | rgb_keyboard |
| Womier K87 | keyboard | 320f:502a | HID output 64 B (iface 1, u.p. 0xFF1C) | EVision v1 | OpenRGB historical detect |
| Womier K66 | keyboard | 0c45:7698 | HID output 64 B (0xFF1C) | EVision v1 | OpenRGB historical detect |
| EVision/Huafenda keyboard 0c45:7672 / 8513 | keyboard | 0c45:7672, 0c45:8513 | HID output 64 B (0xFF1C) | EVision v1 | OpenRGB |
| EVision/Huafenda keyboard 320f:5000/502a/505b/5064/5078/5084 | keyboard | 320f:5000…5084 | HID output 64 B (0xFF1C) | EVision v1 | OpenRGB |
| Bygg CSB ICL01 | keyboard | 320f:5041 | HID output 64 B (0xFF1C) | EVision V2 | OpenRGB |
| Ronin Hive Rainy 75 | keyboard | 320f:5055 | HID output 64 B (0xFF1C) | EVision V2 (75% layout) | OpenRGB |
| KeebMonkey WK870 | keyboard | 320f:50f6 | HID output 64 B (0xFF1C) | EVision V2 (WK870 layout) | OpenRGB |
| Endorfy Omnis (SpcGear) | keyboard | 3299:0012 | HID output 64 B (0xFF1C) | EVision V2 (Endorfy layout) | OpenRGB |
| Keychron K3 v2 optical RGB (stock firmware) | keyboard | 05ac:024f | HID feature report 0x00, 64+1 B | Keychron/Sonix stock (effect-page) | OpenRGB |
| Valkyrie VK99 / VK99 Pro | keyboard | 05ac:024f (iface 2 or 3, u.p. 0xFF13) | HID feature 65 B | Valkyrie direct (0416-style 4-byte records) | OpenRGB |
| Holtek USB gaming mouse (A070) | mouse | 04d9:a070 | HID feature 8 B (iface 1, u.p. 0xFF00 usage 2) | Holtek A070 | OpenRGB |
| Holtek mousemat (A1FA) | mousepad | 04d9:a1fa | HID feature 9 B (iface 2, u.p. 0xFF00) | Holtek A1FA | OpenRGB |
| Anne Pro 2 (rev 1 / rev 2) | keyboard | 04d9:8008, 04d9:8009 | HID interrupt OUT 64 B (iface 1) | Hexcore/Anne Pro 2 | OpenRGB |
| Anne Pro 2 (newer PCBs) | keyboard | 04d9:a292, 04d9:a293, 3311:a297 | HID interrupt OUT 64 B | Hexcore/Anne Pro 2 | OpenRGB |
| Advanced GTA 250 | mouse | 30fa:1030 | HID feature 0x07, 8 B (iface 1, u.p. 0xFF01 usage 1) | Instant Microelectronics | OpenRGB |
| AntEsports GM600 | mouse | 30fa:1040 | HID feature 0x07, 8 B (0xFF01) | Instant Microelectronics | OpenRGB |
| Anko KM43243952 / KM43277483 | mouse | 30fa:1440, 30fa:1540 | HID feature 0x07, 8 B (0xFF01) | Instant Microelectronics | OpenRGB |
| Glorious Model D 2 Wireless / BT / receiver | mouse | 093a:824a, 093a:824b, 093a:824d | HID feature (WebHID family) | PixArt reference firmware | OpenMouse |
| Glorious Model O 2 Mini (wireless 826a / BT 826b / receiver 826d / wired 827a) | mouse | 093a:826a…827a | HID feature | PixArt reference firmware | OpenMouse |
| Glorious Model I 2 (BT 821b / receiver 821d) | mouse | 093a:821b, 093a:821d | HID feature | PixArt reference firmware | OpenMouse |
| Ninjutso Ten / Ten Air | mouse | 093a:eb01, 093a:e020 | HID feature 16 B (u.p. 0xFF01 usage 1) | PixArt reference firmware | Wireless-Device-Battery-Monitor |
| PixArt W1 Freestyle / Incott-class mice | mouse | 093a:522c | HID feature (WebHID) | PixArt reference firmware | WraithLinux; apricott |
| Dark Project KD87A BFG Edition | keyboard | 342d:e393 | HID raw (VIA/QMK, u.p. 0xFF60 convention) | Westberry (VIA-supported) | VIA keyboards repo |
| Pulsar PCMK TKL / KT87 / KT108 ("Gaming Keyboard") | keyboard | 0416:b23c | HID output 64 B, report id 1 | Nuvoton/Winbond ("2NUC" firmware) | OpenRGB |
| Witmod GK8110 / GK8120 | keyboard | 0416:c345 | HID output 64 B (iface 2) | Nuvoton/Winbond | OpenRGB |
| Epomaker TH80 Pro (USB/dongle) | keyboard | 3151:4010, 3151:4011 | HID feature 64 B (checksummed) | Royuan | OpenRGB |
| Akko 3068B Plus / PC75B Plus | keyboard | 3151:4003 | HID feature 64 B (paced writes) | Royuan | OpenRGB |
| Skyloong GK68HE Pro | keyboard | 3151:5029 | HID feature 64 B | Royuan (direct-capable) | OpenRGB |
| Attack Shark K86 | keyboard | 3151:4015 | HID feature 64 B | Royuan | OpenRGB |
| MosArt receivers (Delux M618 Plus etc.) | mouse | 062a:4c01, 062a:4101…4108 | (none documented) | MosArt | usb.ids |
| A4Tech Bloody W60 Pro / W70 Max / W90 Max / W90 Pro | mouse | 09da:37ea, 09da:79ef, 09da:3666, 09da:39b6 | HID feature 64 B (iface 2, u.p. 0xFF33) | A4Tech Bloody direct | OpenRGB |
| A4Tech Bloody MP 50RS | mousepad | 09da:fa60 | HID feature 64 B (u.p. 0xFFF2) | A4Tech Bloody direct | OpenRGB |

Bootloader-only identities (never for lighting): Sonix SN32-DFU `0c45:7010/7040/7160/7120/7140/7210/7220/7900`; Sinowealth ISP (varies per device, commonly interface 1 report id 5); Glorious bootloader `0603:1020/1021` (SH68F89 ISP per sinowisp).

## Protocol families

### 1. Sinowealth mice — "Glorious" classic protocol (258a:0033/0036/0027/0029/0051)

- Transport: HID **feature** reports on one or two HID collections, both usage page `0xFF00` (the device exposes multiple collections on the same interface; detectors must claim by path because every collection matches). Two report ids: **`0x05` = command** (6 bytes) and **`0x04` = configuration** (520 bytes).
- Read configuration: send feature `05 11 00 00 00 00` to the command interface, then get feature report `0x04` (520 bytes). The meaningful payload is 123–167 bytes depending on firmware (short mice 123, mid 131, long 167).
- Write configuration: copy the whole read configuration back with byte `0x03` = `0x7B` (write marker = config size − 8) and byte `0x06` = 0x00, modify fields, send as feature report `0x04`. Wait ≥ 50 ms afterwards: a read issued immediately after a write returns zeros from offset `0x2C` on, which would otherwise be written back.
- Configuration layout (offsets within the report, after the report-id byte; from libratbag's packed struct, cross-checked against OpenRGB's SetMode offsets):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0x01 | 1 | Command echo (`0x11` read config) |
| 0x03 | 1 | Read/write marker (`0x00` read; size−8 e.g. `0x7B` write) |
| 0x09 | 1 | Sensor id (0x06 PMW3360, 0x08 PMW3212, 0x0B PAW3325, 0x0E PMW3327, 0x0F PMW3389) |
| 0x0A | 1 | Low nibble: polling rate (0–3 = 125/250/500/1000 Hz); high nibble: flags (bit 3 = independent X/Y DPI) |
| 0x0B | 1 | High nibble: DPI slot count; low nibble: active slot (from 1) |
| 0x0C | 1 | Disabled-slot bitmask |
| 0x0D–0x1C | 16 | 8 DPI slots (byte each), or 8 × {x,y} when X/Y independent; encoded per sensor, e.g. value = (dpi−100)/100 |
| 0x1D–0x34 | 24 | 8 × 3 DPI-slot colours |
| 0x35 | 1 | RGB effect id (see below) |
| 0x36 | 1 | "Glorious" mode byte: high nibble brightness (1/2/4), low nibble speed (1–3) |
| 0x37 | 1 | Glorious mode direction (0 down, 1 up) |
| 0x38 | 1 | Static-mode byte (same nibble packing as 0x36) |
| 0x39–0x3B | 3 | Static colour — **R, B, G order** in OpenRGB (libratbag notes RGB *or* RBG depending on device/firmware) |
| 0x3C–0x3D | 2 | Breathing-7 mode byte, colour count |
| 0x3E–0x52 | 21 | 7 × 3 breathing colours |
| 0x53 / 0x54 | 1/1 | Tail-mode byte / breathing-mode byte |
| 0x55–0x67 | 19 | Per-LED constant-colour mode byte + 6 × 3 colours |
| 0x74 | 1 | Rave-mode byte |
| 0x75–0x7A | 6 | 2 × 3 rave colours |
| 0x7B–0x7D | 3 | Random-mode, wave-mode, breathing-1 mode bytes |
| 0x7E–0x80 | 3 | Breathing-1 colour |
| 0x81 | 1 | Lift-off distance (0x01 = 2 mm, 0x02 = 3 mm; 0xFF = changed via command 0x1B) |

- Effect ids at 0x35: 0x00 off, 0x01 glorious/unicorn, 0x02 static, 0x03 breathing (7 colours), 0x04 tail, 0x05 breathing (full RGB), 0x06 constant per-LED, 0x07 rave, 0x08 random, 0x09 wave, 0x0A breathing (1 colour).
- Static colour sequence: read config → set `0x35 = 0x02`, `0x38 = (brightness<<4)`, `0x39/0x3A/0x3B = R/B/G` → write config (marker 0x7B) → wait 50 ms.
- Per-LED direct: effect `0x06` (constant) with colours at `0x56…` (6 LEDs) — not exposed by the vendor app; only available on some firmware. Otherwise the mice are single-zone.
- Byte order: RGB, **with the documented RBG variant** on some devices (libratbag `LedType=RBG` per device in its .device files; Glorious Model O/D are RBG).
- Checksum: none. Keep-alive: none.
- Flash: the configuration **is** the device's stored profile — every config write persists (DPI, effects, everything). Additional commands: `0x02` profile, `0x12/0x22/0x32` buttons per profile, `0x30` macro, `0x1A` debounce (4–16 ms), `0x1B` LOD/angle-snap (long-config devices), `0x75` **DFU — never send**. Firmware version: command `05 01`, then get report `0x04`, ASCII string from byte 2.
- Non-lighting: DPI (8 slots), polling rate, debounce, LOD, button remapping (type bytes 0x11 button / 0x12 wheel / 0x21 key / 0x41 DPI switch / 0x70 macro), macros (max 168 events).

### 2. Sinowealth Model O/D Wireless — "GMOW" protocol (258a:2011/2012/2022/2023)

- Transport: HID **feature** reports, 65-byte buffers (64-byte payload + report id 0). One interface; usage page 0xFFFF interface 1 for the dongle, 0x0000 for cable.
- Three packet templates are sent per mode change (mode packet, wired-brightness packet, dongle-brightness packet), each preceded by 50 ms sleeps:
  - Mode packet: `03=0x02, 05=0x02, 07=0x01, 08=0xFF`, byte 4 = payload length, byte 9 = mode id, byte 0x0B = speed (0x01 fast…0x14 slow; or 0x09 fixed for static/off), bytes 0x0C… = RGB triplets (custom breathing/rave: up to 7; static/breathing: 1).
  - Wired packet: `03=0x02, 04=0x02, 05=0x02, 06=0x02, 07=0x01`, byte 8 = wired brightness (0–255).
  - Dongle ("less") packet: as wired but byte 7 = 0x00, byte 8 = dongle brightness.
- Mode ids: 0x00 off, 0x01 rainbow wave, 0x02 spectrum cycle, 0x03 custom breathing, 0x04 static, 0x05 breathing, 0x06 tail, 0x07 rave, 0x08 wave.
- Static colour: mode packet id 0x04, speed byte 0x09, colour at bytes 0x0C–0x0E (RGB; 0x00,0x00,0x00 is remapped to 1,0,0 — pure black is not expressible).
- Firmware version: `04=0x03, 06=0x81` (plus `03=0x02` on cable), read 65 bytes → dotted version from bytes 7–10.
- Checksum: none. Flash: brightness/mode writes are runtime; the vendor app persists a config file on disk instead. Treat as volatile (medium confidence).

### 3. Sinowealth short-config mice (258a:1007) — ZET Fury Pro / Genesis Xenon 200

- Transport: HID feature report `0x04`; 59 bytes (ZET Fury Pro, iface 1 usage 0xFF00 usage 1) or 154 bytes (Genesis Xenon 200, with a separate 9-byte command report `0x08`).
- ZET: read report 0x04 (59 B), overlay 7 × 3 colours at bytes 23–43 (RGB), mode at 21 (mode id + speed/direction packed: `mode + spd` where spd 0–3, direction at 22), write back. Mode ids mirror the classic table (rainbow/static/breathing/tail/spectrum/rave/wave).
- Xenon 200: read 0x04 (154 B), set mode at `0x5D`, speed/brightness at `0x60`, colour R,G,B at `0x61–0x63`, write back; then commit via the command interface: read feature `0x08` (9 B) and write it back unchanged.
- Checksum: none. Flash: config write persists (same caveat as family 1).

### 4. Sinowealth keyboards — 10c direct protocol (258a:010c) and 90 protocol (258a:0090)

**10c family** (Aula F75/F87/F99, LEOBOG Hi75C Pro, Kreo Swarm, Redragon K686 Eisa Pro; SH68F90A/"BYK916" hardware):

- Transport: HID **feature** report id `0x06`, 520 bytes; interface 1, usage page `0xFF00`, usage `0x0001`.
- Identity probe: send `06 82 01 00 01 00 06` (520-byte report) and read the model id from reply byte 13. Known ids: 0x05/0x20 Redragon K686 Eisa Pro, 0xA4 AULA F99, 0xCD AULA F75, 0x0B AULA F87 Pro, 0xA3 LEOBOG Hi75C Pro, 0xBE Kreo Swarm 75. **Gate on this byte** — 010c-class PIDs recur across brands.
- Per-key direct: one 520-byte feature report per frame — `[0]=0x06, [1]=0x08, [4]=0x01, [6]=0x7A, [7]=0x01`, then RGB triplets from byte `0x08` (≈113 keys max per the shipped keymaps), sleep 1 ms between frames.
- Byte order RGB. Checksum none. Keep-alive none.
- Flash: direct stream is volatile; configuration reads/writes (`0x82`/`0x83` command family, seen in the related — **untagged** — OpenRGB keyboard code for PIDs 0016/0049) touch onboard profile memory. The 0049/0016 detectors are disabled upstream after bricking incidents caused by PID reuse; the 10c driver's gating model was the fix.

**90 family** (Genesis Thor 300 RGB; SH68F90):

- Transport: HID **feature** report id `0x0A`, 8 bytes; interface 1, usage page `0xFF00`, usage `0x0001`. Packet: `[0]=0x0A, [1]=command, [2..6]=args`.
- Sequence: init `0A 03 01`; then per mode change `0A 0A <mode> <brightness> <speed> <color-index>`; per-key: `0A 0C 01 <key> <R> <G> <B>`; commit: `0A 0C 01 89 00 00` (key index 0x89 acts as commit). Key indices come from a per-layout table (Esc = 0x01, F1 = 0x03, …).
- Checksum none. Flash: writes are runtime lighting state; the underlying MCU (SH68F90) also exposes the Sinowealth ISP bootloader (see family 6).

### 5. Sinowealth 8051 ISP bootloader (all SH68F88x/SH68F90x keyboards and some mice)

- Present in Redragon K530/K614/K617/K618/K630/K633/K641/K647/K652/K658, Royal Kludge RK61/RK68 BT/RK84/RK100/RKG68, Aula F75/F87, NuPhy Air60/75/96/Halo65, LEOBOG Hi75/Hi75C Pro, Genesis Thor 300, Glorious Model O, and many more (sinowisp table).
- Access: HID interface (typically interface 1) report id 5; page size 2048, bootloader 4096 bytes, firmware up to 61440 bytes; the SH68F89 bootloader enumerates as `0603:1021` and needs a byte transform. MCU ↔ label map: SH68F881 = BYK801/800, SH68F89 = BY8948/816, SH68F90(A/S/AS/U) = BYK901/902/903/916, SH68F902A = BYK90x.
- **Lightsmith must never touch this.** Its existence is documented here only so the daemon can recognise and refuse bootloader-mode devices.

### 6. Sonix SN32 stock firmware — packet protocol (0c45:652f/7903/5004/5104/5204/8520/672e; 320f variants)

- Hardware: Sonix SN32F248/248B/268 Cortex-M0 MCUs, frequently rebranded as EVision VS11K09A(-1)/VS11K13-20A or HFD2201KBA/HFD48KP500/HFD64KG800 (SonixQMK table).
- Transport: 64-byte packets with byte 0 = `0x04` (report id 4). Two host variants: (a) interrupt OUT endpoint `0x03` + ACK read from interrupt IN `0x82` (most boards, including GMMK/Tecware 652f); (b) USB class control transfer `bmRequestType 0x21, bRequest 0x09, wValue 0x0204, wIndex 0x0001` + read `0x82` (Ajazz AK33 7903 "compatibility mode"; auto-selected per PID by rgb_keyboard).
- Framing: start packet `04 01 00 01 00…`, end packet `04 02 00 02 00…`. All setting writes are wrapped: start → settings packets → end.
- Settings packet: `[1]` = parameter address (profile 1 base; profile 2 `+0x2A`; profile 3 `+0x54`), `[3] = 0x06`, `[5]` = parameter id, `[8]` = value (colour writes use bytes 8–10):

| Parameter (byte 5) | Address byte 1 (profile 1) | Value at byte 8 |
| --- | --- | --- |
| 0x01 brightness | 0x08 + b (b = 0…9) | b |
| 0x02 speed | 0x0D − s (s = 0…3, 0 fastest) | 0x04 − s |
| 0x03 direction | 0x09 (left) / 0x0A (right) | 0xFF left / 0x00 right |
| 0x00 mode | 0x08 + mode index | device mode id (table below) |
| 0x08 reactive variant | 0x0F…0x12 | 0x00 red / 0x01 yellow / 0x02 green / 0x03 blue |
| 0x0F polling rate | 0x16…0x19 | 0x00 125 Hz / 0x01 250 / 0x02 500 / 0x03 1000 |
| 0x04/0x05 colour | 0x0B fixed / 0x0C rainbow (byte 5 = 0x04), then colour packet `[2]=0x02, [4]=0x03, [5]=0x05` | bytes 8–10 = R, G, B |

- Device mode ids (byte 8): 0x01 horizontal wave, 0x02 pulse, 0x03 hurricane, 0x04 breathing colour, 0x05 breathing, 0x06 static, 0x07 reactive single, 0x08 reactive ripple, 0x09 reactive horizontal, 0x0A waterfall, 0x0B swirl, 0x0C vertical wave, 0x0D sine, 0x0E vortex, 0x0F rain, 0x10 diagonal wave, 0x11 reactive colour, 0x12 ripple, 0x13 off, 0x14 custom. (Identical to the EVision v1 mode table — same firmware lineage.)
- Per-key colours (custom mode 0x14): start → for each key one packet `[2]=0x02, [3]=0x11, [4]=0x03, [1]=keycode + 0x02*(profile−1), [5]/[6]=key address bytes, [8..10]=RGB` → end. Key addresses are per-layout constants (e.g. ANSI Esc = `{0x57, 0x03}` page 0, W = `{0xC3, 0x6F}` page 0, right Ctrl = `{0x6C, 0x17}` page 1; 104-key ANSI table in rgb_keyboard `data.cpp`).
- Active profile: single packet `04 e0 03 04 2c 00 00 00 55 aa ff 02 45 0c 2f 65 03 01 00 <p>` with byte 1 = `0xe0/0xe1/0xe2` and byte 18 = 0/1/2.
- Key remapping: 8 fixed 64-byte packets (ANSI) or 11 (ISO); 3-byte function records (`02 02 <HID code>`, media `03 <b> <c>`, Fn `05 02 02`) placed at per-key (packet, byte) offsets; `+0x02` profile increments on bytes 1 and 6.
- Byte order RGB. Checksum: none on this packet family. Keep-alive: none.
- Flash: three onboard profiles, persistent across power cycles (rgb_keyboard). Custom colours and mode writes persist — restore on exit.
- Known gaps: custom per-key patterns reportedly unreliable on K550/K556/K587 (rgb_keyboard issue #6); K552-KR variant not working upstream (issue #26).

### 7. Keychron stock firmware — effect-page protocol (05ac:024f; also Valkyrie VK99 on other interfaces)

- Transport: HID **feature** reports, 65-byte buffers (report id `0x00` + 64-byte data); each send followed by a feature read (device ACK) and 10 ms pacing.
- Commands (byte 0 = `0x04` header, byte 1 = command): `0x02` communication end, `0x13` write LED special-effect area (byte 8 = number of packets, 0x12 = 18), `0x18`/`0x19` customization on/off, `0xF0` LED effect start (apply).
- The 18-packet transaction: 5 packets × 4 effect-page entries (16 bytes each) → 3 empty packets → 9 packets of colour blocks (576 bytes total = 144 × 4-byte records `0x80 RR GG BB`) → 1 packet repeating the selected effect entry.
- Effect-page entry (16 bytes): `[0]` mode id, `[8]` random-colour switch, `[9]` brightness (0–15), `[10]` speed (0–15), `[11]` direction (0 L→R, 1 R→L, 2 ↓↑, 3 ↑↓), `[14..15]` = `0xAA 0x55` check code. Mode ids: 0x00 custom, 0x01 static, 0x02/0x03 keystroke light/dim, 0x04 sparkle, 0x05 rain, 0x06 random colours, 0x07 breathing, 0x08 spectrum, 0x09/0x0A ring/vertical gradient, 0x0B horizontal wave, 0x0C edges, 0x0D–0x0F keystroke lines/ripples, 0x10–0x13 sequence/wave/tilted/back-forth, 0x80 lights off.
- Static colour: customization on → send transaction with static entry (colour bytes 1–3 = R, G, B of the static entry) and colour block records set to the wanted colour → communication end → `0xF0` apply.
- Per-key direct: the 144-record colour-block area is indexed by the keyboard's **LED wire sequence**, not by matrix position — a per-model sequence map is required (OpenRGB ships one for the K3).
- Byte order RGB. Checksum: only the `AA 55` sentinel. Keep-alive: none.
- Flash: the transaction writes the onboard effect/profile area (persisted). Restore on exit.
- **Identity collision warning:** `05ac:024f` (Apple's VID!) is shared by Keychron K3 v2 optical, Valkyrie VK99/VK99 Pro (usage page 0xFF13, interfaces 2/3, a different 65-byte feature protocol: init `01 04 20 … 08`, then 7 data packets of 16 × 4-byte records keycode+RGB, then terminate; 98/102-key maps) and NuPhy Air60 (Sinowealth ISP per sinowisp). Match on interface number and usage page, and verify with an identity command before writing.

### 8. EVision / Huafenda firmware V2 (320f:5041/5055/50f6, 3299:0012)

- Transport: HID output report 64 bytes + one 64-byte input read per transaction (interface 1, usage page `0xFF1C`); report id byte 0 = `0x04`.
- Packet: `[0]=0x04`, `[1..2]` = checksum16 little-endian = **sum of bytes 3…63**, `[3]` = command, `[4]` = size, `[5..6]` = offset (LE), `[7]` = status (reply; 0 = OK), data at `[8]` (56 bytes max per packet). Replies are validated against the request's command/offset/checksum.
- Commands: `0x01` begin configure, `0x02` end configure, `0x03` read capabilities (reply bytes 0–1 = `AA 55`, byte 5 = colour-map size in LED records, byte 6 = 0x80-byte macro blocks), `0x05` read config, `0x06` write config, `0x0A`/`0x0B` read/write custom colours (10 colour sets, 512 bytes each), `0x12` send dynamic (direct) colours, `0x13` end dynamic colours.
- Config layout: three profiles at `0x01/0x41/0x81` (0x40 bytes each); current-profile byte at `0x00`. Parameter offsets within a profile: `0x00` mode, `0x01` brightness (0–4), `0x02` speed (0 fastest…5 slowest), `0x03` direction, `0x04` random flag (0 or 255), `0x05–0x07` mode colour RGB, `0x08` colour offset, `0x11` LED-mode colour, `0x19` current custom set, `0x1A` logo params, `0x23` logo on/off, `0x24` edge params (Endorfy).
- Mode ids: 0x01–0x14 same table as EVision v1 (0x06 static, 0x14 custom) plus software direct `0xFF`; a secondary effect set (0x00 pulsation … 0x05 off) covers logo/edge zones.
- Static colour: begin → read current profile → write 18-byte parameter block at profile offset → end.
- Per-key direct: write `3 × map_size` bytes of RGB at offset 0 with command `0x12` (per-LED variant: 3 bytes at `led_index*3`); refresh by writing one byte into a blank position; `0x13` ends direct mode. LED order is firmware wire order — per-model key maps shipped (full-size 106, Endorfy 104, 75% 79, WK870 82).
- Byte order RGB. Checksum: the 16-bit byte-sum above. Keep-alive: none; direct mode requires the `0x13` terminator.
- Flash: config and custom-colour writes are wrapped in begin/end configure and **persist** (10 stored custom sets per profile). Direct colours are volatile.

### 9. Holtek (04d9) — A070 mouse, A1FA mousemat, and the Redragon address/data mouse protocol

**A070 generic gaming mouse** (04d9:a070, iface 1, usage page 0xFF00, usage 2):

- 8-byte feature reports. Static colour: `07 0A 00 R G B 00 00` (byte 2 would be a save flag but **saving is not implemented by this firmware** — colour resets on power cycle). Mode: `07 0B 01 <mode> 00 00 00 00` with save flag `0x01` working; modes 0x01–0x04 (breathing variants and rainbow family; exact names per OpenRGB zone logic).
- No checksum, no keep-alive, no per-key. Flash: mode writes persist; colour writes do not.

**A1FA mousemat** (04d9:a1fa, iface 2, usage page 0xFF00; lighting interface has no endpoints on Linux):

- 9-byte feature report: `[1]=0x08`, `[2]` mode (0x00 static, 0x01 breathing, 0x02 neon, 0x03 rainbow), `[3]` brightness, `[4]` speed (0 slowest…5 fastest), `[5]` preset, `[6..8]` R, G, B.
- No checksum; settings are runtime.

**Redragon/Holtek address-data mice** (04d9:fc30/fa7e/fc39/fc3a/fc4d/fc38/fc5f/fc58/fc62/fc5e/fc69/fc40 — M711/M715/M716/M908/M602/M808/M801/M810/M987/M921/M901K-2/M711-FPS): full layout documented in [`redragon.md`](redragon.md) family 4 (16-byte feature report 0x02, command 0xF3 write to 16-bit address, data at byte 8, apply `02 F1 02 04`; colour at 0x0449, mode/speed at 0x044C).

### 10. Hexcore / Obins Lab Anne Pro 2 (04d9:8008/8009/a292/a293, 3311:a297)

- Transport: HID interrupt **output** writes, 64 bytes, interface 1; **50 ms minimum spacing** (the keyboard silently ignores faster frames).
- Direct-LED frame (reverse-engineered by Annemone, implemented in OpenRGB GPL-2.0-or-later):

| Offset | Meaning |
| --- | --- |
| 0–3 | Service header `00 7B 10 41` |
| 4 | `(message_count << 4) | message_index` |
| 5 | Payload length (constant per split) |
| 6–8 | Static message `00 00 7D` |
| 9–11 | Command info `20 03 FF` |
| 12 | `0x02` |
| 13–63 | LED bytes (up to 51 per frame; `floor`-split of the 210-byte frame) |

- A full frame is 5 rows × 14 cells × 3 bytes = 210 bytes; 61 user-addressable keys map into the 70-cell wire matrix (9 unpopulated cells must carry padding bytes). Static colour = one frame with the same RGB everywhere; there is no onboard-effect API in OpenRGB's implementation (effects stay on the keyboard, switched by its own key combos).
- Byte order RGB. Checksum: none. Keep-alive: none beyond re-sending frames. Flash: nothing written (direct stream is volatile) — the safest family in this document.

### 11. Royal Kludge (RK) keyboards (258a:xxxx)

- RK61, RK68 (BT Dual), RK84, RK100, RKG68 use Sinowealth SH68F90-series 8051 MCUs ("BYK916"/"BYK901") — confirmed by ISP-bootloader dumps (sinowisp), matching the brief's 258a assignment. Newer RK boards with Sonix SN32 MCUs exist in the SonixQMK community (flashed with SN32-DFU bootloader `0c45:70xx`).
- The lighting protocol of stock RK firmware is **not** publicly documented in the surveyed projects (no OpenRGB driver; sinowisp covers only the ISP). Recommendation: capture-driven work, gated per model; treat like the 010c direct protocol (feature reports on usage page 0xFF00) as the first hypothesis.
- Non-lighting: battery/charge state over the same vendor HID pages is exposed by battery-monitor community drivers for related Sinowealth boards (medium confidence).

### 12. Instant Microelectronics / E-Signal mice (30fa:1030/1040/1440/1540)

- Transport: HID **feature** report id `0x07`, 8 bytes; interface 1, usage page `0xFF01`, usage `0x0001`.
- Set mode: `[0]=0x07, [1]=0x13, [2]=0xFF, [3]=(mode<<4)|speed, [4]=(direction<<4)|0x0B` (0x0B = LED mask, 11 LEDs), `[5]=0x0F − brightness`. Speed 0–5 (≥6 freezes the effect); brightness 0 (full) – 7 (off).
- Set colour (nibble-packed, inverted): one packet per zone pair, sent for zone indexes i = 0,2,…,10 — `[0]=0x07, [1]=0x14, [2]=(i<<4)|Gn, [3]=(Rn<<4)|Bn` where `Xn = 0xF − X/16` (4-bit per channel, inverted). Ten iterations cover the 11-LED ring.
- Modes: 0x0A direct, 0xFF off, 0x01 multicolour breathing, 0x03 fill/drain, 0x04 loop, 0x06 spectrum, 0x07 rainbow wave, 0x08 breathing, 0x09 breathing (Ant variant), 0xB8 flicker, 0xB9 startreck, 0xBA ripple, 0xBB enraptured.
- Byte order: RGB nibbles, inverted. Checksum: none. Keep-alive: none. Flash: runtime only (no save command observed).
- The brief reports Redragon M711-class mice with ID `04d9:a09f` on this protocol; not confirmed upstream — verify by probe before use.

### 13. PixArt reference-firmware mice (093a) and the 320f wired variants

- Modern budget "WebHID" mice (Glorious O2/D2/I2, ATK, VXE, Incott, Ninjutso, Wraith, MCHOSE-class) ship PixArt reference firmware and enumerate under **VID 093a** (wired/wireless/BT/receiver each a separate PID), with some wired variants under Sinowealth's **320f** VID.
- Transport: HID feature reports (WebHID configurators), typically on vendor usage pages (e.g. Ninjutso Ten: 16-byte feature reports, usage page 0xFF01 usage 0x0001, commands 0x11/0x12/0x13 for charge/battery/online; Incott/Wraith: feature requests 0x09 with opcodes 0x89/0x8F/0x86). All observed flows are sequential request/response with write gaps (5–10 ms) to avoid buffer overflow.
- No complete public lighting spec exists; the community reference is the apricott (Incott) WebHID protocol and per-vendor battery drivers. Glorious Model D2/O2/I2 IDs are registered in OpenMouse's Pixart-family driver but marked "not yet run on hardware".
- Non-lighting (documented): battery %, charging, link state (Ninjutso layout: battery byte 9, charging byte 10, link byte 12 of the reply).
- Confidence for lighting layouts: **low** — recommend capture sessions per model before implementing.

### 14. Westberry (342d)

- Westberry WB32 MCUs power a growing set of budget QMK/VIA boards (e.g. Dark Project KD87A BFG Edition `342d:e393`, Womier-class boards). VIA-supported boards speak the standard VIA raw-HID convention (usage page 0xFF60, usage 0x61) plus QMK RGB Matrix lighting commands, and QMK supports the WB32 `wb32-dfu` bootloader.
- For VIA-firmware devices Lightsmith should treat these as QMK/VIA devices (raw HID channel), not as a proprietary protocol family. Stock (non-VIA) Westberry firmware protocol: not publicly documented in the surveyed projects (low confidence).

### 15. Nuvoton-based (0416 — "2NUC" firmware)

- Pulsar PCMK TKL / KT87 / KT108 keyboards (0416:b23c, product string "Gaming Keyboard" or "KT108 keyboard"): 64-byte HID output reports, report id 1. Effect write: `[1]=0x07` (key LED mode) or `0x08` (logo), `[5]=0x0E` (0x0D for logo), `[6]` mode (0 static, 1 breathe, 2 wave, 3 neon, 4 logo neon, 5 snake, 6 reactive, 7 aurora, 8 ripple, 10 custom), `[7]` brightness, `[8]` speed, bytes 9–14 fg/bg colours, `[15]` direction, `[16]` full-colour flag.
- Per-key direct: 8 packets, report id 1, command 9: `[4]` = packet index 0–7, `[5]` = payload length (0x36 = 54 bytes = 18 RGB triplets, last packet 0x12 = 12 triplets ⇒ 138 LEDs), triplets from byte 6. Colour channels are scaled to **max 0xC1** (193), not 255.
- Identity string: command `01 0D 00…` → ASCII reply at byte 2, e.g. `2NUC,01,KB,FL,K221UKCVRGB,V1.05.03` (the "NUC" marker indicates Nuvoton firmware; Witmod GK8110/GK8120 at 0416:c345, iface 2, use the same request shape with their own info command and are told apart by the model string).
- Byte order RGB. Checksum: none. Flash: the effect write is an onboard setting (OpenRGB marks modes AUTOMATIC_SAVE — restore on exit).

### 16. MosArt (062a)

- MosArt chips appear in office and 2.4 GHz wireless receivers: optical mice `062a:0000/0001`, wireless keyboard/mouse receivers `062a:4101/4102/4106/4108`, Delux M618 Plus vertical-mouse transceiver `062a:4c01`, gamepads `062a:2410`. Interface exposure is plain boot-protocol HID (usage page 0x0001); no vendor RGB control channel is documented in OpenRGB, libratbag, OpenRazer, HeadsetControl, or the kernel.
- Recommendation: out of scope; do not implement lighting for this family (low confidence anything exists beyond fixed rainbow firmware). Battery state via HaloBattery-style hobby drivers is unverified — skip.

## Vendor software

Static inspection of three official Redragon packages (documented in detail in [`redragon.md`](redragon.md#vendor-software), all downloaded from the vendor's own Shopify CDN and never executed) doubles as the OEM-app study for this file:

- The **OemDrv / KeyboardDrv engine** is a generic MFC GUI shared across brands and models; per-model behaviour lives entirely in a plain `Cfg.ini` (INI) next to the executable: `VID`/`PID`/`PID2`, appdir code (`JM03`, `K622RGB`), effect tables (`LedOptN=idx, hw_id, has_speed, has_light, direct, random, color`), DPI lists, sensor id (`Sensor=0x3325`), debounce, per-button function records, `[DEV_1]` blocks with `CID`/`MID` (chip id / model id) that the engine reads back from the device (`FindDev: looking for VID=%04x, PID=%04x, PID2=%04x`; `CID=%x, MID=%x` debug strings). Keyboard apps additionally load a binary per-key matrix file (`KBMatrix.bin`).
- **Loadable vendor DLLs:** `Lowerdev.dll` (57,856 B) exports `FindHidDevice, OpenHidDevice, SetFeature, GetFeature, SetOutputReport, GetInputReport, GetProductID, GetProductString, GetVendorString, GetSerialNumber, GetVersionNumber` — a thin HID wrapper a third-party program could load at runtime; licence terms are not stated (proprietary freeware; assume no redistribution rights). `InitSetup.dll` exports `SetupInit`. Mouse packages ship no SDK DLL at all (direct `HID.DLL`/`SETUPAPI.dll` use).
- Newer Redragon magnetic-switch boards (K716) ship a "Web Driver" (browser-based configurator) per the vendor's guide document — the same WebHID pattern the PixArt-firmware ecosystem uses.
- Sizes/packages: K629 zip 2,792,312 B (Inno Setup inside); M914 zip 2,758,464 B (Inno Setup); K552-KRS exe 14,862,400 B (Delphi wrapper with a proprietary `zlb` payload that could not be unpacked statically — skipped).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Sinowealth mouse config layout (offsets, effect ids, commands) | High | Two independent implementations (libratbag MIT + OpenRGB GPL-2.0-or-later) agree on struct and offsets; widely deployed |
| RBG colour-order variant on Glorious mice | High | libratbag per-device `LedType` and OpenRGB's explicit R/B/G writes |
| GMOW 65-byte protocol | Medium-High | Single OpenRGB implementation, firmware-version flow documented; not hardware-tested here |
| 10c keyboard direct packet + model gating | Medium-High | Fresh upstream driver with explicit model table; no hardware test here |
| 90 keyboard (Thor 300) packet family | Medium | Untagged OpenRGB source (facts extracted, not ported); no hardware test |
| Sonix stock packet protocol (params, modes, per-key addressing) | High | rgb_keyboard (GPL-3.0) fully implements and documents it; mode table cross-matches OpenRGB EVision v1 |
| Keychron effect-page transaction | Medium-High | OpenRGB GPL-2.0-or-later driver incl. a doc-comment of the original PDF and its corrections |
| EVision V2 checksum and config map | High | Clean upstream implementation with reply validation; matches v1 mode table |
| 05ac:024f shared by Keychron/Valkyrie/NuPhy | High | Three separate OpenRGB/sinowisp sources |
| Anne Pro 2 frame format | High | Annemone-derived, implemented upstream; only direct mode, low risk |
| Instant mouse nibble colour encoding | Medium | Single implementation with an explicit packet comment; unusual encoding deserves a hardware test |
| PixArt 093a lighting layouts | Low | Ecosystem is WebHID and per-vendor; IDs confirmed, layouts not |
| Westberry = VIA/QMK raw HID for supported boards | Medium | VIA database entry confirms one board; generalisation to all Westberry boards unverified |
| Nuvoton/Winbond 0416 protocol incl. 0xC1 colour cap | Medium-High | Detailed upstream implementation with identity-string evidence ("2NUC") |
| MosArt has no documented lighting control | Medium (evidence of absence) | Absent from all surveyed projects and kernel docs |
| Redragon vendor Cfg.ini identities (258a:0049, 25a7:fa7b/c) | High | Read directly from the vendor's own files |

No claim in this file was verified against hardware by us.

## Implementation recommendation

- **Protocol-pack (data-driven) candidates** — fixed templates + per-device rows:
  - Sinowealth mice (classic): needs a small engine extension (read-config → patch offsets → write-config with 50 ms settle), but all behaviour is offsets in a table; one pack covers Glorious + dozens of rebrands. Ship per-device colour-order flag (RGB/RBG).
  - EVision v1 and V2 keyboards: begin/end framing + checksum + per-key address tables as data files. One engine, two pack versions.
  - Holtek A070/A1FA and the Redragon address/data mice: trivial packs (feature id, size, address table, apply packet).
  - Instant mice: pack with nibble-inverted colour encoding and a "send N times" loop directive.
  - Nuvoton/Winbond 0416: pack with 8-packet per-key layout and a 0xC1 colour scaler.
- **Real code required**:
  - Keychron effect-page protocol (18-packet transaction with ACKs and per-model LED sequence maps) — small driver, worth it given the Keychron/Valkyrie/NuPhy ecosystem.
  - Sinowealth 10c direct mode (model-id gating, 520-byte reports, 1 ms pacing) — small driver.
  - GMOW (three-packet mode/brightness transactions) — small driver.
  - Anne Pro 2 (frame splitting, matrix padding) — small driver, but safely isolated.
  - PixArt 093a family — do not implement from this document; run capture sessions per model first.
- **Explicitly refuse**: Sinowealth ISP bootloader, Sonix SN32-DFU (`0c45:70xx`), the `0x75` DFU command, and any device whose identity probe (model id / product string / usage page) does not match the pack — the 258a:0049/0016 and 05ac:024f collisions are documented bricking and mismatch hazards.
