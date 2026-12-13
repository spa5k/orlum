# Thermaltake protocol notes

Thermaltake (USB vendor id `264a`) is dominated by one protocol family: the TT RGB Plus chain — Riing Plus / Riing Trio / Riing Quad fan-and-light controllers, the TT Sync SATA hub, and the Pacific/Lumi accessories hanging off them. Every device in this family speaks 64-byte (plus report-id byte = 65) packets with a two-byte command prefix `0x32/0x33` (set/get) × `0x51/0x52` (fan/light), a port number, then mode+speed and GRB colour data; an init packet `0xFE 0x33` starts each session, `0x32 0x53` saves to the controller's flash, and the Riing Quad needs a resend every ~3 s to stay in direct mode. The report *length* differs by generation (65 bytes for Riing/Trio-class, 193 bytes for Riing Quad) but the header logic is identical, and the per-port PID encoding (`0x1fa5 + unit`, `0x2135 + unit`, `0x2260 + unit`) means each chained unit enumerates as its own HID device. Outside the fan world there are only two more documented islands: the Tt eSPORTS Poseidon Z RGB keyboard (264-byte feature reports, a completely separate protocol) and Toughram RGB DRAM, which has no USB interface at all — it is driven over the SMBus and is reported to respond to the ASUS Aura DRAM protocol. Pacific pump/waterblock LED units and Floe AIOs are TT RGB Plus logical devices with no independent open-source driver. Best first implementations for Lightsmith: the Riing family over HID (identical code for all three generations, parametrised by report size and PID base), then Poseidon Z RGB if a keyboard is wanted; Toughram only if an SMBus backend exists, and only via the Aura DRAM path.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df`, 2026-12-12); every file below was checked for its SPDX tag in the first 15 lines — **all are `GPL-2.0-or-later`**:

- `Controllers/ThermaltakeRiingController/ThermaltakeRiingControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later` (all Riing/Trio/Quad PIDs)
- `Controllers/ThermaltakeRiingController/ThermaltakeRiingController/ThermaltakeRiingController.cpp` / `.h` — `GPL-2.0-or-later` (classic Riing protocol, init `FE 33`, colour `32 52`, firmware `33 50`)
- `Controllers/ThermaltakeRiingController/ThermaltakeRiingQuadController/ThermaltakeRiingQuadController.cpp` / `.h` — `GPL-2.0-or-later` (193-byte reports, direct mode `0x24`, 3-second keepalive thread)
- `Controllers/ThermaltakeRiingController/ThermaltakeRiingTrioController/ThermaltakeRiingTrioController.cpp` / `.h` — `GPL-2.0-or-later` (chunked colour transfer, 19 colours per 65-byte chunk)
- `Controllers/ThermaltakePoseidonZRGBController/ThermaltakePoseidonZRGBController.cpp` / `.h` / `…Detect.cpp` — `GPL-2.0-or-later` (Poseidon Z RGB keyboard, 264-byte feature reports)
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

linux_thermaltake_riing — **GPL-2.0-or-later** (LICENSE.txt = "GPL version 2 or any later version"; sources carry the standard GPL-2.0-or-later header), https://github.com/chestm007/linux_thermaltake_riing:

- `protocol.txt` — one-line-per-field command anatomy: `32=set / 33=get`, `51=fan / 52=light`, device number, light mode (`00` flow, `04` spectrum, `08` ripple, `0c` blink, `10` pulse, `14` wave, `18` per-LED colour, `19` full) + speed (`00` extreme … `03` slow); fan mode `01` fixed / `02` PWM; save-to-controller command `32:53`
- `linux_thermaltake_rgb/drivers.py` — raw-USB (pyusb, 64-byte endpoint writes) transport, init `FE 33`, PID bases `0x1fa5 + (unit-1)` (Riing Plus class) and `0x2135 + (unit-1)` (Riing Trio class), save `32 53`
- `linux_thermaltake_rgb/devices/__init__.py` — lighting write `[0x32, 0x52, port, mode+speed, RGB…]`, fan speed write `[0x32, 0x51, port, 0x01, speed]`, fan/RPM read `[0x33, 0x51, port]` → response bytes 3/4/5 = `speed, rpm_lo, rpm_hi`
- `linux_thermaltake_rgb/devices/lights.py` / `fans.py` — Pacific PR22-D5 Plus, Pacific W4 Plus CPU block, Pacific V-GTX 1080Ti block, Pacific Rad Plus panel, Lumi Plus strip, Riing Plus fan: all 12 LEDs, 3 bytes per LED
- `dps_protocol.txt` — Thermaltake DPS-G smart PSU protocol captures (`FE 31 …` frames, ASCII model string `TPI-1200F2FDP` responses); partial only, not needed for lighting

