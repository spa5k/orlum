# Ducky protocol notes

Ducky keyboards have two documented direct-lighting protocols, both reverse engineered in OpenRGB. The older one (One 2 RGB / Shine 7, VID `04d9` PIDs `0348`/`0356`) is a simple 10-packet 64-byte output-report transaction with per-key RGB bytes at fixed offsets — nearly a perfect data-driven "protocol pack". A newer documented protocol (Ducky One-series RGB, `04d9:0245`) is much richer: session modes, 12 built-in hardware effects, a 15-keys-per-report live paint path for direct mode, an 8-layer per-key upload, and an explicit save-profile command (which Lightsmith must never send). The current One 3 series has **no public protocol** — its configurator is a WebHID web app and the community states openly that the protocol is not public. Nothing here was tested on hardware.

## Sources

| Source | URL | Licence / SPDX | Used for |
| --- | --- | --- | --- |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyKeyboardController.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/DuckyKeyboardController/DuckyKeyboardController.cpp | `SPDX-License-Identifier: GPL-2.0-or-later` | One 2 RGB / Shine 7 packet sequence: init `41 01`, colour init `56 81`, 8 data packets `56 83`, terminate `51 28`, 2 ms inter-packet delay |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyKeyboardController.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | VID `0x04D9`, PIDs `0x0348` (Shine 7 / One 2 RGB), `0x0356` (One 2 RGB TKL) |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyKeyboardControllerDetect.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Detection on interface 1 |
| OpenRGB `Controllers/DuckyKeyboardController/RGBController_DuckyKeyboard.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | 132-LED full-size / 108-LED TKL matrix maps, 155×3 RGB colour buffer, direct mode only, `@save :x:` |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyOneSeriesController/DuckyOneSeriesController.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | One-series protocol: 64-byte reports, session modes (0x41), effects (0x51/0x52 + 0x2B entries + 0xE1 activation), live paint (0xC0), per-key 0xB0 multi-layer upload, save profile `50 55`, init sequence, timing constants, effect/speed tables |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyOneSeriesController/DuckyOneSeriesController.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Report ids, session-mode bytes, effect codes, 15-keys-per-paint-report limit, 384-byte FWIndex buffer, 120 wired LEDs |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyOneSeriesController/DuckyOneSeriesControllerDetect.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | PID `0x0245` (DKON1708ST), interface 1, usage page `0xFF00`; IAP flashing PIDs (+0x1000) excluded |
| OpenRGB `Controllers/DuckyKeyboardController/DuckyOneSeriesController/RGBController_DuckyOneSeries.cpp/.h` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` (`RGBController_DuckyOneSeries.h`) | Modes exposed (Direct + effects), device-specific "Keyboard Layout" setting |
| OpenKey (WebHID configurator) protocol page | https://openkey-alpha.vercel.app/protocols/ducky-rgb | open-source project (facts) | Confirms the One 2/Shine 7 protocol matches OpenRGB and that the **One 3 protocol is not public** |
| Ducky downloads page | https://ducky.global/pages/downloads | vendor page (facts) | One 3 model codes DKON2108ST / DKON2187ST / DKON2167ST, firmware downloads |

OpenRGB files relied on are all **GPL-2.0-or-later**.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Ducky One 2 RGB (full size) / Shine 7 | keyboard | 04d9:0348 | HID output reports, interface 1 | ducky_direct_v1 | OpenRGB DuckyKeyboardController |
| Ducky One 2 RGB TKL | keyboard | 04d9:0356 | HID output reports, interface 1 | ducky_direct_v1 | OpenRGB DuckyKeyboardController |
| Ducky One-series RGB (DKON1708ST) | keyboard | 04d9:0245 | HID output/input reports, interface 1, usage page 0xFF00 | ducky_oneseries | OpenRGB DuckyOneSeriesController |
| Ducky One 3 100% RGB (DKON2108ST) | keyboard | not confirmed | USB HID (WebHID web app) | ducky_one3 (unpublished) | Ducky downloads page + OpenKey note |
| Ducky One 3 TKL RGB (DKON2187ST) | keyboard | not confirmed | as above | ducky_one3 (unpublished) | Ducky downloads page |
| Ducky One 3 SF 65% RGB (DKON2167ST) | keyboard | not confirmed | as above | ducky_one3 (unpublished) | Ducky downloads page |

