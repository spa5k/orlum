# Alienware / Dell protocol notes

Alienware/Dell lighting splits into four protocol families: (1) the **AW-ELC USB HID controller** used
by Dell G-series and Alienware laptops/desktops (a zone-based animation-script protocol over 33-byte
feature reports on VID `187C`); (2) the **AW410K/AW510K per-key keyboards** (Chicony-made, VID `04F2`,
65-byte output reports plus two feature-report commands); (3) **Alienware monitors** (three slightly
different 65/192-byte packet formats on VID `187C`, one of which requires a challenge-response login);
and (4) the **AWCC WMI interface** (`A70591CE-…` / `A90597CE-…`) used by Alienware m-series laptops and
the Aurora desktops, where lighting is set through WMI method calls instead of USB. The highest-value
targets for Lightsmith are the AW-ELC feature-report protocol (covers all Dell G-series laptops in one
driver) and the AWCC WMI zone control; the keyboards are good secondary targets and are plain
fixed-template packets.

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| OpenRGB `AlienwareController/AlienwareController.cpp/.h` (AW-ELC USB) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareController/AlienwareControllerDetect.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareController/RGBController_Alienware.cpp` (zone tables) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareKeyboardController/AlienwareAW510KController/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareKeyboardController/AlienwareAW410KController/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareMonitorController/AlienwareMonitorController/*` (AW3225QF) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareMonitorController/AlienwareAW3423DWFController/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `AlienwareMonitorController/AlienwareAW3226QController/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| Linux kernel `drivers/platform/x86/dell/alienware-wmi-wmax.c` (reference, AWCC WMI) | https://github.com/torvalds/linux | `GPL-2.0-or-later` (SPDX line 1) |
| Linux kernel `drivers/platform/x86/dell/alienware-wmi-legacy.c` (reference) | https://github.com/torvalds/linux | `GPL-2.0-or-later` (SPDX line 1) |
| Linux kernel `drivers/platform/x86/dell/alienware-wmi.h` (WMI GUIDs) | https://github.com/torvalds/linux | `GPL-2.0-or-later` (SPDX line 1) |
| T-Troll/alienfx-tools (AWCC/ELC tooling, cross-reference) | https://github.com/T-Troll/alienfx-tools | MIT (per repository `LICENCE.md`) |

All Alienware-related OpenRGB folders carry `SPDX-License-Identifier: GPL-2.0-or-later` (checked in the
first 15 lines of every file used), so ports from them are permitted under the Lightsmith licensing
rule. No file relied on here is `GPL-2.0-only` or untagged.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Dell G5 15 / G5 SE 5505 / G7 LED controller | laptop | `187c:0550` | USB HID feature | aw-elc | OpenRGB detect |
| Dell G-series LED controller (second PID, G15 family) | laptop | `187c:0551` | USB HID feature | aw-elc | OpenRGB detect |
| Alienware 15 R4 (AW-ELC, 12 zones, platform id `0x0104`) | laptop | `187c:055x` | USB HID feature | aw-elc | OpenRGB zone quirks |
| Dell G7 15 7760-class (platform id `0x0A01`, 16 zones) | laptop | `187c:055x` | USB HID feature | aw-elc | OpenRGB zone quirks |
| Dell G15 5511 (platform id `0x0E03`) | laptop | `187c:055x` | USB HID feature | aw-elc | OpenRGB zone quirks |
| Dell G15 5520 (platform id `0x0E07`) | laptop | `187c:055x` | USB HID feature | aw-elc | OpenRGB zone quirks |
| Dell G15 5530 (platform id `0x0E0A`) | laptop | `187c:055x` | USB HID feature | aw-elc | OpenRGB zone quirks |
| Alienware m-series / Aurora (AWCC) | laptop/other | n/a | WMI (`A70591CE-…`) | awcc-wmi | kernel alienware-wmi-wmax.c |
| Alienware legacy laptops (M11x/M14x/M17x era) | laptop | n/a | WMI (`A90597CE-…`) | awcc-legacy | kernel alienware-wmi-legacy.c |
| Alienware AW410K keyboard | keyboard | `04f2:1968` | USB HID (iface 2) | aw-keyboard | OpenRGB detect |
| Alienware AW510K keyboard | keyboard | `04f2:1830` | USB HID (iface 2) | aw-keyboard | OpenRGB detect |
| Alienware AW3225QF monitor | other | `187c:1013` | USB HID (usage `FFDA:00DA`) | aw-monitor-65 | OpenRGB detect |
| Alienware AW3423DWF monitor | other | `187c:100e` | USB HID (usage `FFDA:00DA`) | aw-monitor-192-login | OpenRGB detect |
| Alienware AW3226Q monitor | other | `187c:1020` | USB HID (usage `FFDA:00DA`) | aw-monitor-192 | OpenRGB detect |

The platform ids above are reported by the AW-ELC firmware itself (read via the `0x20` report
command, bytes 4–5 of the response), not USB PIDs — one driver covers every laptop in the table.
Alienware peripherals beyond the AW510K/AW410K (AW610M mouse etc.) are not covered by any source used
here and are left out rather than invented.

## Protocol families

### AW-ELC USB HID zone controller (Dell G-series / Alienware laptops)

- Transport: HID **feature reports**, `hid_send_feature_report` / `hid_get_feature_report`.
- Report id: `0x00` (no numbered report id; hidapi needs the extra leading `0x00` byte).
- Report length: 34 bytes total = 33-byte payload + 1 report-number byte. Responses use the same 34-byte
  frame (`hid_get_feature_report`).
- Colour byte order: RGB (three separate bytes).
- Checksum: none.
- Pacing: ~60 ms between any two feature reports; 1 s pause after animation "finish" commands
  (`0x21/0x0003` or `0x21/0x0002`). Without pacing the controller drops commands.
- Keep-alive: not required.
- The first payload byte (offset 1 in the hidapi buffer, offset 0 of the actual feature report) is
  always `0x03`; the second byte (offset 2) is the command id.

Common header (offsets below are into the 33-byte payload, i.e. hidapi buffer minus 1):

| Offset | Meaning |
| --- | --- |
| 0 | `0x03` constant |
| 1 | Command (`0x20`–`0x28`) |
| 2.. | command arguments |

Commands:

| Command | Meaning |
| --- | --- |
| `0x20` | Read report: sub-command `0x00` firmware version, `0x01` status, `0x02` config (platform id at bytes 4–5, zone count at 6), `0x03` animation count |
| `0x21` | User animation: `0x0001` new, `0x0002` finish **and save**, `0x0003` finish and play, `0x0004` remove, `0x0005` play, `0x0006` default, `0x0007` startup; animation slot `0xFFFF` = unsaved keyboard animation, `0x0061` = default saved slot |
| `0x22` | Power (boot/sleep state) animation settings |
| `0x23` | Select zones: arg `0x01`, then u16 zone count (big-endian) then up to 25 zone ids |
| `0x24` | Add action, up to 3 per packet, 8 bytes each: mode u8, duration u16 BE, tempo u16 BE, R,G,B |
| `0x26` | Dim: percentage byte, u16 BE zone count, zone ids |
| `0x27` | **Set colours now (volatile direct)**: R, G, B at payload offsets 2–4, u16 BE zone count at 5–6, zone ids from offset 7 |
| `0x28` | Reset |
| `0xFF` | Erase flash — **never send this** |

Direct "set colours now" packet for one zone (payload view; prepend `0x00` for hidapi):

```
[03] [27] [R] [G] [B] [00] [01] [zone_id] (pad to 33 bytes)
```

Zone ids are firmware zone numbers (e.g. `0x00` alien head/logo … `0x10`–`0x13` on G15 5520/5530);
multiple zones with the same colour can share one packet (max 25 zone ids per report, excess zones go
into additional reports).

Animated modes are built as a script: `0x21/0x0001` (new animation, slot `0xFFFF`) → per zone
`0x23` select → `0x24` action packets (modes: `0x00` colour, `0x01` pulse, `0x02` morph; duration and
tempo are u16 BE, AWCC uses durations 2000/1500/500 ms and tempos `0x0064`–`0x00FA`) →
`0x21/0x0003` (finish and play). Spectrum/rainbow are composed from 7 consecutive morph actions.

**SAVE to EEPROM:** `0x21/0x0002` (finish-and-save) commits the current script to flash slot `0x0061`;
`0x21/0x0006` marks a slot as default and `0x21/0x0007` as startup animation — all three persist across
reboots. `0xFF` erases flash entirely. Lightsmith must send only `0x27` (direct colour) and
`0x21/0x0001` + `0x23` + `0x24` + `0x21/0x0003` for effects, and never `0x21/0x0002`, `0x21/0x0006`,
`0x21/0x0007` or `0xFF`.

### AWCC WMI (Alienware m-series laptops, Aurora desktops)

- Transport: WMI, namespace `root\WMI`.
- Two control GUIDs (from the Linux driver; the same GUIDs are used on Windows):
  - WMAX/AWCC: `A70591CE-A997-11DA-B012-B622A1EF5492`
  - Legacy: `A90597CE-A997-11DA-B012-B622A1EF5492` (plus power-state GUID
    `A80593CE-A997-11DA-B012-B622A1EF5492`)
- AWCC (WMAX) lighting method id `0x04` (zone control) takes a packed struct:
  `led_mask` (u32 bit per zone), R,G,B bytes, `state` u8 (`0x01` on, `0x02` blink, `0x03` off).
  Method `0x03` (brightness): `led_mask` u32 (`0xFF` = all), `percentage` u32 (0–100).
  The same AWCC device exposes thermal/fan methods (`0x14`, `0x15`, op-code based) that Lightsmith must
  not touch for lighting purposes.
- Legacy interface evaluates method ids `1`–`4` (one per LED zone) with a packed
  `RGB + brightness + state` argument block; `state` values select boot/active/sleep/auto power state.
- SAVE: the AWCC persistence model is managed by Alienware Command Center software (it writes profile
  blobs); the raw WMI lighting methods are volatile. There is no documented lighting save method — but
  Lightsmith should also stay away from the AWCC thermal/fan methods entirely.

### AW410K / AW510K keyboard (Chicony)

- Transport: HID output reports (`hid_write`, 65 bytes, report id `0x00`) plus two short
  **feature reports** used as mode-gate/commit commands. Interface 2, usage page `0xFF00`, usage `0x01`.
- Colour byte order: RGB. Checksum: none. Keep-alive: none. 2–20 ms pacing between writes.
- Per-key LED ids are two-nibble codes `0x01`–`0xB5` (row-major pattern, e.g. Esc `0xB0`, F1 `0x98`,
  `1` = `0xA1`, Q = `0xA2`, A = `0xA3`, Z = `0xA4`, space = `0x85`; media keys live in a separate zone
  `0x02`, logo `0x07`, indicators `0x40`). ~106 addressable keys on the AW510K; the AW410K uses the same
  packet formats.

Mode packet (whole keyboard, output report):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0x00` |
| 0x01 | Command class | `0x05` |
| 0x02 | Command group | `0x01` |
| 0x03 | Mode | `0x00` off, `0x01` direct, `0x02` pulse, `0x03` morph, `0x07` breathing, `0x08` spectrum, `0x0F` single wave, `0x10` rainbow wave, `0x11` scanner, `0x13` static |
| 0x04–0x06 | Colour 1 R,G,B | — |
| 0x07–0x09 | Colour 2 R,G,B (morph) | — |
| 0x0A | Speed | `0x0A` fastest … `0x2D` slowest |
| 0x0B | Constant | `0x0A` |
| 0x0D | Constant | `0x01` |
| 0x0E | Colour mode | `0x01` single, `0x02` two-colour, `0x03` rainbow |
| 0x0F | Direction | `0x01` L→R, `0x02` R→L, `0x03` T→B, `0x04` B→T |