Thermaltake official software:

- Download page: https://thermaltake.com/pages/downloads (also https://thermaltakeusa.com/pages/downloads) — "TT RGB PLUS 3.0", version V3.1.0 dated 2026-10-16, official link `https://bit.ly/TTRGBPlusV310` which resolves to **`https://file.thermaltake.com/file/software/TTRGBPLUS_Setup_310_x64.zip`** (downloaded; see Vendor software). Older builds: `bit.ly/TTRGBPlusV309` (V3.0.9), `bit.ly/TTRGBPlusV219` (V2.1.9), `bit.ly/TTRGBPlusV144` (V1.4.4). User manual: https://file.thermaltake.com/file/qig/TT_RGB_PLUS_2_0_User_Manual.pdf (states TT RGB Plus supports up to 16 controllers).
- Product page for the suite: https://ttrgbplus.thermaltake.com/

Other:

- OpenRGB supported-devices wiki: https://gitlab.com/CalcProgrammer1/OpenRGB/-/wikis/Supported-Devices (background)
- Community reports that Thermaltake Toughram RGB is detected and driven by OpenRGB *as ASUS Aura memory*: r/OpenRGB thread "Thermaltake Toughram x4 Detected as ASUS memory and full control" (https://www.reddit.com/r/OpenRGB/comments/puvb76/), plus r/thermaltake threads confirming TT's own Toughram utility is the only vendor path (https://www.reddit.com/r/thermaltake/comments/o4xf82/). No dedicated Toughram driver exists in the OpenRGB clone.

liquidctl (GPL-3.0-or-later, clone checked): has no Thermaltake driver; its `docs/developer/protocol/` folder contains no Riing document. HeadsetControl, libratbag, openrazer and the VIA keyboards repo: no Thermaltake devices.

## Device table

Kind values follow the Lightsmith device-kind table. The chained TT RGB Plus units each expose their own HID device with PID = base + (unit − 1); the tables list the ranges rather than 50 near-identical rows.

### TT RGB Plus chain (HID)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Riing Plus RGB fan / TT Sync / Lumi chain unit 1–17 | fan_hub | 264a:1fa5 … 264a:1fb5 | HID (unit = PID − 0x1fa5 + 1) | TT RGB Plus (65-byte) | OpenRGB Detect, linux_thermaltake_riing |
| Riing Trio RGB unit 1–16 (PIDs 0x2135–0x213f, 0x2141–0x2145; 0x2140 unassigned) | fan_hub | 264a:2135 … 264a:2145 | HID | TT RGB Plus (65-byte, chunked) | OpenRGB Detect, linux_thermaltake_riing |
| Riing Quad RGB unit 1–17 (PIDs 0x2260–0x2270) | fan_hub | 264a:2260 … 264a:2270 | HID (193-byte reports) | TT RGB Plus (Quad) | OpenRGB Detect |
| Riing Quad extra unit (PID 0x232b) | fan_hub | 264a:232b | HID (193-byte reports) | TT RGB Plus (Quad) | OpenRGB Detect |
| Pacific PR22-D5 Plus pump (LED unit) | cooler | — (behind controller PID) | TT RGB Plus port | TT RGB Plus light | linux_thermaltake_riing lights.py |
| Pacific W4 Plus CPU waterblock | cooler | — (behind controller PID) | TT RGB Plus port | TT RGB Plus light | linux_thermaltake_riing lights.py |
| Pacific V-GTX 1080Ti GPU waterblock | gpu | — (behind controller PID) | TT RGB Plus port | TT RGB Plus light | linux_thermaltake_riing lights.py |
| Pacific Rad Plus LED panel | led_strip | — (behind controller PID) | TT RGB Plus port | TT RGB Plus light | linux_thermaltake_riing lights.py |
| Lumi Plus LED strip | led_strip | — (behind controller PID) | TT RGB Plus port | TT RGB Plus light | linux_thermaltake_riing lights.py |
| Floe Riing RGB / Floe Dual Riing AIOs | cooler | — (no open protocol) | TT RGB Plus (vendor app only) | — | TT RGB Plus supported list; no OSS driver found |

### Peripherals

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Tt eSPORTS Poseidon Z RGB keyboard | keyboard | 264a:3006 | HID iface 1, UP `FF01`, feature reports 264 bytes | Poseidon Z | OpenRGB Detect |
| Other Tt eSPORTS keyboards/mice (Challenger, Ventus, …) | keyboard/mouse | — | — | — | No open-source protocol documentation found (none in OpenRGB, libratbag, openrazer) |

### Non-USB

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Toughram RGB (DDR4) | dram | — | SMBus (no USB interface) | Reported ASUS Aura-DRAM compatible | r/OpenRGB puvb76 (community report only) |
| Toughram RGB (DDR5, XG RGB controllers) | dram/other | — | — | — | No documentation found; left out deliberately |
| DPS-G RGB PSU (Datapower/DPS G 1200F etc.) | other | — | USB vendor frames (`FE 31 …`) | DPS-G (partial captures only) | linux_thermaltake_riing dps_protocol.txt |

## Protocol families

### Family 1 — TT RGB Plus fan/light chain (Riing Plus, TT Sync, Lumi, Pacific accessories)

Transport: HID output/input reports (report id 0) on the device's vendor interface; linux_thermaltake_riing instead opens raw USB endpoints (interface 0) and writes 64-byte payloads — same bytes either way. Report length 65 bytes (1 report-id byte + 64 payload). Colour byte order is **GRB**. There is no checksum.

Session and control packets (payload offsets, absolute byte = offset+1):

| Packet | Off 0 | Off 1 | Off 2 | Off 3 | Off 4… | Meaning |
| --- | --- | --- | --- | --- | --- | --- |
| Init | `0xFE` | `0x33` | — | — | — | Start/resync session (write, then a 100 ms-timeout read) |
| Firmware read | `0x33` | `0x50` | — | — | — | Response bytes 2–4 = version triple (major.minor.build) |
| Set lighting | `0x32` | `0x52` | port | mode+speed | GRB triplets | Direct/per-LED colour data for one port |
| Get lighting | `0x33` | `0x52` | port | mode+speed | GRB triplets | Read back |
| Set fan speed | `0x32` | `0x51` | port | `0x01` | PWM duty byte | Fixed-speed mode (`0x01`) with duty value |
| Get fan speed/RPM | `0x33` | `0x51` | port | — | — | Response: [2]=?, [3]=speed mode, [4]=rpm_lo, [5]=rpm_hi (rpm = hi<<8 \| lo) |
| **Save to flash** | `0x32` | `0x53` | — | — | — | Persists current controller configuration |

Port numbers start at 1 (OpenRGB adds 1 to its 0-based channel). The light mode byte is `mode + (speed & 0x03)` with modes `0x00` flow, `0x04` spectrum, `0x08` ripple, `0x0C` blink, `0x10` pulse, `0x14` wave, `0x18` per-LED (direct), `0x19` full/ambient; speed `0x00` extreme, `0x01` fast, `0x02` normal, `0x03` slow. Each Riing Plus fan has 12 LEDs; Pacific/Lumi units also 12.

**(a) Static colour for a port** — one set-lighting packet with mode `0x19` (full) or `0x18` (per-LED with all 12 GRB triplets equal).

**(b) Per-LED direct** — set-lighting packet mode `0x18` + 12 GRB triplets (36 colour bytes after byte 4). Nothing in this family latches; the firmware keeps showing the last frame, but OpenRGB does not keep the Riing-class alive beyond the initial write, and the TT RGB Plus software re-writes periodically.

**Keep-alive:** not required for Riing Plus/Trio per the open-source drivers; the **Riing Quad requires a refresh at least every 3 seconds** (see below). **SAVE TO FLASH: `32 53`** — Lightsmith must never send it.

### Family 2 — Riing Quad (`264a:2260…`, 193-byte reports)

Same command vocabulary, but each report is 193 bytes. Layout (absolute byte indexes including the report-id byte 0):

| Byte | Meaning |
| --- | --- |
| 0 | report id (`0x00`) |
| 1 | `0x32` (set) |
| 2 | `0x52` (light) |
| 3 | channel + 1 (1–5) |
| 4 | mode + speed bits (`0x24` = direct/per-LED used by OpenRGB) |
| 5… | GRB colour triplets (rest of the report) |

Init is still `00 FE 33` (193-byte padded). The controller **reverts to its stored mode within seconds** unless packets keep coming: OpenRGB runs a background thread that re-sends all five channel buffers whenever 3 seconds have elapsed since the last commit (minimum cadence 1 s check, threshold 3 s). Fan speed control is documented for the Quad in TT RGB Plus but no open-source RPM/fan implementation for the Quad exists; treat the Riing-family fan packets as "likely shared, unverified for 193-byte framing".

### Family 3 — Riing Trio (`264a:2135…`)

65-byte reports with the standard header (`00 32 52 <channel+1> <0x24 direct> 03 <chunk-id> 00`), where byte 5 = `0x03` and byte 6 = chunk index (1-based), byte 7 = `0x00`, colour data from byte 8. Each chunk carries **19 colours (57 bytes)**; a full 5-channel update sends 2–4 chunks per channel. Init `00 FE 33`, save `32 53`, same mode/speed table as family 1. RPM/fan packets assumed identical to family 1 (same driver family in linux_thermaltake_riing).

### Family 4 — Poseidon Z RGB keyboard (`264a:3006`)

Transport: HID **feature** reports, 264 bytes total, interface 1, usage page `FF01` (write with `hid_send_feature_report`, 5–10 ms gaps). Header: `[0]=0x07`, `[1]=packet id`, `[2]=profile`, `[3]=sub-command`.

| Packet id | Purpose | Layout |
| --- | --- | --- |
| `0x02` | Set effect | `[2]=profile activate, [8]=profile edit, [0x0A]=direction, [0x0C]=mode, [0x0D]=brightness (max 4), [0x10]=0x08, [0x12]=speed (0x05 fast … 0x10 slow), [0x13]=0x50` |
| `0x09` | Set profile colour (one channel) | `[3]=colour channel` (`0x01` red, `0x02` green, `0x03` blue), then 104 colour-plane bytes placed through a key-index table (non-contiguous byte offsets per key) |
| `0x0E` | Set direct colours | two packets: `[3]=0x01` red+green plane, `[3]=0x02` blue plane; key colour bytes at `keys[i]` (R/G at `keys[i]`, R+G share one packet, B in the second) |

Modes: `0x00` static, `0x01` reactive, `0x02` arrow flow, `0x03` wave, `0x04` ripple. Profiles P1–P5 (`0x01`–`0x05`). Colour data is stored per key in three 104-byte planes addressed by a fixed 104-entry key table (byte offsets `0x08`–`0x81` region) — Lightsmith should treat it as a sparse per-key map, not a linear strip. Effect changes sleep 200 ms after; nothing observed writes flash from software, but the effect/profile registers live in firmware profile slots, so a *mode change* is a persistent-ish action — safer to stay in direct packets where possible.

### Family 5 — Toughram RGB (SMBus)

No USB interface. Multiple users report Toughram DDR4 modules enumerating as ASUS Aura DRAM on the SMBus and being fully controllable by OpenRGB's ASUS Aura memory driver (address/protocol identical to Aura DRAM RGB, i.e. the standard Aura SMBus write sequence to the module's RGB controller). Lightsmith has no SMBus backend yet; if one exists, treat Toughram as an Aura-DRAM device and never touch SPD pages. Confidence low-medium — community reports only, no protocol spec captured here.

