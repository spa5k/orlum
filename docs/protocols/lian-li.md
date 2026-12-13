# Lian Li protocol notes

Lian Li's controllable hardware is almost entirely built around ENE (VID `0cf2`) and Nuvoton
(VID `0416`) USB controllers, and splits into three HID families plus one vendor-control-transfer
family. The current-generation UNI FAN hubs (SL V2, AL V2, SL Infinity) and the Strimer L Connect
speak a simple report-id-`0xe0` scheme: an "activate" packet, one big RGB data packet (RBG byte
order, not RGB), and a "commit" packet carrying mode/speed/direction/brightness — a near-perfect
fit for a data-driven protocol pack. The older Uni Hub (`0cf2:7750`) and the AL v1.0 firmware use
USB vendor control transfers addressed by a 16-bit "wIndex address space" instead, which needs a
small dedicated driver. The GA II Trinity AIO coolers (Nuvoton `0416:7373`/`7371`) use plain 64-byte
HID mode packets. Fan PWM on the hubs is documented by liquidctl (GPL-3.0-or-later) with
per-family speed-byte formulas; lighting is documented by OpenRGB (all files GPL-2.0-or-later
except the Uni Hub SL driver, which is GPL-2.0-only — facts recorded here, but Lightsmith must not
port that file). Recommended priority: SL/AL V2 + SL Infinity hubs first, then Strimer L Connect,
then Trinity, then the legacy control-transfer hubs.

## Sources

Open-source code (read from local clones of the upstream repositories):

- liquidctl — https://github.com/liquidctl/liquidctl — local clone `D:\LightsmithRE\_src\liquidctl`, commit `292dc561361cfbc0cdee155c26662131fe160989` (2026-06-16). Licence: GPL-3.0-or-later. Files used:
  - `liquidctl/driver/lianli_uni.py` — fan/PWM side of the Uni hubs
  - `docs/developer/protocol/lianli_uni.md` — fan protocol document
- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — local clone `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df29f3362c0b9b787700989ee6106deb1b6` (2026-12-12). Raw file URL pattern: `https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/master/Controllers/LianLiController/<path>`. Files used, with the `SPDX-License-Identifier` tag read from the first 15 lines of each:
  - `Controllers/LianLiController/LianLiControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubController/LianLiUniHubController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubController/LianLiUniHubController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubController/RGBController_LianLiUniHub.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubController/RGBController_LianLiUniHub.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLController/LianLiUniHubSLController.cpp` — **GPL-2.0-only**
  - `Controllers/LianLiController/LianLiUniHubSLController/LianLiUniHubSLController.h` — **GPL-2.0-only**
  - `Controllers/LianLiController/LianLiUniHubSLController/RGBController_LianLiUniHubSL.cpp` — **GPL-2.0-only**
  - `Controllers/LianLiController/LianLiUniHubSLController/RGBController_LianLiUniHubSL.h` — **GPL-2.0-only**
  - `Controllers/LianLiController/LianLiUniHubSLV2Controller/LianLiUniHubSLV2Controller.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLV2Controller/LianLiUniHubSLV2Controller.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLV2Controller/RGBController_LianLiUniHubSLV2.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLV2Controller/RGBController_LianLiUniHubSLV2.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLInfinityController/LianLiUniHubSLInfinityController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLInfinityController/LianLiUniHubSLInfinityController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLInfinityController/RGBController_LianLiUniHubSLInfinity.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubSLInfinityController/RGBController_LianLiUniHubSLInfinity.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubALController/LianLiUniHubALController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubALController/LianLiUniHubALController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubALController/RGBController_LianLiUniHubAL.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHubALController/RGBController_LianLiUniHubAL.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHub_AL10Controller/LianLiUniHub_AL10Controller.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHub_AL10Controller/LianLiUniHub_AL10Controller.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHub_AL10Controller/RGBController_LianLiUniHub_AL10.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniHub_AL10Controller/RGBController_LianLiUniHub_AL10.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiStrimerLConnectController/LianLiStrimerLConnectController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiStrimerLConnectController/LianLiStrimerLConnectController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiStrimerLConnectController/RGBController_LianLiStrimerLConnect.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiStrimerLConnectController/RGBController_LianLiStrimerLConnect.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiGAIITrinityController/LianLiGAIITrinityController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiGAIITrinityController/LianLiGAIITrinityController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiGAIITrinityController/RGBController_LianLiGAIITrinity.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiGAIITrinityController/RGBController_LianLiGAIITrinity.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniversalScreenController/LianLiUniversalScreenController.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniversalScreenController/LianLiUniversalScreenController.h` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniversalScreenController/RGBController_LianLiUniversalScreen.cpp` — GPL-2.0-or-later
  - `Controllers/LianLiController/LianLiUniversalScreenController/RGBController_LianLiUniversalScreen.h` — GPL-2.0-or-later

  **Licensing summary:** every OpenRGB Lian Li file used here is `GPL-2.0-or-later` **except** the
  four `LianLiUniHubSLController/` files (Uni Hub SL, PID `0cf2:a100` fw v1.8), which are
  `GPL-2.0-only`. Lightsmith may port code from the GPL-2.0-or-later files; for the SL driver it may
  only reuse the recorded facts (ids, offsets, values), not the code.

- Upstream project referenced by the liquidctl driver: EightB1ts/uni-sync — https://github.com/EightB1ts/uni-sync (original finder of hub PIDs, PWM commands and speed-byte formulas).
- Web pages:
  - https://lian-li.com/l-connect3/ — official L-Connect 3 download page (direct AWS/Aliyun CDN links)
  - https://lian-li.com/l-connect3/l3-changelog/ — firmware version table (SL v1.8, AL v1.7, Strimer Plus V2 v1.4, SL-INF v1.4, SL V2 v0.7, AL V2 v0.4, GA II Trinity v0.7, GA II LCD v1.6)
  - https://lian-li.com/l-connect-3-x-openrgb/ — official "L-Connect 3 × OpenRGB" beta page (exists; signals vendor awareness of the OpenRGB protocol work)

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Lian Li Uni Hub (original, SL v1 controllers) | fan_hub | 0cf2:7750 | USB control transfers (vendor) | Uni Hub control-transfer | OpenRGB LianLiControllerDetect.cpp / LianLiUniHubController.cpp |
| Lian Li Uni Hub SL (fw v1.8) | fan_hub | 0cf2:a100 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub SL (report 0xE0) | OpenRGB detect + LianLiUniHubSLController; liquidctl lianli_uni.py |
| Lian Li Uni Hub AL (fw v1.7) | fan_hub | 0cf2:a101 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub AL (fan + edge subchannels) | OpenRGB detect + LianLiUniHubALController; liquidctl |
| Lian Li Uni Hub AL (fw v1.0) | fan_hub | 0cf2:a101 | USB control transfers (vendor) | Uni Hub AL 1.0 control-transfer | OpenRGB LianLiUniHub_AL10Controller (fw selected at runtime by version string) |
| Lian Li Uni Hub SL Infinity | fan_hub | 0cf2:a102 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub V2-style (dual subchannel per fan array) | OpenRGB detect + LianLiUniHubSLInfinityController; liquidctl |
| Lian Li Uni Hub SL V2 | fan_hub | 0cf2:a103 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub V2-style | OpenRGB detect + LianLiUniHubSLV2Controller; liquidctl |
| Lian Li Uni Hub AL V2 | fan_hub | 0cf2:a104 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub V2-style (same handler as SL V2) | OpenRGB detect; liquidctl |
| Lian Li Uni Hub SL V2 (v0.5 hardware) | fan_hub | 0cf2:a105 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Uni Hub V2-style | OpenRGB detect; liquidctl |
| Lian Li Strimer L Connect | led_strip | 0cf2:a200 | HID (interface 1, usage page 0xFF72, usage 0xA1) | Strimer L Connect (255-byte reports) | OpenRGB detect + LianLiStrimerLConnectController |
| Lian Li GA II Trinity AIO (RGB/pump board) | cooler | 0416:7373 | HID (interface 2) | GA II Trinity (64-byte mode packets) | OpenRGB LianLiControllerDetect.cpp + LianLiGAIITrinityController |
| Lian Li GA II Trinity Performance AIO | cooler | 0416:7371 | HID (interface 2) | GA II Trinity | OpenRGB LianLiControllerDetect.cpp |
| Lian Li Universal Screen (8.8" LCD, Nuvoton) | other | 0416:8050 | libusb (vendor device, no HID) | Universal Screen | OpenRGB LianLiControllerDetect.cpp |

Related but out of scope: the Lian Li O11 Dynamic — Razer Edition case is enumerated and driven as
a **Razer** Chroma accessory by OpenRazer (`hardware/accessory.py`, class for the O11 Dynamic Razer
Edition), i.e. it uses Razer's USB protocol, not a Lian Li one. The Galahad II AIO coolers have no
open-source USB implementation in the consulted repositories (only their ARGB accessories plug into
Uni hubs); L-Connect covers them, and its installer could not be unpacked (see Vendor software).

## Protocol families

### 1. Uni Hub original + AL v1.0 (USB vendor control transfers)

`0cf2:7750` (Uni Hub, 4 channels x 64 LEDs) and `0cf2:a101` with firmware v1.0 (AL 1.0, 4 channels
x 80 LEDs) do not use HID writes even though the device exposes a HID interface: all traffic is USB
vendor control transfers.

- Write: `bmRequestType 0x40`, `bRequest 0x80`, `wValue 0x0000`, `wIndex = 16-bit address`, data =
  payload (1..192 bytes).
- Read fan rpm: `bmRequestType 0xC0`, `bRequest 0x81`, `wValue 0`, `wIndex = rpm address`, 2 bytes.
- Read firmware version: `0xC0/0x81`, `wIndex 0xB500`, 5 bytes, printed as `%x.%x.%x.%x.%x`.
- Commit = write one byte `0x01` to a commit address (below); 5 ms pause after each commit.
- Channel-1 address map (Uni Hub; per-channel stride 0x10 for mode/speed/direction/brightness,
  0x180 for LED data; add `0x10`/`0x180` per channel):

| wIndex | Meaning | Value(s) |
| --- | --- | --- |
| `0xe021` / `0xe031` / `0xe041` / `0xe051` | mode ch1..4 | `0x01` static, `0x02` breathing, `0x04` colour cycle, `0x05` rainbow, `0x07` meteor, `0x18` staggered, `0x1a` mixing, `0x1c` runway, `0x1f` firework, `0x21` stack, `0x22` stack multi colour, `0x23` neon |
| `0xe022` / `0xe032` / ... | speed ch1..4 | `0x04` slowest .. `0x00` fastest (inverted scale) |
| `0xe023` / `0xe033` / ... | direction | `0x00` LTR, `0x01` RTL |
| `0xe029` / `0xe039` / ... | brightness | `0x08` off, `0x03` 25%, `0x02` 50%, `0x01` 75%, `0x00` 100% (inverted) |
| `0xe300` / `0xe3c0` / `0xe480` / `0xe540` | LED colour data ch1..4 | 192 bytes, 64 LEDs, byte order **R B G** |
| `0xe02f` / `0xe03f` / `0xe04f` / `0xe05f` | commit ch1..4 | write `0x01` |
| `0xe020` (AL1.0) / `0xe021` (UniHub) | global action | sub-commands below |
| `0xe8a0+2n` | fan hub action ch n | 2 bytes speed word (`0x2003` quiet, `0x2206` high, `0x6c07` full) |
| `0xe890+n` / `0xe818+2n` | fan PWM action/commit ch n | write `0x00` to switch channel to PWM pass-through |
| `0xe800+2n` | fan rpm read ch n | 2 bytes |
- Global action sub-commands (written to the global action address, then commit `0xe02f`):
  `[0x34]` init; `[0x32, offset | fan_count]` set fan count per channel (offset `0x00/0x10/0x20/0x30`,
  fan count `0x00`=1 fan .. `0x03`=4 fans; the hub has no "0 fans" state — write 1 fan and black);
  `[0x33, ch_indices..., 0x08]` group channels for synced effects; `[0x30, 0x01]` enable on-board
  RGB control ("RGBH"), `[0x30, 0x00]` pass ARGB through to the motherboard header.
- AL 1.0 differences: global action address `0xe020`; LED data addresses `0xe500/0xe5f0/0xe6e0/0xe7d0`
  (each channel holds 5 fans x 60 bytes = 20 fan-ring LEDs + 12 rim LEDs per fan, per-fan segment
  stride 60 bytes, rim segment at +24 within each 60-byte fan block); AL-specific modes
  (`0x2b` colour cycle, `0x2c` tai chi, `0x2d` warning, `0x22` voice, `0x34` tornado, `0x36`
  spinning teacup, `0x35` staggered, `0x25` tide, `0x26` scan, `0x33` contest); speed scale is the
  V2-style `0x02..0xfe` inverted scale.
- Static colour: write 192 black-padded RBG bytes to the channel LED address, set mode `0x01`,
  commit. Per-LED direct: same data path with per-LED colours (max 64 LEDs/channel).
- Keep-alive: none. Flash/EEPROM: none known — all settings are runtime.

### 2. Uni Hub SL (0cf2:a100, fw v1.8) — HID report 0xE0, short reports

- Transport: HID interface 1, usage page `0xFF72`, usage `0xA1`. All packets start with report id
  `0xE0`; mode/merge/activate packets are 11 bytes total; colour packets are 194 bytes total.
- Sequence per update: activate every channel → merge (optional) → colour data → mode commit.

| Packet (total bytes) | Bytes | Meaning |
| --- | --- | --- |
| Activate (11) | `[0xE0, 0x10, 0x32, 0x10*channel + fan_count]` | channel 0-based, fan_count 1-4 |
| Merge on (11) | `[0xE0, 0x10, 0x33, 0x00, 0x01, 0x02, 0x03, 0x08]` | treat 4 channels as one 160-LED strip |
| Merge off (11) | `[0xE0, 0x10, 0x34]` | |
| Mode/commit (11) | `[0xE0, 0x10+channel, mode, speed, direction, brightness]` | see scales below |
| Colour data (194) | `[0xE0, 0x30+channel] + 192 bytes` | 64 LEDs, byte order **R B G** |

- Modes: `0x01` static, `0x02` breathing, `0x04` rainbow morph, `0x05` rainbow, `0x18` staggered,
  `0x1a` tide, `0x1c` runway, `0x1e` mixing, `0x20` stack, `0x21` stack multi colour, `0x22` neon,
  `0x23` colour cycle, `0x24` meteor.
- Brightness (inverted): `0x00`=100%, `0x01`=75%, `0x02`=50%, `0x03`=25%, `0x04`=0% (host scales
  colours); `0x08` = hard off. Speed (inverted): `0x02` slowest, `0x01` slow, `0x00` medium,
  `0xff` fast, `0xfe` fastest. Direction: `0x00` LTR, `0x01` RTL.
- 5 ms sleep between packets. Keep-alive: none. Flash/EEPROM: none.
- Firmware/serial come from HID product/serial strings (`LianLi-UNI FAN-SL-v1.8`).

### 3. Uni Hub V2-style: SL V2 (0cf2:a103/a105), AL V2 (0cf2:a104), SL Infinity (0cf2:a102)

- Transport: HID interface 1, usage page `0xFF72`, usage `0xA1`; report id `0xE0`. Colour packets
  are 353 bytes total (report id + 352); start/commit 65 bytes (SL Infinity uses 65-byte buffers
  for start/commit, SL V2 pads everything to 353 — both work).
- SL V2 / AL V2 sequence per channel: start → colour data → commit.

| Packet | Bytes | Meaning |
| --- | --- | --- |
| Start (65/353) | `[0xE0, 0x10, 0x60, (channel << 4) + fan_count]` | channel 0-based; fan_count 1-4 |
| Colour (353) | `[0xE0, 0x30+channel] + up to 288 bytes` | up to 96 LEDs (16 per fan x 6), byte order **R B G**; unused LEDs zero |
| Commit (65/353) | `[0xE0, 0x10+channel, mode, speed, direction, brightness]` | scales below |

- SL Infinity: start is `[0xE0, 0x10, 0x60, 1 + channel/2, fan_count]` — each fan array occupies
  **two** channels (even = ring spinner, odd = side LED band); colour/commit packets use the same
  `0x30+channel` / `0x10+channel` addressing as V2.
- Modes (SL V2 / AL V2): `0x01` static, `0x02` breathing, `0x04` rainbow morph, `0x05` rainbow,
  `0x18` staggered, `0x1a` tide, `0x1c` runway, `0x1e` mixing, `0x20` stack, `0x21` stack multi
  colour, `0x22` neon, `0x23` colour cycle, `0x24` meteor, `0x26` voice, `0x27` groove, `0x28`
  render, `0x29` tunnel; merged (multi-channel) variants `0x2a`-`0x2e`. SL Infinity uses the same
  table. Static/direct per-LED updates are sent as a full colour frame with mode `0x01`.
- Brightness/speed/direction scales: identical to the SL family above (inverted brightness
  `0x00`=100% .. `0x08`=off; speed `0x02`..`0xfe`).
- White-protection: OpenRGB scales any colour whose R+G+B exceeds 460 down by the factor
  `460/(R+G+B)` before sending (manufacturer LED limit) — worth reproducing.
- 5 ms sleep between packets. Keep-alive: none. Flash/EEPROM: none.

### 4. Uni Hub AL (0cf2:a101 fw v1.7) — dual subchannel HID variant

Same report id `0xE0`, but each physical channel has two logical subchannels (fan ring + edge
light), addressed with a stride of 2:

| Packet | Bytes | Meaning |
| --- | --- | --- |
| Start (65) | `[0xE0, 0x10, 0x40, channel + 1, fan_count]` | channel 0-based (payload uses 1-based) |
| Colour (146) | `[0xE0, 0x30 + fan_or_edge + channel*2] + 144 bytes` | 48 LEDs per subchannel, **R B G** (`fan_or_edge` = 0 fan ring, 1 edge) |
| Commit (65) | `[0xE0, 0x10 + fan_or_edge + channel*2, mode, speed, direction, brightness]` | |

- Modes (AL): `0x01` static, `0x02` breathing, `0x19` meteor, `0x1a` runway, `0x28` rainbow,
  `0x2b` colour cycle, `0x2c` tai chi, `0x2d` warning, `0x2e` voice, `0x2f` mixing, `0x30` stack,
  `0x31` tide, `0x32` scan, `0x33` contest, `0x35` rainbow morph, `0x36` tornado, `0x37` staggered,
  `0x38` spinning teacup.
- Keep-alive: none. Flash/EEPROM: none.

### 5. Strimer L Connect (0cf2:a200)

- Transport: HID interface 1, usage page `0xFF72`, usage `0xA1`; **255-byte reports**, report id
  `0xE0`. 12 zones: 6 x 20 LEDs on the 24-pin ATX strip, 6 x 27 LEDs on the 8-pin GPU strips.

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0xE0` |
| 0x01 | 1 | command + zone bit | mode: `0x10 \| zone`; colour: `0x30 \| zone`; zone = 0..11 |
| 0x02 | 1 | mode (mode packets) / first colour byte (colour packets) | modes below |
| 0x03 | 1 | speed | `0x02` slow, `0x01`, `0x00` medium, `0xfe` fast, `0xff` fastest |
| 0x04 | 1 | direction | `0x01` right, `0x00` left |
| 0x05 | 1 | brightness | `0x08`=0%, `0x03`=25%, `0x02`=50%, `0x01`=75%, `0x00`=100% |
| 0x02.. | up to 252 | colour data (colour packets), **R B G** per LED | |

