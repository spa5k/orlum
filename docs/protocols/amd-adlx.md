# AMD graphics cards through ADLX

Research notes for the experimental `adlx` driver (`crates/orlum-drivers/src/os/adlx.rs`)
and the GPU I2C lighting drivers that use it (`crates/orlum-drivers/src/os/gpu_i2c/`).
Written from AMD's public ADLX SDK headers and from OpenRGB's AMD ADL I2C bus. **No lighting
controller has been driven through this path.** On a machine with an AMD integrated GPU and
ADLX 1.4.0.121, the default-mode probe (`examples/adlx-probe.rs`, no `--read`) loaded the
library, initialised it, enumerated the GPU and read its identity, obtained its I2C interface
and its `IADLXI2C::Version` (1.1), and terminated cleanly. That confirms the export names,
`ADLXInitialize` with SDK version 1.0.5.30, and the vtable slots of `IADLXSystem::GetGPUs` /
`GetI2C`, `IADLXGPUList`, the `IADLXGPU` getters and `IADLXI2C::Version` on a real runtime.
Nothing else (metrics, `IsSupported`, `Read`, `Write`) has been called on hardware.

## Sources

| Source | Licence | Used for |
| --- | --- | --- |
| ADLX SDK, <https://github.com/GPUOpen-LibrariesAndSDKs/ADLX>, commit `58f816d5e2d362cdd8ab6962bda0d16d0705d79f` (SDK 2.0.0.125): `SDK/Include/ADLX.h`, `ADLXDefines.h`, `ISystem.h`, `ICollections.h`, `II2C.h`, `IPerformanceMonitoring.h` | MIT | DLL name, exports, `ADLX_RESULT`, `ADLX_I2C_LINE`, vtable layouts, reference-counting rules |
| ADLX SDK tag `v1.0` (SDK 1.0.5.30), same headers | MIT | the vtable prefixes used are identical to the current headers, so 1.0.5.30 is the version passed to `ADLXInitialize` |
| ADLX SDK `SDK/ADLXHelper/Windows/C/ADLXHelper.c`, `Samples/C/I2C/I2C/mainI2C.c`, `Samples/C/PerformanceMonitoring/PerfGPUMetrics/mainPerfGPUMetrics.c` | MIT | call order (load, initialise, terminate), I2C call shape (8-bit address), current metrics without starting tracking |
| OpenRGB `i2c_smbus/Windows/i2c_smbus_amdadl.cpp` @ `fbe93df29f3362c0b9b787700989ee6106deb1b6` | GPL-2.0-or-later | which I2C line the lighting controllers sit on, clock speed, how SMBus transactions map onto the ADL offset/data fields |
| `docs/protocols/sapphire.md` and the OpenRGB Sapphire files it lists | GPL-2.0-or-later | Nitro Glow protocol (driver `sapphire_nitro_glow`) |

No AMD binary was downloaded, disassembled or added to the repository; the library is the one
the AMD display driver installs in System32.

## Enabling

```toml
[sensors]
adlx = true                          # default true

[drivers]
# disable = ["sapphire_nitro_glow"]  # no lighting; on by default
# disable = ["adlx"]                 # no AMD GPU device at all, and ADLX is not loaded
```

`amdadlx64.dll` is loaded only when `[sensors] adlx` is true **and** `[drivers]` allows `adlx`
or any GPU I2C lighting driver (`disable = ["adlx"]` wins). Both are on
by default, except in the Windows service (next section). A lighting driver that is switched off is never handed
the bus: the scan logs it and no I2C interface is requested.

### Not in the Windows service

On 2026-12-17 `amdadlx64.dll` 32.0.21030.2001 (ADLX 1.4) crashed the Orlum service on the owner's
PC twice (access violation inside the library): on the first rescan after the start, and when the GPU was
released. The same calls ran without a crash in a user's process (about ten runs: rescans,
readings every 50 ms, release on other threads). The cause is not known; the service account and
session 0 are the visible differences. So the service loads ADLX only when `[drivers] enable` names `adlx`
(`orlum driver enable adlx`); that includes the AMD lighting drivers. `orlumd run` and
`--standalone` load it by default.

## Devices

`os:1002:<pid4>:gpu<n>` (kind `gpu`, vendor `AMD`), `<n>` = position in ADLX's GPU list.
Only GPUs whose PCI vendor is `1002` are published. `model` is
`"<Partner> <svid>:<ssid>"` from the PCI subsystem ids (same table as the NVIDIA path; an
integrated GPU reports the motherboard maker), `firmware_version` is `VBIOS <version>`.
Properties, published only if the first sample answers: `temp.gpu`, `load.gpu`, `fan.1.rpm`.

