# Sony protocol notes

Sony gamepads expose their lighting (the light bar / lightbar strip, the five player indicator LEDs on
DualSense, and the DualSense microphone-mute LED) through ordinary HID **output reports**, both over USB
and over Bluetooth. There are two protocol generations: the DualShock 4 (2013, report ids `0x05` USB /
`0x11` Bluetooth) and the DualSense family (2020, report ids `0x02` USB / `0x31` Bluetooth). Bluetooth
reports are the same payloads with two extra header bytes and a trailing CRC-32 that is computed over the
report bytes prefixed with a fixed seed byte (`0xA2` for output reports). This is one of the cleanest
families to implement: everything is a single volatile output report, there is no keep-alive, and no
save-to-flash command is known — the lightbar colour always reverts to the console default after a
power cycle. Recommended first targets: DualSense (`054C:0CE6`) and DualShock 4 v2 (`054C:09CC`) over
USB; Bluetooth needs only an extra CRC step.

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| OpenRGB `SonyGamepadController/SonyDualSenseController/SonyDualSenseController.cpp/.h` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` (SPDX in file header) |
| OpenRGB `SonyGamepadController/SonyDualSenseController/RGBController_SonyDualSense.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `SonyGamepadController/SonyDS4Controller/SonyDS4Controller.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `SonyGamepadController/SonyDS4Controller/RGBController_SonyDS4.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `SonyGamepadController/SonyGamepadControllerDetect.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| Linux kernel `drivers/hid/hid-playstation.c` (reference) | https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c | `GPL-2.0-or-later` (SPDX line 1) |
| SDL `src/joystick/hidapi/SDL_hidapi_ps5.c` (CRC handling, reference) | https://github.com/libsdl-org/SDL/blob/main/src/joystick/hidapi/SDL_hidapi_ps5.c | zlib |
| SDL `src/joystick/hidapi/SDL_hidapi_ps4.c` (reference) | https://github.com/libsdl-org/SDL/blob/main/src/joystick/hidapi/SDL_hidapi_ps4.c | zlib |

The Linux `hid-playstation.c` driver is upstream Sony code (Copyright Sony Interactive Entertainment) and
is the authoritative reference for the field layout of both output reports; OpenRGB confirms the exact
short-form packets that work on Windows via hidapi. SDL confirms the Bluetooth CRC-32 construction
(including that the HIDP transport header byte `0xA2` participates in the CRC).

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| DualShock 4 (CUH-ZCT1U, v1) | other | `054c:05c4` | USB HID | ds4-output | OpenRGB detect |
| DualShock 4 (CUH-ZCT2U, v2) | other | `054c:09cc` | USB HID | ds4-output | OpenRGB detect |
| DualShock 4 USB wireless adapter (dongle) | other | `054c:0ba0` | USB HID | ds4-output | OpenRGB detect |
| DualShock 4 (any) | other | n/a | Bluetooth HID | ds4-output-bt | kernel hid-playstation.c |
| DualSense (CFI-ZCT1W) | other | `054c:0ce6` | USB HID | dualsense-output | OpenRGB detect |
| DualSense Edge (CFI-ZCT1W) | other | `054c:0df2` | USB HID | dualsense-output | OpenRGB detect |
| DualSense (any) | other | n/a | Bluetooth HID | dualsense-output-bt | kernel hid-playstation.c |

Sony uses USB VID `0x054C` for all of these. Bluetooth HID devices enumerate without USB VID/PID; the
protocol is selected by report id, not by PID. Third-party pads generally clone one of the PIDs above.

## Protocol families

### DualSense output report (USB, report id `0x02`)

- Transport: HID output report (`hid_write`), usage page `0x01`, usage `0x05`. The sources do not
  agree on the USB interface number, so Orlum looks for the interface that declares output report
  `0x02`.
- Report id: `0x02`. Total length 63 bytes in the Linux driver; OpenRGB successfully sends the shorter
  48-byte form (report id + 47-byte common section). Sending the full 63-byte form is safest.
- Colour byte order: RGB.
- Checksum: none over USB.
- Keep-alive: not needed for lighting; the console sends output reports at ~10 ms intervals, but the
  lightbar colour persists without refreshing.

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0x02` |
| 0x01 | 1 | Valid flag 0 (rumble/audio enables) | `0x00`–`0x0F` (bit0 rumble, bit1 haptics select, bit5 speaker, bit6 mic, bit7 audio control) |
| 0x02 | 1 | Valid flag 1 | `0x55` enables mic-mute LED (bit0), lightbar (bit2), player LEDs (bit4); OpenRGB uses `0x55` |
| 0x03 | 2 | Motor right, motor left (rumble, 0–255) | `0x00` to skip rumble |
| 0x05 | 4 | Audio volumes (headphone, speaker, mic, audio control) | `0x00` |
| 0x09 | 1 | Mute-button (mic) LED mode | `0x00` off, `0x01` on, `0x02` pulse |
| 0x27 | 1 | Valid flag 2 (bit1 = lightbar-setup enable) | `0xFF` used by OpenRGB ("must be non-zero for brightness") |
| 0x2A | 1 | Lightbar setup | `0x01` light off, `0x02` light on |
| 0x2B | 1 | Player LED brightness | `0x00`–`0x02` |
| 0x2C | 1 | Player LED mode/flags | `0x20 + N`: bit5 set = five individual LEDs; bits 0–4 = which of the 5 LEDs are lit |
| 0x2D | 3 | Lightbar colour | R, G, B |
| 0x2E.. | 15 | Reserved | `0x00` (to total 63) |

