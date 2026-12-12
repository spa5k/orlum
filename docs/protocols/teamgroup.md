# TeamGroup protocol notes

TeamGroup's T-FORCE RGB memory is three different problems. **T-Force Delta RGB DDR4** is a first-generation ENE DIMM controller (device string `DIMM_LED-0103`) - same register map, same addresses, same driver as G.Skill Trident Z RGB ([gskill.md](gskill.md)), which makes it nearly free to support once that driver exists. **T-Force Xtreem ARGB DDR4** is TeamGroup's own generation: a 15-LED addressable strip per module driven by an ENE-derived controller in a separate register space (`0xE0xx`), with 26 hardware modes including T-Force-specific ones - a dedicated driver, documented completely in OpenRGB since December 2024. **Delta RGB DDR5** (and other DDR5 T-Force lines) routes its RGB control through the DDR5 SPD5-hub side band per JEDEC's definition; TeamGroup officially directs users to motherboard vendor software and no public register documentation exists, so it is unsupported today like all DDR5 RGB. Night Hawk RGB DDR4 is Aura-compatible ENE-class hardware caught by generic `0x77` probing (no dedicated driver, and TeamGroup's old per-LED "T-FORCE BLITZ" utility is no longer distributed). TeamGroup ships no general DRAM lighting app; the only DRAM software on its download center is a 2021 "lighting effect update tool" for Xtreem ARGB White, inspected this session: it drives the module through ENE's signed `ene.sys` (`\\.\EneTechIo`) via `SB_SMBUS_SDK.dll` - the same SMBus mutex OpenRGB uses.

## Sources

OpenRGB, https://gitlab.com/CalcProgrammer1/OpenRGB - files used from a read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df29f3362c0b9b787700989ee6106deb1b6` (12 Dec 2026). **Licence check (first 15 lines of every file used): every file below carries `SPDX-License-Identifier: GPL-2.0-or-later`**; no GPL-2.0-only or untagged OpenRGB file was used.

- `Controllers/TForceXtreemController/TForceXtreemController.h` / `.cpp` - Xtreem register map (`0xE020` direct select, `0xE021`-`0xE023` mode/speed/direction, `0xE02F` apply, `0xE0F8`/`0xE0F9` slot remap, `0xE100` direct colours 45 bytes, `0xE300` effect colours), 15-LED constant, zig-zag LED offset mapping, mode enum 0-25, speed 0x00 fastest-0x04 slowest, apply value `0x01`.
- `Controllers/TForceXtreemController/TForceXtreemControllerDetect.cpp` - JEDEC_TEAMGROUP + DDR4 detector registration, mirror probe `0x90`-`0xA0` expecting `i-0x80`, remap list `0x70`-`0x78`/`0x39`-`0x3D`, conflict check against ENE devices before remapping.
- `Controllers/TForceXtreemController/RGBController_TForceXtreem.cpp` / `.h` - mode table (Direct + 22 hardware modes incl. T-Force Xtreem default mode), 15-LED zone "DRAM", vendor name, direction mapping (LEFT → `XTREEM_DIRECTION_REVERSE`), no save method.
- `Controllers/ENESMBusController/ENESMBusController.h` / `.cpp` + `ENESMBusControllerDetect.cpp` - ENE gen-1 register map; `DIMM_LED-0103` explicitly commented as "(T-Force Delta RGB)"; detection/remap procedure shared with G.Skill.
- `SPDAccessor/SPDCommon.h` - `JEDEC_TEAMGROUP = 0x046E` (used by the Xtreem detector registration).
- `DetectionManager.cpp`, `SPDAccessor/*`, `i2c_smbus/Windows/i2c_smbus_pawnio.*` - generic detection and Windows SMBus transport, documented in [smbus-dram.md](smbus-dram.md).

Vendor/web sources:

- TEAMGROUP download center, https://service.teamgroupinc.com/en/support/download.php - full product list; the only DRAM-lighting entry is "T-FORCE XTREEM ARGB WHITE - Lighting effect update tool v1.0.12" (2021-03-16, 2.5 MB), downloaded this session as `lighting-effect-update-tool-394fac.zip` (2,624,269 bytes) from `https://service.teamgroupinc.com/files/lighting-effect-update-tool-394fac.zip`.
- TEAMGROUP news, https://www.teamgroupinc.com/en/news-detail/delta-first-verified-by-five-major-motherboard-manufacturers - Delta RGB DDR5 verified by ASRock/ASUS/BIOSTAR/GIGABYTE/MSI motherboard software; explicit statement that DDR5 RGB "MCU signal is sent through SPD hubs" with unique per-IC device IDs per JEDEC.
- TEAMGROUP product pages: Delta RGB DDR4 (supported software list: Aura Sync / RGB Fusion 2.0 / Mystic Light / Polychrome / BIOSTAR VIVID LED DJ / TT RGB Plus / Razer Chroma, e.g. https://www.teamgroupinc.com/en/product-detail/memory/T-FORCE/delta-rgb-tuf-ddr4/delta-rgb-tuf-ddr4-TF9D416G3600HC18JDC01); Night Hawk RGB DDR4 Gen1/Gen2 (Aura Sync / RGB Fusion 2.0 / Mystic Light / Polychrome, e.g. https://www.teamgroupinc.com/en/product-detail/memory/T-FORCE/night-hawk-rgb-ddr4-gen1-black/night-hawk-rgb-ddr4-gen1-black-TF1D432G4000HC18JDC01).
- T-Force Delta RGB DDR5 manual (third-party reproduction), https://manuals.plus/asin/B0B3HGJ4V7 - "synchronize the lighting effects ... using compatible motherboard software" (Polychrome, Aura Sync, RGB Fusion 2.0, Mystic Light, BIOSTAR RGB Sync); no TeamGroup app exists for it.
- T-Force Night Hawk Legend RGB review, https://www.tomshardware.com/reviews/tforce-nighthawk-legend-rgb-ddr4-3200-c14,5863.html - notes TeamGroup's own software added per-LED colour control (the "T-FORCE BLITZ" utility named in the kit's spec sheet, https://babeltechreviews.com/team-group-ddr4-3200-mhz-takes-on-hyperx-ddr4-3333-mhz) and that mixing it with motherboard software caused flicker/locks; the utility is absent from today's download center.

Cross-references: ENE gen-1 register detail in [gskill.md](gskill.md) §1 and [asus.md](asus.md) §13; SMBus transport/detection/safety in [smbus-dram.md](smbus-dram.md); sibling DRAM brands in [gskill.md](gskill.md), [patriot.md](patriot.md), [kingston-fury.md](kingston-fury.md).

## Device table

SMBus devices; "Addr" is the RGB controller address. JEDEC SPD vendor id for TeamGroup modules is `0x046E`.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| T-Force Delta RGB DDR4 (Black, e.g. TF3D416G3200HC16CDC01 family) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0103 (gen 1) | OpenRGB ENESMBusController |
| T-Force Delta RGB DDR4 (White) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0103 | OpenRGB ENESMBusController |
| T-Force Delta RGB TUF Gaming Alliance DDR4 | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE gen 1 (Aura-compatible; caught by generic probe) | OpenRGB ENESMBusController (probe is vendor-agnostic) |
| T-Force Night Hawk RGB DDR4 Gen 1 | dram | SMBus, expected at `0x77` | SMBus word/byte/block | ENE gen 1 (Aura-compatible; no dedicated driver) | OpenRGB generic ENE probe; vendor product pages |
| T-Force Night Hawk RGB DDR4 Gen 2 | dram | SMBus, expected at `0x77` | SMBus word/byte/block | ENE gen 1 (as above) | as above |
| T-Force Night Hawk Legend RGB DDR4 | dram | SMBus, expected at `0x77` | SMBus word/byte/block | ENE gen 1 (per-LED historically via withdrawn Blitz tool) | as above + Tom's Hardware review |
| T-Force Xtreem ARGB DDR4 (Black) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | T-Force Xtreem (0xE0xx), 15 LEDs | OpenRGB TForceXtreemController (verified model comment) |
| T-Force Xtreem ARGB DDR4 (White / ARGB White) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | T-Force Xtreem (0xE0xx), 15 LEDs | OpenRGB TForceXtreemController + vendor update tool |
| T-Force Delta RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | TEAMGROUP news; OpenRGB has no detector |
| T-Force Delta RGB DDR5 Valkyrie Edition (BIOSTAR co-brand) | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | TEAMGROUP news page |

## Protocol families

### 1. ENE DIMM_LED-0103 (T-Force Delta RGB DDR4)

Same transport, addressing, register map, mode set, colour order and hazards as the G.Skill family - see [gskill.md](gskill.md) §1 and [asus.md](asus.md) §13. Facts specific to TeamGroup:

- Device string at register `0x1000` reads **`DIMM_LED-0103`** (G.Skill: `DIMM_LED-0102`); register layout is identical: direct colours `0x8000` (15 B), effect colours `0x8010`, direct select `0x8020`, mode `0x8021`, speed `0x8022` (`0x00` fastest ... `0x04` slowest), direction `0x8023`, apply `0x80A0` (`0x01` apply / **`0xAA` save-to-flash - forbidden**), slot remap `0x80F8`/`0x80F9`, config table `0x1C00` (LED count at `0x02`; Delta RGB DDR4 modules report **5 LEDs**).
- Detection is address-probe based (mirror test `0xA0`-`0xAF`, "Micron" skip), so Delta RGB modules are found even though no detector dispatches on JEDEC id `0x046E`.
- Static colour and per-LED direct sequences: identical to the G.Skill ones (write 15 bytes × R,B,G to `0x8010` or `0x8000`, mode/select, apply `0x01`). No checksum, no keep-alive, volatile state.
- One G.Skill-doc difference worth repeating: OpenRGB maps "left" direction to `0x00` here exactly as for Trident Z; the direction inversion noted below is an **Xtreem-only** quirk.

### 2. T-Force Xtreem ARGB DDR4 - dedicated 15-LED controller

Transport: **SMBus**, ENE-style two-step addressing (word write to command `0x00` with the 16-bit register byte-swapped; then byte read at `0x81` or byte write at `0x01`; block writes at command `0x03`, OpenRGB sends 3-byte chunks). Needs the PawnIO-class SMBus transport ([smbus-dram.md](smbus-dram.md)).

**Detection and addressing** (detector registered for JEDEC_TEAMGROUP + DDR4): presence test at `0x77`, then a mirror-register probe unique to this family - reading registers `0x90`-`0xA0` must return `i-0x80` (i.e. register `i` holds `i-0x80`). Before remapping, the detector re-tests `0x77` and skips entirely if an ENE (`DIMM_LED`/`AUDA0`) controller answers there, avoiding conflicts. Slots are then remapped: write slot index to `0xE0F8` and new address (`addr << 1`) to `0xE0F9` on the controller at `0x77`, drawing free addresses from `0x70`-`0x78` minus the busy `0x77`, then `0x39`-`0x3D`. Controllers are finally created at their remapped addresses after re-running the mirror probe.

**Register map (per DIMM):**

| Register | Meaning |
| --- | --- |
| `0xE020` | Direct select (`0x01` direct / `0x00` effect) |
| `0xE021` | Mode register (values below) |
| `0xE022` | Speed: `0x00` fastest ... `0x04` slowest |
| `0xE023` | Direction: `0x00` forward, `0x01` reverse |
| `0xE02F` | Apply (`0x01`) |
| `0xE0F8`/`0xE0F9` | Slot index / I²C address remap |
| `0xE100` | Direct colours, **45 bytes = 15 LEDs × R,B,G** |
| `0xE300` | Effect colours, 45 bytes = 15 LEDs × R,B,G |

**LED ordering is zig-zag:** logical LED `n` maps to physical strip index `14-n` for odd `n`, `n/2` for even `n` (OpenRGB's `XTREEM_LED_OFFSET`: even-indexed LEDs count from the start of the strip, odd-indexed from the end). Get this wrong and gradients zig-zag instead of flowing.

**Modes** (26, written to `0xE021`): `0x00` off, `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` spectrum cycle, `0x05` rainbow, `0x06` spectrum-cycle breathing, `0x07` chase fade, `0x08` spectrum chase fade, `0x09` chase, `0x0A` spectrum chase, `0x0B` spectrum wave, `0x0C` chase rainbow pulse, `0x0D` random flicker, then TeamGroup extensions: `0x0E` stack, `0x0F` pong, `0x10` fill up, `0x11` neon sign, `0x12` colour wave, `0x13` colour double wave, `0x14` mixer, `0x15` spectrum cycle 2, `0x16` fire breathing, `0x17` spectrum cycle 3, `0x18` slither, `0x19` "T-Force Xtreem" default mode. Breathing/chase accept effect colours or random (spectrum variants substituted for random).

- *(a) Static colour, whole module:* write 45 bytes (15 × same R,B,G triplet) to `0xE300` in 3-byte chunks, each chunk preceded by its register-address word write → mode `0x01` at `0xE021`, speed/direction → apply `0xE02F` = `0x01`.
- *(b) Per-LED direct:* write 45 bytes (per-LED R,B,G, zig-zag order) to `0xE100` → `0xE020` = `0x01` → apply. Leaving direct: set mode registers, apply, then `0xE020` = `0x00` and apply.

**Colour byte order: R,B,G.** **Checksum: none.** **Keep-alive: none.** **Save-to-flash: none in the OpenRGB driver** - the RGB wrapper has no save method, and its doc-block annotation claims save support that the code does not implement; TeamGroup's own "lighting effect update tool" (see Vendor software) persists lighting to the module, which proves an undocumented flash-write path exists in this controller generation: Lightsmith must not hunt for it or replicate it. Direction quirk vs ENE motherboards: OpenRGB maps UI direction LEFT to `XTREEM_DIRECTION_REVERSE` (`0x01`) - the mirror image of the Aura mapping.

### 3. DDR5 (Delta RGB DDR5 and friends) - unsupported, capture-first

Transport: DDR5 SPD5-hub side band (see [smbus-dram.md](smbus-dram.md)); TeamGroup states the DDR5 RGB MCU signals ride the SPD hub with unique device IDs per JEDEC. Officially controlled by motherboard software (Polychrome, Aura Sync, RGB Fusion 2.0, Mystic Light, BIOSTAR RGB Sync); TeamGroup ships no DDR5 lighting app. OpenRGB has no TeamGroup DDR5 detector in the December 2026 snapshot. No register documentation exists - do not write anything to DDR5 hub space before a protocol is captured.

### Night Hawk RGB DDR4 (short note)

Night Hawk RGB Gen 1/Gen 2/Legend are Aura Sync / Mystic Light / RGB Fusion 2.0 / Polychrome-compatible DDR4 modules, i.e. ENE-class controllers reachable at `0x77`; the generic ENE probe picks them up without a TeamGroup-specific driver (expected device string `DIMM_LED-0102` or `DIMM_LED-0103` - exact string unverified). TeamGroup's own "T-FORCE BLITZ" utility (2018 era) added per-LED colour control and is no longer on the download center; contemporary reviews also documented conflicts between Blitz and motherboard software (flicker/locks), reinforcing the one-owner rule for DRAM.

## Vendor software

Downloaded this session (static inspection only; nothing executed):

| File | Size | Source | Packaging |
| --- | --- | --- | --- |
| `lighting-effect-update-tool-394fac.zip` (T-FORCE XTREEM ARGB WHITE lighting effect update tool v1.0.12, 2021-03-16) | 2,624,269 bytes | https://service.teamgroupinc.com/files/lighting-effect-update-tool-394fac.zip (linked from the official download center) | ZIP → PDF manual + nested 7z `XTREEM ARGB WHITE lighting effect update tool v1.0.12.7z` → three files |

Contents and findings:

- `SB_SMBUS_SDK.dll` - ENE-signed SMBus SDK (embedded certificate strings "ENE TECHNOLOGY INC."; PDB path `D:\GitSourceCode\Core\SDK\Release\SB_SMBUS_SDK.pdb`). Exports: `SB_SMS_GetCtrlCountEx`, `SB_SMS_QuickCommandEx`, `SB_SMS_ReadByteEx`, `SB_SMS_ReadWordEx`, `SB_SMS_ReadBlockEx`, `SB_SMS_WriteByteEx`, `SB_SMS_WriteWordEx`, `SB_SMS_WriteBlockEx`. Printable strings reveal the transport internals: device `\\.\EneTechIo` (driver `ene.sys` under `\system32\drivers\` - ENE's own kernel driver), the arbitration mutex `Global\Access_SMBUS.HTP.Method` (same name OpenRGB uses), and C++ class names `IntelSbSmbus`, `AmdSbSmbus`, `IntelSKLXSmbus`, `IntelImcSmbus`, `DramSmbus` - i.e. a chipset-aware SMBus abstraction over the ENE driver.
- `AacSetupAIO1.0.2.1_210309.exe` - an ASUS "Aac" (Aura HAL) installer component, evidently reused by TeamGroup/ENE as the driver-setup payload.
- Tool EXE - native updater that pushes a lighting-effect configuration into the module's controller (the persistent-write path alluded to in the protocol section). Not unpacked further (small PE; no device database inside).
- Device database: none - no JSON/INI/SQLite tables; the tool has no per-model list (it targets one product family).
- **Loadable vendor components a third-party program could call:** `SB_SMBUS_SDK.dll` (clean function-level SMBus API; undocumented, ENE-signed, depends on the EneTechIo driver being installed by the ASUS Aac installer; no licence terms found - treat as unusable for Lightsmith). No TeamGroup-branded kernel driver exists in the package.
- Nothing on the current download center serves Delta RGB, Night Hawk or the retired "T-FORCE BLITZ" utility; TeamGroup DDR4 RGB strategy is motherboard-software-first, which also means the low-level drivers in play on a TeamGroup-equipped machine are whatever the motherboard app bundles (see [asus.md](asus.md), and the vendor-driver table in [smbus-dram.md](smbus-dram.md)).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Delta RGB DDR4 = ENE `DIMM_LED-0103`, same map as G.Skill DDR4 | high | Explicit comment + string match in `ENESMBusController.cpp`; shipped detector |
| Xtreem register map `0xE0xx`, 45-byte colour blocks, apply `0xE02F` | high | Shipped `TForceXtreemController` (Dec 2024, hardware-verified by its author per the file header history) |
| 15 LEDs with zig-zag ordering | high | `XTREEM_LED_OFFSET` macro; verified model comment "T-Force Xtreem ARGB DDR4" |
| Xtreem mode set 0x00-0x19 incl. TeamGroup extensions | high | Mode enum + RGB wrapper mode table |
| Xtreem direction mapping inverted vs Aura | medium-high | Explicit in `RGBController_TForceXtreem.cpp`; semantic effect not re-verified on hardware |
| No save command in the Xtreem driver (despite annotation) | high | Code read; annotation is doc-block only |
| Vendor update tool implies hidden flash-write path in Xtreem controllers | medium | Tool purpose ("lighting effect update") + absence of any volatile-only write path in OpenRGB; not proven at register level |
| `SB_SMBUS_SDK.dll` → EneTechIo (`ene.sys`), ENE-signed, ASUS Aac installer | high | Export table + printable strings inspected this session |
| Delta RGB DDR5 / SPD5-hub routing, motherboard-software-only | high | TEAMGROUP official news statement; manual; no TeamGroup app |
| Night Hawk RGB DDR4 is ENE-class at `0x77` | medium | Aura-compatible claim on product pages + generic ENE probe design; exact controller string unverified |
| JEDEC TeamGroup id `0x046E` | high | `SPDCommon.h` |

## Implementation recommendation

- **Protocol-pack?** No - same reasoning as G.Skill: register-file SMBus protocols need real code. But the code amount is small: (1) the shared `EneDramDriver` (probe → remap → `DIMM_LED` string → direct/effect writers) covers Delta RGB DDR4 together with G.Skill DDR4 and other Aura-compatible modules - implement it first; (2) a second `TForceXtreemDriver` (0xE0xx space, 45-byte frames, zig-zag LED map, 26-mode table) covers the only TeamGroup modules with per-LED addressable strips worth direct-mode effects.
- **Value/effort:** Delta RGB DDR4 is one of the most common RGB DDR4 kits - nearly free once the ENE driver exists. Xtreem ARGB is a niche but fully documented family and its 15-LED direct mode is attractive for gradient effects. Skip DDR5 T-Force (and Night Hawk legacy quirks) until capture data exists.
- **Safety:** volatile writes only; apply `0x01`; forbid any "update"/save path (the vendor updater is the cautionary example); run the Xtreem detector's conflict check (don't remap when an ENE controller answers at `0x77`); keep the SMBus mutex discipline and the read-only-until-proven detection order from [smbus-dram.md](smbus-dram.md).
