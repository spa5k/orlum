# Aula keyboard software — OEM driver programs and their protocol families

Research note (static inspection only; nothing was run, installed or executed; no hardware touched).
Covers the 17 official Aula keyboard installers in `D:\LightsmithRE\aula\vendor\dl2\`, unpacked
under `D:\LightsmithRE\aula\vendor\unpacked\<model>\`. Builds on [`aula.md`](aula.md),
[`oem-keyboards.md`](oem-keyboards.md) and [`oem-keyboards-mchose-akko-attackshark.md`](oem-keyboards-mchose-akko-attackshark.md);
only what those notes lack is added here.

## Summary

Aula's current keyboard drivers come from three vendor programs: the SinoWealth **OemDrv /
BYCOMBO4** Delphi driver (eight small installers, already documented), a **DeviceDriver.exe**
MFC program for the Sonix "04" boards (six installers: F75 Max, F108 Pro, S75 Pro, F-NB98,
F98X — all wired `0c45:800a` except F98X `0c45:8030`, dongle `05ac:024f` MI_03 — plus a plain
wired F87 on **`1a2c:6a80`**, a new id), and one shared **Electron/web stack of Huafenda
("hfd-web")** — the desktop form of the AULA HUB web driver — behind the F87 Pro, F99 Max and
NOVA99 installers. The hfd-aa stack is the web implementation of the **sonixAA** frame family
(`AA`/`55` 32-byte reports, no checksum wired, sum-31 checksum on the 32-byte dongle frames)
with a fully readable command enum (16 = device info … 66 = LED data, 128–134 = OTA), battery
in the device-info payload (offsets 17/18) and piggybacked on dongle colour reads, and RGB565
big-endian per-key colours over the dongle. It names many new Aula ids on VID `0x38a6`
(NOVA99 wired `38a6:2741`; 275c–2768 class) and confirms `05ac:024f`/`0c45:fefe/fefc/fefa/fef9`
as the shared dongle ids. The owner's F75 anchor receiver `3554:fa09` belongs to neither
program documented here; it stays with the BYCOMBO4/relay family of [`aula.md`](aula.md).

## Sources

All 17 installers were downloaded earlier from Aula's official download pages (aulastar.com /
aulagear.com download index; per-model download links on those pages) into
`D:\LightsmithRE\aula\vendor\dl2\`. The download URLs were not recorded by the earlier helper
run — cite "the official Aula download pages for the model" as the source for each file.
Files were never executed. SHA-256 of every download (also kept in
`D:\LightsmithRE\aula\vendor\dl2-hashes.txt`, outside the repository):

| File | Size (B) | SHA-256 |
| --- | --- | --- |
| `f65-aid545.bin` | 2 438 712 | `224dffb9bd16a8d87dcc324a5287c7c0d8b31c5e97fe9e029b65a4a52ad059cd` |
| `f65pro-aid546.bin` | 2 467 224 | `3b621a2d7a5ccf4b8c3c3368758494bb52362b9365bf08960e0758350c02f0f2` |
| `f75-aid548.bin` | 2 465 632 | `f9938e1e365114101f5963ef7826fbb554ab8fcc4ea4ce792a96458c456ad886` |
| `f75max-aid549.bin` | 9 211 944 | `d99d8cc95f9e453bb6f5463c54e8561b3ec12db30ca141be349a1aef8b36d866` |
| `f75max-altfn-aid667.bin` | 2 234 368 | `f773bbc78e661b8478a9b787dce2eb0ab503b25a649d41d2edf7f88b50e35c4d` |
| `f87pro-aid550.bin` | 85 349 768 | `3df3f6f3b38e3b5c1c6e008a0e1774e8497b9d32f0a29155085628ec1c07f459` |
| `f87wired-aid552.bin` | 8 417 472 | `49adb20ab48ade4fc05a421a6b304cee21955aec042b986012ee2d7e05f06792` |
| `f99-aid557.bin` | 2 501 752 | `3941988682bbbbde62c50d7540cf080013a74234cf958d2c30bc0ff836addef6` |
| `f99pro-aid558.bin` | 2 777 120 | `de6b40ebf90232bec2fc85adf20513a2220d4ef444ae2d136cca68738a4852ae` |
| `f99max.bin` | 102 856 712 | `d3576af78c6706d0192882f215859c9946e15383f700768b1d60703b05fae89b` |
| `f108-aid560.bin` | 2 271 456 | `43ccf0d8368bd397d5ef26ec6466c95d9146fa939718044129986fb02220f7bc` |
| `f108pro-aid561.bin` | 10 763 304 | `6d13048c7d5bdaeb32b505be7d77235313ce43be2dcd907a12425be217eeb9af` |
| `h108-aid575.bin` | 2 417 115 | `71af6f536823deb48584c26d184079eecb476544534a1c4edc89927574acae52` |
| `s75pro-aid581.bin` | 8 462 309 | `3a8dabaff28604e71b5f500369aaa8a1b96ad13c7ef0ccea859828fbe9667596` |
| `fnb98.bin` | 34 784 952 | `19f012a363727391d89fa79dd56a27cc1331f6700b7828d6d2d555a0cf1f44fc` |
| `f98x.bin` | 86 439 161 | `a7d6ad5ad830693853753858bf5908974212671cfe715ad43998101359537660` |
| `nova99.bin` | 129 544 600 | `72acd82c95febe38eeb08cc039240cbff2138037ea3d4dca0b632cf3087a4b62` |

The `aidNNN` suffix in the file names is Aula site's article id for the model's download page.
Unpacked trees live under `D:\LightsmithRE\aula\vendor\unpacked\<model>\` (never executed; the
three Electron apps' `app\resources\app.asar` were extracted to `asar-extract\` subfolders with
a Python asar-header parser, also outside the repository).

No new open-source projects were used for this note; the projects behind the existing claims
are listed in [`aula.md`](aula.md) with licences. Licence terms of the vendor installers:
none stated in the packages (proprietary).

## Software families

Three vendor program families ship behind the 17 installers. Family membership by shared
program identity (executable set, config schema, bundle structure):

| Family | Program identity | Installers (this set) |
| --- | --- | --- |
| **OemDrv / BYCOMBO4** (Delphi `OemDrv.exe` + `Cfg.ini` + `Dev\kb\*\KB.ini`, `Appdir=BYCOMBO4`) | already tabulated in [`oem-keyboards.md`](oem-keyboards.md) | f65, f65pro, f75, f99, f99pro, f108, h108, **f75max-altfn** (small ~2.2 MB installer of the same shape) |
| **HFD web stack** (Electron shell around one Huafenda web bundle; `hfd-web`/`AULA` package.json, WebHID in the renderer) | same supplier table + `AA`-frame protocol code as the AULA HUB web driver read in [`aula.md`](aula.md) | f87pro, f99max, nova99 |
| **DeviceDriver.exe** (`DeviceDriver.exe` + `config.xml` + `device\` + `layouts\`; the "sonix04/HFD desktop" program) | documented as sonix04 in [`oem-keyboards.md`](oem-keyboards.md) | f75max, f108pro, s75pro, f87wired, fnb98, f98x |

Per-installer classification:

| Installer | Unpacked top level | Family |
| --- | --- | --- |
| f65, f65pro, f75, f99, f99pro, f108, h108 | `app\OemDrv.exe`, `app\Cfg.ini`, `app\Dev\kb\*\KB.ini` | OemDrv / BYCOMBO4 |
| f75max-altfn-aid667 | small (2.2 MB), same installer shape as the BYCOMBO4 set | OemDrv / BYCOMBO4 (not yet tabulated — its `Dev\kb\*` folders were not read) |
| f87pro | Electron, `app.asar` → Vue CLI bundle (`app.b353613f.js`), package `AULA 1.0.0` | HFD web stack |
| f99max | Electron, Vite bundle, package `AULA 1.0.4`, node-hid + `usb` in the main process, WebHID renderer | HFD web stack |
| nova99 | Electron, Vite bundle, package **`hfd-web 1.0.2`** | HFD web stack |
| f75max, f108pro, s75pro, f87wired | `app\DeviceDriver.exe` layout (~8–11 MB installers) | DeviceDriver.exe |
| fnb98, f98x | same layout, larger (35–86 MB: extra screen/media assets) | DeviceDriver.exe |

Notes:

- The `f75max` (9.2 MB) and `f75max-altfn` (2.2 MB) downloads are **two different programs
  for the same model name**: the small one is the BYCOMBO4 `OemDrv.exe` shape and the big one
  the `DeviceDriver.exe` shape. An F75 Max sold with either firmware exists; which one a unit
  speaks is decided by its USB identity (BYCOMBO4 `258a:010c` vs Sonix `0c45:800a`), not by
  the marketing name — this mirrors BatteryHub's "AULA F75 Max on Sonix `0c45:800a`" entry.
- The HFD web stack is byte-for-byte the program family of the **AULA HUB** web driver
  (`hub.aulacn.com`) read earlier: same `VALID_USAGE_PAGES` list (0xFF48, 0xFF60, 0xFF40,
  0xFF00, 0xFF01, 0xFF1B — decimal 65384/65408/65376/65280/65281/65307 in the bundles), same
  per-model config-module scheme, same `AA`-framed command surface. The three Electron apps
  are desktop wrappers of that same web bundle, one per model.

## Device tables

### HFD web stack (Electron installers: f87pro, f99max, nova99)

Ids as decimal `vendorId:productId` in the bundles; hex in parentheses. Source: the per-model
`keyboardConfig` objects and the shared device filter table (`{vendorId, productId, usagePage,
usage}`) in the renderer bundles (`layout-classic-*.js`, `app.b353613f.js`).

| Model (as named by the program) | Role | VID:PID | Usage page:usage (filter table) | Features named by the bundle | In |
| --- | --- | --- | --- | --- | --- |
| AULA F99 MAX | wired | 3141:32778 (`0c45:800a`) | any collection | customKeys, lighting, macro, **tft** (screen), settings | f99max, nova99 |
| F99 MAX "2.4G Dongle" | dongle | 3141:65278 (`0c45:fefe`) | 0xFF40:0x61 (f87pro table: 65376:97) | same minus tft | f99max, nova99 |
| AULA NOVA99 | wired | 14502:10049 (`38a6:2741`) | — (matched on any collection) | customKeys, lighting, macro, advancedKeys, **tft**, settings | nova99 |
| NOVA99 "2.4G Dongle" | dongle | 1452:591 (`05ac:024f`) | — | same minus tft | nova99, f99max ("F99 MAX Dongle") |
| AULA F87 Pro class | wired | 14502:10000–10003 (`38a6:2710`–`2713`) | — | (dedicated config in f87pro bundle) | f87pro |
| 0c45:80xx wired class (Sonix "04") | wired | 3141:32816, 32817, 32818, 32821, 32822, 32823, 32840, 32838 … (`0c45:8030`, `8031`, `8032`, `8035`, `8036`, `8037`, `8048`, `8046` …) | 0xFF48:0x61 (65384:97) | — | f87pro filter table |
| dongle revisions | dongle | 3141:65278 (`0c45:fefe`) / 65276 (`fefc`) / 65274 (`fefa`) / 65273 (`fef9`) / 65277 (`fefd`) | fefe 0xFF40:0x61; fefc 0xFF60:0x01 (65408:1) | names in the bundle: "AULA F108ProV2 Dongle" (fefc), "AULA NOVA98 Dongle" (fefe/fefc/fef9), "AULA NOVA87 Dongle" (fefc/fefe/fefa/fef9), "X87Pro" (fef9) | f87pro, f99max, nova99 |
| further Aula ids on VID `0x38a6` (14502) | wired | 9006, 9008, 9009, 10076, 10077, 10078, 10080, 10082, 10086, 10088, 34821 (`0x232e`, `2330`, `2331`, `275c`–`275e`, `2760`, `2762`, `2766`, `2768`, `8805`) | — | suppliers list `["aula"]`, per-model names not in these bundles | f99max/nova99 supplier tables |

The two larger apps each carry *both* models' configs (the f99max bundle also contains the
NOVA99 configs and vice versa) — one shared program, per-model config modules
(`/src/config/keyboards/<supplier>/<vid>-<pid>-<name>.ts`). The f87pro bundle is an older
Vue CLI build of the same stack with the widest filter table (dozens of non-Aula supplier ids:
Ajazz, Leobog, Womier, Epomaker, RK, Langtu, Xinmeng … — the shared-supplier pattern already
described for the AULA HUB web driver).

### DeviceDriver.exe family (f75max, f108pro, s75pro, fnb98, f98x, f87wired)

From `app\config.xml` (verbatim `mode` entries) and `app\layouts\*.xml`:

| Model | Config name | Wired | Dongle | Screen (layout xml) | Special |
| --- | --- | --- | --- | --- | --- |
| F75 Max | "AULA F75 Max Gasket Mechanical Keyboard" (EPOMAKER x AULA copyright) | `0c45:800a` MI_00 | `05ac:024f` MI_03 | 128×128, 255 frames | — |
| F108 Pro | "AULA F108Pro" | `0c45:800a` MI_00 | `05ac:024f` MI_03 ("F108Pro Dongle") | 240×135, 141 frames | firmware `version=120` |
| S75 Pro | "S75Pro" | `0c45:800a` MI_00 | `05ac:024f` MI_03 | 135×240, 141 frames | firmware `version=120` |
| F-NB98 | "AULA F-NB98" | `0c45:800a` MI_00 | `05ac:024f` MI_03 ("KB98 Dongle") | 240×135, 141 frames | firmware file `SI-2195-1.14 F98 Pro …_HFD80CP100_V1.20_20240111_0x4ACA.exe` |
| F98X | "F98X" (`device_info="SI98t-keyboard"`) | `0c45:8030` MI_02 | none | 135×240 (5 gif slots) | `dks="1"` (magnetic switches), no Fn layer / respond-time UI, `show_battery="0"` |
| F87 wired | "AULA F87 …" (name has a non-ASCII char) | **`1a2c:6a80`** | none | — | layout `KB-K102`; firmware file `700N(0X3B4F)defineV9_20230316.exe`; an Ajazz AK832 2.4G `1a2c:7fff` entry is commented out in the same config |

Common facts: every layout XML states `cmd_delaytime="35"` (ms between commands — agrees
with the ~35 ms per step of the sonix04 USB protocol in [`aula.md`](aula.md)), lighting
brightness max 5 / speed max 5, default mode 11, matrix `col_count="15" row_count="6"` with a
per-key `light_index` (LED slot number; F-row = row 0) — exactly the slot numbering the sonix04
per-key-colour command addresses. The `device\` folders hold only images; no further tables.

The shared dongle id `05ac:024f` (Apple's id, reused) for F75 Max / F108 Pro / S75 Pro /
F-NB98 on interface MI_03 agrees with the dongle rows [`aula.md`](aula.md) already lists; the
keyboard behind it must be told apart by a model query, not by the id.

## Protocol families

### The "hfd-aa" web stack (f87pro / f99max / nova99 Electron drivers and the AULA HUB web driver)

One shared JavaScript protocol stack (Huafenda/HFD, package `hfd-web`), read as data from the
minified bundles (`layout-classic-*.js`, `vendor-*.js`, `app.b353613f.js`). Everything below is
stated by the code; nothing was executed. Family placement: this is the **sonixAA** frame
family of [`aula.md`](aula.md) (F87 Pro) in its web/Electron implementation, extended with a
2.4 GHz dongle framing and screen (TFT/GIF) commands; the wired ids now reach far beyond the
F87 Pro (`0c45:800a`, `0c45:80xx`, `38a6:…`).

**Transport (wired):** WebHID (`navigator.hid`) in the Electron renderer; output and input
reports, report id 0, 32 bytes by default (`Ss=0`; 64-byte variants exist for the
`*_64_BYTE`/0xFF68-class boards). Device lookup default usage page in the f99max bundle:
65383 = `0xFF17`; the shared filter table matches 0xFF48, 0xFF40, 0xFF60, 0xFF00, 0xFF01,
0xFF1B depending on id (see device table).

**Wired frame (request builder, offsets):** — matches the `AA` frames of sonixAA exactly:

| Offset | Meaning |
| --- | --- |
| 0 | `0xAA` |
| 1 | command (enum below) |
| 2 | length/type byte |
| 3 | address low byte |
| 4 | address high byte |
| 5–7 | up to 3 parameter bytes; if none, byte 6 carries a 0/1 flag |
| 8… | data (payload) |
| …31 (or 63) | zero padding to the report size |

**Reply frame:** byte 0 `0x55`, byte 1 command echo, byte 2 length/type, bytes 3–4 address,
data from byte 8. **No checksum** on wired frames (none is added by the builder). Multi-chunk
transfers increment the address by the per-packet payload size.

**2.4 GHz dongle frame (32-byte output reports):** payload of up to 21 bytes at offsets 6–26,
**checksum = sum of bytes 0–30 mod 256** stored at offset 31 — the dongle framing of the
sonix04 family in [`aula.md`](aula.md) (there: `cmd len seq data[28] checksum`). The battery
value rides in the first chunk of a `GET_ALL_LIGHTS_RGB_24G` answer (reply byte 3 of the first
packet).

**Command enum (stated verbatim by the bundle):** `COMMUNICATION_START:1, COMMUNICATION_END:2,
SET_FACTORY_RESET:15, GET_DEVICE_INFO:16, GET_GAME_MODE:17, GET_KEY:18, GET_LED_EFFECT:19,
GET_CUSTOM_LED_DATA:20, GET_MACRO:21, GET_FN_KEY:22, GET_MAGNETIC_AXIS_RT:23,
GET_MAGNETIC_AXIS_DKS_DATA:24, GET_LIGHT_BOX:27, GET_DEFAULT_FN_KEY_MATRIX:28,
GET_SIDE_LIGHT:29, GET_TRIGGER_KEY:30, GET_DEFAULT_KEY_MATRIX:31, SET_GAME_MODE:33, SET_KEY:34,
SET_LED_EFFECT:35, SET_CUSTOM_LED_DATA:36, SET_MACRO:37, SET_FN_KEY:38, SET_MAGNETIC_AXIS_RT:39,
SET_MAGNETIC_AXIS_DKS_DATA:40, SET_DOT_MATRIX_MODE:42, SET_LIGHT_BOX:43, SET_SIDE_LIGHT:45,
SET_TRIGGER_KEY:46, SET_KEYBOARD_CUSTOM_FUNCTION_ON:48, SET_KEYBOARD_CUSTOM_FUNCTION_OFF:49,
GET_LED_DATA:50, GET_ALL_LIGHTS_RGB:51, SET_TEMPORARY_COMMAND_DATA:52, SET_MUSIC_DATA:53,
CLEAR_LED_DATA:54, GET_ALL_LIGHTS_RGB_24G:55, GET_ALL_LIGHTS_RGB_24G_64_BYTE:59,
SET_MUSIC_DATA_24G_64_BYTE:60, GET_DOT_MATRIX_CONFIG:61, SET_LED_BOOT_ANIMATION:64,
SET_LED_USER_ANIMATION:65, SET_LED_DATA:66, SET_FLASH_DOWNLOAD:79, SET_TFT_USER_ANIMATION:80,
SET_TFT_BUILT_IN_INDEX:81, GET_MAGNETIC_AXIS_KEY_STATUS:96, SET_CALIBRATION_ON:100,
SET_CALIBRATION_OFF:101, SET_SIMULATION_TEST_ON:102, SET_SIMULATION_TEST_OFF:103,
GET_MAGNETIC_AXIS_STATUS:104, SET_CALIBRATION_ON_V2:105, SET_CALIBRATION_OFF_V2:106,
OTA_GET_DEVICE_SYSTEM_INFO:128, OTA_VERIFY_FIRMWARE_INFO:129, OTA_DEVICE_ENTER_BOOT:130,
OTA_SEND_FIRMWARE_INFO:131, OTA_GET_DEVICE_SN:132, OTA_SWITCH_APP_PARTITION:133,
OTA_SET_DEVICE_SN:134, GET_DEVICE_NOTIFY:250, GET_MAGNETIC_AXIS_CALIBRATION_DATA:251,
GET_24G_DISCONNECT_NOTIFY:252`. Sub-actions enum: `KEY_RESET:1, LIGHTING_RESET:2,
MACRO_RESET:4, CLEAR_CALIBRATION:5, …`. A reset enum distinguishes key/lighting/macro resets.

**`GET_DEVICE_INFO` (16) reply payload** (48 bytes, read from reply byte 8; offsets below are
payload offsets):

| Offset | Field |
| --- | --- |
| 0 | romSize |
| 1 / 2–3 | macroSpaceSize (byte, or u16 LE when queried) |
| 4–5 | vid (u16 LE — the *keyboard's* real id behind a shared `0c45:800a`) |
| 6–7 | pid (u16 LE) |
| 8–9 | firmware version, BCD-ish: `(b8&15) + ((b8&0xF0)>>4)*10 + b9*100`, /100 |
| 10–11 | sensor (u16 LE) |
| 12–13 | manufacturer string id (u16 LE) |
| 14–15 | product string id (u16 LE) |
| 16 | workMode (USB vs 2.4G) |
| **17** | **batteryLevel** (percent) |
| **18** | **chargeStatus** |
| 19 | currentProfile |
| 20–21 | axisInfo |
| 22–23 / 24–25 / 26–27 | tftMaxFrames / gifMaxFrames / ledMaxFrames (u16 LE) |
| 28 | tftDirection |
| 29 | rtPrecision |
| 30 | frameVersion |
| 31 | lightingVersion |
| 32 | firmwareStatus |

**Per-key colours over the dongle — `GET_ALL_LIGHTS_RGB_24G` (55):** request payload
`AA 37 <chunkIndex> 00`; answer chunks carry data from chunk byte 4, `reportCount − 4` bytes
per packet (typically 28); two bytes per key, **RGB565, big-endian**:
`red = (v>>11 & 31)<<3, green = (v>>5 & 63)<<2, blue = (v & 31)<<3`. Colour byte order after
expansion is RGB. The wired equivalent `GET_ALL_LIGHTS_RGB` (51) / `SET_*` / `SET_CUSTOM_LED_DATA`
(36) carry per-key RGB for the same slot numbering (`GET_CUSTOM_LED_DATA`/`SET_CUSTOM_LED_DATA`
= the per-key "user" colours).

**Battery:** wired = `GET_DEVICE_INFO` payload offsets 17 (level) + 18 (charge status); dongle =
piggybacked on `GET_ALL_LIGHTS_RGB_24G` answers. No dedicated battery command exists in the
enum — this corrects the picture for these boards (the 33-byte `05ac:024f` battery frame in
[`aula.md`](aula.md) belongs to the *DeviceDriver.exe* family's dongle, not to this stack).
**Polling rate:** no command in the enum; **not established** from these bundles.

**Dangerous commands (never send):** `SET_FACTORY_RESET` (15), `CLEAR_LED_DATA` (54),
`SET_FLASH_DOWNLOAD` (79), the whole OTA set (`OTA_DEVICE_ENTER_BOOT` 130,
`OTA_SEND_FIRMWARE_INFO` 131, `OTA_SWITCH_APP_PARTITION` 133 — a CRC16-CCITT routine with
init `0xFFFF`, poly `0x1021` sits next to the OTA code), calibration on/off (100/101/105/106)
and the magnetic-axis commands (hall boards only). `SET_*` write commands on this stack take
effect immediately; which of them are additionally flash-backed (persist across power-off) is
**not established** from the bundles — treat every `SET_LED_EFFECT`/`SET_KEY`/`SET_MACRO` write
as potentially flash-backed until a capture proves otherwise, mirroring the sonixAA `00`
commit caveat.

**Keep-alive:** none observed in the bundle. **Init:** `COMMUNICATION_START` (1) / end (2) wrap
sessions; the program queries device info first and stores it (`frameVersion` selects 500 ms vs
2000 ms timeouts for later reads — first reads after connect can be slow).

### DeviceDriver.exe family — the sonix04 family, newly confirmed bits

This program speaks the **sonix04** family already documented in [`aula.md`](aula.md)
(64-byte feature reports, report id 0, control `04 <op> …`, data packets ending `AA 55`, ops
`18` begin / `02` end+save / `f0` apply, lighting `13`, per-key `23`, live `20`, dongle
32-byte `05/07/0c/10/12/14/09/20` frames). What this checkout adds:

- **Transport confirmed from the binary's import strings:** `HidD_SetFeature` /
  `HidD_GetFeature` (+ attributes/string queries) — feature-report transport, no
  disassembly performed. Per-command bytes are **not established** from this program (they are
  code constants; the existing sonix04 op documentation from AulaToolkit/open-aula stays
  authoritative).
- **`cmd_delaytime="35"`** in every layout XML — the 35 ms inter-command delay is a vendor
  statement, not just an observed cadence.
- **Silicon named by the vendor:** the F-NB98 firmware update file is named
  `SI-2195-1.14 …_HFD80CP100_V1.20_…` — "SI-…" (Sonix) and "HFD80…" (Huafenda) in one name;
  the f87wired firmware is `700N(0X3B4F)defineV9…`.
- **Per-model feature flags and screen limits** (see device table above): screens are
  128×128 (F75 Max) or 240×135/135×240 (F108 Pro, S75 Pro, F-NB98, F98X), `gif_headlength=256`
  byte header (the RGB565 frame header of the sonix04 `72` screen op), max 141–255 frames.
- **F98X** adds `dks="1"` (magnetic switches) — the DKS/RT commands of the hfd-aa stack
  (`GET/SET_MAGNETIC_AXIS_*`) are the hall-effect counterpart in the web stack; whether the
  `0c45:8030` wired id also answers the sonix04 lighting ops is **not established**.
- **`1a2c:6a80` (F87 wired) is a new id on a new VID** for this program family; nothing in the
  data files states its protocol. Treat it as unproven until a descriptor read (expected: a
  feature-report collection) or capture places it.

### Where the F75 anchor fits

Neither of the two programs documented here is the owner's F75 receiver program: the anchor
receiver `3554:fa09` (`ff02:0002`, 20-byte report `0x13`) is driven by the **OemDrv/BYCOMBO4**
family (already tabulated) and by the M HUB / Aula HUB 2.2.3 matchers documented in
[`aula.md`](aula.md). The f75max DeviceDriver.exe and the HFD Electron stack never mention
`3554:fa09`; their dongle is `05ac:024f`. An F75 that enumerates on `0c45:800a` + `05ac:024f`
("F75 Max") is a different hardware generation — Sonix, not SinoWealth — and must not be
driven with the BYCOMBO4/G5KB driver.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Three program families behind the 17 installers; per-installer classification | high | Unpacked folder shapes read directly (`OemDrv.exe`+`Cfg.ini`+`Dev\kb`, `DeviceDriver.exe`+`config.xml`+`layouts`, Electron `app.asar` with `hfd-web`/`AULA` package.json); consistent with the two earlier notes |
| hfd-aa wired frame `AA cmd len addrLo addrHi …data@8`, reply `55 …`, no checksum, report id 0, 32 B | high | Read verbatim from the f99max frame builder and reply parser (offset-by-offset); same shape independently documented for the F87 Pro in [`aula.md`](aula.md) from open-aula |
| Command enum (16…252) | high | Verbatim object literal in two independent bundles (f99max, nova99 share it; f87pro is the older build of the same stack) |
| `GET_DEVICE_INFO` payload layout incl. battery at 17/18 | high | Verbatim parser code in the f99max bundle |
| RGB565 big-endian dongle colour, request `AA 37 <chunk> 00`, battery piggyback | high | Verbatim encode/decode code in the f99max bundle; byte order triple-checked against the shift expressions |
| Sum-31 checksum at byte 31 of 32-byte dongle frames | high | Verbatim loop in the f99max bundle; matches the sonix04 wireless framing documented in [`aula.md`](aula.md) |
| DeviceDriver.exe models/ids from `config.xml` (0c45:800a, 05ac:024f MI_03, 0c45:8030 MI_02, 1a2c:6a80) | high | Vendor config XML read directly; corroborated for F75 Max/S75 Pro/F108 Pro by BatteryHub and AulaToolkit rows already in [`aula.md`](aula.md) |
| DeviceDriver.exe = sonix04 protocol | medium–high | Program identity and transport (HidD feature strings) confirmed; the op table itself is not re-derived from this binary (no decompile allowed) and rests on the existing sonix04 sources |
| `1a2c:6a80` speaks sonix04 frames | low | Only its presence in a `config.xml` of this program family; no transport statement in the data files |
| NOVA99 wired `38a6:2741`, dongle `05ac:024f`; F99 MAX wired `0c45:800a`, dongle `0c45:fefe` | high (as program claims) | Dedicated per-model `keyboardConfig` objects in both Electron bundles; not yet seen on hardware — the id only proves what the vendor app matches on |
| New `38a6:27xx/23xx/8805` ids belong to Aula | medium | Suppliers list `["aula"]` in the shared filter table; per-model names absent from these bundles |
| Which hfd-aa `SET_*` commands persist to flash | **not established** | Bundle version read keeps the protocol pack behind a dynamic import; no save/commit marker was readable. USB capture needed |
| Polling-rate control in either program | **not established** | No command in the enum; no polling attribute in any config/layout XML |
| f75max-altfn (aid667) = BYCOMBO4 OemDrv | medium | Installer size/shape only; its `Dev\kb\*` folders were not read this run |

## Implementation recommendation

- **Do not write a new driver for the hfd-aa stack yet — extend the protocol-pack idea to it.**
  The stack is a textbook data-driven family: one transport (32/64-byte output+input reports,
  report id 0), one frame template, one command enum, per-model only matrix size and feature
  flags. A `hfd_aa_keyboard` code driver (or pack) should: match wired ids
  `0c45:800a`, `0c45:80xx`, `38a6:27xx` and dongles `05ac:024f`/`0c45:fefe/fefc/fefa/fef9` on
  their stated usage pages; read `GET_DEVICE_INFO` first and use its vid/pid fields (payload
  4–7) as the *real* identity, exactly like the by-relay and rongyuan families — never key a
  driver off the shared `0c45:800a` alone.
- **Safe first commands** (read-only): `GET_DEVICE_INFO` (identity, version, battery,
  chargeStatus). Lighting later: `GET/SET_LED_EFFECT` + `GET/SET_CUSTOM_LED_DATA` wired;
  `GET_ALL_LIGHTS_RGB_24G` shows the dongle path (its request is read-only; the dongle write
  counterpart for streaming colours was not established this run — capture first).
- **Never send:** `SET_FACTORY_RESET`, `CLEAR_LED_DATA`, `SET_FLASH_DOWNLOAD`, the OTA set
  (128–134), calibration/magnetic-axis commands, and any `SET_*` on boards whose flash
  behaviour is unproven. Treat `05ac:024f` dongles as shared-id devices: probe, then stop.
- **DeviceDriver.exe family:** keep the existing sonix04 plan (pack first: lighting 13, per-key
  23, live 20; avoid op 02 end+save for temporary changes; dongle battery op `20`), now with
  three upgrades: the 35 ms delay is vendor-stated (`cmd_delaytime`), the per-key `light_index`
  mapping is available from the layout XMLs (15×6, F-row = row 0), and the screen models'
  frame format is 240×135/135×240/128×128 with a 256-byte header. Add `0c45:8030` (F98X) and
  `1a2c:6a80` (F87 wired) to the watch list only after descriptor checks.
- **Verification on hardware first (read-only, in order):** (1) `lightsmith support enumerate`
  on `0c45:800a` and `38a6:2741` to confirm usage pages 0xFF48/0xFF01-class collections and
  32-byte reports; (2) one `GET_DEVICE_INFO` exchange and read-back of the vid/pid fields;
  (3) a passive USB capture of the vendor app's lighting pane to settle which `SET_*` commands
  are flash-backed; (4) dongle captures for the `05ac:024f`/`0c45:fefe` write path. Only then
  enable writes.
- **Model-coverage note for the pack's VID:PID list:** safe to list now (two-source or
  vendor-config-stated): `0c45:800a` (F75 Max, F108 Pro, S75 Pro, F-NB98, F99 MAX — query
  first!), `0c45:8030` (F98X), `05ac:024f` MI_03 dongles, `38a6:2710–2713` (F87 Pro),
  `38a6:2741` (NOVA99), `0c45:fefe/fefc/fefa/fef9` dongles. List the unnamed `38a6:27xx`
  supplier-table ids only as "seen in vendor bundles, unnamed per model".