Static whole-device colour, as OpenRGB sends it. Orlum follows the kernel driver instead: one report
with valid flag 2 = `0x02` and lightbar setup `0x02`, then valid flag 1 = `0x04` with the colour, so
rumble, triggers, audio and the mute LED are left alone.


1. Zero-fill the 63-byte report, write report id `0x02`.
2. Valid flag 1 (`0x55`), valid flag 2 (`0xFF`), lightbar setup `0x02`.
3. Player LED mode: `0x20` (all off) or `0x20 | bits` to light player LEDs; player LED brightness 0–2.
4. Write R,G,B at offsets `0x2D..0x2F`.
5. `hid_write` the report.

Per-LED "direct": the lightbar is a single LED; the only per-LED control is the five player indicator
LEDs (on/off via bits 0–4 of offset `0x2C`, one shared brightness at `0x2B`). The mic LED mode lives at
offset `0x09`.

Non-lighting: battery level — USB input report `0x01` (64 bytes), byte `0x35` (53): bits 3–0 battery
capacity, bit 4 charging (per Linux `DS_STATUS0_BATTERY_CAPACITY`/charging bit).

### DualSense output report (Bluetooth, report id `0x31`)

- Transport: HID output report over Bluetooth (L2CAP interrupt channel).
- Report id: `0x31`. Total length 78 bytes.
- Colour byte order: RGB.
- Checksum: CRC-32 (IEEE reflected: poly `0x04C11DB7`, init `0xFFFFFFFF`, reflected in/out, final XOR
  `0xFFFFFFFF`), stored little-endian in the last 4 bytes. The CRC input is the seed byte `0xA2`
  followed by report bytes `0x00`–`0x49` (74 bytes), i.e. 75 bytes total — the seed is the HIDP
  transport header that Bluetooth prepends to the HID payload.
