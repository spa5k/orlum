# Wooting protocol notes

Wooting keyboards are the rare case where the vendor's own RGB SDK is open source (wooting-rgb-sdk, MPL-2.0), so the RGB protocol is fully documented. Three protocol generations share one command channel: V1 (Wooting One/Two on the old Atmel VID `03eb`) uses five 128-byte output reports with a CRC-16 and a per-LED 8-bit RGB memory map; V2 (everything on VID `31e3` with usage page `0x1337`) packs the whole matrix as RGB565 into one 256-byte report; V3 ("multi-report", usage page `0xFF55`, current 60HE/80HE/UwU firmware) sends the same RGB565 payload in numbered 2046-byte reports. A small 8-byte feature-report command channel handles single-key colour, resets and init. There is no flash-save exposure and no keep-alive — direct RGB writes are volatile overlays on top of the profile stored by Wootility. Layouts are per-model with exact row/column counts. Nothing here was tested on hardware.

## Sources

| Source | URL | Licence / SPDX | Used for |
| --- | --- | --- | --- |
| wooting-rgb-sdk `src/wooting-usb.h` | https://github.com/WootingKb/wooting-rgb-sdk/blob/main/src/wooting-usb.h | MPL-2.0 (header: "Mozilla Public License, v. 2.0") | Device types/layouts, command ids (`11`/`19`/`30`/`31`/`32`/`33`), key-code limits, RGB_RAW_BUFFER_SIZE, response sizes |
| wooting-rgb-sdk `src/wooting-usb.c` | https://github.com/WootingKb/wooting-rgb-sdk/blob/main/src/wooting-usb.c | MPL-2.0 | VID `0x03EB`/`0x31E3`, full PID table (incl. 80HE+ `0x1410`), per-device meta (rows/columns/led_index_max/uses_small_packets/uses_multi_report), v1/v2/v3 buffer formats, small-packet splitting, feature-report framing, CRC-16-CCITT, layout query (command 19), init on connect |
| wooting-rgb-sdk `src/wooting-rgb-sdk.c` | https://github.com/WootingKb/wooting-rgb-sdk/blob/main/src/wooting-rgb-sdk.c | MPL-2.0 | Physical LED index map (`rgb_led_index`), pwm memory map, gamma LUT on the v1 path, single-key colour parameter packing (`KeyboardMatrixID` = row<<5 \| column; ANSI/ISO shift+enter dual writes), RGB565 encode/decode |
| OpenRGB `Controllers/WootingKeyboardController/WootingKeyboardControllerDetect.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/WootingKeyboardController/WootingKeyboardControllerDetect.cpp | `SPDX-License-Identifier: GPL-2.0-or-later` | Usage pages `0x1337` (V1/V2) and `0xFF55` (V3), PID families incl. ARM variants, PID low-nibble gamepad-emulation modes (0=XINPUT, 1=DINPUT, 2=none), detector registration for One legacy `03eb:ff01` / Two legacy `03eb:ff02` |
| OpenRGB `Controllers/WootingKeyboardController/WootingKeyboardController.h` / `.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | 8-byte feature-report framing (magic `D0 DA`, reversed parameter order), layout constants |
| OpenRGB `Controllers/WootingKeyboardController/WootingV1KeyboardController.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | 129-byte v1 report, magic words, slave/register addressing, CRC-16 (init 0, poly 0x1021) over 127 bytes |
| OpenRGB `Controllers/WootingKeyboardController/WootingV2KeyboardController.cpp` / `WootingV3KeyboardController.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | v2 257-byte report and v3 2046-byte report (byte 0 = `4`, magic `D1 DA`), RGB565 layout from offset 4 |
| OpenRGB `Controllers/WootingKeyboardController/RGBController_WootingKeyboard.cpp` | (same repo) | `SPDX-License-Identifier: GPL-2.0-or-later` | Per-model matrix maps: full 6×21, One/TKL 6×17, 80HE 6×17, 60HE 5×14, UwU 5×7 |
| wooting-analog-sdk (non-lighting pointer) | https://github.com/WootingKb/wooting-analog-sdk | per repo (SDK) | Analog key values; separate SDK, out of scope here |

