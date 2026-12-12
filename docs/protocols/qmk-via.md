# QMK / VIA raw HID lighting (`qmk_via` driver)

Protocol notes for the experimental `qmk_via` driver
(`crates/lightsmith-drivers/src/hid/qmk_via/`, openspec change `add-broad-device-support`,
design D5). Written in our own words from the sources below; no code was copied.

## Device identification

| Item | Value |
| --- | --- |
| Devices | Any keyboard running QMK (or a fork) with VIA enabled. Any VID:PID |
| Bus | USB HID |
| Interface | Raw HID top-level collection, usage page `0xFF60`, usage `0x61` |
| Reports | No report ids. 32-byte output and input reports. Through hidapi on Windows the output buffer is 33 bytes: report id `0` followed by the 32 bytes. Input reports usually arrive as 32 bytes; a 33-byte buffer starting with `0` is stripped to 32 |

## Sources

| Source | Licence | Used for |
| --- | --- | --- |
| QMK `quantum/via.h`, `quantum/via.c` at `261e936c14c7b732a2fd6c9bd2a5ac4f405a987f` (master; `via.h` last changed by "VIA v13", `cc291cff7f7e06d192f1f846ab9ad93cdcacc767`) | GPL-2.0-or-later | Command ids, channel ids, value ids, reply behaviour |
| QMK `quantum/via.h` / `via.c` history: `a69ab05dd687cb9aa38e0c125e4f64956c7da6c7` (protocol 11, legacy layout), `bc6f8dc8b0822e5e03893eacffa42a7badb4c2fa` ("VIA V3", protocol 11, channel layout), `7f805cc7799deb0ca75f751cebd32c6640058af9` (protocol 12), `42eff8c3726517304ad479f3e760dc34428b4f9f` (protocol 9) | GPL-2.0-or-later | Which versions use which layout |
| QMK `quantum/rgb_matrix/rgb_matrix.h`, `quantum/rgb_matrix/animations/rgb_matrix_effects.inc`, `quantum/rgblight/rgblight.h` | GPL-2.0-or-later | Effect numbering (solid colour = 1, 0 = off) |

No capture submission: this is a public protocol. Nothing here is confirmed on hardware yet.

## Framing

Every request is one 32-byte report: `[command, data...]`, zero padded. The firmware handles
it and sends the same 32 bytes back, with values filled in for reads. A command or channel it
does not handle comes back with byte 0 replaced by `0xFF` (`id_unhandled`) and the rest
unchanged.

The driver matches a reply by byte 0 (the command, or `0xFF`) and by the request's header
bytes (channel and value id), waits at most 300 ms, and drops any other input report.

## Command ids (`via_command_id`)

| Id | Name | Sent by Lightsmith |
| --- | --- | --- |
| `0x01` | get protocol version (reply bytes 1-2: big-endian version) | yes |
| `0x02` | get keyboard value | no |
| `0x03` | set keyboard value (layout options, device indication) | **never** |
| `0x04` | dynamic keymap get keycode | no |
| `0x05` | dynamic keymap set keycode | **never** |
| `0x06` | dynamic keymap reset | **never** |
| `0x07` | custom set value (protocol 12+) / lighting set value (older) | yes |
| `0x08` | custom get value (protocol 12+) / lighting get value (older) | yes |
| `0x09` | custom save / lighting save: writes lighting to EEPROM | **never** |
| `0x0A` | EEPROM reset | **never** |
| `0x0B` | bootloader jump | **never** |
| `0x0C`-`0x0E` | macro count / buffer size / get buffer | no |
| `0x0F` | macro set buffer | **never** |
| `0x10` | macro reset | **never** |
| `0x11`, `0x12`, `0x14` | layer count, keymap get buffer, get encoder | no |
| `0x13` | dynamic keymap set buffer | **never** |
| `0x15` | dynamic keymap set encoder | **never** |
| `0xFF` | unhandled (reply only) | - |

The driver refuses (internal error, nothing written) to send any command other than `0x01`,
`0x07` and `0x08`. A unit test checks that the op log of open, frames and close only contains
those three.

## Protocol versions and layouts

