# EK (EKWB) protocol notes

EK makes exactly one USB lighting-relevant product: the **EK-Loop Connect** fan/pump/D-RGB
controller hub (VID `0483` = STMicroelectronics STM32, PID `5750`). It is a USB HID device with
two interfaces; interface 0 (usage page `FFA0`, usage `01`) carries 63-byte request/response
packets of three known kinds — RGB control (volatile, one colour + one effect for all six D-RGB
headers), fan PWM read/set (six channels), and sensor read (three temperature probes, flow meter,
coolant level). The lighting path is the best-documented part (OpenRGB driver, independently
confirmed by a MIT-licensed Python implementation): a single fixed-template output report with the
effect id at offset 12, speed at 14 and an RGB triple at 16-18 — ideal for a data-driven protocol
pack, but there is **no per-LED path at all** (the whole controller is one zone, modelled as a
single LED in OpenRGB). Every other RGB product EK sells (D-RGB fans, blocks, the Quantum Flow
Indicator) is plain 5 V analogue ARGB fed from a motherboard header or the Loop Connect; it has no
USB endpoint and no protocol. Recommended priority: implement the Loop Connect as one
fan_hub/led_strip hybrid device with a single lighting zone; per-LED and multi-zone are
impossible on this hardware.

## Sources

Open-source code and protocol documents (read directly or via public raw URLs):

- OpenRGB `Controllers/EKController/`
  (https://gitlab.com/CalcProgrammer1/OpenRGB/-/tree/master/Controllers/EKController; local clone
  `D:\LightsmithRE\_src\OpenRGB` @ `fbe93df`, 2026-12-12). Four files, **all
  `SPDX-License-Identifier: GPL-2.0-or-later`** (checked first 15 lines of each):
  - `EKController.h` — packet offsets, mode/speed enums (`GPL-2.0-or-later`)
  - `EKController.cpp` — 63-byte packet template and `SendUpdate` (`GPL-2.0-or-later`)
  - `EKControllerDetect.cpp` — VID/PID + interface/usage detection (`GPL-2.0-or-later`)
  - `RGBController_EKController.cpp` — mode list, single-LED zone model, `@save :robot:`
    annotation (= OpenRGB's "unknown/untested" marker; same marker is used for devices like the
    Corsair Lighting Node Pro whose save behaviour differs) (`GPL-2.0-or-later`)
  All four are portable under Lightsmith's licensing rule.
- pavelherr/ek-loop-connect — https://github.com/pavelherr/ek-loop-connect — `protocol.md`
  (USB-sniffing-derived protocol notes; fan/sensor request-response tables). **No licence file in
  the repository** (checked via GitHub API `license: null`); used as a source of facts only, no
  code ported.
- NiceAesth/ek-loop-py — https://github.com/NiceAesth/ek-loop-py — **MIT**. Python implementation;
  `ek_loop_py/device/ek.py` (two interfaces, 63-byte buffers, request/response), `ek_loop_py/models/rgb.py`
  (RGB packet builder, speed/mode enums), `ek_loop_py/services/rgb.py`, `fan.py` (per-channel PWM),
  `sensor.py`. Its RGB builder matches the OpenRGB packet byte-for-byte.
- LightSalt collision cross-check: OpenRGB `Controllers/LightSaltController/LightSaltControllerDetect.cpp`
  (`SPDX-License-Identifier: GPL-2.0-or-later`) — an unrelated product line (keyboards/keypads)
  uses the **same VID:PID `0483:5750`**, detected there on interface 1 / usage page `0x0001` /
  usage `0x00`. Detection code must therefore filter on interface + usage page.
