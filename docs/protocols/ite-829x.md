# ITE 829x laptop keyboard and lightbar protocol notes

The ITE (Integrated Technology Express) RGB keyboard controllers are the standard backlight chips of
the white-book gaming laptop world: Clevo, TongFang, Uniwill-based barebones sold as XMG, TUXEDO,
Eluktronics, Mechrevo, Avell, Game Garaj and many others. Three chip families show up over USB HID,
all on ITE VID `048d`:

- **ITE 8291** (rev `0x02` and `0x03`): per-key 6×21 matrix driven by short 8-byte feature-report
  commands plus 65-byte data writes. PIDs `0x6004`, `0x6006`, `0x600A`, `0x600B`, `0xCE00`; the board
  revision is distinguished by the USB `bcdDevice` (0x0002 = rev 0.02, 0x0003 = rev 0.03).
- **ITE 829x** (rev 0.03): per-key 6×20 matrix driven by 6-byte feature reports with report id `0xCC`
  (PID `0x8910`). A separate save-to-BIOS command exists — Orlum must never send it.
- **ITE 8297** lightbar / **Clevo lightbar** (`0x8297`, and the Clevo `0x7001` variant based on ITE
  8291 rev 0.03): single-LED strips above the keyboard.

Lenovo also ships ITE silicon in Legion/IdeaPad laptops (PIDs `0xC955`–`0xC995`), but those run
Lenovo-specific protocols documented in [lenovo-legion.md](lenovo-legion.md); they are listed in the
device table below for completeness. The IT82950 motherboard controller (Gigabyte RGB Fusion 2, SMBus)
is a different product line covered in [gigabyte.md](gigabyte.md). Recommended first implementation
targets: ITE 8291 rev 0.03 via the control/row format (one data-driven driver covers dozens of
barebones models), then the 8297/7001 lightbars (trivial templates).

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| OpenRGB `ClevoKeyboardController/*` (ITE 8291 `0x600B` + ITE 829x `0x8910`) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` (SPDX in every file used) |
| OpenRGB `ClevoLightbarController/*` (lightbar `0x7001`, protocol after TUXEDO `ite_8291_lb`) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| TUXEDO `tuxedo-drivers` `src/ite_8291/ite_8291.c` (device table, protocol comment block) | https://github.com/tuxedocomputers/tuxedo-drivers | `GPL-2.0-or-later` (SPDX: `GPL-2.0+`) |
| TUXEDO `tuxedo-drivers` `src/ite_829x/ite_829x.c` | https://github.com/tuxedocomputers/tuxedo-drivers | `GPL-2.0-or-later` (`GPL-2.0+`) |
| TUXEDO `tuxedo-drivers` `src/ite_8297/ite_8297.c` | https://github.com/tuxedocomputers/tuxedo-drivers | `GPL-2.0-or-later` (`GPL-2.0+`) |
| TUXEDO `tuxedo-drivers` `src/uniwill_interfaces.h`, `src/uniwill_leds.h` (EC backlight registers) | https://github.com/tuxedocomputers/tuxedo-drivers | `GPL-2.0-or-later` (`GPL-2.0+`) |
| pobrn/ite8291r3-ctl (ITE 8291 rev 0.03 userspace driver) | https://github.com/pobrn/ite8291r3-ctl | **`GPL-2.0-only`** (SPDX in `ite8291r3.py`) — cite-only, do **not** port |
| rodgomesc/avell-unofficial-control-center (ITE 8291, TongFang barebones) | https://github.com/rodgomesc/avell-unofficial-control-center | MIT |
| 4JX/L5P-Keyboard-RGB (Lenovo OEM ITE 4-zone protocol, cross-reference) | https://github.com/4JX/L5P-Keyboard-RGB | GPL-3.0-or-later |

Licensing note: everything used for the protocol descriptions is `GPL-2.0-or-later` (portable) or MIT,
except `ite8291r3-ctl`, which is `GPL-2.0-only` — its byte values are restated here as facts, but code
must not be ported from it. The `GPL-2.0-only` tag matters because OpenRGB and TUXEDO document the
same wire format with the permissive tag, so nothing of value is lost by not porting it.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ITE Device(8291) rev 0.03 (TongFang/TUXEDO barebones) | keyboard | `048d:6004` | USB HID feature + interrupt out | ite8291 | ite8291r3-ctl compatibility table; TUXEDO id table |
| ITE Device(8291) rev 0.03 | keyboard | `048d:6006` | USB HID feature + interrupt out | ite8291 | ite8291r3-ctl compatibility table |
| ITE Device(8291) (Clevo/TUXEDO Stellaris 16, Game Garaj SLAYER R9T) | keyboard | `048d:600b` | USB HID feature + interrupt out | ite8291 | OpenRGB Clevo detect; TUXEDO id table |
| ITE Device(8291) (TUXEDO Stellaris/STEPOL Gen5-Gen6) | keyboard | `048d:600a` | USB HID feature + interrupt out | ite8291 | TUXEDO id table |
| ITE Device(8291) rev 0.02 & 0.03 (TongFang/MECHREVO/Avell barebones) | keyboard | `048d:ce00` | USB HID feature + interrupt out | ite8291 | TUXEDO id table; avell |
| ITE 829x rev 0.03 per-key keyboard (Clevo/TUXEDO) | keyboard | `048d:8910` | USB HID feature | ite829x | OpenRGB Clevo detect; TUXEDO ite_829x |
| ITE 8297 lightbar (TongFang barebones) | led_strip | `048d:8297` | USB HID feature | ite8297 | TUXEDO ite_8297 |
| Clevo laptop lightbar (ITE 8291 rev 0.03 variant) | led_strip | `048d:7001` | USB HID feature | ite8291-lightbar | OpenRGB Clevo lightbar detect |
| IT82950 onboard controller (Gigabyte boards, see gigabyte.md) | motherboard | `048d:8950` | USB HID / SMBus | it82950 (other note) | OpenRGB RGBFusion2 devices |
| Lenovo Legion 5 2020 (4-zone ITE OEM) | laptop | `048d:c955` | USB HID feature | lenovo-4zone (see lenovo-legion.md) | OpenRGB Lenovo 4-zone detect |
| Lenovo Legion 7 Gen 5 / Y750 | laptop | `048d:c956` | USB HID feature | lenovo-perkey (see lenovo-legion.md) | OpenRGB Lenovo detect |
| Lenovo Legion 7S Gen 5 / Y750S | laptop | `048d:c957` | USB HID feature | lenovo-perkey (see lenovo-legion.md) | OpenRGB Lenovo detect |
| Lenovo IdeaPad Gaming 3 15ACH6 / Legion 5 2021 Ideapad (4-zone) | laptop | `048d:c963` | USB HID feature | lenovo-4zone (see lenovo-legion.md) | OpenRGB Lenovo 4-zone detect |
| Lenovo Legion 5 2021 (4-zone) | laptop | `048d:c965` | USB HID feature | lenovo-4zone (see lenovo-legion.md) | OpenRGB Lenovo 4-zone detect |
| Lenovo Legion 5 2022 (4-zone) | laptop | `048d:c975` | USB HID feature | lenovo-4zone | OpenRGB; L5P-Keyboard-RGB |
| Lenovo LOQ 2023 (4-zone) | laptop | `048d:c983` | USB HID feature | lenovo-4zone | L5P-Keyboard-RGB |
| Lenovo Legion 5 2023 (4-zone) | laptop | `048d:c984` | USB HID feature | lenovo-4zone | OpenRGB; L5P-Keyboard-RGB |
| Lenovo Legion Pro 5 2023 (4-zone) | laptop | `048d:c985` | USB HID feature | lenovo-4zone | OpenRGB; L5P-Keyboard-RGB |
| Lenovo LOQ 2024 (4-zone) | laptop | `048d:c993` | USB HID feature | lenovo-4zone | L5P-Keyboard-RGB |
| Lenovo Legion 5 2024 (4-zone) | laptop | `048d:c994` | USB HID feature | lenovo-4zone | L5P-Keyboard-RGB |
| Lenovo Legion Pro 5 2024 (4-zone) | laptop | `048d:c995` | USB HID feature | lenovo-4zone | L5P-Keyboard-RGB |
| Uniwill/TongFang barebones without USB ITE chip (XMG, TUXEDO Pulse/IBP) | keyboard | n/a | WMI EC RAM | uniwill-ec | TUXEDO uniwill_leds.h |

Brands per PID are approximations: the same barebone board ships under many names (a TongFang `ce00`
board can be an XMG, a TUXEDO, an Eluktronics or a Mechrevo depending on region). The PID plus
`bcdDevice` is what Orlum should key on, never the marketing brand. No ITE-family MSI keyboard
appears in any source used here — MSI laptops in OpenRGB use SteelSeries/other silicon.

## Protocol families

### ITE 8291 (rev 0.02 / 0.03) — control + row-data format

- Transport: two channel types combined.
  - **Control**: HID class **feature report** (SET_REPORT, bmRequestType `0x21`, bRequest `0x09`,
    wValue `0x0300`, wIndex = interface 1), **8 bytes**, no report id.
    Windows shows an unnumbered report with a leading `0x00`, so 9 bytes in all; the packs open an
    interface only when it declares exactly that.
  - **Data**: plain **interrupt OUT writes** of **65 bytes** (64 data bytes + hidapi/report-id leading
    byte `0x00` when using hidapi; ite8291r3-ctl writes 65 raw bytes of which byte 0 is `0x00`).
- Usage page: `0xFF03`, usage `0x01` (OpenRGB detection for PID `0x600B`); interface 1 carries the
  lighting HID collection.
- Colour byte order in row data: **B, G, R per key** (reversed RGB).
- Checksum: none. Keep-alive: none.
- Matrix: 6 rows × 21 columns. Row data layout: bytes 0 and 1 `0x00`, bytes 2–22 blue, 23–43
  green, 44–64 red (one byte per column, 21 columns), counted in the 65-byte write. Row 0 is the
  bottom key row.

Control packet layout (8 bytes):

| Offset | Meaning | Values |
| --- | --- | --- |
| 0 | Command | see below |
| 1 | Control/power code | `0x01` off, `0x02` on/apply |
| 2.. | arguments | depend on command |

Commands:

| Command | Arguments | Meaning |
| --- | --- | --- |
| `0x08` (set effect) | `02, effect, speed, brightness, colour, behaviour, save` | see effect table |
| `0x09` (set brightness) | `02, brightness` | brightness `0x00`–`0x32` |
| `0x14` (palette colour) | `00, idx 1–7, R, G, B` | set one of 7 effect palette colours |
| `0x16` (select row) | `00, row 0–5` | followed by one 65-byte row-data write |
| `0x80` (get firmware) | — | response: high.low.test.customer |
| `0x88` (get effect) | — | response mirrors the `0x08` argument block |

Direct "set colours now" sequence (volatile):

1. `0x08 0x02 0x33 0x00 <brightness> 0x00 0x00 0x00` — enter "user mode" (effect id `0x33`).
2. For each row 0–5: control `0x16 0x00 <row>` then the 65-byte row write with B/G/R planes.

Built-in effects via `0x08` (effect ids): `0x02` breathing, `0x03` wave (byte 6 = direction: `0x01`
right, `0x02` left, `0x03` up, `0x04` down), `0x04` reactive/random colour (byte 6 = key mode), `0x05`
rainbow, `0x06` ripple (byte 6 = key mode), `0x09` marquee, `0x0A` raindrop, `0x0E` aurora, `0x11`
spark/fireworks. Colour byte: `0x01`–`0x07` = palette slots (set via `0x14`), `0x08` = random. Speed
`0x01` (fastest) – `0x0A` (slowest); writing speed `0x0B` freezes most animations (used as a "pause"
by tooling). Brightness `0x00`–`0x32`; avell documents discrete steps `0x08/0x16/0x24/0x32` in its UI.

**SAVE TO FLASH:** byte 7 of the `0x08` control packet is a save flag (`0x01` = persist the effect to
the controller's flash, `0x00` = volatile). Orlum must always send `0x00` here. No other command
in this family writes flash.

Rev differences: the wire format above is identical for rev `0x02` and `0x03` in the sources used;
`bcdDevice` selects quirks only (TUXEDO checks `bcd_device == 0x0002` for per-key colour-order
workarounds on specific SKUs). ite8291r3-ctl deliberately accepts rev `0x03` only. Treat rev `0x02`
colour-plane order as medium confidence and verify per model.

### ITE 829x (rev 0.03) — report id `0xCC` command format

- Transport: HID **feature reports**, 6 bytes total, first byte (report id) `0xCC`.
- Usage page `0xFF89`, usage `0xCC` (OpenRGB detector for `048d:8910`).
- Colour byte order: RGB. Checksum: none. Keep-alive: none.
- Matrix: 6 rows × 20 columns; LED id = `(row & 0x07) << 5 | (col & 0x1F)`.

Packet layout: `[0xCC] [cmd] [d0] [d1] [d2] [d3]`.

| Cmd | Meaning | Arguments |
| --- | --- | --- |
| `0x00` | animation select/control | d0: `0x02` rainbow cycle, `0x04` wave, `0x09` random, `0x0A` scan, `0x0B` snake, `0x0C` clear all LEDs, `0x03` stop animation |
| `0x01` | **set one LED colour now (volatile direct)** | d0 = LED id, d1–d3 = R,G,B |
| `0x09` | brightness + speed | d0 = brightness `0x00`–`0x0A`, d1 = speed `0x00`–`0x0A` |
| `0x15` | wave colour slot | d0 = slot, d1–d3 = R,G,B |
| `0x16` | snake colour slot | d0 = slot, d1–d3 = R,G,B |
| `0x17` | scan colour slot | d0 = slot, d1–d3 = R,G,B |
| `0x18` | random-mode colour | d0 = slot, d1–d3 = R,G,B |
| `0x20` | **SAVE/CLEAR BIOS state** | d0 = `0x01` save, `0x00` clear |

Slot addressing for effect colours: custom-colour slots start at `0xA1` (indices 0–7 for the 8
directions of wave/snake), preset slots start at `0x71`, and the special custom value `0xAA` selects
the user colour for breathing/blink. Direct per-key colour is simply a stream of `0xCC 0x01 <led>
<R> <G> <B>` reports after a `0xCC 0x00 0x09 0x00` (brightness `0x09, 0x00`) — one report per key,
140 keys per full keyboard refresh.

**SAVE TO BIOS/EEPROM:** command `0x20` with `0x01` persists the current keyboard state into the EC/BIOS
(cleared with `0x20 0x00`). Orlum must never send `0x20`. Everything else is volatile.

### ITE 8297 lightbar (`048d:8297`)

Orlum has no pack for it: `048d:8297` is also the lighting controller of Gigabyte boards
([gigabyte.md](gigabyte.md)), and nothing tells the two apart without sending something.

- Transport: HID **feature report**, 64 bytes, no meaningful report id (Linux writes byte 0 = `0xCC` as
  report id).
- Colour: RGB. Checksum: none. Keep-alive: none.

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0xCC` |
| 0x01 | Command | `0xB0` set colour |
| 0x02 | `0x01` | — |
| 0x03 | `0x01` | — |
| 0x04–0x06 | Colour | R, G, B |
| 0x07–0x3F | padding | `0x00` |

One static colour = one 64-byte feature report. No mode, speed, or brightness command is documented in
the TUXEDO driver (it exposes the three colour channels only).

### Clevo lightbar (`048d:7001`, ITE 8291 rev 0.03 variant)

- Transport: HID **feature reports**, 8 bytes. Usage page `0xFF03`, usage `0x02`.
- Colour: RGB. Checksum: none. Keep-alive: none.

| Command packet | Meaning |
| --- | --- |
| `14 00 01 R G B 00 00` | set colour (volatile) |
| `08 22 <mode> <speed> <brightness> 01 00 00` | set mode; speed `0x01` fastest … `0x0A` slowest; brightness 0–100 |
| `12 03 …`, `08 05 …`, `08 01 …`, `1A …01` | off sequence (four packets, per OpenRGB `TurnOff`) |

Mode ids are the TUXEDO lightbar modes (breathing/wave variants); the OpenRGB driver only exercises
colour, brightness and the off sequence. Nothing in this family saves to flash per the sources used.

### Lenovo OEM ITE (pointer)

The `0xC9xx` Lenovo devices use two Lenovo-specific protocols on the same ITE VID: a 33-byte
`0xCC 0x16 …` feature report (4-zone, usage page `FF89` usage `CC`) and a 192-byte feature report with
report id `0x07` (per-key). Full packet layouts and the save-mode caveats are documented in
[lenovo-legion.md](lenovo-legion.md).

### Uniwill / TongFang EC scheme (no ITE USB device)

TongFang/Uniwill barebones without the ITE USB controller drive the backlight through **EC RAM accessed
via WMI** (Uniwill WMI EC interface). Known registers (TUXEDO `uniwill_interfaces.h` / `uniwill_leds.h`,
GPL-2.0-or-later): `0x078C` keyboard status (bit `0x10` = apply/reset sub-command), `0x0767` RGB mode
(bit `0x20` = apply colour, bit `0x80` = rainbow), `0x1801` max brightness, `0x1802`/`0x1803`/`0x1805`/
`0x1808` white/red/green/blue immediate brightness, discrete-mode registers per model family. This is
an EC/firmware surface, not HID; it requires Orlum's WMI backend and per-model caution, and the
"apply" bits are effectively save-like state transitions (they persist until changed again, though not
across firmware resets). Treat as a separate project phase.

## Vendor software

Nothing was downloaded for this brand. The controlling vendors here are OEMs (Clevo/TongFang/Uniwill
and resellers), and their Windows software (Control Center variants) is an MSI/Inno bundle that merely
re-issues the packets above — every relevant byte is already documented by the GPL/MIT sources listed.
Per the task rules (public sources sufficient), no installer was fetched or inspected, so no vendor
device database or SDK DLL is reported for this note.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| ITE 8291 control/row format, effects, save flag | high | Three independent implementations agree (OpenRGB, TUXEDO kernel, ite8291r3-ctl) |
| ITE 8291 row data B/G/R plane order | high | Explicit offsets in ite8291r3-ctl and OpenRGB row code |
| PID table (`6004/6006/600A/600B/CE00`) | high | TUXEDO kernel id table + ite8291r3-ctl compatibility list |
| rev 0.02 vs 0.03 wire compatibility | medium | bcdDevice-based quirks in TUXEDO suggest subtle differences; both revs share the format |
| ITE 829x `0xCC` command set + save command `0x20` | high | OpenRGB Clevo driver and TUXEDO `ite_829x.c` agree |
| ITE 829x slot addressing (`0xA1`/`0x71`/`0xAA`) | medium | Single-source (OpenRGB), recently reworked driver |
| ITE 8297 single-packet colour | high | TUXEDO kernel driver, minimal and explicit |
| Clevo lightbar `0x7001` packets | high | OpenRGB driver states it follows the TUXEDO `ite_8291_lb` protocol |
| Uniwill EC register map | medium | Kernel headers; register semantics partially model-dependent |
| No ITE-family MSI keyboard exists | medium | Absence in all browsed sources, not a proof |

## Implementation recommendation

Almost everything here fits Orlum's data-driven protocol-pack model:

- ITE 8291: two packet templates (8-byte control, 65-byte row data) plus a small "multi-write
  sequence" rule (control `0x16 <row>` then row data ×6) and a column-reorder (RGB→BGR split into three
  planes). The save flag must be pinned to `0x00` in the pack definition.
- ITE 8297 and Clevo lightbar: single fixed templates, trivial.
- ITE 829x: needs slightly more code — per-key LED id arithmetic (`row<<5|col`), the slot semantics for
  effect colours, and a hard block on command `0x20`. A "direct mode" pack entry (brightness `0x09`
  gate + N × `0x01` LED reports) is template-expressible.
- Lenovo OEM ITE and Uniwill EC: real code (Lenovo per-key needs 192-byte reports with grouped key
  lists; Uniwill needs WMI EC access) — see lenovo-legion.md and defer EC to a later phase.
