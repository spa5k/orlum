# Lenovo Legion / LOQ / IdeaPad Gaming protocol notes

Lenovo gaming laptops use three distinct USB HID keyboard protocols, plus a handful of one-off
controllers — and most of them run on ITE silicon (VID `048d`) with Lenovo-specific firmware:

1. **4-zone keyboards** (Legion 5 / LOQ / IdeaPad Gaming, 2020–2024): a single 33-byte feature report
   `CC 16 …` on usage page `FF89`/usage `CC` carrying effect id, speed, brightness and four zone
   colours. The simplest and highest-value Lenovo target.
2. **Per-key ("Spectrum") keyboards** (Legion Y740/Y750/Y760 series, then Legion 7 Gen 7–Gen 10):
   feature reports of 192 bytes (`0x07`-prefixed, zone ids `0xA0`–`0xA4`) for the older generation and
   960 bytes (TLV-style commands `0xA1`/`0xD0`/`0xC8`/`0xCB`/`0xCE` with profile groups) for Gen 7 and
   newer, including the Legion 5/7 Gen 10 payload-length variant.
3. **Lenovo Legion tower motherboard** (Legion desktops): 64-byte feature reports on `17ef:c955`,
   per-zone mode packets with an explicit **save command `0x5E`** that Lightsmith must never send.
4. **Legion Go handheld controllers** (`17ef:618x`/`0x61Ex`, usage page `FFA0`): 64-byte output reports
   padded with `0xCD` controlling the ring/underglow RGB of the left/right controllers.
5. **Legion peripherals** (K500/K510 keyboards, M300 mouse) on Lenovo VID `17ef`.

There is no keep-alive in any family, colour byte order is RGB everywhere, and none of the protocols
uses a checksum except the Legion M300 mouse. Recommended first target: the 4-zone protocol (one
driver covers every Legion 5/LOQ/IdeaPad Gaming from 2020 to 2024), then the Gen 7/8 per-key direct
mode (Legion 7 / Slim 7 line).

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| OpenRGB `LenovoControllers/Lenovo4ZoneUSBController/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` (SPDX in every file used) |
| OpenRGB `LenovoControllers/LenovoUSBController/*` (Y740–Y760S per-key) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `LenovoControllers/LenovoUSBController_Gen7_8/*` (Gen 7/8/9/10 per-key) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `LenovoControllers/LenovoDevices.h`, `LenovoUSBControllerDetect.cpp`, `LenovoDevices4Zone.h` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `LenovoControllers/LenovoLegionK500Controller/*`, `LenovoLegionK510Controller/*`, `LenovoM300Controller/*` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `LenovoMotherboardController/*` (Legion tower) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| 4JX/L5P-Keyboard-RGB (`driver/src/lib.rs`, 4-zone protocol + 2023/2024 PIDs) | https://github.com/4JX/L5P-Keyboard-RGB | GPL-3.0-or-later |
| aarron-lee/LegionGoRemapper (`py_modules/legion_configurator.py`, `controller_enums.py`) | https://github.com/aarron-lee/LegionGoRemapper | BSD-3-Clause (`legion_hid.py` MIT) |
| Linux kernel `drivers/platform/x86/ideapad-laptop.c` (reference only; not needed for the USB protocols) | https://github.com/torvalds/linux | `GPL-2.0-or-later` |

