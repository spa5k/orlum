# Roccat / Turtle Beach protocol notes

Roccat (USB vendor id `1e7d`; Turtle Beach, its parent since 2019, uses `10f5`) is really one protocol design in several dialects, which makes it unusually tractable: (1) the **Vulcan keyboard family** (Vulcan 100/120/TKL/Pro/TKL Pro, Vulcan II / II Mini / II Max, Pyro, Magma, Magma Mini, plus Turtle Beach-branded Vulcan II units under VID `10f5`) uses two HID interfaces — a control interface carrying feature reports (device info `0x0F`/`0x09`, direct-mode switch `0x15`/`0x0E`, hardware-mode frame `0x0D`/`0x11` with a trailing 16-bit sum checksum, ready poll `0x04`, keepalive `0x13`) and an LED interface receiving column-major RGB frames as 65-byte output reports tagged `A1`; (2) the **Aimo mouse generation** (Kone Aimo, Kone Pro/Pro Air, Kone XP, Burst Core/Pro/Pro Air, Kova) shares a `0E 06 01 01 00 FF` software-mode switch and per-model direct/flash report shapes, with 16-bit-sum checksums on every flash-profile write — those flash writes are exactly what Lightsmith must avoid, favouring the volatile direct/live packets; (3) the **older Kone XTD** uses a profile-oriented feature-report family (`0x04/0x05/0x06/0x09`) plus a clean volatile "talk" report `0x10` for live colours; (4) **Sense Aimo** mousepads and **Horde Aimo** keyboard use small feature-report zone protocols; and (5) **Elo headsets** use `FF xx` output reports with mandatory inter-packet delays. HeadsetControl adds battery-free but useful Elo light control facts. Turtle Beach branding continues the same firmware line (Vulcan II under `10f5`, Swarm II for headsets). Best first implementations for Lightsmith: Vulcan direct mode (per-key RGB, well documented), Burst Core/Pro and Kone Pro direct packets, Kone XTD `0x10` live colours, Sense Aimo zones; treat every `0x06`-id flash profile write (Burst/Kone Pro/Kova/Kone XP) as forbidden for runtime lighting.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`); every file listed below was checked for its SPDX tag in the first 15 lines — **all are `GPL-2.0-or-later`**, so Lightsmith may port from any of them:

- `Controllers/RoccatController/RoccatControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later` (VIDs `0x1E7D` / `0x10F5` and every mouse/mat/headset PID below)
- `Controllers/RoccatController/RoccatVulcanKeyboardController/RoccatVulcanKeyboardController.cpp` / `.h` / `RoccatVulcanKeyboardLayouts.h`, `RGBController_RoccatVulcanKeyboard.cpp` — `GPL-2.0-or-later` (all keyboard PIDs including Turtle Beach Vulcan II)
- `Controllers/RoccatController/RoccatBurstController/RoccatBurstController.cpp` / `.h`, `RGBController_RoccatBurst.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatBurstProAirController/RoccatBurstProAirController.cpp` / `.h`, `RGBController_RoccatBurstProAir.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKoneProController/RoccatKoneProController.cpp` / `.h`, `RGBController_RoccatKonePro.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKoneProAirController/RoccatKoneProAirController.cpp` / `.h`, `RGBController_RoccatKoneProAir.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKoneXPController/RoccatKoneXPController.cpp` / `.h`, `RGBController_RoccatKoneXP.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKoneXTDController/RoccatKoneXTDController.cpp` / `.h`, `RGBController_RoccatKoneXTD.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKoneAimoController/RoccatKoneAimoController.cpp` / `.h`, `RGBController_RoccatKoneAimo.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatKovaController/RoccatKovaController.cpp` / `.h`, `RGBController_RoccatKova.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatSenseAimoController/RoccatSenseAimoController.cpp` / `.h`, `RGBController_RoccatSenseAimo.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatEloController/RoccatEloController.cpp` / `.h`, `RGBController_RoccatElo.cpp` — `GPL-2.0-or-later`
- `Controllers/RoccatController/RoccatHordeAimoController/RoccatHordeAimoController.cpp` / `.h`, `RGBController_RoccatHordeAimo.cpp` — `GPL-2.0-or-later`
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

HeadsetControl — GPL-3.0 (read-only clone at `D:\LightsmithRE\_src\HeadsetControl`):

- `lib/devices/roccat_elo_7_1_usb.hpp` (Elo 7.1 USB, 16-byte packets, 40 ms delays), `roccat_elo_7_1_air.hpp` (Elo 7.1 Air, 64-byte packets, 75 ms delays, inactive-time command)
- Upstream: https://github.com/Codextream/HeadsetControl

libratbag — MIT (read-only clone at `D:\LightsmithRE\_src\libratbag`):

- `data/devices/roccat-kone-xtd.device` (`usb:1e7d:2e22`), `roccat-kone-emp.device`, `roccat-kone-pure.device` (Kone[+] family, same feature-report style as Kone XTD)
- Upstream: https://github.com/libratbag/libratbag

ROCCAT Swarm installer (static inspection only; downloaded from Turtle Beach's own CDN, see §Vendor software):

- `ROCCAT-Swarm.zip` → NSIS `ROCCAT Swarm_v19478.exe`, Swarm version 1.9478.0.0 (2025-05-15)
- Quick-start manuals on `cdn.turtlebeach.com` confirming Swarm as the sole configuration app: https://cdn.turtlebeach.com/device/qig/vulcan-tkl/vulcan-tkl_220-0887-v1.pdf etc.

## Device table

Kind values follow the Lightsmith device-kind table. VID `1e7d` unless marked Turtle Beach (`10f5`). PIDs are from the OpenRGB Roccat detector, the Vulcan keyboard header, and HeadsetControl. "HID n" = interface n; usage pages noted where the detector pins them (`FF00`/`FF01` = vendor pages).

### Keyboards — Vulcan protocol

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Roccat Vulcan 100 Aimo | keyboard | 1e7d:307a | ctrl HID 1 (0x000B), led HID 3 (0x0001) | Vulcan v1 | OpenRGB detect |
| Roccat Vulcan 120 Aimo | keyboard | 1e7d:3098 | ctrl HID 1 (0x000B), led HID 3 (0x0001) | Vulcan v1 | OpenRGB detect |
| Roccat Vulcan TKL | keyboard | 1e7d:2fee | ctrl HID 1 (0x000B), led HID 3 (0x0001) | Vulcan v1 | OpenRGB detect |
| Roccat Vulcan Pro | keyboard | 1e7d:30f7 | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Roccat Vulcan TKL Pro | keyboard | 1e7d:311a | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Roccat Vulcan II | keyboard | 1e7d:2f4e | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Roccat Vulcan II Mini | keyboard | 1e7d:2f09 | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 (keepalive) | OpenRGB detect |
| Roccat Vulcan II Max | keyboard | 1e7d:2ee2 | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Roccat Pyro | keyboard | 1e7d:314c | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Roccat Magma | keyboard | 1e7d:3124 | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 (5 zones) | OpenRGB detect |
| Roccat Magma Mini | keyboard | 1e7d:69a0 | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 (5 zones) | OpenRGB detect |
| Turtle Beach Vulcan II | keyboard | 10f5:501b | ctrl HID 1 (0xFF01), led HID 3 (0xFF00) | Vulcan v2 | OpenRGB detect |
| Turtle Beach Vulcan II TKL | keyboard | 10f5:5023 | ctrl HID 1 (0x000B), led HID 3 (0x0001) | Vulcan v1-shape | OpenRGB detect |
| Turtle Beach Vulcan II TKL Pro | keyboard | 10f5:5001 | ctrl HID 1 (0x0001), led HID 4 (0xFF00) | Vulcan v2 (planar RGB) | OpenRGB detect |
| Roccat Horde Aimo | keyboard | 1e7d:303e | HID 1 (0x000B, feature) | Horde Aimo zones | OpenRGB detect |

### Mice

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Kone XTD | mouse | 1e7d:2e22 | HID 0 (0x000B, feature) | Kone XTD profile/talk | OpenRGB detect; libratbag |
| Kone EMP | mouse | 1e7d:2e2c* | HID 0 (0x000B, feature) | Kone[+] profile family | libratbag (see note) |
| Kone Pure | mouse | 1e7d:2e2c* | HID 0 (0x000B, feature) | Kone[+] profile family | libratbag (see note) |
| Kone Aimo | mouse | 1e7d:2e27 | HID 0 (0x000B, feature) | Kone Aimo channels | OpenRGB detect |
| Kone Aimo 16K | mouse | 1e7d:2e2c | HID 0 (0x000B, feature) | Kone Aimo channels | OpenRGB detect |
| Kone Pro | mouse | 1e7d:2c88 | HID 3 (0xFF01, feature) | Burst/KonePro direct + flash | OpenRGB detect |
| Kone Pro Air (2.4 GHz) | mouse | 1e7d:2c8e | HID 2 (0xFF00, output) | Kone Pro Air output | OpenRGB detect |
| Kone Pro Air (wired) | mouse | 1e7d:2c92 | HID 1 (0xFF13, output) | Kone Pro Air output | OpenRGB detect |
| Kone XP | mouse | 1e7d:2c8b | HID 3 (0xFF01, feature) | Kone XP profile/direct | OpenRGB detect |
| Burst Core | mouse | 1e7d:2de6 | HID 3 (0xFF01, feature) | Burst direct + flash | OpenRGB detect |
| Burst Pro | mouse | 1e7d:2de1 | HID 3 (0xFF01, feature) | Burst direct + flash | OpenRGB detect |
| Burst Pro Air | mouse | 1e7d:2ca6 | HID 0 (0x0001, feature 0x06) | Burst Pro Air | OpenRGB detect |
| Kova | mouse | 1e7d:2cee | HID 0 (0x000B, feature) | Kova profile | OpenRGB detect |

\* libratbag lists Kone EMP / Kone Pure with distinct PIDs in their `.device` files' `DeviceMatch` lines; only the Kone XTD PID (`2e22`) is confirmed in two sources. The EMP/Pure `DeviceMatch` values were not individually re-verified in this pass, so no specific rows are asserted for them beyond the family.

### Mousepads

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Roccat Sense Aimo (Mid) | mousepad | 1e7d:343a | HID 0 (0xFF01, feature) | Sense Aimo 2 zones | OpenRGB detect |
| Roccat Sense Aimo XXL | mousepad | 1e7d:343b | HID 0 (0xFF01, feature) | Sense Aimo 2 zones | OpenRGB detect |

### Headsets

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Roccat Elo 7.1 USB | headset | 1e7d:3a34 | HID 3 (0x000C, output) | Elo USB (16 B) | OpenRGB detect; HeadsetControl |
| Roccat Elo 7.1 Air | headset | 1e7d:3a37 | HID (output, 64 B) | Elo Air | HeadsetControl |

## Protocol families

Colour byte order is **R, G, B** throughout. The recurring checksum is an **unsigned 16-bit sum of all preceding bytes, stored little-endian in the last two bytes of the report**; it appears on every report that writes a persistent profile (Burst, Kone Pro, Kova, Kone XP, Vulcan mode frames, Kone XTD settings, Horde Aimo). Direct/live packets carry no checksum.

### 1. Vulcan keyboards (Vulcan/Pyro/Magma, incl. Turtle Beach Vulcan II)

- **Two HID interfaces.** Control interface carries feature reports; LED interface carries the colour stream as 65-byte **output** reports. Interface/usage selection per model (from the detector): older models (Vulcan 100/120/TKL, TB Vulcan II TKL): control = interface 1, usage page `0x000B`; LED = interface 3, usage page `0x0001`. Newer models (Vulcan Pro/TKL Pro/II/II Mini/II Max, Pyro, Magma/Magma Mini, TB Vulcan II, TB Vulcan II TKL Pro): control = interface 1, usage `0xFF01`; LED = interface 3, usage `0xFF00`; the TB Vulcan II TKL Pro uses LED interface 4 usage `0xFF00` and control interface 1 usage `0x0001`.
- **Device info (first open):** feature report — old models 8 bytes with id `0x0F`, new models 9 bytes with id `0x09`; byte 2 = firmware version×100 (e.g. 103 = v1.03), byte 6 = keyboard layout code (0x06 = JIS on Vulcan II Max JP).
- **Direct mode switch:** feature — old `15 00 01` (3 bytes), new `0E 05 01 00 00` (5 bytes); last data byte `0x01` = enable, `0x00` = back to hardware mode.
- **(a/b) Static or per-key direct colours:** the LED interface receives a frame of 65-byte output reports. Frame header: byte 0 = report id `0x00`, byte 1 = `0xA1`, byte 2 = sequence number (v2 frames: 1..n per chunk), then a 1- or 2-byte total frame length (`>255` uses two length bytes; byte order differs per firmware — "big endian" when fw ≥ 1.16, and the Vulcan II Mini is always little endian). Payload: **column-major RGB** — for LED index `i` with `column = i / column_length`, `row = i % column_length`, offsets `column*3*column_length + row` (+R), `+column_length` (+G), `+2*column_length` (+B). `column_length` per model: 12 (Vulcan 100/120/Pro/TKL Pro frame variants), 1 (Pyro, Vulcan II family — plain sequential RGB), 5 (Magma/Magma Mini). Total frame sizes (v2): Magma/Magma Mini 64, Pyro 378, Vulcan Pro/TKL Pro 384, Vulcan II 396, Vulcan II Mini 345 (with a sparse slot map remapping 69 logical LEDs), Vulcan II Max 567, TB Vulcan II TKL Pro 320; v1 (Vulcan 100/120/TKL) 436. The TB Vulcan II TKL Pro instead stores three separate R/G/B planes of `hw_leds` bytes each. Whole-device static = fill the whole frame with one colour; per-key = individual indices.
- After the frame, the driver reads a 65-byte acknowledgement from the LED interface (20 ms timeout).
- **Hardware mode frame (onboard effects):** feature report on the control interface, id `0x11` (v2) or `0x0D` (v1), model-specific total length (v1 443; Pyro 365; Magma 26; Pro/TKL Pro 371; Vulcan II 377; II Mini 332; II Max 542; TB II TKL Pro 284): `[id][len 1-2 B][00][mode][speed][brightness]...column-major colours...[16-bit sum checksum]`. Modes: static `0x01`, wave `0x0A`, direct `0x0B`; speed 1–11; brightness 1–`0x45`. **These frames write the keyboard's onboard profile and persist** — Lightsmith should use them only when the user explicitly wants hardware-mode static lighting, and never in a per-frame loop.
- **Ready poll:** feature `04 00 00 00` (4 bytes on new models, 3 on old); read repeatedly (25 ms apart) until byte 1 = 1 before sending mode frames.
- **Keepalive:** Vulcan II Mini static mode only commits while a `0x13`-id 123-byte feature keepalive is being sent (OpenRGB sends it 3× with 25 ms gaps, with a small fixed entry table: 30 four-byte entries, magic `A4/A5/B0/B6` bytes at fixed slots).
- No explicit "save" command exists in the lighting path; persistence happens through the mode frames (checksummed) — avoid, as noted.

### 2. Horde Aimo keyboard (6 zones)

- Transport: HID **feature** reports, interface 1 usage `0x000B`, 24 bytes, report id `0x18`.
- Init: feature `13 08 01 00 00 00 00 00` (8 bytes).
- (a/b) Zone colours: `18 18 FF FF (R G B)*6` — offsets 4–21, six zones. Checksum: 16-bit sum of bytes 0–21 stored at 22–23 little-endian. A 3-byte feature read (`id 0x13`) follows the write.
- Keep-alive: none.

### 3. Kone XTD

- Transport: HID **feature** reports, interface 0 usage `0x000B` (the Kone[+] family shape per libratbag).
- Report ids: control `0x04` (3 B: `[04 profile 80]` writes a "read settings" request; read returns `[04 status ...]`, status 1 ok / 2 error / 3 busy), profile `0x05` (3 B, byte 2 = active profile 0–4), settings `0x06` (43 B), info `0x09` (6 B, byte 2 = fw version×100), talk/live `0x10` (16 B).
- **(a/b) Live colours (volatile — the right path for Lightsmith):** `[10 10 02 01 R1 G1 B1 R2 G2 B2 R3 G3 B3 R4 G4 B4]` — four LEDs; release back to profile lighting with `[10 10 00 FF ...]`.
- Profile lighting (persistent — avoid at runtime): read settings via `04 PP 80`, wait until not busy, fetch `0x06` (43 B), then update: lights-enabled mask at `0x14` (bit per LED, `0x0F` = all), effect/colour-source at `0x15`, colour-flow at `0x16`, effect type `0x17`, speed `0x18` (1–3), palette at `0x19` as 4×{index, R, G, B}, then the 16-bit sum of bytes `0x00`–`0x28` at `0x29`–`0x2A`, and write the `0x06` report. This writes the mouse's onboard profile flash.
- Keep-alive: none.

### 4. Kone Aimo

- Transport: HID **feature** reports, interface 0 usage `0x000B`.
- Init: read a 3-byte feature (Swarm parity), then write `0E 06 01 01 00 FF` (6 B) — software/aimo mode.
- (a/b) Colours: a persistent 46-byte colour buffer (`0D 2E ...`) where each channel has a 4-byte slot `R G B pad` starting at offset 2 (`0x02 + channel*4`); the **whole buffer is written every update** (`0x0D`-id feature), followed by a 3-byte feature read. Channels: up to 11 LED slots across the two Aimo strips/wheel.
- No checksum, no save command; OpenRGB treats the colour buffer as volatile live lighting.
- Keep-alive: none.

### 5. Burst Core / Burst Pro / Kone Pro (feature-report dialect)

- Transport: HID **feature** reports, interface 3 usage `0xFF01`.
- Software-mode switch: feature `[0E 06 01 01 00 FF]` (direct on) / `[0E 06 01 00 00 FF]` (hardware mode).
- (a/b) Direct colours: feature `[0D 0B (R G B)*leds ...]` — 11 bytes; Burst Core 1 LED (offsets 2–4), Burst Pro and Kone Pro 2 LEDs (offsets 2–7). Volatile.
- **Flash profile (persistent — never at runtime):** feature report id `0x06`, 63 bytes (Burst) / 69 bytes (Kone Pro): read-modify-write — get `0x06`, set mode at `0x1E` (Burst `0x1E`/30), speed `0x1F`, brightness `0x20`, colour slots (Burst: `0x26` = colour-block flag `0x14`, `0x27` = `0xFF`, RGB at 38+10i; Kone Pro: 5-byte slots `14 FF R G B` at `0x24+5i`), then the **16-bit sum of all bytes except the last two at offsets 61–62 (Burst) / 67–68 (`0x43`–`0x44`, Kone Pro)**. This writes device flash (the OpenRGB driver literally labels the steps "Read from flash / Send to flash") — Lightsmith must not use it for colour updates; use direct packets only.
- Keep-alive: none.

### 6. Burst Pro Air

- Transport: HID **feature** reports, interface 0 usage `0x0001`, 30 bytes, report id `0x06`.
- (a/b) Colours (4 LEDs): `[06 01 4C 06 14 (slot R G B pad)*4]` — each slot is 5 bytes starting at 5: index (1–4), `0xFF`, then RGB. Volatile.
- Hardware mode: `[06 01 4C 06 06 mode speed brightness 0F]`.
- No checksum, no save command, no keep-alive.

### 7. Kone Pro Air (wireless + wired)

- Transport: HID **output** reports (64-byte buffers, meaningful length 16), interface 2 usage `0xFF00` (2.4 GHz) / interface 1 usage `0xFF13` (wired).
- (a/b) RGB frame: `[00 10 50|10 0B 00|01 mode b1 b2 brightness speed (R G B)*2]` — byte 2 selects `0x50` hardware mode vs `0x10` direct; byte 4 `0x01` hardware / `0x00` direct; per-LED explicit brightness bytes at 6–7; global brightness at 8; speed at 9; two LEDs' RGB at 10–15.
- Settings read (needed only for hardware-mode changes): output `[00 90 00 04 00 18 25 51 32]`, then read 42-byte frames until `[0]=0x90 && [2]=0x26`; settings write: 25-byte output `[00 10 50 14 (19 B copied from read @10-28) (last byte @41)]`.
- No checksum, no save command, no keep-alive.

### 8. Kone XP

- Transport: HID **feature** reports, interface 3 usage `0xFF01`.
- Software mode: feature `[0E 06 01 01 00 FF]`; ready poll: feature `04 ...` until byte 1 = 1.
- Profile read: feature `05` (4 B, byte 2 = active profile); settings select: `[04 profile 80 FF]`; info: feature `09` (9 B, byte 2 = fw version×100).
- (a/b) Direct colours: feature `[0D 7A (R G B 0xFF 0xFF 0xFF)*20 ...]` — 122 bytes, 20 RGB×2 slots; the Kone XP multiplies each channel pair, so the second half acts as a per-channel gain (OpenRGB pins it to `0xFF`). Volatile.
- **Flash profile (persistent — avoid):** feature id `0x06`, 174 bytes (`0xAE`): profile at 2, DPI 10×little-endian at 7–26, angle snapping 27, polling 29, **lighting mode at 30, speed 31, brightness 32**, idle 33–34, 20 colour slots at 37+6i `{pad FF R G B pad}`, profile colour at 158–161, theme at 163 (bit 7 = custom flag), then the **16-bit sum of bytes 0–`0xAB` at `0xAC`–`0xAD`**. Writes flash.
- Keep-alive: none.

### 9. Kova

- Transport: HID **feature** reports, interface 0 usage `0x000B`.
- Init: feature `[04 00 80]` (3 B). Firmware: feature `09` read 8 B (byte = version×100).
- Profile lighting (persistent — avoid at runtime): feature id `0x06`, 28 bytes: read-modify-write of the profile block; flags byte sets custom-colour mask `0b00110000` and lights-on mask `0b00000011`; wheel colour slot and "pipe" (stripe) colour slot are `pad R G B` triplets; colour-flow byte, mode byte, speed byte (1–3); checksum = **16-bit sum of the first 26 bytes at 26–27**.
- No volatile direct packet is known for the Kova — its only colour path is the profile write.
- Keep-alive: none.

### 10. Sense Aimo mousepads

- Transport: HID **feature** reports, interface 0 usage `0xFF01`.
- Version: feature `01` read 5 B (`[1]`,`[2]` = version). Mode read: feature `02` read 19 B.
- (a/b) Zone colours (2 zones): mode feature `[02 profile (mode speed brightness 00 R G B FF)*2 00]` — zone slot every 8 bytes from offset 2 (`0x02 + i*8`); per-zone mode byte allowed (the pad supports per-zone effects); brightness `0x00`–`0x64`; trailing byte 18 = Swarm theme id (bit 0 = custom flag, no external use).
- Direct/live: feature `[03 (R G B FF)*2]` — 9 bytes, both zones, volatile.
- Keep-alive: none.

### 11. Elo 7.1 USB headset (lighting)

- Transport: HID **output** reports, interface 3 usage `0x000C`, **16-byte** packets, report id `0xFF`; **40 ms delay required after every packet**.
- Sequence (HeadsetControl + OpenRGB agree): `[FF 02 ...]` → `[FF 03 00 01 ...]` → on: `[FF 04 00 00 F4 ...]` / off: `[FF 04 ...]` → `[FF 01 ...]`. OpenRGB additionally sends an init triple `FF 01`, `FF 02`, `FF 03 01`, then `FF 04 00 00 R G B` for a colour, then `FF 01` (colour slot at offsets 4–6).
- No battery property is exposed by these devices.

### 12. Elo 7.1 Air headset (lighting + auto-off)

- Transport: HID **output** reports, 64-byte packets, report id `0xFF`; **75 ms delay required after every packet** (device misbehaves with fast packets).
- Lighting sequence: `[FF 02]` → `[FF 03 00 01 00 01]` → `[FF 04 00 00 R G B]` (RGB at offsets 4–6) → `[FF 01]`.
- Inactive time: `[A1 04 06 54 time-hi time-lo]` (seconds, big-endian, max 60 min), read a 64-byte reply afterwards.
- No battery property.

## Vendor software

- **Downloaded:** `ROCCAT-Swarm.zip`, 106,773,873 bytes (~102 MB), from Turtle Beach's official CDN `https://acpv.prod.turtlebeach.com/support/software/us/376/ROCCAT-Swarm.zip` (the URL published in the winget manifest `TurtleBeach.ROCCATSwarm` 1.9478.0.0, SHA-256 in the manifest: `B70F1A26...AEA92EB`). Unzipped and the inner NSIS-3 Unicode installer `ROCCAT Swarm_v19478.exe` (106,867,672 bytes) was **listed/extracted, never executed**.
- **Packaging:** a Qt desktop app (`ROCCAT_Swarm.exe`, `ROCCAT_Swarm_Monitor.exe`, Qt 5.15-era DLLs) plus a device service `ROCCAT_dev_service.exe`; ships kernel drivers it installs at runtime (`virtual_hid\VirtualHID.sys`, `xinput\ScpVBus.sys`, deployed via bundled `devcon.exe`) — none of this was installed. Version table in `data\Swarm\version.ini` (`version=19478` plus a numeric device-id → compatibility map).
- **Device database:** no external JSON/SQLite database. Device knowledge is compiled into `ROCCAT_Swarm.exe` / `ROCCAT_dev_service.exe` (printable-string scans found only plugin names `nyth.dll`, `kova.dll`, `kova_aimo.dll`, AIMO class names and UI strings — no `VID_/PID_` tables in strings; the device ID numbers in `version.ini` are opaque). Colour themes live in `data\Swarm\aimo_color_theme.dat` (binary).
- **Loadable vendor DLLs:**
  - `HIDDLL.dll` — the same generic HID library family SteelSeries GG ships (exports `HT_OpenDevice`, `HT_SetFeature`, `HT_GetFeature`, `HT_WriteUSB`, `HT_ReadUSB`, `HT_Replug`, ...). Proprietary; no licence terms stated.
  - `ISPDLL.dll` — in-system-programming helper used for firmware flashing; exports not inspected in detail (proprietary).
  - `swarm_resource.dll` / `swarm_resource2.dll` / `resource.dll` / `firmware_upgrade.dll` / `utility.dll` / `translator.dll` — Qt resources and app logic, not supported integration surfaces.
  - There is **no public Roccat/Turtle Beach RGB SDK**; Swarm is the only configuration surface. The OpenRGB/HeadsetControl packet knowledge above is therefore the integration path for Lightsmith.
