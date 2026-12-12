# Redragon protocol notes

Redragon does not manufacture its own silicon: its budget and mid-range peripherals are built on a handful of OEM controller chips that are shared with dozens of other brands, so a Redragon driver is really a driver for an OEM chipset. Keyboards split into three families: (1) Sonix SN32-based boards running the EVision/Huafenda firmware (VID 0c45, PIDs 5004/5104/5204/672e — K556/K582/K589/K587/Mitra, K552, K550, K512), controlled by a simple packetised HID protocol; (2) Sinowealth SH68F90x ("BYK916") 8051-based boards (VID 258a, e.g. K686 Eisa Pro at 258a:010c, K629-RGB at 258a:0049), controlled with 520-byte HID feature reports (per-key direct) or not publicly documented at all; and (3) a handful of special cases. Mice split into two big families: Holtek-firmware mice (VID 04d9, PIDs fc30/fa7e/fc5f… — M711, M716, M908, M808…) with a tiny 16-byte address/data feature-report protocol, and Areson-firmware mice (VID 25a7 — M914, M901P-KS) with a 17-byte feature report protected by a simple checksum. Worth implementing first: the EVision keyboard protocol (largest installed base, GPL-2.0-or-later reference code exists) and the Holtek mouse protocol (trivial, also GPL-2.0-or-later); the Areson protocol is nearly as easy. Avoid the 258a keyboard PIDs 0049/0016 for now: OpenRGB had to disable its detectors because those PID pairs are reused by other brands' keyboards and misprobing bricks devices.

## Sources