Not listed: Ducky Zero / Zero 6108 (different VID, reported in an OpenRGB issue as `0x0CA3`-range IDs — unconfirmed, no protocol), Project D (Dead Royal), Shine 2/3 legacy boards.

## Protocol families

### 1. `ducky_direct_v1` — One 2 RGB / Shine 7 (`04d9:0348`, `04d9:0356`)

Pure one-way output reports, no response handling. All packets are 65 bytes through hidapi (report id `0x00` + 64 bytes), with a 2 ms sleep between packets. Interface 1.

Sequence to set per-key colours (the only transaction — every LED update replays all ten packets):

1. **Initialize direct mode**: `00 41 01 00…` (bytes 1-2 = `41 01`).
2. **Initialize colour packet**: `00 56 81 00 00 01 00 00 00 08 00 00 00 AA AA AA AA` — byte 5 = `0x01`, byte 9 = `0x08` (8 data packets follow), bytes 0x0D-0x10 = `AA AA AA AA`.
3. **Eight colour-data packets**, first byte pairs `00 56 83 <packet_id>`:
   - Packet 0 has a header: byte 5 = `0x01`, byte 9 = `0x80`, byte 0x0A = `0x01`, byte 0x0C = `0xC1`, bytes 0x11-0x14 = `FF FF FF FF`; colour data starts at **offset 0x19** (40 bytes = 13 RGB triplets).
   - Packets 1-7 carry colour data from **offset 0x05** (60 bytes = 20 RGB triplets each).
   - Total capacity 40 + 7×60 = 460 bytes; OpenRGB sends `min(LEDs×3, 155×3)` bytes of packed RGB, so the full-size (132 LEDs, 396 bytes) and TKL (108 LEDs, 324 bytes) frames fit with room to spare.
4. **Terminate colour packet**: `00 51 28 00 00 FF 00…` — bytes 1-2 = `51 28`, byte 5 = `0xFF`.

- Colour byte order: **RGB** triplets in logical LED order (matrix maps in the OpenRGB controller give the logical order).
- Checksum: none (the `AA AA AA AA` bytes are fixed markers).
- Keep-alive: none.
- **Save to flash:** none — direct mode only (`@save :x:` in OpenRGB). Hardware effects and persistent settings are only reachable from the keyboard's built-in Fn shortcuts. Nothing in this protocol writes flash.
- Non-lighting: none exposed.

### 2. `ducky_oneseries` — One-series RGB (`04d9:0245`, DKON1708ST)

A request/response protocol on 64-byte reports (command at offset 0; hidapi prefix byte `0x00` on write; interface 1, usage page `0xFF00`). Most commands are answered by the device (`hid_read_timeout` 100 ms; reply `FF AA` in bytes 0-1 = command rejected). Timing rules: 5 ms between chunks of one frame/upload, 10 ms between config steps, 20 ms around mode switches, 50 ms before repeating a Color-Wave/Rain activation.

Report ids:

| Report id | Name | Used for |
| --- | --- | --- |
| `0x12` | DEVICE_QUERY | `12 20` → firmware version, UTF-16LE string at byte 8 |
| `0x40` | EFFECT_QUERY | `40 63` → effect status; also drains pending group-0 events |
| `0x41` | MODE_SELECT | byte 1: `0x00` leave all modes, `0x01` config session, `0x02` paint mode |
| `0x42` | EVENT_SUB | subscribe to device events (init only) |
| `0x50` | PROFILE_FAMILY | profile select / **`50 55` = save active profile (flash!)** |
| `0x51` | COLOR_DATA | effect config: `51 28` (set/activate), `51 2B` (effect entry), `51 29` (config header), `51 30` (commit slot) |
| `0x52` | COLOR_WRITE | `52 28` = read colour-data header / commit step |
| `0xC0` | LIVE_PAINT | direct-colour painting |

Session model: bit 0 (config session) gates the `0x50`/`0x51` family; bit 1 (paint mode) gates `0xC0` and silences the config family. Entering paint mode blanks the LED frame; leaving it re-renders the active profile's effect.

**(a) Static colour (whole device)** — via live paint:

1. Stop any animation: `41 01` (config session), then `51 28 00 00 FE` (marker `0xFE` = off).
2. Enter paint mode: `41 02`; then commit with auto-refresh: `C0 F0 00 00 01`.
3. Fill: `C0 00 00 00 R G B` (bytes 4-6 = R, G, B).
4. Stay in paint mode — clearing it would re-render the profile's effect. (Config-session commands automatically leave paint mode first.)

