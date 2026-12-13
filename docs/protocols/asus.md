# ASUS protocol notes

ASUS (USB vendor id `0b05`, plus legacy OEM id `195d` on two old peripherals) splits into seven protocol worlds. (1) **Aura USB motherboard / addressable-header controllers** (`0b05:1867`, `1872`, `18a3`, `18a5`, `18f3`, `1939`, `19af`, `1aa6`, `1bed`, cooler `1b29`, Aura Terminal `1889`): plain 65-byte HID output reports with report id `0xEC`, a config-table read (`0xB0`) that reports LED counts, a firmware string read (`0x82`), a per-LED direct mode (`0x40`, up to 20 RGB LEDs per packet, apply flag on the last packet) and effect mode `0x35`/`0x3B`. (2) **Aura SMBus** (ENE controllers on DRAM modules, motherboards and GPUs): a 16-bit-register byte/block SMBus protocol with a fixed register map (device string `0x1000`, config table `0x1C00`, direct colours `0x8000`/`0x8100` in **R,B,G** order, mode/speed/direction at `0x8021`-`0x8023`, apply `0x80A0`) and an apply register whose value `0x01` applies and `0xAA` **saves to flash**. (3) **Aura Core laptops** (`0b05:1854/1866/1869`, SCAR etc.): 64-byte HID **feature** reports with report id `0x5D`, commands `0xB3`/`0xB4`/`0xB5`/`0xBA`/`0xBC`/`0xBD`, 168-key direct frames in 11 packets of 16 RGB triplets. (4) **TUF laptops** through the Windows ATK WMI interface (`\\.\ATKACPI`, device ids `0x00100056`/`0x00100057`, save magic `0xB4`). (5) **Aura USB peripherals** - ROG/TUF keyboards (65-byte reports, per-key direct `0xC0 0x81`, save command `0x50 0x55` writes flash), mice (`0x51 0x29` per-LED packets, save `0x50 0x03`), Balteus mousepads (report id `0xEE`), ROG Throne headset stands, two monitor generations (8-byte feature reports `0x03`, or the `0xEC` protocol), ROG Ryuo/Ryujin coolers and ROG Strix LC pumps (both reuse `0xEC` families), and the ROG Ally handheld (report ids `0x5A`/`0x5D` feature reports). (6) **Legacy peripherals** (Cerberus Mech, Strix Claw, Sagaris GK1100) with small feature/output-report protocols. (7) The **Aura SDK** (COM `aura.sdk.1`, type library `AuraServiceLib`) is the vendor-supported third-party path: it ships inside Armoury Crate / LightingService, and any program may call it, but it requires ASUS software installed and a running Windows service. Best first implementations for Lightsmith: Aura USB motherboards/addressable headers (fully documented, no flash writes), then Aura SMBus DRAM/motherboard/GPU (needs an SMBus backend, beware the `0xAA` save value), Aura Core laptops, then Aura USB keyboards/mice; the Aura SDK is an optional bridge, never a primary path.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`); every file listed below was checked for its SPDX tag in the first 15 lines - **all are `GPL-2.0-or-later` unless marked otherwise**, so Lightsmith may port from them:

- `Controllers/AsusAuraUSBController/AsusAuraUSBController/AsusAuraUSBController.h` / `.cpp` - `SPDX-License-Identifier: GPL-2.0-or-later` (base class: config table `0xB0`, firmware `0x82`, direct `0x40`, apply flag `0x80`, 8-bit overflow `0x10`, 20 LEDs/packet)
- `Controllers/AsusAuraUSBController/AsusAuraUSBController/AsusAuraMainboardController.h` / `.cpp` - `GPL-2.0-or-later` (effect `0x35`, colour `0x36`, commit `0x3F`, gen1 init `0x52 0x53`, config-table offsets `0x1B`/`0x1D`/`0x02`)
- `Controllers/AsusAuraUSBController/AsusAuraUSBController/AsusAuraAddressableController.h` / `.cpp` - `GPL-2.0-or-later` (addressable-only effect mode `0x3B`)
- `Controllers/AsusAuraUSBController/AsusAuraUSBController/AsusAuraUSBControllerDetect.cpp` - `GPL-2.0-or-later` (motherboard/addressable/monitor/terminal PIDs, usage page `0xFF72` usage `0x00A1` for `19af`)
- `Controllers/AsusAuraUSBController/AsusAuraUSBController/RGBController_AsusAuraUSB.cpp` - `GPL-2.0-or-later` (Aura mode table)
- `Controllers/AsusAuraUSBController/AsusAuraKeyboardController/AsusAuraKeyboardController.cpp` / `AsusAuraKeyboardControllerDetect.cpp` - `GPL-2.0-or-later` (keyboard packets `0x12`, `0x51 0x2C`, `0xC0 0x81`, save `0x50 0x55`; all 29 keyboard PIDs)
- `Controllers/AsusAuraUSBController/AsusAuraMouseController/AsusAuraMouseController.cpp` / `AsusAuraMouseControllerDetect.cpp` / `AsusAuraMouseDevices.h` - `GPL-2.0-or-later` (mouse packets `0x51 0x28`, `0x51 0x29`, save `0x50 0x03`; all mouse PIDs)
- `Controllers/AsusAuraUSBController/AsusAuraMouseGen1Controller/AsusAuraMouseGen1Controller.cpp` - `GPL-2.0-or-later` (Spatha/Strix Evolve generation-1 packets `0x0C ...`)
- `Controllers/AsusAuraUSBController/AsusAuraMousematController/AsusAuraMousematController.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (Balteus, report id `0xEE`)
- `Controllers/AsusAuraUSBController/AsusAuraHeadsetStandController/AsusAuraHeadsetStandController.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (ROG Throne)
- `Controllers/AsusAuraUSBController/AsusAuraMonitorController/AsusAuraMonitorController.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (XG27/PG32UQ feature-report family)
- `Controllers/AsusAuraUSBController/AsusAuraRyuoAIOController/AsusAuraRyuoAIOController.h` / `.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (Ryuo/Ryujin: `0x3B` + program id `0x22`, direct `0x40`, status read `0x01 0x02`)
- `Controllers/AsusAuraUSBController/AsusROGStrixLCController/AsusROGStrixLCController.h` / `.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (ROG Strix LC, PID `879e`, direct with trailing `0x77 0x10 0xF3`)
- `Controllers/AsusAuraUSBController/AsusROGAllyController/AsusROGAllyController.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (ROG Ally / Ally X feature reports `0x5A`/`0x5D`)
- `Controllers/AsusAuraCoreController/AsusAuraCoreController/AsusAuraCoreController.h` / `.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (Aura Core commands, GA15DH handshake)
- `Controllers/AsusAuraCoreController/AsusAuraCoreLaptopController/AsusAuraCoreLaptopController.h` / `.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (Aura Core laptop: report `0x5D`, commands `0xB3`-`0xBD`, 168-key direct frames)
- `Controllers/AsusAuraCoreController/AsusAuraCoreLaptopController/AsusAuraCoreLaptopDevices.cpp` - **untagged** (no SPDX header in the first 15 lines; only used to confirm that keyboard LED indices are per-key model values - do not port from this file)
- `Controllers/AsusAuraGPUController/AsusAuraGPUController.h` / `.cpp` / `...Detect.cpp` - `GPL-2.0-or-later` (Aura GPU SMBus registers `0x04`-`0x0E`, magic value `0x1589`)
- `Controllers/AsusMonitorController/AsusMonitorController.cpp` / `AsusMonitorControllerDetect.cpp` - `GPL-2.0-or-later` (newer `0xEC` monitor family PIDs)
- `Controllers/AsusTUFLaptopController/AsusTUFLaptopController_Windows.cpp` / `.h` / `AsusTUFLaptopDetect_Windows.cpp` - `GPL-2.0-or-later` (ATK WMI: device ids, mode/speed/power constants, save magic `0xB4`)
- `Controllers/AsusLegacyUSBController/AsusCerberusKeyboardController/AsusCerberusKeyboardController.cpp` - `GPL-2.0-or-later` (`195d:2047`)
- `Controllers/AsusLegacyUSBController/AsusSagarisKeyboardController/AsusSagarisKeyboardController.cpp` - `GPL-2.0-or-later` (`0b05:1835`)
- `Controllers/AsusLegacyUSBController/AsusStrixClawController/AsusStrixClawController.cpp` - `GPL-2.0-or-later` (`195d:1016`)
- `Controllers/ENESMBusController/ENESMBusController.h` / `.cpp` - `GPL-2.0-or-later` (the Aura SMBus / ENE register map, apply `0x01`, save `0xAA`, RBG colour order, controller string table)
- `Controllers/ENESMBusController/ENESMBusControllerDetect.cpp` - `GPL-2.0-or-later` (SMBus addresses `0x40`/`0x4e`/`0x4f`/`0x67`, DRAM remap via `0x77`, GPU PCI-subsystem table)
- `Controllers/ENESMBusController/ENESMBusInterface/ENESMBusInterface.h` / `ENESMBusInterface_i2c_smbus.cpp` - `GPL-2.0-or-later` (register addressing: 16-bit register word to command `0x00`, value at command `0x01`/`0x81`)
- `Controllers/ENESMBusController/ROGArionDetect.cpp` / `ENESMBusInterface_ROGArion.cpp` - `GPL-2.0-or-later` (ROG Arion NVMe enclosure over SCSI pass-through)
- `Controllers/FaustusController/RGBController_Faustus_Linux.cpp` - `GPL-2.0-or-later` (Linux-only ACPI "faustus" TUF keyboard path; Windows equivalent is the ATK WMI driver above)
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

ASUS official - Aura SDK developer portal (v3.1), fetched 2026-12-13:

- Overview / installation: https://www.asus.com/microsite/aurareadydevportal/index.html and https://www.asus.com/microsite/aurareadydevportal/installation.html
- COM class reference (`AuraServiceLib::AuraSdk`, CLSID `{05921124-5057-483E-A037-E9497B523590}`, ProgID `aura.sdk.1`): https://www.asus.com/microsite/aurareadydevportal/class_aura_service_lib_1_1_aura_sdk.html
- Type library (`AuraServiceLib`, LIBID `{F1AA5209-5217-4B82-BA7E-A68198999AFA}`, `IAuraSdk::SwitchMode`/`Enumerate` semantics and device-type ids): https://www.asus.com/microsite/aurareadydevportal/interface_aura_service_lib_1_1_i_aura_sdk.html and https://www.asus.com/microsite/aurareadydevportal/namespace_aura_service_lib.html
- C++ / C# / Python tutorials (colour format `0x00GGBBRR`, `Apply()`, `ReleaseControl()`): https://www.asus.com/microsite/aurareadydevportal/tutorial_cpp.html, `.../tutorial_csharp.html`, `.../tutorial_python.html`

Vendor software (static inspection only, never executed):

- `Lighting_Control_1.07.84_v2.zip` (207,956,594 bytes), ASUS download - details in the Vendor software section.

Other background (not used for packet facts): OpenRGB wiki https://gitlab.com/CalcProgrammer1/OpenRGB/-/wikis; asus-linux `rog-aura` USB power-state packing is credited inside the OpenRGB source comments (https://gitlab.com/asus-linux/asusctl).

## Device table

Kind values follow the Lightsmith device-kind table. All USB rows are HID unless noted. Motherboard rows are per-controller-generation PIDs; each PID covers many board models (identified at run time via DMI board name). SMBus rows have no USB VID:PID; they are located by I2C address and PCI subsystem, which is shown instead.

### Motherboards / addressable headers / Aura Terminal (Aura USB, report id `0xEC`, 65-byte reports)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS Aura addressable-header controller (many boards, gen 1) | motherboard | 0b05:1867 | HID output | Aura USB addressable | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura addressable-header controller (gen 2) | motherboard | 0b05:1872 | HID output | Aura USB addressable | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura addressable-header controller (gen 3) | motherboard | 0b05:18a3 | HID output | Aura USB addressable | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura addressable-header controller (gen 4) | motherboard | 0b05:18a5 | HID output | Aura USB addressable | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura motherboard controller (gen 1) | motherboard | 0b05:18f3 | HID output | Aura USB motherboard | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura motherboard controller (gen 2) | motherboard | 0b05:1939 | HID output | Aura USB motherboard | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura motherboard controller (gen 3) | motherboard | 0b05:19af | HID output (usage page `ff72`, usage `00a1`) | Aura USB motherboard | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura motherboard controller (gen 4) | motherboard | 0b05:1aa6 | HID output | Aura USB motherboard | OpenRGB AsusAuraUSBControllerDetect |
| ASUS Aura motherboard controller (gen 5) | motherboard | 0b05:1bed | HID output | Aura USB motherboard | OpenRGB AsusAuraUSBControllerDetect |
| ASUS ROG Aura Terminal (4x ARGB external controller) | fan_hub | 0b05:1889 | HID output | Aura USB addressable | OpenRGB AsusAuraUSBControllerDetect |
| ASUS ROG Strix LC III (pump lighting) | cooler | 0b05:1b29 | HID output | Aura USB motherboard (same protocol) | OpenRGB AsusAuraUSBControllerDetect |

### Keyboards (Aura USB, report id `0x00`, 65-byte reports, interface 1 usage page `ff00`; TUF K1/K5 use interface 2)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS ROG Azoth (USB) | keyboard | 0b05:1a83 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Azoth (2.4 GHz) | keyboard | 0b05:1a85 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Claymore | keyboard | 0b05:184d | HID output | Aura USB keyboard (Claymore variant) | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Falchion (wired) | keyboard | 0b05:193c | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Falchion (wireless) | keyboard | 0b05:193e | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Flare | keyboard | 0b05:1875 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Flare PNK LTD | keyboard | 0b05:18cf | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Flare CoD BO4 | keyboard | 0b05:18af | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Flare II | keyboard | 0b05:19fe | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Flare II Animate | keyboard | 0b05:19fc | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope | keyboard | 0b05:18f8 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope TKL | keyboard | 0b05:190c | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope TKL PNK LTD | keyboard | 0b05:1954 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope NX TKL Moonlight White | keyboard | 0b05:19d0 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope RX | keyboard | 0b05:1951 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope RX EVA-02 | keyboard | 0b05:1b12 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope RX TKL Wireless Deluxe | keyboard | 0b05:1a05 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope NX Wireless Deluxe (USB) | keyboard | 0b05:19f6 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope NX Wireless Deluxe (2.4 GHz) | keyboard | 0b05:19f8 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope II | keyboard | 0b05:1ab3 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope II RX | keyboard | 0b05:1ab5 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope II 96 Wireless (USB) | keyboard | 0b05:1aae | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS ROG Strix Scope II 96 RX Wireless (USB) | keyboard | 0b05:1b78 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K1 (3-zone) | keyboard | 0b05:1945 | HID output | Aura USB keyboard (3-zone) | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K3 | keyboard | 0b05:194b | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K3 Gen II | keyboard | 0b05:1b30 | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K3 Gen II Miku Edition | keyboard | 0b05:1c5e | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K5 (3-zone) | keyboard | 0b05:1899 | HID output | Aura USB keyboard (3-zone) | OpenRGB AuraKeyboardControllerDetect |
| ASUS TUF Gaming K7 | keyboard | 0b05:18aa | HID output | Aura USB keyboard | OpenRGB AuraKeyboardControllerDetect |

### Mice (Aura USB, report id `0x00`, 65-byte reports, usage page `ff01`/`ff13`)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS ROG Gladius II | mouse | 0b05:1845 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Core | mouse | 0b05:18dd | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Origin | mouse | 0b05:1877 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Origin PNK LTD | mouse | 0b05:18cd | HID output | Aura USB mouse (2-colour variant) | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Origin COD | mouse | 0b05:18b1 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Wireless (wired PID) | mouse | 0b05:189e | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius II Wireless (2.4 GHz PID) | mouse | 0b05:18a0 | HID output (usage `ff13`) | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III | mouse | 0b05:197b | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Core | mouse | 0b05:1c8d | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless (USB) | mouse | 0b05:197d | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless (2.4 GHz) | mouse | 0b05:197f | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless (Bluetooth) | mouse | 0b05:1981 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless AimPoint (USB) | mouse | 0b05:1a70 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless AimPoint (2.4 GHz) | mouse | 0b05:1a72 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Gladius III Wireless AimPoint (Bluetooth) | mouse | 0b05:1a74 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Chakram (wired) | mouse | 0b05:18e3 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Chakram (wireless) | mouse | 0b05:18e5 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Chakram Core | mouse | 0b05:1958 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Chakram X (USB) | mouse | 0b05:1a18 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Chakram X (2.4 GHz) | mouse | 0b05:1a1a | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Spatha X (USB) | mouse | 0b05:1977 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Spatha X (2.4 GHz / dock) | mouse | 0b05:1979 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Pugio | mouse | 0b05:1846 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Pugio II (wired) | mouse | 0b05:1906 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Pugio II (wireless) | mouse | 0b05:1908 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact | mouse | 0b05:1847 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II | mouse | 0b05:18e1 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II Gundam | mouse | 0b05:189e | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II Electro Punk | mouse | 0b05:1956 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II Moonlight White | mouse | 0b05:19d2 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II Wireless (USB) | mouse | 0b05:1947 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact II Wireless (2.4 GHz) | mouse | 0b05:1949 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Strix Impact III | mouse | 0b05:1a88 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris (wired) | mouse | 0b05:1958 | HID output | Aura USB mouse | OpenRGB AuraMouseControllerDetect |
| ASUS ROG Keris Wireless (USB) | mouse | 0b05:195e | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris Wireless (2.4 GHz) | mouse | 0b05:1960 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris Wireless (Bluetooth) | mouse | 0b05:1962 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris II Wireless AimPoint (USB) | mouse | 0b05:1a66 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris II Wireless AimPoint (2.4 GHz) | mouse | 0b05:1a68 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS ROG Keris II Wireless AimPoint (Bluetooth) | mouse | 0b05:1a6a | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS TUF Gaming M3 | mouse | 0b05:1910 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS TUF Gaming M3 Gen II | mouse | 0b05:1a9b | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |
| ASUS TUF Gaming M5 | mouse | 0b05:1898 | HID output | Aura USB mouse | OpenRGB AuraMouseDevices.h |

### Mousepads, headset stands, handhelds (Aura USB)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS ROG Balteus (mousepad) | mousepad | 0b05:1891 | HID output (usage `ff06`, usage 1) | Aura USB mousepad | OpenRGB AuraMousematControllerDetect |
| ASUS ROG Balteus Qi (mousepad) | mousepad | 0b05:1890 | HID output (usage `ff06`, usage 1) | Aura USB mousepad | OpenRGB AuraMousematControllerDetect |
| ASUS ROG Throne (headset stand) | headset | 0b05:18d9 | HID output | Aura USB headset stand | OpenRGB AuraHeadsetStandControllerDetect |
| ASUS ROG Throne Qi | headset | 0b05:18c5 | HID output | Aura USB headset stand | OpenRGB AuraHeadsetStandControllerDetect |
| ASUS ROG Throne Qi Gundam | headset | 0b05:1994 | HID output | Aura USB headset stand | OpenRGB AuraHeadsetStandControllerDetect |
| ASUS ROG Ally | other | 0b05:1abe | HID feature (interface 2, usage `ff31`, usage `0076`) | ROG Ally feature reports | OpenRGB AsusROGAllyControllerDetect |
| ASUS ROG Ally X | other | 0b05:1b4c | HID feature (interface 2, usage `ff31`, usage `0076`) | ROG Ally feature reports | OpenRGB AsusROGAllyControllerDetect |

### Monitors (two families)

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS ROG Strix XG27AQ | light | 0b05:198c | HID feature (usage `ffa0`, usage 1) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG27AQM | light | 0b05:19bb | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG279Q | light | 0b05:1919 | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG27W | light | 0b05:1933 | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG32VC | light | 0b05:1968 | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG32VQ | light | 0b05:186e | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Swift PG32UQ | light | 0b05:19b9 | HID feature (usage `ffa0`) | Aura monitor feature reports | OpenRGB AuraMonitorControllerDetect |
| ASUS ROG Strix XG27AQDMG | light | 0b05:1ba3 | HID output (usage `ff72`, usage `00a1`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Strix XG27ACDNG | light | 0b05:1bc9 | HID output (usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Strix XG27UCG | light | 0b05:1bb4 | HID output (usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Swift PG32UCDM | light | 0b05:1b2b | HID output (usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Swift PG32UCDMR | light | 0b05:1c9b | HID output (usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Swift PG32UCDP | light | 0b05:1bca | HID output (usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |
| ASUS ROG Aura Monitor Light Bar (ALB01) | light | 0b05:1ac8 | HID output (interface 2, usage `ff72`) | Aura monitor `0xEC` family | OpenRGB AsusMonitorControllerDetect |

### Coolers and laptops

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS ROG Ryuo AIO | cooler | 0b05:1887 | HID output (usage `ff72`, usage `00a1`) | Aura USB `0x3B` + program id `0x22` | OpenRGB AuraRyuoAIOControllerDetect |
| ASUS ROG Ryujin AIO | cooler | 0b05:18ae | HID output (usage `ff72`, usage `00a1`) | Aura USB `0x3B` + program id `0x22` | OpenRGB AuraRyuoAIOControllerDetect |
| ASUS ROG Strix LC 120/240/360 (RGB pumps, gen 1) | cooler | 0b05:879e | HID output (usage `00ff`, usage 1) | Aura USB `0x3B` (Strix LC layout) | OpenRGB AsusROGStrixLCControllerDetect |
| ASUS Aura Core (ROG laptop keyboard MCU, SCAR 15) | keyboard | 0b05:1854 | HID feature (usage `ff31`, usage `0079`) | Aura Core | OpenRGB AuraCoreControllerDetect |
| ASUS Aura Core (ROG laptop keyboard MCU, SCAR 17) | keyboard | 0b05:1866 | HID feature (usage `ff31`, usage `0079`) | Aura Core laptop | OpenRGB AuraCoreControllerDetect |
| ASUS Aura Core (ROG laptop keyboard MCU, gen 3) | keyboard | 0b05:1869 | HID feature | Aura Core | OpenRGB AuraCoreControllerDetect |
| ASUS TUF Gaming laptops (FX/F series, model-dependent) | keyboard | (no USB - WMI) | WMI `\\.\ATKACPI` | ATK WMI TUF keyboard | OpenRGB AsusTUFLaptopDetect_Windows |
| ASUS ROG Strix Arion (NVMe enclosure) | other | (mass storage "ROG ESD-S1C") | SCSI pass-through | ENE SMBus via SCSI | OpenRGB ROGArionDetect |

### Legacy peripherals and SMBus devices

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| ASUS Cerberus Mech (keyboard) | keyboard | 195d:2047 | HID feature (interface 1, usage `ff01`) | Legacy Cerberus | OpenRGB AsusCerberusKeyboardControllerDetect |
| ASUS ROG Strix Claw (mouse) | mouse | 195d:1016 | HID feature (usage `ff01`) | Legacy Strix Claw | OpenRGB AsusStrixClawControllerDetect |
| ASUS Sagaris GK1100 (keyboard) | keyboard | 0b05:1835 | HID output (interface 1, usage `ff02`) | Legacy Sagaris | OpenRGB AsusSagarisKeyboardControllerDetect |
| Aura SMBus motherboard controller (ENE, e.g. LED-0116, AUMA0-E8K4-0101, AUMA0-E6K5-0104/0105/0106) | motherboard | n/a (SMBus addr `0x40`/`0x4e`/`0x4f`) | SMBus | Aura SMBus (ENE) | OpenRGB ENESMBusControllerDetect |
| Aura SMBus DRAM controller (ENE DIMM_LED-0102/0103, AUDA0-E6K5-0101; G.Skill Trident Z, T-Force Delta, Geil, etc.) | dram | n/a (SMBus addr `0x70`-`0x77` remapped) | SMBus | Aura SMBus (ENE) | OpenRGB ENESMBusControllerDetect |
| Aura SMBus GPU controller (ENE AUMA0-E6K5-0107/1107/1110/1111/0008/1113/1114; Strix/TUF/KO/MATRIX RTX 30-50 series and AMD cards with ASUS subsystem) | gpu | n/a (SMBus addr `0x67`; located by PCI subsystem vendor `1043`) | SMBus | Aura SMBus (ENE) | OpenRGB ENESMBusControllerDetect |

## Protocol families

### 1. Aura USB motherboard / addressable-header / Aura Terminal / Strix LC III

Transport: HID **output reports** (65 bytes total = report id + 64 payload). The control collection is a vendor-defined page; most detectors bind on VID:PID alone, generation-3 motherboards (`19af`) and Ryuo/Ryujin/newer monitors additionally require usage page `0xFF72` usage `0x00A1`. No interface number is hard-required by the protocol; detectors accept the default.

Report id: `0xEC`; total report length 65 bytes (hidapi buffer includes the report id).

Common request/response helpers (all 65-byte packets):

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0xEC` |
| 0x01 | 1 | Command | see below |
| 0x02.. | - | Command data | see below |