Open-source (read-only clones under `D:\LightsmithRE\_src\`; SPDX tags read from the first 20 lines of every file used):

- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — `Controllers/`:
  - `RedragonController/RedragonControllerDetect.cpp` — `GPL-2.0-or-later`
  - `RedragonController/RedragonMouseController.cpp` — `GPL-2.0-or-later`
  - `RedragonController/RedragonMouseController.h` — `GPL-2.0-or-later`
  - `RedragonController/RGBController_RedragonMouse.cpp` — `GPL-2.0-or-later`
  - `RedragonController/RGBController_RedragonMouse.h` — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthControllerDetect.cpp` — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthKeyboard10cController/*` (controller, devices) — `GPL-2.0-or-later`
  - `SinowealthController/SinowealthKeyboardController/*`, `SinowealthKeyboard16Controller/*`, `SinowealthKeyboard90Controller/*` — **untagged** (facts only, no porting)
  - `EVisionKeyboardController/EVisionKeyboardController/*` — `GPL-2.0-or-later`
  - `AresonController/AresonController.cpp/.h/AresonControllerDetect.cpp` — `GPL-2.0-or-later`
  - `InstantMouseController/*` — `GPL-2.0-or-later`
  - `KeychronKeyboardController/*` — `GPL-2.0-or-later`
  - `ValkyrieKeyboardController/*` — `GPL-2.0-or-later`
  - `AnnePro2Controller/*` — `GPL-2.0-or-later`
  - `HoltekController/*` — `GPL-2.0-or-later`
  - `A4TechController/*` — `GPL-2.0-or-later`
  - Historical (current master pre-EVision-detect renames) — the GitLab blob `EVisionKeyboardControllerDetect.cpp` @ d8f28b5 first documented the Redragon keyboard PIDs (K550 = 0x5204, K552 = 0x5104, K556 = 0x5004) — `GPL-2.0-or-later`
- rgb_keyboard (dokutan/rgb_keyboard) — https://github.com/dokutan/rgb_keyboard — **GPL-3.0-or-later**: `include/rgb_keyboard.h`, `include/writers.cpp`, `include/data.cpp`, `include/helpers.cpp`, `README.md` (protocol details for 0c45:652f/7903/5004/5104/5204/8520/672e)
- rgb-keyboard-studio (fedecarpi) — https://github.com/fedecarpi/rgb-keyboard-studio — GPL-3.0 fork; README device/PID table for Redragon keyboards
- k552-studio (kgalvezgonzalezz) — https://github.com/kgalvezgonzalezz/k552-studio — MIT; README confirms newer K552 RGB units enumerate as `0c45:5004`
- sinowisp, formerly sinowealth-kb-tool (karstx) — https://github.com/karstx/sinowisp — MIT; README ISP-bootloader and MCU table (Redragon K5xx/K6xx keyboards = Sinowealth SH68F90A / label "BYK916", etc.)
- SonixQMK docs — https://sonixqmk.github.io/SonixDocs/ (MCU/rebrand table: EVision VS11K09A* = Sonix SN32F248/248B, VS11K13/15/16/17/20A = SN32F268; HFD2201KBA/HFD64KG800 = SN32F248B, HFD48KP500 = SN32F268) and https://sonixqmk.github.io/qmk_docs/flashing (SN32-DFU bootloader VID/PID table)
- SonixQMK/SonixFlasherC — https://github.com/SonixQMK/SonixFlasherC — README bootloader VID/PID table and `--reboot sonix|evision|hfd` semantics
- mouse_m908 (dokutan) — https://github.com/dokutan/mouse_m908 — GPL-3.0, independent implementation for several of the same Holtek-firmware Redragon mice (consulted for support-matrix cross-check only)

Vendor software (downloaded from the official redragon.com Shopify CDN, see Vendor software section).

## Device table

Keyboard VID/PIDs are confirmed by OpenRGB detectors and rgb_keyboard; mouse VID/PIDs by OpenRGB detectors and (for M914) the vendor app's `Cfg.ini`.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Redragon K556 Devarajas RGB | keyboard | 0c45:5004 | HID output (iface 1, usage page 0xFF1C) | EVision v1 (Sonix SN32) | OpenRGB EVision detect; rgb_keyboard |
| Redragon K589 Shrapnel | keyboard | 0c45:5004 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | rgb-keyboard-studio fork table |
| Redragon K587 PRO Magic Wand | keyboard | 0c45:5004 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | rgb-keyboard-studio fork table |
| Redragon K582 Surara RGB | keyboard | 0c45:5004 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | rgb-keyboard-studio fork table |
| Redragon Mitra RGB | keyboard | 0c45:5004 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | rgb_keyboard / fork table |
| Redragon K552 Kumara RGB (TKL, older) | keyboard | 0c45:5104 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | OpenRGB detect (historical), rgb_keyboard |
| Redragon K552RGB-1 / newer K552 RGB | keyboard | 0c45:5004 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | k552-studio README |
| Redragon K550 Yama RGB | keyboard | 0c45:5204 | HID output (iface 1, 0xFF1C) | EVision v1 (Sonix SN32) | OpenRGB detect, rgb_keyboard |
| Redragon K512 | keyboard | 0c45:672e | HID interrupt OUT (iface 1) | EVision v1 (Sonix SN32) | rgb_keyboard / fork table |
| Redragon K686 Eisa Pro | keyboard | 258a:010c | HID feature report 0x06 (iface 1, usage 0xFF00:1) | Sinowealth SH68F90x keyboard | OpenRGB SinowealthKeyboard10c |
| Redragon K629-RGB | keyboard | 258a:0049 | HID feature (unknown layout) | Sinowealth "K916 RGB" app family | vendor Cfg.ini (downloaded) |
| Redragon M711 Cobra | mouse | 04d9:fc30 | HID feature report 0x02 (iface 2, usage page 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M711-FPS-1 Cobra FPS | mouse | 04d9:fc62 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M715 Dagger | mouse | 04d9:fc39 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M716 Inquisitor | mouse | 04d9:fc3a | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M908 Impact | mouse | 04d9:fc4d | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M602 Griffin | mouse | 04d9:fc38 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M808 Storm | mouse | 04d9:fc5f | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M801 Sniper | mouse | 04d9:fc58 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M810 Taipan | mouse | 04d9:fa7e | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M987 Reaping | mouse | 04d9:fc69 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M921 Azzinoth | mouse | 04d9:fc40 | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M901-K-2 Perdition | mouse | 04d9:fc5e | HID feature report 0x02 (iface 2, 0xFFA0) | Holtek-firmware mouse | OpenRGB RedragonMouse |
| Redragon M914 NIX (wired) | mouse | 25a7:fa7b | HID feature report 0x08 (iface 1, usage page 0xFF02, usage 2) | Areson mouse | OpenRGB Areson; vendor Cfg.ini |
| Redragon M914 NIX (wireless) | mouse | 25a7:fa7c | HID feature report 0x08 (iface 1, 0xFF02) | Areson mouse | OpenRGB Areson; vendor Cfg.ini PID2 |
| Redragon M901P-KS (wired) | mouse | 25a7:fa08 | HID feature report 0x08 (iface 1, 0xFF02) | Areson mouse | OpenRGB Areson |
| Redragon M901P-KS (wireless) | mouse | 25a7:fa07 | HID feature report 0x08 (iface 1, 0xFF02) | Areson mouse | OpenRGB Areson |

Not listed for lack of a confirmed ID: K530/K617/K618/K630/K633/K641/K647/K652/K658 (Sinowealth SH68F90A "BYK916" per sinowisp, but public PIDs unverified), K565/K599/K67x/K68x/K7xx vendor-app models, and the FL·ESPORTS F11's 258a:0049 sibling protocol.

## Protocol families

### 1. EVision / Huafenda keyboard v1 (Sonix SN32 hardware) — K552/K556/K582/K589/K587/K550/K512/Mitra

- Transport: HID interrupt **output** reports, 64 bytes each (`hid_write`), each write followed by one 64-byte interrupt **input** read (device ACK). Interface 1, usage page `0xFF1C`. On GMMK/Tecware (0c45:652f) the same packets go to interrupt OUT endpoint `0x03` with the ACK on `0x82`; the Ajazz AK33 (0c45:7903) variant instead uses a USB class-specific control transfer: bmRequestType `0x21`, bRequest `0x09` (SET_REPORT), wValue `0x0204` (output, report id 4), wIndex `0x0001` (interface 1), then reads `0x82`.
- Report id: byte 0 of every packet is `0x04`; the 64-byte buffer includes the report-id byte (65 bytes on the wire with hidapi numbering, 64 bytes of payload semantics in the projects' terms).
- Packet layout:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | 0x04 |
| 0x01 | 1 | Parameter address, low (per-profile: profile 1 base, profile 2 `+0x2A`, profile 3 `+0x54`) | varies |
| 0x02 | 1 | Sub-index / direction flag (direction writes use 0x00/0x01; color write uses 0x02) | varies |
| 0x03 | 1 | Command | 0x06 set parameter; 0x11 write per-key color |
| 0x04 | 1 | Size / color-flag | varies |
| 0x05 | 1 | Parameter id or key address byte A | varies |
| 0x06 | 1 | Key address byte B (per-key writes; `+0x02` per profile) | varies |
| 0x07 | 1 | Unused | 0x00 |
| 0x08… | 56 | Value or RGB data (see below) | varies |

- Framing packets: begin = `04 01 00 01` (rest zero); end = `04 02 00 02`. Every settings write sequence is: begin packet, settings packet(s), end packet.
- Parameter ids (in byte 0x05) with values at byte 0x08:
  - `0x01` brightness: value 0x00–0x09 (9 = brightest); address byte 0x01 = `0x08 + brightness`.
  - `0x02` speed: value 0x00–0x03 (0 = fastest); address byte 0x01 = `0x0D - speed`; device value byte 0x08 = `0x04 - speed`.
  - `0x03` direction: left `0x08=0xFF`, right `0x08=0x00`; address byte 0x01 = `0x09` (left) / `0x0A` (right).
  - `0x04`/`0x05` colour: two packets. Packet A selects rainbow flag: address `0x0B` (fixed colour) or `0x0C` (rainbow, `0x08=0x01`), parameter byte 0x05 = 0x04. Packet B: byte 0x02 = 0x02, byte 0x04 = 0x03, parameter 0x05 = 0x05, bytes 0x08/0x09/0x0A = R, G, B.
  - `0x08` reactive-colour variant: address `0x0F`–`0x12`, value 0x00=red, 0x01=yellow, 0x02=green, 0x03=blue.
  - `0x0F` polling rate: address `0x16`–`0x19`, value 0x00=125 Hz, 0x01=250, 0x02=500, 0x03=1000.
  - `0x00` mode: address 0x08 + mode index (see mode table), device mode id at byte 0x08.
- Device mode ids (byte 0x08 of mode packet; identical to the OpenRGB EVision mode enum): 0x01 horizontal wave, 0x02 pulse, 0x03 hurricane, 0x04 breathing (colour), 0x05 breathing, 0x06 fixed/static, 0x07 reactive single, 0x08 reactive ripple, 0x09 reactive horizontal, 0x0A waterfall, 0x0B swirl, 0x0C vertical wave, 0x0D sine, 0x0E vortex, 0x0F rain, 0x10 diagonal wave, 0x11 reactive colour, 0x12 ripple, 0x13 off, 0x14 custom.
- Static colour sequence (whole device): begin → mode packet (id 0x06) → colour packets A+B → end.
- Per-key direct colours: there is **no** live direct mode in this firmware; per-key colour is the "custom" onboard mode (0x14). Sequence: begin → for each key one packet with byte 0x02 = 0x02, byte 0x03 = 0x11, byte 0x04 = 0x03, byte 0x01 = key code + `0x02*(profile-1)`, bytes 0x05/0x06 = key address (per-layout table, e.g. ANSI Esc = `{0x57, 0x03}` page 0), bytes 0x08–0x0A = R, G, B → end. Key addresses are fixed per physical layout and must be shipped as data (rgb_keyboard's `keycodes_ansi` table covers 104 keys; Esc `{0x57,0x03,0x00}` … Int_Key `{0x4F,0x3B,0x01}`).
- Active profile switch: single packet `04 e0 03 04 2c 00 00 00 55 aa ff 02 45 0c 2f 65 03 01 00 <profile>` where byte 1 = `0xe0`/`0xe1`/`0xe2` and byte 18 = 0/1/2.
- Byte order: RGB.
- Checksum: **none** on this v1 packet family (checksum appears only in the newer EVision V2 firmware, see the chipset file).
- Keep-alive: none.
- Flash: all of the above write into one of **three onboard profiles that persist across power cycles** (rgb_keyboard README: "all settings are stored on the keyboard"). Custom per-key colours and mode writes are therefore persistent-memory writes — Lightsmith must read/restore the previous state rather than leaving a "custom" profile behind.
- Non-lighting: polling rate (above), full key remapping via 8 fixed 64-byte packets (ANSI) / 11 (ISO) containing 3-byte records (record layout `{type, 0x02, keycode}`; media keys use type 0x03) placed at per-key offsets, with `+0x02` profile increments on bytes 1 and 6; macros exist behind the same protocol (compile-time optional in rgb_keyboard).

### 2. Sinowealth SH68F90x keyboard (258a:010c) — K686 Eisa Pro (and Aula/LEOBOG/Kreo siblings)

- Transport: HID **feature** report, report id `0x06`, total report 520 bytes. Interface 1, usage page `0xFF00`, usage `0x0001`.
- Identity read: send feature `06 82 01 00 01 00 06` (rest zero, 520 bytes); the reply carries the model id at byte 13. Known model ids: 0x05 and 0x20 = Redragon K686 Eisa Pro (full size), 0xCD = AULA F75, 0x0B = AULA F87 Pro, 0xA4 = AULA F99, 0xA3 = LEOBOG Hi75C Pro, 0xBE = Kreo Swarm 75.
- Per-key direct sequence (the only mode the OpenRGB driver implements): one 520-byte feature report, byte 0x00 = 0x06, byte 0x01 = 0x08, byte 0x04 = 0x01, byte 0x06 = 0x7A, byte 0x07 = 0x01, then RGB triplets from byte 0x08 onward (one per key, ~113 keys for full size), 1 ms pause between frames. Repeat for each animation frame; the keyboard also needs the onboard effect switched to the direct/custom state by the same packet family.
- Byte order: RGB. Checksum: none. Keep-alive: none observed.
- Flash: the direct stream is volatile; the read-modify-write configuration commands (`0x82` read; there is a `0x83`-family write in the related untagged OpenRGB keyboard code) touch the onboard profile memory. The related OpenRGB keyboard drivers for PIDs 0016/0049 are **untagged** sources and are disabled upstream because the same VID:PID pairs ship in keyboards from several brands and misprobing bricked Redragon keyboards — do not probe blindly; gate on the model-id byte.
- Non-lighting: macros/remapping exist in the OEM app (see K629 notes); protocol not publicly documented.

### 3. Sinowealth "K916 RGB" app family (258a:0049) — K629-RGB

- No public protocol documentation exists in the projects surveyed. The vendor app (`KeyboardDrv.exe` + `Lowerdev.dll`, see Vendor software) drives it over HID feature reports via a generic `SetFeature`/`GetFeature` DLL, matches `USB#VID_258A&PID_0049`, and reads the per-key matrix from a `KBMatrix.bin` data file. The Cfg.ini effect table ("//K916 RGB") lists 21 onboard effects with hardware ids 0–31, speed/brightness/direction/random flags — the same effect-list shape as the 010c keyboard family.
- Treat as undocumented; if pursued, capture first, and gate on the model-id byte (258a:0049 is shared with FL·ESPORTS F11, and OpenRGB disabled its 0049/0016 keyboard detectors after bricking incidents).

### 4. Holtek-firmware mouse (04d9:fcxx / fa7e) — M711, M715, M716, M908, …

- Transport: HID **feature** report, report id `0x02`, total 16 bytes. Interface 2, usage page `0xFFA0`.
- Packet layout:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | 0x02 |
| 0x01 | 1 | Command | 0xF3 write / 0xF1 apply |
| 0x02 | 1 | Address low | varies |
| 0x03 | 1 | Address high | varies |
| 0x04 | 1 | Data length | varies |
| 0x05–0x07 | 3 | Unused | 0x00 |
| 0x08… | 8 | Data bytes | varies |

- Apply packet: `02 F1 02 04` (rest zero) — commits pending writes.
- Static colour: write 3 bytes R,G,B to address `0x0449`, then apply. Byte order RGB.
- Mode + colour + speed: write 6 bytes to `0x0449`: R, G, B, `0x01` (on), speed, mode; then apply. Mode values: 0x00 wave, 0x01 random breathing, 0x02 static, 0x04 breathing, 0x08 rainbow, 0x10 flashing. Speed is a small index (1–5 observed upstream).
- Per-key direct: not available (single-zone mice).
- Checksum: none. Keep-alive: none.
- Flash: writes go to the active configuration; the constructor immediately writes profile byte `0x002C = 0x01` + apply, indicating writes land in a stored profile. Treat mode/colour writes as persistent until proven otherwise (Lightsmith should restore the previous values on exit).
- Non-lighting: DPI, polling rate, button mapping and macros are exposed by the OEM app for the same family (see M914 app section for the Areson variant); the Holtek-family protocol for these is address/data writes in the same 0xF3 shape but the public addresses are not documented in the surveyed code.

### 5. Areson mouse (25a7) — M914 NIX, M901P-KS

- Transport: HID **feature** report, report id `0x08`, total 17 bytes. Interface 1, usage page `0xFF02`, usage `0x0002`.
- Packet layout:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | 0x08 |
| 0x01 | 1 | Command | 0x07 |
| 0x02–0x03 | 2 | Unused | 0x00 |
| 0x04 | 1 | Marker | 0xA0 |
| 0x05 | 1 | Length | 0x07 |
| 0x06 | 1 | Mode | see below |
| 0x07–0x09 | 3 | Colour R, G, B | varies |
| 0x0A | 1 | Speed-dependent timing byte (lookup, see below) | varies |
| 0x0B | 1 | Brightness (lookup) | varies |
| 0x0C | 1 | Checksum: `0x55 − (byte6+byte7+byte8+byte9+byteA+byteB)` (mod 256) | computed |
| 0x0D–0x0F | 3 | Unused | 0x00 |
| 0x10 | 1 | End marker | 0x4A |

- Modes: 0x00 rainbow wave, 0x01 breathing, 0x02 static, 0x03 spectrum cycle, 0x04 off, 0x05 single-colour wave, 0x07 colourful breathing.
- Speed/brightness are 1–10 UI values mapped through lookup tables: rainbow wave uses a low-speed table (0x2D, 0x28, 0x23, 0x1E, 0x19, 0x13, 0x0F, 0x0A, 0x05, 0x03); the other animated modes use a high table (0xFF, 0xE6, 0xD2, 0xBE, 0xAA, 0x96, 0x82, 0x6E, 0x46, 0x28); brightness maps 1–10 to 0x19…0xFF in steps of 25 (0x19, 0x32, 0x4B, 0x64, 0x7D, 0x96, 0xAF, 0xC8, 0xE1, 0xFF).
- Static colour: mode 0x02 with the RGB triple at bytes 7–9; speed byte 0x00, brightness byte per table. Byte order RGB.
- Per-key direct: not available (single-zone).
- Checksum: the one-byte 0x55-based sum above — exact algorithm stated in the table.
- Keep-alive: none.
- Flash: mode/colour writes are runtime settings of the active profile; the vendor app additionally exposes DPI, debounce, LOD, sleep timeout, button mapping and report rate (see Vendor software `[DEV_1]` block) — treat lighting as volatile but verify on hardware.
- Non-lighting: the vendor Cfg.ini shows DPI list 500/1000/2000/3000/5000, sensor id `0x3325` (PixArt PAW3325), debounce 8 ms, report-rate byte `DR=0x125`, and per-button function records `0x01,0x11,0x00,0x01` style — the same OEM app engine reads/writes these via HID, layout not publicly documented.

### 6. Special cases and caveats

- Some Redragon wireless mice (M914/M901P-KS wireless variants) enumerate with the *same* PIDs wired/wireless pair — both are covered by the Areson rows above.
- Redragon M711 units with an alternate ID `04d9:a09f` are reported in community material (task brief); not confirmed in OpenRGB master, so no table row. If encountered, expect the Instant Microelectronics protocol (see `oem-chipsets.md`).
- Sinowealth ISP bootloader: Sinowealth-based Redragon keyboards (K530, K614, K617, K618, K630, K633, K641, K647, K652, K658 — SH68F90A/"BYK916") expose an 8051 ISP bootloader that can read/overwrite the whole flash (sinowisp). Lightsmith must never send bootloader commands; avoid the `0x75` DFU command in Sinowealth mouse config protocols too.

## Vendor software

All three packages were downloaded from the vendor's own site (redragon.com Shopify CDN), extracted statically (7-Zip / innoextract), and never executed. Work directory `D:\LightsmithRE\redragon\` (outside the repository).

1. **Redragon K629-RGB keyboard software** — `K629-RGB_Setup_V1.6.6_20220820.zip`, 2,792,312 bytes — https://cdn.shopify.com/s/files/1/0655/1289/8735/files/K629-RGB_Setup_V1.6.6_20220820.zip — Inno Setup inside (`K629-RGB Setup V1.6.6 20220820.exe`, 2,911,550 bytes). Extracted payload: `KeyboardDrv.exe` (2,133,952 B, MFC GUI), `Lowerdev.dll` (57,856 B), `InitSetup.dll`, `Cfg.ini` (device database), `skins\*.png` UI assets, `Text\en\text.xml` strings, plus `localappdata\K622RGB\lang.ini`.
   - `Cfg.ini` device database (INI): `[OPT]` with `Title=Redragon K629-RGB`, **`VID=0x258A`, `PID=0x0049`**, appdir `K622RGB`, profile/UI geometry, and an effect table `LedOptN=idx, hw_effect_id, has_speed, has_light, direct, random, color` (21 rows, hardware effect ids 0–31, comment "//K916 RGB"); `[KEY]` section maps every key to screen position + HID keycode (`K2=54,10,80,39, 0x02,0x70,0x00,6,1`).
   - `KeyboardDrv.exe` strings: matches devices by `USB#VID_%04x&PID_%04X`, loads a device DLL by the pattern `%s%s.dll` (`Lowerdev.dll`), and reads `%s\KBMatrix.bin` ("Open Matrix.bin failed.") — the per-key LED matrix layout is a **binary data file**, not shipped in this package (materialised at install/runtime by `InitSetup.dll`).
   - `Lowerdev.dll` exports (PE export table): `FindHidDevice`, `OpenHidDevice`, `SetFeature`, `GetFeature`, `SetOutputReport`, `GetInputReport`, `GetProductID`, `GetProductString`, `GetVendorString`, `GetSerialNumberString`, `GetVersionNumber`. It is a thin hidapi-style wrapper (imports `HID.DLL`, `SETUPAPI.dll`, and `HidParse.dll`). A third-party program *could* load this DLL at runtime — it is plain Win32 — but no licence terms permitting reuse are stated; treat as proprietary freeware, useful only as protocol-observation reference.
2. **Redragon M914-RGB mouse software** — `REDRAGON_M914-RGB_Setup_v1.0_20230529.zip`, 2,758,464 bytes — https://cdn.shopify.com/s/files/1/0655/1289/8735/files/REDRAGON_M914-RGB_Setup_v1.0_20230529.zip — Inno Setup payload: `OemDrv.exe` (2,214,400 B, MFC GUI), `Cfg.ini`, `skins\` (including `3305\mouse_led.png` device art), `Text\en\text.xml`.
   - `Cfg.ini` device database: `[OPT]` with `Title=REDRAGON M914`, **`VID=0x25A7`, `PID=0xFA7B`, `PID2=0xFA7C`**, appdir `JM03`; `[DEV_1]` block: `CID=0x33`, `MID=0x05`, `Sensor=0x3325` (PAW3325), `ShowLOD=1`, sleep table, `DPI=500,1000,2000,3000,5000`, DPI colour list, `KM=18` button count with per-button function records (`K1_1=0x01,0x11,0x00,0x01` … `K10_1=0x08,0xA2,0x00,0x06`), `DR=0x125` (report rate), `Debounce=8`.
   - `OemDrv.exe` strings reveal the engine's device model: `FindDev: looking for VID=%04x, PID=%04x, PID2=%04x`, `m_hCmd=%x, m_hNotify=%x, CID=%x, MID=%x, VID=%04x, PID=%04x` — i.e. the app probes CID/MID from the device and reads all behaviour knobs from `Cfg.ini`, making this a genuinely **data-driven device database** (one engine, many models). Uses `HID.DLL`/`SETUPAPI.dll` directly; no vendor SDK DLL ships in this package.
3. **Redragon K552-KRS keyboard software** — `Redragon_K552-KRS_Mechanical_Gaming_Keyboard_setup_1.0.4.6_1.exe`, 14,862,400 bytes — https://cdn.shopify.com/s/files/1/0655/1289/8735/files/Redragon_K552-KRS_Mechanical_Gaming_Keyboard_setup_1.0.4.6_1.exe — Delphi installer wrapper containing a proprietary compressed payload (magic bytes `7a 6c 62` "zlb"). Neither 7-Zip nor innoextract could unpack it statically; skipped per the brief's rules. No files were executed.

General observations for Lightsmith: the same OEM app engine (OemDrv/KeyboardDrv, appdir codes like `JM03`, `K622RGB`) is shared across brands; device identity and behaviour live entirely in `Cfg.ini`; per-key matrix layouts live in `KBMatrix.bin`; the only loadable third-party-friendly DLL seen is the generic `Lowerdev.dll` HID wrapper (exports above). Nothing here is licensed for redistribution.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| EVision v1 packet layout, params, mode ids, per-key addressing (0c45 Redragon keyboards) | High | Two independent GPL implementations agree (OpenRGB EVision driver and rgb_keyboard), same mode ids cross-checked |
| EVision v1 writes persist in 3 onboard profiles | High | rgb_keyboard README states settings are stored on the keyboard; multiple profiles implemented |
| Holtek mouse 0x02/16-byte address-data protocol and addresses 0x0449/0x044C | High | Single clean GPL-2.0-or-later implementation (OpenRGB), 12 PIDs registered; untested on hardware here |
| Holtec-family writes persist across replug | Medium | Constructor writes profile byte + apply, but no explicit documentation; needs hardware check |
| Areson 17-byte protocol incl. checksum formula | High (protocol) / Medium (persistence) | OpenRGB GPL-2.0-or-later implementation; vendor Cfg.ini corroborates VID/PID/CID/MID; persistence unverified |
| K686 Eisa Pro = 258a:010c model ids 0x05/0x20 and 520-byte direct report | Medium-High | Fresh upstream OpenRGB driver (Nov 2025), GPL-2.0-or-later; not hardware-tested here |
| K629-RGB = 258a:0049 | High (identity) / n.a. (protocol) | Vendor Cfg.ini read directly; protocol undocumented |
| Sinowealth SH68F90A/"BYK916" MCU in K530/K6xx keyboards | High | sinowisp tested read/write on listed models |
| 04d9:a09f = alternate M711 ID using Instant protocol | Low | Brief/community claim only; absent from surveyed detectors |
| Vendor apps are safe to inspect but proprietary | High | Direct inspection; no licence text found permitting reuse |

Nothing in this file has been tested on hardware by us; all protocol content derives from public reverse-engineering projects and static inspection of vendor data files.

## Implementation recommendation

- **Generic data-driven HID "protocol pack" candidates** (fixed packet templates, colour bytes at fixed offsets, optional checksum — no code per device):
  - Holtek-firmware mice: one pack template (feature report 0x02, addr/len/data + apply), per-device rows = PID + single-LED zone. Perfect fit.
  - Areson mice: one pack template with a `checksum = 0x55 − sum(bytes 6..11)` field and two lookup tables (speed, brightness). Perfect fit.
  - EVision v1 keyboards: pack engine needs three extra features: begin/end framing, per-key addressing via a shipped key-address table (the `KBMatrix.bin` equivalent), and "persisted profile" flag so the daemon can restore state. Still data-driven; the key-address tables are per-layout data files (ANSI/ISO/TKL).
- **Needs real code** (stateful sequences, read-modify-write, model gating):
  - Sinowealth 010c keyboard direct mode (520-byte feature report with 1 ms pacing and model-id gating) — small driver.
  - Everything touching 258a:0049/0016 keyboards — real code **and** conservative detection (model-id check) because shared PIDs brick devices; recommend not implementing until a safe identity probe is proven.
  - K552/K556 custom-mode writes on units whose firmware differs (K550/K556/K587 custom patterns are reported unreliable in rgb_keyboard issue #6) — keep to the effect mode set and verify per model.
- **Do not implement**: ISP/bootloader commands of any family (Sinowealth ISP, Sonix SN32-DFU); the `0x75` DFU command in Sinowealth mice.
