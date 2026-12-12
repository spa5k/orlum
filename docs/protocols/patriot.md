# Patriot protocol notes

Patriot's RGB DDR4 is two self-contained families sharing one SMBus address and one quirky transport, both running "Micsys"-branded controllers (the SPD manufacturer block of Viper RGB modules literally spells `MICSYS_D`). **Viper RGB DDR4** places one controller for the whole DIMM set at SMBus address `0x77`; it speaks a tuple protocol built entirely from plain SMBus byte writes (start frame `0xFF`, unlock `0x04`, direct colours at `0x30`-`0x34` with apply `0x35`, effect colours at `0x3B`-`0x3F`, mode register `0x03` with nine modes including Direct `0x07`), and five of its hardware modes are host-stepped, meaning a userspace keepalive thread must replay step/sub-step writes on a per-mode timer. **Viper Steel RGB DDR4** is the simplest DRAM driver anywhere in OpenRGB: five write-only colour registers (`0x17`-`0x1B`, R,B,G per LED), no modes, no apply, effects applied instantly. DDR5 (Viper Venom RGB) is unsupported everywhere - SPD5-hub side band, no public protocol. The vendor's ViperRGB 2.2.1 app was downloaded and inspected: it installs its own kernel driver (`MsIo32.sys`/`MsIo64.sys`, an inpout32-API-lineage driver built by Micsys for DDR4 RGB, device `\\.\MSIO`), its `MsIo32_Patriot.dll` exports the exact RGB/SMBus helper set (and a `SaveToMCU` function Lightsmith must never call), and it arbitrates the bus with the same `Global\Access_SMBUS.HTP.Method` mutex OpenRGB uses.

## Sources

OpenRGB, https://gitlab.com/CalcProgrammer1/OpenRGB - files used from a read-only shallow clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df29f3362c0b9b787700989ee6106deb1b6` (12 Dec 2026). **Licence check (first 15 lines of every file used): every file below carries `SPDX-License-Identifier: GPL-2.0-or-later`**; no GPL-2.0-only or untagged OpenRGB file was used.

- `Controllers/PatriotViperController/PatriotViperController.h` / `.cpp` - Viper RGB register enum (`0x01` static/unlock, `0x03` mode, `0x30`-`0x34` direct colours, `0x35` apply, `0x3B`-`0x3F` effect colours, `0xFF` start frame), mode enum 0x00-0x08, speed ranges (normal `0xC8` slowest→`0x14` fastest; breathing `0xFF`→`0x00`), per-mode step/sub-step tables, keepalive thread, delay table, and the two-write tuple transport `ViperRegisterWrite`.
- `Controllers/PatriotViperController/PatriotViperControllerDetect.cpp` - quick-write probe at `0x77`, SPD manufacturer-block signature `4D 49 43 53 59 53 5F 44` ("MICSYS_D"), slot bitmask, `REGISTER_I2C_DRAM_DETECTOR(..., JEDEC_PATRIOT, SPD_DDR4_SDRAM)`.
- `Controllers/PatriotViperController/RGBController_PatriotViper.cpp` / `.h` - mode table (Direct + Dark/Breathing/Viper/Heartbeat/Marquee/Raindrop/Aurora/Neon), speed bounds per mode, 5 LEDs per zone.
- `Controllers/PatriotViperSteelController/PatriotViperSteelController.h` / `.cpp` + `...Detect.cpp` + `RGBController_PatriotViperSteel.cpp` / `.h` - Steel registers `0x17`-`0x1B`, identical tuple transport, Direct-only RGB wrapper (single 5-LED zone, no modes), detection signature `50 44 41 31` ("PDA1"), registered with SPD id `0xFF7E` + DDR4.
- `SPDAccessor/SPDCommon.h` - `JEDEC_PATRIOT = 0x8501`; `SPDAccessor.cpp` offsets of the DDR4 manufacturer-specific block used for the signature check.
- `DetectionManager.cpp`, `SPDAccessor/*`, `i2c_smbus/Windows/i2c_smbus_pawnio.*` - generic detection flow and Windows SMBus transport, documented in [smbus-dram.md](smbus-dram.md).