Direct per-key packets ("frames"): before the first frame, send feature report `[00 0E <key-count lo>
00 01]` (65 bytes) to open the edit buffer, then a sequence of 65-byte output reports each carrying
**4 keys**:

| Offset | Meaning |
| --- | --- |
| 0x01 | `0x0E` frame command |
| 0x02 | `0x01` |
| 0x03 | `0x00` |
| 0x04 | Frame sequence number (1, 2, 3 …) |
| 0x05 | Key 1: LED id; 0x06 `0x81`; 0x08 `0xA5`; 0x0A `0x0A`; 0x0B–0x0D R,G,B; 0x12 `0x01` |
| 0x14 | Key 2: same pattern (+0x21 `0x01` terminator) |
| 0x23 | Key 3: same pattern (+0x30 `0x01` terminator) |
| 0x32 | Key 4: same pattern (+0x3F `0x01` terminator) |

A frame's tail keys are zero-padded when fewer than four remain. A single-zone direct colour (whole
keyboard) uses the mode packet with mode `0x01` (direct), R,G,B at `0x04–0x06`. After a mode change the
driver sends the "commit" feature report `[00 05 01 … 0A 10 0A 01 02 01]`. OpenRGB lists save as **not
supported** (`@save :x:`) for both keyboards; no flash-save command is documented. Lightsmith can treat
every packet in this family as volatile.