**Firmware string read**: `[0x01]=0x82`, rest zero; the reply has `[0x01]=0x02` and a 16-byte ASCII version string at offsets 0x02..0x11 (e.g. `AULA3-AR32` or `MB-16AP`). Some behaviour keys off this string (see below).

**Config table read**: `[0x01]=0xB0`, rest zero; the reply has `[0x01]=0x30` and a 60-byte configuration table at offsets 0x04..0x3F. Relevant entries (offsets are into the 60-byte table):

| Config offset | Meaning |
| --- | --- |
| 0x02 | Number of addressable (ARGB) headers |
| 0x03 + n | LED count of zone n (used by several controllers) |
| 0x1B | Total number of onboard (fixed) LEDs |
| 0x1D | Number of 12 V RGB headers |

If the reply's second byte is not `0x30`, the controller must not be used (OpenRGB aborts detection).

**Per-LED direct mode** (`0x40`) - this is the packet family the brief asks for:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0xEC` |
| 0x01 | 1 | Command | `0x40` (direct control) |
| 0x02 | 1 | Channel + flags | bits 0-6: direct channel; bit 7 (`0x80`) = apply flag; bit 4 (`0x10`) = 8-bit LED-offset overflow flag |
| 0x03 | 1 | LED offset (start index of this packet) | 0x00-0xFF (wraps with the overflow flag) |
| 0x04 | 1 | LED count in this packet | 1-20 (`LEDS_PER_PACKET = 0x14`) |
| 0x05 + 3n | 3 | RGB triplet for LED n | **R,G,B order** |

Sequence to set per-LED colours on a channel: split the LED list into 20-LED chunks; send one packet per chunk with the running offset in byte 0x03; on the **last** packet set bit 7 of byte 0x02 (`0x80`, apply). If the total exceeds 255 LEDs, continue with the `0x10` overflow bit set and the offset counting from 0 again (offset = configured - 256). The whole sequence is volatile - no flash write is involved.

Direct channel numbering (motherboard controllers): `0x04` = onboard LEDs; `0x00`-`0x03` = addressable headers in config order. Addressable-only controllers (PIDs `1867`/`1872`/`18a3`/`18a5`, Aura Terminal `1889`) use channel = header index and report 1 LED per header in the effect layer, but direct mode writes the real strip length.

**Effects - motherboard controllers** (`0x0b05:18f3`/`1939`/`19af`/`1aa6`/`1bed`, Strix LC III `1b29`):

Effect select (`0x35`):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x35` |
| 0x02 | Effect channel | 0-based; note: firmware `AULA3-AR32` starts ARGB channels at 0, others at 1 |
| 0x03 | Reserved | `0x00` |
| 0x04 | "Shutdown effect" flag | `0x00`/`0x01` (controls which power-state slot is written) |
| 0x05 | Mode | see mode table below |

