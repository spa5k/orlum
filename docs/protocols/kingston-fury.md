# Kingston FURY protocol notes

Kingston FURY is Kingston Technology's memory brand (the gaming line formerly sold as HyperX DRAM; HyperX peripherals moved to HP but the DRAM line stayed with Kingston and was rebranded FURY in 2022). There is exactly one product family that matters for Lightsmith: **RGB DDR4/DDR5 UDIMMs** (FURY Beast RGB, Renegade RGB, and their White editions, plus the older HyperX Fury RGB / Predator RGB DDR4), which are controlled over **SMBus/I²C**, not USB. There are two distinct protocol generations: the legacy HyperX-era DDR4 controller (one shared RGB controller per module *set* at SMBus address `0x27`, 5 LEDs per DIMM) and the modern FURY generation (an RGB controller per DIMM at address `0x58`+slot for DDR4 and `0x60`+slot for DDR5, 10 LEDs per DDR4 DIMM and 12 per DDR5 DIMM, identified by the ASCII signature "FURY" in its register space). Both are well documented in OpenRGB and both need an SMBus transport (on Windows: a kernel driver such as PawnIO, or an installed I²C driver - Lightsmith has no SMBus access today), which makes DRAM a poor first target despite the protocols themselves being simple: register writes only, no checksums, no flash writes (RGB registers are volatile and reset on power-off), with 10 ms inter-transaction delays.

## Sources

OpenRGB, https://gitlab.com/CalcProgrammer1/OpenRGB - all files used are from a read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB`. **Licence check (first 15 lines of every file used): every file below carries `SPDX-License-Identifier: GPL-2.0-or-later`**; no GPL-2.0-only or untagged file was used.

- `Controllers/KingstonFuryDRAMController/KingstonFuryDRAMController.h` and `.cpp` - FURY-generation register map, transaction/apply registers, per-slot addressing, read/write retry and caching behaviour.
- `Controllers/KingstonFuryDRAMController/KingstonFuryDRAMControllerDetect.cpp` - DDR4/DDR5 base addresses, "FURY" signature probe, model codes, DDR5 SPD variant/model offsets, SMBus registration for JEDEC Kingston ids.
- `Controllers/KingstonFuryDRAMController/RGBController_KingstonFuryDRAM.cpp` and `.h` - mode table (Direct 0x10 etc.), LED counts per DIMM, exact write sequence per mode and for direct colour.
- `Controllers/HyperXDRAMController/HyperXDRAMController.h` and `.cpp` - legacy HyperX DDR4 register map (per-slot LED colour/brightness registers, effect timers, apply register, mode encodings).
- `Controllers/HyperXDRAMController/HyperXDRAMControllerDetect.cpp` - legacy controller at 0x27, Fury-vs-Predator SPD discrimination.
- `Controllers/HyperXDRAMController/RGBController_HyperXDRAM.cpp` and `RGBController_HyperXDRAM.h` - legacy mode table and slot base addresses.
- `SPDAccessor/SPDCommon.h` - JEDEC identifier values used for Kingston (`JEDEC_KINGSTON = 0x0117`, `JEDEC_KINGSTON_2 = 0x300F`, `JEDEC_KINGSTON_3 = 0x3011`).

Context for SMBus access on Windows: OpenRGB's SMBus access strategy (kernel driver / PawnIO on Windows, `i2c-i801`/`i2c-piix4` + SPD page switching on Linux) - referenced as background from the same repository; no other projects were needed for this brand.

## Device table

There are no USB ids in this family - devices are found on the SMBus by JEDEC SPD vendor id and by probing the RGB controller registers. "Addr" is the SMBus address of the RGB controller.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Kingston FURY Beast RGB DDR4 | dram | SMBus, JEDEC Kingston, addr 0x58+slot | SMBus write-byte/read-word | FURY DDR4 (model 0x23) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY Beast White RGB DDR4 | dram | SMBus, JEDEC Kingston, addr 0x58+slot | SMBus write-byte/read-word | FURY DDR4 (model 0x21) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY Beast RGB DDR5 | dram | SMBus, JEDEC Kingston, addr 0x60+slot | SMBus write-byte/read-word | FURY DDR5 (variant 1, model 0x10) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY Renegade RGB DDR5 | dram | SMBus, JEDEC Kingston, addr 0x60+slot | SMBus write-byte/read-word | FURY DDR5 (variant 0, model 0x11) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY Beast White RGB DDR5 | dram | SMBus, JEDEC Kingston, addr 0x60+slot | SMBus write-byte/read-word | FURY DDR5 (variants 2/3, model 0x12) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY Beast 2 RGB DDR5 (newer rev) | dram | SMBus, JEDEC Kingston, addr 0x60+slot | SMBus write-byte/read-word | FURY DDR5 (model 0x15; variants 0-3) | OpenRGB KingstonFuryDRAMController |
| Kingston FURY (unspecified new gen, model 0x13) | dram | SMBus, JEDEC Kingston, addr 0x60+slot | SMBus write-byte/read-word | FURY DDR5 (model 0x13, accepted by detector) | OpenRGB KingstonFuryDRAMController |
| HyperX Fury RGB DDR4 | dram | SMBus (JEDEC Kingston SPD), controller addr 0x27 | SMBus write-byte | legacy HyperX DDR4 set | OpenRGB HyperXDRAMController |
| HyperX Predator RGB DDR4 | dram | SMBus (JEDEC Kingston SPD), controller addr 0x27 | SMBus write-byte | legacy HyperX DDR4 set | OpenRGB HyperXDRAMController |

