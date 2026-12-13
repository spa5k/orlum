# SDK bridges: vendor SDK interface notes

Interface notes for a user-session process that loads vendor lighting SDKs at run time and sets colours through them. Seven SDKs are covered: Corsair iCUE SDK v4, Razer Chroma REST, SteelSeries GameSense, Logitech LED SDK, ASUS Aura SDK (COM), MSI Mystic Light SDK and Wooting RGB SDK.

Summary of what matters for the design:

- Only **Corsair**, **ASUS** and **MSI** enumerate real devices with per-device LED lists. **Wooting** enumerates its own keyboards by index. **Razer REST**, **GameSense** and **Logitech** have no device enumeration at all: a client addresses device *classes* (all keyboards, all mice, ...) and cannot tell which devices are connected.
- Razer and GameSense are plain local HTTP; nothing is loaded into the client. Corsair, Logitech and MSI need a vendor DLL in the client process; ASUS needs an in-process COM server registered by the vendor installer; Wooting's DLL is open source (MPL-2.0) and talks HID directly, with no vendor app.
- Stable device keys exist only for Corsair (`CorsairDeviceInfo.id` / `serial`). Everything else needs a synthetic key (class name, or type + index + name).
- Several vendor documents contradict themselves or their own samples. Each contradiction is called out under "Open points" in its section; these must be settled on hardware before the FFI is trusted.

Rules used for this note: every declaration, constant and JSON example is copied from the named header or document. Struct sizes and offsets are computed here from the declared field types for the MSVC x64 ABI (they are not stated by the vendors). "NOT FOUND" means the fact is not in the sources listed for that SDK; nothing was filled in from memory. No vendor binary was executed or loaded; DLL facts come from reading export tables, version resources and printable strings of the files only. Web sources were read on 2026-12-13.

On x64 Windows there is one C calling convention, so every function below is `extern "C"` in Rust (`extern "system"` is the same thing on x64). Where a header or sample names a convention for x86 it is given.

Contents:

1. [Corsair iCUE SDK v4](#1-corsair-icue-sdk-v4)
2. [Razer Chroma REST](#2-razer-chroma-rest)
3. [SteelSeries GameSense](#3-steelseries-gamesense)
4. [Logitech LED SDK](#4-logitech-led-sdk)
5. [ASUS Aura SDK (COM)](#5-asus-aura-sdk-com)
6. [MSI Mystic Light SDK](#6-msi-mystic-light-sdk)
7. [Wooting RGB SDK](#7-wooting-rgb-sdk)
8. [Summary table](#8-summary-table)

---

## 1. Corsair iCUE SDK v4

### 1a. Sources and licence

| Source | Location | Used for |
| --- | --- | --- |
| `iCUESDK.h`, `iCUESDKGlobal.h`, `iCUESDKLedIdEnum.h` (iCUE SDK v4.0.84) | `D:\LightsmithRE\sdk\corsair\` (same files under `redist\iCUESDK\include\iCUESDK\`) | All declarations below |
| "iCUE SDK - Overview and Reference", protocol version 18 | `D:\LightsmithRE\sdk\corsair\index.html`; online https://corsairofficial.github.io/cue-sdk ; PDF in `redist\iCUESDK\doc\` | Behaviour, error lists, EULA |
| Release archive `iCUESDK_4.0.84.zip` (published 2023-11-21) | https://github.com/CorsairOfficial/cue-sdk/releases | Package layout |
| `iCUESDK.x64_2019.dll` 4.0.84.0 (export table, version resource, strings) | `D:\LightsmithRE\sdk\corsair\redist\iCUESDK\redist\x64\` | Exports, signer, imports |

Licence: the GitHub repository has no licence file (GitHub API reports none). Headers, documentation and DLL are covered by the "On-Line End User License Agreement" printed at the end of the reference. Short quotes:

- "CORSAIR grants to You a nonexclusive, nontransferable (except as may be required by applicable law) royalty-free license to allow You to use the Software."
- "You may not transfer or assign all or any portion of the Software, or any rights granted in this Agreement, to any other person."
- "You will not reverse engineer, decompile, translate, disassemble, or otherwise attempt to discover the source code of the Software."

The EULA has no clause that grants redistribution of the DLL. The package nevertheless ships a `redist` folder ("redist contains both 32 and 64 bit .dll files"). Whether Lightsmith may ship the DLL is a question for the owner, not answered by the text.

### 1b. Finding it at run time

- x64 DLL name: `iCUESDK.x64_2019.dll` (the export table's own name is the same). It exports exactly the 21 `Corsair*` functions declared in the header, undecorated.
- Signed (Authenticode); the certificate subject string in the file is "Corsair Memory, Inc.", issued by "DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1". Version resource: CompanyName "Corsair Memory, Inc.", FileVersion 4.0.84.0.
- Imports `MSVCP140.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and UCRT API sets, so the Visual C++ 2015-2022 x64 runtime must be present.
- Transport to iCUE: the DLL contains the string `\\.\pipe\` (named pipe). The pipe name is NOT FOUND (not needed by a client of the DLL).
- A copy of the DLL installed by iCUE, a registry key or a file giving its location: NOT FOUND. The documentation describes the DLL only as part of the SDK package that the client application carries. Minimum host: "SDK features are supported in iCUE version 4.31 or higher."
- iCUE install folder and registry keys: NOT FOUND in these sources.

### 1c. Call sequence

1. `CorsairConnect(onStateChanged, context)`. Returns at once; the result arrives through the callback as `CorsairSessionState` transitions. The client starts in `CSS_Closed`, goes to `CSS_Connecting`, then one of:
   - `CSS_Connected` (6): ready.
   - `CSS_Timeout` (3): "when iCUE was not found". This covers both "not installed" and "installed but not running"; the SDK cannot tell them apart. `CorsairGetSessionDetails` then returns `serverVersion` and `serverHostVersion` as `{0,0,0}`.
   - `CSS_ConnectionRefused` (4): "if third-party control is disabled in iCUE settings".
   - The SDK "performs automatic reconnects to go from failing state back to CSS_Connecting", so the client just keeps listening.
   - After that, every other call returns `CE_NotConnected` (1) while not connected ("iCUE is not running or was shut down or third-party control is disabled in iCUE settings").
2. `CorsairGetSessionDetails(&details)` to log client, server and iCUE versions.
3. `CorsairGetDevices(&filter, CORSAIR_DEVICE_COUNT_MAX, devices, &size)` with `filter.deviceTypeMask = CDT_All`. Each `CorsairDeviceInfo` gives type, id, serial, model, `ledCount`, `channelCount`.
4. Optional: `CorsairSubscribeForEvents` to get `CEI_DeviceConnectionStatusChangedEvent`. After `CSS_Connected` the SDK sends one such event for every connected device; after `CSS_Closed` or `CSS_ConnectionLost` it sends a disconnect event for every device.
5. `CorsairGetLedPositions(deviceId, CORSAIR_DEVICE_LEDCOUNT_MAX, positions, &size)`: the LED ids (`CorsairLedLuid`) and positions. Units: millimetres for keyboards, mice, mousemats, headset stands and memory modules; "logical units" for DIY devices, headsets and coolers.
6. Channel layout of DIY controllers and coolers: `CorsairReadDeviceProperty` with `CDPI_ChannelLedCount`, `CDPI_ChannelDeviceCount`, `CDPI_ChannelDeviceLedCountArray`, `CDPI_ChannelDeviceTypeArray` (index = channel); free each result with `CorsairFreeProperty`.
7. Take control. Default is shared: the client's colours are a layer above iCUE (iCUE has priority 127, shared clients 128; `CorsairSetLayerPriority(0..255)` changes it). Exclusive: `CorsairRequestControl(deviceId or NULL, CAL_ExclusiveLightingControl)`. Errors: `CE_NoControl` (another client holds exclusive control), `CE_NotAllowed` ("if exclusive control is disabled in iCUE settings").
8. Set colours: `CorsairSetLedColorsBuffer(deviceId, n, colors)` once per device, then one `CorsairSetLedColorsFlushBufferAsync(callback, context)` for all devices. `CorsairSetLedColors` is the synchronous single-device form. Unknown LED ids are ignored and still return `CE_Success`. Duplicate ids: last one wins. Colours are retained until changed.
9. Release: `CorsairReleaseControl(deviceId or NULL)` ("iCUE should clear all colors set by previous calls ... if client had exclusive lighting access level and devices should show lightings that come from iCUE"), `CorsairUnsubscribeFromEvents()`, `CorsairDisconnect()` (the state callback fires with `CSS_Closed` before it returns).

LED id format (`CorsairLedLuid`, 32 bits): bits 31..16 = `CorsairLedGroup`, bits 15..0 = index or id inside the group, starting at 1; 0 is invalid. Examples from the reference: `0x00000005` = `CLG_Keyboard`, `CLK_F4`; `0x00010001` = `CLG_KeyboardGKeys` key G1; `0x00060001` = first headset LED.

### 1d. Declarations (iCUESDK.h, iCUESDKLedIdEnum.h, v4.0.84)

The header is C++ (`bool` fields, `const unsigned int` array sizes, unnamed union) wrapped in `extern "C"`. No calling convention is written, so it is `__cdecl`. Enums are 4-byte `int`. `bool` is 1 byte. All strings are `char` arrays described as "null terminated Unicode string"; the encoding (UTF-8 or other) is NOT FOUND, treat as bytes and decode as UTF-8 lossily.

Constants:

```c
const unsigned int CORSAIR_STRING_SIZE_S = 64;
const unsigned int CORSAIR_STRING_SIZE_M = 128;
const unsigned int CORSAIR_LAYER_PRIORITY_MAX = 255;
const unsigned int CORSAIR_DEVICE_COUNT_MAX = 64;
const unsigned int CORSAIR_DEVICE_LEDCOUNT_MAX = 512;
typedef char CorsairDeviceId[CORSAIR_STRING_SIZE_M];   // char[128]
typedef unsigned int CorsairLedLuid;
```

A `const CorsairDeviceId deviceId` parameter is a `const char*` to a NUL-terminated id.

Enums (all values):

| Enum | Values |
| --- | --- |
| `CorsairError` | `CE_Success`=0, `CE_NotConnected`=1, `CE_NoControl`=2, `CE_IncompatibleProtocol`=3, `CE_InvalidArguments`=4, `CE_InvalidOperation`=5, `CE_DeviceNotFound`=6, `CE_NotAllowed`=7 |
| `CorsairSessionState` | `CSS_Invalid`=0, `CSS_Closed`=1, `CSS_Connecting`=2, `CSS_Timeout`=3, `CSS_ConnectionRefused`=4, `CSS_ConnectionLost`=5, `CSS_Connected`=6 |
| `CorsairDeviceType` | `CDT_Unknown`=0x0000, `CDT_Keyboard`=0x0001, `CDT_Mouse`=0x0002, `CDT_Mousemat`=0x0004, `CDT_Headset`=0x0008, `CDT_HeadsetStand`=0x0010, `CDT_FanLedController`=0x0020, `CDT_LedController`=0x0040, `CDT_MemoryModule`=0x0080, `CDT_Cooler`=0x0100, `CDT_Motherboard`=0x0200, `CDT_GraphicsCard`=0x0400, `CDT_Touchbar`=0x0800, `CDT_GameController`=0x1000, `CDT_All`=0xFFFFFFFF |
| `CorsairEventId` | `CEI_Invalid`=0, `CEI_DeviceConnectionStatusChangedEvent`=1, `CEI_KeyEvent`=2 |
| `CorsairMacroKeyId` | `CMKI_Invalid`=0, `CMKI_1`=1 ... `CMKI_20`=20 (consecutive) |
| `CorsairDevicePropertyId` | `CDPI_Invalid`=0, `CDPI_PropertyArray`=1, `CDPI_MicEnabled`=2, `CDPI_SurroundSoundEnabled`=3, `CDPI_SidetoneEnabled`=4, `CDPI_EqualizerPreset`=5, `CDPI_PhysicalLayout`=6, `CDPI_LogicalLayout`=7, `CDPI_MacroKeyArray`=8, `CDPI_BatteryLevel`=9, `CDPI_ChannelLedCount`=10, `CDPI_ChannelDeviceCount`=11, `CDPI_ChannelDeviceLedCountArray`=12, `CDPI_ChannelDeviceTypeArray`=13 |
| `CorsairDataType` | `CT_Boolean`=0, `CT_Int32`=1, `CT_Float64`=2, `CT_String`=3, `CT_Boolean_Array`=16, `CT_Int32_Array`=17, `CT_Float64_Array`=18, `CT_String_Array`=19 |
| `CorsairPropertyFlag` | `CPF_None`=0x00, `CPF_CanRead`=0x01, `CPF_CanWrite`=0x02, `CPF_Indexed`=0x04 |
| `CorsairPhysicalLayout` | `CPL_Invalid`=0, `CPL_US`=1, `CPL_UK`=2, `CPL_JP`=3, `CPL_KR`=4, `CPL_BR`=5 |
| `CorsairLogicalLayout` | `CLL_Invalid`=0, `CLL_US_Int`=1, `CLL_NA`=2, `CLL_EU`=3, `CLL_UK`=4, `CLL_BE`=5, `CLL_BR`=6, `CLL_CH`=7, `CLL_CN`=8, `CLL_DE`=9, `CLL_ES`=10, `CLL_FR`=11, `CLL_IT`=12, `CLL_ND`=13, `CLL_RU`=14, `CLL_JP`=15, `CLL_KR`=16, `CLL_TW`=17, `CLL_MEX`=18 |
| `CorsairChannelDeviceType` | `CCDT_Invalid`=0, `CCDT_HD_Fan`=1, `CCDT_SP_Fan`=2, `CCDT_LL_Fan`=3, `CCDT_ML_Fan`=4, `CCDT_QL_Fan`=5, `CCDT_8LedSeriesFan`=6, `CCDT_Strip`=7, `CCDT_DAP`=8, `CCDT_Pump`=9, `CCDT_DRAM`=10, `CCDT_WaterBlock`=11, `CCDT_QX_Fan`=12 |
| `CorsairAccessLevel` | `CAL_Shared`=0, `CAL_ExclusiveLightingControl`=1, `CAL_ExclusiveKeyEventsListening`=2, `CAL_ExclusiveLightingControlAndKeyEventsListening`=3 |
| `CorsairLedGroup` | `CLG_Keyboard`=0, `CLG_KeyboardGKeys`=1, `CLG_KeyboardEdge`=2, `CLG_KeyboardOem`=3, `CLG_Mouse`=4, `CLG_Mousemat`=5, `CLG_Headset`=6, `CLG_HeadsetStand`=7, `CLG_MemoryModule`=8, `CLG_Motherboard`=9, `CLG_GraphicsCard`=10, `CLG_DIY_Channel1`=11, `CLG_DIY_Channel2`=12, `CLG_DIY_Channel3`=13, `CLG_Touchbar`=14, `CLG_GameController`=15 |

`CDT_All` is `0xFFFFFFFF` in an `int`-based enum, i.e. -1; `CorsairDeviceFilter.deviceTypeMask` is an `int`.

`CorsairLedId_Keyboard` (group `CLG_Keyboard`), consecutive from `CLK_Invalid`=0. In order, 1 to 129: `CLK_Escape`=1, `F1`..`F12`=2..13, `GraveAccentAndTilde`=14, `1`..`9`=15..23, `0`=24, `MinusAndUnderscore`=25, `EqualsAndPlus`=26, `Backspace`=27, `Tab`=28, `Q`=29, `W`=30, `E`=31, `R`=32, `T`=33, `Y`=34, `U`=35, `I`=36, `O`=37, `P`=38, `BracketLeft`=39, `BracketRight`=40, `CapsLock`=41, `A`=42, `S`=43, `D`=44, `F`=45, `G`=46, `H`=47, `J`=48, `K`=49, `L`=50, `SemicolonAndColon`=51, `ApostropheAndDoubleQuote`=52, `Backslash`=53, `Enter`=54, `LeftShift`=55, `NonUsBackslash`=56, `Z`=57, `X`=58, `C`=59, `V`=60, `B`=61, `N`=62, `M`=63, `CommaAndLessThan`=64, `PeriodAndBiggerThan`=65, `SlashAndQuestionMark`=66, `RightShift`=67, `LeftCtrl`=68, `LeftGui`=69, `LeftAlt`=70, `Space`=71, `RightAlt`=72, `RightGui`=73, `Application`=74, `RightCtrl`=75, `LedProgramming`=76, `Lang1`=77, `Lang2`=78, `International1`..`International5`=79..83, `PrintScreen`=84, `ScrollLock`=85, `PauseBreak`=86, `Insert`=87, `Home`=88, `PageUp`=89, `Delete`=90, `End`=91, `PageDown`=92, `UpArrow`=93, `LeftArrow`=94, `DownArrow`=95, `RightArrow`=96, `NonUsTilde`=97, `Brightness`=98, `WinLock`=99, `Mute`=100, `Stop`=101, `ScanPreviousTrack`=102, `PlayPause`=103, `ScanNextTrack`=104, `NumLock`=105, `KeypadSlash`=106, `KeypadAsterisk`=107, `KeypadMinus`=108, `Keypad7`=109, `Keypad8`=110, `Keypad9`=111, `KeypadPlus`=112, `Keypad4`=113, `Keypad5`=114, `Keypad6`=115, `Keypad1`=116, `Keypad2`=117, `Keypad3`=118, `KeypadComma`=119, `KeypadEnter`=120, `Keypad0`=121, `KeypadPeriodAndDelete`=122, `VolumeUp`=123, `VolumeDown`=124, `MR`=125, `M1`=126, `M2`=127, `M3`=128, `Fn`=129 (all with the `CLK_` prefix). Other groups have no named ids; they are plain indices from 1.

Structs (field order as declared; x64 offsets and sizes computed):

| Struct | Fields (offset: type name) | Size / align |
| --- | --- | --- |
| `CorsairVersion` | 0: `int major`; 4: `int minor`; 8: `int patch` | 12 / 4 |
| `CorsairSessionDetails` | 0: `CorsairVersion clientVersion`; 12: `CorsairVersion serverVersion`; 24: `CorsairVersion serverHostVersion` | 36 / 4 |
| `CorsairSessionStateChanged` | 0: `CorsairSessionState state`; 4: `CorsairSessionDetails details` | 40 / 4 |
| `CorsairDeviceInfo` | 0: `CorsairDeviceType type`; 4: `CorsairDeviceId id` (`char[128]`); 132: `char serial[128]`; 260: `char model[128]`; 388: `int ledCount`; 392: `int channelCount` | 396 / 4 |
| `CorsairLedPosition` | 0: `CorsairLedLuid id`; 8: `double cx`; 16: `double cy` | 24 / 8 |
| `CorsairDeviceFilter` | 0: `int deviceTypeMask` | 4 / 4 |
| `CorsairDeviceConnectionStatusChangedEvent` | 0: `CorsairDeviceId deviceId`; 128: `bool isConnected` | 129 / 1 |
| `CorsairKeyEvent` | 0: `CorsairDeviceId deviceId`; 128: `CorsairMacroKeyId keyId`; 132: `bool isPressed` | 136 / 4 |
| `CorsairEvent` | 0: `CorsairEventId id`; 8: unnamed union of `const CorsairDeviceConnectionStatusChangedEvent *deviceConnectionStatusChangedEvent` and `const CorsairKeyEvent *keyEvent` | 16 / 8 |
| `CorsairDataType_BooleanArray` | 0: `bool *items`; 8: `unsigned int count` | 16 / 8 |
| `CorsairDataType_Int32Array` | 0: `int *items`; 8: `unsigned int count` | 16 / 8 |
| `CorsairDataType_Float64Array` | 0: `double *items`; 8: `unsigned int count` | 16 / 8 |
| `CorsairDataType_StringArray` | 0: `char **items`; 8: `unsigned int count` | 16 / 8 |
| `union CorsairDataValue` | `bool boolean`; `int int32`; `double float64`; `char* string`; the four array structs (`boolean_array`, `int32_array`, `float64_array`, `string_array`) | 16 / 8 |
| `CorsairProperty` | 0: `CorsairDataType type`; 8: `CorsairDataValue value` | 24 / 8 |
| `CorsairLedColor` | 0: `CorsairLedLuid id`; 4: `unsigned char r`; 5: `g`; 6: `b`; 7: `a` (alpha, 255 = opaque) | 8 / 4 |
| `CorsairKeyEventConfiguration` | 0: `CorsairMacroKeyId keyId`; 4: `bool isIntercepted` | 8 / 4 |

Callbacks and functions (`CORSAIR_ICUE_SDK_EXPORT` is `__declspec(dllimport)` for a client):

```c
typedef void(*CorsairSessionStateChangedHandler)(void *context, const CorsairSessionStateChanged *eventData);
typedef void(*CorsairAsyncCallback)(void *context, CorsairError error);
typedef void(*CorsairEventHandler)(void *context, const CorsairEvent *event);

CorsairError CorsairConnect(CorsairSessionStateChangedHandler onStateChanged, void *context);
CorsairError CorsairGetSessionDetails(CorsairSessionDetails *details);
CorsairError CorsairDisconnect();
CorsairError CorsairGetDevices(const CorsairDeviceFilter *filter, int sizeMax, CorsairDeviceInfo *devices, int *size);
CorsairError CorsairGetDeviceInfo(const CorsairDeviceId deviceId, CorsairDeviceInfo *deviceInfo);
CorsairError CorsairGetLedPositions(const CorsairDeviceId deviceId, int sizeMax, CorsairLedPosition *ledPositions, int *size);
CorsairError CorsairSubscribeForEvents(CorsairEventHandler onEvent, void *context);
CorsairError CorsairUnsubscribeFromEvents();
CorsairError CorsairConfigureKeyEvent(const CorsairDeviceId deviceId, const CorsairKeyEventConfiguration *config);
CorsairError CorsairGetDevicePropertyInfo(const CorsairDeviceId deviceId, CorsairDevicePropertyId propertyId, unsigned int index, CorsairDataType *dataType, unsigned int *flags);
CorsairError CorsairReadDeviceProperty(const CorsairDeviceId deviceId, CorsairDevicePropertyId propertyId, unsigned int index, CorsairProperty *property);
CorsairError CorsairWriteDeviceProperty(const CorsairDeviceId deviceId, CorsairDevicePropertyId propertyId, unsigned int index, const CorsairProperty *property);
CorsairError CorsairFreeProperty(CorsairProperty *property);
CorsairError CorsairSetLedColors(const CorsairDeviceId deviceId, int size, const CorsairLedColor *ledColors);
CorsairError CorsairSetLedColorsBuffer(const CorsairDeviceId deviceId, int size, const CorsairLedColor *ledColors);
CorsairError CorsairSetLedColorsFlushBufferAsync(CorsairAsyncCallback callback, void *context);
CorsairError CorsairGetLedColors(const CorsairDeviceId deviceId, int size, CorsairLedColor *ledColors);
CorsairError CorsairSetLayerPriority(unsigned int priority);
CorsairError CorsairGetLedLuidForKeyName(const CorsairDeviceId deviceId, char keyName, CorsairLedLuid *ledId);
CorsairError CorsairRequestControl(const CorsairDeviceId deviceId, CorsairAccessLevel accessLevel);
CorsairError CorsairReleaseControl(const CorsairDeviceId deviceId);
```

Details from the reference: `CorsairConnect` fails with `CE_InvalidArguments` if the handler is NULL and `CE_InvalidOperation` if already connected or connecting. `CorsairSetLedColorsFlushBufferAsync` accepts a NULL callback; callback errors are `CE_NotConnected`, `CE_NoControl`. `CorsairRequestControl` and `CorsairReleaseControl` accept NULL for "all devices" (the release page also lists `CE_InvalidArguments` "if deviceId is NULL", which contradicts its own parameter text). Single-colour LEDs use the maximum of r, g, b as brightness; on/off LEDs switch on at a value >= 128.

### 1e. Threading and session constraints

- Elevation: "iCUE and SDK client must run with identical access rights: either with regular access or 'As Administrator'". A normal (non-elevated) bridge matches a normally started iCUE.
- Interactive session: "Both iCUE and SDK are designed to work on a local computer and will not work if accessed remotely through Microsoft RDP." On Win+L the SDK goes to `CSS_ConnectionLost` and returns to `CSS_Connected` on unlock; channels are preserved.
- Callback thread: NOT FOUND (assume an SDK-owned thread; do not block in callbacks).
- Rate limit / frame rate: NOT FOUND.
- Heartbeat: none; the session lives as long as the connection.
- LEDs the SDK cannot drive: side LEDs on STRAFE keyboards; some service indicators (WinLock, Profile) are silently ignored.

### 1f. Client dies without releasing

NOT FOUND as a direct statement. The only documented clean-up is `CorsairReleaseControl` (iCUE clears SDK colours and shows its own lighting). What iCUE does when the pipe closes without it must be observed.

### 1g. Device types to Lightsmith kinds

| `CorsairDeviceType` | Lightsmith kind |
| --- | --- |
| `CDT_Keyboard` | keyboard |
| `CDT_Mouse` | mouse |
| `CDT_Mousemat` | mousepad |
| `CDT_Headset` | headset |
| `CDT_HeadsetStand` | other |
| `CDT_FanLedController` ("DIY-devices like Commander PRO") | fan_hub |
| `CDT_LedController` ("DIY-devices like Lighting Node PRO") | led_strip |
| `CDT_MemoryModule` | dram |
| `CDT_Cooler` | cooler |
| `CDT_Motherboard` | motherboard |
| `CDT_GraphicsCard` | gpu |
| `CDT_Touchbar`, `CDT_GameController`, `CDT_Unknown` | other |

No SDK type maps to microphone, light or speaker. `CorsairChannelDeviceType` (fan, strip, pump, DRAM, water block) describes what hangs on a channel and can name zones.

### 1h. Stable device key

`CorsairDeviceInfo.id` ("unique device identifier"), with `serial` as a cross-check when it is not empty ("Can be empty, if serial number is not available"). Whether `id` survives an iCUE restart or a different USB port is NOT FOUND; verify, and fall back to `model` + `serial`.

---

## 2. Razer Chroma REST

### 2a. Sources and licence

| Source | URL | Used for |
| --- | --- | --- |
| "Razer Chroma SDK REST Documentation", Razer Chroma SDK v4.0 (doxygen) | https://assets.razerzone.com/dev_portal/REST/html/index.html and its pages `md__r_e_s_t_external_01_init.html` ... `11_heartbeat.html` | All endpoints and JSON |
| `RzErrors.h`, `RzChromaSDKTypes.h`, `RzChromaSDKDefines.h`, `RzChromaSDKDevices.h` listings in the same site | `_rz_errors_8h_source.html`, `_rz_chroma_s_d_k_types_8h_source.html`, `_rz_chroma_s_d_k_defines_8h_source.html`, `_rz_chroma_s_d_k_devices_8h_source.html` | Error codes, grid sizes, device GUIDs |
| Chroma Link Guide | https://developer.razer.com/works-with-chroma/chroma-link-guide/ | Meaning of the 5 Chroma Link LEDs |
| Chroma SDK landing page (maintenance status) | https://doc.wyvrn.com/docs/chroma-sdk/ ; REST page https://doc.wyvrn.com/docs/chroma-sdk/chroma-rgb-rest-api/ (only links back to the doxygen site) | Status |
| EULA | https://www.wyvrn.com/eula/ | Licence |

Licence: the documentation site itself carries no licence text. The SDK programme is under the WYVRN "General Terms of Use": "WYVRN hereby grants to you a non-exclusive, non-transferable, non-sublicensable, revocable, royalty-free right and license to access and use the Software and Licensed Materials for research and development purposes in order to integrate the Software and Licensed Materials into your Services." It also requires showing the trademark ("You shall use and display the Trademark in a splash screen on your website and in the credits section of your Services") and written notice before commercial distribution. A REST client loads no Razer code at all; the terms concern use of the documentation and the service. Status: "The Chroma SDK is no longer actively maintained. Only major bug fixes are made, if any."

### 2b. Finding it at run time

- Endpoints: "The Chroma SDK RESTful server has the following URI http://localhost:54235/razer/chromasdk and https://chromasdk.io:54236/razer/chromasdk". Fixed ports; there is no discovery file.
- `GET` on that URI "will return the current Chroma SDK version that is present in the system". Response JSON shape: NOT FOUND.
- Which Razer component hosts the server, its install folder, registry keys, signer: NOT FOUND in the REST documentation.

### 2c. Call sequence

1. `POST http://localhost:54235/razer/chromasdk` with the application description. Success returns `sessionid` and `uri`; every later request goes to that `uri`.
2. Tell failure modes apart (the documentation gives no table; these are the documented symptoms):
   - TCP connection refused on 54235: nothing is listening. "Not installed" and "installed but not running" cannot be distinguished through this API.
   - Init answers `{"result": <code>}` with a code from `RzErrors.h` (table in 2d), for example `RZRESULT_SERVICE_NOT_ACTIVE` 1062 or `RZRESULT_RESOURCE_DISABLED` 4309. Which code is returned when the user has switched Chroma apps off: NOT FOUND.
3. Enumerate devices: not possible. The REST API has no enumeration endpoint; device model, LED count and positions are not available. A client declares device classes in `device_supported` and writes to class endpoints. Grid sizes are fixed per class (2d).
4. Take control: implicit; the first effect sent on a class endpoint replaces Razer's own lighting for that class.
5. Set per-LED colours: `PUT <uri>/<class>` with `CHROMA_CUSTOM` (or `CHROMA_STATIC` for one colour). `PUT` applies at once; `POST` only creates an effect and returns an `id` to apply later with `PUT <uri>/effect`. For streaming frames use `PUT`.
6. Flush: none; each `PUT` is a frame.
7. Keep alive: `PUT <uri>/heartbeat` ("Recommended frequency for heartbeat is 1 second"; "Default connection time out is 15 seconds").
8. Release: `DELETE <uri>` ("Chroma SDK MUST perform the uninitialization to free up resources").

### 2d. Requests and responses

Colour encoding. Every colour is a JSON number "in BGR format": `value = red | (green << 8) | (blue << 16)` (`0x00BBGGRR`, the Windows `COLORREF` layout; `RzChromaSDKTypes.h` says of `RZCOLOR`: "1st byte = Red; 2nd byte = Green; 3rd byte = Blue; 4th byte = Alpha (if applicable)"). Examples used by the documentation: 255 = red, 65280 = green, 16711680 = blue, 65535 = yellow, 16776960 = cyan, 16711935 = magenta, 16777215 = white.

Init, `POST /razer/chromasdk` (verbatim from the documentation):

```json
{
    "title": "Razer Chroma SDK RESTful Test Application",
    "description": "This is a REST interface test application",
    "author": {
        "name": "Chroma Developer",
        "contact": "www.razerzone.com"
    },
    "device_supported": [
        "keyboard",
        "mouse",
        "headset",
        "mousepad",
        "keypad",
        "chromalink"],
    "category": "application"
}
```

Limits: `title` max 64, `description` max 256, `author.name` max 64, `author.contact` max 64; `device_supported` needs at least one of `keyboard`, `mouse`, `headset`, `mousepad`, `keypad`, `chromalink`; `category` is `application` or `game`.

Success response as printed (note that the documentation omits the quotes around the URI, and that its example port equals the session id; treat `uri` as the string to use and do not build it from `sessionid`):

```
{
    "sessionid" : 123456,
    "uri" : http://localhost:123456/chromasdk
}
```

Failure response: `{ "result" : 0 }` where `result` is an `RzErrors.h` code.

Heartbeat, `PUT <uri>/heartbeat` (no body documented). Response: `{ "tick" : 1 }` ("Tick count will be increased everytime the api is called").

Uninitialise, `DELETE <uri>`. Response: `{ "result" : 0 }`.

Effect endpoints, all relative to `<uri>`. Every `PUT` answers `{ "result" : 0 }`; every `POST` answers `{ "result" : 0, "id": "9E61C0E2-9E46-4EC9-962C-9E36C7FE20C3" }` (the documentation prints it without the comma). `CHROMA_NONE` (`{ "effect": "CHROMA_NONE" }`) turns the class off. `CHROMA_STATIC` is the same on every class:

```json
{
    "effect": "CHROMA_STATIC",
    "param": {
        "color": 255
    }
}
```

`CHROMA_CUSTOM` per class (dimensions from the REST pages, confirmed against `RzChromaSDKTypes.h`):

| Endpoint | Custom effect name | `param` shape | Header constant |
| --- | --- | --- | --- |
| `/keyboard` | `CHROMA_CUSTOM` | array of 6 rows, each 22 numbers | `Keyboard::MAX_ROW` = 6, `MAX_COLUMN` = 22 |
| `/keyboard` | `CHROMA_CUSTOM_KEY` | object `{"color": 6x22, "key": 6x22}` | `Keyboard::CUSTOM_KEY_EFFECT_TYPE` |
| `/keyboard` | `CHROMA_CUSTOM2` | object `{"color": 8x24, "key": 6x22}` | `Keyboard::v2::MAX_ROW` = 8, `MAX_COLUMN` = 24 |
| `/mouse` | `CHROMA_CUSTOM2` | array of 9 rows, each 7 numbers | `Mouse::MAX_ROW` = 9, `MAX_COLUMN` = 7 |
| `/mousepad` | `CHROMA_CUSTOM` | flat array, "An array of 20 elements" | `Mousepad::MAX_LEDS` = 15, `Mousepad::v2::MAX_LEDS` = 20 |
| `/headset` | `CHROMA_CUSTOM` | flat array of 5 | `Headset::MAX_LEDS` = 5 |
| `/keypad` | `CHROMA_CUSTOM` | array of 4 rows, each 5 numbers | `Keypad::MAX_ROW` = 4, `MAX_COLUMN` = 5 |
| `/chromalink` | `CHROMA_CUSTOM` | flat array of 5 | `ChromaLink::MAX_LEDS` = 5 |

Keyboard `CHROMA_CUSTOM` (verbatim):

```json
{
    "effect":"CHROMA_CUSTOM",
    "param":[
        [ 255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255 ],
        [ 65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280,65280 ],
        [ 16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680,16711680 ],
        [ 65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535,65535 ],
        [ 16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960,16776960 ],
        [ 16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935,16711935 ]
    ]
}
```

Keyboard `CHROMA_CUSTOM_KEY`: `param` is `{"color": [6 rows x 22], "key": [6 rows x 22]}`. In `key`, a cell that should override the grid colour is `0x01000000 | colour` ("Specify a bit mask of 0x01000000 (16777216) with the color value for each keys that has an effect"); other cells are 0. The documentation's own example writes cells as `(16777216 | ~255)`, which is not JSON; send plain numbers. Key positions inside the 6x22 grid are the `RZKEY` values of `RzChromaSDKTypes.h`: high byte = row, low byte = column (`RZKEY_ESC` = 0x0001, `RZKEY_F1` = 0x0003, `RZKEY_1` = 0x0102, `RZLED_LOGO` = 0x0014).

Mouse `CHROMA_CUSTOM2` (verbatim; 9 rows x 7 columns):

```json
{
    "effect":"CHROMA_CUSTOM2",
    "param":[
        [ 255,255,255,255,255,255,255 ],
        [ 65280,65280,65280,65280,65280,65280,65280 ],
        [ 16711680,16711680,16711680,16711680,16711680,16711680,16711680 ],
        [ 65535,65535,65535,65535,65535,65535,65535 ],
        [ 16711935,16711935,16711935,16711935,16711935,16711935,16711935 ],
        [ 255,255,255,255,255,255,255 ],
        [ 65280,65280,65280,65280,65280,65280,65280 ],
        [ 16711680,16711680,16711680,16711680,16711680,16711680,16711680 ],
        [ 255,255,255,255,255,255,255 ]
    ]
}
```

Mouse LED positions in that grid are the `Mouse::RZLED2` values (high byte = row, low byte = column): `RZLED2_SCROLLWHEEL` = 0x0203, `RZLED2_LOGO` = 0x0703, `RZLED2_BACKLIGHT` = 0x0403, `RZLED2_LEFT_SIDE1`..`7` = 0x0100..0x0700, `RZLED2_BOTTOM1`..`5` = 0x0801..0x0805, `RZLED2_RIGHT_SIDE1`..`7` = 0x0106..0x0706.

Mousepad `CHROMA_CUSTOM` (verbatim, 20 elements):

```json
{
    "effect":"CHROMA_CUSTOM",
    "param":[ 255, 255, 255, 255, 255, 65280, 65280, 65280, 65280, 65280, 16711680, 16711680, 16711680, 16711680, 16711680, 16777215, 16777215, 16777215, 16777215, 16777215]
}
```

Headset `CHROMA_CUSTOM` (verbatim): `{ "effect":"CHROMA_CUSTOM", "param":[ 255, 255, 255, 255, 255 ] }`

Keypad `CHROMA_CUSTOM` (verbatim, 4 rows x 5 columns):

```json
{
    "effect":"CHROMA_CUSTOM",
    "param":[
        [ 255,255,255,255,255 ],
        [ 65280,65280,65280,65280,65280 ],
        [ 16711680,16711680,16711680,16711680,16711680 ],
        [ 65535,65535,65535,65535,65535 ]
    ]
}
```

Chroma Link `CHROMA_CUSTOM` (verbatim): `{ "effect":"CHROMA_CUSTOM", "param":[ 255, 65280, 16711680, 65535, 16711935 ] }`. The five elements are the virtual LEDs CL1..CL5: "CL1 will be constantly applied to ALL LEDs regardless of the position or amount"; CL2 to CL5 "are meant for special animated effects and will be applied over CL1".

Stored effects: `PUT <uri>/effect` with `{ "id": "<guid>" }` or `{ "ids": [ ... ] }` applies; `DELETE <uri>/effect` with the same bodies frees ("Effects must be deleted to free resources"). Responses: `{ "result" : 0 }` or `{ "results": [ { "result": 0 }, ... ] }`. A `POST` with `{ "effects": [ ... ] }` creates several and answers `{ "results": [ { "id": "...", "result": 0 }, ... ] }`.

Device-specific endpoint: `/devid=<guid>` where the GUID is a device id of `RzChromaSDKDefines.h` "without the curly brackets", for example `/devid=2ea1bb63-ca28-428d-9f06-196b88330bbb` (Blackwidow Chroma). `CHROMA_CUSTOM` there takes "An array that the device accepts" (shape per device NOT FOUND). The header lists only old models (12 keyboards, 9 mice, 4 headsets, Firefly, Tartarus, Orbweaver, Lenovo Y900 / Y27, Core, Chroma Box, Nommo / Nommo Pro) plus the virtual `DESKTOP` device `EB96AB11-E327-4BC0-B3E3-862BBB963B5D`. This is not a general per-device mechanism.

`RzErrors.h` (all values): `RZRESULT_INVALID` -1, `RZRESULT_SUCCESS` 0, `RZRESULT_ACCESS_DENIED` 5, `RZRESULT_INVALID_HANDLE` 6, `RZRESULT_NOT_SUPPORTED` 50, `RZRESULT_INVALID_PARAMETER` 87, `RZRESULT_NO_MORE_ITEMS` 259, `RZRESULT_SERVICE_NOT_ACTIVE` 1062 ("The service has not been started"), `RZRESULT_SINGLE_INSTANCE_APP` 1152, `RZRESULT_DEVICE_NOT_CONNECTED` 1167, `RZRESULT_NOT_FOUND` 1168, `RZRESULT_REQUEST_ABORTED` 1235, `RZRESULT_ALREADY_INITIALIZED` 1247, `RZRESULT_RESOURCE_DISABLED` 4309 ("Resource not available or disabled"), `RZRESULT_DEVICE_NOT_AVAILABLE` 4319, `RZRESULT_NOT_VALID_STATE` 5023, `RZRESULT_FAILED` 2147500037 (0x80004005). "If the error is not defined here, refer to WinError.h".

Open points:

- The keyboard page describes `CHROMA_CUSTOM2` `color` as "8 by 24" but its example has 6 rows of 24. The header says 8x24.
- The mousepad page says 20 elements, while the "group of effects" example on the same page has 15. The header has both 15 (v1) and 20 (v2).
- HTTP status codes and error bodies for malformed requests: NOT FOUND.

### 2e. Threading and session constraints

- Timeout 15 s; heartbeat every 1 s recommended.
- Local machine only (`localhost`). Interactive session and elevation requirements: NOT FOUND.
- Rate limit: NOT FOUND in the REST documentation. (The separate C++ animation API documentation says its `SetEventName` "is rate limited to 30 FPS"; that is not a statement about REST.)
- Several sessions can exist (each init returns its own `uri`); how layers from several sessions combine: NOT FOUND.

### 2f. Client dies without releasing

"The Chroma SDK RESTful server has a default time out of 15 secs for each connections. The client must maintain the connection ... if not the server will close the connection." What the devices show afterwards: NOT FOUND (expected: Razer's own lighting returns).

### 2g. Device classes to Lightsmith kinds

| REST class | Lightsmith kind |
| --- | --- |
| `keyboard` | keyboard |
| `mouse` | mouse |
| `mousepad` | mousepad |
| `headset` | headset |
| `keypad` | other |
| `chromalink` | other (one virtual 5-LED device; it stands for every "Chroma Link" product at once: cases, monitors, docks, third-party gear) |

`DEVICE_INFO_TYPE::DeviceType` of the C++ header also has `DEVICE_SYSTEM` = 6 and `DEVICE_SPEAKERS` = 7 (with `DEVICE_KEYBOARD` = 1, `DEVICE_MOUSE` = 2, `DEVICE_HEADSET` = 3, `DEVICE_MOUSEPAD` = 4, `DEVICE_KEYPAD` = 5), but REST has no `speakers` or `system` class. No class maps to microphone, motherboard, dram, gpu, cooler, fan_hub, led_strip, light or speaker.

### 2h. Stable device key

None from the SDK. Use the class name per bridge, for example `razer-chroma/keyboard`. One Lightsmith device per class, present whenever the session is up, whether or not hardware of that class is connected.

### 2i. Razer microphones (Seiren V3 Mini and similar)

NOT FOUND. The REST documentation names six classes only (keyboard, mouse, headset, mousepad, keypad, chromalink) and neither it nor the header listings contain the words "Seiren" or "microphone". The Chroma Link guide describes Chroma Link as "5 virtual LEDs which will then be mapped to our growing 3rd Party Chroma ecosystem of products" (examples given: "PC Cases, Home Lighting, Monitors and Chair/Desks") and does not say which first-party devices follow it. Whether a Seiren follows `/chromalink` has to be tested with the device; nothing in the documentation promises it.

---

## 3. SteelSeries GameSense

### 3a. Sources and licence

| Source | URL | Used for |
| --- | --- | --- |
| `doc/api/sending-game-events.md` | https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md | Discovery, events, heartbeat, metadata, registration |
| `doc/api/writing-handlers-in-json.md` | same repository | Binding, removing, error list |
| `doc/api/json-handlers-color.md` | same repository | Colour handlers, `context-color` |
| `doc/api/json-handlers-full-keyboard-lighting.md` | same repository | Per-key bitmap |
| `doc/api/standard-zones.md` | same repository | Device types and zones |
| `README.md` | same repository | Policy ("You actually don't need to submit anything to us") |

Licence: the repository has no licence file (GitHub API reports none), so no licence is granted for the documentation text beyond reading it. A client loads no SteelSeries code. The README states: "Feel free to release your own app, and anyone who has your game/app installed should see it appear as a GameSense App inside of SteelSeries Engine."

### 3b. Finding it at run time

- File: `%PROGRAMDATA%/SteelSeries/SteelSeries Engine 3/coreProps.json`, created "when it starts".
- Documented shape (only this key is documented): `{ "address": "127.0.0.1:51248" }`, a `"host:port"` string. The port changes; read the file every time a connection is made.
- "If this file is not present, then SteelSeries Engine 3 is not running and you should not attempt to send events." A start-up client "may need to poll the location of this file".
- Base URL: `http://<address>`. All calls are `POST` with `Content-Type: application/json`.
- A different path for SteelSeries GG, registry keys, signer: NOT FOUND in these documents.

### 3c. Call sequence

1. Read `coreProps.json`. Missing file: Engine not running (or not installed; the documentation does not separate these). File present but connection refused: stale file, Engine stopped.
2. "SDK disabled in the app's settings": NOT FOUND (no documented signal).
3. `POST /game_metadata` to name the app and set the timeout.
4. Enumerate devices: not possible. There is no endpoint that lists devices. A client binds handlers to *device types* (3d) and Engine applies them to whatever matches.
5. Bind handlers once: `POST /bind_game_event` for each event (one event per zone, or one bitmap event).
6. Send colours: `POST /game_event` (or `/multiple_game_events`).
7. Keep alive: any event, or `POST /game_heartbeat`, at least once per timeout period.
8. Release: stop sending; Engine deactivates after the timeout. `POST /remove_game` deletes the registration. The metadata table mentions a `stop_game` call ("SSE will return to default behavior when the `stop_game` call is made"), but its payload is NOT FOUND in these documents.

### 3d. Requests

Names: "The values for `game` and `event` are limited to uppercase A-Z, 0-9, hyphen, and underscore characters."

`POST /game_metadata` (all keys except `game` optional; first example verbatim, `deinitialize_timer_length_ms` added from the documented table: integer 1000-60000):

```json
{
  "game": "TEST_GAME",
  "game_display_name": "My testing game",
  "developer": "My Game Studios",
  "deinitialize_timer_length_ms": 60000
}
```

`POST /register_game_event` (verbatim; registers without default behaviour; only `game` and `event` are required; defaults `min_value` 0, `max_value` 100, `icon_id` 0, `value_optional` false):

```json
{
  "game": "ADVENTURE",
  "event": "HEALTH",
  "min_value": 0,
  "max_value": 100,
  "icon_id": 1,
  "value_optional": false
}
```

`POST /bind_game_event`: same keys plus `handlers` (array; one handler per device type). "It is not necessary to both bind and register an event." Colour handler schema:

```
`device-type`: <device type>                            mandatory
`zone`: <fixed zone value>                              mandatory for either the `zone` or `custom-zone-keys` to be specified
`custom-zone-keys`: <dynamic-zone-definition>           mandatory for either the `zone` or `custom-zone-keys` to be specified
`mode`: `count` | `percent` | `color` | `context-color` mandatory
`color`: <static-color-definition> | <gradient-color-definition> | <range-color-definition> mandatory except for `context-color` mode
`rate`: <rate-definition>                               optional
`context-frame-key`: <string>                           mandatory for `context-color` mode, unused otherwise
```

Static colour definition: `{"red": 0-255, "green": 0-255, "blue": 0-255}`.

Per-zone static colour, fixed at bind time (composed from the documented schema). With a static colour "The keys in this zone will always be this color for any non-zero event value, or black for a zero value", so the colour itself cannot change without binding again:

```json
{
  "game": "LIGHTSMITH",
  "event": "ZONE_ONE",
  "value_optional": true,
  "handlers": [
    {
      "device-type": "rgb-2-zone",
      "zone": "one",
      "mode": "color",
      "color": { "red": 255, "green": 0, "blue": 255 }
    }
  ]
}
```

Per-zone colour chosen at run time: mode `context-color` ("Introduced in SteelSeries Engine 3.18.0"). Handler (verbatim from the documentation):

```json
{
  "mode": "context-color",
  "device-type": "rgb-3-zone",
  "zone": "one",
  "context-frame-key": "zone-one-color"
}
```

and the matching `POST /game_event` (verbatim):

```json
{
  "game": "WHATEVER-YOUR-GAME-IS",
  "event": "YOUR-EVENT",
  "data": {
    "frame": {
      "zone-one-color": {
        "red": 0,
        "green": 255,
        "blue": 0
      }
    }
  }
}
```

Plain `POST /game_event` (verbatim). `game`, `event` and `data` are mandatory; `data` may be an object or a stringified object; `value` should be an integer:

```json
{
  "game": "MY_GAME",
  "event": "HEALTH",
  "data": {
      "value": 75
  }
}
```

Per-key bitmap. Handler: `{"device-type": "rgb-per-key-zones", "mode": "bitmap"}` ("currently only supported for the rgb-per-key-zones device type"; `partial-bitmap` with `"excluded-events": [...]` leaves the keys of other events alone). The event carries `data.frame.bitmap`: "a 132-length array of colors, each of which should be a 3-length array specifying R, G, and B values. This array is interpreted as a 22x6 grid that is automatically mapped to the nearest appropriate keys on the user's keyboard. The first color specified corresponds to the top left of the keyboard, the 23rd color corresponds to the left side of the second row". Bind with `"value_optional": true` so that `value` can be omitted. Event (documentation's form; the array must hold 132 entries):

```
{
  "game": "MY_GAME",
  "event": "BITMAP_EVENT",
  "data": {
    "frame": {
      "bitmap": [
        [255,0,0],   // Color for top left
        [255,255,0], // Color for second part of top row
        ...          // 130 more colors
      ]
    }
  }
}
```

Custom zones on per-key keyboards: `"custom-zone-keys": [26,4,22,7]` (HID usage codes; this example is W, A, S, D) instead of `zone`.

`POST /game_heartbeat` (verbatim): `{ "game": "MY_GAME" }`. "This endpoint does not affect any state on the user devices, but resets the GameSense deactivation timer."

`POST /multiple_game_events` (Engine 3.15.4 and later; probe with `/supports_multiple_game_events`, 200 = available, 404 = not):

```json
{
  "game": "MY_GAME",
  "events": [
    { "event": "HEALTH", "data": { "value": 75 } },
    { "event": "SOME_OTHER_EVENT", "data": { "value": 36, "frame": { "<arbitrary key>": "value" } } }
  ]
}
```

`POST /remove_game_event`: `{ "game": "MY_GAME", "event": "MY_EVENT" }`. `POST /remove_game`: `{ "game": "MY_GAME" }` (both Engine 3.5.0 and later).

Responses: "All successful requests to the JSON API will return an HTTP status code of 200." Success body: NOT FOUND. Parameter problems return 400 with one of these messages (the numbers are the documentation's list numbers; the JSON shape of the error body is NOT FOUND): 0 "Game or event string not specified" (also for malformed JSON), 1 "Game string not specified", 2 "Game or event string contains disallowed characters...", 3 "Game string contains disallowed characters...", 4 "GameEvent data member is empty", 5 "Events for too many games have been registered recently, please try again later", 6 "One or more handlers must be specified for binding", 7 "That event for that game is reserved", 8 "That game is reserved", 9 "That event is not registered", 10 "That game is not registered". 500 = internal Engine error.

Device types (`device-type`): `keyboard`, `mouse`, `headset`, `indicator`, `rgb-zoned-device` (any device with a fixed zone count), `rgb-1-zone`, `rgb-2-zone`, `rgb-3-zone`, `rgb-5-zone`, `rgb-8-zone`, `rgb-12-zone`, `rgb-17-zone`, `rgb-24-zone`, `rgb-103-zone`, `rgb-per-key-zones`, `tactile`, `screened`, `screened-WIDTHxHEIGHT` (`screened-128x36`, `-128x40`, `-128x48`, `-128x52`). Examples the documentation gives: `rgb-2-zone` covers Rival mice, Arctis 5, Arctis Pro and QcK Prism Cloth mousepads; `rgb-12-zone` the QcK Prism mousepad; `rgb-17-zone` the MSI Z270 Gaming Pro Carbon motherboard; `rgb-24-zone` "MSI Mystic Light"; `rgb-103-zone` MSI MPG27C/MPG27CQ monitors.

Zones:

- `keyboard`: `function-keys`, `main-keyboard`, `keypad`, `number-keys`, `macro-keys`.
- `mouse`: `wheel`, `logo`, `base`.
- `headset`: `earcups`.
- `indicator`: `one`.
- `rgb-N-zone` and `rgb-zoned-device`: number words `one`, `two`, ... `twelve`, ... `twenty-four`, ... `one-hundred-three`, hyphenated as in `twenty-one` and `one-hundred-one`, up to the zone count of the type.
- `rgb-per-key-zones`, single keys: `logo`, `a`..`z`, `keyboard-1`..`keyboard-0`, `return`, `escape`, `backspace`, `tab`, `spacebar`, `caps`, `dash`, `equal`, `l-bracket`, `r-bracket`, `backslash`, `pound`, `semicolon`, `quote`, `backquote`, `comma`, `period`, `slash`, `f1`..`f12`, `printscreen`, `scrolllock`, `pause`, `insert`, `home`, `pageup`, `delete`, `end`, `pagedown`, `rightarrow`, `leftarrow`, `downarrow`, `uparrow`, `keypad-num-lock`, `keypad-divide`, `keypad-times`, `keypad-minus`, `keypad-plus`, `keypad-enter`, `keypad-period`, `keypad-1`..`keypad-0`, `l-ctrl`, `l-shift`, `l-alt`, `l-win`, `r-ctrl`, `r-shift`, `r-alt`, `r-win`, `ss-key`, `win-menu`, `m0`..`m5`.
- `rgb-per-key-zones`, groups: `function-keys`, `number-keys`, `q-row`, `a-row`, `z-row`, `macro-keys`, `all-macro-keys`, `main-keyboard`, `nav-cluster`, `arrows`, `keypad`, `keypad-nums`, `all`.

### 3e. Threading and session constraints

- Timeout rule: "It is deactivated when no events have been received within its timeout period, which defaults to 15 seconds." `deinitialize_timer_length_ms` sets it between 1000 and 60000 ms.
- Rate limit: no number is documented. `/multiple_game_events` exists because "Games and apps with high event update rates ... can run into update frequency issues". Error 5 is an anti-spam limit on registering many games.
- Interactive session, elevation: NOT FOUND. The server listens on a loopback address.
- An event is processed only when `value` changes unless `value_optional` is true.
- The user can rebind or disable each event in the Engine UI; the client cannot see this.

### 3f. Client dies without releasing

Engine deactivates the app after the timeout (15 s by default, 1 to 60 s if set) and "will return to default behavior". The registration (game, events, handlers) stays until `remove_game`.

### 3g. Device types to Lightsmith kinds

| GameSense type | Lightsmith kind |
| --- | --- |
| `keyboard`, `rgb-per-key-zones` | keyboard |
| `mouse` | mouse |
| `headset` | headset |
| `indicator` | other |
| `rgb-N-zone`, `rgb-zoned-device` | other, unless N is used as a hint; the type names a zone count, not a kind (the same `rgb-2-zone` covers mice, headsets and mousepads) |
| `screened*`, `tactile` | not lighting |

No type identifies mousepad, microphone, motherboard, dram, gpu, cooler, fan_hub, led_strip, light or speaker as such.

### 3h. Stable device key

None from the SDK. Use the device-type string, for example `gamesense/rgb-per-key-zones`, `gamesense/rgb-2-zone`.

---

## 4. Logitech LED SDK

### 4a. Sources and licence

| Source | Location | Used for |
| --- | --- | --- |
| `LogitechLEDLib.h` ("Logitech Gaming LED SDK", "Copyright (C) 2011-2014 Logitech. All rights reserved."), from `LED_SDK_9.00.zip` | `D:\LightsmithRE\sdk\logitech\sdk\LED\Include\` ; download https://www.logitechg.com/sdk/LED_SDK_9.00.zip linked from https://www.logitechg.com/en-us/innovation/developer-lab.html | Declarations |
| `LogitechGamingLEDSDK.pdf` ("Overview and Reference", (c) 2017 Logitech) | `...\LED\Doc\` | Behaviour, zones, bitmap map, EULA |
| `LogitechGSDK.cs` | `...\LED\Include\` | Calling convention (`CallingConvention.Cdecl`), DLL name |
| Samples `G910_SAMPLE`, `Logi_SetTargetZone_Sample_CPP` | `...\LED\Samples\` | Bitmap byte order, zone use |
| `LogitechLedEnginesWrapper.dll` (x64) and `LogitechLEDLib.lib` (x64): export table, strings | `...\LED\Lib\` | Exports, registry path, signer |

Licence ("End-User License Agreement for Logitech Gaming LED SDK", in the PDF): Logitech grants "a limited, non-exclusive, royalty-free, non-transferable, non-sublicensable, world-wide, revocable license to: (i) install and use an unlimited number of copies of the SDK on Your computers solely for incorporation of the SDK into Your program or software ('Developer Software') and (ii) to distribute the SDK to an end user solely as part of the Developer Software." Restrictions include: no "incomplete copies of the SDK", no stand-alone distribution or download offer, no modification, and no "reverse engineer, decompile or disassemble". The engine DLL that does the work is installed with Logitech's own software and loaded from there.

### 4b. Finding it at run time

- The developer page says: "G HUB Gaming Software is needed to work with the SDKs." The PDF (2017) says "Logitech Gaming Software 8.55+ is required" and "The lib file loads the dll LogitechLed.dll that ships with Logitech Gaming Software 8.55+".
- Both `LogitechLEDLib.lib` and `LogitechLedEnginesWrapper.dll` contain the string `SOFTWARE\Classes\CLSID\{A6519E67-7632-4375-AFDF-CAA889744403}\ServerBinary` (the lib holds it in a variable named `clsidPath` inside `_LogiLedInit`). This is where the SDK shim looks up the installed engine DLL. Which hive (`HKLM` or `HKCU`), whether `ServerBinary` is a subkey or a value name, and the value type: NOT FOUND (not visible in strings). Check `HKLM\SOFTWARE\Classes\CLSID\{A6519E67-7632-4375-AFDF-CAA889744403}` on a machine with G HUB.
- The lib calls the engine by plain names: it contains the strings `LogiLedInit`, `LogiLedSetLighting`, `LogiLedShutdown` and so on next to its `GetProcAddress`-style function pointers, so the engine DLL exports the same undecorated names as the wrapper.
- Two ways for a Rust client: (1) read the registry path and load the engine DLL directly; (2) ship and load `LogitechLedEnginesWrapper.dll` (x64, 31 undecorated exports, imports `ADVAPI32.dll`, `VERSION.dll`, `MSVCR120.dll`, i.e. needs the Visual C++ 2013 runtime), which does the lookup itself. The EULA allows (2) "solely as part of the Developer Software".
- Signer of the wrapper: certificate subject string "Logitech Inc", issuer "DigiCert EV Code Signing CA (SHA2)". Signer and file name of the engine DLL under G HUB: NOT FOUND.
- Install folders: NOT FOUND.

### 4c. Call sequence

1. `LogiLedInitWithName("Lightsmith")` (or `LogiLedInit()`). Returns false when "the connection with Logitech Gaming Software is broken, make sure that it is running". It "saves the current lighting for all connected and supported devices" and "will also stop any effect currently going on". The name "is set only once, the first time this function or LogiLedInit() is called".
2. Telling states apart: registry key missing or DLL load failure = not installed; DLL loads but init returns false = installed, not running (or integration refused). `LogiLedGetSdkVersion` returns false when "there is no SDK installed on the user system". "SDK disabled in the app's settings": NOT FOUND as a separate signal (expect init to fail or calls to return false).
3. Wait: "Do not call this function immediately after LogiLedInit(). Instead leave a little bit of time after LogiLedInit()." The length of the wait is NOT FOUND.
4. Enumerate devices: not possible. No function lists devices, models or LED counts. Addressing is by capability mask (`LogiLedSetTargetDevice`) and, for zones, by `LogiLed::DeviceType`.
5. Take control: implicit with init ("The SDK allows only one client to control backlighting at any given time. In case two applications try to initialize the SDK, the latest one will take over control.").
6. Set colours:
   - Everything: `LogiLedSetLighting(r, g, b)` in percent 0..100.
   - Per-key keyboards: `LogiLedSetLightingFromBitmap(bitmap)` (21 x 6 x 4 bytes) or `LogiLedSetLightingForKeyWithKeyName` / `...WithScanCode` / `...WithHidCode`.
   - Zoned devices: `LogiLedSetLightingForTargetZone(deviceType, zone, r, g, b)`; "setting a zone will affect all connected devices of specified type" and it "excludes keyboards with single key RGB support".
7. Flush: none; every call applies.
8. Release: `LogiLedShutdown()` ("restores the last saved lighting and frees memory used by the SDK").

### 4d. Declarations (LogitechLEDLib.h, LED SDK 9.00)

The header declares C++ functions without `extern "C"` (the static lib uses decorated names such as `?LogiLedInit@@YA_NXZ`). The DLLs export undecorated names. Calling convention: `__cdecl` (`LogitechGSDK.cs` uses `CallingConvention.Cdecl`). Return type `bool` is 1 byte; `LogiLed::KeyName` and `LogiLed::DeviceType` are 4-byte enums. There are no structs.

```c
#define LOGI_LED_BITMAP_WIDTH 21
#define LOGI_LED_BITMAP_HEIGHT 6
#define LOGI_LED_BITMAP_BYTES_PER_KEY 4
#define LOGI_LED_BITMAP_SIZE (LOGI_LED_BITMAP_WIDTH*LOGI_LED_BITMAP_HEIGHT*LOGI_LED_BITMAP_BYTES_PER_KEY)   /* 504 */
#define LOGI_LED_DURATION_INFINITE 0
#define LOGI_DEVICETYPE_MONOCHROME_ORD  0
#define LOGI_DEVICETYPE_RGB_ORD         1
#define LOGI_DEVICETYPE_PERKEY_RGB_ORD  2
#define LOGI_DEVICETYPE_MONOCHROME  (1 << LOGI_DEVICETYPE_MONOCHROME_ORD)   /* 1 */
#define LOGI_DEVICETYPE_RGB         (1 << LOGI_DEVICETYPE_RGB_ORD)          /* 2 */
#define LOGI_DEVICETYPE_PERKEY_RGB  (1 << LOGI_DEVICETYPE_PERKEY_RGB_ORD)   /* 4 */
#define LOGI_DEVICETYPE_ALL (LOGI_DEVICETYPE_MONOCHROME | LOGI_DEVICETYPE_RGB | LOGI_DEVICETYPE_PERKEY_RGB) /* 7 */

namespace LogiLed {
    typedef enum { Keyboard = 0x0, Mouse = 0x3, Mousemat = 0x4, Headset = 0x8, Speaker = 0xe } DeviceType;
}

bool LogiLedInit();
bool LogiLedInitWithName(const char name[]);
bool LogiLedGetSdkVersion(int *majorNum, int *minorNum, int *buildNum);
bool LogiLedGetConfigOptionNumber(const wchar_t *configPath, double *defaultValue);
bool LogiLedGetConfigOptionBool(const wchar_t *configPath, bool *defaultValue);
bool LogiLedGetConfigOptionColor(const wchar_t *configPath, int *defaultRed, int *defaultGreen, int *defaultBlue);
bool LogiLedGetConfigOptionRect(const wchar_t *configPath, int *defaultX, int *defaultY, int *defaultWidth, int *defaultHeight);
bool LogiLedGetConfigOptionString(const wchar_t *configPath, wchar_t *defaultValue, int bufferSize);
bool LogiLedGetConfigOptionKeyInput(const wchar_t *configPath, wchar_t *defaultValue, int bufferSize);
bool LogiLedGetConfigOptionSelect(const wchar_t *configPath, wchar_t *defaultValue, int *valueSize, const wchar_t *values, int bufferSize);
bool LogiLedGetConfigOptionRange(const wchar_t *configPath, int *defaultValue, int min, int max);
bool LogiLedSetConfigOptionLabel(const wchar_t *configPath, wchar_t *label);

bool LogiLedSetTargetDevice(int targetDevice);
bool LogiLedSaveCurrentLighting();
bool LogiLedSetLighting(int redPercentage, int greenPercentage, int bluePercentage);
bool LogiLedRestoreLighting();
bool LogiLedFlashLighting(int redPercentage, int greenPercentage, int bluePercentage, int milliSecondsDuration, int milliSecondsInterval);
bool LogiLedPulseLighting(int redPercentage, int greenPercentage, int bluePercentage, int milliSecondsDuration, int milliSecondsInterval);
bool LogiLedStopEffects();

bool LogiLedSetLightingFromBitmap(unsigned char bitmap[]);
bool LogiLedSetLightingForKeyWithScanCode(int keyCode, int redPercentage, int greenPercentage, int bluePercentage);
bool LogiLedSetLightingForKeyWithHidCode(int keyCode, int redPercentage, int greenPercentage, int bluePercentage);
bool LogiLedSetLightingForKeyWithQuartzCode(int keyCode, int redPercentage, int greenPercentage, int bluePercentage);
bool LogiLedSetLightingForKeyWithKeyName(LogiLed::KeyName keyName, int redPercentage, int greenPercentage, int bluePercentage);
bool LogiLedSaveLightingForKey(LogiLed::KeyName keyName);
bool LogiLedRestoreLightingForKey(LogiLed::KeyName keyName);
bool LogiLedExcludeKeysFromBitmap(LogiLed::KeyName *keyList, int listCount);

bool LogiLedFlashSingleKey(LogiLed::KeyName keyName, int redPercentage, int greenPercentage, int bluePercentage, int msDuration, int msInterval);
bool LogiLedPulseSingleKey(LogiLed::KeyName keyName, int startRedPercentage, int startGreenPercentage, int startBluePercentage, int finishRedPercentage, int finishGreenPercentage, int finishBluePercentage, int msDuration, bool isInfinite);
bool LogiLedStopEffectsOnKey(LogiLed::KeyName keyName);

bool LogiLedSetLightingForTargetZone(LogiLed::DeviceType deviceType, int zone, int redPercentage, int greenPercentage, int bluePercentage);

void LogiLedShutdown();
```

The wrapper DLL exports all of the above except `LogiLedGetConfigOptionString` (31 exports).

`LogiLed::KeyName` (all values): `ESC`=0x01, `F1`=0x3b, `F2`=0x3c, `F3`=0x3d, `F4`=0x3e, `F5`=0x3f, `F6`=0x40, `F7`=0x41, `F8`=0x42, `F9`=0x43, `F10`=0x44, `F11`=0x57, `F12`=0x58, `PRINT_SCREEN`=0x137, `SCROLL_LOCK`=0x46, `PAUSE_BREAK`=0x145, `TILDE`=0x29, `ONE`=0x02, `TWO`=0x03, `THREE`=0x04, `FOUR`=0x05, `FIVE`=0x06, `SIX`=0x07, `SEVEN`=0x08, `EIGHT`=0x09, `NINE`=0x0A, `ZERO`=0x0B, `MINUS`=0x0C, `EQUALS`=0x0D, `BACKSPACE`=0x0E, `INSERT`=0x152, `HOME`=0x147, `PAGE_UP`=0x149, `NUM_LOCK`=0x45, `NUM_SLASH`=0x135, `NUM_ASTERISK`=0x37, `NUM_MINUS`=0x4A, `TAB`=0x0F, `Q`=0x10, `W`=0x11, `E`=0x12, `R`=0x13, `T`=0x14, `Y`=0x15, `U`=0x16, `I`=0x17, `O`=0x18, `P`=0x19, `OPEN_BRACKET`=0x1A, `CLOSE_BRACKET`=0x1B, `BACKSLASH`=0x2B, `KEYBOARD_DELETE`=0x153, `END`=0x14F, `PAGE_DOWN`=0x151, `NUM_SEVEN`=0x47, `NUM_EIGHT`=0x48, `NUM_NINE`=0x49, `NUM_PLUS`=0x4E, `CAPS_LOCK`=0x3A, `A`=0x1E, `S`=0x1F, `D`=0x20, `F`=0x21, `G`=0x22, `H`=0x23, `J`=0x24, `K`=0x25, `L`=0x26, `SEMICOLON`=0x27, `APOSTROPHE`=0x28, `ENTER`=0x1C, `NUM_FOUR`=0x4B, `NUM_FIVE`=0x4C, `NUM_SIX`=0x4D, `LEFT_SHIFT`=0x2A, `Z`=0x2C, `X`=0x2D, `C`=0x2E, `V`=0x2F, `B`=0x30, `N`=0x31, `M`=0x32, `COMMA`=0x33, `PERIOD`=0x34, `FORWARD_SLASH`=0x35, `RIGHT_SHIFT`=0x36, `ARROW_UP`=0x148, `NUM_ONE`=0x4F, `NUM_TWO`=0x50, `NUM_THREE`=0x51, `NUM_ENTER`=0x11C, `LEFT_CONTROL`=0x1D, `LEFT_WINDOWS`=0x15B, `LEFT_ALT`=0x38, `SPACE`=0x39, `RIGHT_ALT`=0x138, `RIGHT_WINDOWS`=0x15C, `APPLICATION_SELECT`=0x15D, `RIGHT_CONTROL`=0x11D, `ARROW_LEFT`=0x14B, `ARROW_DOWN`=0x150, `ARROW_RIGHT`=0x14D, `NUM_ZERO`=0x52, `NUM_PERIOD`=0x53, `G_1`=0xFFF1, `G_2`=0xFFF2, `G_3`=0xFFF3, `G_4`=0xFFF4, `G_5`=0xFFF5, `G_6`=0xFFF6, `G_7`=0xFFF7, `G_8`=0xFFF8, `G_9`=0xFFF9, `G_LOGO`=0xFFFF1, `G_BADGE`=0xFFFF2.

Bitmap: 504 bytes, 6 rows of 21 keys, 4 bytes per key, row-major from the top left. Key at row r, column c starts at byte `(r*21 + c) * 4`. From the documentation's US-layout table: ESC 0, F1 4, ... F12 48, PRINT_SCREEN 52, SCROLL_LOCK 56, PAUSE_BREAK 60; TILDE 84, ONE 88, ... BACKSPACE 136, INSERT 140, HOME 144, PAGE_UP 148, NUM_LOCK 152, NUM_SLASH 156, NUM_ASTERISK 160, NUM_MINUS 164; TAB 168 ... BACKSLASH 220, KEYBOARD_DELETE 224, END 228, PAGE_DOWN 232, NUM_SEVEN 236, NUM_EIGHT 240, NUM_NINE 244, NUM_PLUS 248; CAPS_LOCK 252, A 256 ... APOSTROPHE 296, ENTER 304, NUM_FOUR 320, NUM_FIVE 324, NUM_SIX 328; LEFT_SHIFT 336, Z 344 ... FORWARD_SLASH 380, RIGHT_SHIFT 388, ARROW_UP 396, NUM_ONE 404, NUM_TWO 408, NUM_THREE 412, NUM_ENTER 416; LEFT_CONTROL 420, LEFT_WINDOWS 424, LEFT_ALT 428, SPACE 440, RIGHT_ALT 464, RIGHT_WINDOWS 468, APPLICATION_SELECT 472, RIGHT_CONTROL 476, ARROW_LEFT 480, ARROW_DOWN 484, ARROW_RIGHT 488, NUM_ZERO 492, NUM_PERIOD 496. Alpha 0 means "leave this key alone" ("set the alpha channel for the keys to ignore to 0"). A shorter array lights part of the keyboard and blacks out the rest.

Byte order inside a key: the PDF text says "four consecutive bytes (RGBA)", but Logitech's own `G910_SAMPLE` fills `bitmap[i]` as blue, `bitmap[i+1]` as green, `bitmap[i+2]` as red, `bitmap[i+3]` as alpha, and passes GDI+ `PixelFormat32bppARGB` memory straight in. Use B, G, R, A; confirm on hardware.

Zone ids from the documentation (per model, not queryable):

- G213 keyboard: ids 0..5 with the names Entire Keyboard, Left Side, Center Side, Right Side, Arrow keys side, Numpad keys side. The PDF table does not extract cleanly, so which id carries which name is NOT FOUND from the text (the listed order suggests 0 = entire keyboard, 1..5 left to right; confirm on hardware).
- G560 speaker: ids 0..3 with the names Front left zone, Front right zone, Rear left zone, Rear right zone; the id-to-name pairing is likewise NOT FOUND from the extracted table.
- G633 / G933 headset: 0 = logo (both sides), 1 = back side stripe (both sides).
- G900 / G903 mouse: 0 = DPI indicator, 1 = logo.
- G303 mouse: 0 = side lighting, 1 = logo.
- G403 / G703 mouse: 0 = scroll wheel, 1 = logo.
- PRO Gaming Mouse: 0 = logo and side lighting.
- POWERPLAY: 0 = logo.

### 4e. Threading and session constraints

- One client at a time; the last to initialise wins, with no notification to the loser except calls returning false ("if the connection with Logitech Gaming Software was lost").
- Colours are percentages 0..100 (101 levels per channel), except in the bitmap (0..255).
- Thread affinity, rate limit, interactive session, elevation: NOT FOUND. The vendor application is a per-user program, so the client should run in the same user session.
- G600 works "only if set to Host mode"; monochrome devices use the highest of the three values.

### 4f. Client dies without releasing

NOT FOUND. `LogiLedShutdown` is the documented way to restore lighting.

### 4g. Device types to Lightsmith kinds

| `LogiLed::DeviceType` | Lightsmith kind |
| --- | --- |
| `Keyboard` (0x0) | keyboard |
| `Mouse` (0x3) | mouse |
| `Mousemat` (0x4) | mousepad |
| `Headset` (0x8) | headset |
| `Speaker` (0xe) | speaker |

The `LOGI_DEVICETYPE_*` masks (monochrome, RGB, per-key RGB) are capability classes, not kinds. Nothing maps to microphone, motherboard, dram, gpu, cooler, fan_hub, led_strip, light or other.

### 4h. Stable device key

None from the SDK. Use synthetic keys: `logitech-led/perkey-keyboard`, and `logitech-led/<DeviceType>` per zoned type. The number of zones per type cannot be queried; it has to come from the table above or from user configuration.

---

## 5. ASUS Aura SDK (COM)

### 5a. Sources and licence

| Source | URL / location | Used for |
| --- | --- | --- |
| "ASUS Aura SDK v3.1 Developer's Guide" (doxygen, generated 2021-12-21) | https://www.asus.com/microsite/aurareadydevportal/index.html ; pages `installation.html`, `tips.html`, `tutorial_cpp.html`, `tutorial_python.html`, `namespace_aura_service_lib.html`, `class_aura_service_lib_1_1_aura_sdk.html`, `interface_aura_service_lib_1_1_i_aura_*.html`, `appendix_a.html` | Everything about the COM API |
| ASUS Aura SDK page, FAQ PDF | https://www.asus.com/campaign/aura/us/SDK.php ; `D:\LightsmithRE\sdk\asus\ASUS_Aura_SDK_FAQ.pdf` | Scope |
| `AuraSDK.zip` from https://www.asus.com/campaign/aura/us/download/AuraSDK.zip | `D:\LightsmithRE\sdk\asus\AuraSDK.zip` (docs, header and installer extracted unexecuted to `AuraSDK_zip\`) | Contains `AuraSDK/3.02.10/AuraServiceSetup.exe` (the "Lighting Service" installer, FileVersion 3.02.10, CompanyName "ASUSTeK Computer Inc.", signed; issuer string "DigiCert SHA2 Assured ID Code Signing CA") and the older, unrelated v2 C API (`sdk/AURALightingSDK.h`, `AURA_SDK.dll`, "AURA SDK Guide_2.0.0.pdf") |

Licence: no licence text accompanies the developer guide or the zip (NOT FOUND). The page footer says "(c) ASUSTeK Computer Inc. All rights reserved." A client ships no ASUS file: it activates a COM class that ASUS software registered on the machine.

The v2 C API in the same zip (`EnumerateMbController`, `SetMbColor`, `CreateClaymoreKeyboard` ... with `WINAPI`) is obsolete and is not described here; the guide says of pre-3.02.04 versions "Obsolete and not supported anymore".

### 5b. Finding it at run time

- COM class `AuraSdk`: CLSID `{05921124-5057-483E-A037-E9497B523590}`, ProgID `aura.sdk.1`, default interface `IAuraSdk`.
- Type library `AuraServiceLib`: LIBID `{F1AA5209-5217-4B82-BA7E-A68198999AFA}`.
- Activation used by the guide: `CreateInstance(__uuidof(AuraSdk), nullptr, CLSCTX_INPROC_SERVER)`, so the class is an in-process server; its DLL path is whatever `HKCR\CLSID\{05921124-5057-483E-A037-E9497B523590}\InprocServer32` holds on the machine. DLL name, install folder and signer of that DLL: NOT FOUND in the guide.
- Installed by: "Start from 3.02.04, Aura SDK v3.1 is released as part of Lighting Service library. To install Aura SDK, just install Lighting Service library." plus one HAL package per device family ("you should install the SDK package and HAL packages for all devices which you want to be supported"). Whether Armoury Crate installs the same class: NOT FOUND in the guide (the download page offers the "ArmouryCrateInstallTool" and "Lighting_Control" packages).
- Not installed: `CLSIDFromProgID("aura.sdk.1")` fails or `CoCreateInstance` returns `REGDB_E_CLASSNOTREG`.

### 5c. Call sequence

1. `CoInitializeEx(nullptr, COINIT_MULTITHREADED)`: "it is required to call CoInitializeEx() (with parameter COINIT_MULTITHREADED) before using any AURA SDK 3.1 interfaces".
2. Create `AuraSdk` in-process; ask for `IAuraSdk2` (available "since version 1.02.01") and fall back to `IAuraSdk`.
3. `SwitchMode()`: "Aquire LED control. This method should be called once before all further AURA SDK operations." "This method always returns S_OK."
4. `Enumerate(0, &collection)`: 0 = all devices, or a type id (5d). "This method always returns S_OK even if no device found."
5. For each device (`Count`, `Item[i]`): `Type`, `Name`, `Width`, `Height`, `Lights`. `Lights` is a flat collection; "If the LED's form a matrix layout (such as keyboards), the 2D matrix are stored in row-major". LED count = `Lights.Count`; each light has a `Name`. Physical positions beyond row and column: NOT FOUND.
6. Keyboards: `QueryInterface` for `IAuraSyncKeyboard`; `Keys` gives each key's `Code`, `X` (column) and `Y` (row) in `Lights`; `Key[keyCode]` returns the light of one key.
7. Set colours: write `Color` (or `Red`, `Green`, `Blue`) on each light, then call the device's `Apply()` to flush ("Apply LED settings in IAuraSyncDevice::Lights to physical devices").
8. Release: `IAuraSdk2::ReleaseControl(0)` ("Explicitly release control of all Aura devices. The LED effects of all Aura devices will be set to default effect."), release all interface pointers, `CoUninitialize()`.

Telling states apart: class not registered = not installed. "Installed but service not running" and "disabled in settings": NOT FOUND; because `SwitchMode`, `Enumerate` and `Apply` are documented to always return `S_OK`, the only documented symptom is an empty device collection.

### 5d. Interfaces

All interfaces are dual (OLE Automation; the Python tutorial drives them through `IDispatch`). Methods use `HRESULT` and `stdcall` as COM requires. The guide lists members and IIDs but not the IDL, so vtable order and DISPIDs are NOT FOUND. Do not hand-write vtables from this table. Either call through `IDispatch` (`GetIDsOfNames` with the names below, then `Invoke`), or read the registered type library at run time (`LoadRegTypeLib` with the LIBID) and bind from its `ITypeInfo`.

| Interface | IID | Members as documented |
| --- | --- | --- |
| `IAuraSdk` | `{3CED2297-27BD-492C-9934-D1D153B0FAC1}` | `HRESULT Enumerate([in] ULONG devType, [out, retval] IAuraSyncDeviceCollection **value)`; `HRESULT SwitchMode()` |
| `IAuraSdk2` (inherits `IAuraSdk`) | `{EE69DBAE-33FF-4E45-B378-01797A59852D}` | `HRESULT ReleaseControl(DWORD reserve)` (reserve = 0) |
| `IAuraSyncDeviceCollection` (inherits `IDispatch`) | `{87FC56AB-99CA-4FD3-B561-2EEDD719DA57}` | `IUnknown _NewEnum [get]`; `LONG Count [get]`; `IAuraSyncDevice Item([in] LONG index) [get]` |
| `IAuraSyncDevice` | `{6A30D789-F5DA-4F26-BF09-6DFB9DEDF91E}` | `HRESULT Apply()`; `IAuraRgbLightCollection Lights [get]`; `ULONG Type [get]`; `BSTR Name [get]`; `ULONG Width [get]`; `ULONG Height [get]` |
| `IAuraSyncKeyboard` (inherits `IAuraSyncDevice`) | `{87B03DD6-59E6-44F5-8772-56A7494F9900}` | `IAuraRgbLight Key([in] USHORT keyCode) [get]`; `IAuraRgbKeyCollection Keys [get]` |
| `IAuraRgbLightCollection` (inherits `IDispatch`) | `{003065BC-B562-454E-ADCB-A9B70042D486}` | `IUnknown _NewEnum [get]`; `LONG Count [get]`; `IAuraRgbLight Item([in] LONG index) [get]` |
| `IAuraRgbLight` | `{9AF6260E-4311-417D-B3EF-B85A34CF3244}` | `UCHAR Red [get, set]`; `UCHAR Green [get, set]`; `UCHAR Blue [get, set]`; `BSTR Name [get]`; `ULONG Color [get, set]` |
| `IAuraRgbKeyCollection` (inherits `IDispatch`) | `{81C61F82-4DA0-4081-BDDE-108E1FCDDA7F}` | `IUnknown _NewEnum [get]`; `LONG Count [get]`; `IAuraRgbKey Item([in] LONG index) [get]` |
| `IAuraRgbKey` (inherits `IAuraRgbLight`) | `{95E6C828-6DE4-441E-873A-C44AE850F3A2}` | `USHORT Code [get]`; `LONG X [get]`; `LONG Y [get]` |

`Color` encoding (interface reference): "Bit 0~7: The Red color value (0~255); Bit 8~15: The Green color value; Bit 16~23: The Blue color value; Bit 24~31: Not used and reserved", i.e. `0x00BBGGRR`. The C++ tutorial agrees in its example (blue = `0x00FF0000`) while its prose calls the format "0x00GGBBRR", and the Python tutorial sets `0x0000FF00` and calls it blue. Trust the interface reference, or avoid the question by writing `Red`, `Green`, `Blue`.

Device type ids (`Enumerate` argument and `IAuraSyncDevice::Type`):

| Id | Meaning |
| --- | --- |
| 0x00000000 | All devices (enumeration only) |
| 0x00010000 | Motherboards |
| 0x00011000 | LED strips controlled via motherboards |
| 0x00012000 | All-In-One PC's |
| 0x00020000 | Graphic Cards (GPU) |
| 0x00030000 | Displays |
| 0x00040000 | Headsets |
| 0x00050000 | Microphones |
| 0x00060000 | External HDD |
| 0x00061000 | External BD drives |
| 0x00070000 | DRAM |
| 0x00080000 | External USB keyboards (full-zone type) |
| 0x00080001 | External USB keyboards (5-zone type) |
| 0x00081000 | Notebook Keyboard (full-zone type) |
| 0x00081001 | Notebook Keyboard (4-zone type) |
| 0x00090000 | Mice |
| 0x00091000 | Mousepads |
| 0x000B0000 | Chassis |
| 0x000C0000 | Projector |
| 0x000D1000 | Water Coolers |

Key codes (Appendix A, https://www.asus.com/microsite/aurareadydevportal/appendix_a.html): `ROG_KEY_*` values equal to PC scan codes (`ROG_KEY_ESCAPE` 0x0001, `ROG_KEY_1` 0x0002, `ROG_KEY_Q` 0x0010, `ROG_KEY_A` 0x001E ...). The full table is on that page.

### 5e. Threading and session constraints

- Multithreaded apartment required (above).
- "It is suggested to do Aura related controls around every 60ms. (Our own software controls Aura devices every 64ms, for your reference.)"
- "IAuraSyncDevice::Apply() is actually quite time-consuming since it's an I/O operation. It is suggested to put Apply() call to another thread".
- Elevation and interactive-session requirements: NOT FOUND.
- FAQ limits: only "ASUS ROG device that bear the Aura Sync logo"; "ASUS ROG Aura partners (GSkil, Corsair...) cannot support effects developed through Aura SDK". (The FAQ's statement that the software "can only be installed on Aura sync compatible ASUS or ROG motherboard" dates from the v2 era; whether it holds for v3.1: NOT FOUND.)

### 5f. Client dies without releasing

"since version 1.02.01, the LED control will be released implicitly if the application is shut down properly". What happens after a crash (no proper shutdown): NOT FOUND.

### 5g. Device types to Lightsmith kinds

| Aura type id | Lightsmith kind |
| --- | --- |
| 0x00010000 Motherboards | motherboard |
| 0x00011000 LED strips via motherboards | led_strip |
| 0x00012000 All-In-One PC's | other |
| 0x00020000 Graphic cards | gpu |
| 0x00030000 Displays | other |
| 0x00040000 Headsets | headset |
| 0x00050000 Microphones | microphone |
| 0x00060000 External HDD, 0x00061000 External BD drives | other |
| 0x00070000 DRAM | dram |
| 0x00080000, 0x00080001, 0x00081000, 0x00081001 keyboards | keyboard |
| 0x00090000 Mice | mouse |
| 0x00091000 Mousepads | mousepad |
| 0x000B0000 Chassis | other |
| 0x000C0000 Projector | other |
| 0x000D1000 Water Coolers | cooler |

No id for fan_hub, light or speaker.

### 5h. Stable device key

The SDK exposes no serial or id: only `Type`, `Name`, `Width`, `Height` and the lights. Use `Type` + `Name` + ordinal among devices with the same type and name. Whether enumeration order is stable across restarts: NOT FOUND.

---

## 6. MSI Mystic Light SDK

### 6a. Sources and licence

| Source | Location | Used for |
| --- | --- | --- |
| "Mystic Light Software Development Kit Reference Documentation", Version 1.0.0.08, Jan. 2022 | `D:\LightsmithRE\sdk\msi\sdk\Mystic_light_SDK_1.0.0.08\Mystic Light Software Development Kit_1.0.0.8.pdf` | Functions, status values |
| Same document, Version 1.0.0.04, Sept. 2019 | `D:\LightsmithRE\sdk\msi\Mystic_Light_Software_Development_Kit.pdf` ; online https://storage-asset.msi.com/file/pdf/Mystic_Light_Software_Development_Kit.pdf | Comparison |
| `MysticLight_Test(C++).cpp` ("Copyright (c) 2020 Micro-Star INT'L CO., LTD."), `MysticLight_Test(C#).cs` | `...\Mystic_light_SDK_1.0.0.08\Sample\` | Exact typedefs, calling convention, usage |
| `MysticLight_SDK_x64.dll` 1.0.0.8 (export table, version resource, strings) | `...\Mystic_light_SDK_1.0.0.08\` | Exports, registry keys, signer |
| SDK download page | https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download | Origin of `Mystic_light_SDK.zip` |

Licence: the archive contains no licence or EULA file (NOT FOUND). Every page of the PDF is marked "Micro-Star INT'L CO., LTD. Confidential" although MSI publishes it. The DLL's version resource says "Copyright (c) 2017 Micro-Star Int'l Co., Ltd. All rights reserved." Whether the DLL may be redistributed: NOT FOUND; ask the owner.

### 6b. Finding it at run time

- x64 DLL: `MysticLight_SDK_x64.dll` in the SDK zip (its internal export name is `MysticLight_SDK.dll`; the 32-bit file is `MysticLight_SDK.dll`). The samples load it by the name `MysticLight_SDK.dll` from the application folder. The DLL comes with the SDK zip, not with the MSI application; a copy installed by MSI Center / Dragon Center: NOT FOUND.
- Exports (25): the 23 `MLAPI_*` functions below plus two C++ operator symbols of `CMysticLight_SDK`.
- Signed: version resource CompanyName "Micro-Star Int'l Co., Ltd.", FileDescription "Mystic Light SDK", FileVersion 1.0.0.8; certificate issuer string "GlobalSign Extended Validation CodeSigning CA - SHA256 - G3". Embedded manifest requests `asInvoker`.
- Strings in the DLL that show how it finds the vendor application: registry paths `SOFTWARE\MSI\MysticLight2\SDK`, `SOFTWARE\WOW6432Node\MSI\MysticLight2\SDK`, `SOFTWARE\MSI\Mystic_Light_SDK`, `SOFTWARE\WOW6432Node\MSI\Mystic_Light_SDK`, and process names `LEDKeeper2.exe`, `LEDKeeper.exe`. Hive and value names: NOT FOUND. A bridge can test for these keys to decide "MSI application installed" before loading the DLL.
- Requirement: "MSI Mystic Light related applications must be installed before using the SDK function."
- The DLL is built with MFC/ATL and imports `USER32.dll`, `GDI32.dll`, `OLEAUT32.dll`, `ole32.dll`, `SHELL32.dll`, `WINSPOOL.DRV`, `OLEACC.dll`.

### 6c. Call sequence

1. `MLAPI_Initialize()`. Returns `MLAPI_OK` (0); `MLAPI_NO_IMPLEMENTED` (-3) "MSI application not found or installed version not supported"; or a timeout. The PDF names the timeout `MLAPI_INITIAL_TIMEOUT`, which is not in the status table; the table and the C# enum have `MLAPI_TIMEOUT` = -2, and the DLL holds the message "MLAPI_Initialize is timeout."
2. Telling states apart: -3 = application not installed or too old; -2 = installed but not answering (most likely not running; the documentation does not say so); "SDK disabled in the app's settings": NOT FOUND.
3. Optional: `MLAPI_MysticLightControlNotify(callback)` registers a parameterless callback ("register Mystic Light controlling notification"; the C++ sample prints "Mystic Light is Controlling." in it). When exactly it fires: NOT FOUND beyond that description.
4. `MLAPI_GetDeviceInfo(&pDevType, &pLedCount)`: two `SAFEARRAY`s of `BSTR`. `pDevType[i]` is a device type string; `pLedCount[i]` is the LED count as a decimal string (the samples print it with `%S` and marshal it as `string[]`). The only type string that appears in the SDK material is `MSI_MB` (C# sample). The full list of type strings: NOT FOUND.
5. `MLAPI_GetDeviceName(type, &names)` / `MLAPI_GetDeviceNameEx(type, index, &name)`: friendly names.
6. Per LED area `index` in 0..count-1: `MLAPI_GetLedInfo(type, index, &name, &styles)` gives the area's display name and the supported style names. `MLAPI_GetLedName(type, &names)` returns strings of the form `<area index>:<LED name>` (the C# sample splits on `:`). Positions: NOT FOUND (none exposed).
7. Take control: set a direct style on the area with `MLAPI_SetLedStyle`. Style strings that occur in the SDK material: `"Direct All Sync"` (C# sample: `MLAPI_SetLedStyle(devList[0], 0, "Direct All Sync")`), `"Direct Lighting Control"` (PDF remarks), `"Breathing"`, `"No animation"` (C++ sample). The valid set for a given LED must be read from `MLAPI_GetLedInfo`.
8. Set colours: `MLAPI_SetLedColor(type, index, R, G, B)` for a whole area; per-LED with `MLAPI_SetLedColorEx` / `MLAPI_SetLedColorSync` (one LED by name, last argument = apply now) or `MLAPI_SetLedColors` (arrays). Remarks: `SetLedColors` and `SetLedColorEx` "must be called after calling MLAPI_SetLedStyle function if support 'Direct Lighting Control' style"; `SetLedColorSync` after a style of "Direct All Sync".
9. Flush: the `Sync` argument of `SetLedColorEx` / `SetLedColorSync` ("Sync LED color of specific area immediately").
10. Release: set the previous style back (read it first with `MLAPI_GetLedStyle`), then `MLAPI_Release()` (added in 1.0.0.08; returns `MLAPI_OK` or `MLAPI_ERROR`).

### 6d. Declarations

There is no header. These are the typedefs of `MysticLight_Test(C++).cpp` (SDK 1.0.0.08) with the names used for `GetProcAddress`; no convention is written, so `__cdecl` (the C# sample states `CallingConvention.Cdecl`). `BSTR`, `SAFEARRAY` and `DWORD` are the Windows SDK types; use the `windows` crate definitions and the `SysAllocString` / `SysFreeString` / `SafeArray*` functions rather than hand-written layouts. Element type of every `SAFEARRAY` is `VT_BSTR`.

```c
int MLAPI_Initialize();
int MLAPI_Release();
int MLAPI_GetDeviceInfo(SAFEARRAY** pDevType, SAFEARRAY** pLedCount);
int MLAPI_GetDeviceName(BSTR type, SAFEARRAY** pDevName);
int MLAPI_GetDeviceNameEx(BSTR type, DWORD index, BSTR* pDevName);
int MLAPI_GetErrorMessage(int ErrorCode, BSTR* pDesc);
int MLAPI_GetLedName(BSTR type, SAFEARRAY** pLedName);
int MLAPI_GetLedInfo(BSTR type, DWORD index, BSTR* pName, SAFEARRAY** pLedStyles);
int MLAPI_GetLedColor(BSTR type, DWORD index, DWORD* R, DWORD* G, DWORD* B);
int MLAPI_GetLedStyle(BSTR type, DWORD index, BSTR* style);
int MLAPI_GetLedMaxBright(BSTR type, DWORD index, DWORD* maxLevel);
int MLAPI_GetLedBright(BSTR type, DWORD index, DWORD* currentLevel);
int MLAPI_GetLedMaxSpeed(BSTR type, DWORD index, DWORD* maxLevel);
int MLAPI_GetLedSpeed(BSTR type, DWORD index, DWORD* currentLevel);
int MLAPI_SetLedColor(BSTR type, DWORD index, DWORD R, DWORD G, DWORD B);
int MLAPI_SetLedColors(BSTR type, DWORD AreaIndex, SAFEARRAY** pLedName, DWORD* R, DWORD* G, DWORD* B);
int MLAPI_SetLedColorEx(BSTR type, DWORD AreaIndex, BSTR pLedName, DWORD R, DWORD G, DWORD B, DWORD /*Sync*/);
int MLAPI_SetLedColorSync(BSTR type, DWORD AreaIndex, BSTR pLedName, DWORD R, DWORD G, DWORD B, DWORD /*Sync*/);
int MLAPI_SetLedStyle(BSTR type, DWORD index, BSTR style);
int MLAPI_SetLedBright(BSTR type, DWORD index, DWORD level);
int MLAPI_SetLedSpeed(BSTR type, DWORD index, DWORD level);
typedef void(*CallbackDelegate)();
int MLAPI_MysticLightControlNotify(CallbackDelegate *callbackFunc);
int MLAPI_SetLedColorsSync(BSTR type, DWORD R, DWORD G, DWORD B);   /* see open points */
```

Status values (PDF "MLAPI Status Values" and the C# `enum MLAPI_Status : int`):

| Name | Value | Meaning |
| --- | --- | --- |
| `MLAPI_OK` | 0 | Request is completed. |
| `MLAPI_ERROR` | -1 | Generic error. |
| `MLAPI_TIMEOUT` | -2 | Request is timeout. |
| `MLAPI_NO_IMPLEMENTED` | -3 | MSI application not found or installed version not supported. |
| `MLAPI_NOT_INITIALIZED` | -4 | MLAPI_Initialize has not been called successful. |
| `MLAPI_INVALID_ARGUMENT` | -101 | The parameter value is not valid. |
| `MLAPI_DEVICE_NOT_FOUND` | -102 | The device is not found. |
| `MLAPI_NOT_SUPPORTED` | -103 | Requested feature is not supported in the selected LED. |

Open points (contradictions inside the SDK package):

- `MLAPI_SetLedColorsSync`: the PDF and the C++ typedef say `(BSTR type, DWORD R, DWORD G, DWORD B)`. The C# sample declares and calls it as `(BSTR type, ref SAFEARRAY(BSTR) LedName, int[] R, int[] G, int[] B)` with one entry per LED name from `MLAPI_GetLedName`. The two cannot both be right. Do not call this function until the real signature is established; `MLAPI_SetLedColorSync` and `MLAPI_SetLedColors` are consistent across all three sources.
- `MLAPI_GetLedStyle`: PDF and C++ use `BSTR* style`; the C# sample marshals the third argument as a `SAFEARRAY` of `BSTR`. Use `BSTR*`.
- `MLAPI_MysticLightControlNotify`: the PDF writes `CallbackFunc*`, the C++ sample passes the function itself cast to `CallbackDelegate*`, the C# sample passes a delegate. In effect the argument is a pointer to a `void(void)` function.
- Who frees returned `BSTR`s and `SAFEARRAY`s: NOT FOUND (the samples never free them).
- Value range of R, G, B: the samples use 0..255.

### 6e. Threading and session constraints

- The DLL contains the strings `Apartment` and `CComSingleThreadModel` and uses OLE types; treat it as single-threaded: call it from one dedicated thread that initialised COM as an STA. This is an inference from strings; the documentation says nothing about threads (NOT FOUND).
- Elevation: NOT FOUND in MSI's material. A third-party Rust wrapper (https://github.com/meskill/mystic-light-sdk) lists "Admin rights" as a requirement; unverified, and it would be a problem for a user-session bridge. Test early.
- Rate: 1.0.0.08 notes "Added FPS performance Optimization"; the C# sample measures frames per second of `SetLedColorsSync`. No limit is documented.
- Interactive session: NOT FOUND.

### 6f. Client dies without releasing

NOT FOUND. Styles set through the SDK are ordinary Mystic Light settings, so a direct style may simply stay selected.

### 6g. Device types to Lightsmith kinds

Only `MSI_MB` is attested in the SDK material: motherboard. The introduction says the SDK covers "MSI Motherboards, Graphics Cards, Desktops, Laptops, peripherals" (1.0.0.04: "Motherboard, VGA, Keyboard, Mouse, Headset"), but the type strings for those are NOT FOUND. Map by a table that is filled in as strings are observed, defaulting to other.

### 6h. Stable device key

The device type string plus the device index used by `MLAPI_GetDeviceNameEx`, with the friendly name as a check, for example `mysticlight/MSI_MB/0`. No serial is exposed. LED areas are keyed by index; individual LEDs by the name from `MLAPI_GetLedName`.

---

## 7. Wooting RGB SDK

Lightsmith has no Wooting bridge (decision of 2026-12-13, design D6 of `add-sdk-bridges`): the SDK below talks HID directly with no vendor application behind it, so Wooting keyboards get a native driver instead. The notes stay as reference for that driver.

### 7a. Sources and licence

| Source | Location | Used for |
| --- | --- | --- |
| `wooting-rgb-sdk.h`, `wooting-usb.h`, `wooting-rgb-sdk.c`, `wooting-usb.c`, `README.md`, `LICENSE` | `D:\LightsmithRE\sdk\wooting\` ; upstream https://github.com/WootingKb/wooting-rgb-sdk (`src/`) | Everything below |
| Releases (latest v1.8.0, 2025-12-09; assets `wooting-rgb-sdk-v1.8.0-win-x64.zip`, `-win-x86.zip`) | https://github.com/WootingKb/wooting-rgb-sdk/releases | Prebuilt DLL |
| Existing protocol note | `docs/protocols/wooting.md` in this repository | Full USB protocol tables |

Licence: Mozilla Public License 2.0 for headers, source and the DLL built from them. Each file starts with "Copyright 2018 Wooting Technologies B.V. This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0." None carries the "Incompatible With Secondary Licenses" notice. The DLL uses hidapi (the README lists it as a dependency; its licence is not in the files on disk).

### 7b. Finding it at run time

- DLL name from the README build instructions: `wooting-rgb-sdk.dll` (x64 build output `\wooting-rgb-sdk\windows\x64\Release\wooting-rgb-sdk.dll`). The file name inside the release zips was not checked.
- Nothing installs it system-wide: no registry key, no vendor folder. The application carries the DLL (allowed by MPL-2.0) or builds it. Signer: NOT FOUND (no binary on disk).
- No vendor application is involved. The DLL opens the keyboard's HID interface itself.

### 7c. Call sequence

1. `wooting_rgb_kbd_connected()`: enumerates HID devices, opens every supported keyboard (up to `WOOTING_MAX_RGB_DEVICES` = 10), sends the colour-init command (33) to each and reads its layout. Returns false if none was found. There is no "app not installed / not running / disabled" state; the only failure is "no keyboard or HID open failed".
2. `wooting_usb_device_count()`, then for each index `wooting_usb_get_device_meta(i)` for model, rows, columns, device type, layout.
3. `wooting_usb_select_device(i)`: all following `wooting_rgb_*` calls go to that keyboard (global state).
4. LED ids are matrix positions (row 0..5, column 0..20; `WOOTING_RGB_ROWS` 6 by `WOOTING_RGB_COLS` 21). Valid range per device: `max_rows`, `max_columns` of its meta. Which cells have a key: the README picture only; for V1 keyboards the source has the `rgb_led_index` table with `NOLED` holes.
5. Take control: none needed; the init command was sent on open.
6. Set colours: `wooting_rgb_array_set_single(row, col, r, g, b)` per key, or `wooting_rgb_array_set_full(buffer)` with 6 * 21 * 3 = 378 bytes (R, G, B per cell, row-major, always 21 columns per row).
7. Flush: `wooting_rgb_array_update_keyboard()` (or enable `wooting_rgb_array_auto_update(true)`).
8. Release: `wooting_rgb_reset_rgb()` restores the selected keyboard's own colours; `wooting_rgb_close()` (alias `wooting_rgb_reset()`) resets every keyboard and closes the handles. "This function should always be called when you close the application."

Disconnect detection: `wooting_rgb_set_disconnected_cb(cb)`; "The callback will only trigger after a failed color change." After a failed write the SDK drops all keyboards; the next call re-enumerates.

### 7d. Declarations (wooting-rgb-sdk.h, wooting-usb.h; upstream main, v1.8.0 era)

Plain C, `extern "C"`, no convention written (`__cdecl`). `WOOTINGRGBSDK_API` is `__declspec(dllimport)` for clients. Only functions marked with it are exported.

```c
typedef void (*void_cb)(void);
typedef enum RGB_PARTS { PART0, PART1, PART2, PART3, PART4 } RGB_PARTS;   /* 0..4 */

typedef enum WOOTING_DEVICE_TYPE {
  DEVICE_KEYBOARD_TKL = 1,   /* e.g. Wooting One */
  DEVICE_KEYBOARD = 2,       /* e.g. Wooting Two */
  DEVICE_KEYBOARD_60 = 3,    /* e.g. Wooting 60HE */
  DEVICE_KEYPAD_3KEY = 4,    /* e.g. Wooting UwU */
  DEVICE_KEYBOARD_80 = 5,    /* e.g. Wooting 80HE */
} WOOTING_DEVICE_TYPE;

typedef enum WOOTING_DEVICE_LAYOUT {
  LAYOUT_UNKNOWN = -1, LAYOUT_ANSI = 0, LAYOUT_ISO = 1, LAYOUT_JIS = 2,
  LAYOUT_ANSI_SPLIT = 3, LAYOUT_ISO_SPLIT = 4, LAYOUT_MAX = LAYOUT_ISO_SPLIT
} WOOTING_DEVICE_LAYOUT;

typedef struct WOOTING_USB_META {
  bool connected;
  const char *model;
  uint8_t max_rows;
  uint8_t max_columns;
  uint8_t led_index_max;
  WOOTING_DEVICE_TYPE device_type;
  bool v2_interface;
  WOOTING_DEVICE_LAYOUT layout;
  bool uses_small_packets;
  bool uses_multi_report;
} WOOTING_USB_META;

typedef struct _KeyboardMatrixID { uint8_t column : 5; uint8_t row : 3; } KeyboardMatrixID;   /* 1 byte: row << 5 | column */

#define WOOTING_MAX_RGB_DEVICES 10
#define RGB_RAW_BUFFER_SIZE 96
#define WOOTING_RGB_ROWS 6
#define WOOTING_RGB_COLS 21
#define WOOTING_ONE_RGB_COLS 17
#define WOOTING_TWO_RGB_COLS 21
#define WOOTING_ONE_KEY_CODE_LIMIT 95
#define WOOTING_TWO_KEY_CODE_LIMIT 116
#define WOOTING_KEY_CODE_LIMIT WOOTING_TWO_KEY_CODE_LIMIT
#define WOOTING_RAW_COLORS_REPORT 11
#define WOOTING_DEVICE_CONFIG_COMMAND 19
#define WOOTING_SINGLE_COLOR_COMMAND 30
#define WOOTING_SINGLE_RESET_COMMAND 31
#define WOOTING_RESET_ALL_COMMAND 32
#define WOOTING_COLOR_INIT_COMMAND 33

typedef uint16_t WOOTING_RGB_MATRIX[WOOTING_RGB_ROWS][WOOTING_RGB_COLS];
```

`WOOTING_USB_META` on x64 (computed): 0 `connected`; 8 `model`; 16 `max_rows`; 17 `max_columns`; 18 `led_index_max`; 20 `device_type`; 24 `v2_interface`; 28 `layout`; 32 `uses_small_packets`; 33 `uses_multi_report`; size 40, alignment 8. The pointer returned by the SDK refers to its static storage; copy the fields.

Exported functions:

```c
/* wooting-rgb-sdk.h */
bool wooting_rgb_kbd_connected(void);
void wooting_rgb_set_disconnected_cb(void_cb cb);
bool wooting_rgb_reset_rgb(void);
bool wooting_rgb_close(void);
bool wooting_rgb_reset(void);
bool wooting_rgb_direct_set_key(uint8_t row, uint8_t column, uint8_t red, uint8_t green, uint8_t blue);
bool wooting_rgb_direct_reset_key(uint8_t row, uint8_t column);
bool wooting_rgb_array_update_keyboard(void);
void wooting_rgb_array_auto_update(bool auto_update);
bool wooting_rgb_array_set_single(uint8_t row, uint8_t column, uint8_t red, uint8_t green, uint8_t blue);
bool wooting_rgb_array_set_full(const uint8_t *colors_buffer);
const WOOTING_USB_META *wooting_rgb_device_info(void);
WOOTING_DEVICE_LAYOUT wooting_rgb_device_layout(void);

/* wooting-usb.h */
WOOTING_USB_META *wooting_usb_get_device_meta(uint8_t device_index);
uint8_t wooting_usb_device_count(void);
bool wooting_usb_select_device(uint8_t);
bool wooting_usb_use_v2_interface(void);
bool wooting_usb_use_multi_report(void);
size_t wooting_usb_get_response_size(void);
bool wooting_usb_send_buffer_v1(RGB_PARTS part_number, uint8_t rgb_buffer[]);
bool wooting_usb_send_buffer_v2(uint16_t rgb_buffer[WOOTING_RGB_ROWS][WOOTING_RGB_COLS]);
bool wooting_usb_send_buffer_v3(uint16_t rgb_buffer[WOOTING_RGB_ROWS][WOOTING_RGB_COLS]);
bool wooting_usb_send_feature(uint8_t commandId, uint8_t parameter0, uint8_t parameter1, uint8_t parameter2, uint8_t parameter3);
int wooting_usb_send_feature_with_response(uint8_t *buff, size_t len, uint8_t commandId, uint8_t parameter0, uint8_t parameter1, uint8_t parameter2, uint8_t parameter3);
int wooting_usb_read_response_timeout(uint8_t *buff, size_t len, int milliseconds);
int wooting_usb_read_response(uint8_t *buff, size_t len);
```

Declared but not exported (no `WOOTINGRGBSDK_API`): `wooting_rgb_select_buffer`, `wooting_usb_set_disconnected_cb`, `wooting_usb_disconnect`, `wooting_usb_find_keyboard`, `wooting_usb_get_meta`.

Source-level facts a caller relies on: `wooting_rgb_array_set_single` does not range-check row and column against the 6 x 21 matrix (the caller must); `wooting_rgb_array_set_full` reads `max_columns` cells per row but advances 21 cells per row; `wooting_rgb_direct_set_key` writes one key immediately and bypasses the array.

### 7e. Threading and session constraints

- The SDK keeps global state (selected device, static buffers) and has no locking: use one thread.
- No elevation and no vendor application. It needs an HID handle on the keyboard's vendor-defined interface; Lightsmith's own HID driver for the same keyboard and this SDK would compete for the same device, so only one of them should drive a Wooting keyboard.
- No heartbeat and no documented rate limit. Each feature command waits up to 1000 ms for a response (`WOOTING_READ_RESPONSE_TIMEOUT`).
- Interactive session: not required by anything in the source.

### 7f. Client dies without releasing

There is no vendor application to take over. The source has no keep-alive and no time-out, and restoring the keyboard's own colours is an explicit command (32). So the last frame is expected to stay until a reset command or a power cycle; a statement of this from Wooting: NOT FOUND.

### 7g. Device types to Lightsmith kinds

| `WOOTING_DEVICE_TYPE` | Lightsmith kind |
| --- | --- |
| `DEVICE_KEYBOARD_TKL`, `DEVICE_KEYBOARD`, `DEVICE_KEYBOARD_60`, `DEVICE_KEYBOARD_80` | keyboard |
| `DEVICE_KEYPAD_3KEY` (Wooting UwU) | other |

### 7h. Stable device key

The SDK exposes only an enumeration index and the model string; no serial. The index depends on enumeration order (a fixed sequence of product ids, then HID order). Use `model` + ordinal among equal models, or bypass the SDK and key on the HID serial as the native driver does.

### 7i. USB protocol summary

Taken from `wooting-usb.c` and `wooting-rgb-sdk.c`; the full tables are in `docs/protocols/wooting.md`.

- Vendor ids: `WOOTING_VID` 0x03EB (old firmware), `WOOTING_VID2` 0x31E3.
- Product ids: One 0xFF01 (VID 0x03EB); Two 0xFF02 (VID 0x03EB); with VID 0x31E3: One 0x1100, Two 0x1200, Two LE 0x1210, Two HE 0x1220, Two HE (ARM) 0x1230, 60HE 0x1300, 60HE (ARM) 0x1310, 60HE+ 0x1320, 60HE V2 0x1340, 80HE 0x1400, 80HE+ 0x1410, UwU 0x1500, UwU RGB 0x1510. Each 0x31E3 id also exists with the low nibble 1 and 2 ("alternative PID for gamepad driver compatibility").
- Interface: the HID interface whose usage page is `CFG_USAGE_PAGE` 0x1337, or `CFG_V3_USAGE_PAGE` 0xFF55 (which means "multi report").
- Commands: 8-byte HID feature report: byte 0 report id (0, or 1 on multi-report devices); byte 1 magic 0xD0 (0xD1 on multi-report); byte 2 magic 0xDA; byte 3 command id; bytes 4..7 = parameter3, parameter2, parameter1, parameter0 (reversed). Command ids: 19 device config (layout is response byte 10 on the V2 interface, 9 on V1), 30 single colour, 31 single reset, 32 reset all, 33 colour init. Response sizes read back: 128 (V1), 256 (V2), up to 2046 (multi-report).
- Single colour (30): V2 parameters = matrix id (`row << 5 | column`), red, green, blue. V1 parameters = LED index from the `rgb_led_index` table, red, green, blue; left shift and enter are written twice (ANSI and ISO indices 9/7 and 65/62).
- Full frame, V1 (`v2_interface` false): five output reports of 129 bytes (4 for the Wooting One): byte 0 = 0, bytes 1..2 = 0xD0 0xDA, byte 3 = 11 (`WOOTING_RAW_COLORS_REPORT`), byte 4 = slave number (0, 0, 1, 1, 2), byte 5 = register start (0, 96, 0, 96, 0), bytes 6..101 = 96 bytes of 8-bit data laid out by the `pwm_mem_map` table (red at the mapped index, green at +0x10, blue at +0x20) after a gamma table, bytes 127..128 = CRC-16 low byte then high byte. CRC: CCITT, polynomial 0x1021, initial value 0, no reflection, over the first 127 bytes of the report buffer.
- Full frame, V2: one output report of 257 bytes: byte 0 = 0, 0xD0, 0xDA, 11, then the 6 x 21 matrix of `uint16_t` (252 bytes, little-endian in memory order, row-major). Devices with `uses_small_packets` receive the same 256 payload bytes as 4 reports of 64 bytes, each prefixed with a 0 report id (65 bytes written). No CRC.
- Full frame, V3 (multi-report): one output report of 2047 bytes: byte 0 = report id 5, 0xD1, 0xDA, 11, then the same 252-byte matrix; rest zero. No CRC.
- Colour encoding in the matrix: RGB565, `((red & 0xF8) << 8) | ((green & 0xFC) << 3) | ((blue & 0xF8) >> 3)`.
- Small versus large packets is decided from the HID report descriptor (first 0x95 item = small, 0x96 = large) unless the usage page is 0xFF55.

### 7j. Can the code be ported into a GPL-3.0-or-later program?

Reading of the licence text on disk (not legal advice):

- MPL-2.0 section 3.3: "If the Larger Work is a combination of Covered Software with a work governed by one or more Secondary Licenses, and the Covered Software is not Incompatible With Secondary Licenses, this License permits You to additionally distribute such Covered Software under the terms of such Secondary License(s)". Secondary Licenses in MPL-2.0 include the GNU GPL version 2.0 or later. The Wooting files carry the plain Exhibit A notice and no Exhibit B notice, so this route is open: Wooting code may be combined into and distributed with a GPL-3.0-or-later program.
- A Rust translation of a Wooting file is a Modification of Covered Software. It stays available under MPL-2.0 as well (file-level copyleft), and section 3.4 forbids removing the licence notices. A ported file therefore needs the Wooting copyright line and the MPL notice next to the project header, in effect "MPL-2.0, additionally distributed under GPL-3.0-or-later".
- This does not fit Lightsmith's current header rule as written (line 1 must be exactly `// SPDX-License-Identifier: GPL-3.0-or-later`, and the porting rule in `AGENTS.md` speaks only of OpenRGB). A port would need the owner to extend the rule.
- Alternative that needs no rule change: write the driver from the protocol description (constants, report layouts and the CRC parameters are facts), which is what `docs/protocols/wooting.md` already supports, partly through OpenRGB files tagged GPL-2.0-or-later.
- Loading the unmodified DLL from a GPL program is the plain "Larger Work" case and is allowed.

---

## 8. Summary table

| SDK | Transport | Needs user session | Needs vendor app running | Per-LED control | Licence of what a client must load | Confidence |
| --- | --- | --- | --- | --- | --- | --- |
| Corsair iCUE SDK v4 | Vendor DLL `iCUESDK.x64_2019.dll` in process, named pipe to iCUE | Yes (no RDP; same elevation level as iCUE; lock screen drops the session) | Yes, iCUE 4.31 or later with third-party control enabled | Yes, per device, with LED ids and positions | Proprietary Corsair EULA; no redistribution grant in the text; no installed copy found | High for the API (header and reference on disk); low for DLL location and crash behaviour |
| Razer Chroma REST | HTTP JSON, `http://localhost:54235/razer/chromasdk` | NOT FOUND (loopback HTTP) | Yes, the Chroma SDK server | Per class only: fixed grids (keyboard 6x22, mouse 9x7, mousepad 20, headset 5, keypad 4x5, Chroma Link 5); no device enumeration | Nothing loaded; WYVRN terms of use cover the SDK programme | High for requests (official doc); low for failure modes, and the doc has dimension contradictions |
| SteelSeries GameSense | HTTP JSON, address from `%PROGRAMDATA%/SteelSeries/SteelSeries Engine 3/coreProps.json` | NOT FOUND (loopback HTTP) | Yes, SteelSeries Engine | Per-key keyboards: 22x6 bitmap; other devices: named zones per device type; no device enumeration | Nothing loaded; repository has no licence file | High for requests (official doc); medium for run-time colour on zones (`context-color`, Engine 3.18.0+) |
| Logitech LED SDK | Vendor engine DLL in process (found through a `CLSID\{A6519E67-...}\ServerBinary` registry path), or the SDK wrapper DLL | Expected yes; NOT FOUND in the doc | Yes, G HUB (or Logitech Gaming Software 8.55+) | Per-key keyboards: 21x6 bitmap; other devices: zones per device type, applied to all devices of the type; no device enumeration | Proprietary Logitech EULA; wrapper may be shipped "solely as part of the Developer Software" | High for the API; medium for the registry lookup details; bitmap byte order from the sample contradicts the doc text |
| ASUS Aura SDK (COM) | In-process COM server, ProgID `aura.sdk.1`, CLSID `{05921124-5057-483E-A037-E9497B523590}` | NOT FOUND | Needs the Lighting Service and HAL packages installed; running state NOT FOUND | Yes, per device: flat light list, width and height, key codes on keyboards | Nothing shipped by the client; ASUS component has no stated licence | Medium: members and GUIDs are official, but vtable order and DISPIDs are not published and all methods "always return S_OK" |
| MSI Mystic Light SDK | Vendor DLL `MysticLight_SDK_x64.dll` in process, talks to the MSI application | Expected yes; elevation unverified (a third-party wrapper says admin rights are needed) | Yes, an MSI Mystic Light application (`LEDKeeper2.exe` / `LEDKeeper.exe` named in the DLL) | Yes, per LED area and per named LED once a direct style is set | Proprietary, no licence text in the SDK zip; PDF marked "Confidential" | Medium-low: no header, and PDF, C++ sample and C# sample disagree on `MLAPI_SetLedColorsSync` |
| Wooting RGB SDK | Open-source DLL `wooting-rgb-sdk.dll` in process, direct HID | No | No vendor app at all | Yes, 6x21 matrix per keyboard | MPL-2.0 | High (full source on disk); a native driver is the better fit |