## Loading

1. `LoadLibraryExW("amdadlx64.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32)` (`ADLX_DLL_NAMEW` on
   `_M_AMD64`). Missing library: an `info` log, no AMD devices.
2. Exports (`ADLX_CDECL_CALL`): `ADLXInitialize(adlx_uint64 version, IADLXSystem** system)`
   and `ADLXTerminate(void)` are required; `ADLXQueryFullVersion(adlx_uint64*)` and
   `ADLXQueryVersion(const char**)` are optional. `ADLXInitialize2`,
   `ADLXInitializeWithIncompatibleDriver` and `ADLXInitializeWithCallerAdl` are not used.
3. `ADLXInitialize(ADLX_MAKE_FULL_VER(1, 0, 5, 30), &system)`
   (`major << 48 | minor << 32 | release << 16 | build` = `0x0001_0000_0005_001e`). Success is
   `ADLX_SUCCEEDED`: `ADLX_OK` (0), `ADLX_ALREADY_ENABLED` (1) or `ADLX_ALREADY_INITIALIZED` (2).
4. `IADLXSystem::GetPerformanceMonitoringServices` once; the reference is kept until unload.
5. Unload: release every interface, then `ADLXTerminate()`; `FreeLibrary` only if terminate
   returns `ADLX_OK` (`ADLX_ORPHAN_OBJECTS` = 11 means something is still alive).

All ADLX calls are serialised by one lock (the SDK does not document thread safety for them).

## Interfaces and vtable slots

Every interface is a pointer to a struct whose first member is the vtable pointer. Methods are
`ADLX_STD_CALL` with `this` first. `IADLXInterface` slots: 0 `Acquire`, 1 `Release`,
2 `QueryInterface`. Out-interfaces are returned acquired and must be released once.

| Interface | Slots | Used |
| --- | --- | --- |
| `IADLXSystem` (no base, not ref-counted) | 12 | 1 `GetGPUs(IADLXGPUList**)`, 9 `GetPerformanceMonitoringServices(...)`, 11 `GetI2C(IADLXGPU*, IADLXI2C**)` |
| `IADLXGPU : IADLXInterface` | 19 | 1 `Release`, 3 `VendorId`, 7 `Name`, 9 `PNPString`, 13 `BIOSInfo(part, version, date)`, 14 `DeviceId`, 16 `SubSystemId`, 17 `SubSystemVendorId`, 18 `UniqueId(adlx_int*)` (strings: `const char**`, valid while the GPU interface lives) |
| `IADLXGPUList : IADLXList : IADLXInterface` | 13 | 1 `Release`, 3 `Size() -> adlx_uint`, 11 `At_GPUList(adlx_uint, IADLXGPU**)` |
| `IADLXI2C : IADLXInterface` | 8 | 1 `Release`, 3 `Version(int*, int*)`, 4 `IsSupported(line, address, adlx_bool*)`, 5 `Read`, 7 `Write` (6 `RepeatedStartRead` unused) |
| `IADLXPerformanceMonitoringServices : IADLXInterface` | 23 | 1 `Release`, 18 `GetCurrentGPUMetrics(IADLXGPU*, IADLXGPUMetrics**)` |
| `IADLXGPUMetrics : IADLXInterface` | 14 in v1.0 (15 later) | 1 `Release`, 4 `GPUUsage(double*)` %, 7 `GPUTemperature(double*)` °C, 11 `GPUFanSpeed(int*)` RPM |

`adlx_bool` is `uint8_t` in C; `ADLX_RESULT` and `ADLX_I2C_LINE` are C enums (`int`); `adlx_long`
is `long` (32-bit). The Rust declarations are checked by size/offset tests.

`ADLX_RESULT`: 0 OK, 1 ALREADY_ENABLED, 2 ALREADY_INITIALIZED, 3 FAIL, 4 INVALID_ARGS,
5 BAD_VER, 6 UNKNOWN_INTERFACE, 7 TERMINATED, 8 ADL_INIT_ERROR, 9 NOT_FOUND,
10 INVALID_OBJECT, 11 ORPHAN_OBJECTS, 12 NOT_SUPPORTED, 13 PENDING_OPERATION, 14 GPU_INACTIVE,
15 GPU_IN_USE, 16 TIMEOUT_OPERATION, 17 NOT_ACTIVE, 18 RESET_NEEDED.

PCI ids: `VendorId`/`DeviceId`/`SubSystemVendorId`/`SubSystemId` are documented as "four
hexadecimal digits"; Orlum accepts an optional `0x`. Any id a getter does not give is
taken from the `PNPString` hardware id `PCI\VEN_vvvv&DEV_dddd&SUBSYS_ssssSSSS&REV_rr`
(`SUBSYS_` = subsystem device, then subsystem vendor). On the test machine the getters
returned the same values as the hardware id.

