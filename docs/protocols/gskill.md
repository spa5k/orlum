# G.Skill protocol notes

G.Skill's RGB memory splits cleanly into two generations with completely different stories. Everything DDR4 - **Trident Z RGB, Trident Z Royal (incl. Royal Elite), Trident Z Neo** - carries an **ENE DIMM_LED RGB controller** (device string `DIMM_LED-0102`), one controller per module, all initially answering at SMBus address `0x77` and remapped by software to per-slot addresses; this is the same ENE family that drives TeamGroup Delta RGB DDR4, GeIL and every Aura-compatible DRAM, and it is the only G.Skill protocol documented well enough to implement today (register-file writes, no checksums, R,B,G byte order, volatile state unless the user explicitly enables the flash-save command). Everything DDR5 - **Trident Z5 RGB, Trident Z5 Neo RGB, Trident Z5 Royal RGB, Ripjaws M5 RGB** - is controlled either by G.Skill's "Trident Z Lighting Control" app or by motherboard vendor software through the DDR5 SPD5-hub side band; OpenRGB has no DDR5 G.Skill detector as of the December 2026 snapshot and no public register-level documentation exists, so DDR5 is capture-first territory. G.Skill's own Windows app could not be inspected this session because its official download was withdrawn following a supply-chain compromise of gskill.com (30 Nov - 5 Dec 2026), which also makes the app's bundled kernel driver unverifiable.

> **Unverified:** the report that gskill.com served hijacked installers in late 2026 comes from the news articles listed under Sources and was not confirmed independently. Check G.Skill's own site before relying on it either way.

## Sources

OpenRGB, https://gitlab.com/CalcProgrammer1/OpenRGB - files used from a read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df29f3362c0b9b787700989ee6106deb1b6` (12 Dec 2026). **Licence check (first 15 lines of every file used): every file below carries `SPDX-License-Identifier: GPL-2.0-or-later`**; no GPL-2.0-only or untagged OpenRGB file was used.

- `Controllers/ENESMBusController/ENESMBusControllerDetect.cpp` - ENE DRAM detection: address list, `0x77` presence read, mirror-register probe `0xA0`-`0xAF`, "Micron" skip, slot remap via registers `0x80F8`/`0x80F9`, DRAM-bus PCI-id gate.
- `Controllers/ENESMBusController/ENESMBusController.h` / `.cpp` - ENE register map (`0x1000` device string incl. `DIMM_LED-0102`, `0x1C00` config table, `0x8000`/`0x8010` gen-1 colour blocks, `0x8020`-`0x8023` direct/mode/speed/direction, `0x80A0` apply (`0x01`) / save (`0xAA`), modes 0-14, speed 0x00 fastest - 0x04 slowest).
- `Controllers/ENESMBusController/RGBController_ENESMBus.cpp` / `.h` - mode table, Direct mode handling (`0x8020` = 1), save flag only with `ENESMBusSettings.enable_save`, unknown-device-string protection.
- `Controllers/ENESMBusController/ENESMBusInterface/ENESMBusInterface_i2c_smbus.cpp` / `.h` and `ENESMBusInterface.h` - two-step register addressing (word write to command `0x00` with byte-swapped register, then read at `0x81` / write at `0x01`), 3-byte block-write granularity with single-byte fallback.
- `SPDAccessor/SPDCommon.h` - `JEDEC_GSKILL = 0x044C` (defined, but note: no OpenRGB detector dispatches on it - ENE DRAM detection is address-probe based, not SPD-vendor based).
- `DetectionManager.cpp` / `.h`, `SPDAccessor/*`, `i2c_smbus/Windows/i2c_smbus_pawnio.*` - shared detection flow and Windows SMBus transport, documented generically in [smbus-dram.md](smbus-dram.md).

Vendor/web sources:

- G.Skill download page "Trident Z / Trident Z5 / Ripjaws M5 RGB Family Lighting Control Software", https://www.gskill.com/download/1502180912/1551690847/Trident-Z-Family-(RGB,-Royal,-Neo) - Trident Z Lighting Control versions v1.00.31 (2022-05-13), v1.00.35 (2023-04-12), v1.00.37 (2024-12-10), v1.00.38 (2026-04-10, 7.5 MB, Windows 10/11) and the v1.19g user guide PDF (1.2 MB, 2019-07-25).
- G.Skill install notes, https://www.gskill.com/dl_tbl/tridentz_lighting_control_dlnotes_eng.htm - ZIP extraction/"Unblock" guidance, run-as-administrator note, and: on some Intel Z370 and ASUS X99 boards the BIOS **"SPD Write"** option must be enabled (proof the app writes the module's side-band directly).
- Supply-chain incident reports: BleepingComputer coverage via https://www.pcgameshardware.de/RAM-Hardware-154108/News/G-Skill-Malware-Download-RGB-Software-1561919, https://kyberkit.com/en/articles/g-skill-website-hacked-malware-downloads-reported and https://infrastack.ai/live/CMP-202612-xqz4f2 - download links on gskill.com for Trident Z Lighting Control v1.00.31/.35/.37/.38 (and the Ripjaws KM570 keyboard utility) were replaced 30 Nov 2026 by ZIPs on `gskill[.]cfd` containing an unsigned ~105 MB MSI (real installer is 7.5 MB); G.Skill removed the links on 5 Dec 2026 (UTC+8); the download page currently offers only the 2019 PDF guide.
- Product line references (family names / generation): G.Skill Trident Z5 announcement, https://www.techpowerup.com/287806/g-skill-announces-flagship-trident-z5-family-ddr5-memory ("customizable RGB lighting ... via the G.SKILL Trident Z Lighting Control software, or sync ... through supported third party motherboard software").

Cross-references: the shared ENE register-access layer and Aura motherboard variants are documented in [asus.md](asus.md) §13; the generic SMBus transport, detection procedure and safety rules in [smbus-dram.md](smbus-dram.md); sibling DRAM brands in [teamgroup.md](teamgroup.md), [patriot.md](patriot.md), [kingston-fury.md](kingston-fury.md).

## Device table

These devices are found on the SMBus, not USB: "Addr" is the RGB controller's address (`0x77` before remap). JEDEC SPD vendor id for G.Skill modules is `0x044C`, but detection does not rely on it.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| G.Skill Trident Z RGB DDR4 (e.g. F4-3200C16D-16GTZR family) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0102 (gen 1), 5 LEDs | OpenRGB ENESMBusController |
| G.Skill Trident Z RGB White DDR4 | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0102 | OpenRGB ENESMBusController |
| G.Skill Trident Z Royal DDR4 (incl. Royal Elite) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0102, LED count from config table | OpenRGB ENESMBusController |
| G.Skill Trident Z Neo DDR4 (AMD-optimised line) | dram | SMBus, controller addr `0x77` (remap) | SMBus word/byte/block | ENE DIMM_LED-0102 | OpenRGB ENESMBusController |
| G.Skill Trident Z5 RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | OpenRGB snapshot has no detector; G.Skill product pages |
| G.Skill Trident Z5 Neo RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | as above |
| G.Skill Trident Z5 Royal RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | as above |
| G.Skill Ripjaws M5 RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | as above |

The DDR4 rows are series-level: within each series every kit (different speeds/capacities) uses the same RGB controller, which is why OpenRGB needs no per-SKU table for them.

## Protocol families

### 1. ENE DIMM_LED DDR4 (Trident Z RGB / Royal / Neo) - implement first

Transport: **SMBus (I²C)**. Two primitives per access, the same addressing layer as ASUS Aura motherboards ([asus.md](asus.md) §13): (1) an SMBus **word write** to command `0x00` carrying the 16-bit register address byte-swapped (low byte first on the wire); (2) then either a **byte read** at command `0x81` or a **byte write** to command `0x01`. Block data: repeat step (1), then an SMBus **block write** to command `0x03` - OpenRGB caps blocks at **3 bytes** (its i2c backend granularity) and falls back to single byte writes if block write fails. No checksums, no CRC, no report framing. Requires a kernel SMBus transport on Windows (PawnIO; see [smbus-dram.md](smbus-dram.md)).

**Addresses and remap:** all DIMM controllers answer at `0x77` out of the box. OpenRGB assigns each populated slot a unique address from the list `0x70`-`0x77`, `0x4F`, `0x66`, `0x67`, `0x39`-`0x3D` by writing slot index to register `0x80F8` and the new address shifted left by one (`addr << 1`) to `0x80F9` on the controller at `0x77`. Probe order: read at `0x77` must succeed; registers `0xA0`-`0xAF` must read back `0x00`-`0x0F`; a "Micron" string at `0x1030` marks a non-ENE-RGB device to skip.

