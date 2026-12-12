# NZXT protocol notes

NZXT's USB-attached lineup splits into six protocol families. The largest and most valuable is the
"V2 generation" (Smart Device V2, HUE 2, RGB & Fan Controller, 2023 RGB Controller, H1 V2, and the
RGB side of N7 motherboards and Kraken X3/Z3/2023/2024 coolers), which shares one request/reply HID
scheme: 64-byte numbered output reports (`0x10` firmware, `0x20`/`0x22`/`0x28`/`0x2A` lighting,
`0x60`/`0x62` fans) and 64-byte input reports keyed by a two-byte prefix (`0x11 0x01`, `0x21 0x03`,
`0x67 0x02`, ...). The older generation (Smart Device V1, Grid+ V3, Kraken X42/X52/X62/X72, M22)
uses 65-byte writes whose first byte is the report id (`0x01`/`0x02`/`0x03`) plus short fixed-size
status reads. The rest are outliers: HUE+ speaks a 125-byte frame protocol over a USB-serial COM
port, the Lift mouse speaks a `0x43`-prefixed 64-byte HID protocol, and the Kraken 2024 Plus moved
to 512-byte HID reports with a `0x26` command family. All of the core families are fully documented
by liquidctl (GPL-3.0-or-later) and OpenRGB (GPL-2.0-or-later files), so every family below can be
implemented in Lightsmith without hardware access. Recommended priority: V2 generation first, then
Kraken X3/Z3/2023 (same family), then Kraken X2, V1 hardware, Lift, and finally the 512-byte 2024
Plus variant.

## Sources

Open-source code (read from local clones of the upstream repositories):

- liquidctl — https://github.com/liquidctl/liquidctl — local clone `D:\LightsmithRE\_src\liquidctl`, commit `292dc561361cfbc0cdee155c26662131fe160989` (2026-06-16). Licence of the whole project: GPL-3.0-or-later. Files used:
  - `liquidctl/driver/smart_device.py` — Smart Device V1, Grid+ V3, Smart Device V2, HUE 2, HUE 2 Ambient, RGB & Fan Controller, H1 V2, 2023 RGB Controller
  - `liquidctl/driver/kraken2.py` — Kraken X2 (X42/X52/X62/X72) and M22
  - `liquidctl/driver/kraken3.py` — Kraken X3, Z3, 2023, 2023 Elite, 2024 Elite RGB, 2024 Plus
  - `liquidctl/driver/asetek.py` — context for Asetek/USBXpress coolers (not NZXT-branded USB ids here, see Kraken X2 note)
  - `liquidctl/driver/nzxt_epsu.py` — E-series PSUs (mentioned only, out of scope)
  - `liquidctl/util.py` — `Hue2Accessory` accessory-id table
  - `docs/developer/protocol/nzxt_x3-z3-2023.md` — Kraken X3/Z3/2023 protocol notes
- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — local clone `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df29f3362c0b9b787700989ee6106deb1b6` (2026-12-12). Raw file URL pattern: `https://gitlab.com/CalcProgrammer1/OpenRGB/-/raw/master/Controllers/<Folder>/<File>`. Files used, with the `SPDX-License-Identifier` tag read from the first 15 lines of each file:
  - `Controllers/NZXTHue2Controller/NZXTHue2Controller.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/NZXTHue2Controller.h` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/NZXTHue2ControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/NZXTHue2Devices.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/NZXTHue2Devices.h` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/RGBController_NZXTHue2.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue2Controller/RGBController_NZXTHue2.h` — GPL-2.0-or-later
  - `Controllers/NZXTHue1Controller/NZXTHue1Controller.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue1Controller/NZXTHue1Controller.h` — GPL-2.0-or-later
  - `Controllers/NZXTHue1Controller/NZXTHue1ControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue1Controller/RGBController_NZXTHue1.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHue1Controller/RGBController_NZXTHue1.h` — GPL-2.0-or-later
  - `Controllers/NZXTHuePlusController/NZXTHuePlusController.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHuePlusController/NZXTHuePlusController.h` — GPL-2.0-or-later
  - `Controllers/NZXTHuePlusController/NZXTHuePlusControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHuePlusController/RGBController_NZXTHuePlus.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTHuePlusController/RGBController_NZXTHuePlus.h` — GPL-2.0-or-later
  - `Controllers/NZXTKrakenController/NZXTKrakenController.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTKrakenController/NZXTKrakenController.h` — GPL-2.0-or-later
  - `Controllers/NZXTKrakenController/NZXTKrakenControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTKrakenController/RGBController_NZXTKraken.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTKrakenController/RGBController_NZXTKraken.h` — GPL-2.0-or-later
  - `Controllers/NZXTMouseController/NZXTMouseController.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTMouseController/NZXTMouseController.h` — GPL-2.0-or-later
  - `Controllers/NZXTMouseController/NZXTMouseControllerDetect.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTMouseController/RGBController_NZXTMouse.cpp` — GPL-2.0-or-later
  - `Controllers/NZXTMouseController/RGBController_NZXTMouse.h` — GPL-2.0-or-later

  **Licensing summary:** every OpenRGB NZXT file used here is `GPL-2.0-or-later`; none are
  `GPL-2.0-only` or untagged. Lightsmith may therefore port from any of them.