The Linux `alienware-wmi`/`hp-wmi` equivalents for Lenovo (`ideapad-laptop`, `legion-laptop` out-of-tree)
cover fan/thermal WMI surfaces, not the keyboard RGB above; they were consulted for scoping only.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Legion 5 2020 (4-zone) | laptop | `048d:c955` | USB HID feature | lenovo-4zone | OpenRGB 4-zone detect |
| IdeaPad Gaming 3 15ACH6 (4-zone) | laptop | `048d:c963` | USB HID feature | lenovo-4zone | OpenRGB 4-zone detect |
| Legion 5 2021 (4-zone) | laptop | `048d:c965` | USB HID feature | lenovo-4zone | OpenRGB; L5P |
| Legion 5 2022 Ideapad variant (4-zone) | laptop | `048d:c973` | USB HID feature | lenovo-4zone | OpenRGB; L5P |
| Legion 5 2022 (4-zone) | laptop | `048d:c975` | USB HID feature | lenovo-4zone | OpenRGB; L5P |
| LOQ 2023 (4-zone) | laptop | `048d:c983` | USB HID feature | lenovo-4zone | L5P |
| Legion 5 2023 Ideapad variant (4-zone) | laptop | `048d:c984` | USB HID feature | lenovo-4zone | OpenRGB; L5P |
| Legion Pro 5 2023 (4-zone) | laptop | `048d:c985` | USB HID feature | lenovo-4zone | OpenRGB; L5P |
| LOQ 2024 (4-zone) | laptop | `048d:c993` | USB HID feature | lenovo-4zone | L5P |
| Legion 5 2024 (4-zone) | laptop | `048d:c994` | USB HID feature | lenovo-4zone | L5P |
| Legion Pro 5 2024 (4-zone) | laptop | `048d:c995` | USB HID feature | lenovo-4zone | L5P |
| Legion Y740 15"/17" (per-key) | laptop | `048d:c935` | USB HID feature | lenovo-perkey-legacy | OpenRGB detect |
| Legion 7 Gen 5 / Y750 (per-key) | laptop | `048d:c956` | USB HID feature | lenovo-perkey-legacy | OpenRGB detect |
| Legion 7S Gen 5 / Y750S (per-key) | laptop | `048d:c957` | USB HID feature | lenovo-perkey-legacy | OpenRGB detect |
| Legion 7S Gen 6 / Y760S (per-key) | laptop | `048d:c967` | USB HID feature | lenovo-perkey-legacy | OpenRGB detect |
| Legion 7 Gen 6 / Y760 (per-key) | laptop | `048d:c968` | USB HID feature | lenovo-perkey-legacy | OpenRGB detect |
| Legion 7S Gen 7 / Slim 7 (per-key) | laptop | `048d:c977` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 7 Gen 7 (per-key) | laptop | `048d:c978` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 7S Gen 8 / Slim 7 (per-key) | laptop | `048d:c987` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 7 Gen 8 (per-key) | laptop | `048d:c988` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 7 Gen 9 (per-key) | laptop | `048d:c997` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 7 Gen 9 (Halo variant) | laptop | `048d:c998` | USB HID feature | lenovo-perkey-gen7 | OpenRGB detect |
| Legion 5 Gen 10 (per-key) | laptop | `048d:c195` | USB HID feature | lenovo-perkey-gen10 | OpenRGB detect |
| Legion 7 Gen 10 (per-key) | laptop | `048d:c197` | USB HID feature | lenovo-perkey-gen10 | OpenRGB detect |
| Legion tower motherboard (Legion desktops) | motherboard | `17ef:c955` | USB HID feature | lenovo-motherboard | OpenRGB detect |
| Legion K500 keyboard | keyboard | `17ef:60d5` | USB HID (iface 3) | lenovo-k500 | OpenRGB detect |
| Legion K510 Mini Pro keyboard | keyboard | `17ef:619a` | USB HID (iface 1, `FF1C:0092`) | lenovo-k510 | OpenRGB detect |
| Legion M300 mouse | mouse | `17ef:60e4` | USB HID (`FF01:0001`) | lenovo-m300 | OpenRGB detect |
| Legion Go controllers (2024 firmware) | other | `17ef:6182`/`17ef:6183` | USB HID (`FFA0`) | legion-go | LegionGoRemapper |
| Legion Go controllers (2025 firmware, PID & 0xFFF0 = `0x61E0`) | other | `17ef:61ex` | USB HID (`FFA0`) | legion-go | LegionGoRemapper |

PID `048d:c963` is registered twice by OpenRGB (IdeaPad Gaming 3 and Legion 5 2021 Ideapad) — one
driver entry covers both. Legion-branded **monitors** are not covered by any source used here (no
open-source driver was found for their RGB); nothing is invented for them.

## Protocol families

### Lenovo 4-zone (`FF89:CC`, 33-byte feature report)

- Transport: HID **feature report**, 33 bytes, no report id byte (payload starts at byte 0).
- Colour byte order: RGB. Checksum: none. Keep-alive: none.
- Speed range 1–4, brightness range 1–2, zones: left side (`0x00`), left center (`0x01`), right center
  (`0x02`), right side (`0x03`).