- Update channel observed in strings: `https://acpv.prod.turtlebeach.com/support/generated/software/0-319/Swarm-II.zip` (Swarm II for Turtle Beach headsets).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Vulcan dual-interface split + usage pages per model | high | Explicit tables in the OpenRGB detector |
| Vulcan direct frame layout (A1/seq/length/column-major RGB) | high | Single well-structured implementation, with per-model frame sizes and endianness quirks documented inline |
| Vulcan mode frames checksum = 16-bit LE sum | high | Code computes and verifies it; matches Kone XP/Kova/Horde checksums (family convention) |
| Vulcan II Mini `0x13` keepalive requirement | medium | Recent OpenRGB addition with a hand-built keepalive table; not corroborated elsewhere |
| Kone XTD talk report `0x10` (live) vs `0x06` settings (flash) | high | OpenRGB + libratbag family comments agree; libratbag's roccat driver derives from Kone[+] captures |
| Burst/Kone Pro `0x0D 0B` direct + `0x06` flash writes | high | OpenRGB labels the `0x06` path "Send to flash" explicitly |
| Kone Pro Air output-report protocol | medium | Single-source (OpenRGB), including the magic settings-request bytes |
| Kone XP `0xAE` profile map and RGRB doubling | medium | Single-source; the RGB×RGB gain behaviour is annotated as observed |
| Kone Aimo 46-byte channel buffer | high | Straightforward OpenRGB implementation |
| Kova profile checksum + flag masks | high | Constants and checksum in OpenRGB |
| Sense Aimo 19-byte mode / 9-byte direct | high | OpenRGB, small and explicit |
| Elo USB 16-byte / Air 64-byte sequences with delays | high | HeadsetControl and OpenRGB agree (two sources) |
| Horde Aimo 24-byte checksummed zones | high | OpenRGB |
| Swarm device DB is embedded, no external DB | medium | Archive listing + string scans; deeper data may hide in compressed Qt resources |
| Turtle Beach Vulcan II PIDs | high | In OpenRGB detector with explicit `TURTLE_BEACH_VID` |