Note: DDR5 Limited Edition (SPD variant `0x14`) and "v2" (variant `0x20`) modules use a different effect API and are *not* supported by the OpenRGB driver - excluded here as well.

## Protocol families

### 1. FURY DDR4/DDR5 RGB - per-DIMM controller (Beast / Renegade RGB, DDR4 and DDR5)

Transport: **SMBus** (I²C at 100 kHz), two primitives only: SMBus *write byte* (write byte to register) and SMBus *read word* (reads two bytes starting at the register; the high byte of the word is the value of register+1). **No checksums/CRCs, no packet framing.** Access requirement: an SMBus bus driver with DDR5 SPD page handling; on Windows this means a kernel-side helper (PawnIO is the common solution) - HID/USB tooling does not apply.

**Addresses**: DDR4 RGB DIMMs occupy SMBus addresses `0x58` + slot index; DDR5 RGB DIMMs occupy `0x60` + slot index. (DDR5 SPD itself lives at `0x50`+slot in the normal SPD page; the FURY RGB controller sits in a second address range that only some chipsets/I²C drivers route.) Slots present are determined from the SPD enumeration, then confirmed by probing the controller.

**Delay discipline**: sleep 10 ms around transactions (OpenRGB delays once per group of per-slot writes, and retries failed reads/writes up to 5 times with growing backoff: 3 × retry × 10 ms).

**Transaction framing** (the only "sequence" concept the controller has): write register `0x08` (APPLY) = `0x53` ('S') to begin a transaction, perform register reads/writes, then write `0x08` = `0x44` ('D') to end/apply. Detection transactions and every colour/mode update use this wrapper.

**Detection** (OpenRGB; **not read-only**: the begin is a write): begin transaction (a write of `0x53` to register `0x08` at an address not yet identified), read words at registers 1-4; the high bytes spell the ASCII string `FURY` (0x46 0x55 0x52 0x59). Then read the model code at register `0x06`. Whether the signature is also readable without the begin write is not documented; Lightsmith only accepts modules that show it on plain reads and records the raw words for the rest. DDR5 modules can be pre-filtered from the SPD's manufacturer block (offsets `0x243`/`0x244`, i.e. SPD base `0x22B` + `0x18`/`0x19`): variant byte 0 = Renegade, 1 = Beast, 2 = Renegade White, 3 = Beast White, with accepted model codes below. If SPD identification fails, the signature probe alone decides.

**Register map** (identical layout for DDR4 and DDR5 generations; per-DIMM):

| Register | Name | Meaning |
| --- | --- | --- |
| 0x01-0x04 | signature | ASCII "FURY" (read; high byte of each word) |
| 0x06 | MODEL | model code, see table below |
| 0x08 | APPLY | `0x53` begin transaction, `0x44` end/apply |
| 0x09 | MODE | effect mode value |
| 0x0B | INDEX | physical slot index (0-3), written in decreasing slot order by the vendor app |
| 0x0C | DIRECTION | 1 bottom-to-top, 2 top-to-bottom (per stick; some modes alternate) |
| 0x0D | DELAY | mode delay parameter |
| 0x0E | SPEED | mode speed, **inverted** (0 = fastest, 60 = slowest; some modes use other ranges) |
| 0x12/0x13 | DYNAMIC_HOLD_A/B | Dynamic mode hold times |
| 0x14/0x15 | DYNAMIC_FADE_A/B | Dynamic mode fade times |
| 0x16-0x19 | BREATH ramps | breath min→mid, mid→max, max→mid, mid→min times |
| 0x1A | BREATH_MIN_HOLD | breath hold at minimum |
| 0x1B-0x1D | BREATH brightness | max/mid/min brightness steps |
| 0x20 | BRIGHTNESS | global brightness 0-100 |
| 0x23-0x25 | BG RGB | background colour (red, green, blue) used by multi-colour modes |
| 0x26 | LENGTH | effect run length (e.g. rain 3, firework 7) |
| 0x27 | NUM_SLOTS | number of populated slots (hardware effects use at most 4) |
| 0x30 | NUM_COLORS | number of mode colours (1-10) |
| 0x31+ | MODE COLORS | 3 registers per colour: red `0x31+3i`, green `0x32+3i`, blue `0x33+3i` |
| 0x50+ | DIRECT COLORS | 3 registers per LED: red `0x50+3i`, green `0x51+3i`, blue `0x52+3i` (10 LEDs DDR4, 12 LEDs DDR5) |