Vendor software inspected this session (downloaded earlier from Patriot's official site, reused - no re-download):

- `ViperRGB_v2.2.1_20230509.zip`, 30,754,076 bytes, official Patriot Memory download (`patriotmemory.com` ViperRGB section; exact CDN path not recorded in the download folder). Packaging: ZIP → Inno Setup installer `ViperRGB_v2.2.1.exe` (31,276,024 bytes), unpacked with innoextract; app payload in `app\`.
- PE export tables and printable strings of `MsIo32_Patriot.dll`, `MsPhi32_Patriot.dll`, `VSCmiddlex86.dll`, `pcie_dll_x86.dll`, `driver\MsIo64.sys` (export-table/string inspection only - no disassembly).
- Crucial MOD Utility lineage for driver-family context: https://labs.yarix.com/2021/09/crucial-mod-utility-lpe-cve-2021-41285 (documents the WinRing0-lineage risks that MsIo-style drivers share).

Cross-references: SMBus transport, SPD detection and safety rules in [smbus-dram.md](smbus-dram.md); sibling DRAM brands in [gskill.md](gskill.md), [teamgroup.md](teamgroup.md), [kingston-fury.md](kingston-fury.md).

## Device table

SMBus devices; "Addr" is the shared RGB controller at `0x77`. JEDEC SPD vendor id for Patriot modules is `0x8501`; Viper Steel RGB modules report the unassigned id `0xFF7E`.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Patriot Viper RGB DDR4 (Black, e.g. PV416G320C16KRD family) | dram | SMBus, controller addr `0x77` (one for all slots) | SMBus byte-write tuples | Micsys Viper RGB (modes 0x00-0x08), 5 LEDs/slot | OpenRGB PatriotViperController |
| Patriot Viper RGB DDR4 (White) | dram | SMBus, controller addr `0x77` | SMBus byte-write tuples | Micsys Viper RGB | OpenRGB PatriotViperController |
| Patriot Viper Steel RGB DDR4 (e.g. PVS416G320C6K family) | dram | SMBus, controller addr `0x77` | SMBus byte-write tuples | Micsys Viper Steel (direct-only, registers `0x17`-`0x1B`) | OpenRGB PatriotViperSteelController |
| Patriot Viper Venom RGB DDR5 | dram | SMBus via DDR5 SPD5-hub side band (unsupported) | SMBus (IMC/SPD5 hub) | DDR5 RGB - no public protocol | OpenRGB snapshot has no detector; product lines |

Note: the older "Viper 4" RGB DDR4 kits are commonly reported to respond like Viper RGB on the same driver path (same address/signature family), but the OpenRGB sources name only "Patriot Viper RGB" - treat Viper 4 as covered-but-unverified rather than a separate row.

## Protocol families

### 1. Micsys Viper RGB (Viper RGB DDR4)

Transport: **SMBus byte writes only** - reads are never used after detection. Every logical "register write" is a fixed 3-byte tuple `(reg, value, cmd)` sent as **two SMBus byte-data writes**: first `write_byte_data(addr, reg, value)`, then `write_byte_data(addr, cmd, 0x00)` - i.e. the tuple's third byte becomes the command of the second transaction. With `(0xFF, 0xFF, 0xFF)` the start frame is simply three `0xFF` byte-writes. No checksum, no block transfers, no word transactions.

**Detection** (read-only): an SMBus quick-write at `0x77` must succeed; then each populated slot's DDR4 SPD manufacturer-specific block (offset `0x161` region, first 8 bytes) must spell `4D 49 43 53 59 53 5F 44` ("MICSYS_D"). The driver is registered for JEDEC Patriot (`0x8501`) + DDR4. Slots are recorded in a bitmask (5 LEDs per populated slot, up to 8 slots tracked); the single controller at `0x77` then serves every populated DIMM at once - there is **no per-slot remap** in this family.

**Register/command map** (all accessed through the tuple transport):

| Tuple (reg, value, cmd) | Meaning |
| --- | --- |
| `(0xFF, 0xFF, 0xFF)` | Start frame - begins every sequence |
| `(0x01, 0x04, 0x00)` | "Static"/unlock register - prefaces every sequence |
| `(0x03, mode, 0x00)` + `(speed, 0x00, -)` | Mode select: first write carries the mode at command `0x03`; the paired second write places `0x00` into command `speed` (speed is encoded as a *command address*) |
| `(0x03, 0xAA, 0x00)` | Commit/apply step A |
| `(0x03, 0xFA, 0x00)` | Commit/apply step B |
| `(0x30+led, R, -)` + `(B, G, -)` | Direct colour of LED 0-4: registers `0x30`-`0x34`, each a 3-byte R,B,G sequence expressed as tuple |
| `(0x35, 0x01, 0x00)` | Apply direct colours |
| `(0x3B+led, R, -)` + `(B, G, -)` | Effect colour of LED 0-4: registers `0x3B`-`0x3F`, R,B,G |

**Modes** (value written to command `0x03`): `0x00` Dark, `0x01` Breathing, `0x02` Viper, `0x03` Heartbeat, `0x04` Marquee, `0x05` Raindrop, `0x06` Aurora, `0x07` **Direct**, `0x08` Neon (colour cycle).

**Speed semantics:** for modes that expose a speed slider (Raindrop), the value range is inverted - `0xC8` slowest down to `0x14` fastest (default `0x64`). Breathing uses its own inverted range `0xFF` slowest → `0x00` fastest (fixed `0x06` in OpenRGB's mode table). The stepped modes (below) take fixed speeds (`0x3C`, breathing `0x06`).

**Host-stepped modes / keepalive:** Breathing, Viper, Heartbeat, Marquee, Aurora and Neon are *advanced by the host*: OpenRGB spawns a per-controller thread that on each tick writes the mode with a **step counter** as the value ((`0x03`, mode, `0x00`) + (speed, step, `-`)) and then the commit `(0x03, 0xAA, 0x00)` paired with the **sub-step counter as the second write's command** ((`0x03`, `0xAA`, `-`), (sub_step, `0x00`, `-`)). Step/sub-step limits per mode: Breathing 4/1, Viper 4/6, Heartbeat 6/59, Marquee 3/30, Aurora 4/0, Neon 0/5; the inter-tick delays come from a per-mode table (Viper: 3000 ms at step start, 1000 ms after sub-step 4, 590 ms after sub-step 5, 7000 ms at loop end; Breathing: 3000 ms at step start and loop end; Heartbeat: 100 ms; Marquee: 300 ms; Neon: 600 ms; Aurora: 300 ms at loop end). Dark and Raindrop are "not synced" (`-1` steps): a single mode write with the standard commit and no thread. Practical consequence: a Lightsmith driver needs a timer/task per controller while such a mode is active - or, preferably, implements Direct/Static and its own software effects instead, which is also what fits Lightsmith's architecture.

- *(a) Static colour, whole module set:* start frame → unlock (`0x01`=0x04) → write the same R,B,G triplet to all five effect-colour registers `0x3B`-`0x3F` → mode write (`0x03`, mode, `0x00`) with its paired speed-command write → commits `0xAA` and `0xFA`.
- *(b) Per-LED direct:* enter Direct: start frame → unlock → mode write (`0x03`, `0x07`, `0x00`) → then for each LED write `(0x30+led, R, -)` + `(B, G, -)` → apply `(0x35, 0x01, 0x00)`. (OpenRGB's direct path writes the per-LED register and apply while keeping the start/unlock preface; effect-colour updates while a mode runs re-issue the mode + `0xAA` + `0xFA` after writing `0x3B`-`0x3F`.)

**Colour byte order: R,B,G.** **Keep-alive:** required for the six stepped modes (see above); Direct/Static/Dark/Raindrop persist without traffic. **Flash save: the OpenRGB driver never persists anything** - but the vendor DLL exports `SaveToMCU` (see Vendor software), proving a persistent-write path exists; treat it as forbidden. Non-lighting features: none.

### 2. Micsys Viper Steel RGB (Viper Steel RGB DDR4) - Direct-only

Transport: same two-write tuple byte protocol, same single controller address `0x77`, but the protocol surface is five registers:

| Tuple (reg, value, cmd) | Meaning |
| --- | --- |
| `(0x17+led, R, -)` + `(B, G, -)` | Direct colour of LED 0-4: registers `0x17`-`0x1B`, R,B,G |

There are no mode, speed, apply or start-frame registers: writing the five colour tuples takes effect immediately, and OpenRGB's wrapper is a single 5-LED linear zone with only a Direct mode. Detection: quick-write at `0x77` + SPD manufacturer block spelling `50 44 41 31` ("PDA1") + 4 zero bytes; the detector is registered with the *unassigned* SPD id `0xFF7E` + DDR4 (Viper Steel RGB modules ship with that non-JEDEC manufacturer id), which is also what keeps the two families apart: a bus gets the Viper RGB driver, the Steel driver, both or neither, purely by SPD signature - never write before the signature check, because both families share `0x77` with different meanings.

**Keep-alive: none. Flash save: none known. Colour order: R,B,G.** This is the cheapest possible DRAM driver - a handful of byte writes.

### 3. DDR5 (Viper Venom RGB) - unsupported

No public protocol, no OpenRGB detector in the December 2026 snapshot; DDR5 RGB rides the SPD5-hub side band like all DDR5 ([smbus-dram.md](smbus-dram.md)). Capture-first; do not write.

## Vendor software

What was downloaded (earlier session, reused here) and inspected statically - nothing was executed or installed:

| File | Size | Source | Packaging |
| --- | --- | --- | --- |
| `ViperRGB_v2.2.1_20230509.zip` | 30,754,076 bytes | official Patriot Memory download site (patriotmemory.com, ViperRGB section) | ZIP → Inno Setup `ViperRGB_v2.2.1.exe` (31,276,024 bytes), extracted with innoextract to `app\` |

Payload and findings:

- **Kernel driver:** `driver\MsIo32.sys` (18,864 B) and `driver\MsIo64.sys` (19,000 B), installed by `driver\InstDrvMS.exe` (268,600 B). Driver strings: "MsIO v1,3,23,0406", PDB path `...01.ddr4_rgb\02.io\01.msio\drv\amd64\MsIo64.pdb` - a DDR4-RGB-specific build of the MsIo driver family (inpout32-style port/PCI/physical-memory access), device `\\.\MSIO`.
- **`MsIo32_Patriot.dll`** (81,336 B; strings "MsIo_DLL v1.5.22.0913", "MsIo for Patriot", PDB `MICSYS_RGB_Patriot_MSIO`) - the DRAM RGB helper. Exports: `InitializeMsIo`, `ShutdownMsIo`, `InstallMsIoDriver`, `RemoveMsIoDriver`, `GetPortVal`, `SetPortVal`, `GetPhysLong`, `SetPhysLong`, `MapPhysToLin`, `UnmapPhysicalMemory` (the classic inpout32 API set), plus the RGB/SMBus layer: `InitializeSMB`, `ShutdownSMB`, `GetSMBAddress`, `CheckSPD`, `RGBI2CMode`, `SetRGB`, `SetPattern`, **`SaveToMCU`**. Printable strings show per-chipset SMBus implementations (`ich5_smb_byte`, `x99_smb_byte`, `x299_smb_byte` with 10 ms spacing), PCI-config-based SMBus base discovery, and the arbitration mutex `Global\Access_SMBUS.HTP.Method` - the same name OpenRGB, HWiNFO and ENE's SDK use. `SaveToMCU` is the persistent-write path into the RGB controller's MCU; Lightsmith must never call it.
- **`MsPhi32_Patriot.dll`** (75,304 B) - secondary effects/interop library: `SetPatriotEffect`, `SetPatriotColor`, `SetPatriotMCU`, `LED_Read`, `LED_Write`, `Handshake5012`/`DisableVuc5012`/`CheckPatriotM2` (M.2 SSD RGB via vendor-specific commands), plus motherboard-suite shims `SetMSIEffect`/`SetGAEffect`/`SetASREffect`/`SetSWModeRGB`.
- **`VSCmiddlex86.dll`** (113,648 B) - SSD-side RGB/identity: `MID_Identify`, `MID_GetPSID`, `MID_ReadRGB`, `MID_WriteRGB`.
- **`pcie_dll_x86.dll`** (536,192 B) - SSD factory/bridge tooling (ASMedia `Asmt_Bridge_*`, controller 5008/5012 functions) - relevant to Patriot SSDs, not DRAM.
- **Data files:** `data\config.ini` (product identity `ViperRGB_v2`, UI defaults), `data\profile.ini` / `profile_backup.ini` (opaque numeric arrays - per-profile mode id, colours, timing values; **no register-level device database**), `data\i18n\lang_*.ini` (UI strings). Device knowledge lives compiled inside the DLLs, not in data files.
- Licence terms: none found in the package; treat all of the above as non-redistributable vendor binaries. For Lightsmith the only useful fact is the driver identity and the export list - the protocol itself comes from the OpenRGB driver (GPL-2.0-or-later, portable).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Viper RGB at `0x77`, tuple transport, register map `0x01`/`0x03`/`0x30`-`0x35`/`0x3B`-`0x3F`/`0xFF` | high | Shipped OpenRGB driver (GPL-2.0-or-later), field-tested since 2019 |
| Mode values 0x00-0x08 incl. Direct `0x07` | high | Mode enum + RGB wrapper |
| Host-stepped modes with per-mode step/sub-step/delay tables | high | Explicit maps and `GetDelay` table in the driver; by design the effect is host-driven |
| 5 LEDs per populated DIMM, single shared controller | high | Driver LED-count logic + zone setup |
| SPD signature "MICSYS_D" (Viper RGB) / "PDA1" (Steel), JEDEC `0x8501` / `0xFF7E` | high | Detector constants; `0xFF7E` is an unassigned id by inspection of `SPDCommon.h`'s numbering scheme |
| Steel RGB is write-only direct, no modes/apply | high | Whole controller source (65 lines of logic) |
| Viper RGB + Steel can coexist on one bus only via SPD disambiguation | high | Both detectors probe the same address independently |
| No flash save in OpenRGB drivers; vendor `SaveToMCU` exists | high | Absence in driver code; export table inspected |
| MsIo driver identity, file names, device `\\.\MSIO` | high | Driver/DLL strings and export tables inspected this session |
| Tuple format `(reg, value, cmd)` interpretation | medium-high | Matches the driver's write pairs; exact firmware interpretation of the second write's command byte inferred from behaviour |
| DDR5 Viper Venom RGB unsupported | high | No detector in snapshot; JEDEC DDR5 hub routing |
| Viper 4 RGB compatibility | low | Community consensus only; not in the sources used |

## Implementation recommendation

- **Protocol-pack?** No (SMBus + per-tick keepalive), but this is the *cheapest real-code* DRAM family: no remap step, no register reads after detection, a handful of byte writes. Recommended shape: a `PatriotViperDriver` (detection via SPD signature, Direct/Static writer, optional hardware-mode stepper with the delay table) and a near-trivial `PatriotViperSteelDriver` (five colour tuples per frame) behind Lightsmith's SMBus transport.
- **Value/effort:** excellent effort-to-reward. Steel RGB is a few hours of work and unconditionally safe (write-only colour registers, nothing persistent). Viper RGB Direct mode fits Lightsmith's software-effect engine naturally - skip the host-stepped hardware modes initially (they fight an external timer for little gain) or implement them exactly per the delay table.
- **Safety:** never write before the SPD-signature check (both families share `0x77` with different register meanings); never call `SaveToMCU`-style persistence; when both drivers coexist, enforce one-owner arbitration via the `Global\Access_SMBUS.HTP.Method` mutex; keep the generic DDR4 rules from [smbus-dram.md](smbus-dram.md) (read-only detection, volatile writes only).
