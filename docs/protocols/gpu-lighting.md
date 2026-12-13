# GPU lighting: NVIDIA illumination zones through NVAPI

Research notes for the experimental `nvapi_illum` driver
(`crates/lightsmith-drivers/src/os/nvapi.rs`, openspec change `add-broad-device-support`,
design D8). **Unverified on hardware.** Written from NVIDIA's public NVAPI SDK headers; no
call into `nvapi64.dll` was made while writing it.

## Device identification

| Item | Value |
| --- | --- |
| Manufacturer | NVIDIA GPUs (Founders Edition and board-partner cards) |
| Bus | Lightsmith `os` bus; device `os:10de:<pid4>:gpu<n>` (the NVML GPU device) |
| Transport | NVIDIA's `nvapi64.dll` (ships with the display driver in System32) |
| Interface | NVAPI "client illumination" functions, release 400 and later |
| Driver name | `nvapi_illum` (experimental) |

No USB or HID interface is involved: the display driver talks to the card's lighting
controller. Lightsmith never ships or bundles NVAPI; it loads the user's installed copy.

## Enabling

Both are needed; otherwise `nvapi64.dll` is never loaded and the GPU device stays the
sensors-only NVML device:

```toml
[sensors]
nvapi = true                # default true

[drivers]
enable = ["nvapi_illum"]    # or experimental = true
```

The board-partner `model` text (below) also comes from NVAPI, so it is present only when the
driver is enabled.

## Loading and function resolution

1. `LoadLibraryExW("nvapi64.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32)`: System32 only, never
   the working or program directory (same rule as `nvml.dll`).