| Offset | Meaning | Values |
| --- | --- | --- |
| 0x00 | Header | `0xCC` |
| 0x01 | Header | `0x16` |
| 0x02 | Effect | `0x01` static, `0x03` breathing, `0x04` rainbow wave (+direction bytes 18/19), `0x06` smooth/spectrum cycle |
| 0x03 | Speed | `1`–`4` |
| 0x04 | Brightness | `1`–`2` |
| 0x05–0x10 | Zone colours | zone0 R,G,B · zone1 R,G,B · zone2 R,G,B · zone3 R,G,B |
| 0x11 | Unused | `0x00` |
| 0x12 | Wave left-to-right flag | `0x01` for LTR wave |
| 0x13 | Wave right-to-left flag | `0x01` for RTL wave |

One static colour for the whole device: effect `0x01`, all four zone colour slots set to the same RGB.
Per-zone "direct" colours: same packet, distinct RGB per slot — this protocol is always a single
all-zones transaction (no per-zone sub-command). OpenRGB marks the device as **not supporting save**
("This device does not support saving or multiple modes"); L5P-Keyboard-RGB likewise uses only this
one volatile report. No flash-save command is known in this family.

### Lenovo per-key, legacy generation (Y740 / Y750 / Y750S / Y760 / Y760S, `FF89:07`)

- Transport: HID **feature reports**, 192 bytes, first byte (report id) `0x07`.
- Colour byte order: RGB. Checksum: none. Keep-alive: none.

| Offset | Meaning | Values |
| --- | --- | --- |
| 0x00 | Report id | `0x07` |
| 0x01 | Instruction | `0xB2` enter software mode (send on connect), `0xB1` release to hardware mode, `0xA0`–`0xA4` zone write |
| 0x02 | LED count (zone writes) | up to `0x2F` (47) per packet |
| 0x03 | Reserved | `0x00` |
| 0x04+ | LED entries, 4 bytes each | LED number byte, R, G, B (up to 47 entries) |

Zone write: byte 1 = `0xA0 + zone_index` (zone 0 = keyboard matrix, zone 1 = logo/power/vents/USB
sub-zones, zone 2 = logo strip, zone 3 = vents, zone 4 = neon underglow), then 4-byte LED entries.
LED numbers are firmware key codes (e.g. Esc `0x6E`, space `0x98`/`0x99`, vent groups `0xE9`–`0xF0`,
neon groups `0xF5`–`0xFE`, logo `0xDD`). Direct colour updates are: enter software mode (`0xB2`),
then one or more zone-write packets, re-sent as needed. OpenRGB exposes **direct only** for these
devices (`@save :x:`, `@effects :x:`); the hardware effect set is driven by the onboard Fn+Space UI and
no save packet is documented.

### Lenovo per-key, Gen 7/8/9/10 ("Spectrum", `FF89:07`, 960-byte feature reports)

- Transport: HID **feature reports**, 960 bytes, report id `0x07`, command block `0xC0 0x03` after the
  command byte (TLV framing).
- Colour byte order: RGB. Checksum: none. Keep-alive: none.
- Gen 10 devices (`048d:c195`, `048d:c197`) drop the `0xC0 0x03` marker on some commands and instead
  carry a little-endian payload length at bytes 2–3.

| Command | Meaning | Layout after `[07][cmd]` |
| --- | --- | --- |
| `0xA1` | **direct per-key colours (volatile)** | `0xC0 0x03` then 5-byte entries: LED id (u16 LE), R, G, B |
| `0xD0` | enter/leave direct mode | `0xC0 0x03 0x01 <profile>` on, `0x02 <profile>` off |
| `0xC8` | switch profile | `0xC0 0x03 <profile>` |
| `0xCA` | get active profile | response byte 4 = profile id |
| `0xCB` | **write effect groups into a profile ("save profile")** | `0xC0 0x03 <profile> 0x01 0x01` then per group: index, TLV attrs (`0x01` mode, `0x02` speed, `0x03` spin, `0x04` direction, `0x05` colour mode, `0x06` unused), colour count + RGB triples, LED count + u16 LE LED ids |
| `0xCC` | read profile groups | same group format in response |
| `0xCE` | set brightness | `0xC0 0x03 <0x00–0x02>` |
| `0xCD` | get brightness | response byte 4 |