OpenRGB files relied on are all **GPL-2.0-or-later**. No GPL-2.0-only or untagged OpenRGB file was used for this brand.

## Device table

All are keyboards (the UwU is a keypad). VID `03eb` is the old Atmel VID (V1 firmware only); `31e3` is Wooting's own VID. On `31e3` devices the PID's lowest nibble selects the gamepad-emulation mode: `x0` = XInput, `x1` = DirectInput, `x2` = no emulation — all three behave identically for RGB.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Wooting One (V1 firmware) | keyboard | 03eb:ff01 | HID output 129 B + feature 8 B, usage page 0x1337 | wooting_v1 | OpenRGB detect, SDK |
| Wooting Two (V1 firmware) | keyboard | 03eb:ff02 | HID output 129 B + feature 8 B, usage page 0x1337 | wooting_v1 | OpenRGB detect, SDK |
| Wooting One (V2 firmware) | keyboard | 31e3:1100 (+1101/1102) | HID output 257 B (or 4×65 B) + feature 8 B, usage page 0x1337 | wooting_v2 | SDK |
| Wooting Two (V2 firmware) | keyboard | 31e3:1200 (+1201/1202) | as above | wooting_v2 | SDK |
| Wooting Two Lekker Edition | keyboard | 31e3:1210 (+1211/1212) | as above | wooting_v2 | SDK |
| Wooting Two HE | keyboard | 31e3:1220 (+1221/1222) | as above | wooting_v2 | SDK |
| Wooting Two HE (ARM) | keyboard | 31e3:1230 (+1231/1232) | as above, **small packets** (4×65 B) | wooting_v2 (small) | SDK |
| Wooting 60HE | keyboard | 31e3:1300 (+1301/1302) | as above | wooting_v2 | SDK |
| Wooting 60HE (ARM) | keyboard | 31e3:1310 (+1311/1312) | small packets | wooting_v2 (small) | SDK |
| Wooting 60HE+ | keyboard | 31e3:1320 (+1321/1322) | small packets | wooting_v2 (small) | SDK |
| Wooting 60HE v2 | keyboard | 31e3:1340 (+1341/1342) | 257 B or 2046 B depending on firmware (usage page decides) | wooting_v2 / v3 | SDK |
| Wooting 80HE | keyboard | 31e3:1400 (+1401/1402) | usage page decides (0x1337 → v2, 0xFF55 → v3) | wooting_v2 / v3 | SDK, OpenRGB |
| Wooting 80HE+ | keyboard | 31e3:1410 (+1411/1412) | as 80HE | wooting_v2 / v3 | SDK |
| Wooting UwU (non-RGB) | other | 31e3:1500 (+1501/1502) | RGB not supported (led_index_max 0) | — | SDK |
| Wooting UwU RGB | other | 31e3:1510 (+1511/1512) | small packets | wooting_v2 (small) | SDK |

## Protocol families

All three generations share the same **command channel**: an 8-byte HID *feature* report, and differ only in the *output* report used for the full colour frame.

### Command channel (all generations)

8-byte feature report:

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | Report id: `0x00` (V1/V2), `0x01` on multi-report (V3) devices |
| 1 | 1 | Magic `0xD0` (`0xD1` on V3) |
| 2 | 1 | Magic `0xDA` |
| 3 | 1 | Command id |
| 4-7 | 4 | Parameters, **reversed**: byte 4 = param3, byte 5 = param2, byte 6 = param1, byte 7 = param0 |