- Vendor/web pages (no downloads performed in this session; see Vendor software):
  - https://www.ekwb.com/software-features — official "EK® Loop Connect" software page (EK /
    LM TEK d.o.o.); lists fan/PWM curves, D-RGB control, thermal probes, flow, coolant level,
    manual air bleeding.
  - https://www.ekwb.com/shop/EK-IM/EK-IM-3831109822692.pdf — EK-Loop Connect installation guide
    (headers: F1-F6 PWM fans, L1-L6 D-RGB, T1-T3 temperature, flow meter + coolant level ports,
    USB 2.0 internal header).
  - https://www.techpowerup.com/279162/... and https://www.ekwb.com/news/get-re-connected-with-the-latest-version-of-ek-loop-connect-software —
    EK-Loop Connect Software 1.3.11 changelog (sensor-based PWM source, Smart RGB temperature
    profile, app-side persistence of user values).
  - https://www.caffa.nl/ek-loop-connect — independent user report with two behaviour facts: the
    controller keeps the last-applied PWM and RGB state when the application exits, and lighting
    reportedly survives a reboot (device-side retention, not an explicit save command).
  - https://www.overclockers.com/ek-waterblocks-announces-the-ek-loop-connect / TechPowerUp news —
    hardware capabilities (6×20 W fan headers, 6×8 W D-RGB headers, 170 W total).

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| EK-Loop Connect (fan + pump + D-RGB controller) | fan_hub | 0483:5750 | USB HID, interface 0, usage page `FFA0` usage `01`, 63-byte interrupt OUT reports (report id `0x10`) + IN responses | EK Loop Connect (RGB / fan / sensor) | OpenRGB EKController (GPL-2.0-or-later) + pavelherr protocol.md + ek-loop-py |

No other EK product has USB. The rest of the D-RGB portfolio — EK-Vardar/Quantum fans, CPU/GPU
blocks (Velocity, Vector, Momentum), Quantum Flow Indicator D-RGB (2 LEDs), D-RGB strips, the
EK-Quantum Kinetic/TBE pump D-RGB tops — is 3-pin 5 V addressable analogue lighting wired to a
motherboard ARGB header or to one of the Loop Connect's L1-L6 outputs (product manuals, e.g.
EK-Quantum Flow Indicator D-RGB manual, ekwb.com/shop/EK-IM/EK-IM-3831109827178.pdf). Those rows
belong to the motherboard ARGB notes, not here. Earlier EK "water cooling electronics" (EK-SBAY,
EK-D5 MHz) predate USB lighting and have no documented protocol.

## Protocol families

### 1. EK Loop Connect RGB (the lighting family)

- Transport: USB HID interrupt OUT on **interface 0**; the detector constrains usage page `0xFFA0`,
  usage `0x01` (OpenRGB `REGISTER_HID_DETECTOR_IPU(..., 0, 0xFFA0, 1)`). The device exposes a
  second HID interface (interrupt endpoints `0x02`/`0x82`) whose purpose is undocumented
  (ek-loop-py speculates firmware updates); no protocol for it is public.
- Report: **63 bytes total**, byte 0 = `0x10` (works as the HID report id — hidapi writers such as
  OpenRGB pass a 63-byte buffer whose first byte is `0x10`; raw libusb writers such as ek-loop-py
  write the same 63 bytes to endpoint `0x01`). Reads use interrupt IN on the same interface; every
  write of a fan/sensor request is answered by one 63-byte response.
- HID interface number: 0. Usage page `0xFFA0`, usage `0x01` on that interface.
- Report id `0x10`; total report length 63 bytes.
- Byte order: RGB (red 16, green 17, blue 18).
- Checksum: **none on the RGB packet**. (Fan/sensor packets carry two "checksum-like" bytes whose
  algorithm is unknown; the controller accepts `0xFF` or arbitrary values there — pavelherr.)
- Keep-alive: **none required.** OpenRGB and ek-loop-py write only on change; the device holds the
  last command indefinitely (independent user report: PWM and RGB persist after the app exits, and
  lighting is reported to survive a reboot). No flashing/re-init sequence is needed.

