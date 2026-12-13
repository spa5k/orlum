# Sapphire protocol notes

Research notes for Lightsmith (clean-room, written from open-source drivers only; nothing
has been tested on hardware and no Sapphire software was downloaded). Sapphire's GPU RGB
system ("Nitro Glow", PCI subsystem vendors `1da2` and legacy `174b`) exists in two
documented generations, both on the **AMD GPU's I²C bus** (not NVIDIA/NVAPI): Nitro Glow
V1 on Polaris/Vega Nitro+ cards at address `0x55`, and Nitro Glow V3 on Navi 14 through
Navi 48 (RX 5500 XT … RX 9070 XT) Nitro+/Pure/Toxic cards at address `0x28`. Both are
tiny single-LED register protocols — a handful of byte-wide registers for mode, RGB and
brightness, plus effect speed registers on V3 and a dedicated "external control" mode
(`0xFF`) that releases the strip to per-colour control. On Linux OpenRGB uses the kernel
AMD GPU I²C adapters; on Windows OpenRGB uses AMD ADL (`i2c_smbus_amdadl`, `ADL2_Display_WriteAndReadI2C`);
Lightsmith uses ADLX (`docs/protocols/amd-adlx.md`). Best first implementation for Lightsmith: V3 (largest detection table,
per-colour mode), then V1; both are an afternoon of work once the AMD GPU I²C transport
exists (transport notes: `docs/protocols/gpu-lighting.md` covers the NVIDIA/NVAPI analog).

## Sources

Every OpenRGB file below was read from a shallow clone of
<https://gitlab.com/CalcProgrammer1/OpenRGB>; each header's `SPDX-License-Identifier` tag
was read (all `GPL-2.0-or-later`, porting allowed; facts only, no code copied).

| Source | Licence / SPDX | Used for |
| --- | --- | --- |
| OpenRGB `Controllers/SapphireGPUController/SapphireNitroGlowV1Controller/SapphireNitroGlowV1Controller.h` / `.cpp` | GPL-2.0-or-later | V1 registers, modes, brightness quirk |
| OpenRGB `Controllers/SapphireGPUController/SapphireNitroGlowV1Controller/RGBController_SapphireNitroGlowV1.cpp` | GPL-2.0-or-later | single-LED zone, mode names |
| OpenRGB `Controllers/SapphireGPUController/SapphireNitroGlowV3Controller/SapphireNitroGlowV3Controller.h` / `.cpp` | GPL-2.0-or-later | V3 registers, external control, speeds |
| OpenRGB `Controllers/SapphireGPUController/SapphireNitroGlowV3Controller/RGBController_SapphireNitroGlowV3.cpp` | GPL-2.0-or-later | single-LED zone, mode names |
| OpenRGB `Controllers/SapphireGPUController/SapphireGPUControllerDetect.cpp` | GPL-2.0-or-later | addresses (`0x55`/`0x28`), AMD-bus filter, detection table |
| OpenRGB `pci_ids/pci_ids.h` | GPL-2.0-or-later | AMD device ids, `SAPPHIRE_SUB_VEN 0x1DA2` / `SAPPHIRE_LEGACY_SUB_VEN 0x174B`, subsystem devices |

## Device table

