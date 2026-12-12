# Zotac protocol notes

Research notes for Lightsmith (clean-room, written from open-source drivers only; nothing
has been tested on hardware and no Zotac software was downloaded). Zotac GPU lighting
("Spectra", PCI subsystem vendor `19da`) exists in three controller generations, all driven
over the card's I²C/SMBus with a single flat register address `0xA0` (Turing and V2) or a
16-register staging area `0x20`–`0x2F` plus a commit register (Blackwell/RTX 50). On
Windows the bus is reached through NVAPI (see `docs/protocols/gpu-lighting.md` for the
NVAPI loading model and `docs/protocols/gigabyte.md` §1 for the exact
`NvAPI_I2CWriteEx`/`NvAPI_I2CReadEx` struct; port 1, 7-bit address shifted left by 1).
The V2 protocol is the richest (two independent idle/active configs, up to 5 zones, optional
external LED-strip zone, 14 effect modes, a firmware-version string used as the device
key) and covers the RTX 30 and RTX 40 detection tables; Turing is a tiny 8-byte protocol;
Blackwell is newly reverse-engineered (2026) and only covers three RTX 50 boards. Best
first implementation for Lightsmith: V2 (largest coverage, per-zone modes), then Turing
(trivial), then Blackwell (needs strict write pacing).

## Sources

Every OpenRGB file below was read from a shallow clone of
<https://gitlab.com/CalcProgrammer1/OpenRGB>; each header's `SPDX-License-Identifier` tag
was read (all `GPL-2.0-or-later`, porting allowed; facts only, no code copied).

| Source | Licence / SPDX | Used for |
| --- | --- | --- |
| OpenRGB `Controllers/ZotacTuringGPUController/ZotacTuringGPUController.h` / `.cpp` | GPL-2.0-or-later | Turing register, modes, read-back rule |
| OpenRGB `Controllers/ZotacTuringGPUController/ZotacTuringGPUControllerDetect.cpp` | GPL-2.0-or-later | enable/probe packet, detection table @0x49 |
| OpenRGB `Controllers/ZotacV2GPUController/ZotacV2GPUController.h` / `.cpp` | GPL-2.0-or-later | V2 21-byte packet, GET/version commands |
| OpenRGB `Controllers/ZotacV2GPUController/ZotacV2GPUControllerDetect.cpp` | GPL-2.0-or-later | V2 detection table (RTX 30/40) @0x49 |
| OpenRGB `Controllers/ZotacV2GPUController/RGBController_ZotacV2GPU.cpp` | GPL-2.0-or-later | version-string → zone-count map, duet presets |
| OpenRGB `Controllers/ZotacBlackwellGPUController/ZotacBlackwellGPUController.h` / `.cpp` | GPL-2.0-or-later | Blackwell register map, pacing, commit |
| OpenRGB `Controllers/ZotacBlackwellGPUController/ZotacBlackwellGPUControllerDetect.cpp` | GPL-2.0-or-later | Blackwell probe (read reg `0x10`), detection table @0x4B |
| OpenRGB `pci_ids/pci_ids.h` | GPL-2.0-or-later | NVIDIA device ids, `ZOTAC_SUB_VEN 0x19DA` and subsystem devices |

## Device table