**Identity:** 16-byte ASCII string at register `0x1000`; G.Skill DDR4 modules report `DIMM_LED-0102` (TeamGroup Delta RGB reports `DIMM_LED-0103` - same layout). LED count is read from the config table at `0x1C00` (byte `0x02`): Trident Z RGB modules expose **5 LEDs**; Royal/Neo counts come from their own config tables (community reports 8 for Royal - unverified here). Unknown strings abort registration (led count 0).

**Register map (per DIMM; DRAM-relevant subset of [asus.md](asus.md) §13):**

| Register | Meaning |
| --- | --- |
| `0x1000` | Device string, 16 bytes (`DIMM_LED-0102`) |
| `0x1C00` | Config table, 64 bytes: `[0x02]` LED count, `[0x03+n]` per-zone counts, `[0x13+n]` channel ids (zone id `0x8A` = DRAM) |
| `0x8000` | Direct-mode colours, 15 bytes = 5 LEDs × **R,B,G** |
| `0x8010` | Effect colours, 15 bytes = 5 LEDs × **R,B,G** |
| `0x8020` | Direct select (`0x01` = direct mode active) |
| `0x8021` | Mode register (values below) |
| `0x8022` | Speed: `0x00` fastest ... `0x04` slowest |
| `0x8023` | Direction: `0x00` forward, `0x01` reverse |
| `0x80A0` | Apply: `0x01` = apply (volatile) / **`0xAA` = SAVE TO FLASH - never write** |
| `0x80F8`/`0x80F9` | Slot index / I²C address remap |

**Modes** (written to `0x8021`): `0x00` off, `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` spectrum cycle, `0x05` rainbow, `0x06` spectrum-cycle breathing, `0x07` chase fade, `0x08` spectrum chase fade, `0x09` chase, `0x0A` spectrum chase, `0x0B` spectrum wave, `0x0C` chase rainbow pulse, `0x0D` random flicker. Breathing and the chase family accept the effect colours from `0x8010` or random colours (mode values `0x06`/`0x08`/`0x0A` are the rainbow variants OpenRGB substitutes when the user picks "random"). Mode `0x0E` (double fade) exists only on gen-2 controllers and is irrelevant to `DIMM_LED-0102`.

- *(a) Static colour, whole module:* write 15 bytes (5 × same R,B,G triplet, in 3-byte chunks) to `0x8010` → mode `0x01` to `0x8021` → speed/direction as desired → `0x80A0` = `0x01`.
- *(b) Per-LED direct:* write 15 bytes (per-LED R,B,G) to `0x8000` → `0x8020` = `0x01` → `0x80A0` = `0x01`. When leaving direct, set the mode (`0x8021`/`0x8022`/`0x8023`, apply) and then `0x8020` = `0x00` + apply.