GPU rows use the PCI device id plus the PCI subsystem (subsystem vendor + subsystem device)
that the OpenRGB detector matches. `174b` is the legacy Sapphire/PC Partner subsystem
vendor; `1da2` is the current one.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Radeon RX 470/480 Nitro+ | gpu | 1002:67df (sub 174b:e347) | GPU SMBus @0x55 | Sapphire Nitro Glow V1 | OpenRGB Sapphire detect |
| Radeon RX 570/580/590 Nitro+ | gpu | 1002:67df (sub 1da2:e366) | GPU SMBus @0x55 | Sapphire Nitro Glow V1 | OpenRGB Sapphire detect |
| Radeon RX 570/580/590 Nitro+ (alt) | gpu | 1002:67df (sub 1da2:e399) | GPU SMBus @0x55 | Sapphire Nitro Glow V1 | OpenRGB Sapphire detect |
| Radeon RX 580 Nitro+ (2048SP) | gpu | 1002:6fdf (sub 1da2:e366) | GPU SMBus @0x55 | Sapphire Nitro Glow V1 | OpenRGB Sapphire detect |
| Radeon RX Vega 56/64 Nitro+ | gpu | 1002:687f (sub 1da2:e37f) | GPU SMBus @0x55 | Sapphire Nitro Glow V1 | OpenRGB Sapphire detect |
| Radeon RX 5500 XT Nitro+ | gpu | 1002:7340 (sub 1da2:e423) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 5700 XT Nitro+ | gpu | 1002:731f (sub 1da2:e409) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 5700 XT Nitro+ (alt) | gpu | 1002:731f (sub 1da2:e410) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 5700 XT Nitro+ (alt 2) | gpu | 1002:731f (sub 1da2:426e) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6600 XT Nitro+ | gpu | 1002:73ff (sub 1da2:e448) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6650 XT Nitro+ | gpu | 1002:73ef (sub 1da2:e448) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6700 XT Nitro+ | gpu | 1002:73df (sub 1da2:e445) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6750 XT Nitro+ | gpu | 1002:73df (sub 1da2:e465) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6800 Nitro+ | gpu | 1002:73bf (sub 1da2:e439) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6800 XT Nitro+ SE | gpu | 1002:73bf (sub 1da2:438e) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6800 XT/6900 XT Nitro+ | gpu | 1002:73bf (sub 1da2:e438) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6900 XT Nitro+ SE | gpu | 1002:73bf (sub 1da2:440e) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6900 XT Toxic | gpu | 1002:73af (sub 1da2:f440) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6900 XT Toxic (alt) | gpu | 1002:73bf (sub 1da2:440f) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6900 XT Toxic Limited Edition | gpu | 1002:73bf (sub 1da2:f441) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6950 XT Toxic | gpu | 1002:73a5 (sub 1da2:d440) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6950 XT Nitro+ | gpu | 1002:73a5 (sub 1da2:441d) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 6950 XT Nitro+ Pure | gpu | 1002:73a5 (sub 1da2:440d) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 7700 XT Nitro+ | gpu | 1002:747e (sub 1da2:f475) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Sapphire PURE RX 7700 XT Frostpunk 2 | gpu | 1002:747e (sub 1da2:c475) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 7800 XT Nitro+ | gpu | 1002:747e (sub 1da2:d475) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 7900 GRE Nitro+ | gpu | 1002:744c (sub 1da2:e475) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 7900 XTX Nitro+ | gpu | 1002:744c (sub 1da2:e471) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9060 XT Pure | gpu | 1002:7590 (sub 1da2:493e) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9060 XT Nitro+ | gpu | 1002:7590 (sub 1da2:e493) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9070 Pure | gpu | 1002:7550 (sub 1da2:4499) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9070 XT Nitro+ | gpu | 1002:7550 (sub 1da2:e489) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9070 XT Nitro+ (alt) | gpu | 1002:7550 (sub 1da2:4892) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |
| Radeon RX 9070 XT Pure | gpu | 1002:7550 (sub 1da2:3490) | GPU SMBus @0x28 | Sapphire Nitro Glow V3 | OpenRGB Sapphire detect |

## Protocol families

### 1. Sapphire Nitro Glow V1 (Polaris / Vega Nitro+) — I²C

Transport: the AMD GPU's OEM I²C line (kernel i2c on Linux; AMD ADL on Windows in OpenRGB,
ADLX in Lightsmith). The upstream detector only accepts buses whose name `i2c_amd_gpu.h`
recognises as the AMD GPU OEM bus: "AMD ADL" (Windows), "AMDGPU DM i2c OEM bus" and
"AMDGPU i2c bit bus OEM 0x97" (Linux 6.15+). Device address
`0x55`. Presence probe: a plain byte read at the address succeeding. All access is single
`write byte data` / `read byte data`. No checksum, no CRC, no keep-alive, no report ids.

| Register | Length | Meaning |
| --- | --- | --- |
| `0x00` | 1 | mode: `0x00` sapphire blue, `0x01` rainbow, `0x02` PCB-temperature reactive, `0x03` fan-speed reactive, `0x04` custom (static colour), `0x05` off |
| `0x01` | 1 | brightness — **inverted scale**: `0x00` = maximum, `0x02` = minimum (three steps; OpenRGB clamps user brightness into this range) |
| `0x03` | 1 | red |
| `0x04` | 1 | green |
| `0x05` | 1 | blue |

Static colour: write `0x04` (custom) to `0x00`, then R, G, B to `0x03`/`0x04`/`0x05` (R, G, B
order). OpenRGB writes the mode register and then the brightness register on every mode
change (brightness default `0x00` = brightest); "Off" (`0x05`) has no brightness. Per-LED direct: not supported — the device exposes exactly one LED (OpenRGB creates
a single zone "GPU Zone" with one LED "GPU LED"). Reads work on all registers.

**Flash-save behaviour:** none observed; treat as volatile.

### 2. Sapphire Nitro Glow V3 (Navi 14 → Navi 48 Nitro+/Pure/Toxic) — I²C

Transport: same AMD GPU I²C path as V1. Device address `0x28`. Presence probe: a plain byte
read at the address succeeding, on AMD GPU I²C buses only. Single byte writes/reads; no
checksum; no keep-alive.