- Other repositories checked, no NZXT content found: libratbag (MIT), HeadsetControl (GPL-3.0), the VIA `keyboards` repo (no NZXT definitions). OpenRazer contains only the Razer-branded Lian Li case, not NZXT.
- Web pages:
  - https://nzxt.com/pages/cam — official CAM product page and download link
  - https://support.nzxt.com/hc/en-us/articles/4414693764891 — NZXT Function keyboard FAQ (states RGB customization is CAM-only)
  - https://www.techdows.com/download-nzxt-cam-for-pc-windows-11-10-mac.html — secondary confirmation of the CAM installer URL/size
  - https://github.com/emirmrkaljevic/usb-rea/blob/main/docs/known-devices.md — cross-check of NZXT USB ids (liquidctl-sourced)

## Device table

All NZXT HID devices use VID `1e71`. VID `7793` (SeaSonic) is used by NZXT E-series power supplies.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| NZXT Smart Device (V1) (H200i/H400i/H500i/H700i) | fan_hub | 1e71:1714 | HID | V1 smart device | liquidctl smart_device.py; OpenRGB NZXTHue1ControllerDetect.cpp |
| NZXT Grid+ V3 | fan_hub | 1e71:1711 | HID | V1 smart device (fans only) | liquidctl smart_device.py |
| NZXT Kraken X42/X52/X62/X72 (X2) | cooler | 1e71:170e | HID | Kraken X2 | liquidctl kraken2.py; OpenRGB NZXTKrakenControllerDetect.cpp |
| NZXT Kraken M22 | cooler | 1e71:1715 | HID | Kraken X2 (lighting only) | liquidctl kraken2.py; OpenRGB NZXTKrakenControllerDetect.cpp |
| NZXT HUE 2 | light | 1e71:2001 | HID | V2 generation (4 RGB ch, 0 fan ch) | liquidctl smart_device.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT HUE 2 Ambient | light | 1e71:2002 | HID | V2 generation (2 RGB ch) | liquidctl smart_device.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT Smart Device V2 | fan_hub | 1e71:2006 | HID | V2 generation (2 RGB + 3 fan ch) | liquidctl smart_device.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT Smart Device V2 (variant) | fan_hub | 1e71:200d | HID | V2 generation | liquidctl smart_device.py |
| NZXT Smart Device V2 (variant) | fan_hub | 1e71:200f | HID | V2 generation | liquidctl smart_device.py |
| NZXT RGB & Fan Controller (2019) | fan_hub | 1e71:2009 | HID | V2 generation | liquidctl smart_device.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT RGB & Fan Controller (variant) | fan_hub | 1e71:200e | HID | V2 generation | liquidctl smart_device.py |
| NZXT RGB & Fan Controller (variant) | fan_hub | 1e71:2010 | HID | V2 generation | liquidctl smart_device.py |
| NZXT RGB & Fan Controller (3+6 channels) | fan_hub | 1e71:2011 | HID | V2 generation (lighting protocol changed, see liquidctl issue #541) | liquidctl smart_device.py; OpenRGB (6-ch device) |
| NZXT RGB & Fan Controller (3+6 channels, variant) | fan_hub | 1e71:2019 | HID | V2 generation (lighting protocol changed) | liquidctl smart_device.py |
| NZXT RGB & Fan Controller (3+6 channels, variant) | fan_hub | 1e71:201f | HID | V2 generation (lighting protocol changed) | liquidctl smart_device.py |
| NZXT RGB & Fan Controller (6 RGB ch) | fan_hub | 1e71:2020 | HID | V2 generation (6 RGB + 3 fan ch) | liquidctl smart_device.py |
| NZXT RGB & Fan Controller 2024 (6 RGB ch) | fan_hub | 1e71:2022 | HID | V2 generation | OpenRGB NZXTHue2Devices.cpp only |
| NZXT N7 B550E motherboard controller ("Hue 2 Motherboard") | motherboard | 1e71:2005 | HID | V2 generation (2 RGB + 3 fan ch) | OpenRGB NZXTHue2Devices.cpp |
| NZXT N7 motherboard controller (variant) | motherboard | 1e71:200b | HID | V2 generation | OpenRGB NZXTHue2Devices.cpp |
| NZXT N7 B650E motherboard controller | motherboard | 1e71:201b | HID | V2 generation (6 RGB + 3 fan ch) | OpenRGB NZXTHue2Devices.cpp |
| NZXT RGB Controller (2023, 3 RGB ch) | light | 1e71:2012 | HID | V2 generation (2023-style effect reports) | liquidctl smart_device.py (Nzxt2023RgbController) |
| NZXT RGB Controller (2023, variant) | light | 1e71:2021 | HID | V2 generation | liquidctl smart_device.py |
| NZXT H1 V2 internal controller | fan_hub | 1e71:2015 | HID | V2 generation (2 fan + pump, no RGB) | liquidctl smart_device.py (H1V2) |
| NZXT Kraken X53/X63/X73 (X3) | cooler | 1e71:2007 | HID + bulk (LCD none on X3) | V2 generation + Kraken X3 cooling | liquidctl kraken3.py |
| NZXT Kraken X53/X63/X73 (X3, variant) | cooler | 1e71:2014 | HID | V2 generation + Kraken X3 cooling | liquidctl kraken3.py |
| NZXT Kraken Z53/Z63/Z73 (Z3) | cooler | 1e71:3008 | HID + bulk EP 0x02 | V2 generation + Kraken Z3 + LCD (320x320) | liquidctl kraken3.py |
| NZXT Kraken 2023 Elite | cooler | 1e71:300c | HID + bulk | Kraken 2023 cooling + LCD 640x640 (liquidctl marks "broken") | liquidctl kraken3.py |
| NZXT Kraken 2023 | cooler | 1e71:300e | HID + bulk | Kraken 2023 cooling + LCD 240x240 | liquidctl kraken3.py |
| NZXT Kraken 2024 Elite RGB | cooler | 1e71:3012 | HID + bulk | Kraken 2023 cooling + LCD 640x640 + 2 ext RGB ch | liquidctl kraken3.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT Kraken 2024 Plus | cooler | 1e71:3014 | HID (512-byte reports) | Kraken 2024 Plus (0x26 family) | liquidctl kraken3.py; OpenRGB NZXTHue2Devices.cpp |
| NZXT Lift mouse | mouse | 1e71:2100 | HID (interface 0, usage page 0xFFCA, usage 1) | Lift mouse | OpenRGB NZXTMouseControllerDetect.cpp/.cpp |
| NZXT E500 power supply | other | 7793:5911 | HID | SeaSonic OEM (liquidctl nzxt_epsu.py) | liquidctl; usb-rea known-devices |
| NZXT E650 power supply | other | 7793:5912 | HID | SeaSonic OEM | liquidctl; usb-rea known-devices |
| NZXT E850 power supply | other | 7793:2500 | HID | SeaSonic OEM | liquidctl; usb-rea known-devices |

NZXT Function keyboards (Function, Function 2, Function Elite), Capsule microphones, Relay /
SwitchMix audio and NZXT monitors are supported only by CAM in this dataset; no open-source
implementation and no confirmed USB ids were found, so they are deliberately left out of the table.

## Protocol families

### 1. V1 smart device (Smart Device V1, Grid+ V3)

- Transport: HID. Output reports are 65 bytes total = 1 report-id byte + 64 data bytes. Input
  reports are 21 bytes (report id 0x01 implied).
- Interface/usage: not recorded in sources (single HID collection; hidapi opens it directly).
- Initialize (after boot/reconnect; enables accessory detection and status reporting):
  - `[0x01, 0x5c]` — detect connected accessories and their type
  - `[0x01, 0x5d]` — start reporting
- Static colour for the whole device (report `0x02`):
  - `[0x02, 0x4b, mode, variant, speed|seq|size] + 57 colour bytes`, padded to 65; then continuation
    report `[0x03] + remaining colour bytes` padded to 65.
  - `mode=0x00`, `variant=0x00`, `size=0x00` for `fixed`; the colour byte is repeated 40 times
    (device-side replication); `speed` is `0x0..0x4` (slowest..fastest).
- Per-LED "super-fixed" colours: same two reports with one "step" whose payload is 40 independent
  LED colours (120 bytes total: 57 bytes in report `0x02`, 63 bytes in report `0x03`).
- Colour byte order: **GRB** (liquidctl converts each RGB triple to `[g, r, b]` before packing).
- Packet layout (report `0x02` colour command, offset within the 65-byte write):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x02` |
| 0x01 | 1 | command | `0x4b` |
| 0x02 | 1 | mode | `0x00`=off/fixed, `0x01` fading, `0x02` spectrum, `0x03` marquee, `0x04` covering marquee, `0x05` alternating, `0x06` pulse, `0x07` breathing, `0x09` candle, `0x0c` wings, `0x0d` super wave |
| 0x03 | 1 | variant / direction (`0x10` = backward) | per mode (marquee LED size 3/4/5/6 = `0x00/0x08/0x10/0x18`) |
| 0x04 | 1 | speed (bits 0-2) + step index << 5 + size (marquee/alternating) | `0x00`-`0x04` |
| 0x05 | 57 | GRB colour data (19 LEDs) | |
- Fan duty (fixed speed): `[0x02, 0x4d, channel(0-2), 0x00, duty_percent]`.
- Status (21-byte reads, after clear-enqueue):
  - byte 1: noise level (dB); bytes 3-4: fan rpm (big-endian); bytes 7+8: fan voltage (V, byte + byte/100);
    bytes 9+10: fan current (A); byte 11: firmware major; byte 14: firmware minor;
    byte 15: bits 4-7 = fan number-1, bits 0-1 = control mode (0 none, 1 DC, 2 PWM); byte 16:
    accessory type >> 3 (`0` = HUE+ strip 10 LEDs, `1` = Aer RGB 8 LEDs); byte 17 (`0x11`): LED accessory count.
- Keep-alive: none required.
- Flash/EEPROM: none of these commands persist anything.

### 2. HUE+ / Smart Device V1 RGB ("0x4b" serial protocol)

The standalone HUE+ presents as a USB-serial device; the Smart Device V1 wraps the same frame
format in HID report `0x02` (family 1 above documents that variant). OpenRGB drives the HUE+ via a
COM port.

- Transport: serial (COM), **256000 baud**, 5 ms gap between frames (HUE+); 125-byte frames.
- LED count query: send `[0x8d, channel(1|2)]` (2 bytes), read 5 bytes; reply byte 3 `0x01` means
  fans (count = byte4 x 8), otherwise strips (count = byte4 x 10).
- Frame layout (125 bytes):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | command | `0x4b` |
| 0x01 | 1 | channel | `0x00` both, `0x01` ch1, `0x02` ch2 |
| 0x02 | 1 | mode | `0x00` fixed, `0x01` fading, `0x02` spectrum, `0x03` marquee, `0x04` covering marquee, `0x05` alternating, `0x06` pulsing, `0x07` breathing, `0x08` alert, `0x09` candlelight, `0x0c` wings, `0x0d` wave, `0x0e` direct/per-LED |
| 0x03 | 1 | options bitfield; bit 4 = direction backward | |
| 0x04 | 1 | colour index << 5 \| speed (0 slowest .. 4 fastest) | |
| 0x05 | 120 | GRB colour data (up to 40 LEDs) | |

- Static colour: mode `0x00`, colour repeated 40x. Per-LED direct: mode `0x0e` with 40 individual
  GRB colours. Colour order: **GRB**.
- Keep-alive: none. Flash/EEPROM: none.

### 3. V2 generation (Smart Device V2, HUE 2/2 Ambient, RGB & Fan Controller, 2023 RGB Controller, H1 V2, N7/Lumi, Kraken X3/Z3 RGB side)

- Transport: HID, 64-byte output reports where byte 0 is the report id (`0x10`, `0x20`, `0x22`,
  `0x28`, `0x2a`, `0x60`, `0x62`); 64-byte input reports. Numbered report ids are in use.
- RGB channels are addressed as a bitmask: channel n = `1 << n` (up to 6 channels).
- Firmware query: output `[0x10, 0x01]` → input report starting `0x11 0x01`, firmware at bytes
  `0x11`-`0x13` (`major.minor.patch`).
- Lighting info / accessory detection: output `[0x20, 0x03]` → input `0x21 0x03`: byte 14 = channel
  count; bytes 15.. = up to **6 accessory ids per channel**, `0x00` terminates the channel.
  Accessory ids (liquidctl `Hue2Accessory` + OpenRGB `NZXTHue2Devices.cpp`):

| ID | Accessory | LEDs |
| --- | --- | --- |
| `0x01` | HUE+ LED strip | 10 |
| `0x02` | Aer RGB 1 fan | 8 |
| `0x04` | HUE 2 LED strip 300 mm | 10 |
| `0x05` | HUE 2 LED strip 250 mm | 8 |
| `0x06` | HUE 2 LED strip 200 mm | 6 |
| `0x07` | HUE 2 Cable Comb | 14 |
| `0x09` | HUE 2 Underglow 300 mm | 15 |
| `0x0a` | HUE 2 Underglow 200 mm | 10 |
| `0x0b` | Aer RGB 2 120 mm | 8 |
| `0x0c` | Aer RGB 2 140 mm | 8 |
| `0x10` | Kraken X3 pump ring | 8 |
| `0x11` | Kraken X3 pump logo | 1 |
| `0x13` | F120 RGB fan | 18 |
| `0x14` | F140 RGB fan | 18 |
| `0x15` | F120 RGB Duo fan | 20 |
| `0x16` | F140 RGB Duo fan | 20 |
| `0x17` | F120 RGB Core fan | 8 |
| `0x18` | F140 RGB Core fan | 8 |
| `0x19` | F120 RGB Core (case version) | 8 |
| `0x1b` | F240 RGB Core (case version) | 16 |
| `0x1c` | F280 RGB Core (case version) | 16 |
| `0x1d` | F360 RGB Core (case version) | 24 |
| `0x1e` | Kraken Elite ring | 24 |
| `0x1f` | F420 RGB fan | 24 |
| `0x2a` | Kraken 2024 Plus fans (3x8) | 24 |

- Static colour for one channel (legacy V2, "fixed" mode): report `0x28`:
  `[0x28, 0x03, channel_bitmask, 0x00, mode=0x00, speed, moving, backward, marquee_size, colour_count] + GRB colours`
  (liquidctl sets byte 3 to `0x00`; OpenRGB sets byte 3 to `0x28` — both are reported to work, treat
  as "any value" with medium confidence).
- Per-LED "super-fixed" (direct) colours, V2/2023-style — three reports per update:

| Report bytes | Meaning |
| --- | --- |
| `[0x22, 0x10, mask, 0x00] + 60 bytes` | first 20 LEDs, **GRB** |
| `[0x22, 0x11, mask, 0x00] + 60 bytes` | next 20 LEDs |
| `[0x22, 0xa0, mask, 0x00, mode, variant, 0x00 ...]` | commit/apply packet (see below) |

  Commit payload observed in the wild (liquidctl, super-fixed): byte 4 = mode `0x01`, byte 5 =
  variant, bytes 10/12/15 = `0x64`/`0x32`/`0x01`; OpenRGB uses byte 4 `0x01`, byte 7 `0x28`,
  byte 10 `0x80`, byte 12 `0x32`, byte 15 `0x01`. The 2023 RGB Controller (1e71:2012/2021) uses
  byte 4 `0x01`, byte 7 `0x08`, byte 10 `0x80`, byte 12 `0x32`, byte 15 `0x01`.
- Animated modes, 2023-style devices (X3/Z3/2023/2024 Elite RGB/2023 RGB Controller): report
  `0x2a 0x04`: `[0x2a, 0x04, mask, mask, mode, speed_lo, speed_hi] + up to 16 GRB colours + footer`
  where footer = `[direction_byte, colour_count, mode_modifier, static_value, mode_size]`;
  `direction_byte` `0x02` = backward (`+0x04` marquee, `+0x01` starry-night/moving-alternating),
  `mode_modifier` `0x08` fading/pulse/breathing, `0x05` tai-chi/water-cooler, `0x04` loading.
- Fan update configuration (fan controllers): `[0x60, 0x02, 0x01, 0xe8, interval, 0x01, 0xe8, interval]`
  then `[0x60, 0x03]` (interval = `1 + round((secs - 0.5) / 0.25)` for 0.5 s).
- Fixed fan duty: `[0x62, 0x01, channel_bitmask, 0x00, duty_f1, duty_f2, duty_f3]` (duty per channel
  in bytes 3+channel; channel passed as bit in byte 2).
- Fan status reply, prefix `0x67 0x02`: bytes 16..18 control mode per fan (`0`=none, `1`=DC,
  `2`=PWM); bytes 24.. fan rpm little-endian (2 bytes per fan, sequential); bytes 40.. duty %;
  byte 56 noise dB.
- H1 V2 (1e71:2015) status reply, prefix `0x75 0x02`: pump rpm bytes 17-18 big-endian, fan control
  modes at bytes 21.., fan rpm at bytes 23-24, 28-29 ... (5-byte stride), duty at bytes 25, 30, ...
- Colour byte order: **GRB** everywhere in this family.
- Keep-alive: none required. CAM keeps the fan-update reports running; lighting persists.
- Flash/EEPROM: no persistence commands known — safe.

### 4. Kraken X2 (X42/X52/X62/X72) and M22

- Transport: HID; writes 65 bytes (report id + 64 data), reads 64 bytes.
- Status read (64 bytes): byte 1 = liquid temperature integer, byte 2 = decimal digit (x0.1 °C);
  bytes 3-4 fan rpm (big-endian); bytes 5-6 pump rpm (big-endian); bytes 11-14 firmware
  (major, minor u16, patch). M22 has no sensor/fan/pump data.
- Lighting — report `0x02 0x4c`:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x02` |
| 0x01 | 1 | command | `0x4c` |
| 0x02 | 1 | channel (bits 0-1: `0` sync, `1` logo, `2` ring) + bit 3 movement + bit 4 direction backward | |
| 0x03 | 1 | mode | `0x00` off/fixed/super-fixed, `0x01` fading, `0x02` spectrum-wave, `0x03` marquee, `0x04` covering marquee, `0x05` alternating, `0x06` breathing, `0x07` pulse, `0x08` tai-chi, `0x09` water-cooler, `0x0a` loading, `0x0c` wings, `0x0d` super-wave |
| 0x04 | 1 | speed (bits 0-2) + LED size << 3 + colour-in-set index << 5 | |
| 0x05 | 3 | logo LED, **RGB** order | |
| 0x08 | 24 | 8 ring LEDs, **GRB** order | |

- Super-fixed: one step with 9 independent colours (logo + 8 ring LEDs).
- Fan/pump duty: `[0x02, 0x4d, base+index, temp, duty]` for curves (fan base `0x80`, pump base
  `0xc0`, temperature `20..60`); instantaneous `[0x02, 0x4d, 0x00|0x40, 0x00, duty]`.
- Keep-alive: none. Flash/EEPROM: none (curves are RAM-only; firmware >= 3 required for profiles).

### 5. Kraken X3 / Z3 / 2023 / 2024 (cooling, status and LCD)

Same V2-generation transport (64-byte numbered HID reports, GRB lighting via `0x22`/`0x2a`; X3 RGB
channels bitmask `0b001` external, `0b010` ring, `0b100` logo, `0b111` sync). Cooling/LCD specifics
from liquidctl `kraken3.py` and its protocol doc:

- Initialize: `[0x70, 0x02, 0x01, 0xb8, interval]` then `[0x70, 0x01]` (starts status reporting,
  ~0.5 s interval); firmware via `0x10 0x01`; lighting info via `0x20 0x03` (Kraken X3: the reply
  reports byte 21 = `0x10` when a ring is present, byte 27 = `0x11` when a logo is present).
- Speed profile (X3/Z3/2023): report `[0x72, channel_id...] + 40 duty bytes` — a flat 40-point curve
  for temperatures 20..60 °C, one duty byte per point (0-100). Channel ids: pump `[0x01,0x00,0x00]`
  (X3/Z3) / `[0x01,0x01,0x00]` (2023); fan `[0x02,0x00,0x00]` (X3/Z3) / `[0x02,0x01,0x01]` (2023).
  Device acknowledges with report prefix `0x73`. A fixed duty is sent as a flat curve.
- Status: X3 pushes `0x75 0x01` replies after init; Z3/2023 request `[0x74, 0x01]` first. Reply
  layout: byte 15 temperature integer, byte 16 decimal; bytes 17-18 pump rpm (little-endian);
  byte 19 pump duty %; bytes 23-24 fan rpm (little-endian); byte 25 fan duty %.
- LCD (Z3/2023/2024): `[0x30, 0x01]` → `0x31 0x01` (byte 24 brightness %, byte 26 orientation index
  0..3); `[0x30, 0x02, 0x01, brightness, 0, 0, 0x01, orientation]` sets both; `[0x38, 0x01, mode,
  bucket]` switches LCD mode (`0x02` liquid temp, `0x04` bucket image/gif, `0x05` fast rendering on
  2023 Elite).
- Image upload: 16 memory buckets (`[0x30, 0x04, bucket]` query, `[0x32, 0x01, bucket, asset, addr_kb
  u16le, size_kb u16le, 0x01]` create, `[0x32, 0x02, bucket]` delete, `[0x36, 0x01/0x02/0x03]`
  start/end/cancel transfer). Payload is written to the **bulk OUT endpoint 0x02** (WinUSB on
  Windows; the devices expose a second, non-HID interface): 16-byte header
  `[0x12, 0xfa, 0x01, 0xe8, 0xab, 0xcd, 0xef, 0x98, 0x76, 0x54, 0x32, 0x10, data_type, ...len u32le]`
  with `data_type` `0x01` GIF, `0x02` static RGBA, `0x06` Q565 (2023 fw >= 2.0.0), `0x08` Q565
  (2023 Elite), followed by the image bytes in chunks. 2023 fw 2.x uses RGB565 (two-byte pixel,
  `(r>>3)<<11 | (g>>2)<<5 | (b>>3)` big-endian split) and re-sends the frame twice.
- Keep-alive: none documented beyond the `0x70` status interval. Flash/EEPROM: LCD buckets persist
  in device storage until deleted (medium confidence) — Lightsmith should treat bucket create/delete
  as "persistent" operations and only touch buckets it created.

### 6. Kraken 2024 Plus (1e71:3014) — 512-byte HID variant

- Transport: HID with **512-byte reports** (byte 0 = report id). Every command expects an
  acknowledgement input report `0xff 0x01` with the echoed command and sub-command at bytes
  `0x0e`/`0x0f`.
- Lighting info still `0x20 0x03` / reply `0x21 0x03` (channel 1 accessory id `0x2a`, 24 LEDs).
- Per-LED direct: `[0x26, 0x14, mask, mask] + up to 40 GRB colours` (120 bytes) in one report.
- Effect buffer: `[0x26, 0x04, mask, 0x00] + up to 40 GRB colours`; then apply
  `[0x26, 0x06, mask, 0x00, animation, speed, 0x00, led_count, direction, 0x00, 0x80, 0x00, 0x32,
  0x00, 0x00, 0x01]` — animation `0x01` fixed, `0x02` marquee (led_count forced to 4, speed
  `0x33`); direction byte `0x01` = reverse. Speed tables for the other modes reuse the `0x2a`
  two-byte speed values.
- Fan duty: same `0x62` report as the V2 family (OpenRGB `SendFan`).
- Keep-alive: none. Flash/EEPROM: none known.

### 7. NZXT Lift mouse (1e71:2100)

- Transport: HID interface 0, **usage page `0xFFCA`, usage `0x01`** (OpenRGB detector). 64-byte
  writes/reads.
- Firmware: `[0x43, 0x81, 0x00, 0x01] + zeros` → reply `0x43 0x86` with version at bytes 3-5.
- Per-LED direct (6 LEDs, **RGB** order):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x43` |
| 0x01 | 1 | command | `0xae` |
| 0x03 | 1 | constant | `0x10` |
| 0x04 | 1 | constant | `0x02` |
| 0x05 | 1 | constant | `0x3f` |
| 0x18 | 1 | LED count | `0x06` |
| 0x19/0x1d/0x21/0x25/0x29/0x2d | 3 each | RGB of LED 1..6 (one padding byte after each LED) | |

  LED order in OpenRGB: index 2, 1, 0, 3, 4, 5 map to offsets 25, 29, 33, 37, 41, 45 (scroll →
  logo → side accents...), i.e. host controls each LED independently.
- No polling-rate/DPI protocol is documented in open source. Keep-alive: none. Flash: none known.

## Vendor software

Downloaded (no installation, no execution — static inspection only):

- **NZXT CAM 4.76.9** — `NZXT CAM Setup 4.76.9.exe`, 133,549,016 bytes, SHA-256
  `24984731180f4ab831dbfe012cffff34acc3689b283b4c513c558e809a3a2b41` (matches the winget manifest),
  downloaded from the official CDN `https://nzxt-app.nzxt.com/NZXT%20CAM%20Setup%204.76.9.exe`.
  Packaging: NSIS-3 Unicode installer → `$PLUGINSDIR/app-64.7z` → Electron app (unpacked with
  7-Zip and `npx @electron/asar`).
- Where the device database lives: **there is no JSON/XML/SQLite device database.** The renderer
  bundles in `resources/app.asar` are UI only. Device support is compiled into the native pieces of
  `resources/app.asar.unpacked/node_modules/@nzxt/cam-core/dist/`:
  - `index.node` (48.6 MB native Node addon, Rust internals — build paths like
    `.../spectrum_data_provider/src/provider.rs` are visible as strings) — contains concatenated
    device-name tables (`GridV3`, `KrakenM22`, `KrakenX`, `LumiH7`, `N7Z370`, `SmartDevice`,
    `Hue2Ambient`, `N7Z390`, `N7Z490`, `N7Z590`, `N7B550`, `VertagearChair`, `SmartDevice2`,
    `SmartDevice3`, `KrakenX3`, `RGBFanController`, `KrakenEliteV2Ring`, `UnibodyRGB240mm/280mm`,
    `KrakenCore`, `N9Z890`, `F120RgbHub`, `F140RgbDuo`, `Function...`, `CapsuleMic`, `Relay`,
    `SwitchMix`, `E500E650E850`, MCU names `SmartDevice2F072x/F103/F401`,
    `SmartDevice3Lpc51xx/Lpc55xx`). USB ids are not stored as ASCII strings.
  - `cam_helper.exe` (4.8 MB) — spawns driver installers for the Asetek (Kraken X2, `SiLib.sys`,
    `SiUSBXp.sys`) and Microchip MCP2200 chipset controllers.
  - `service.exe`, `firmware-update.exe`, `gifsicle.exe` (GIF processing for Kraken LCDs).
- Vendor DLLs that a third-party program could load at run time (all under
  `@nzxt/cam-core/dist/`, redistribution/licence terms not stated in the package):
  - `SiUSBXp64.dll` (Silicon Labs USBXpress, used by Asetek 690LC-era Krakens) and the bundled
    kernel drivers `cam_helper/drivers/asetek/x64/SiUSBXp.sys` / `SiLib.sys` (Silicon Labs licence).
  - `SeaSonicsESeries64.dll` (E-series PSU serial protocol helper).
  - `RvcLib64.dll` + `rvclib-fw-updater.exe` (Relay/Capsule audio firmware).
  - `cpuidsdk64.dll` (CPUID SDK, hardware monitoring) and `CTITSDKDeviceTool.dll`.
- The CAM download button on nzxt.com serves a 1.4 MB web installer (`NZXT-CAM-Setup.exe`) that
  fetches the payload at install time; the versioned URL above is the full offline installer.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| V2 generation report layouts (`0x22`/`0x28`/`0x2a`/`0x60`/`0x62`) | high | Implemented independently by liquidctl (long-standing, hardware-tested) and OpenRGB, in agreement |
| HUE 2 accessory-id table | high | Same ids in liquidctl `Hue2Accessory` and OpenRGB `NZXTHue2Controller.cpp`; several new ids (`0x15`-`0x2a`) only from OpenRGB 2026 sources |
| V1 smart device 65/21-byte protocol | high | liquidctl + OpenRGB + Linux kernel driver (nzxt-grid3/nzxt-smart2) agree |
| Kraken X2 packet layout | high | liquidctl kraken2.py (hardware-tested); OpenRGB agrees |
| Kraken X3/Z3/2023 cooling + LCD protocol | high | liquidctl kraken3.py plus a dedicated upstream protocol document |
| Kraken 2024 Plus 512-byte protocol | medium | Present in liquidctl and OpenRGB but newer; fewer devices in the wild |
| `0x22 0xa0` commit byte choices (byte 7 `0x00` vs `0x28`) | medium | liquidctl and OpenRGB differ; both claim to work — likely a don't-care field |
| Lift mouse LED offsets | high | Single OpenRGB implementation, simple layout |
| N7 "motherboard" devices behave like Smart Device V2 / RGB & Fan Controller | high | OpenRGB treats PIDs `0x2005/0x200b/0x201b` with the same controller; NZXT's internal name is "Lumi" (CAM strings) |
| 2024-era RGB & Fan Controller `0x2011/0x2019/0x201f` have no working open-source lighting | high | liquidctl sets `color_channel_count: 0` with reference to issue #541; OpenRGB still exposes 6 channels for them |
| CAM contains no external device database | high | Direct inspection of the extracted app |
| Function keyboards / Capsule / Relay have no public protocol | high | No entries in libratbag/VIA/openrazer/OpenRGB; NZXT FAQ says CAM is required for RGB |
| Kraken 2023 LCD buckets persist across reboots | medium | Implied by CAM behaviour and bucket architecture; not explicitly tested in sources |
| HUE+ serial baud rate 256000 | medium | Single-source (OpenRGB constant); matches community reports |

Nothing in this file has been tested on hardware by the author.

## Implementation recommendation

- **Generic data-driven HID "protocol pack"** (fixed templates + colour bytes at fixed offsets +
  optional bit flags, no checksums anywhere in the NZXT families):
  - V2 generation static/super-fixed (`0x28`, `0x22 0x10/0x11/0xa0`, `0x2a 0x04`) for Smart Device
    V2, HUE 2/2 Ambient, RGB & Fan Controller (working variants), 2023 RGB Controller, N7
    motherboards, Kraken X3/Z3/2023/2024 Elite RGB lighting.
  - Kraken X2 lighting (`0x02 0x4c`).
  - V1 smart device lighting (`0x02 0x4b` + `0x03` continuation).
  - Lift mouse (`0x43 0xae`) — 6 LEDs at fixed offsets.
  - Kraken 2024 Plus `0x26` family (one 512-byte template with two colour-data regions and an
    apply template).
- **Real code needed** (state machines / multi-report flows / parsing):
  - Accessory detection parsing (`0x21 0x03` replies) and LED-count derivation — shared helper.
  - Fan control and status parsing (`0x60/0x62`, `0x67 0x02`, `0x75 0x02`, Kraken `0x74/0x75`).
  - Kraken X3/Z3/2023 LCD: bucket management + bulk transfer (WinUSB) + image encoding (Q565/RGB565)
    — clearly code, not templates.
  - HUE+ serial (COM port at 256000 baud) — small dedicated driver.
  - E-series PSUs (`7793:*`, SeaSonic protocol) — separate driver, lower priority.

## Corrections found while writing the packs

A second pass over the sources while writing the protocol packs found these errors in the
sections above. Where the two disagree, this section wins.

- Kraken X3 status reports start `0x75 0x02` (liquidctl test data). `0x75 0x01` is the Z3 / 2023 reply.
- The apply packet with bytes 10/12/15 = 0x64/0x32/0x01 is HUE 2 (Smart Device V2) only. liquidctl's Kraken X3 / Z3 apply uses byte 7 = 0x08 and byte 10 = 0x80.
- Kraken X2: the logo is GRB and the ring is RGB, not the other way round.