| Command | Name | Parameters (param0..param3) | Meaning |
| --- | --- | --- | --- |
| 11 (`0x0B`) | RAW_COLORS_REPORT | — | Used as report id in the big colour-frame reports |
| 19 (`0x13`) | DEVICE_CONFIG_COMMAND | — | Query device config; reply byte **10** (V2) or **9** (V1) = layout: 0 ANSI, 1 ISO, 2 JIS, 3 ANSI split, 4 ISO split |
| 30 (`0x1E`) | SINGLE_COLOR_COMMAND | v2: param0 = `row<<5 \| column`, param1 = R, param2 = G, param3 = B; v1: param0 = physical LED index, param1..3 = R, G, B | Set one key's colour |
| 31 (`0x1F`) | SINGLE_RESET_COMMAND | v2: param0 = `row<<5 \| column`; v1: param0 = LED index | Reset one key to profile colour |
| 32 (`0x20`) | RESET_ALL_COMMAND | — | Reset all keys to profile colours (releases the overlay) |
| 33 (`0x21`) | COLOR_INIT_COMMAND | — | Must be sent once after opening the device, before any colour data |

After each feature send, the SDK reads the device's response (V1: 128 bytes, V2: 256, V3: 2046) with a 1000 ms timeout; the read also clears pending input reports.

Single-key colour on v2-interface devices (wire bytes): `01 D1 DA 1E B G R (row<<5|col)` — byte 4 carries **B**, byte 7 the matrix id (3-bit row in the top bits, 5-bit column in the low bits).

### `wooting_v1` — One / Two legacy (`03eb`, usage page 0x1337)

Full-frame colour = up to **five** 129-byte HID *output* reports (`hid_write` with a leading `0x00` report-index byte):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | `0x00` (report index, unused) |
| 1-2 | 2 | Magic `0xD0 0xDA` |
| 3 | 1 | `0x0B` (RAW_COLORS_REPORT) |
| 4 | 1 | Slave number: PART0/1 = `0`, PART2/3 = `1`, PART4 = `2` |
| 5 | 1 | Register start address: `0x00` or `0x60` (96) |
| 6-125 | 96 | Colour payload for this part (see below) |
| 126 | 0 | (unused zero) |
| 127-128 | 2 | CRC-16, little-endian (low byte at 127) |

- Payload addressing: each part covers 24 LEDs (parts 0-3 = LED indices 0-95, part 4 = 96-119, part 4 exists only on the Two). For LED index *i*, the base offset inside the 96-byte payload is `pwm_mem_map[i % 24]` with `pwm_mem_map = [0x00..0x05, 0x08..0x0D, 0x30..0x35, 0x38..0x3D, 0x60..0x65, 0x68..0x6D, 0x90..0x95, 0x98..0x9D]` (48 entries). The colour is stored planar: R at `base`, G at `base+0x10`, B at `base+0x20`. The SDK applies a 256-entry gamma LUT before storing; OpenRGB stores raw values.
- Colour byte order: planar R/G/B (not sequential triplets).
- Logical key → physical LED index map: a fixed 6×21 table (`rgb_led_index`) shared by One and Two; unused entries are `255`. Key-code limits: One 95, Two 116. Two layout quirks: left shift exists as both ANSI (9) and ISO (7) LEDs, enter as ANSI (65) and ISO (62) — the SDK writes both on each colour set.
- Checksum: CRC-16/CCITT-style: init `0x0000`, polynomial `0x1021`, MSB-first, no reflection, no final XOR, computed over **bytes 0..126 inclusive** (127 bytes) of the report; stored low byte first.
- Keep-alive: none; the frame stays until reset (command 32) or the next frame.
- **Save to flash:** none — direct RGB is an overlay; profiles are a Wootility concern. No command in the RGB set writes to flash.
- Non-lighting: layout query (command 19), firmware/serial strings via standard HID strings.

### `wooting_v2` — VID `31e3`, usage page `0x1337`

Full-frame colour = **one** 257-byte HID *output* report:

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | `0x00` |
| 1-2 | 2 | Magic `0xD0 0xDA` |
| 3 | 1 | `0x0B` |
| 4-255 | 252 | 6×21 matrix of RGB565 values, little-endian, row-major, unused columns zero |