**(b) Per-key direct colours** — same paint path:

- Per-key report: `C0 01 <count> 00` then up to **15** entries of `(fwindex, R, G, B)` starting at byte 4 (4 bytes each): `C0 01 0F 00 [idx R G B] × 15 …`.
- `fwindex` is the firmware LED slot (0-119 wired; 128 slots exist, unwired slots ignored).
- A full frame of 120 LEDs = 8 paint reports at 5 ms spacing.

**(c) Built-in effects** (volatile, 5-step protocol): `41 01` → `51 28 00 00 <code>` → `51 2B 02 00 <code> <speed> <flag> <param> FF FF <fgRGB> <bgRGB> FF…` (entry: byte 2-3 = layer `02 00`, byte 4 code, byte 5 speed, byte 6 flag — bit 7 random/rainbow, bits 0-5 direction: Color Wave `0x00` L→R / `0x04` R→L / `0x02` down / `0x06` up, Snake `0x00`/`0x02`; byte 7 param — wave colour count or rain density inverted; bytes 8-9 `FF FF`, bytes 10-12 fg RGB, 13-15 bg RGB) → `52 28` → `51 28 00 00 E1 <code@17>` (activate: marker `0xE1` at byte 4, effect code at byte **17**). Color Wave and Rain need the entry+commit+activate sequence repeated once after ~50 ms.

Effect codes: `0x00` static, `0x01` full random, `0x02` breathing, `0x03` color cycle (brightness as `FF <0x33/0x46/0x59/0x6C/0x7F> 00` triple), `0x04` reactive, `0x05` color wave, `0x06` aurora, `0x07` ripple, `0x08` rain, `0x09` snake, `0xB0` custom per-key, `0xFE` off. Per-effect discrete speed tables (7 timing values, e.g. breathing `46 3C 37 31 2C 26 1C`) are tabulated in the OpenRGB controller.

**(d) Persistent per-key mode (0xB0)** — uploads a 384-byte per-key buffer (128 slots × 3 bytes RGB at `fwindex*3`) as 8 multi-layer packets `51 A8 <layer> 00 <48 bytes>`, layers 0, 2, 4, 6, 8, 10, 12, 13 (layer 13 carries a rearranged slice: bytes 0-23 = buffer[312..335], bytes 24-47 = buffer[336..383]), each preceded/followed by `51 30 <slot>` commits (`51 30 00` before, `51 30 01` after), then a `51 29` config header with effect type `0xB0`, a `51 2B` entry, `52 28`, and activation `51 28 … E1 B0@17`, closed with `40 63`. OpenRGB uses this path for a persistent Static fill as well.

- Colour byte order: **RGB** everywhere.
- Checksum: none; fixed markers (`0xAA`-prefixed handshake only in the reject reply).
- Keep-alive: none; frames persist while paint mode stays active (auto-refresh commit), effects run on-device.
- **Save to flash:** `50 55` (SaveActiveProfile) explicitly saves; the `0xB0` per-key mode is described as persistent per-key config. Never send `50 55` or build `0xB0` uploads for a Lightsmith-owned device; use the paint path only.
- Non-lighting: firmware version (`12 20`, UTF-16LE at byte 8), effect status (`40 63`), profile family select (0x50 subcommands), event subscription (`42`).

Init sequence at open (state sync only, no profile switch — deliberately): `42 …` (subscribe group-0 events) → `40 63` → `41 01` → `52 00` → `52 01 01` → `52 29 01` → `52 28`.

### 3. One 3 series — no public protocol

Ducky's own configurator for the One 3 is a WebHID web app; the OpenKey project (which reimplements the One 2/Shine 7 protocol from OpenRGB) states plainly that the One 3 protocol is not public, and no capture-derived documentation was found. The One 2-era protocols above may or may not overlap with One 3 firmware — no evidence either way. Firmware updaters are distributed per model (DKON2108ST / DKON2187ST / DKON2167ST) on ducky.global.

## Vendor software