- Modes: `0x00` off, `0x01` direct (per-LED), `0x02` breathing, `0x03` flashing, `0x04` rainbow
  morph, `0x05` rainbow wave, `0x06` spectrum cycle, `0x19` snooker, `0x1a` mixing, `0x1b` ping
  pong, `0x1c` runway, `0x1d` painting, `0x1e` tide, `0x1f` blow up, `0x20` meteor, `0x21` shock
  wave, `0x22` ripple, `0x23` voice, `0x24` bullet stack, `0x25` drizzling, `0x26` fade out, `0x27`
  colour transfer, `0x28` cross over, `0x29` twinkle, `0x2a` contest, `0x2b` parallel.
- Apply/commit: `[0xE0, 0x2c, 0x0f, 0xff, 0x00 ...]` after updating zones.
- Static colour: send mode `0x01` with the colour repeated across the zone (host-side replication);
  per-LED direct: mode `0x01` with per-LED RGB(BG-ordered) bytes.
- Keep-alive: none. Flash/EEPROM: none.

### 6. GA II Trinity / Trinity Performance (0416:7373 / 0416:7371)

- Transport: HID **interface 2** (Nuvoton VID `0416`); 64-byte writes and reads; no report id
  numbering beyond byte 0 = `0x01`.
- Firmware info: write `[0x01, 0x86, zeros...]` (64 bytes), then two 64-byte reads; ASCII version
  string starts at byte 6 of each reply.
