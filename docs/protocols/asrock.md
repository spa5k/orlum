# ASRock protocol notes

ASRock (USB vendor id `26ce`, PCI subsystem vendor `1849`) has three lighting protocol worlds, all motherboard/GPU-side (ASRock does not make keyboards or mice). (1) **Polychrome USB** (`26ce:01a2` on motherboards, `26ce:01a6` on the DeskMini LED strip): 65-byte HID output reports with a leading zero byte; commands `0x11` (read per-zone config), `0x14` (read header config tables: per-zone LED counts, RG-swap bits, availability mask), `0x15` (write those tables), `0x10` (set zone mode/colour or, with zone `0xFF` and chunk types `0xE3`/`0xE4`, stream per-LED colours in 18+19-LED chunks), and a commit command `0x12` which **saves the whole state to flash - Lightsmith must never send it**. (2) **Polychrome SMBus v1 / v2 / ASR LED** (`0x6A` on the motherboard SMBus; firmware major version 2/3/1 respectively selects the generation): a small register protocol where the mode register `0x30` doubles as the data register (write the mode id to `0x30`, then write the 3-4 colour bytes to register *address = mode id*), with a 6-byte zone-size table at `0x33` and an ARGB bitstream-reverse bit at `0x35`; ASR LED is the reduced 1.x predecessor. All of these need an SMBus backend. (3) **ASRock GPU SMBus** (`0x36` on the graphics card's own I2C bus, located by PCI subsystem ids): a 12-byte I2C block protocol with commands `0x14` (read channel bitmap and LED counts), `0x10` (per-channel mode/colour/speed/brightness) and `0x12` (**save to flash - avoid**). Best first implementations for Lightsmith: Polychrome USB (single PID, well-documented zone model, direct mode without keep-alives), then the ASRock GPU SMBus (simple block protocol), then Polychrome SMBus v1/v2 and ASR LED (needs SMBus and per-generation quirks).

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`); every file listed below was checked for its SPDX tag in the first 15 lines - **all are `GPL-2.0-or-later`**, so Lightsmith may port from them:

- `Controllers/ASRockPolychromeUSBController/ASRockPolychromeUSBController.h` / `.cpp` - `SPDX-License-Identifier: GPL-2.0-or-later` (all USB commands, zone ids, LED-count table, RG-swap, chunked direct mode, commit)
- `Controllers/ASRockPolychromeUSBController/ASRockPolychromeUSBControllerDetect.cpp` - `GPL-2.0-or-later` (VID `26ce`, PIDs `01a2`/`01a6`)
- `Controllers/ASRockPolychromeUSBController/RGBController_ASRockPolychromeUSB.cpp` - `GPL-2.0-or-later` (mode list and speed range)
- `Controllers/ASRockSMBusController/ASRockPolychromeV1SMBusController.h` / `.cpp` - `GPL-2.0-or-later` (v1 registers, mode values, per-mode data sizes, speed constants, zone-size table)
- `Controllers/ASRockSMBusController/ASRockPolychromeV2SMBusController.h` / `.cpp` - `GPL-2.0-or-later` (v2 registers, per-LED addressing, colour register `0x34`)
- `Controllers/ASRockSMBusController/ASRockASRRGBSMBusController.h` / `.cpp` - `GPL-2.0-or-later` (ASR LED 1.x registers and modes)
- `Controllers/ASRockSMBusController/ASRockSMBusControllerDetect.cpp` - `GPL-2.0-or-later` (SMBus address `0x6A`, firmware-major generation dispatch 1/2/3)
- `Controllers/ASRockSMBusController/ASRockGPUSMBusController.h` / `.cpp` - `GPL-2.0-or-later` (GPU SMBus block protocol, channel ids, save command `0x12`)
- `Controllers/ASRockSMBusController/ASRockGPUSMBusController/ASRockGPUSMBusControllerDetect.cpp` - `GPL-2.0-or-later` (PCI subsystem table for GPU detection)
- `pci_ids/pci_ids.h` - subvendor/dev ids (`ASROCK_SUB_VEN 0x1849`, `AMD_NAVI31_DEV 0x744C`, `AMD_NAVI48_DEV 0x7550`, `AMD_NAVI44_DEV 0x7590`, `INTEL_ARC_B580_DEV 0xE20B`)
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

Vendor software (static inspection only, never executed):

- `PolychromeRGB(v2.0.145).zip` (100,757,916 bytes) from the ASRock Polychrome RGB page - details in the Vendor software section.

## Device table

Kind values follow the Lightsmith device-kind table. ASRock's lighting controllers are all motherboard- or GPU-side; the USB controller PID covers entire board generations, not single models (boards are distinguished at run time by DMI board name; the vendor software's `Model\<hash>\Model.xml` files map model hashes to channel lists). SMBus rows have no USB VID:PID; they are located by I2C address and PCI ids, which are shown instead.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASRock Polychrome USB motherboard controller (most Z490/B550/Z690/Z790/A520/X570/TRX40/X299 boards and later) | motherboard | 26ce:01a2 | HID output | Polychrome USB | OpenRGB ASRockPolychromeUSBControllerDetect |
| ASRock DeskMini addressable LED strip controller | led_strip | 26ce:01a6 | HID output | Polychrome USB | OpenRGB ASRockPolychromeUSBControllerDetect |
| ASRock ASR RGB motherboard controller (firmware 1.x generation) | motherboard | n/a (SMBus addr `0x6a`) | SMBus | Polychrome SMBus / ASR LED | OpenRGB ASRockSMBusControllerDetect |
| ASRock Polychrome SMBus v1 motherboard controller (firmware 2.x generation) | motherboard | n/a (SMBus addr `0x6a`) | SMBus | Polychrome SMBus v1 | OpenRGB ASRockSMBusControllerDetect |
| ASRock Polychrome SMBus v2 motherboard controller (firmware 3.x generation) | motherboard | n/a (SMBus addr `0x6a`) | SMBus | Polychrome SMBus v2 | OpenRGB ASRockSMBusControllerDetect |
| ASRock Radeon RX 7900 XTX Phantom Gaming | gpu | PCI `1002:744c` subsys `1849:5304` | SMBus (GPU I2C, addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 7900 XTX Taichi 24GB OC | gpu | PCI `1002:744c` subsys `1849:5305` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 7900 XTX Taichi White 24GB OC | gpu | PCI `1002:744c` subsys `1849:5302` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 7900 XT Phantom Gaming 20GB OC | gpu | PCI `1002:744c` subsys `1849:5308` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 9070 XT Steel Legend | gpu | PCI `1002:7550` subsys `1849:5403` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 9070 XT Steel Legend Dark | gpu | PCI `1002:7550` subsys `1849:5414` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 9070 XT Taichi 16GB OC | gpu | PCI `1002:7550` subsys `1849:5401` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Radeon RX 9060 XT Steel Legend | gpu | PCI `1002:7590` subsys `1849:5407` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock Intel Arc B580 Steel Legend 12GB OC | gpu | PCI `8086:e20b` subsys `1849:6020` | SMBus (addr `0x36`) | ASRock GPU SMBus | OpenRGB ASRockGPUSMBusControllerDetect |
| ASRock PG Radeon RX 5700 XT Taichi / PG / PGD, RX 6800/6900 family, RX 580 PGU, Arc A770 (firmware-update targets listed in the vendor tool; older GPU RGB generations) | gpu | PCI subsystem `1849:51xx`-`1849:60xx` | SMBus | ASRock GPU SMBus (older firmware) | vendor `UpdateFW.ini` (subsys table only) |

The vendor `UpdateFW.ini` additionally lists many subsystem ids in the form `0x<subsys><subven>` (e.g. `0x53011849` = RX 7900 XTX Aqua, `0x60011849` = Arc A770) - those are firmware-check entries, not proof of an OpenRGB-compatible RGB controller, so they are not separate device rows here.

## Protocol families

### 1. Polychrome USB (`26ce:01a2` motherboards, `26ce:01a6` DeskMini)

Transport: HID **output reports**, 65 bytes total, **no report id** (first byte is a leading `0x00` padding byte; all offsets below are absolute into the 65-byte buffer). Each write is followed by a 64-byte input read (the reply). No usage-page filter is required for detection.

| Offset | Meaning |
| --- | --- |
| 0x00 | Padding, always `0x00` |
| 0x01 | Command |
| 0x02 | Config id (for header-config commands) or `0x00` |
| 0x03 | Zone id / config selector / `0xFF` |
| 0x04 | Command data |
| 0x05.. | Command data |

Commands:

| Command | Meaning |
| --- | --- |
| `0xA4` | Init (defined by the vendor stack; the OpenRGB driver does not need to send it) |
| `0x10` | Set zone: mode/colour for one zone, or chunked per-LED stream (zone `0xFF`) |
| `0x11` | Read zone config: current mode/colour/speed of one zone. Reply: `[0x03]=zone [0x04]=mode [0x05..0x07]=colour [0x08]=speed`; a mode of `0xE2` (Chroma) or `0xE3` (per-LED) or `>= 0x0F` is reported back as direct |
| `0x14` | Read header config table: `[0x03]` = table id |
| `0x15` | Write header config table: `[0x03]` = table id, data from `[0x04]` |
| `0x12` | **Commit - saves all writes to the device, survives power-up. Lightsmith must never send it.** |

**Header config tables** (read via `0x14`, written via `0x15`):

| Table id | Content |
| --- | --- |
| `0x02` | Per-zone LED counts, 8 bytes in zone order (RGB1, RGB2, ARGB1, ARGB2, PCH, IO cover, PCB, audio/ARGB3). Value `0x1E` = zone not present. ARGB zones can be resized up to `0x64` (100) LEDs |
| `0x03` | RG-swap bitfield, 1 byte: bit n = swap R and G on zone n (bits 4/5/6 = PCH/IO cover/PCB defaults on some boards) |
| `0x01` | Availability bitmask, 1 byte: bit n set = zone n present |

Zone ids:

| Zone | Meaning | Type |
| --- | --- | --- |
| `0x00` | RGB LED header 1 (12 V) | fixed colour (1 LED) |
| `0x01` | RGB LED header 2 (12 V) | fixed |
| `0x02` | Addressable header 1 (3-pin, up to 100 LEDs) | addressable |
| `0x03` | Addressable header 2 | addressable |
| `0x04` | PCH / chipset heatsink LEDs | fixed |
| `0x05` | IO cover LEDs | fixed |
| `0x06` | PCB LEDs | fixed |
| `0x07` | Audio LEDs or third addressable header (board-dependent) | board-dependent |

**Set zone mode/colour** (`0x10`, single zone):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x10` |
| 0x03 | Zone id | `0x00`-`0x07` |
| 0x04 | Mode | see mode table |
| 0x05..0x07 | Colour | **G,R,B byte order** by default (RG-swap enabled per zone flips the wire interpretation to R,G,B) |
| 0x08 | Speed | `0xFF` slowest ... `0x00` fastest (`0xE0` = vendor default) |
| 0x09 | `0xFF` | |
| 0x10 | All-zone flag | `0x00`/`0x01` |

**Per-LED direct stream** (`0x10` with zone `0xFF` and chunk types) - the packet family the brief asks for:

Chunk 1 (initial):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x10` |
| 0x03 | Zone | `0xFF` (all zones, single combined stream) |
| 0x04 | Chunk type | `0xE3` (initial chunk) |
| 0x07 | `0xFF` | |
| 0x09..0x3E | Colour bytes | capacity 54 bytes = **18 LEDs x 3** |
| 0x40 | Terminator | `0x65` |

Continuation chunks (repeat as needed):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x10` |
| 0x03 | Zone | `0xFF` |
| 0x04 | Chunk type | `0xE4` (send chunk) |
| 0x05..0x3D | Colour bytes | capacity 57 bytes = **19 LEDs x 3** |
| 0x40 | Terminator | `0x65` |

The LED array is the concatenation of all present zones' LEDs in zone order, padded to `(max_led_count + 8) * 3` bytes. Colour byte order follows the RG-swap state (G,R,B when swap is off - the OpenRGB driver disables RG-swap on init because leaving it enabled causes a visible flash on every update). Each chunk write is followed by reading the 64-byte reply. No checksum. No keep-alive. Direct mode is volatile.

**SAVE TO FLASH: command `0x12`** (commit) persists mode/colour/config writes across power cycles. The vendor app calls it; Lightsmith must never. Writing the LED-count table (`0x15` table `0x02`) is also a configuration write - avoid resizing zones unless the user explicitly asks.

Modes (Polychrome USB):

| Mode | Meaning |
| --- | --- |
| `0x00` | Off |
| `0x01` | Static |
| `0x02` | Breathing |
| `0x03` | Strobe |
| `0x04` | Spectrum cycle (color cycle) |
| `0x05` | Random |
| `0x06` | Music |
| `0x07` | Wave |
| `0x08` | Spring |
| `0x09` | Stack |
| `0x0A` | Cram |
| `0x0B` | Scan |
| `0x0C` | Neon |
| `0x0D` | Water |
| `0x0E` | Rainbow |
| `0x0F` | Direct / Chroma-connect |

Speed range: `0x00` fastest - `0xFF` slowest (inverted relative to most vendors).

### 2. Polychrome SMBus v1 / v2 and ASR LED (motherboard SMBus `0x6A`)

Transport: SMBus **block reads/writes** (`i2c_smbus_read_block_data` / `write_block_data`); needs an SMBus backend on Windows. Detection: probe with an SMBus quick write at `0x6A` on a motherboard SMBus whose PCI subsystem vendor is `1849`, then read the 2-byte firmware version block at register `0x00`: the **major byte selects the generation** - `1.x` = ASR LED, `2.x` = Polychrome v1, `3.x` = Polychrome v2 (minor byte = release).

Common registers:

| Register | Meaning |
| --- | --- |
| `0x00` | Firmware version, block of 2 bytes (major.minor) |
| `0x30` | Mode register - also the **data register selector** (see below) |
| `0x31` | Zone/LED select |
| `0x33` | Zone-size configuration, 6 bytes (v1: zones 1-5 + addressable; v2: same layout) |
| `0x35` | ARGB bitstream colour-order reverse (write `0x01` = GRB, `0x00` = RGB) |

Polychrome v1 extras: `0x32` = "set all" register (write `0x00` before reconfiguring a zone).
Polychrome v2 extras: `0x32` = additional LED count, `0x34` = colour register (R,G,B + trailing speed byte).

**The quirky core rule of this family:** after selecting a mode (write the mode value to `0x30`), that same numeric value becomes the *data register address*: writing 3 or 4 bytes to SMBus register address `mode` writes the colour/speed payload for that mode. Zone (v1) or LED (v2) selection happens first via `0x31`.

Zones (both generations, 6 entries): `0x00` RGB header 1, `0x01` RGB header 2, `0x02` PCH, `0x03` IO cover, `0x04` audio, `0x05` addressable header (max `0x64` = 100 LEDs). v2 names entries 2/3 as audio/PCH variants. Addressable sizes are set by writing the 6-byte table to `0x33`.

Polychrome v1 modes and payload sizes (payload written to register address = mode value, after selecting the zone at `0x31`):

| Mode | Meaning | Payload |
| --- | --- | --- |
| `0x10` | Off | none |
| `0x11` | Static | 3 bytes R,G,B |
| `0x12` | Breathing | 4 bytes R,G,B,speed |
| `0x13` | Strobe | 4 bytes R,G,B,speed |
| `0x14` | Spectrum cycle | 4 bytes (speed in byte 3) |
| `0x15` | Random | 1 byte speed |
| `0x17` | Music | 3 bytes |
| `0x18` | Wave | 1 byte speed |
| `0x19` | Spring | 4 bytes |
| `0x1A` | Meteor | 4 bytes |
| `0x1B` | Stack | 4 bytes |
| `0x1C` | Cram | 4 bytes |
| `0x1D` | Scan | 4 bytes |
| `0x1E` | Neon | 4 bytes |
| `0x1F` | Water | 4 bytes |
| `0x20` | Rainbow | 1 byte speed |

v1 speed values are per-mode (e.g. breathing: `0x02` fast - `0x0A` slow; strobe/cycle/random: `0x05` fast - `0xA0` slow; wave: `0x01`-`0x06`; rainbow: `0x01`-`0x12`). ~1 ms delay between SMBus operations.

Polychrome v2 modes:

| Mode | Meaning | Payload |
| --- | --- | --- |
| `0x10` | Off | none |
| `0x11` | Static | none (colour via `0x34`) |
| `0x12` | Breathing | speed to register `0x12` |
| `0x13` | Strobe | speed to register `0x13` |
| `0x14` | Spectrum cycle | speed to register `0x14` |
| `0x15` | Random | speed to register `0x15` |
| `0x17` | Wave | speed to register `0x17` |
| `0x18` | Spring | speed to register `0x18` |
| `0x19` | Stack | speed to register `0x19` |
| `0x1A` | Cram | speed to register `0x1A` |
| `0x1B` | Scan | speed to register `0x1B` |
| `0x1C` | Neon | speed to register `0x1C` |
| `0x1D` | Water | speed to register `0x1D` |
| `0x1E` | Rainbow | speed to register `0x1E` |

v2 colour write: select the LED index at `0x31`, then write 4 bytes R,G,B,speed to `0x34` (the firmware always uses this fixed colour register). Setting a mode writes `0x00` to `0x32` (LED count 0 = single LED) first. v2 speed ranges are per-mode as well (e.g. breathing `0x02`-`0x0A`, strobe/random `0x05`-`0xA0`, cycle `0x0A`-`0xA0`, wave `0x01`-`0x06`, spring/stack/cram/scan/neon/water `0x02`-`0x20`, rainbow `0x02`-`0x12`).

ASR LED (firmware 1.x): reduced register set `0x00` (version), `0x30` (mode), `0x31` (LED select). Modes: `0x10` off, `0x11` static, `0x12` breathing, `0x13` strobe, `0x14` spectrum cycle, `0x15` random, `0x17` music, `0x18` wave. Payloads like v1: static/music 3 bytes R,G,B; breathing/strobe/cycle 4 bytes R,G,B,speed; random/wave 1 byte speed. Speed: `0x00` fastest - `0x05` slowest (default `0x03`).

Colour byte order: **R,G,B** on all three SMBus generations (the `0x35` register reverses the *ARGB header bitstream*, not the protocol bytes). Sequences:

- *(a) One static colour:* v1 - write `0x00` to `0x32`, zone to `0x31`, mode `0x11` to `0x30`, then R,G,B to register address `0x11`. v2 - mode `0x11` to `0x30`, `0x00` to `0x32`, LED to `0x31`, R,G,B,speed to `0x34`. ASR LED - mode `0x11` to `0x30`, LED to `0x31`, R,G,B to address `0x11`.
- *(b) Per-LED direct:* v2 supports per-LED addressing - iterate LED indices at `0x31` writing 4 bytes to `0x34` with mode `0x11`. v1 and ASR LED are zone-addressed only (one colour per zone). There is no per-LED addressable-header streaming over SMBus - use the USB controller for that.

Checksums: none (SMBus PEC not used). Keep-alive: none. SAVE TO FLASH: no explicit save register is documented for this family; persistence behaviour of the mode/colour writes is not fully characterised - treat zone-size writes (`0x33`) as potentially persistent configuration and leave them alone.

### 3. ASRock GPU SMBus (`0x36` on the GPU's own I2C bus)

Transport: raw I2C (not SMBus byte/word commands) on the graphics card's I2C adapter: **block write** of a fixed 12-byte packet `[command, 0x00, subcommand, data[0..8]]`, then, for reads, an **I2C block read**. Detection: PCI vendor + subsystem match (vendor `1002`/`8086`, subsystem vendor `1849`) and the GPU's own RGB bus (never the DDC bus of a connected monitor).

| Command | Meaning |
| --- | --- |
| `0x14` sub `0x01` | Read enabled channels; reply bytes 4-5 = 16-bit channel bitmap (sleep 20 ms between write and read) |
| `0x14` sub `0x02` | Read per-channel LED counts; reply byte `4 + i` = LED count of channel i |
| `0x10` sub = channel | Set channel config; 8 data bytes: `[mode, R, G, B, speed, brightness, 0x00, 0x1A]` |
| `0x12` | **Commit configuration to flash - Lightsmith must never send it** |

Channels: `0x03` = ARGB header on the card's backplate, `0x06` = top-side accent, `0x07` = fan hub (names from the vendor stack); other bitmap bits are board-specific.

Modes (Polychrome v2 values minus `0x10`): `0x00` off, `0x01` static, `0x02` breathing, `0x03` strobe, `0x05` random, `0x07` wave, `0x08` spring, `0x09` stack, `0x0A` cram, `0x0B` scan, `0x0C` neon, `0x0D` water, `0x0E` rainbow, `0x0F` rainbow wave, `0x11` **direct** (single colour applied to all channels atomically - the MCU streams it out without flicker; the channel byte is ignored in this mode).

Speed: `0x00` fastest - `0xFF` slowest (default `0x80`). Brightness: `0x00`-`0xFF` (default/max `0xFF`). Colour byte order: **R,G,B**.

Sequences:

- *(a) One static colour:* write `0x10` for channel 3 with `[0x01, R, G, B, 0x80, 0xFF, 0x00, 0x1A]`, repeat for other channels if desired; sleep 5 ms after each write.
- *(b) Per-LED direct:* this protocol is channel-addressed, not per-LED - direct mode (`0x11`) sets every channel to one colour; per-LED granularity would require the vendor per-LED scheme that is not exposed here. Write, then sleep 20 ms (the MCU needs ~19 ms to output the frame; further writes fail until done).

Checksums: none. Keep-alive: none. SAVE TO FLASH: command `0x12` - avoid.

### 4. Firmware-update tooling (context, not a lighting interface)

The Polychrome USB controller is a Nuvoton NuMicro MCU (`nu51_*` firmware images ship inside the vendor software). ASRock's `AsrISP.exe` updates it over the USB HID interface: invocations recorded as printable strings use `/ID 0x26CE01A2` and `/CMD` byte sequences that mirror the SMBus command space (`0x00 0x10 ...` writes, `0x00 0x12 ...` commit-style). A companion driver `AsrNfDrv` (INF hardware id `ADR_0X0036`, installed via devcon) exposes the Nuvoton I2C controller. This is firmware flashing - out of scope for Lightsmith and dangerous; documented here only so the USB traffic is recognisable if a user has the updater running.

## Vendor software

What was downloaded (static inspection only; nothing was executed or installed):

| File | Size | Source | Packaging |
| --- | --- | --- | --- |
| `PolychromeRGB(v2.0.145).zip` | 100,757,916 bytes | ASRock Polychrome RGB download page | ZIP containing `AsrPolychromeRGBSetup(v2.0.145).exe` (100,757,504 bytes), an Inno Setup installer, unpacked with innoextract |

Contents of the unpacked `app\` folder (device-relevant data only):

- `Bin\AsrPolychromeRGB.exe` (14,567,664 bytes) - the main application. Printable strings include the USB id `0x26CE01A2`, model names (`B550 Taichi`, `Z490 Phantom Gaming 4` etc.) and the AsrISP invocation fragments.
- `Conf\AsrPolychromeRGB.xml` (18,893 bytes) - the device/mode database: firmware thresholds (`Firmware1 check=0x010A file=nu51_1.10`, `Firmware2 0x0207 nu51_2.07`, `Firmware3 0x0304 nu51_3.04` - the same 1.x/2.x/3.x generation scheme as the SMBus major version), per-`Type` component mode tables (Type 1 motherboard, 2 DRAM, 3 AIO/fan, 4 monitor, 5 case, 6 GPU, 7 keyboard-class OEM), `UsbHeader` channels 0-6 with persisted mode/colour, an `AURA` section (mode `0x12` etc.) used for Aura-compatible DRAM control, plus OEM integration toggles (`RazerChroma`, `iBUYPOWER`, `CyberPower`).
- `Model\ModelConf.xml` + `Model\<hash>\Model.xml` - per-board channel maps: each model hash lists channels as `ChannelId` → name (e.g. `RGB LED Header`, `RGB LED Header 2`, `Chipset Heatsink`, `Addressable`) plus flags like `Three5VStrip`. The hashes match the `*.dat` names used by `ASRISP\UpdateFW.ini` (`[MB_Support]` section).
- `ASRISP\` - Nuvoton ISP toolkit: `AsrISP.exe`, `asrspb.dll`, APROM/LDROM firmware images (`APROM_MB_*.bin`, `APROM_VGA_*.bin`), per-model `*.dat` descriptors, `UpdateFW.ini` (VGA `0X<subsys>1849` check table + MB support list), `ModelConfig.ini` (per-model channel data: `MBSwap = 0x1C`, `ActiveCH = 0x5F`, `CHController = 1,1,80,80,5,0,4,0` - i.e. per-channel LED counts for the 8 USB zones), `wICPFLASHADSBv2.exe` (Nuvoton ICP flasher), `nfi2c.cmd` + `AsrNfDrv\` (I2C controller driver installed via devcon).
- `Bin\MsIo64.dll` / `MsIo32.dll` + `MsIo64.sys` / `MsIo32.sys` (plus `*_Galax`/`*_UH` variants) - kernel-access helper. Exports: `InitializeSMB`, `ShutdownSMB`, `GetSMBAddress`, `RGBI2CMode`, `SetRGB`, `SetPattern`, `InstallMsIoDriver`, `RemoveMsIoDriver`, `GetPortVal`/`SetPortVal`, `MapPhysToLin`, `CheckSPD`. This is how the vendor app reaches the motherboard SMBus without an OEM bus driver; the same pattern as the MSI "MsIo" driver lineage.
- `Bin\LedCtrl.dll` (44,920 bytes) - GPU LED helper with exports `Initialize`, `SetLed`, `Breathing`, `Pulse`, `Rainbow`, `StaticOff`, `Save`, `GetGpuCount`.
- `HAL\` - ASRock ships ASUS AAC compatibility HALs (`AacSetupAURA.exe`, `AacSetupAURA2.exe`, `AacSetupAURA42.exe`, `AacSetupAIO.exe`, `AacSetupM2.exe`, ...) plus third-party DRAM HALs (G.Skill, Geil, ADATA, Apacer, KingMax, Klevv, Team): Polychrome can drive Aura-compatible DRAM and devices through the same AAC stack ASUS uses.
- `ChromaCore\` - optional Razer Chroma SDK installers (v2.12.2 / Broadcast SDK) for the Chroma sync feature (disabled by default in the Conf XML).

Loadable vendor DLLs a third-party program could call at run time: `MsIo64.dll` (SMBus/port access; requires its kernel driver, elevation, undocumented), `LedCtrl.dll` (simple GPU LED functions; undocumented, no licence terms found), `Phison.dll`/`pcie_dll_x86.dll` (SSD vendor tooling, out of scope). No redistributable SDK with licence terms was found in the package - unlike ASUS, ASRock publishes no third-party SDK, so direct protocol implementations are the only clean path for Lightsmith.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Polychrome USB command set (`0x10`/`0x11`/`0x14`/`0x15`/`0x12`, chunks `0xE3`/`0xE4`) and zone ids | high | Explicit and mature in the OpenRGB driver (GPL-2.0-or-later), field-tested across many boards |
| G,R,B wire order and RG-swap semantics | medium-high | Explicit in the driver but easy to misread; behaviour confirmed only against the OpenRGB implementation |
| LED-count table layout and `0x1E` "absent" marker | high | Explicit in the driver, matches vendor `ModelConfig.ini` channel counts |
| Commit `0x12` saves to flash | medium-high | Driver comment states it explicitly ("will keep after powerup"); not independently tested |
| Polychrome SMBus generation dispatch by firmware major (1=ASR, 2=v1, 3=v2) | high | Explicit in the OpenRGB detector; matches vendor firmware thresholds `0x010A`/`0x0207`/`0x0304` |
| "Mode value doubles as data register address" behaviour (v1/ASR) | medium | The OpenRGB driver uses it consistently, but it is unusual and only verified through that implementation |
| v2 per-LED addressing via `0x31`/`0x34` | high | Explicit in `ASRockPolychromeV2SMBusController.cpp` |
| GPU SMBus 12-byte block protocol and channel ids | medium-high | Ported by OpenRGB from the SignalRGB plugin; few GPUs tested |
| GPU `0x12` saves to flash | medium | Explicit code comment, not tested on hardware |
| SMBus address `0x6A`, GPU address `0x36` | high | Explicit constants in the detectors |
| ASRock ships ASUS AAC HALs in Polychrome | high | Verified by direct inspection of the extracted installer |
| Vendor firmware-update command semantics (`AsrISP /CMD` bytes) | low | Read from printable strings only; not a lighting interface |

Nothing in this file has been tested on hardware by Lightsmith.

## Implementation recommendation

- **Generic data-driven HID pack:** Polychrome USB is a strong candidate for Lightsmith's template-driven driver: all commands are fixed 65-byte output reports with fields at fixed offsets, no checksum, no keep-alive. Templates needed: `0x10` zone set (zone/mode/G-R-B/speed), `0x11` zone read, `0x14`/`0x15` config tables, and the two-chunk direct stream (`0xE3` 18 LEDs from offset 9, `0xE4` 19 LEDs from offset 5, terminator `0x65` at 0x40). The per-board zone presence comes from the `0x14` reads, so one template covers every board generation and the DeskMini strip.
- **Real code needed:** the SMBus family (block transfers, the mode-as-register-address quirk, per-generation mode tables and speed ranges, ~1 ms inter-op delays), the GPU block protocol (raw I2C block writes with 20 ms turnaround, channel bitmap discovery), and Polychrome USB zone reconfiguration (only if explicitly requested - it touches potentially persistent config).
- **Never implement / guard against:** USB commit `0x12` (flash), GPU commit `0x12` (flash), vendor firmware-update flows (`AsrISP`, `wICPFLASHADSBv2`, `nu51_*` images), and unsolicited zone-resize writes (`0x15` table `0x02` / SMBus `0x33`).

## Corrections found while writing the packs (round 3)

Verified against OpenRGB (`ASRockPolychromeUSBController.cpp` / `.h` and `RGBController_ASRockPolychromeUSB.cpp` @ `fbe93df29f3362c0b9b787700989ee6106deb1b6`):

- **RG-swap timing**: OpenRGB does *not* disable RG-swap on init (`SetDeviceInfo` preserves hardware RG-swap flags via `WriteRGSwap`); it only clears RG-swap (`SetRGSwap(false)`) when entering Direct mode in `DeviceUpdateMode()`.
- **Per-LED direct stream (`0xE3`/`0xE4`) does not fit schema-1 packs**: the initial chunk `0xE3` holds **18** LEDs from offset 9 while continuation chunks `0xE4` hold **19** LEDs from offset 5, and the concatenated zone buffer requires reading the `0x14` config tables (`0x01`/`0x02`/`0x03`) at runtime. Schema-1 pack `assets/protocols/asrock/asrock_polychrome_usb.toml` covers per-zone volatile `0x10` lighting instead (never sending `0x12` or `0x15`).
- **Stale OpenRGB doc-comment**: `RGBController_ASRockPolychromeUSB.cpp` still carries `@save :robot:` / "will save with each update" copied from the SMBus driver; the USB driver never sends `0x12` and all `0x10` writes are volatile.