**Mode values** (written to register 0x09; some modes share a low byte and differ in the upper byte):

| Value | Mode | Value | Mode |
| --- | --- | --- | --- |
| 0x00 | Static | 0x0106 | Rain |
| 0x01 | Rainbow | 0x0206 | Firework |
| 0x0101 | Spectrum | 0x07 | Voltage |
| 0x02 | Rhythm | 0x08 | Countdown |
| 0x03 | Breath (mode colours) | 0x09 | Flame |
| 0x04 | Dynamic | 0x0A | Twilight |
| 0x005 | Slide | 0x0B | Fury |
| 0x105 | Slither | 0x10 | **Direct** (per-LED) |
| 0x205 | Teleport | 0x11 | Prism |
| 0x305 | Wind | 0x13 | Breath (per-LED colours) |
| 0x006 | Comet | | |

**Static colour for the whole device** (per DIMM; repeat for each populated slot, one shared delay per group): begin (APPLY=`0x53`) → MODE `0x00` → DIRECTION `0x01` → DELAY `0x00` → SPEED `0x00` → NUM_COLORS `0x01` → colour R/G/B at `0x31/0x32/0x33` → BRIGHTNESS → NUM_SLOTS → apply (APPLY=`0x44`).

**Per-LED direct colours**: begin → MODE `0x10` → BRIGHTNESS → write all 30 (DDR4) or 36 (DDR5) direct colour registers `0x50`.. (R,G,B per LED, colour order RGB) → apply. Note OpenRGB's caching layer skips writes whose register already holds the value, and only sends APPLY if at least one write actually happened.

**Keep-alive**: none. Once applied, the controller runs the mode autonomously. **Flash/EEPROM**: none of these registers persist - RGB state resets when the module loses power; no save command exists in this protocol, which makes it safe by construction. **SMBus hazard note**: writes go to a live memory module's side-band controller; a wrong address (e.g. writing into SPD space, or into a DDR5 module device at `0x58`-`0x5F`) is the main risk. The begin/apply framing does not guard against it: the begin is itself a register write, so the address must be identified before it is sent.

Non-lighting features: none exposed by this controller (no temperature sensor, no SPD passthrough beyond the detection reads).

### 2. Legacy HyperX DDR4 RGB (Fury RGB / Predator RGB)

Transport: **SMBus write-byte only** (reads are not needed after detection). A single RGB controller at address **`0x27`** serves all populated DIMMs; each slot has its own register block. Detection: a plain SMBus read-byte at `0x27` must succeed, and the SPD of each populated slot is Kingston; SPD manufacturer byte distinguishes Fury (`0x01` at the checked offset) from Predator. DDR4 addresses are the standard SPD addresses; the controller itself is separate from SPD space.

**Slot register blocks** (slot n base: slot 0 `0x11`, slot 1 `0x41`, slot 2 `0x71`, slot 3 `0xA1`), 5 LEDs per DIMM:

| Offset from base | Meaning |
| --- | --- |
| +0x00 + 3i | LED i red |
| +0x01 + 3i | LED i green |
| +0x02 + 3i | LED i blue |
| +0x10 + 3i | LED i brightness (0-100) |

(i = 0..4, so LED colours occupy base+0x00..0x0F and brightness base+0x10..0x1C.) Colour order RGB, one register per channel, no checksum.

**Apply register `0xE1`**: write `0x01` before a group of writes, then `0x02` and `0x03` to apply (OpenRGB always writes both).

**Mode registers** (whole controller, not per slot):

| Register | Use |
| --- | --- |
| 0xE3 | "mode 1" - random-colour effects: `0x05` rainbow, `0x04` spectrum cycle |
| 0xE4 | "mode 2" - custom-colour effects: `0x09` static, `0x03` breathing, `0x02` bounce, `0x06` blink, `0x07` heartbeat, `0x08` comet |
| 0xE5 | "mode 3" - independent/direct: `0x21` |
| 0xD1/0xD2 | effect timer (speed, u16 big-endian across MSB/LSB) |
| 0xD3/0xD4 | effect on-time |
| 0xD5/0xD6 | change time |
| 0xD7/0xD8 | fade-in time |
| 0xD9/0xDA | fade-out time |
| 0xDB/0xDC | effect off-time |
| 0xEA/0xEB | delay time |
| 0xEC/0xED/0xEE | effect colour R/G/B (single-colour modes) |
| 0xDD | effect brightness (0-100) |