- RGB control packet:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | constant | `0x01` |
| 0x01 | 1 | packet type | `0x83` (RGB control), `0x86` (firmware info) |
| 0x05 | 1 | constant | `0x13` |
| 0x06 | 1 | ring select | `0x00` inner, `0x01` outer, `0x02` both |
| 0x07 | 1 | mode | `0x01` rainbow, `0x02` rainbow morph, `0x03` static colour, `0x04` breathing, `0x05` runway, `0x06` meteor, `0x07` vortex, `0x08` crossing over, `0x09` tai chi, `0x0a` colourful starry night, `0x0b` static starry night, `0x0c` voice, `0x0d` big bang, `0x0e` pump, `0x0f` colours morph |
| 0x08 | 1 | brightness | `0x00` off .. `0x04` 100% (normal scale) |
| 0x09 | 1 | speed | `0x00` very slow .. `0x04` very fast (normal scale) |
| 0x0a | 12 | up to 4 colours, **RGB** each | used by static/breathing/runway/meteor/vortex/etc. |
| 0x16 | 1 | direction | `0x00` right, `0x01` left |

- There is no true per-LED channel on this board; OpenRGB's "direct" mode emulates effects by
  cycling the four colour slots. Static colour for the whole cooler: mode `0x03`, ring `0x02`,
  one or two RGB colours at `0x0a`.