| Register | Length | Meaning |
| --- | --- | --- |
| `0x0F` | 1 | external control enable (`0x01` on, `0x00` off) — pairs with mode `0xFF` |
| `0x10` | 1 | mode: `0x00` rainbow, `0x01` runway, `0x02` colour cycle, `0x03` serial, `0x04` sapphire blue, `0x05` audio visualization, `0x06` custom/static, `0x07` off, `0xFF` external control |
| `0x11` | 1 | runway animation speed |
| `0x12` | 1 | runway animation repeat count |
| `0x13` | 1 | colour-cycle animation speed |
| `0x15` | 1 | rainbow animation speed |
| `0x16` | 1 | serial animation speed |
| `0x1A`/`0x1B`/`0x1C` | 1 | red / green / blue |
| `0x29` | 1 | music volume (audio visualization mode) |
| `0x3E` | 1 | brightness |

Static colour (OpenRGB's per-LED-colour mode "Static"): write `0x00` to `0x0F` (external
control off) and mode `0x06` to `0x10`; colours are then written as R, G, B to
`0x1A`/`0x1B`/`0x1C` (one logical LED). OpenRGB never writes the brightness register `0x3E`
for V3. **Correction:** "external control" is *not* the per-colour mode. OpenRGB's
"External Control" mode has no colours: it writes only `0x01` to `0x0F` (the LEDs follow an
external source), and the mode value `0xFF` is declared in the header but never written.
Lightsmith's Direct mode therefore uses the static mode: entry `0x0F ← 0x00`,
`0x10 ← 0x06`, then `0x1A/0x1B/0x1C ← R/G/B` per frame. Effect modes upstream write
`0x0F ← 0x00`, the mode's speed register, then the mode; "Off" writes `0x0F ← 0x00`, the
colour registers to zero, then `0x10 ← 0x07`.

**Flash-save behaviour:** none observed; treat as volatile.

## Vendor software

Per the task instructions, **no vendor installers were downloaded or inspected for this
file** (section B of the brief was skipped; open-source and public documentation only).
The relevant vendor package would be Sapphire's TriXX utility; its device database and
DLLs were not examined.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| V1/V3 register maps and mode values | High | OpenRGB drivers, both in active use for years (V1 since 2020, V3 since 2021) |
| V1 brightness is an inverted 3-step scale | Medium | encoded in the OpenRGB header constants; naming suggests the author measured it |
| V3 per-colour mode = static `0x06` with external control `0x00` | High | OpenRGB "Static" mode (the only mode with per-LED colour); "external control" (`0x0F = 1`) hands the LED to an external source and takes no colours |
| Addresses `0x55` / `0x28` | High | OpenRGB detector constants |
| Detection tables (PCI ids) | High | taken verbatim from OpenRGB `pci_ids.h` + detector |
| AMD GPU I²C bus access on Windows | Medium | Lightsmith uses ADLX `IADLXI2C` on the OEM line (`docs/protocols/amd-adlx.md`); OpenRGB uses ADL `ADL2_Display_WriteAndReadI2C` on line 1; unverified on a Sapphire card |

## Lightsmith implementation

Experimental driver `sapphire_nitro_glow` (`crates/lightsmith-drivers/src/os/gpu_i2c/sapphire.rs`)
over the ADLX I2C bus (`docs/protocols/amd-adlx.md`). Matching is the PCI table above
(vendor `1002`, device, subsystem vendor and device). Identification is one read of the mode
register (`0x00` on V1, `0x10` on V3) through the read-only bus view; upstream instead does a
plain receive-byte at the address. Opening writes nothing. Direct frames: V3
`0x0F ← 00, 0x10 ← 06` once, then `0x1A/0x1B/0x1C`; V1 `0x00 ← 04, 0x01 ← 00` once, then
`0x03/0x04/0x05`. Identical frames are skipped. Hardware modes: V1 Sapphire Blue, Rainbow,
PCB Temperature, Fan Speed (brightness 1..=3 → register `0x02/0x01/0x00`), Off; V3 Rainbow,
Runway, Spectrum Cycle, Serial (speed registers left as they are), Off.

## Implementation recommendation (original research)

- **Both families are data-driven register maps**: mode register + colour registers +
  optional speed/brightness registers, all single bytes. A generic "SMBus register-map"
  protocol pack (list of registers, colour offsets, mode table, optional inverted-brightness
  flag) covers V1 and V3 with no per-family code.
- **Real code needed:** only the AMD GPU I²C transport on Windows (per `gpu-lighting.md`,
  the NVIDIA path uses NVAPI; AMD cards need the kernel-style GPU I²C access that OpenRGB
  implements in `i2c_amd_gpu`) and the AMD-bus detection filter.
- **Per-LED streaming is not applicable** — one LED per card; the engine should expose a
  single zone and treat Direct mode as "write the RGB registers".