## Implementation recommendation

- **Data-driven "protocol pack" (fixed templates + colour offsets, optional 16-bit-sum checksum):** Vulcan direct frames (per-model frame length + column_length + endianness as pack parameters), Horde Aimo, Burst Core/Pro direct, Burst Pro Air, Kone Pro direct, Kone Pro Air RGB frame, Kone Aimo channel buffer, Kone XTD talk report, Sense Aimo direct/mode, Elo USB/Air sequences (parameterised inter-packet delay). All are single fixed-layout writes; the checksum can be expressed as "sum of bytes [start..end), store LE at N-2".
- **Needs real code:** Vulcan multi-chunk frame assembly (seq numbers, 64-byte chunking, per-model layouts and the II Mini slot map + keepalive), Kone XTD busy/ready polling around profile reads, Kone Pro Air settings read-back handshake, Kone XP profile read-modify-write (if hardware mode is ever exposed), and the per-model usage-page/interface selection table for Vulcans.
- **Never implement at runtime:** every flash-profile path — Burst `0x06` 63 B, Kone Pro `0x06` 69 B, Kova `0x06` 28 B, Kone XP `0x06` `0xAE`, Kone XTD `0x06` settings, Vulcan `0x0D`/`0x11` mode frames. These persist to onboard profiles; Lightsmith should expose them, if at all, only behind an explicit "save to device" action, and drive volatile direct/live packets for everything else.
- No battery/telemetry protocol exists for any device in this brand — the mice are wired or silent about charge, and the Elo headsets expose no battery; do not promise battery widgets for Roccat/Turtle Beach devices.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- HeadsetControl's upstream is `Sapd/HeadsetControl`.
- Roccat mice and Horde Aimo, checked against OpenRGB `fbe93df2` while writing
  `roccat_burst_kone_pro.toml`, `roccat_kone_pro_air.toml`, `roccat_kone_xtd.toml` and
  `roccat_horde_aimo.toml`:
  - Every detector also pins a usage: Horde Aimo, Kone Aimo, Kone XTD and Kova take usage 0 on
    page `0x0B`; Burst Core / Pro, Kone Pro and Kone XP usage 1 on `0xFF01`; Kone Pro Air usage 1
    on `0xFF00` (2.4 GHz) or `0xFF13` (cable); Sense Aimo usage 1 on `0xFF01`; Burst Pro Air usage
    2 on page `0x01` (not "feature 0x06" on page `0x0001` as the table says).
  - Burst Core has one LED (scroll wheel), Burst Pro two (scroll wheel, logo), Kone Pro two
    (left and right button). The direct report is 11 bytes: `0D 0B` and two colours.
  - Kone XTD: libratbag's roccat drivers have no report `0x10`; the live-colour "talk" report
    (`10 10 02 01` + four colours) is documented by OpenRGB's controller only.
  - Horde Aimo: interface 1, usage page `0x0B`, usage 0; the 24-byte zone report is followed
    by a 3-byte feature read of report `0x13`; the device has no save and no effects.
  - No volatile per-zone path fits fixed templates for Kone Aimo (`R G B pad` slots), Kone XP
    (`R G B FF FF FF` slots), Burst Pro Air (5-byte slots) or Sense Aimo (`R G B FF` per zone):
    they need a per-LED stride in the pack format. Kova has only the profile write.
  - Round 3: the pack format's per-LED entries now cover Kone Aimo (`roccat_kone_aimo`), Kone XP
    (`roccat_kone_xp`) and Burst Pro Air (`roccat_burst_pro_air`). Kone Aimo skips OpenRGB's
    opening 3-byte read. Kone XP sends only the volatile switch and the direct report; OpenRGB
    first writes mode Direct (0x0B) into the stored profile, which the pack never does, so frames
    on a Kone XP whose stored profile runs an effect are unconfirmed. Sense Aimo stays out: its
    direct report `03 (R G B FF)x2` is honoured only after the stored mode is set to Direct by a
    profile write (`02 ...`).
  - Vulcan keyboards need two HID interfaces (control and LED); the hardware-mode frame on the
    control interface is checksummed and writes the onboard profile.