- Keep-alive: none. Flash/EEPROM: none known. The pump/fan speed and LCD sides of GA II (LCD
  version) are not covered by open sources consulted here.

### 7. Fan PWM side of the UNI hubs (liquidctl, GPL-3.0-or-later)

- 4 fan channels per hub; commands are short HID writes starting `0xE0` (padded to 65 bytes by
  liquidctl):
  - Fixed speed: `[0xE0, 0x20 + channel_index, 0x00, speed_byte]` (channel index 0..3).
  - PWM sync toggle: device-specific prefix + `[channel_byte]` where channel_byte =
    `0x11 << index` (enable hardware PWM) or `0x10 << index` (manual): SL `[0xE0, 0x10, 0x31]`,
    AL `[0xE0, 0x10, 0x42]`, SLI/SLV2/ALV2 `[0xE0, 0x10, 0x62]`.
  - Speed byte formulas (0-100% duty; 0% has fixed values):
    - SL/AL: `floor((800 + 11*duty) / 19)`; 0% → `0x28`
    - SL Infinity: `floor((250 + 17.5*duty) / 20)`; 0% → `0x0a`
    - SL V2/AL V2: `floor((200 + 19*duty) / 21)`; 0% → `0x07`
  - RPM read: HID feature/input report `0xE0`, 65 bytes; rpm per channel as 2-byte big-endian,
    starting at offset 1 (SL/AL/SLI) or offset 2 (SLV2/ALV2).