RGB565 encoding: `(R & 0xF8) << 8 | (G & 0xFC) << 3 | (B & 0xF8) >> 3` (5 red, 6 green, 5 blue).

- Devices whose report descriptor declares **64-byte** reports ("small packets") take the same 256-byte frame split into **four** 65-byte writes: write *i* = `0x00` followed by the 64 bytes of the big report starting at offset `i*64+1`. (Two HE ARM, 60HE ARM/+, UwU RGB.)
- Matrix dimensions per device: One 6×17 (led_index_max 95), Two family 6×21 (116), 60HE family 6×14 (116), UwU RGB 5×7 (18). There is no per-key remap table at this layer — logical row/column order.
- Everything else (command channel, no keep-alive, no flash writes) as above.

### `wooting_v3` (multi-report) — usage page `0xFF55`

Current firmware (2.12+) on 60HE v2, 80HE family, and updated 60HEs. The device exposes numbered reports; the RGB frame is report **id 5** (the 2046-byte numbered report):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | Report id `0x05` |
| 1-2 | 2 | Magic `0xD1 0xDA` |
| 3 | 1 | `0x0B` |
| 4-255 | 252 | Same RGB565 6×21 payload as v2 (rest of the 2046-byte report unused/zero) |

Total write length 2047 bytes (hidapi includes the report-id byte). Command channel uses report id `0x01` and magic `0xD1`. Response reads are up to 2046 bytes and return in one read.

### Sequence recipes

Set one static colour for the whole device (v2 device):