GPU rows use the PCI device id plus the PCI subsystem (`ZOTAC 19da` + subsystem device id)
that the OpenRGB detector matches.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ZOTAC GAMING GeForce RTX 2070 SUPER Twin Fan | gpu | 10de:1e84 (sub 19da:7500) | GPU SMBus @0x49 | Zotac Turing | OpenRGB Turing detect |
| ZOTAC GAMING GeForce RTX 2080 SUPER Twin Fan | gpu | 10de:1e81 (sub 19da:9500) | GPU SMBus @0x49 | Zotac Turing | OpenRGB Turing detect |
| ZOTAC GAMING GeForce RTX 2080 AMP | gpu | 10de:1e87 (sub 19da:3500) | GPU SMBus @0x49 | Zotac Turing | OpenRGB Turing detect |
| ZOTAC GAMING GeForce RTX 2080 Ti AMP | gpu | 10de:1e07 (sub 19da:1503) | GPU SMBus @0x49 | Zotac Turing | OpenRGB Turing detect |
| ZOTAC GAMING GeForce RTX 3070 AMP Holo LHR | gpu | 10de:2488 (sub 19da:8617) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3070 Ti (GA102) | gpu | 10de:2207 (sub 19da:c612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3070 Ti Trinity OC/AMP Holo | gpu | 10de:2482 (sub 19da:1653) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 Trinity OC | gpu | 10de:2206 (sub 19da:1612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 Trinity LHR | gpu | 10de:2216 (sub 19da:1612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 AMP Holo | gpu | 10de:2206 (sub 19da:3612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 AMP Holo LHR | gpu | 10de:2216 (sub 19da:3612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 12GB Trinity OC LHR | gpu | 10de:220a (sub 19da:b612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3080 Ti AMP Holo | gpu | 10de:2208 (sub 19da:2612) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3090 AMP Extreme Holo | gpu | 10de:2204 (sub 19da:1619) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 3090 Trinity | gpu | 10de:2204 (sub 19da:1613) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4070 Ti Trinity OC | gpu | 10de:2782 (sub 19da:1696) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4070 Ti Trinity OC (alt controller) | gpu | 10de:2782 (sub 19da:5696) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4080 AMP Extreme AIRO | gpu | 10de:2704 (sub 19da:1688) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4080 AMP Extreme AIRO (alt) | gpu | 10de:2704 (sub 19da:2688) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4090 Trinity OC | gpu | 10de:2684 (sub 19da:3675) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 4090 AMP Extreme AIRO | gpu | 10de:2684 (sub 19da:4675) | GPU SMBus @0x49 | Zotac V2 | OpenRGB V2 detect |
| ZOTAC GAMING GeForce RTX 5080 AMP Extreme INFINITY | gpu | 10de:2c02 (sub 19da:1762) | GPU SMBus @0x4B | Zotac Blackwell | OpenRGB Blackwell detect |
| ZOTAC GAMING GeForce RTX 5090 SOLID OC | gpu | 10de:2b85 (sub 19da:1761) | GPU SMBus @0x4B | Zotac Blackwell | OpenRGB Blackwell detect |
| ZOTAC GAMING GeForce RTX 5090 D SOLID OC | gpu | 10de:2b87 (sub 19da:2761) | GPU SMBus @0x4B | Zotac Blackwell | OpenRGB Blackwell detect |

## Protocol families

### 1. Zotac Turing (Spectra, RTX 20) — I²C

Transport: GPU SMBus (NVAPI on Windows, port 1), device address `0x49`. Raw I²C block
writes/reads (the register byte is the first byte of the block). No checksum, no
keep-alive.

Presence/enable packet (8 bytes): `A0 F1 01 00 00 00 00 00` enables the RGB controller
(`F1 00` disables). OpenRGB uses the success of this write as the detection probe.

Mode/colour packet (8 bytes written at register `0xA0`):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | register `0xA0` |
| 1 | 1 | zone index? (always `0x00` in OpenRGB) |
| 2 | 1 | mode: `0x00` static, `0x01` strobe, `0x02` wave, `0x03` breathing, `0x04` colour cycle |
| 3 | 1 | red |
| 4 | 1 | green |
| 5 | 1 | blue |
| 6 | 1 | zero |
| 7 | 1 | speed: `0x00` fastest … `0x09` slowest (`0x04` normal) |

After every write, **read the block back** (raw block read) — skipping the read-back hangs
the RGB controller when switching modes (OpenRGB comment). Read-back layout: byte 0 = mode,
1–3 = R, G, B, 5 = speed. Colour order R, G, B.

Static colour: write the 8-byte packet with mode `0x00`, then read back. Per-LED direct:
not supported (single RGB zone per card; RGB order R, G, B).

**Flash-save behaviour:** none known (no register observed); treat all writes as volatile.

### 2. Zotac V2 ("Spectra 2", RTX 30/40) — I²C

Transport: GPU SMBus (NVAPI on Windows, port 1), address `0x49`. Raw I²C block writes/reads
with register `0xA0` as the first byte. No checksum, no keep-alive. The card keeps **two**
independent configurations: "idle" (`0x00`) and "active" (`0x01`, GPU under load).

Version/identity: write `A0 F1 00 00 00 00 00 00`, then raw-block read — returns an ASCII
version string (e.g. `N653E-1013`). The version string is the device key: it selects the
zone count and whether an external LED-strip zone exists (map below). Detection: a raw
block read at `0x49` must succeed and the version must map to ≥ 1 zone.

Zone configuration read ("GET"): write `A0 F0 00 00 00 <idleActive> <zone> 00`, then
raw-block read:

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | on flag |
| 1 | 1 | reset flag (0 in reads) |
| 2–3 | 2 | unknown |
| 4 | 1 | idle/active selector |
| 5 | 1 | zone index |
| 6 | 1 | mode |
| 7–9 | 3 | colour 1 (R, G, B) |
| 10 | 1 | speed |
| 11 | 1 | brightness |
| 12 | 1 | direction (`0` left, `1` right) |
| 13 | 1 | unknown |
| 14 | 1 | sync mode |
| 15 | 1 | circuit (`0x00` on, `0x01` off) |
| 16–18 | 3 | colour 2 (R, G, B; duet modes) |
| 19 | 1 | colour preset index |

Zone configuration write ("SET"), 21 bytes starting with register `0xA0`:

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | register `0xA0` |
| 1 | 1 | on flag (`0x01` = on) |
| 2 | 1 | reset-to-defaults flag (`0x01` only for the reset command) |
| 3–4 | 2 | zero |
| 5 | 1 | idle/active selector (`0x00` idle, `0x01` active) |
| 6 | 1 | zone index |
| 7 | 1 | mode (table below) |
| 8–10 | 3 | colour 1 R, G, B |
| 11 | 1 | speed |
| 12 | 1 | brightness |
| 13 | 1 | direction (`0x00` left, `0x01` right) |
| 14 | 1 | zero |
| 15 | 1 | sync mode: `0x00` individual zones, `0x01` zones synchronized (external separate), `0x02` everything synchronized |
| 16 | 1 | circuit (`0x00` on, `0x01` off) |
| 17–19 | 3 | colour 2 R, G, B |
| 20 | 1 | colour preset index |

Mode values: `0x00` static, `0x01` breath, `0x02` fade (rainbow), `0x03` wink, `0x04` flash
(zones alternate), `0x05` shine (sound), `0x06` random, `0x07` slide, `0x08` rainbow (moving),
`0x09` marquee, `0x0A` drip, `0x0B` dance (sound), `0x17` duet (uses colour 2 and the preset
index), `0x18` path.

Quirks documented by the driver author: `SetMode` only works when the device is in the ON
state (otherwise the write behaves like power-on and is ignored); the sync mode is per
idle/active selector, not per zone — the last written value wins, so write zones in order
without changing it accidentally. Colour order R, G, B.

Version → zone layout map (from `RGBController_ZotacV2GPU.cpp`; `zones` = internal zones,
`strip` = external LED-strip zone exists):

| Version string | Zones | Strip |
| --- | --- | --- |
| `N653E-1013` | 2 | no |
| `N653A-1013` | 1 | no |
| `N612E-1011` | 2 | no |
| `N612A-1012` | 2 | no |
| `N617E-1011` | 3 | no |
| `N618E-1013` | 4 | yes |
| `N618A-1015` | 4 | yes |
| `N696E-1040` | 1 | no |
| `N675E-1019` | 1 | yes |
| `N675E-1062` | 1 | yes |
| `N675A-1019` | 5 | yes |
| `N675A-1062` | 5 | yes |

Cards with a detector entry but no map entry are reported by OpenRGB as "RGB controller
not registered"; new version strings must be added to the map (data, not code).

Static colour for the whole device: turn on (`SendCommand(on=true, reset=false, zone=0,
idleActive=0, syncMode=0)`), then write the SET packet for every zone with mode `0x00` and
the same colour (OpenRGB also mirrors it into the idle config). Per-LED "direct" is only
possible per zone (each zone takes one colour); the external strip zone is one more
single-colour zone. No known flash-save command; assume volatile.

### 3. Zotac Blackwell (RTX 50) — I²C

Transport: GPU SMBus (NVAPI on Windows, port 1), address `0x4B`. Presence probe: read byte
at register `0x10` (success = present). Unlike Turing/V2, parameters are **staged** in
registers `0x20`–`0x2F` and applied by a commit register. There are no block writes: all 16
registers are written individually (`write byte data`) with **3 ms of delay between each
transaction**; partial writes are not supported (all 16 must be written). No checksum, no
keep-alive.

| Register | Length | Meaning |
| --- | --- | --- |
| `0x11` | 1 | reload register (usage not fully characterized) |
| `0x17` | 1 | commit: write `0x01` to apply staged changes; wait ≥ 10 ms afterwards |
| `0x20` | 1 | fixed `0x00` |
| `0x21` | 1 | zone index |
| `0x22` | 1 | mode (below) |
| `0x23`/`0x24`/`0x25` | 1 | colour 1 R, G, B |
| `0x26`/`0x27`/`0x28` | 1 | colour 2 R, G, B |
| `0x29` | 1 | brightness 0–100 |
| `0x2A` | 1 | speed 0–100 |
| `0x2B` | 1 | direction `0x00` left / `0x01` right |
| `0x2C`–`0x2F` | 1 | reserved, write `0x00` |
| `0xF0` | 32 (block read) | firmware/board version, ASCII (e.g. `N762E…`); a register-less read returns a status byte instead — the register must be selected |

Mode values (from FireStorm V5.0.0.012E reverse engineering): `0x01` static, `0x02` breathe,
`0x03` fade, `0x04` wink, `0x08` glide, `0x09` prism, `0x0A` bokeh, `0x0B` beacon,
`0x18` tandem, `0x19` tidal, `0x20` astra, `0x21` cosmic, `0x22` volta.

Set one zone: write all 16 staged registers (3 ms pacing) then commit (`0x17 ← 0x01`, 10 ms
wait). Without the post-commit delay some effects do not visually update until the next
parameter change. Colour order R, G, B.

Static colour: zone `0`, mode `0x01`, colour 1 = target, colour 2 = `0x000000`, brightness
100. Per-LED direct: not supported (per-zone single colour).

**Flash-save behaviour:** none known; `0x11` ("reload") is not understood — do not write it
until it is.

## Vendor software

Per the task instructions, **no vendor installers were downloaded or inspected for this
file** (section B of the brief was skipped; open-source and public documentation only).
The relevant vendor package would be ZOTAC FireStorm / Spectra; its device database and
DLLs were not examined. (The Blackwell driver's header notes its mode values were derived
from "Firestorm V5.0.0.012E reverse engineering" performed upstream.)

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Turing packet layout, read-back requirement | High | OpenRGB driver with an explicit warning comment |
| Turing enable packet `A0 F1 01 …` | Medium | used only as a probe; disabling semantics unverified |
| V2 21-byte SET packet and GET/VERSION commands | High | detailed OpenRGB driver + NvAPISpy traces mentioned by the author |
| V2 sync-mode and on-state quirks | Medium | author's own notes say they are partly unverified against the GUI |
| V2 version → zone map | High | explicit data table in OpenRGB; will need extending for new cards |
| Blackwell register map, pacing, commit | Medium | very recent (2026) OpenRGB driver, single source, small detection table |
| Detection tables (PCI ids) | High | taken verbatim from the OpenRGB `pci_ids.h` and detectors |
| NVAPI I²C transport works for these cards on Windows | Medium | OpenRGB runs this path in production; Lightsmith's own NVAPI layer is unproven |

## Implementation recommendation

- **Data-driven, one family:** all three Zotac generations reduce to "write a fixed packet
  shape at a fixed register with colour bytes at fixed offsets" — a good fit for a
  data-driven protocol pack on top of the shared NVAPI I²C transport. Blackwell needs two
  extra knobs (per-write delay, commit register), Turing needs the mandatory read-back —
  both are expressible as per-family flags.
- **Small real-code parts:** the version-string → zone map for V2 (data), the two-config
  (idle/active) state machine, and the per-zone fan-out. Nothing else needs bespoke code.
- **Detection** is a pure data table of (pci device, pci subsystem device, I²C address,
  family) — see the device table above.