## I2C

`IADLXI2C::Read`/`Write(ADLX_I2C_LINE line, adlx_int speed, adlx_int address, adlx_int offset,
adlx_int dataSize, adlx_byte* data)`; `IsSupported(line, address, adlx_bool*)`;
`Version(major, minor)`.

| Field | Value Orlum uses | Source |
| --- | --- | --- |
| line | `I2C_LINE_OEM` (1). Lines: 1 OEM, 2 OD_CONTROL, 3-7 OEM2-OEM6 | ADLXDefines.h; OpenRGB's ADL bus uses ADL line 1 ("location of the Aura chip"), and its Linux bus filter (`i2c_smbus/i2c_amd_gpu.h`) accepts only the amdgpu "OEM" buses |
| speed | 100 kHz | OpenRGB ADL bus |
| address | 7-bit address shifted left by one | II2C.h ("7-bit I2C slave device address which is shifted one bit to the left") |
| read | `offset` = register, `dataSize` = bytes to read | OpenRGB ADL bus (SMBus read = offset set to the command) |
| write | `offset` = 0, data = register byte followed by the value bytes | OpenRGB ADL bus (the register is sent as the first data byte) |
| size limit | none documented; Orlum caps one transfer at 128 bytes | Orlum |

Mapping of the `I2cBus` calls: read byte → `Read(offset 0, 1)`; read byte/word data →
`Read(offset reg, 1/2)`; send byte → `Write([value])`; write byte data →
`Write([reg, value])`; write word data → `Write([reg, lo, hi])`; write block data →
`Write([reg, len, data…])`; raw I2C write → `Write(data)` (offset 0, no register, e.g. a
64-byte RGB Fusion 2 packet); raw I2C read → `Read(offset 0, n)`. SMBus block read is not
offered.

Before handing the bus to a lighting driver, Orlum calls `IsSupported(OEM, address)` for
the driver's documented address and attaches no lighting if it answers false or fails.

### Unverified

- Whether ADLX sends the `offset` byte when it is 0, i.e. whether a write with offset 0 is a
  plain write of `data` (what OpenRGB relies on with ADL) and whether a read with offset 0 is
  a plain receive (Nitro Glow V1's mode register is `0x00`). ADLX takes the same fields as
  ADL's `ADLI2C`, so the ADL behaviour is assumed.
- Whether `IsSupported` returns true for lighting controller addresses (it is documented as
  "OEM device data can be read and written"). If it returns false on real cards, lighting
  stays off by design and the probe shows it.
- Whether ADLX accepts 64-byte writes (needed by RGB Fusion 2 "Blackwell" on Radeon RX 9000).
  If ADLX turns out to refuse what a protocol needs, the fallback is AMD ADL
  (`atiadlxx.dll`, `ADL2_Display_WriteAndReadI2C`), as OpenRGB uses; not implemented.
- Thread safety of ADLX (all calls are serialised anyway).
- The metrics slots (`GetCurrentGPUMetrics`, `GPUUsage`, `GPUTemperature`, `GPUFanSpeed`)
  have not been called on hardware.

## Lighting drivers on this bus

| Driver | Cards | Address | Notes |
| --- | --- | --- | --- |
| `sapphire_nitro_glow` | Sapphire Nitro+/Pure/Toxic RX 470 … RX 9070 XT (34 PCI subsystem rows) | `0x55` (V1), `0x28` (V3) | `docs/protocols/sapphire.md` |

Detection per GPU: PCI subsystem match (pure table lookup) → gate check → `GetI2C` →
`IsSupported` → the driver's documented read-only identification through the read-only bus
view → `open` (writes nothing). Writes start with the first frame or mode change. No driver
on this bus has a save command; `save_to_flash` is unsupported.

A new partner protocol is one module in `os/gpu_i2c/` plus one entry in `gpu_i2c::DRIVERS`
(for example Gigabyte's RGB Fusion 2 GPU protocols on AMD cards with subsystem vendor `1458`,
`docs/protocols/gigabyte.md`).

## AMD reference cards

The Radeon RX 6800 / 6800 XT reference cards drive their logo LED from a Cooler Master USB
controller (`2516:014d`, HID interface 1), not over the GPU's I2C bus. That one is a
protocol pack: `assets/protocols/coolermaster/coolermaster_radeon_rx6000.toml` (facts in
`docs/protocols/cooler-master.md`, family 6). The RX 6900 XT reference variant (`2516:015b`)
is left out because the same PID is listed for a Cooler Master keyboard. No source documents
an I2C lighting controller on AMD reference cards.