Direct "set colours now" sequence: `0xD0` on (profile id from `0xCA`, typically `0x01`), then one
`0xA1` packet per batch of keys (up to ~190 5-byte entries per 960-byte report; OpenRGB splits at
report capacity), optionally `0xD0` off when returning to onboard effects. Gen 10 direct packets use
`[07][A1][len_lo][len_hi]` followed by the same 5-byte entries.

**SAVE semantics:** command `0xC8` (switch profile) and any `0xCB` group write modify the *onboard
stored profiles* that survive reboots — treat both as save-class commands. Lightsmith should use only
`0xD0` + `0xA1` + `0xCE` (brightness), never `0xC8`/`0xCB`/`0xCC`.

### Legion tower motherboard (`17ef:c955`, `FF89:CC`, 64-byte feature reports)

- Transport: HID **feature reports**, 64 bytes, report id `0xCC`.
- Zones: `0x10` front fans 1, `0x11` rear fan, `0x12` top strip, `0x13` CPU fan, `0x14` front fans 2,
  `0x17` logo, `0x18` ambient.

| Offset | Meaning |
| --- | --- |
| 0x00 | Report id `0xCC` |
| 0x01 | Zone id |
| 0x02 | Mode: `0x00` off, `0x01` static, `0x02` sparkle, `0x03` breathing, `0x04` wave, `0x06` specter, `0x09` rainbow wave, `0x0A` random, `0x0B` meteor, `0x0C` rainbow meteor |
| 0x03 | Speed |
| 0x04 | Brightness |
| 0x05–0x07 | R, G, B |

A second packet form sets the same fields at offsets `0x21`–`0x27` behind `[0xCC][0x28][0x06]`
(used as a mirror/commit write by the OpenRGB driver). Global commands: `[0xCC][0x42][0x00][0x00]`
disable sync (send first), `[0xCC][0x2D][0xFF][0xFF]` apply.

**SAVE TO FLASH:** `[0xCC][0x5E][0x00][0x00]` persists the current settings to the motherboard
controller — OpenRGB marks these boards as saving on every mode change for some models
(`@save :warning:` with manual/automatic save flags). Lightsmith must never send `0x5E` and should
treat `0x2D` (apply) as volatile-only.

### Legion Go controllers (`FFA0`, 64-byte output reports)

- Transport: HID **output reports**, 64 bytes, padded to length with `0xCD`.
- Colour byte order: RGB. Checksum: none. Keep-alive: none.
- Devices: PID family matched by `(PID & 0xFFF0)`: `0x6180` (firmware before 2025, e.g. `17ef:6182`
  "Legion Controller for Windows", `17ef:6185` FPS-mode variant) and `0x61E0` (2025+ firmware).
  Usage page `0xFFA0`. Controller ids: left `0x03`, right `0x04`.

| Packet | Layout (bytes, before padding) |
| --- | --- |
| RGB on/off | `05 06 70 01 <controller> <0x01 on / 0x00 off> 01` |
| RGB colour + mode | `05 0C 72 01 <controller> <mode> <R> <G> <B> <brightness> <speed> <profile 0x01> 01` |

Modes: `0x01` solid, `0x02` pulse, `0x03` dynamic (rainbow), `0x04` spiral. Brightness and speed are
`0x00`–`0x64` (percent; higher speed value = slower). The lighting persists in the controller while on
and reverts to the Lenovo defaults on power cycle; no save command is known. Note the packet reports
"Report ID and Length" in byte 1 (`0x06`/`0x0C`), i.e. the first two bytes act as header, and the
0x72-command form is described by the plugin as "set profile" — the profile byte stays `0x01`.

### Legion peripherals (K500 / K510 / M300)

