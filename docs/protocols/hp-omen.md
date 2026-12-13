# HP Omen / Victus protocol notes

HP's gaming lighting splits cleanly into two transports, and it is worth being explicit about which
devices use which:

- **USB HID** — only the Omen desktop towers are known to expose a lighting HID device: the Omen 30L
  (and its siblings sharing HID `103c:84fd`) take 58-byte output reports that address seven internal
  zones (logo, front bar, fans, CPU block). No checksum, no keep-alive, no save command documented.
- **WMI/ACPI only** — every HP Omen **laptop** keyboard handled by public sources is driven through
  HP's BIOS-interface WMI class (`root\WMI`, class `hpqBIntM`, method `hpqBIOSInt128`, signed with the
  magic byte string `SECU`). There is **no USB HID lighting interface** on these laptops; the
  four-zone RGB keyboard (Omen 15/16/17 era, and the same WMI surface reported working on Victus
  machines) is set through one read-modify-write call pair plus a mode byte. Per-key laptop keyboards
  and Omen/Victus peripherals (mice, headsets, the Sequencer keyboard) are not documented by any
  public source used here and are left out rather than guessed.

Recommended first target: the Omen 30L desktop (plain fixed-template HID), followed by the four-zone
laptop WMI path (needs Lightsmith's WMI backend and the capability probe first).

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| OpenRGB `HPOmen30LController/HPOmen30LController.cpp/.h` (USB HID desktop) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` (SPDX in every file used) |
| OpenRGB `HPOmen30LController/HPOmen30LControllerDetect.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `HPOmenLaptopController/HPOmenLaptopController_Windows.cpp/.h` (WMI four-zone) | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| OpenRGB `HPOmenLaptopController/HPOmenLaptopWMIDetect_Windows.cpp`, `RGBController_HPOmenLaptopWMI_Windows.cpp` | https://gitlab.com/CalcProgrammer1/OpenRGB | `GPL-2.0-or-later` |
| Linux kernel `drivers/platform/x86/hp/hp-wmi.c` (reference only — contains no keyboard-lighting calls) | https://github.com/torvalds/linux | `GPL-2.0-or-later` (SPDX line 1) |

The mainline kernel `hp-wmi` driver covers hotkeys/thermal/platform profiles only; the keyboard
lighting WMI (`hpqBIntM`) is HP-proprietary and is publicly documented through the OpenRGB
implementation above.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| HP Omen 30L desktop LED controller | other | `103c:84fd` | USB HID | omen30l-hid | OpenRGB detect |
| HP Omen 25L desktop (same board family) | other | `103c:84fd` (reported same HID device) | USB HID | omen30l-hid | OpenRGB detect (registered as "HP Omen 30L") |
| HP Omen 15 / 16 / 17 laptops, four-zone RGB keyboard | keyboard | n/a | WMI/ACPI (`hpqBIntM`) | omen-4zone-wmi | OpenRGB laptop driver |
| HP Victus 15 / 16 (four-zone, reported same WMI surface) | keyboard | n/a | WMI/ACPI (`hpqBIntM`) | omen-4zone-wmi | candidate — same WMI class, not in OpenRGB detector |
| Omen laptop per-key RGB (Transcend era) | keyboard | n/a | unknown (WMI or EC) | — | no public source found |
| Omen Sequencer keyboard / Omen peripherals | keyboard/mouse/headset | unknown | USB HID (undocumented) | — | no public source found |

HP uses USB VID `0x103C` for its HID devices. The laptop keyboards enumerate **no lighting HID
interface at all** — detection is done by probing the WMI class and its capability byte.

## Protocol families

### Omen 30L desktop (`103c:84fd`) — 58-byte HID output reports

- Transport: HID **output reports** (`hid_write`), 58 bytes, report id byte `0x00` (no numbered
  report id). Interface/usage: the standard vendor-defined collection on the lighting interface.
- Colour byte order: RGB (direct mode stores RGBA per zone, alpha = max brightness).
- Checksum: none. Keep-alive: none. No pacing documented.
- Zones (firmware zone ids): `0x01` logo, `0x02` front bar, `0x03` fan ring, `0x04` CPU block,
  `0x05` bottom fan, `0x06` middle fan, `0x07` top fan.

| Offset | Meaning | Values |
| --- | --- | --- |
| 0x00–0x01 | Unknown | `0x00` |
| 0x02 | Version id | `0x12` |
| 0x03 | Lighting mode | `0x00` off, `0x01` static, `0x02` direct, `0x04` breathing, `0x05` cycle, `0x06` blinking (mode ids per driver enum) |
| 0x04 | Total colour count | `0x01` for single-colour modes |
| 0x05 | Current colour index | 1-based, one packet per colour |
| 0x08–0x23 | Zone colour area | direct: 4 bytes per zone (A!,R,G,B — alpha first, then RGB); static: 3 bytes per zone (R,G,B); seven zones starting at zone id − 1 |
| 0x24–0x2F | Reserved colour area | `0x00` (possibly zones 8–10) |
| 0x30 | Brightness | `0x00`–`0x64` |
| 0x31 | Packet type | `0x02` static, `0x04` direct, `0x0A` animated colour cycle |
| 0x32–0x35 | Unknown | `0x00` |
| 0x36 | Target zone | one zone id per packet |
| 0x37 | Power state target | `0x01` powered on, `0x02` suspended |
| 0x38 | Theme id | `0x00` custom colours, `0x01`–`0x05` predefined themes (galaxy/volcano/jungle/ocean/unicorn) |
| 0x39 | Colour-cycle speed | animated modes only |

Direct "set colours now" for one zone: one packet per zone — version `0x12`, mode `0x02` (direct),
type `0x04` at `0x31`, `0x30` = `0x64` alpha byte at `0x08 + (zone−1)·4`, then R,G,B, zone id at
`0x36`, power state `0x01` at `0x37`. Static mode uses 3-byte RGB packing (offset `0x08 +
(zone−1)·3`) and type `0x02`.

**SAVE:** no save/flash command is documented for this device; the driver exposes no save flag.
Non-lighting features: none documented beyond the mode set (the firmware version byte at `0x02` is
the only status byte the driver reads).

### Omen four-zone laptop keyboard — WMI/ACPI only

- Transport: **WMI**, namespace `root\WMI`, class `hpqBIntM`, method `hpqBIOSInt128`, instance
  `ACPI\PNP0C14\0_0`. This is ACPI-WMI only — no HID anywhere.
- Input: an embedded `hpqBDataIn` object with properties `Sign` (byte array `53 45 43 55` = ASCII
  `SECU`), `Command` (i32), `CommandType` (i32), `Size` (i32), `hpqBData` (byte array of `Size`
  bytes). Output: `hpqBDataOut128` object with a `Data` byte array.
- Colour byte order: RGB. Checksum: none beyond the `SECU` signature. Keep-alive: none.

Keyboard-lighting commands (Command `131081` decimal = `0x20009`):

| CommandType | Meaning |
| --- | --- |
| `1` | capability probe: response `Data[0] & 1` — `1` = RGB four-zone keyboard present |
| `2` | read current four-zone colour state (16-byte blob; zones are written back at offsets 25–36 of the response) |
| `3` | write colours: send the blob from step 2 with R,G,B of zone k at offsets `25 + (3−k)·3` (zones are stored in reverse order: offset 25 is zone 4/top … offset 34 is zone 1/bottom) |
| `5` | set mode: 4-byte payload `{228, 0, 0, 0}` = direct/animation off (software colours), `{100, 0, 0, 0}` = keyboard off |

Keyboard-type query: Command `131080` (`0x20008`), CommandType `43` → response byte selects keyboard
generation (driver maps it to "invalid"/four-zone/…).

Sequence for one static colour:

1. Capability probe (CommandType 1) — skip everything if bit 0 clear.
2. Mode byte `{228,0,0,0}` (CommandType 5) to switch the keyboard into software-controlled state.
3. Read state (CommandType 2), patch the four RGB triples at offsets `25/28/31/34`, write back
   (CommandType 3).

The four zones map to the physical keyboard columns (left/center-left/center-right/right). The colour
state written by CommandType 3 is runtime state; HP's OMEN Gaming Hub persists profiles in software
(per registry/files), not on the EC — no EC/flash save command is known. Lightsmith must also not
touch the other `hpqBIntM` commands (fan/thermal/graphics overclocking live on related HP WMI
surfaces); only Commands `131080`/`131081` with the types above are lighting.

**Victus note:** community reports (not an OpenRGB detector) indicate Victus laptops expose the same
`hpqBIntM` four-zone surface. Treat as candidate until someone confirms the capability probe returns
the RGB bit on a Victus machine.

## Vendor software

Nothing was downloaded for this brand. HP's OMEN Gaming Hub is a Microsoft Store-only package (no
direct vendor download), so per the task rules it was skipped; both protocol families above are fully
described by the OpenRGB sources, so nothing was lost. No vendor SDK DLL is known for the Omen
lighting surfaces.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Omen 30L packet layout, zones, mode ids | high | Shipped OpenRGB driver with an annotated byte table |
| Omen 30L is the only USB HID Omen device in public sources | medium | Positive evidence for 30L only; absence elsewhere |
| Four-zone WMI command/type table | high | Shipped OpenRGB WMI implementation (read-modify-write flow explicit) |
| `SECU` signature and class/method names | high | Directly from the driver source |
| Zone order reversal at offsets 25–36 | medium | Encoded in the driver; single-source detail |
| Victus compatibility | low | Community reports only, not verified in any source used |
| Per-key laptop keyboards unsupported by public sources | medium | Absence across OpenRGB/kernel/known projects |
| No save commands in either family | medium | No save path in the drivers; Gaming Hub does profile persistence in software |

## Implementation recommendation

- **Omen 30L desktop** is an ideal protocol-pack device: seven zone templates with fixed offsets and
  one packet per zone; no checksum, no pacing, no save commands. Only the mode/type byte pairs need a
  value map.
- **Four-zone laptop keyboard** needs real code: Lightsmith's WMI backend constructing the
  `hpqBDataIn` objects (embedded instance with `SECU` signature), the three-step probe → read → patch
  → write flow, and the mode bytes. Template packs cannot express WMI; a small dedicated driver is the
  right shape. The capability probe should gate the device entry.
- Everything else Omen (per-key laptops, peripherals, Victus validation) should wait for a documented
  source or a capture submission.