### Family 6 — DPS-G PSUs (informational)

`FE 31 …` 64-byte vendor frames over USB, ASCII model responses (`TPI-1200F2FDP`), partial captures in `dps_protocol.txt` (fan speed `30 41 01 00 …`, lighting `30 42 18 …` GRB-ish frames). Too incomplete to implement; noted only so Lightsmith recognises the traffic.

## Vendor software

Downloaded and statically inspected (nothing was executed):

- **TT RGB PLUS 2.1.9** (2025-01-13) — `TTRGBPLUS_Setup_219_x64.zip`, 162,195,532 bytes, official URL `https://file.thermaltake.com/file/software/TTRGBPLUS_Setup_219_x64.zip` (Thermaltake's own file CDN, reached via the `bit.ly/TTRGBPlusV219` link printed on the official downloads page https://thermaltake.com/pages/downloads). The zip contains a single **NSIS-3 Unicode** installer, `TT RGB PLUS_Setup_2.1.9_x64.exe` (162,252,496 bytes), unpacked with 7-Zip (250 files, ~242 MB). The suite is a Qt5 application (`TTRGBPlus.exe`, `TTRGBPlusGUI.exe`, `Thermaltake Tool.exe`, bundled `hidapi.dll` for HID access). Findings:
  - **No readable device database ships.** Device capability tables are compiled into the Qt binaries; the only data file is `database.db`, an 87 KB SQLite database that holds DPS-G PSU power logging (date, watts, efficiency, kWh, cost — 3,810 rows), not a device table. No JSON/XML/INI device lists exist in the package.
  - **Bundled third-party SDK:** `MysticLight_SDK_x64.dll` (MSI's Mystic Light SDK, 21 flat `MLAPI_*` exports: `MLAPI_Initialize`, `MLAPI_GetDeviceInfo`, `MLAPI_GetDeviceName`, `MLAPI_GetLedInfo`, `MLAPI_SetLedColor`, `MLAPI_SetLedColorEx`, `MLAPI_SetLedColorSync`, `MLAPI_SetLedColors`, `MLAPI_SetLedBright`, `MLAPI_SetLedSpeed`, `MLAPI_SetLedStyle`, `MLAPI_GetLedMaxBright/Speed`, `MLAPI_GetErrorMessage`, …). TT RGB Plus uses it to read/sync motherboard lighting from MSI boards — relevant to Lightsmith as a *conflict source* on MSI systems, and as evidence that vendor suites chain each other's SDKs rather than implementing raw protocols.
  - **Vendor helper DLLs** (export tables read only): `DPSG_dll.dll` (9 C++ exports — DPS-G PSU event API: `DPS_RegisterControlEvent`, `DPS_RegisterLEDEvent`, `DPS_RegisterUIEvent`, `DPS_send_control_callback`, `DPS_send_led_callback`, `DPS_send_ui_callback`, …), `FWUperSDK.dll` (40 C++ exports — firmware-update framework `IFwUperApi`/`ByteBuffer`), `EasyPODx64.dll` (`ConnectPOD`, `DisconnectPOD`, `ReadData`, `WriteData`, `ClearPODBuffer` — the TT "POD" accessory line), `RvcLib64.dll`, plus LCD firmware payloads shipped inside the installer (`2.1inch-update-v42.bin`, `3.9inch-update-v46.bin`, `DDF_NoWDL_402.hex`). No redistributable Thermaltake lighting SDK or EULA text is present; all DLLs are proprietary.
  - The installer also bundles Microsoft VC redist packages (2010/2022) and LAV Filters — irrelevant here.
- **TT RGB PLUS 3.0, V3.1.0** (2026-10-16) — `TTRGBPLUS_Setup_310_x64.zip`, official URL `https://file.thermaltake.com/file/software/TTRGBPLUS_Setup_310_x64.zip` (via `bit.ly/TTRGBPlusV310`). The zip's central directory lists one file, `TT RGB PLUS_Setup_3.1.0_x64.exe`, 740,629,336 bytes. **The download was abandoned at ~87 MB**: `file.thermaltake.com` served roughly 57 KB/s consistently, putting the full file at several hours; the truncated archive was deleted. The 2.1.9 inspection above stands in for the suite's packaging model.
- **TT RGB PLUS user manuals** (official, PDF): https://file.thermaltake.com/file/qig/TT_RGB_PLUS_2_0_User_Manual.pdf and https://file.thermaltake.com/file/qig/TTRGBPLUS2.0_User_Manual.pdf — document the 16-controller limit and the "RGB Sync" motherboard passthrough input.
- No public Thermaltake lighting SDK: TT RGB Plus integrates vendor SDKs (the MSI Mystic Light SDK seen above) and Razer Chroma instead of exposing a redistributable C API of its own.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| TT RGB Plus command set (`FE 33`, `32/33` × `51/52`, `32 53` save) | high | Two independent GPL implementations agree (OpenRGB + linux_thermaltake_riing), byte-for-byte |
| GRB colour order and mode+speed packing | high | Same in both sources; protocol.txt sample decodes correctly as GRB |
| PID ranges and per-unit PIDs | high | OpenRGB detector enumerates them explicitly; driver PID-base arithmetic matches |
| Riing Quad 193-byte framing + 3 s keepalive | high | Explicit keepalive thread in OpenRGB with rationale comment |
| Riing Trio chunking (19 colours/chunk) | medium–high | Newer driver (2024), single implementation |
| RPM/fan-speed packets for Quad/Trio | medium | Verified for Riing-class (linux_thermaltake_riing); extrapolated to Quad/Trio |
| Poseidon Z RGB 264-byte feature protocol | high | Complete OpenRGB driver, long stable |
| Toughram = Aura-DRAM on SMBus | low–medium | Community reports only; not reproducible here, no SMBus captures reviewed |
| Pacific/Floe LED units behind controller PIDs | medium | linux_thermaltake_riing models them as logical devices; physical wiring assumptions unverified |
| TT RGB Plus 2.1.9 packaging & bundled DLLs | high | Installer downloaded and unpacked; export tables read directly |
| TT RGB Plus device tables are compiled in (no data-file database) | medium–high | Full package listing: only data file is the PSU-log SQLite DB; no JSON/XML device lists |
| Nothing here tested on hardware | — | Static research only |

## Implementation recommendation

The TT RGB Plus family is an excellent fit for a generic data-driven HID protocol pack: one template with two parameters (report size 65 vs 193, PID base) covers Riing Plus, Trio, Quad, Lumi and the Pacific LED units — packet templates `FE 33` init, `32 52 <port> <mode|speed> <GRB×12>` colour frames, optional `33 51` RPM polling, and a Quad-only keepalive timer. Poseidon Z RGB needs real code (264-byte feature reports with a sparse key-offset table) but is a single device, low priority. Toughram requires an SMBus backend plus the Aura-DRAM code path — recommend deferring until SMBus support lands elsewhere, and then reusing the motherboard/vendor Aura driver rather than writing a Thermaltake-specific one. Floe AIO pump/fan telemetry has no open protocol and needs a capture campaign (device-support kit) before any code.

Avoid: `32 53` (save-to-flash) on all TT RGB Plus devices; anything beyond the documented `FE 31`-family frames on DPS-G PSUs.

## Corrections found while writing the packs (round 3)

A second pass over OpenRGB while writing the Riing packs found these errors in the sections
above. Where the two disagree, this section wins.

- Riing (family 1): the "12 GRB triplets" are not a fixed packet size. An OpenRGB zone takes 0
  to 20 LEDs per port (the 65-byte report's limit) and the report is the same whatever the
  count; 12 is the LED count linux_thermaltake_riing gives for a Riing Plus fan and for the
  Pacific and Lumi units.
- Riing (family 1, fan read table): the response bytes are shifted by one. linux_thermaltake_riing
  reads `[2]` = id, `[3]` = unknown, `[4]` = speed mode, `[5]` = rpm low, `[6]` = rpm high.
- Riing (family 1, hardware effects): OpenRGB's Static mode is `0x19` ("full") and goes out with
  the zone's LED colours. Ripple, Blink, Pulse and Wave also take the zone's LED colours, so
  only Flow and Spectrum (no colour data) fit a pack's mode packets.
- Riing Trio (family 3): OpenRGB always sends at least two chunks per port and at most three
  for its 54-LED maximum (19 colours per chunk), not "2-4 chunks". For that reason a pack zone
  cannot be shorter than 20 LEDs. The Trio and the Quad read replies with a 250 ms timeout,
  not 100 ms.
- linux_thermaltake_riing `protocol.txt`: its sample report has `0x73` in the last of its 64
  bytes. It is not a simple XOR or sum of the rest, and OpenRGB's 65-byte zero-padded reports
  have zero there; the packs follow OpenRGB.
- OpenRGB names every first-generation unit "Thermaltake Riing" and every Trio unit
  "Thermaltake Trio" (the Quad takes its name from the HID strings), and it registers the ids
  without an interface or usage filter. It does not tell a Riing Plus fan from the Lumi and
  Pacific units or the TT Sync hub, and no source gives an LED count for a Riing Trio or
  Riing Quad fan.