**Legion K500 (`17ef:60d5`, interface 3, 64-byte output reports):** `[0x00][0x01][mode][brightness]
[speed] … palette at 0x11 …` — mode ids `0x01` static, `0x02` spiral, `0x03` laser, `0x04` drifting,
`0x05` fading trace, `0x06` customize, `0x07` breathing, `0x08` breathing rainbow, `0x09` starlight,
`0x0A` starlight dual, `0x0B` surfing; brightness `0x00`–`0x02`, speed `0x00`–`0x03`; a fixed colour
palette occupies offsets `0x11`–`0x30`, custom colours override `0x11` (single), `0x11`+`0x15`+`0x19`
(multi), and a zone-disable bitfield sits at `0x31`. One 64-byte write per mode change; volatile.

**Legion K510 Mini Pro (`17ef:619a`, interface 1, usage `FF1C:0092`, 64-byte output reports):** report
id `0x04`; get-mode query `[04 00 00 05 38 …]` (response mode at `0x09`, brightness `0x0A`, speed
`0x0B`, direction `0x0C`, colour-mode `0x0D`, RGB at `0x0E–0x10`); set-mode write
`[04 00 00 06 38 … <mode>@0x09 <brightness>@0x0A <speed>@0x0B <dir>@0x0C <random flag>@0x0D
<R> <G> <B>@0x0E–0x10]`. Volatile; direction `0x01` reverses animation.

**Legion M300 mouse (`17ef:60e4`, usage `FF01:0001`, 65-byte output reports):** `[0x00][0x25][…]
[0x03=0x01 …]` frame with sub-command at `0x06` (`0x01` rainbow, `0x02` breathing, `0x03` static/off),
mode data from `0x09`, two colours at `0x0C–0x11`, brightness `0x01`–`0x64` at `0x07` for static.
**Checksum:** byte `0x40` = low byte of the sum of bytes `0x00`–(n) (additive 8-bit sum, carried per
packet with n = 0x0A/0x12/0x0C depending on mode). Volatile.

## Vendor software

Nothing was downloaded for this brand. Lenovo's Legion Space / Vantage are Microsoft Store packages
that cannot be fetched without a Store account (per the task rules the download was skipped rather than
mirrored), and every protocol family above is fully documented by the open-source sources listed, so
no vendor database inspection was needed.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| 4-zone packet layout + PID table 2020–2024 | high | Two independent implementations (OpenRGB, L5P-Keyboard-RGB) agree byte-for-byte |
| 4-zone effect ids/speed/brightness ranges | high | Same sources, UI ranges match |
| Legacy per-key zone protocol (`0x07`, 192 B, `0xB1/0xB2`) | high | Shipped OpenRGB driver with full LED tables |
| Gen7/8 TLV command set, direct mode, Gen10 length field | high | Shipped OpenRGB driver (Gen7_8) with explicit Gen10 branch |
| `0xC8`/`0xCB` are save-class commands | medium | Naming + usage in OpenRGB suggest persistence; not explicitly documented |
| Legion tower motherboard protocol + save `0x5E` | high | Explicit `Save()` function in OpenRGB; save-flag warning in RGB controller |
| Legion Go RGB packets | high | Working open-source plugin (BSD/MIT), straightforward packets |
| K500/K510/M300 protocols | medium/high | Shipped OpenRGB drivers; M300 checksum verified in code; K500 palette bitfield partially commented |
| Legion monitor RGB | — | No public source found in the reviewed set; not documented here |

## Implementation recommendation

- **lenovo-4zone** is a perfect protocol-pack fit: one 33-byte template with four RGB slots and a small
  effect/speed/brightness value map. Pin the two header bytes `CC 16`.
- **lenovo-perkey-gen7** direct mode fits a pack with a "batch entries of 5 bytes" rule plus a gate
  packet (`0xD0`); the effect-group writer (`0xCB`) should be omitted entirely from any pack.
- **lenovo-perkey-legacy** needs a small driver: variable-length LED lists per zone with per-model LED
  tables (the tables live in OpenRGB `LenovoDevices.h`, GPL-2.0-or-later, so they can be ported).
- **Legion tower motherboard**: template-expressible (two zone packet forms + apply), with `0x5E`
  forbidden.
- **Legion Go**: template-expressible (two fixed 64-byte packets + 0xCD padding) keyed on the PID
  mask and usage page.
- **K500/K510/M300**: template-expressible; M300 needs an additive checksum step.
- Legion monitor RGB remains unimplemented — revisit when a public source appears.