### Alienware monitors

Three variants share the Dell monitor lighting command `51 87 D0 04` (LED id, R, G, B, `0x64`):

**AW3225QF (`187c:1013`) — 65-byte output reports, usage page `0xFFDA`, usage `0x00DA`:**

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0x00` |
| 0x01–0x02 | Command header | `0x92 0x37` |
| 0x03 | Sub-command | `0x0A` colour, `0x08` init config |
| 0x05–0x08 | Constants | `0x51 0x87 0xD0 0x04` |
| 0x09 | LED id | `0x0B` all, `0x01` logo, `0x02` number, `0x08` power button |
| 0x0A–0x0C | Colour | R, G, B |
| 0x0D | Brightness/level byte | `0x64` |
| 0x0E | Checksum | XOR of bytes `0x05`–`0x0D` seeded with `0x6E` (110) |
| rest | padding | `0xFF` |

Init sequence at connect: `95 00 00 00` packet, then `92 37 08 …` config packet, then `93 37 12` packet
(each padded with `0xFF`, 50 ms apart). Colour changes need ~50 ms spacing.

**AW3226Q (`187c:1020`) — 192-byte output reports, report id `0x00`:** same `51 87 D0 04` colour block
but placed at offset `0x40` behind a `40 C6 … 0A … 6E … 82` header; checksum = XOR of the 9 command
bytes seeded `0x6E`, stored in the byte after the command block. No login required (the login packet is
rejected). Commands need ≥150 ms (OpenRGB uses 200 ms) spacing or the monitor drops them.

**AW3423DWF (`187c:100e`) — 192-byte output reports with challenge-response login:** every colour
write is preceded by a login handshake: send `40 E1 01` (192-byte packet), read a 17-byte response
(input report), derive an 8-byte session key by XOR-mixing a fixed 12-byte OEM key with response bytes
(per OpenRGB `GenerateKey`), then send `40 E1 02` with the key at offset `0x40`. The colour packet is
`40 C6` with the `51 87 D0 04` block at offset `0x40` (LED id `0x01` logo, `0x02` number, `0x08` power
button, `0xFC` all) and a second LED id byte (`0xF6`/`0xF5`/`0xFF`/`0xFC`) after the `0x64` byte. No
save command is known; all three monitor protocols are volatile.

## Vendor software

Nothing was downloaded or inspected for this brand. Alienware Command Center (AWCC) is distributed as
Dell update packages rather than a plain download, and public open-source sources (OpenRGB, Linux
kernel) fully cover every family above, so per the task rules no vendor installer was fetched. AWCC's
on-disk profile database was therefore not mapped; its WMI interface is documented from the kernel
driver instead.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| AW-ELC packet formats, commands, save semantics | high | Shipped OpenRGB driver (GPL-2.0-or-later), fully commented |
| AW-ELC platform-id → zone-count table | high | Explicit quirk tables in OpenRGB |
| AWCC WMI GUIDs and arg layouts | high | Linux kernel Dell driver (vendor-contributed) |
| AWCC legacy interface details | medium | Kernel code path less exercised; old models |
| AW510K/AW410K mode + frame packets | high | Shipped OpenRGB drivers for both keyboards |
| AW510K per-key LED id table | high | Enumerated table in OpenRGB (106 keys) |
| Monitor 65-byte format + XOR checksum | high | Shipped OpenRGB driver, checksum function explicit |
| AW3423DWF login/key-derivation | high | OpenRGB implements it, but the key derivation is unusual — verify on hardware first |
| AW3226Q no-login 192-byte format | medium | Recent OpenRGB addition (Dec 2026), single driver |
| Zone names/counts on unknown platforms | medium | Unknown firmware reports a generic zone count only |

## Implementation recommendation

All four families fit a generic data-driven HID pack with modest extras:

- AW-ELC: one "set colour" template (command `0x27`, RGB + zone-id list), a 60 ms send pacing rule, and
  an "effects" engine built from the animation-script packets. The save/erase opcodes should be encoded
  as forbidden in the pack definition.
- AW510K/AW410K: two templates (mode packet + 4-key frame packets) plus the two feature-report
  gate/commit packets — template-expressible, including the frame counter.
- Monitors: three small templates; the AW3423DWF login handshake needs ~30 lines of real code (XOR key
  derivation), everything else is templates.
- AWCC WMI is not HID and needs a real WMI backend (Lightsmith already plans WMI support for other
  brands), but the lighting calls themselves are two simple packed-method calls.