- Ducky has **no desktop RGB suite**; configuration of supported models is via keyboard shortcuts, the One 3 WebHID web configurator, and per-model firmware updater exes (ducky.global/pages/downloads). Nothing was downloaded: the download page exposes only per-model manual/firmware links, whose updaters are flashing tools with no device database of interest. (Attempted: none beyond page inspection — brief allows skipping after a few attempts; the pages yielded no installer of protocol value.)
- No vendor DLL/SDK exists or is known for the host side.
- SignalRGB and OpenKey cover Ducky devices on the OpenRGB-derived protocols above; no additional vendor-side artifacts inspected.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| `ducky_direct_v1` packet sequence, offsets, capacities | High | Full OpenRGB implementation (GPL-2.0-or-later); reimplemented independently by OpenKey |
| 132/108 LED counts and logical RGB order | High | Matrix maps in OpenRGB; matches keyboard layouts |
| `ducky_oneseries` report ids, session model, paint packets | High for structure | New (2026) hardware-verified OpenRGB driver with explicit "verified on hardware" detector comment; internal detail (exact echo behaviour) Medium |
| `ducky_oneseries` effect codes/speed tables/0xB0 layer scheme | Medium-High | Documented in a hardware-verified driver, but complex; no second implementation to cross-check |
| `50 55` saves profile to flash | High | Explicitly named SaveActiveProfile in the driver |
| DKON1708ST = `04d9:0245` model naming | Medium | OpenRGB comment; Ducky model-code conventions partially match public product codes |
| One 3 protocol unpublished | High | OpenKey statement + absence of any public implementation |
| 2 ms / 5 ms / 10 ms / 20 ms / 50 ms timing constants | High | Hard-coded in OpenRGB with rationale comments |

## Implementation recommendation

- **`ducky_direct_v1` is the best data-driven protocol-pack candidate of this whole brand survey**: ten fixed 65-byte output-report templates, per-key colour bytes at fixed offsets (40 bytes at 0x19 in packet 0, 60 bytes at 0x05 thereafter), no checksum, no keep-alive, no flash writes, no response parsing. Two PIDs (`0348`/`0356`) and two LED-count variants.
- **`ducky_oneseries` needs real code**: session state machine (config vs paint mode), chunking (15 keys/report), timing, and the effects' per-effect speed tables. Worth it — it is the only Ducky family with a clean, volatile, hardware-blanking direct mode plus real hardware effects. Restrict Lightsmith to the paint path + `51 28 … FE` off; never `50 55` / `0xB0` (persistent).
- **Skip** the One 3 until someone publishes captures; the WebHID app would make a capture straightforward if an owner contributes one.

## Corrections found while writing the packs (round 3)

Checked against OpenRGB `fbe93df29f3362c0b9b787700989ee6106deb1b6` while writing
`assets/protocols/ducky/ducky_one_series.toml`. Where this section and the text above
disagree, this section wins.

- One 2 RGB / Shine 7: the eight colour packets do not split at an LED boundary. Packet 0
  carries 40 colour bytes at 0x19 (LEDs 0-12 and the red byte of LED 13), packets 1-7 carry 60
  bytes each at 0x05; OpenRGB always sends 465 bytes (155 LEDs). A protocol pack sends the
  same number of LEDs in every packet, so this frame needs engine support (first chunk of 13
  LEDs with a 25-byte header, then chunks of 20).
- One Series (`04d9:0245`): every mode of the OpenRGB driver carries `MODE_FLAG_MANUAL_SAVE`
  and the painted frame is "RAM-only", but the init sequence subscribes to an "auto-persisted"
  device event. The hardware effects (`0x51`/`0x52` five-step protocol) edit the active
  profile's context and may be saved by the firmware itself; the pack has only the paint fill
  and the `0xFE` stop marker. Per-key paint reports need a per-LED index byte (`fwindex`,
  R, G, B), which the pack format lacks.
- One Series zone: 120 firmware LED slots (0-119), wire order = slot number, not row-major.
- Round 3, after the pack format gained per-LED entries and colour byte windows:
  `ducky_one_series` has Direct (the init sequence and paint-mode entry once, then eight
  `C0 01 <count> 00` reports of 15 `fwindex, R, G, B` entries per frame). It sends all 120
  slots; OpenRGB skips the slots its layout table marks unwired and sends a single fill report
  when every LED has the same colour. `ducky_one2_rgb` covers `04d9:0348` (132 LEDs) and
  `04d9:0356` (108 LEDs) with `color_bytes` windows; it sends zeros where OpenRGB sends the
  rest of its uninitialised 465-byte buffer.