2. `GetProcAddress(module, "nvapi_QueryInterface")`. This is the DLL's only public export;
   prototype `void* __cdecl nvapi_QueryInterface(unsigned int id)`. It is not declared in the
   SDK headers (the SDK's static `nvapi64.lib` calls it); the name and prototype are the ones
   every run-time NVAPI loader uses.
3. Each function is resolved by its id. A null result means the driver does not offer it.
4. `NvAPI_Initialize()` once; `NvAPI_Unload()` once when the library object is dropped. The
   module is released only if unload succeeded.

All functions are `__cdecl` returning `NvAPI_Status` (`int`, `NVAPI_OK = 0`). The header does
not state thread safety, so Lightsmith serialises every call behind one mutex.

### Function ids (from `nvapi_interface.h`)

| Function | Id | Use |
| --- | --- | --- |
| `NvAPI_Initialize` | `0x0150e828` | required |
| `NvAPI_Unload` | `0xd22bdd7e` | required |
| `NvAPI_EnumPhysicalGPUs` | `0xe5ac921f` | required |
| `NvAPI_GPU_GetBusId` | `0x1be0b8e5` | required (match to NVML) |
| `NvAPI_GPU_GetPCIIdentifiers` | `0x2ddfb66e` | required (partner `model`) |
| `NvAPI_GPU_GetFullName` | `0xceee8e9f` | optional (probe output) |
| `NvAPI_GPU_ClientIllumDevicesGetInfo` | `0xd4100e58` | optional (probe output) |
| `NvAPI_GPU_ClientIllumZonesGetInfo` | `0x4b81241b` | optional (zone names) |
| `NvAPI_GPU_ClientIllumZonesGetControl` | `0x3dbf5764` | lighting |
| `NvAPI_GPU_ClientIllumZonesSetControl` | `0x197d065e` | lighting (the only write) |

Deliberately **not** resolved: `NvAPI_GPU_ClientIllumDevicesSetControl` (`0x57024c62`, device
sync settings) and the older `NvAPI_GPU_SetIllumination`.

### Prototypes used

```c
NvAPI_Status NvAPI_EnumPhysicalGPUs(NvPhysicalGpuHandle h[64], NvU32 *pGpuCount);
NvAPI_Status NvAPI_GPU_GetFullName(NvPhysicalGpuHandle h, char szName[64]);
NvAPI_Status NvAPI_GPU_GetPCIIdentifiers(NvPhysicalGpuHandle h, NvU32 *pDeviceId,
    NvU32 *pSubSystemId, NvU32 *pRevisionId, NvU32 *pExtDeviceId);
NvAPI_Status NvAPI_GPU_GetBusId(NvPhysicalGpuHandle h, NvU32 *pBusId);
NvAPI_Status NvAPI_GPU_ClientIllumDevicesGetInfo(NvPhysicalGpuHandle h,
    NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS *p);
NvAPI_Status NvAPI_GPU_ClientIllumZonesGetInfo(NvPhysicalGpuHandle h,
    NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS *p);
NvAPI_Status NvAPI_GPU_ClientIllumZonesGetControl(NvPhysicalGpuHandle h,
    NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS *p);
NvAPI_Status NvAPI_GPU_ClientIllumZonesSetControl(NvPhysicalGpuHandle h,
    NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS *p);
```

`NvPhysicalGpuHandle` is an opaque pointer. `NvU32` is 32-bit, `NvU16` 16-bit, `NvU8` 8-bit;
every enum is 4 bytes.

## Structures (64-bit Windows)

`nvapi.h` wraps its declarations in `#pragma pack(push, 8)`, which is natural alignment for
everything below (the largest member is 4 bytes). Versions are
`MAKE_NVAPI_VERSION(type, ver) = sizeof(type) | (ver << 16)`. Sizes and offsets were computed
by hand and are asserted at compile time in `nvapi.rs`; a unit test checks the version values.

### `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_V1` (4424 bytes, version `0x00011148`)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | `version` |
| 4 | 4 | `numIllumDevices` |
| 8 | 64 | `rsvd` |
| 72 | 32 × 136 | `devices[32]`: `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_V1` |

`NV_GPU_CLIENT_ILLUM_DEVICE_INFO_V1` (136): `type` @0 (device type enum), `ctrlModeMask` @4,
`data` union @8 (64: `mcuv10.i2cDevIdx`, `gpioPwmRgbwv10.gpioPin{Red,Green,Blue,White}`,
`gpioPwmSingleColorv10.gpioPinSingleColor`), `rsvd[64]` @72.

### `NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_V1` (4552 bytes, version `0x000111C8`)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | `version` |
| 4 | 4 | `numIllumZones` |
| 8 | 64 | `rsvd` |
| 72 | 32 × 140 | `zones[32]`: `NV_GPU_CLIENT_ILLUM_ZONE_INFO_V1` |

`NV_GPU_CLIENT_ILLUM_ZONE_INFO_V1` (140): `type` @0 (zone type), `illumDeviceIdx` @4 (u8),
`provIdx` @5 (u8), 2 padding bytes, `zoneLocation` @8, `data` union @12 (64, one reserved
byte per zone type), `rsvd[64]` @76.

### `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_V1` (6476 bytes, version `0x0001194C` = 72012)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | `version` |
| 4 | 4 | bit fields: `bDefault : 1` (bit 0), `rsvdField : 31` (bits 31:1) |
| 8 | 4 | `numIllumZonesControl` |
| 12 | 64 | `rsvd` |
| 76 | 32 × 200 | `zones[32]`: `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_V1` |

`bDefault = 1` reads or writes the card's power-on default; `0` the currently active
settings. MSVC allocates bit fields from the least significant bit, so `bDefault` is bit 0 of
the word at offset 4.

`NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_V1` (200): `type` @0, `ctrlMode` @4, `data` union @8 (128),
`rsvd[64]` @136. The `data` union holds one 128-byte struct per zone type, each a 64-byte
union (manual parameters or piecewise-linear parameters) followed by `rsvd[64]`:

| Zone type | Manual parameters at `data` offset 0 | Piecewise-linear struct |
| --- | --- | --- |
| RGB | `colorR, colorG, colorB, brightnessPct` (4 × u8) | 2 × 4 colours + 20 = 28 |
| COLOR_FIXED | `brightnessPct` (u8) | 2 × 1 + 2 pad + 20 = 24 |
| RGBW | `colorR, colorG, colorB, colorW, brightnessPct` (5 × u8) | 2 × 5 + 2 pad + 20 = 32 |
| SINGLE_COLOR | `brightnessPct` (u8) | 2 × 1 + 2 pad + 20 = 24 |

`..._DATA_PIECEWISE_LINEAR` (20): `cycleType` @0 (enum), `grpCount` @4 (u8), 1 pad,
`riseTimems` @6, `fallTimems` @8, `ATimems` @10, `BTimems` @12, `grpIdleTimems` @14,
`phaseOffsetms` @16 (u16 each), 2 pad.

So in a zone control entry the manual colour bytes sit at entry offset 8 onwards.

### Enumerations

| Enum | Values |
| --- | --- |
| Control mode | `MANUAL = 0` (`MANUAL_RGB`, deprecated alias), `PIECEWISE_LINEAR = 1`, `INVALID = 0xFF` |
| Zone type | `INVALID = 0`, `RGB = 1`, `COLOR_FIXED = 2`, `RGBW = 3`, `SINGLE_COLOR = 4` |
| Device type | `INVALID = 0`, `MCUV10 = 1`, `GPIO_PWM_RGBW_V10 = 2`, `GPIO_PWM_SINGLE_COLOR_V10 = 3` |
| Zone location | `GPU_TOP_0 = 0x00`, `GPU_FRONT_0 = 0x08`, `GPU_BACK_0 = 0x0C`, `SLI_TOP_0 = 0x20`, `INVALID = 0xFFFFFFFF`; bits 1:0 number, 4:2 place, 7:5 GPU/SLI |
| Piecewise cycle | `HALF_HALT = 0`, `FULL_HALT = 1`, `FULL_REPEAT = 2`, `INVALID = 0xFF` |

## What Lightsmith does

### Matching NVAPI GPUs to NVML devices

The NVML device knows its PCI bus (`nvmlPciInfo_t.bus`). For it, Lightsmith enumerates the
NVAPI physical GPUs and picks the one whose `NvAPI_GPU_GetBusId` equals that bus. The PCI
domain is not compared (NVAPI does not report it; consumer systems use domain 0). No match:
the device stays as NVML describes it.

### Device description

No second GPU device is created. The NVML device `os:10de:<pid4>:gpu<n>` gains:

- `model`: `"<Partner> <svid>:<ssid>"` from the subsystem word of
  `NvAPI_GPU_GetPCIIdentifiers` (subsystem vendor id in the low 16 bits, subsystem device id
  in the high 16), lower-case hex, for example `Gigabyte 1458:4183`. Unknown vendor:
  `"<svid>:<ssid>"`. The catalog matches `model` exactly (case-insensitive) and otherwise
  falls back to bus+vid+pid, so the existing `nvidia/geforce-rtx-5070-ti` entry (no `model`)
  keeps matching, and a future per-board entry can add `"model": "Gigabyte 1458:4183"`.
- Lighting, only when `ZonesGetControl` succeeds and reports zones whose type is RGB, RGBW or
  SINGLE_COLOR (and `ZonesSetControl` exists): one single-LED zone per such zone, named from
  `zoneLocation` ("Top", "Front", "Back", "SLI bridge", with " 2".." 4" for numbers 1..3)
  when it decodes to a header-defined place and is unique, else "Zone N" (N = NVAPI zone
  index + 1). Names come from `ZonesGetInfo`; if that call is missing or fails, the zone list
  comes from `ZonesGetControl` with "Zone N" names. A zone whose info and control types
  disagree is not exposed. COLOR_FIXED zones are never exposed (they only dim). Mode list
  `["Direct"]`, caps `direct`, `per_led`, RGB frames, `min_frame_interval` 100 ms.
- No zones, or any query failure: the device is exactly the zoneless sensors device (no
  error status).

### Writing a frame

Read-modify-write, one get and one set per changed frame (identical frames are skipped):

1. `ZonesGetControl` with `version = 0x0001194C`, `bDefault = 0` (active settings).
2. For each exposed zone only: check its type is unchanged, set `ctrlMode = MANUAL` and write
   the manual parameters:
   - RGB: `colorR/G/B` from the frame, `brightnessPct = 100`.
   - RGBW: `colorR/G/B` from the frame, `colorW = 0`, `brightnessPct = 100`. The device
     format is RGB; white is left off (OpenRGB notes some RGBW-reporting cards ignore white).
   - SINGLE_COLOR: `brightnessPct` = brightest channel × 100 / 255, rounded.
3. Clear `bDefault`, set `version`, then `ZonesSetControl` on the same struct. Every other byte
   (other zones, piecewise data, reserved fields, `rsvdField`) is passed back as read. The
   setter refuses a struct with `bDefault` set.

Lightsmith brightness is applied in software by the engine before the frame reaches the
driver.

## Safety notes

- Volatile only: writes target the active settings (`bDefault = 0`). The card's stored default
  is never written. No device-sync, firmware, flash or EEPROM function is resolved or called.
- Nothing is written at open; the first write happens with the first frame.
- Off by default (`nvapi_illum` is experimental); `[sensors] nvapi = false` also keeps the DLL
  unloaded.

## Board partners (PCI subsystem vendor id)

Checked against the PCI ID database (`pci.ids`, pciutils/pciids @
`756d4709a9f0f455400e5dc114f9999da8015c5d`, dated 2026-12-12) and cross-checked with OpenRGB
`pci_ids/pci_ids.h` (GPL-2.0-or-later; facts only).

| Subsystem vendor | Partner (as published) | pci.ids name |
| --- | --- | --- |
| `1043` | ASUS | ASUSTeK Computer Inc. |
| `1462` | MSI | Micro-Star International Co., Ltd. [MSI] |
| `1458` | Gigabyte | Gigabyte Technology Co., Ltd |
| `3842` | EVGA | EVGA Corporation |
| `19da` | Zotac | ZOTAC International (MCO) Ltd. |
| `196e` | PNY | PNY |
| `1569` | Palit | Palit Microsystems Inc. |
| `10b0` | Gainward | CardExpert Technology (Gainward subsystem entries) |
| `1b4c` | Galax | GALAX (also sold as KFA2) |
| `7377` | Colorful | Shenzhen Colorful Yugong Technology and Development Co. |
| `10de` | NVIDIA | NVIDIA Corporation (Founders Edition; some partner boards too) |
| `1da2` | Sapphire | Sapphire Technology Limited |
| `174b` | Sapphire | PC Partner Limited / Sapphire Technology |
| `148c` | PowerColor | Tul Corporation / PowerColor |
| `1682` | XFX | XFX Pine Group Inc. |
| `1849` | ASRock | ASRock Incorporation |

Left out: Inno3D. The suggested `1acc` is "Point of View BV" in pci.ids, and no reliable
source tied an Inno3D id to its cards. Note that some Palit/Gainward/PNY boards report the
NVIDIA subsystem vendor `10de`, so `model` names the subsystem vendor, not always the seller.

## Partner cards and I2C

Most partner cards (Gigabyte, ASUS, MSI, EVGA, Zotac and others) do not expose their LEDs as
NVAPI illumination zones: their lighting MCU sits on the GPU's I2C bus and vendor tools drive
it with `NvAPI_I2CWriteEx` / `NvAPI_I2CReadEx`. That path is per-partner protocol work.

### NVAPI I2C transport

- Functions: `NvAPI_I2CWriteEx` (`0x283ac65a`) and `NvAPI_I2CReadEx` (`0x4d7b0709`), both
  `NvAPI_Status (NvPhysicalGpuHandle, NV_I2C_INFO_V3 *, NvU32 *unknown)`. They are resolved by
  id with the rest of NVAPI and are optional: a driver without them means "no I2C", and the GPU
  stays as it is.
- `NV_I2C_INFO_V3` is 64 bytes on x64 and its version word is `0x00030040`; field offsets are
  in docs/protocols/gigabyte.md §1 and asserted in `os/nvapi/i2c.rs`.
- Every transfer is a raw block on GPU port 1: `is_ddc_port = 0`, `port_id = 1`,
  `is_port_id_set = 1`, no register address (`NULL`, size 0), 8-bit address `addr << 1`,
  default speed (`i2c_speed = 0xFFFF`, `i2c_speed_khz = 0`). Reads must return the full length
  asked for. Calls go through the same mutex as every other NVAPI call.
- The bus is exposed as the shared `I2cBus` trait (plain write and read only), so partner
  protocols are written once against that trait and can later run over an AMD card's bus.

### Gigabyte (`gigabyte_gpu`, experimental)

Gigabyte RTX 50 / RX 9000 boards (RGB Fusion 2 "Blackwell", I2C `0x75`) are driven by the
experimental driver `gigabyte_gpu`; full details in docs/protocols/gigabyte.md §1 "What
Lightsmith does". In short:

```toml
[sensors]
nvapi = true                  # default true

[drivers]
enable = ["gigabyte_gpu"]     # or experimental = true

[gigabyte_gpu.layout]         # optional: correct or set a card's layout
"1458:4183" = "gaming"
```

- With the driver switched off, no NVAPI I2C function is called; a Gigabyte board of the
  supported generation gets a status hint naming the driver and the `[drivers]` line. The
  board's subsystem id comes from NVML, so this needs no NVAPI call.
- With it on: one plain 4-byte read at `0x75` (read-only detection), then the handshake (one
  64-byte write, one 4-byte read). Any failure leaves the GPU without lighting zones, with a log
  line and a hint.
- Precedence: NVAPI illumination zones win when `nvapi_illum` is allowed and the card reports
  at least one; otherwise `gigabyte_gpu` is tried.
- `nvapi64.dll` is loaded when `nvapi_illum` is allowed (any NVIDIA GPU) or when `gigabyte_gpu`
  is allowed and a claimed Gigabyte board is present.
- The `model` of the GPU device (`Gigabyte 1458:4183`) is filled whenever NVAPI is loaded.

Run `cargo run -p lightsmith-drivers --example nvapi-probe` (read-only) to see what a card
reports through illumination, and `cargo run -p lightsmith-drivers --example gigabyte-gpu-probe`
(one 4-byte I2C read per Gigabyte GPU; `-- --handshake` adds the handshake) for the I2C side.

Other partners (`nvapi_i2c_<partner>` names in design D8) are not implemented.

## Sources and licences

| Source | Licence | Used for |
| --- | --- | --- |
| NVIDIA NVAPI SDK, <https://github.com/NVIDIA/nvapi> @ `51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e`: `nvapi.h`, `nvapi_lite_common.h`, `nvapi_interface.h` | MIT (SPDX header in each file; `License.txt`) | ids, prototypes, struct layouts, enums. The `#[repr(C)]` declarations in `nvapi.rs` are a translation and carry the MIT notice. The headers are not committed. |
| PCI ID database, <https://github.com/pciutils/pciids> | GPL-2.0-or-later / BSD-3-Clause (dual) | subsystem vendor names |
| OpenRGB `Controllers/NVIDIAIlluminationController/*`, `pci_ids/pci_ids.h` @ `fbe93df29f3362c0b9b787700989ee6106deb1b6` | GPL-2.0-or-later | cross-check only: zone-control version 72012, subsystem word split, RGBW-white behaviour, which cards report zones. No code ported. |
| OpenRGB `i2c_smbus/Windows/i2c_smbus_nvapi.cpp` / `.h` @ `fbe93df29f3362c0b9b787700989ee6106deb1b6` | GPL-2.0-or-later (tag in each file) | the NVAPI I2C transport, ported into `os/nvapi/i2c.rs` (port header there) |
| OpenRGB `dependencies/NVFC/nvapi.h` @ same commit | no licence tag | facts only: `NV_I2C_INFO_V3` field order and types, function ids. No code ported. |

## Confidence

| Fact | Confidence | Basis |
| --- | --- | --- |
| Function ids | High | `nvapi_interface.h` |
| Struct sizes, offsets, versions | High | computed from `nvapi.h`; zone-control version matches OpenRGB's working value 72012 |
| `bDefault` is bit 0 of the word at offset 4 | High | MSVC bit-field layout |
| `nvapi_QueryInterface` export and prototype | High | universal for run-time NVAPI loaders; not in the SDK headers |
| Subsystem word: vendor low 16, device high 16 | High | PCI config layout; OpenRGB uses the same split |
| `GetBusId` equals NVML `pciInfo.bus` | Medium | both report the PCI bus number; not checked on hardware |
| `ZonesGetInfo` and `ZonesGetControl` index the same zones | Medium | same `NUM_ZONES_MAX` arrays; header does not say so explicitly |
| Manual mode + 100 % brightness shows the colour | Medium | OpenRGB does the same with a user brightness |
| Partner cards (non-FE) report no zones | Medium | OpenRGB lists mostly FE and a few Palit/Gainward/PNY cards |
| Thread safety | Unknown | not documented; all calls serialised |