Effect colour (`0x36`):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x36` |
| 0x02 | LED mask high byte | bit n = LED n of the global LED plane |
| 0x03 | LED mask low byte | |
| 0x04 | Shutdown flag | `0x00`/`0x01` |
| 0x05 + 3n | Colour plane | RGB triplets at the LED's absolute position (`start_led*3`) |

Commit (`0x3F`): `[0x01]=0x3F`, `[0x02]=0x55`. Applies the effect-mode changes; volatile.

Generation-1 unlock (`0x52`): `[0x01]=0x52 [0x02]=0x53 [0x03]=0x00 [0x04]=0x01`, sent once at open. Purpose undocumented (believed to enable external control).

**Effects - addressable-only controllers** (`0x3B`): `[0x01]=0x3B [0x02]=channel [0x03]=0x00 [0x04]=mode [0x05..0x07]=R,G,B`.

Mode values (both `0x35` and `0x3B` variants):

| Mode | Meaning |
| --- | --- |
| 0x00 | Off |
| 0x01 | Static |
| 0x02 | Breathing |
| 0x03 | Flashing |
| 0x04 | Spectrum cycle |
| 0x05 | Rainbow |
| 0x06 | Spectrum cycle breathing |
| 0x07 | Chase fade |
| 0x08 | Spectrum cycle chase fade |
| 0x09 | Chase |
| 0x0A | Spectrum cycle chase |
| 0x0B | Spectrum cycle wave |
| 0x0C | Chase rainbow pulse |
| 0x0D | Random flicker |
| 0x0E | Music |
| 0x10 | Gentle transition |
| 0x11 | Wave propagation |
| 0x12 | Wave propagation (pause) |
| 0x13 | Red pulse |
| 0xFF | Direct |

Colour byte order: **RGB** everywhere in this family.

Checksum: none. Keep-alive: none observed; settings persist until changed. SAVE TO FLASH: no flash-save command is known in this family - everything is volatile, which makes it safe for Lightsmith.

### 2. ROG Ryuo / Ryujin AIO (`0x0b05:1887`, `18ae`)

Same 65-byte report id `0xEC` transport, usage page `0xFF72` usage `0x00A1`. Fixed zones: Ryuo = 12 LEDs, Ryujin = 5 LEDs (anodised "AniMe" ring). Firmware/config-table reads are sent but the controllers hard-code the zone table.

Effect packet:

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0xEC` |
| 0x01 | Command | `0x3B` |
| 0x02 | Zone | `0x00` |
| 0x03 | Program id | `0x22` |
| 0x04 | Mode | `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` spectrum, `0x05` rainbow, `0x0A` flash'n'dash, `0xFF` direct |
| 0x05..0x07 | R,G,B | |
| 0x08 | Direction | `0x00`/`0x01` |
| 0x09 | Speed | `0x00` fastest ... `0x04` slowest |