- No feedback for commands; the hub accepts writes silently.

## Vendor software

Downloaded (no installation, no execution — static inspection only):

- **L-Connect 3 v2.1.29** — `20260924-L-Connect 3-x64-v2.1.29-bc599de7.exe`, 1,515,066,872 bytes
  (~1.45 GB), from Lian Li's official AWS CDN
  `https://lianli-update-2025.lianli-cn.com/L3_CX/20260924-L-Connect%203-x64-v2.1.29-bc599de7.exe`
  (linked from https://lian-li.com/l-connect3/).
- Packaging: PE executable whose embedded stub identifies as "Nullsoft Install System
  v18-Sep-2024.cvs" (NSIS 3.11-era). The NSIS first header sits at file offset `0x58000` with the
  **new container magic `EF BE AD DE`** (legacy NSIS uses `EF BE AD 7E`), followed by the
  `NullsoftInst` signature.
- Result: **could not be unpacked.** 7-Zip 24.09 refuses the new magic (patching it back to the
  legacy magic was attempted and still rejected by the NSIS handler), innoextract does not apply,
  and the file contains no embedded ZIP/cab/asar payloads (`PK\x03\x04` scan: zero hits, no
  `app.asar` strings — so it is a native, not Electron, application). Per the brief's rules no
  installer was executed and no decompilation was attempted, so L-Connect 3 internals (device
  database, plugin manifests, SDK DLLs) remain uninspected. Everything known about its behaviour in
  these notes comes from the open-source implementations above.
- Firmware versions published on the official changelog page (useful for gating): SL `v1.8`, AL
  `v1.7`, Strimer Plus V2 `v1.4`, SL-INF `v1.4`, SL V2 `v0.7`, AL V2 `v0.4`, GA II Trinity (R/P)
  `v0.7`, GA II LCD `v1.6`.
- A vendor page "L-Connect 3 × OpenRGB (Beta)" exists, indicating Lian Li's cooperation with the
  OpenRGB protocol work; no separate SDK or redistributable DLL is offered for download.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| SL/AL V2 + SL Infinity packet shapes (start/colour/commit, report `0xE0`) | high | Implemented in OpenRGB (GPL-2.0-or-later) and consistent with liquidctl's PWM writes on the same report id |
| Uni Hub SL packet shapes | high | Single OpenRGB driver (GPL-2.0-only) but closely mirrors the V2 driver structure; protocol values are simple facts |
| Uni Hub / AL 1.0 control-transfer address map | high | Full address tables in two independent OpenRGB drivers (UniHub and AL10 agree on the fan/rpm addresses) |
| Strimer L Connect 255-byte layout | high | Single driver but complete constants and zone sizes |
| GA II Trinity 64-byte layout | high | Header/mode enums and byte offsets in a dedicated OpenRGB controller |
| RBG (not RGB/GRB) colour order on all hub/Strimer colour packets | high | Every OpenRGB Lian Li driver comments and implements the R-B-G order independently |
| Inverted brightness/speed scales (`0x00`=100% / fastest) | high | Consistent across SL, SLV2, SLINF, AL drivers |
| AL V2 uses the same protocol as SL V2 | high | OpenRGB routes PIDs `0xa103/a104/a105` to the same controller class |
| White-LED limiter at sum 460 | medium | Single-implementation constant; described as "manufacturer limits" |
| SL Infinity two-channel-per-fan mapping | medium | OpenRGB hardcodes fan count to 4 and notes TODO; structure clear, per-array counts uncertain |
| PWM speed-byte formulas | high | liquidctl driver + upstream protocol doc + EightB1ts/uni-sync reference |
| RPM report offsets (1 vs 2) | high | Documented in liquidctl with per-family branches |
| GA II LCD / pump control protocol | low | No open-source implementation consulted covers it |
| Universal Screen (0416:8050) protocol details | low | OpenRGB driver is minimal (raw libusb screen device); not analysed in depth here |
| No flash/EEPROM writes exist in any Lian Li protocol | medium | None observed in any implementation; absence of evidence, not evidence of absence |

Nothing in this file has been tested on hardware by the author.

## Implementation recommendation

- **Generic data-driven HID "protocol pack"** (templates + fixed colour offsets, no checksums):
  - SL V2 / AL V2 / SL Infinity lighting (activate + colour-frame + commit templates; per-device
    start-byte variation and mode tables are plain data).
  - Strimer L Connect (mode/colour/apply templates over 255-byte reports).
  - Uni Hub SL (11-byte mode/activate/merge + 194-byte colour templates).
  - Uni Hub AL (fan/edge dual-subchannel templates).
  - GA II Trinity (single 64-byte mode template with colour slots).
- **Real code needed**:
  - The control-transfer families (Uni Hub `0cf2:7750`, AL fw v1.0): a small dedicated driver that
    can issue vendor control transfers with a `wIndex` address space (not plain HID writes), plus
    the fan-count/sync grouping state.
  - Fan PWM support on the hubs (speed-byte formulas, PWM-sync toggles, RPM reads) — arithmetic
    per family, fits a small table-driven module.
  - Firmware-string sniffing to pick the right variant on `0cf2:a101` (AL v1.7 HID vs AL v1.0
    control transfers) and `0cf2:a100` (only fw v1.8 is supported by the SL driver).
  - SL Infinity fan-array mapping (two HID channels per fan) as a layout translation layer.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- Strimer L Connect brightness: OpenRGB's Direct mode sends brightness byte 0x08, which the table above calls 0%. Unresolved; the pack keeps the bytes OpenRGB sends and is rated low confidence.

A third pass (round 3, while writing the UNI FAN hub and GA II Trinity packs) found these.
They win over the sections above as well.

- Uni Hub SL (section 2): the brightness table is wrong. OpenRGB's SL driver has no `0x04 = 0 %`
  code: `0x08` is "black (turned off)" and `0x03` to `0x00` are 25 % to 100 %, the same codes as
  the other hubs. The colour report does carry 64 LED slots, but OpenRGB's SL zones count fans
  (`leds_max` is 4) and copy one colour to each fan's 16 LEDs; the source never addresses LEDs
  inside a fan one by one.
- Uni Hub SL (section 2): a full update sends the fan count of all four channels, then the
  unmerge report once, then colours and mode per channel. A zone-only update sends colours and
  mode only.
- Device table (firmware gates): OpenRGB drives `0cf2:a100` only when the HID product string
  ends in `v1.8`, and `0cf2:a101` over HID only for `v1.7` (`v1.0` takes USB control transfers,
  anything else is dropped). A protocol pack cannot read the product string, so
  `lianli_uni_fan_sl` and `lianli_uni_fan_al` match those hubs whatever their firmware.
- Uni Hub V2-style (section 3): the SL Infinity start report carries no real fan count;
  OpenRGB hard-codes `0x04` (its source marks it TODO). The V2 start report's fan count is
  derived from the channel's LED count (16 per fan), which the pack reproduces from the zone
  length.
- Uni Hub AL (section 4): one OpenRGB zone is a whole channel of 80 LEDs that interleaves 8
  fan LEDs and 12 edge LEDs per fan (20 per fan). The fan subchannel holds 32 LEDs (96 bytes),
  the edge subchannel 48 (144 bytes). This hub's limiter is not the 460 sum: a grey colour
  (`R == G == B`) above 153 is clamped to 153.
- Limiters (sections 3 and 4): the SL V2 and SL Infinity limiter (`R + G + B > 460`, i.e. white
  capped near 60 %) and the AL limiter are host-side colour scaling. The packs
  reproduce them with `direct.max_sum` (460; 459 for the AL hub, which gives the same
  (153, 153, 153) white and also scales bright non-grey colours).
- GA II Trinity (section 6): OpenRGB's Direct mode is the static mode `0x03` and defaults to
  hardware brightness `2` (50 %) without scaling colours on the host. liquidctl's GA II driver
  (`driver/ga2_lcd.py`, GPL-3.0-or-later, for the GA II LCD `0416:7395`, an id OpenRGB does not
  list) sends brightness `4` and builds the same `0x83` report. OpenRGB maps its "left" to
  direction `1` and every other direction to `0`.
- Fan speeds (section 7): liquidctl reads the speeds with `hid_get_input_report`, a
  control-transfer read of input report `0xE0` (65 bytes), not an interrupt read and not a
  feature report. The pack engine has no such read, so the hub packs expose no fan-speed
  property.