| Version | Layout |
| --- | --- |
| below 9 | Not supported: published `unsupported` with a hint naming the version |
| 9, 10 | Legacy lighting values (below) |
| 11 | Ambiguous: QMK changed to the channel layout in November 2022 without bumping the version. The driver reads the legacy effect value first; firmware with the channel layout answers it as unhandled (`0x81` is not a channel), and the driver then probes the channels |
| 12, 13 | Channel layout |
| above 13 | Treated as 13 (logged at debug level) |

### Channel layout (protocol 12+)

Request: `[0x07 or 0x08, channel, value id, value bytes...]`.

| Channel | Id | Used |
| --- | --- | --- |
| custom (keyboard specific) | 0 | no |
| backlight | 1 | no (single colour) |
| RGBLIGHT | 2 | yes |
| RGB matrix | 3 | yes (preferred) |
| audio | 4 | no |
| LED matrix | 5 | no (single colour) |

Value ids, the same on channels 2 and 3: brightness `1` (one byte), effect `2` (one byte),
effect speed `3` (not used), colour `4` (two bytes: hue, saturation).

### Legacy layout (protocol 9 to 11)

Request: `[0x07 or 0x08, value id, value bytes...]`. Value ids: brightness `0x80`, effect
`0x81`, effect speed `0x82` (not used), colour `0x83` (hue, saturation). The core firmware
routes them to RGBLIGHT or (when enabled) RGB matrix; the backlight values `0x09`/`0x0A` are
not used.

## Values

- Hue, saturation and brightness are 0..=255. Hue 0..=255 covers 0..360 degrees (QMK green is
  85, blue 170). Brightness is scaled by the firmware to its configured maximum.
- Effect `0` means "off" (reading returns 0 while the lighting is disabled; writing 0 disables
  it). Effect `1` is "solid colour" in both RGB matrix and RGBLIGHT.
- Every set handler in the firmware uses the `*_noeeprom` functions: the change is volatile.

## Sequences the driver uses

Open (reads only):

1. `[0x01]` -> version.
2. Probe (see the version table): legacy `[0x08, 0x81]`, then `[0x08, 3, 2]` (RGB matrix
   effect), then `[0x08, 2, 2]` (RGBLIGHT effect). The first one not answered with `0xFF`
   picks the target. None -> `unsupported` with a hint.
3. Read colour (`[0x08, ch, 4]`) and brightness (`[0x08, ch, 1]`); together with the effect
   from step 2 this is the state restored at close.

Frame (one colour, at most every 50 ms): convert RGB to QMK HSV, then send in this order, each
only when it differs from what the keyboard has, waiting for each echo:

1. effect = 1 (`[0x07, ch, 2, 1]`),
2. colour (`[0x07, ch, 4, hue, sat]`); for greys the old hue is kept, for black hue and
   saturation are kept,
3. brightness (`[0x07, ch, 1, value]`).

Example, RGB matrix, red from effect 5 / hue 10 / sat 200 / brightness 128:
`07 03 02 01`, `07 03 04 00 FF`, `07 03 01 FF` (each zero padded to 32 bytes, preceded by
report id `00`).

Close: colour, brightness, then effect back to what was read at open (only those that
changed).

## Never sent

`0x03`, `0x05`, `0x06`, `0x09` (save), `0x0A` (EEPROM reset), `0x0B` (bootloader jump),
`0x0F`, `0x10`, `0x13`, `0x15`. No keymap, macro, layout or EEPROM state is touched.

## Confidence

| Fact | Confidence | Basis |
| --- | --- | --- |
| Command ids, channel ids, value ids (protocol 12/13) | High | Current `via.h` |
| Echo reply and `0xFF` unhandled marker | High | `raw_hid_receive` in `via.c` |
| Sets are volatile (`*_noeeprom`) | High | `via.c` set handlers |
| Effect 1 = solid colour, 0 = off | High | `rgb_matrix.h` enum, `rgblight.h` mode table, `via.c` |
| Legacy value ids `0x80`-`0x83` for protocol 9 and early 11 | High | `via.h` at the legacy commits |
| Protocol 11 probe order distinguishes the layouts | Medium | Reading of the default handlers; keyboards that override `via_custom_value_command_kb` may answer differently |
| Keyboards with a custom (channel 0) lighting implementation | Not handled | Per-keyboard ids in VIA definitions; out of scope |
| Report id / 33-byte framing through hidapi on Windows | Medium | hidapi behaviour; not checked on hardware |
| Behaviour on real keyboards | Unconfirmed | Needs owner testing |