Direct packet: `[0x01]=0x40 [0x02]=0x80 [0x03]=0x00 [0x04]=led_count` followed by `led_count` RGB triplets (no offset/apply semantics observed; single packet).

Status read: `[0x01]=0x01 [0x02]=0x02`, reply carries the current colour at offsets 0x04..0x06. Non-lighting: fan/pump/OLED control lives on other interfaces (not covered by OpenRGB; out of scope here).

### 3. ROG Strix LC (`0x0b05:879e`)

Transport: HID output, usage page `0x00FF` usage `0x0001`, 65-byte reports, report id `0xEC`. Config-table read works (sample for LC120: `1F FF 05 05 04 00 00 00`, i.e. 4 pump LEDs).

Effect packet (note: mode at offset 0x03, no program id - one byte earlier than Ryuo):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0xEC` |
| 0x01 | Command | `0x3B` |
| 0x02 | Zone | `0x00` |
| 0x03 | Mode | as Ryuo table above |
| 0x04..0x06 | R,G,B | |
| 0x07 | Direction | |
| 0x08 | Speed | `0x00` fastest ... `0x04` slowest |

Direct packet: `[0x01]=0x40 [0x02]=0x00 [0x03]=0xFF [0x04]=led_count`, then RGB triplets from offset 0x05, then three trailing bytes `0x77 0x10 0xF3` immediately after the last colour (purpose unknown, possibly timing; reproduced verbatim by OpenRGB). No keep-alive, no flash writes.

### 4. Aura USB keyboards (ROG / TUF)

Transport: HID **output reports**, 65 bytes, report id `0x00`. Interface and usage page: interface 1, usage page `0xFF00` for every per-key keyboard; TUF K1 and K5 use interface 2 (same packet format, 3 fixed zones). Every command expects a short reply - flush pending inputs first (OpenRGB clears the input queue before each write and waits up to 20 ms for a response).

Identify/queries:

| Packet (offsets 0x01..) | Meaning |
| --- | --- |
| `0x12 0x00` | Firmware version; reply bytes 4-7 (model-dependent byte order; newer models: 4=minor,5=mid,6=major) |
| `0x12 0x12` | Keyboard layout id: reply[4]*100 + reply[5] (e.g. 117 = ANSI full) |
| `0x40 0x60` | Claymore only: numpad position query |

Effect/mode packet (`0x51 0x2C`) for all per-key keyboards except Claymore:

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x51` |
| 0x02 | Sub-command | `0x2C` |
| 0x03 | Mode | `0x00` static, `0x01` breathing, `0x02` colour cycle, `0x03` reactive, `0x04` wave, `0x05` ripple, `0x06` starry night, `0x07` quicksand, `0x08` current, `0x09` rain drop, `0x0F` direct |
| 0x04 | Reserved | `0x00` |
| 0x05 | Speed | |
| 0x06 | Brightness | |
| 0x07 | Colour mode | `0x00` single colour, `0x01` random, `0x02` custom colours |
| 0x08 | Direction | |
| 0x09 | Payload type | `0x02` on per-key keyboards |
| 0x0A | Colour count | for wave/ripple |
| 0x0B + 4n | Percentile (n-th stop) + R,G,B | wave/ripple colour stops |
| 0x0A + 3n | R,G,B | colour 1/2/background for other modes |