- Keep-alive: not needed for lighting.

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0x31` |
| 0x01 | 1 | Sequence tag | any increasing byte (OpenRGB uses `0x02`) |
| 0x02 | 1 | Valid flag 0 | `0x0F` (OpenRGB) |
| 0x03 | 1 | Valid flag 1 | `0x55` (same bits as USB offset `0x02`) |
| 0x0A | 1 | Mic LED mode | `0x00`/`0x01`/`0x02` |
| 0x28 | 1 | Valid flag 2 | `0xFF` |
| 0x2B | 1 | Lightbar setup | `0x02` (required over BT or the pad shows default blue) |
| 0x2C | 1 | Player LED brightness | `0x00`–`0x02` |
| 0x2D | 1 | Player LED mode/flags | `0x20 + bits` |
| 0x2E | 3 | Lightbar colour | R, G, B |
| 0x30 | 24 | Reserved | `0x00` |
| 0x48 | 4 | CRC-32 of (`0xA2` + bytes `0x00`–`0x49`), little-endian | — |

Sequence for one static colour is the same as USB, plus the CRC step.

### DualShock 4 output report (USB, report id `0x05`)

- Transport: HID output report, usage page `0x01`, usage `0x05`; Orlum looks for the interface that
  declares output report `0x05`.
- Report id: `0x05`. Linux sends 32 bytes; OpenRGB sends the 11-byte short form, which is accepted.
- Colour byte order: RGB.
- Checksum: none over USB. Keep-alive: not needed.

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0x05` |
| 0x01 | 1 | Valid flag 0 | bit0 = motors valid, bit1 = lightbar valid, bit2 = lightbar blink valid (`0x07` typical) |
| 0x02 | 1 | Valid flag 1 (audio) | `0x00` |
| 0x03 | 1 | Reserved | `0x00` |
| 0x04 | 2 | Motor right, motor left | `0x00` |
| 0x06 | 3 | Lightbar colour | R, G, B |
| 0x09 | 2 | Lightbar blink on/off (10 ms units) | `0x00` |
| 0x0B | 21 | Reserved | `0x00` (to total 32) |

One static colour: report `0x05`, valid flag 0 `0x07` (or `0x02` for colour only), R,G,B at
`0x06..0x08`, rest zero, `hid_write`.

### DualShock 4 output report (Bluetooth, report id `0x11`)

- Report id `0x11`, total 78 bytes.
- Layout: `0x00` report id `0x11`; `0x01` hw control flags — bit6 (`0x40`) = CRC32 mode, bit7 (`0x80`)
  = HID output control, OpenRGB uses `0xC0`; `0x02` audio control `0x00`; then the 10-byte common
  section at `0x03..0x0C` (same order as USB: valid flag0, flag1, reserved, motors, R,G,B, blink on/off
  — so colour sits at `0x08..0x0A`); `0x0D..0x49` reserved; `0x4A..0x4D` CRC-32.
- Checksum: CRC-32 identical parameters to DualSense BT (reflected IEEE), input = seed `0xA2` followed
  by report bytes `0x00`–`0x4A` (75 bytes), stored little-endian at `0x4A`.

### Transport detection

To tell USB from Bluetooth at runtime (the BT report id differs), OpenRGB sends feature report `0x02`
and reads five input reports: if an input report with id `0x11` (17) arrives, the pad is on Bluetooth.
The kernel driver switches on the HID bus type instead.

### Saving / flash

No save-to-flash, EEPROM, or firmware-update command is documented in any of the sources. All lighting
changes are volatile and revert when the pad is turned off, re-paired, or connected to a console. The
DualSense "power save control" byte (offset `0x0A` in the common section, valid via flag 1 bit1) is not
a save command; Orlum should leave it `0x00`.

## Vendor software

Nothing was downloaded for this brand. Sony does not distribute a Windows lighting utility for its
gamepads (lighting is configured by games through system APIs); there was no vendor package to inspect.
All facts above come from the open-source sources listed.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| DualSense USB report id/length/offsets | high | Matches OpenRGB driver and Linux kernel struct (both GPL-2.0-or-later, independent) |
| DualSense BT 78-byte layout + CRC-32 seed `0xA2` | high | Kernel struct + SDL CRC code agree |
| DS4 USB 11-byte short report works | high | Shipped in OpenRGB for years |
| DS4 BT layout (`0x11`, `0xC0`, CRC at 74) | high | Kernel struct + OpenRGB agree |
| Player LED mode byte `0x20 + bits` semantics | medium | Derived from OpenRGB; kernel uses a bitmask field of the same offset |
| Battery offsets | high | Directly from Linux kernel field layout |
| No save/flash commands exist | medium | Absence of evidence across three independent open-source drivers |

## Implementation recommendation

A generic data-driven HID protocol pack fits this family almost perfectly: one template per
transport/generation (four templates), with fixed report ids, fixed enable flags, and three colour bytes
at a fixed offset; Bluetooth adds a CRC-32 trailer whose input is the seed byte plus the report body.
The only code beyond a plain template engine is the CRC-32 (standard reflected implementation) and the
USB/Bluetooth detection step. Battery level could later be surfaced by reading the USB input reports.
No vendor SDK is involved on Windows.