Static colour / whole-device packet (offsets 0-based, 63 bytes):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | report id | `0x10` |
| 0x01 | 11 | fixed header | `12 29 AA 01 10 A2 60 00 10 20 01` |
| 0x0C | 1 | effect id (wire value = logical mode + 1) | `1` static, `2` breathing, `3` fading, `4` marquee, `5` covering marquee, `6` pulse, `7` spectrum wave, `8` alternating, `9` candle |
| 0x0D | 1 | unknown flag | `0x00` in all ek-loop-py packets; OpenRGB's fading template uses `0xFF`. Purpose unknown (possibly "cycle all colours"); controller accepts both |
| 0x0E | 1 | speed, percent-like | `0x00`–`0x64`; the 9 UI steps map to `00 0C 19 25 32 3E 4B 57 64` (0,12,25,37,50,62,75,87,100). Static ignores it (ek-loop-py forces `0x00`) |
| 0x0F | 1 | constant | `0x64` |
| 0x10 | 1 | red | 0-255 |
| 0x11 | 1 | green | 0-255 |
| 0x12 | 1 | blue | 0-255 |
| 0x13..0x2E | 28 | unused | `00` |
| 0x2F | 1 | unknown constant | `0xFF` (set by both implementations; meaning unknown) |
| 0x30 | 1 | unknown constant | `0x00` |
| 0x31..0x3E | 14 | unused | `00` |

- (a) One static colour for the whole device: fill the table above with effect `1`, speed `0x00`
  and the RGB triple at 0x10-0x12; one `hid_write`. That is the entire sequence — there is no
  init handshake, no session, no separate "apply" packet.
- (b) Per-LED direct colours: **impossible** — the protocol carries exactly one RGB triple and the
  six D-RGB headers (L1-L6) all display the same effect; OpenRGB models the device as one zone
  with one LED. Do not attempt an index-based extension; nothing in any source suggests the
  firmware accepts one.
- Effects that take a colour: static, breathing, marquee, pulse, alternating, candle
  (OpenRGB `MODE_FLAG_HAS_PER_LED_COLOR`). Fading, covering marquee and spectrum wave run
  colour-less (they cycle the full hue wheel; OpenRGB sets `MODE_COLORS_NONE` there).
- SAVE TO FLASH: **no save command is documented.** No packet in any source writes persistent
  configuration; the "sets and forgets" retention described by users is the firmware keeping its
  last volatile state. Treat every write as volatile; never probe undocumented byte values on the
  constant positions (this is also a fan/PWM controller — unknown bytes may touch cooling).
- Non-lighting features on the same family (worth exposing later via `get_properties`, not
  lighting): per-channel fan RPM and PWM target, pump header support (any F1-F6 header can be
  typed as a pump in the vendor app), T1-T3 temperatures, flow rate, coolant level.

### 2. EK Loop Connect fan control (non-lighting, same transport)

Same 63-byte request/response pairs on interface 0 (facts from pavelherr `protocol.md`, cross
-checked against ek-loop-py `services/fan.py`; included because the packets share the RGB header
shape `10 12 ..` and Lightsmith will see them on a shared device).

Fan channel constants (bytes 6-7 of the request):

| Channel | Constant |
| --- | --- |
| F1 | `A0 A0` |
| F2 | `A0 C0` |
| F3 | `A0 E0` |
| F4 | `A1 00` |
| F5 | `A1 20` |
| F6 | `A1 E0` |

(F6's constant breaks the arithmetic progression of the others — recorded as documented, flag as
medium confidence.)

Read request: `10 12 08 AA 01 03` at 0-5, channel at 6-7, `00 20` at 8-9, three unknown/checksum
bytes at 10-12 (controller accepts anything; `0x66`/`0x67` observed), `0xED` at 13, rest `00`.
Response: header `10 12 27 AA 01 03 00 20` at 0-7, RPM **u16 big-endian** at 12-13, PWM target
0-100 at 21, `AA BB` at 40-41, checksum-like byte at 42, `0xED` at 43.

Write (PWM) request: `10 12 29 AA 01 10` at 0-5 (same header prefix as the RGB packet), channel at
6-7, `00 10 20` at 8-10, target RPM u16 BE at 15-16 (optional; official software mirrors the last
read value, `0` works), PWM 0-100 at 24, checksum-like bytes at 25 and 45, `0xED` at 46. Response:
`10 12 06` at 0-2, `AA BB 65 ED` at 7-10.

### 3. EK Loop Connect sensor read (non-lighting, same transport)