Per-key direct colour packet (`0xC0 0x81`) - the packet family the brief asks for:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0x00` |
| 0x01 | 1 | Command | `0xC0` |
| 0x02 | 1 | Sub-command | `0x81` |
| 0x03 | 1 | LED count in this packet | up to 15 (`0x0F`) |
| 0x04 | 1 | Chunk selector | `0x00` (single packet) / `0x01` |
| 0x05 + 4n | 4 | LED entry: [key index, R, G, B] | key index = the model's LED number (0-based), RGB order |

15 LEDs per packet; repeat until every key is written. On non-per-key keyboards (TUF K1/K5) byte 0x05 of each entry is `0x00` and the colour applies to the zone the index selects.

**SAVE TO FLASH**: `0x50 0x55` (`[0x01]=0x50 [0x02]=0x55`) stores the current mode to the keyboard's onboard memory. Lightsmith must never send it.

Special cases:

- **ROG Claymore** (`184d`): different effect layout (`[0x03]=0x00 [0x04]=0x00 [0x05]=mode [0x06]=speed [0x07]=flags(random*128|pattern*32|direction) [0x08..0x09]=0xFF [0x0A]=brightness` then colours from 0x0B; 0xFF markers at 0x11/0x1D/0x29/0x35). Remote-control permission must be granted first: `[0x01]=0x41 [0x02]=type`. Quicksand colours go in a separate `[0x01]=0x51 [0x02]=0x91` packet. Numpad firmware query uses `[0x01]=0x10 [0x02]=0x01` with `[0x05]=0x01` for the numpad half.
- **Scope II / Azoth / newer Scope NX** wave/ripple variant (`0x51 0x2C` with `[0x04]=0x02` and split colour payloads across `[0x09]=0x02/[0x04]=0x01/[0x04]=0x00` continuation packets), and quicksand variant (`[0x03]=0x07 [0x04]=0x01`).
- **TUF K1 wave** variant: `[0x01]=0x51 [0x02]=0x2C [0x03]=0x03 [0x05]=speed [0x06]=brightness [0x08]=direction` then five 4-byte zone colour entries from 0x0A (index 1-5, R,G,B).

Non-lighting features worth exposing: firmware version and layout (above). DPI/polling rate live on the standard keyboard/mouse interfaces and are not covered by this protocol in OpenRGB.

### 5. Aura USB mice

Transport: HID output reports, 65 bytes, report id `0x00`; usage page `0xFF01` (Gladius II Wireless 2.4 GHz dongle: `0xFF13`). Wireless/BT dongles use the same packets as USB.

Version query: `[0x01]=0x12` - reply carries the firmware string; the byte offset depends on the model generation (protocol 0-4 in OpenRGB; wired at offset 4, wireless at 13/14).

Zone effect packet (`0x51 0x28`):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x01 | Command | `0x51` |
| 0x02 | Sub-command | `0x28` |
| 0x03 | Zone index | 0..N-1 per device map |
| 0x04 | Reserved | `0x00` |
| 0x05 | Mode | `0x00` static, `0x01` breathing, `0x02` colour cycle, `0x03` reactive, `0x04` wave, `0x05` ripple, `0x06` starry night, `0x07` quicksand, `0x08` current, `0x09` rain drop, `0x0F` direct |
| 0x06 | Brightness | |
| 0x07..0x09 | R,G,B | (Gladius II Origin PNK LTD shifts colours to 0x08-0x0A and has a second colour triple at 0x0B-0x0D, plus direction/random/speed at 0x0E-0x10) |
| 0x0A | Direction | |
| 0x0B | Random flag | |
| 0x0C | Speed | |

Per-LED direct packet (`0x51 0x29`) - exact layout:

| Offset | Length | Meaning | Value |
| --- | --- | --- | --- |
| 0x00 | 1 | Report id | `0x00` |
| 0x01 | 1 | Command | `0x51` |
| 0x02 | 1 | Sub-command | `0x29` |
| 0x03 | 1 | Colour count in this packet | up to 5 |
| 0x04 | 1 | Reserved | `0x00` |
| 0x05 | 1 | LED offset (start index) | |
| 0x06 + 3n | 3 | RGB triplet | **R,G,B order** |

Repeat with offset += 5 until all LEDs (per-device LED count and zone-to-LED maps come from the device table; e.g. Strix Impact = 1 LED, Gladius II = 2 zones (logo, scroll), Chakram = several).

**SAVE TO FLASH**: `[0x01]=0x50 [0x02]=0x03`. Lightsmith must never send it. Non-lighting (DPI, polling rate, button remap) uses other report ids on the same interface in ASUS Armoury Crate; not covered by the OpenRGB lighting driver.

Generation-1 mice (ROG Spatha, ROG Strix Evolve - `AsusAuraMouseGen1Controller`) use unrelated feature-report packets (`[0x00]=0x0C [0x01]=0xC4/0xDE`-style); treat as a separate small family if ever needed.

### 6. Aura USB mousepads (ROG Balteus / Balteus Qi)

Transport: HID output reports, 65 bytes, report id `0xEE` (note: not `0x00`), usage page `0xFF06` usage 1. 15 LEDs.

| Packet (offsets 0x01..) | Meaning |
| --- | --- |
| `0x12 0x00` | Firmware version (reply 6-8 = major.mid.minor) |
| `0xC0 0x81 0x00 0x00` + 15 entries of [0x00, R, G, B] at 4-byte stride from 0x05 | per-LED direct (single packet: offsets 0x05..0x40) |
| `0x51 0x28 0x00 0x00 mode speed brightness pattern 0x00` + colours from 0x0A | effect mode |
| `0x50 0x03` | **SAVE TO FLASH** - must never be sent by Lightsmith |

### 7. Aura USB headset stands (ROG Throne family)

Transport: HID output reports, 65 bytes, report id `0x00`. 18 LEDs (15 + 3).

| Packet (offsets 0x01..) | Meaning |
| --- | --- |
| `0x12 0x00` | Firmware version (reply 6-7 = big-endian word) |
| `0xC0 0x81 0x00 0x00` + 15 entries ([0x00,R,G,B], 4-byte stride) ; then `0xC0 0x81 0x01 0x00` + 3 entries | per-LED direct, two packets |
| `0x51 0x28 0x00 0x00 mode speed brightness 0x00 0x00 R G B` | effect mode (single colour) |
| `0x50 0x55` | **SAVE TO FLASH** - must never be sent by Lightsmith |

### 8. Aura monitors - generation 1 (XG27/XG32/PG32UQ family)

Transport: HID **feature reports**, 8 bytes, report id `0x03`; usage page `0xFFA0` usage 1. Colour offsets start at 16 on most models, at 0 on the XG279Q.

Begin update: `03 02 A1 80 20 00 00 00` then `03 02 A1 80 30 00 00 00` (PG32UQ/XG32VC/XG32VQ only).

Write one colour byte per feature report (three reports per LED; order R, then B, then G):

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0x03` |
| 0x01 | Command | `0x02` |
| 0x02 | Page | `0xA1` |
| 0x03 | Register | `0x80` |
| 0x04 | Colour offset | base + led*3 + component (base = 16, or 0 on XG279Q) |
| 0x05 | Value | colour byte |

Apply: `03 02 A1 80 A0 01 00 00`. Volatile (nothing persists; no flash writes known). This is a VCP-like register interface; 3 reports per LED is slow but reliable.

### 9. Aura monitors - generation 2 and the ALB01 light bar (`0xEC` family)

Transport: HID **output reports**, 65 bytes, report id `0xEC`, usage page `0xFF72` usage `0x00A1` (ALB01: interface 2). Essentially the motherboard family reduced to one direct plane:

- LED count: `[0x01]=0xB0`, reply byte 0x20 = LED count.
- Init: `[0x01]=0x35 [0x05]=0xFF [0x08]=0x01` (sent once; selects software-controlled plane).
- Per-LED direct: `[0x01]=0x40 [0x02]=0x84 [0x03]=0x00 [0x04]=led_count` then `led_count` RGB triplets from 0x05. RGB order. All LEDs in one packet (up to the report's capacity; monitors have ~32-108 LEDs, count comes from the `0xB0` read). No checksum, no keep-alive, no flash writes.

### 10. ROG Ally / ROG Ally X

Transport: HID **feature reports**, 64 bytes, interface 2, usage page `0xFF31` usage `0x0076`.

Handshake (once at open): report id `0x5D`, `[0x01]=0xB9`; then report id `0x5D` with the ASCII string `ASUS Tech.Inc.` at offset 0x01. Same pattern as Aura Core (below).

| Packet (report id 0x5A unless noted) | Meaning |
| --- | --- |
| `0x5A 0xBA 0xC5 0xC4 brightness` | brightness |
| `0x5A 0xD1 0x08 0x0C` + RGB triplets from 0x04 | per-LED direct (4 LEDs: A/B button ring quadrants) |
| `0x5A 0xB3 0x00 mode R G B speed direction R2 G2 B2` then `0x5A 0xB5` | effect mode + apply |
| `0x5A 0xB4` | **SAVE TO FLASH** - must never be sent by Lightsmith |

Modes: `0x00` static, `0x01` breathing, `0x02` spectrum cycle, `0x03` rainbow, `0x0A` flashing (plus vendor extras); speed `0x00`-`0x04`.

### 11. Aura Core laptops (ROG Strix SCAR / G-series keyboards, `0x5D` family)

Transport: HID **feature reports**, 64 bytes, report id `0x5D`, usage page `0xFF31` usage `0x0079` (SCAR 15/17 detected on `1854`/`1866`). Model selection is via DMI board name (`G533ZM`, `G533ZW`, `G614JZ`, `G713RW`, `G733QR`, `G733PZ`, `G814JV`, `G814JIR`, `GU603VV`, ...); the keyboard is a 168-value address space (keys + lightbar + lid edges), brightness has only 4 levels (0-3).

Command byte table (report id `0x5D`, all feature reports):

| Command | Meaning |
| --- | --- |
| `0xB3` | Update: `[0x02]=zone [0x03]=mode [0x04..0x06]=R,G,B [0x07]=speed [0x08]=direction [0x09]=random [0x0A..0x0C]=second colour R,G,B` |
| `0xB4` | Apply (volatile apply, sent after `0xB3`) |
| `0xB5` | Set |
| `0xBA` | Brightness: `[0x02]=0xC5 [0x03]=0xC4 [0x04]=level 0-3` |
| `0xBC` | Direct mode (per-key frames, below) |
| `0xBD` | Power-state flags: `[0x02]=0x01 [0x03..0x05]=24-bit flag field` (boot/awake/sleep/shutdown per zone) |
| `0x05 0x20 0x31 0x00 0x10` | Keyboard layout query (reply byte 0x0C: 1 = ANSI, 2 = ISO) |

Modes: `0x00` off/static, `0x01` breathing, `0x02` spectrum cycle, `0x03` rainbow, `0x0A` flashing, `0x04` starry night, `0x05` rain, `0x06`-`0x08` reactive (fade/laser/ripple), `0x0B` comet, `0x0C` flash'n'dash, `0x0D` keystone, `0xFF` direct. Speeds: `0xE1` slow, `0xEB` normal, `0xF5` fast.

Per-key direct frames (`0xBC`) - exact layout:

| Offset | Meaning | Value |
| --- | --- | --- |
| 0x00 | Report id | `0x5D` |
| 0x01 | Command | `0xBC` |
| 0x02 | Zone / single-LED flag | `0x00` keyboard stream; `0x01` single-zone devices |
| 0x03 | Chunk type | `0x01` |
| 0x04 | Target area | `0x01` keyboard, `0x04` lightbar/lid final packet |
| 0x05 | Reserved | `0x00`/`0x01` |
| 0x06 | Start LED index | 0, 16, 32, ... |
| 0x07 | LED count in this packet | up to 16 |
| 0x08 | Reserved | `0x00` |
| 0x09 + 3n | RGB triplet | **R,G,B order** |

Sequence: one `0xBC` init (`[0x02]=zone, rest 0`), then 11 packets of 16 triplets covering indices 0..166, then one final packet with `[0x04]=0x04` carrying the lightbar/lid LEDs (indices 167+). Single-LED devices send one `0xBC` with `[0x02]=0x01 [0x03]=0x01` and RGB at 0x09..0x0B. No checksum; no keep-alive; no flash writes known (power-state flags in `0xBD` do persist, treat as configuration, not lighting).

The desktop Aura Core variant (`AsusAuraCoreController`, AIO desktops such as the GA15DH) uses report id `0x5E` with a handshake: send `0x5E` + ASCII `ASUS Tech.Inc.`, read back feature report `0x5E`, query `0x5E 0x05 0x20 0x31 0x00 0x10`. Update = `0x5D 0xB3 ...` (17-byte frames, 4 zones, no direct mode); the GA15DH supports `0xBC` direct with 16 LEDs per message (init sets `[0x03]=0x01 [0x04]=0x02 [0x06]=msg_number [0x07]=count`).

### 12. TUF Gaming laptops (ATK WMI)

Transport: Windows WMI/DeviceIOControl on the `\\.\ATKACPI` device (created by the ATK driver, ACPI `PNP0C14\ATK`); not HID. Detection: ACPI ATK0100 / `PNP0C14\ATK` + "TUF Gaming" product name.

- IOCTL `0x22240C` with an 8-byte header `[method, size, params...]`; method `0x53564544` ("DEVS") sets, method `0x53544453`-family ("DSTS" = 1398035268) reads.
- Keyboard mode: device id `0x00100056`, packed dword: `high = magic | (mode<<8) | (R<<16) | (G<<24)`, `low = B | (speed<<8)`; modes `0x00` static / `0x01` breathing / `0x02` colour cycle / `0x0A` strobing; speeds `0xE1`/`0xEB`/`0xF5`; magic `0xB3` = use, **`0xB4` = also save to flash - avoid**.
- Keyboard power states: device id `0x00100057`, flags `boot=0x03`, `awake=0x0C`, `sleep=0x30`, `shutdown=0xC0` (each <<16), `save=0x01<<8` (**avoid** the save bit).
- Brightness: device id `0x00050021`, value `0x80 | (level & 0x7F)`, levels 0-3.

### 13. Aura SMBus (ENE controllers: DRAM, motherboards, GPUs)

Transport: SMBus (I2C). **Needs an SMBus backend** (PCI-based SMBus host controller, e.g. via a kernel driver; on Windows via AsIO/ATK WMI or a dedicated driver - this is an implementation decision for Lightsmith). Register addressing protocol:

1. Write a **word** to command `0x00` containing the 16-bit register address byte-swapped (low byte first on the wire).
2. Then either read a byte at command `0x81`, or write a byte to command `0x01`.
3. Block writes: repeat the register-set step then SMBus block-write the data chunk (up to the interface block size, typically 32 bytes).

Device addresses: motherboard controllers at `0x40`, `0x4E` or `0x4F`; DRAM modules at `0x70`-`0x77` (and legacy `0x4f`/`0x66`/`0x67`/`0x39`-`0x3d`); GPU controllers at `0x67` (located by PCI vendor+subsystem, NVIDIA `10de` / AMD `1002` / Intel `8086` with ASUS subsystem vendor `1043`). DRAM modules sit behind a remapper: write slot index to register `0x80F8` and the I2C address (`addr << 1`) to `0x80F9` on the device at `0x77`.

Controller identity: 16-byte ASCII device string at register `0x1000`. Known strings: `LED-0116` (gen-1 motherboard), `AUMA0-E8K4-0101` (gen-1 motherboard), `DIMM_LED-0102` / `DIMM_LED-0103` (gen-1 DRAM), `AUMA0-E6K5-0104` / `0105` / `0106` (gen-2 motherboard), `AUDA0-E6K5-0101` (gen-2 DRAM), `AUMA0-E6K5-0107` / `1107` / `1110` / `1111` / `0008` / `1113` / `1114` (GPU generations), plus `ROG STRIX ARION` (USB-attached NVMe enclosure using the same register map over SCSI pass-through). A `Micron` string at `0x1030` marks a non-RGB module to skip.

Register map (identifiers follow the ENE/Aura SMBus register map):

| Register | Meaning |
| --- | --- |
| `0x1000` | Device string (16 bytes) |
| `0x1C00` | Configuration table, 64 bytes: `[0x02]` total LED count (gen 1), `[0x03+n]` per-zone LED counts, `[0x03]` LED count on newer GPU controllers, `[0x13]+n` zone channel ids (gen 1), `[0x1B]+n` zone channel ids (gen 2) |
| `0x8000` | Direct-mode colours, gen 1 (15 bytes = 5 LEDs, **R,B,G** byte order) |
| `0x8100` | Direct-mode colours, gen 2 (30 bytes = 10 LEDs, **R,B,G**) |
| `0x8010` | Effect colours, gen 1 (15 bytes, **R,B,G**) |
| `0x8160` | Effect colours, gen 2 (30 bytes, **R,B,G**) |
| `0x8020` | "Direct access" select (write `0x01` to show direct colours) |
| `0x8021` | Mode register |
| `0x8022` | Speed register (`0x00` fastest ... `0x04` slowest) |
| `0x8023` | Direction register (`0x00` forward, `0x01` reverse) |
| `0x80A0` | **Apply register**: `0x01` = apply (volatile), `0xAA` = **SAVE TO FLASH** |
| `0x80F8` / `0x80F9` | RAM slot index / I2C address remap (DRAM) |

Modes: `0x00` off, `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` spectrum cycle, `0x05` rainbow, `0x06` spectrum breathing, `0x07` chase fade, `0x08` spectrum chase fade, `0x09` chase, `0x0A` spectrum chase, `0x0B` spectrum wave, `0x0C` chase rainbow pulse, `0x0D` random flicker, `0x0E` double fade (DRAM only, gen-2 Aura DRAM).

Sequences:

- *(a) One static colour:* write the RGB triplets (duplicated per LED) to the effect-colour register, write mode `0x01` at `0x8021`, speed/direction as desired, then write `0x01` to `0x80A0`.
- *(b) Per-LED direct:* write the RGB triplets to the direct-colour register (`0x8000` gen 1 / `0x8100` gen 2), write `0x01` to `0x8020` (direct select), then `0x01` to `0x80A0`. On GPUs the legacy register variant is: mode at `0x07` (`0x01` static, `0x05` "direct"), colours R/G/B at `0x04`/`0x05`/`0x06`, sync `0x0C`, apply `0x0E` (`0x01`) - detection magic: registers read back containing `0x1589`.

Colour byte order: **R,B,G** (green and blue swapped relative to the USB family!). Checksums: none. Keep-alive: none. **SAVE TO FLASH: apply value `0xAA`** - the vendor "save mode" operation; Lightsmith must never write `0xAA` to `0x80A0`. A GPU-specific quirk: on some cards the apply register write itself is the save (Strix Vega 64 class); treat all GPU apply writes as potentially persistent and rate-limit them.

The Aura GPU SMBus family (older cards) is a small 8-bit-register variant: registers `0x04` R / `0x05` G / `0x06` B / `0x07` mode / `0x0C` sync / `0x0E` apply (`0x01`), modes `0x01` static, `0x02` breathing, `0x03` flashing, `0x04` spectrum cycle, `0x05` "direct" (not a real mode). Its apply register is documented as "Save or Apply" - on most cards writing `0x01` applies only, but OpenRGB conservatively treats GPU writes as potentially persistent.

### 14. Legacy peripherals

- **Cerberus Mech** (`195d:2047`, interface 1, usage `ff01`): feature reports, report id `0x07`: `[0x02]=0x03` switch profile; `[0x02]=0x0D` per-key colour (profile, key index, R,G,B); `[0x02]=0x0E` set zone mode (profile, zone, mode bytes).
- **ROG Strix Claw** (`195d:1016`, usage `ff01`): feature reports, report id `0x07`: `[0x02]=0x07` lighting on/off; `[0x02]=0x0A` brightness.
- **Sagaris GK1100** (`0b05:1835`, interface 1, usage `ff02`): output reports, report id `0x06`: `[0x02]=0x0B [0x03]=0x04` per-key colour (index, R,G,B from 0x04); `[0x02]=0x0B [0x03]=0x01` mode (mode, brightness, speed, colour index).

### 15. Aura SDK (COM) - vendor bridge, not a hardware protocol

What it is: a COM automation server (`AuraServiceLib`) fronting the LightingService Windows service. Facts from the official developer portal:

- ProgID `aura.sdk.1` (version-independent `aura.sdk` also registered), class `AuraServiceLib.AuraSdk`, CLSID `{05921124-5057-483E-A037-E9497B523590}`, type library LIBID `{F1AA5209-5217-4B82-BA7E-A68198999AFA}`; interfaces `IAuraSdk`/`IAuraSdk2`, `IAuraSyncDevice`, `IAuraRgbLight`, `IAuraRgbKey`.
- Flow: `SwitchMode()` (acquire control) → `Enumerate(type)` (0 = all; type ids include `0x10000` motherboards, `0x20000` GPUs, `0x70000` DRAM, `0x80000/0x80001` USB keyboards full/5-zone, `0x90000` mice, `0x91000` mousepads, `0xD1000` water coolers) → set `Light.Color` per LED (format `0x00GGBBRR`) → `device.Apply()`; `ReleaseControl()` via `IAuraSdk2`.
- What must be installed: since SDK 3.02.04 the SDK ships with the **LightingService library**: run `AuraServiceSetup.exe`, which installs the `LightingService` service plus the per-device-class HAL packages in the `aac` folder (keyboard, mouse, mousepad, headset, MB, VGA, DRAM, display, AIO fan, ...). Every device class you want must have its HAL installed. Armoury Crate installs the same stack; Aura Layer Manager is only needed for Unity/UE4 plugins.
- May a third-party program call it? **Yes - this is the officially supported third-party path** (public dev portal with C++, C# and Python tutorials; Python via `win32com.client.Dispatch("aura.sdk.1")`). No licence text restricts calling it from third-party code; redistribution of the installer itself is not covered by any licence we found, so Lightsmith must require the user's own ASUS software installation. Downsides: requires ASUS software + a running service, acquires exclusive control (vendor software must be idle), and Windows-only.

## Vendor software

What was downloaded (static inspection only; nothing was executed, installed or unpacked beyond data inspection):

| File | Size | Source | Packaging |
| --- | --- | --- | --- |
| `Lighting_Control_1.07.84_v2.zip` | 207,956,594 bytes | ASUS support site (Aura Sync / Lighting Control download) | ZIP containing an InstallShield `Setup.exe`/`AsusSetup.exe` pair plus `AuraSetup.exe`, `AuraLayerManagerSetup(x64).msi`, `GlckIODrvSetup.exe` and a `LightingService\` folder |
| `LightingService\AuraServiceSetup.exe` | 546,856 bytes (file version 3.4.34.0 per `LSInstall\HalVersion.txt`) | inside the zip | Installer for the LightingService service + Aura SDK COM registration; drops an `aac\` folder with one HAL installer per device class |
| `LSInstall\aac\*.exe` HAL installers | various | inside the zip | Per-class HALs: `AacKbSetup` 1.1.45.0, `AacMouseSetup` 1.x, `AacHeadSetSetup` 1.3.21.0, `AacMousePadSetup` 1.0.2.5, `AacMBSetup`, `AacVGASetup`, `AacSetup_DramHAL` 1.1.28.0, `AacDisplaySetup` 1.1.29.0, `AacTerminalHal` 1.0.35.0, `AacSetup_ENE_ESD_ASM` 1.0.9.5, `AacNBDTSetup` 2.4.1.0 (notebook device table), `AacSetupAIOFan`, `AacOddSetup`, vendor DRAM HALs (Kingston/Patriot/Phison/WD) |
| `LSInstall\aac\Hal\AXSP\` | - | inside the zip | Kernel-access helper stack: `AsIO.dll` (exports `ASIO_Open`, `ASIO_InPortB`/`OutPortB`, `MapPhysToLin`, `ReadMSR`/`WriteMSR`, ...), `ASUS_WMI.dll` (exports `IsSupportASUSWMI`, `read_smbus_byte`/`word`/`block`, `write_ec`, `read_hwm`, ...), `ATKEX.dll`, `atkexComSvc.exe` |
| `AuraSdk_x64.dll` / `AuraSdk_x86.dll` | (0 bytes - fetch failed) | ASUS Aura SDK package | The standalone SDK DLLs could not be retrieved this session; the SDK is normally delivered inside Armoury Crate / LightingService (see Aura SDK section). The COM facts above come from the official developer portal instead. |

Device database: no editable device database was found in the Lighting Control package; device knowledge is compiled into the per-class HAL binaries and the `AacNBDT` notebook device-table component (binary, not parsed). The `HalVersion.txt` file is the only plain-text inventory. Printable-string scans for `VID_`/`0x0B05` patterns found the expected ASUS identifiers but no usable VID/PID tables beyond what OpenRGB already documents.

Loadable vendor DLLs a third-party program could call at run time: `AuraServiceLib` COM classes (see above) - the supported path; `AsIO.dll` + ASUS WMI (`ASUS_WMI.dll`) for raw SMBus/port I/O - installed with Armoury Crate/LightingService on boards using those stacks, undocumented and risky (kernel driver, elevation required, no licence grants); `GlckIODrvSetup.exe` installs the GlckIO kernel driver used for DRAM HAL access (known-vulnerable driver lineage - avoid).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Aura USB motherboard packet layouts (`0xEC`, `0xB0`/`0x82`/`0x40`/`0x35`/`0x36`/`0x3F`) | high | Consistent across the OpenRGB driver family (GPL-2.0-or-later), widely field-tested by the project |
| Config-table offsets `0x02`/`0x1B`/`0x1D` and direct-channel numbering | high | Explicit in `AsusAuraMainboardController.cpp`; matches multiple board generations |
| `0x10` overflow flag for >255-LED direct streams | medium | Single implementation, few boards have >255 LEDs |
| Aura SMBus ENE register map and R,B,G colour order | high | Stable register map across many devices in OpenRGB; matches community captures |
| ENE apply `0x01` vs save `0xAA` distinction | high | Explicit two constants in the OpenRGB driver; the save value is the vendor "save" path |
| Aura GPU SMBus registers `0x04`-`0x0E` and magic `0x1589` | high | Long-standing OpenRGB driver |
| Keyboard `0xC0 0x81` per-key packets, 15 LEDs/packet, save `0x50 0x55` | high | Explicit in `AsusAuraKeyboardController.cpp`; the save constant is clearly named |
| Mouse `0x51 0x29` per-LED packets (5 LEDs/packet) | high | Explicit in `AsusAuraMouseController.cpp` |
| Balteus report id `0xEE`; Throne 15+3 LED split | high | Explicit in the respective drivers |
| Monitor gen-1 feature-report byte-per-write scheme | medium-high | Works but byte offsets vary per model (XG279Q base 0 vs 16); single driver source |
| Monitor gen-2 `0xEC` family (`0xB0`, `0x35`, `0x40 0x84`) | medium | Recent driver (2025), fewer models confirmed |
| Aura Core laptop `0x5D` command set and 168-key direct frames | high | Explicit in the driver; cross-checked with asusctl notes |
| TUF ATK WMI device ids and save magic `0xB4` | high | Explicit constants in the Windows driver |
| Aura SDK COM facts (ProgID, CLSID, LIBID, flow) | high | Official ASUS developer documentation |
| No keep-alive needed anywhere in these families | medium | No driver sends one; long-session behaviour unverified on hardware |
| 65-byte HID buffer length convention (report id + 64) | high | Consistent across all OpenRGB ASUS drivers |

Nothing in this file has been tested on hardware by Lightsmith.

## Implementation recommendation

- **Generic data-driven HID pack (fixed templates + colour offsets):** Aura USB addressable/motherboard direct mode (one template: `0xEC 0x40` + channel/apply flags, 20 LEDs/packet), Aura USB mice (`0x51 0x29`, 5 LEDs/packet) and keyboards' direct mode (`0xC0 0x81`, 15 LEDs/packet with 4-byte stride), Balteus and Throne direct packets, monitor gen-2 `0x40 0x84`, ROG Ally `0x5A 0xD1`. All are fixed-length, checksum-free output/feature reports where only a channel byte, an offset and RGB bytes change. A small "post-write" hook list (motherboard `0x36`+`0x3F` commit, Ally apply `0x5A 0xB5`) covers the effect path.
- **Real code needed:** Aura SMBus/ENE (two-step register addressing, block writes, DRAM remap, per-generation register bases and the R,B,G order), Aura Core laptop `0xBC` streaming frames and DMI-keyed device selection, the keyboard effect-mode packet family (per-model layout differences, Claymore variant), monitor gen-1 byte-per-write apply scheme, Ryuo/Strix LC oddities, and the TUF ATK WMI transport.
- **Never implement / guard against:** every save command - keyboard `0x50 0x55`, mouse/mousepad `0x50 0x03`, headset stand `0x50 0x55`, ROG Ally `0x5A 0xB4`, TUF WMI magic `0xB4`/save bit, ENE apply register value `0xAA`, GPU apply-as-save quirk. Lightsmith's driver layer should treat these ids as forbidden constants.
- **Optional bridge:** Aura SDK COM (`aura.sdk.1`) could be a Windows-only fallback backend when the user already runs Armoury Crate/LightingService, but it should never be the primary path (service dependency, exclusive control, no Linux support).

## Corrections found while writing the packs (round 3)

Verified against OpenRGB (`@ fbe93df29f3362c0b9b787700989ee6106deb1b6`) and `liquidctl` (`@ 292dc561361cfbc0cdee155c26662131fe160989`):

- **Aura Core laptop PID**: `AsusAuraCoreLaptopControllerDetect.cpp` registers SCAR 15 / 2021+ per-key laptops (`usage_page 0xFF31, usage 0x0079`, 64-byte `0x5D` reports) under PID **`0b05:19B6`** (`AURA_STRIX_SCAR_15_PID` in `AsusAuraCoreLaptopDevices.h`), not `0b05:1854` (`0x1854` and `0x1869` belong only to the older 17-byte `AsusAuraCoreController`; `0x1866` appears in both detectors).
- **Aura Core laptop `0x5D 0xB4` vs `0xBC`**: command `0xB4` is the commit/save opcode on the related ROG Ally (`0x5A 0xB4`) and TUF laptop (`0xB4` save magic) families, so treating `0x5D 0xB4` as unambiguously volatile is unsafe; `0x5D 0xBC` direct frames (10 chunks of 16 + 1 chunk of 7 for indices `0..166`, plus the `0x04` final packet for `167+`) do not send `0xB4` or `0xBD`.
- **TUF Gaming K1 (`0b05:1945`) and K5 (`0b05:1899`) zone count & `0x51 0x2C` layout**: both are **5-zone** keyboards (`ASUS_TUF_K1_LAYOUT_KEYS[1][5]`), not 3-zone; in `0x51 0x2C` mode packets they omit the `0x02` byte at offset `0x09` and place `R, G, B` at offsets `0x09..0x0B` instead of `0x0A..0x0C`.
- **Aura USB keyboard `0xC0 0x81` and Claymore**: byte `0x04` of `0xC0 0x81` is always `0x00` in `AsusAuraKeyboardController::UpdateLeds()` (chunk `0x01` is only used by the ROG Throne headset stand). Because `0xC0 0x81` packs 4-byte `[key_id, R, G, B]` entries with sparse per-model/per-layout key IDs (queried via `0x12 0x12`), it does not fit schema-1 packs; `asus_aura_keyboard.toml` drives whole-keyboard volatile `0x51 0x2C` colour and effects instead. ROG Claymore (`0b05:184d`) automatically calls `SaveMode()` (`0x50 0x55`) in `DeviceUpdateMode()` and is omitted.
- **ROG Ryuo / Ryujin / Ryujin II / Ryujin III**: in Ryuo/Ryujin direct packets (`0xEC 0x40 0x80 0x00 count ...`), byte 2 (`0x80`) is the standard Aura `AURA_DIRECT_CMD_APPLY` flag and byte 3 (`0x00`) is the LED offset. ROG Ryujin II (`0b05:1988`) and Ryujin III (`0b05:1aa2`, `1ada`, `1ade`, `1bcb`) appear in `liquidctl/driver/asus_ryujin.py` for fan/pump control and liquid temperature/RPM sensors only; neither OpenRGB nor `liquidctl` has a lighting protocol for them.