Speed values are u16 timer periods; OpenRGB maps its speed slider to e.g. 2000 (slow) down to 100 (fast) ms.

**Static colour**: APPLY `0x01` → mode register `0xE4` = `0x09` (static) → effect colour R/G/B at `0xEC/0xED/0xEE`, brightness `0xDD` = 100 → APPLY `0x02`, `0x03`.

**Per-LED direct**: APPLY `0x01` → `0xE5` = `0x21` (direct) → write per-slot colour/brightness registers for every populated slot → APPLY `0x02`, `0x03`. OpenRGB rewrites the whole frame each update (no partial writes, no keep-alive requirement).

**Flash/EEPROM**: none known - state is volatile. Non-lighting: none.

## Vendor software

Nothing was downloaded for this brand: Kingston's FURY CTRL utility is distributed as a Microsoft Store app (the direct-download attempt policy allowed only vendor-site installers or firmware updaters; kingston.com links FURY CTRL to the Store, and the HyperX NGENUITY packages downloaded for the HyperX notes do not contain FURY DRAM support - NGENUITY's device list covers peripherals only, with the legacy RAM-driver helper `otipci.dll`/`HyperXRamUtl` left over from the DDR3/DDR4-era HyperX RAM utility inside the 2.39.0.0 installer shell). Consequences for the notes: there is no inspectable vendor device database for FURY DRAM; the OpenRGB implementation is the sole protocol reference. No vendor DLL/SDK exists that a third-party program could load for FURY DRAM control - everything goes through raw SMBus.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| FURY DDR5 base address 0x60+slot, DDR4 0x58+slot | high | OpenRGB shipped detector, hardware-verified by its authors (geofbot/krysmanta) |
| "FURY" signature at registers 1-4, model code at 0x06 | high | OpenRGB shipped detector |
| Register map and begin/apply (`0x53`/`0x44`) transaction framing | high | OpenRGB shipped implementation |
| Mode value table incl. Direct 0x10 and upper-byte variants | medium-high | OpenRGB implementation; upper-byte distinctions (e.g. 0x005 vs 0x105) come from vendor-app captures described in the driver, not all individually re-verified |
| 10 LEDs per DDR4 DIMM, 12 per DDR5 DIMM | high | OpenRGB zone setup |
| Speed/direction semantics (inverted speed, alternating directions) | medium | Encoded in OpenRGB's per-mode write sequences; partly derived from vendor behaviour |
| DDR5 SPD variant/model offsets 0x243/0x244 and variant meanings | medium-high | Documented in OpenRGB detector comments; DDR5 SPD access varies per platform |
| Legacy HyperX DDR4 controller at 0x27, slot blocks, mode registers | high | OpenRGB shipped implementation (2019, long field-tested) |
| Legacy Fury-vs-Predator SPD discrimination | medium | OpenRGB detector logic; exact SPD offset semantics not re-checked against the SPD spec |
| JEDEC Kingston ids 0x0117 / 0x300F / 0x3011 | high | OpenRGB SPDCommon.h |
| RGB state is volatile (no flash writes in either generation) | high | Absence of any save register in both implementations; OpenRGB comments |
| FURY CTRL is Store-only (no vendor-site installer) | high | kingston.com support pages link to the Microsoft Store; no direct installer found on vendor domains |
| Windows SMBus access requires a kernel helper (PawnIO-style) | high | Standard OpenRGB/Windows I²C architecture; no user-mode SMBus API exists |

## Implementation recommendation

- **Not a protocol-pack candidate.** There are no HID report templates here; both generations are register-file drivers over SMBus. Lightsmith needs an SMBus access layer first (Windows: PawnIO kernel module or comparable; Linux: `i2c-dev` with DDR5 SPD page handling). Only after that exists do these drivers make sense, and they should then be real code: a `KingstonFuryDramDriver` (per-slot controller, transaction wrapper, register cache, 10 ms group delays, mode table, direct-mode frame writer) and optionally the legacy `HyperXDramDriver` (address `0x27`, per-slot register blocks).
- **Value/effort**: the FURY DDR5 generation is the currently sold product and the only one worth early effort; the legacy HyperX DDR4 driver is cheap to add afterwards (it is write-only and simpler) but serves only discontinued modules.
- **Safety**: both protocols are flash-free by construction, which fits Lightsmith's no-flash rule; the risk to manage is SMBus addressing (never write outside the RGB register file, always wrap writes in the begin/apply transaction, keep the 10 ms delays, and refuse to touch modules whose "FURY" signature probe failed). The begin write itself goes to the address before identification in OpenRGB, so it is not a safe probe.
- The DDR4/DDR5 detection paths should be read-only until the user explicitly enables DRAM control. OpenRGB's detection is not: it sends the begin write before reading the signature.