Same read request as fans with channel constant `A2 20`. Response layout: T1 temperature (°C) at
byte 11, T2 at 15, T3 at 19 (each preceded by the marker `00 01 00`), flow meter **u16
big-endian** at 22-23 (official software multiplies by 0.8 for l/h), coolant level at 27 (`0x64`
= optimal, `0x00` = warning). An unused temperature port reads `0xE7`; signedness of temperatures
is unknown.

## Vendor software

No vendor software was downloaded in this session (per task scope: public documentation only).

Publicly established facts about it, for completeness:

- **EK Loop Connect Software / EK Connect** — Windows desktop application for the Loop Connect,
  download from the official page https://www.ekwb.com/software-features (links "Download
  Software"). Last publicly documented version of the dedicated app is **1.3.11** (2021, changelog
  on ekwb.com/TechPowerUp); EK now markets it as "EK Connect". It is a UAC-elevating desktop app
  (independent user report) that polls the controller (~1 Hz) and re-applies fan curves itself —
  the controller firmware has no on-device automatic control loop.
- Device database: none published; the app is single-device (one USB id).
- Vendor DLLs / SDK: none publicly documented. No vendor SDK DLL with exported lighting functions
  is known; all open-source implementations talk plain HID to the device, confirming no
  authentication or SDK dependency exists.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| VID:PID `0483:5750`, interface 0, usage page `FFA0`/usage `01` for lighting control | high | OpenRGB detector + pavelherr + ek-loop-py all agree |
| RGB packet layout (header, effect id 1-9 at 12, speed at 14, RGB at 16-18, `FF`/`00` at 47/48) | high | OpenRGB and ek-loop-py templates match byte-for-byte, written independently |
| 63-byte report with first byte `0x10` as report id | high | All three sources; consistent with hidapi and raw-libusb writers producing identical wire bytes |
| Effect list and speed step table | high | Same two independent implementations |
| No per-LED path | high | Single RGB triple in the protocol; OpenRGB models 1 LED; no other packet family exists in any source |
| Whole-device retention of last RGB/PWM state; no explicit flash-save command | medium | User report (caffa.nl) + absence of any save packet in sniffed protocol; not tested on hardware |
| `@save` behaviour unknown (OpenRGB `:robot:` marker) | high (as a statement about documentation) | Annotation semantics cross-checked against other OpenRGB drivers |
| Fan/sensor request-response layouts | medium-high | Single sniffing document (pavelherr) but reproduced by a working MIT implementation; checksum bytes not understood |
| F6 channel constant `A1 E0` | medium | Breaks the progression of F1-F5; possible transcription slip in the source document |
| Interface 1 purpose (firmware?) | low | No documentation anywhere; speculation only |
| No other EK USB lighting device exists | high (negative claim) | OpenRGB (fresh clone) contains only EKController; EK's product manuals show every other RGB product is analogue 5 V D-RGB |

Nothing in this file has been tested on hardware by the author.

## Implementation recommendation

- **Generic data-driven HID protocol pack — yes, for lighting.** The RGB packet is one fixed
  63-byte output template with three variable fields (effect id, speed percent, RGB triple) and no
  checksum — exactly the pack shape Lightsmith's template engine handles. Suggested pack: report
  id `0x10`, header constant, mode table (9 effects, wire = index+1), speed scale (9 discrete
  percent steps), colour offsets 16-18 RGB, constants `0xFF` at 47 and `0x00` at 48, no
  keep-alive, no save. Device matching must require usage page `FFA0` usage `01` (not VID:PID
  alone — LightSalt keyboards share `0483:5750`).
- **Real code needed (small)**: the fan/sensor request-response family — channel-constant table,
  write-then-read transactions, u16 BE parsing — if Lightsmith later wants `get_properties` support
  (RPM, PWM, three temperatures, flow, coolant level). This is optional and should be gated behind
  the lighting-only pack first.
- **Do not implement**: any per-LED or per-header addressing (not a protocol capability), and any
  write to undocumented byte positions (checksum-adjacent bytes in fan packets, interface 1) —
  the same firmware controls cooling safety-critical PWM.
- **Do not ship analog D-RGB accessories as Lightsmith devices**; they are covered by motherboard
  ARGB drivers or by the Loop Connect itself.