**Colour byte order: R,B,G** (note: green and blue are swapped relative to the RGB convention used by G.Skill's USB peripherals). **Checksum: none.** **Keep-alive: none** - effects and direct colours run autonomously once applied. **SAVE TO FLASH: the apply register value `0xAA`** persists mode/colours to the controller's flash (vendor "save mode" feature); OpenRGB only exposes it behind an explicit `ENESMBusSettings.enable_save = true` flag - Lightsmith must never send it. All other writes are volatile and reset at power-off. Non-lighting features: none exposed (RGB controller only; SPD/temperature access is a separate topic).

### 2. DDR5 RGB (Trident Z5 RGB / Z5 Neo RGB / Z5 Royal RGB / Ripjaws M5 RGB) - capture-first, not implementable today

Transport: SMBus routed through the DDR5 **SPD5 hub** side band (JEDEC-defined; each RGB MCU behind the hub presents a unique device ID per TEAMGROUP's official DDR5 explanation in [smbus-dram.md](smbus-dram.md)). On Windows this needs IMC-based SMBus access (PawnIO `SmbusIntelSkylakeIMC`-class transports); nothing else is documented. Facts available today: the modules are controllable by G.Skill's Trident Z Lighting Control (v1.00.38 covers the DDR5 families per its download page title) and by motherboard apps (Aura Sync, Mystic Light, RGB Fusion 2.0, Polychrome); OpenRGB has **no** DDR5 G.Skill driver in the December 2026 snapshot; the only DDR5 RGB implementation anywhere in OpenRGB is Kingston FURY at `0x60`+slot ([kingston-fury.md](kingston-fury.md)). No register map, no mode values, no LED counts are published for these modules - do not guess, capture first (Lightsmith device-support capture kit, or compare with a vendor-app session).

## Vendor software

Nothing was downloaded for this brand, by explicit decision: the only official distribution is the G.Skill download page above, and during 30 Nov - 5 Dec 2026 its installer links were hijacked to serve malware from `gskill[.]cfd` (unsigned ~105 MB MSI posing as Trident Z Lighting Control v1.00.38, real size 7.5 MB; known malicious SHA-256s published by incident responders). G.Skill removed the links on 5 Dec 2026 and the page now offers only the v1.19g (2019) PDF user guide. Task rules allow downloads only from the vendor's own site and forbid mirrors, so no clean installer was obtainable.

Consequences:

- **Device database:** unknown. The app is a small native Windows utility (7.5 MB); no inspectable JSON/INI/SQLite device tables were obtainable this session.
- **Bundled low-level driver:** unverified. The install notes requiring the BIOS "SPD Write" option on some Z370/X99 boards prove the app writes the SMBus directly through some kernel helper, but its file name could not be confirmed (plausible candidates per the ecosystem are an ENE `ene.sys`/EneTechIo-class driver or a WinRing0/MsIo-class driver - do not treat either as fact for G.Skill).
- If Lightsmith wants the app later, re-check https://www.gskill.com/download/1502180912/1551690847/Trident-Z-Family-(RGB,-Royal,-Neo) after G.Skill restores (and signs) its installers, verify the digital signature of the extracted EXE, and confirm size ≈ 7.5 MB before any static inspection.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Trident Z RGB / Royal / Neo DDR4 use the ENE DIMM_LED controller at `0x77` with device string `DIMM_LED-0102` | high | Shipped OpenRGB detector + controller; `DIMM_LED-0102` explicitly commented as "(Trident Z RGB)" |
| Register map, two-step addressing, R,B,G order, 3-byte blocks | high | `ENESMBusController.cpp` + interface; stable since 2018, field-tested |
| Apply `0x01` vs save `0xAA` on `0x80A0` | high | Named constants `ENE_APPLY_VAL` / `ENE_SAVE_VAL`; save gated behind a settings flag |
| 5 LEDs per Trident Z RGB DDR4 module | high | Config-table-driven; consistently 5 in OpenRGB for this series |
| LED counts for Royal/Neo | medium | Config-table driven by design; exact per-series counts not re-verified in sources used |
| Detection never filters on JEDEC_GSKILL (0x044C) | high | No detector registration uses the id; ENE probing is address/string based |
| DDR5 G.Skill RGB unsupported in OpenRGB (Dec 2026 snapshot) | high | No DDR5 G.Skill detector in commit `fbe93df`; only FURY DDR5 exists |
| DDR5 control goes through motherboard software / G.Skill app | high | G.Skill/TEAMGROUP product statements; JEDEC DDR5 hub routing |
| Trident Z Lighting Control v1.00.38, 7.5 MB, 2026-04-10 | high | Vendor download page listing |
| Download hijacking incident and link withdrawal | high | Multiple independent incident reports with consistent timeline and hashes |
| Vendor app's bundled kernel driver | low | Installer not obtainable; deliberately not guessed |

## Implementation recommendation

- **Protocol-pack?** No. The DDR4 family is a register-file driver (two-step register addressing, block writes, remap step), not fixed-packet HID - it needs real code: an `EneDramDriver` (probe, remap, config-table read, direct/effect writers, mode table) on top of an SMBus transport, shared with TeamGroup Delta RGB ([teamgroup.md](teamgroup.md)) and reusable for GeIL/Aura-compatible modules - one driver covers most DDR4 RGB RAM on the market.
- **Value/effort:** the DDR4 ENE driver is the single highest-value DRAM target (Trident Z RGB/Royal/Neo are extremely common and the protocol is stable and flash-safe by default). The DDR5 lines (Z5 RGB etc.) are the currently-sold products, but with no public protocol they should wait for captures; do not spend effort before an SMBus transport with DDR5 side-band access exists.
- **Safety:** volatile-only writes, apply `0x01`; hard-forbid apply value `0xAA`; keep OpenRGB's probe order (presence read → mirror registers → string check → only then any write); refuse unknown controller strings; keep the SMBus mutex discipline from [smbus-dram.md](smbus-dram.md).