1. Feature: `00 D0 DA 21 00 00 00 00` (init, once after open).
2. Build the 6×N RGB565 matrix filled with the colour ( honouring the model's column count), send as the 257-byte output report (or 4 small packets).
3. On close: feature `00 D0 DA 20 00 00 00 00` (reset all) to hand lighting back to the keyboard's profile.

Per-key direct: either one full frame per update (preferred; one report), or per-key feature commands (30) — one 8-byte feature report per key, much slower but no framebuffer needed. Layout query (feature 19) tells ANSI/ISO/JIS/split if layout-specific handling is wanted (only the v1 path needs ISO-specific extra LEDs).

## Vendor software

- **Wootility** (vendor configurator, wooting.io) — download page is JS-rendered; no static download URL could be extracted with curl (one attempt), so it was **not downloaded**. Wootility is Electron-based; its device database (if any) was therefore not inspected. Not required: the RGB SDK is open source and Wootility uses the same protocol.
- **wooting-rgb-sdk** (the vendor's own SDK, MPL-2.0) — prebuilt `wooting-rgb-sdk.dll` ships in the repo's GitHub releases with exported C functions `wooting_rgb_...` / `wooting_usb_...` (see header list above; e.g. `wooting_usb_send_buffer_v1/v2/v3`, `wooting_usb_send_feature`, `wooting_usb_get_device_meta`, `wooting_rgb_direct_set_key`, `wooting_rgb_array_update_keyboard`, `wooting_rgb_reset_rgb`). Licence terms: MPL-2.0 (file-level copyleft; usable as a dynamic dependency). Lightsmith will not need it — the protocol above is complete — but it is the loadable-vendor-DLL fallback if ever required.
- **wooting-analog-sdk** (MPL/other, separate project) — for analog key values, not lighting.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Command ids, magic words, report sizes for all three generations | High | Vendor SDK source (MPL-2.0) and OpenRGB agree byte-for-byte |
| RGB565 packing and 6×21 row-major layout | High | SDK `encodeColor` + both OpenRGB v2/v3 controllers |
| v1 CRC-16 (init 0, poly 0x1021, over 127 bytes, LE storage) | High | Identical implementation in SDK and OpenRGB |
| v1 pwm memory map and planar R/G/B storage | High | Same tables in SDK and OpenRGB; SDK adds gamma, OpenRGB does not (both accepted by firmware) |
| Small-packet split (4×65 B) rules | Medium-High | SDK implementation + descriptor sniffing logic (`0x95` vs `0x96` item); exact device list from SDK meta, hardware untested here |
| V3 report id 5 / 2046-byte frame | Medium-High | SDK + OpenRGB v3 controller; comments in SDK explain the 510-byte intermediate report ids; hardware untested here |
| Per-model matrix dimensions (60HE 6×14, 80HE 6×17, UwU 5×7) | Medium-High | SDK meta + OpenRGB matrix maps; 80HE map only in OpenRGB (newer addition) |
| No keep-alive needed, RGB writes volatile | High | SDK only sends init once and frames on demand; `reset_rgb` on close restores profile lighting |
| PID low-nibble gamepad modes and the full PID list | High | SDK enumeration table (incl. 80HE+ 1410, 60HEv2 1340) |
| Wootility internals | Low | Not inspected (download skipped) |

## Implementation recommendation

- **Real code, not a plain template pack** — but small and self-contained. A single Wooting driver can cover all three generations: the differences are (a) transport wrapper (129 B + CRC + mem map + gamma vs 257 B RGB565 vs 2046 B numbered), (b) per-model matrix size, (c) the shared 8-byte command channel. No keep-alive, no flash writes, init-once/reset-on-close — a perfect fit for Lightsmith's safety model.
- Per-key direct colours come free with the full-frame path (build the whole matrix each frame; 60 Hz is trivial at 257 bytes). The per-key feature commands are only useful for single-key touches.
- VID `03eb` legacy support is optional (old firmware only); VID `31e3` with usage-page-driven generation choice is the main target. Skip the UwU non-RGB PID `1500`.
- Read battery/polling etc. through the analog SDK domain if ever needed — the RGB protocol exposes only the layout byte (command 19).

## Corrections found while writing the packs (round 3)

Checked against the wooting-rgb-sdk source (MPL-2.0; the research copy under
`D:\LightsmithRE\sdk\wooting` is byte-identical, by git blob hash, to upstream
`31aa94627b814e3e300e26300494dc035a898d07`) and OpenRGB `fbe93df2` while writing
`assets/protocols/wooting/wooting_rgb.toml`. Where this section and the text above disagree,
this section wins.

- The single-key wire bytes `01 D1 DA 1E B G R (row<<5|col)` are the V3 framing only (usage
  page `0xFF55`). V1 and V2 firmware (usage page `0x1337`) send `00 D0 DA 1E B G R <key>`.
- On V3 the two sources disagree: OpenRGB's feature reports keep report id 0 and magic `D0`,
  and its colour frame goes to report id 4 (2046 bytes); the SDK uses report id 1 and magic
  `D1`, and report id 5 with 2047 bytes written (its comment says report 4 is one byte short).
  The pack follows the vendor SDK.
- "60HE family 6×14 (116)": 116 is the SDK constant `WOOTING_TWO_KEY_CODE_LIMIT`, not an LED
  count. The 60HE models have 6 x 14 matrix cells by the SDK's meta, while OpenRGB lays the
  60HE out as 5 x 14 cells in framebuffer rows 1 to 5; the two disagree.
- No full-frame path fits the protocol-pack format: V2/V3 need an RGB565 colour token, V1
  needs a scattered planar memory map, a gamma table and CRC-16/CCITT-FALSE. The pack drives
  the single-colour command (30) per key instead, plus init (33) and reset all (32).
- Later in round 3 the pack format gained RGB565 tokens and zone `wire` tables, so the
  single-report frames now fit: `assets/protocols/wooting/wooting_rgb_frame.toml` sends
  per-key Direct frames for every V3 board (report id 5, 2047 bytes) and the V2 boards whose
  SDK meta says big packets (257 bytes). Models narrower than 21 columns place their
  rows x columns keys at cell `row * 21 + column` of the SDK's 6 x 21 buffer. `wooting_rgb`
  keeps the V2 ARM boards (four 65-byte writes cut at byte, not cell, boundaries) and the V1
  boards (memory map, gamma, CRC-16). The SDK picks small packets on V2 from the report
  descriptor at run time; the pack goes by the product id.
