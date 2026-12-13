# Epomaker, Royal Kludge, Ajazz, Weikav: software families and device ids

Research note on the official configurator programs of Epomaker, Royal Kludge (RK), Ajazz
and Weikav: which programs are the same software, which USB ids they carry, and which
protocol family each group of ids belongs to. Companion to the family index
[`oem-keyboards.md`](oem-keyboards.md); the frame layouts of families already documented
there (by-relay, g5kb, rongyuan, sonix04) are not repeated here.

Everything here comes from static reading of official vendor downloads unpacked with 7-Zip
under `D:\LightsmithRE\oem-a\` (never run or installed) and from saved pages of the vendors'
web configurators. No hardware was touched. "States" below means a vendor data file or
JavaScript literally contains the fact; "inferred" means this note derives it.

## Summary

The four brands ship three configurator engines and one Electron stack, and this note
names every USB id each one carries. Royal Kludge's program is the `DeviceDriver.exe` +
`Cfg.ini` + `Dev\<pid>\KB.ini` engine (the **rk** family): two installer versions with one
data schema cover 195 pids on VID `258a`, each with a model name, a model id in `Psd=`,
and an `Fw=` generation (0/1/2) that splits the 2024–2025 boards (RK F75, T75, R98Pro,
X87/A70/A72) from everything older. Weikav ships the same BYCOMBO `OemDrv.exe` engine
with both the `Fw=24` (**by-relay**, `258a:010c` + dongle `3554:fa09`, ids `0061`/`01ca`)
and `Fw=26` (**by-fw26**, `258a:019d` + dongle `258a:0150`, ids `0038`/`003a`) data
generations — plus its own Electron "Strike" stack for the Sugar65 (internal name L66,
id `05ac:024f`, feature reports on `ff01:0001`/`ff00:0001`, report ids `0x0a`/`0x1e`
observed). Ajazz's AK820 Pro program is the Sonix `config.xml` family (**sonix04**,
`0c45:8009`/`800a`, new dongle id `0c45:fdfd` on `MI_03`). Epomaker's driver is the
white-label Rongyuan program: its embedded `iot_driver.exe` table (205 rows — the origin
of `_iot_driver_devicetable.txt`) and its frontend records (2518 records, 84 ids) name
every id, including the Epomaker × Aula F75 under `3151:4018`; the `F6 0A` wrapper
concern maps to the table's `dongle_common`-flagged shared-dongle rows. No new frame
layout could be byte-established from data files alone; per family, this note says
exactly what a capture must record.

## Sources

All files were downloaded before this run and sit in `D:\LightsmithRE\oem-a\<brand>\`
(outside the repository). Where the exact download URL was not recorded, the vendor's
official download page is named; the saved pages in each brand's `web\` folder document it.

### Vendor downloads

| # | Vendor page | File | Size (bytes) | SHA-256 |
| --- | --- | --- | --- | --- |
| 1 | RK software page, rkgamingstore.com / rk-gaming.com | `RK_Keyboard_Software_Setup_V4.5_20240718.exe` | 47 069 946 | `e54e0177f94234c8ed428d21596b2a2c005352f23e74934552547003db1f94ee` |
| 2 | RK software page, rkgamingstore.com / rk-gaming.com | `RK_Keyboard_Software_Setup_V4.6_20250617.exe` | 74 062 676 | `d0640f292318b79c167a0328724e78483c8d591aa875ef4c5e6f4a0192aaefa6` |
| 3 | RK web configurator download, rk-gaming.com | `rkgaming_20260608_113243_4681.exe` | 34 566 514 | `006d4a18c27e547f449b75555ba22d033fe801eec3f393764da96b1e41b7b901` |
| 4 | Epomaker driver page, epomaker.com | `EPOMAKER_setup_2.1.92.zip` | 80 148 859 | `33199f62498ba9d671443d3defb2df5801bf31447bd1cd332e6ad22aff7bd84d` |
| 5 | Epomaker driver page, epomaker.com | `EPOMAKER_v4_setup_3.2.31_WIN2026109.zip` | 107 462 420 | `ece9d2b05d5441bdb9deb33bc7969940182f7fd3651037a617874c1f4110331f` |
| 6 | Ajazz download page, a-jazz.com / ajazzstore.com | `AJAZZ_AK820_Pro_Triple_mode_0.85inch_Screen_RGB_V1.0.0.5.zip` | 28 335 390 | `98da8b9c801d413c1e84c4e08a2186922c1c297b9a173148123903b3867b8cf5` |
| 7 | Weikav software page, weikav.com (saved: `weikav\_software_page.html`) | `weikav_wk68.bin` | 2 431 119 | `94ae1d82fe135b1957db5fcb97a6ab0593bff74a4f145d1dbcad17d9618dc378` |
| 8 | Weikav software page, weikav.com | `weikav_wk75.bin` | 2 600 382 | `54dbff8f02d65efc00d79b353bd0d4e6e939b39de855f8a5f1d8e706d9a79688` |
| 9 | Weikav software page, weikav.com | `weikav_d75.bin` | 68 304 050 | `796af88af0c773424a1fe8055a195cc75869dbf95ad5ebe8bc41b110b97d382d` |
| 10 | Weikav software page, weikav.com | `weikav_sugar65.bin` | 67 008 948 | `28cd296c96010c2aa81045b6e1415f6b6de6d67fd2eb9911af5861154e50b039` |

Extract note: `epomaker\_iot_driver_devicetable.txt` (19 558 bytes,
SHA-256 `283306c7e1bb5686cd0df4fa4ba3647c5fb58f673bb55d790a85d615799a2637`) is an extract
of the device table embedded as plain-text structs in `EPOMAKER_setup_2.1.92.zip` →
`resources\app\iot_driver.exe` (see Software families). Weikav `weikav_sugar65.bin` is an
Electron builder archive; its JavaScript payload is unpacked at `weikav\x_sugar65_asar\`.

### Open-source projects consulted

| Project | Licence | Used for |
| --- | --- | --- |
| (none new in this run — see [`oem-keyboards.md`](oem-keyboards.md) and [`rongyuan.md`](rongyuan.md) for the projects behind the known families) | — | — |

## Software families

### Royal Kludge: one program, two versions

- `RK_Keyboard_Software_Setup_V4.5_20240718.exe` and `..._V4.6_20250617.exe` unpack to the
  identical file set: `DeviceDriver.exe`, `InitSetup.dll`, `Cfg.ini`, `Dev\<pid>\KB.ini`,
  `skins\`, `Text\`, `Cartoon\`, `font\`. `Cfg.ini` differs only in `Ver=0x405` vs
  `Ver=0x406` and the id list; the v4.6 ini/Dev tree is a strict superset (+45 pids,
  `01d9`–`024a`).
- The schema (`VID=`, `PID=` list, `DevName<n>=pid,name`, per-device `KB.ini` with
  `[OPT]`/`[KEY]` sections, `LedOpt<n>=` effect rows) is the **same OEM engine family** as
  the `OemDrv.exe` programs documented for Aula/MCHOSE (g5kb/by-relay) and Redragon
  (`oem-chipsets.md` §Vendor software): an MFC shell whose whole per-model behaviour lives
  in the INI data. The RK build names the executable `DeviceDriver.exe` and uses
  `appdir=RKKB`.
- The third RK download, `rkgaming_20260608_113243_4681.exe` (the "RK Gaming" web-driver
  installer), **could not be unpacked**: 7-Zip reports no archive, innoextract fails with
  "Unexpected setup data version: 6.3.0" (Inno Setup 6.3 record). Nothing was executed.
  Its protocol content, if any, is not established.

### Weikav: three different programs

| Program | Installer / bundle | Identity | Family |
| --- | --- | --- | --- |
| `OemDrv.exe` BYCOMBO4 engine | `weikav_wk68.bin` (`x_wk68`), `weikav_wk75.bin` (`x_wk75`) | `Cfg.ini` `Appdir=BYCOMBO4`, `Title=wk-65-75 keyboard` (`Ver=0x200`) / `Title=K75 Mechanical` (`Ver=0x201`) | the g5kb/by-relay program family (same engine as Aula and MCHOSE), with a `Fw=24` and a `Fw=26` data generation |
| Electron "L66 Series" app | `weikav_sugar65.bin` (`x_sugar65`, asar read as data) | `SupportDevice.db` names exactly one device, internal name **L66**, `routerID=StrikeSeries`; native HID via a bundled hidapi-based `hiddevice.node`; feature reports only | its own "Strike" stack (see Protocol families) |
| "D75 3M Series" installer | `weikav_d75.bin` (zip) → `D75_3M_Series_SETUP_20241202.exe` | inner SETUP **could not be unpacked** (7-Zip reports no archive; only the outer .bin is a zip) | not established |

The L66 updater ships firmware files for three other boards in
`Update\Keyboard\`: `GK8150` (`WB_8150_Column_GZ_2021_12_16_1023_FW.bin` — "WB" prefix,
i.e. a Westberry build), `MK61L` and `MK68M` (hex named `...-VID1EA7-PID9050-FW.hex`,
i.e. VID `1ea7`, Westberry's VID).

### Epomaker: one white-label program, two generations

Both Epomaker packages unpack (the two Inno Setup EXE installers in
`x_epo_2192_app`/`x_epo_v43231_app` did **not** unpack; the zip versions did) to an
Electron shell whose brand identity is data: `CurrentCompany.json` states
`"currentCompany": "EPOMAKER"`, and `resources\app\company\company_EPOMAKER\` carries the
brand assets plus `dev\<chip>_<model-code>_<variant>.png` images for 76 devices. The Akko
/ MonsGeek driver is literally the same program (already noted in
[`oem-keyboards.md`](oem-keyboards.md)); only the `company\` folder differs.

- **"EPOMAKER Driver" 2.1.92** (`EPOMAKER_setup_2.1.92.zip` → `x_epo_2192_nsis_app`):
  `resources\app\iot_driver.exe`, a native HID service that embeds its device table as
  plain-text structs — **that file is the origin of the `_iot_driver_devicetable.txt`
  extract** (205 rows of `{ vid, pid, usage, usage_page, interface_number[, dongle_common|
  ble] }`). The frontend bundle `dist\static\js\main_c38c7efc.js` (17.5 MB) holds the full
  id → model records: 2518 records over 84 ids, each
  `{id, vid, pid, usage, usagePage, name:"<chip>_<code>", displayName:"<model>",
  support_onboard, type, featureReportByteLength:65, company, layout, fnLayer, layer}`.
- **"EPOMAKER Driver v4" 3.2.31** (`EPOMAKER_v4_setup_3.2.31_WIN2026109.zip` →
  `x_epo_v43231_nsis_app`): `iot_driver.exe` is replaced by a Rust service set in
  `resources\app\iot_manager\` (`iot_manager_rs.exe`, `common_hid_rs.exe`,
  `keyboard_monitor_service.exe`, `rhythm_service.exe`, `screen_capture_service.exe`,
  `system_info_hid_rs.exe`, with HidSharp and LibreHardwareMonitor for battery, screen and
  music features). The device table moved into the frontend
  (`dist\js\index.e985458e.js`, 1313 records) and adds ~85 ids on new vendor ids
  (`39ab`, `391d`, `38a9`, `379a`, `54ab`, `2ea8`, `3299`, `3121`, `3984`, `38ee`, `14a5`,
  `145f`, `0db0`, plus further `3151:5xxx` and `374a:a2xx/a3xx` rows).

## Device tables

### Royal Kludge — the `rk` family (`DeviceDriver.exe`, VID `258a`)

Both RK installers unpack to the same program: `DeviceDriver.exe`, `InitSetup.dll`,
`Cfg.ini` and one `Dev\<pid>\KB.ini` per model (plus `skins`, `Text`, `Cartoon`, `font`
resources). `Cfg.ini` states `VID=0x258A` and names every model in `DevName<n>=<pid>,<name>`
lines; `Ver=0x405` (v4.5, 147 pid folders) and `Ver=0x406` (v4.6, 195 pid folders). v4.6
adds the ids `01d9`–`024a` (the 2024–2025 models: S70/M65/M70, R98Pro, X87/A70/A72, T75,
L75/L98, F99, G98, S98 variants). The table below is from v4.6; "id" is the model id from
`Psd=` where that key exists (last two bytes), "gen" is the `Fw=` value, and flags
`R` = `CmdReset=1` (the program exposes a factory-reset command for this model — a driver
must never send it), `P12`/`P30` = `PackageTime`, `A55` = `AccessInter=55`, `Ts47` =
`TsOffset=47`. "–" = key absent from that model's `KB.ini`.

| PID | Model (Cfg.ini `DevName`) | id | Gen | Flags |
| --- | --- | --- | --- | --- |
| 002a | RK100 Keyboard | – | – | |
| 0048 | RK-68Plus | – | – | |
| 0049 | RK-G68 Keyboard | – | – | |
| 004a | RK61RGB Wired Keyboard | – | – | |
| 004b | RK100RGB Wireless Keyboard | – | – | |
| 004c | RK87RGB Keyboard | – | – | |
| 004d | RK71RGB Wired Keyboard | – | – | |
| 004e | RK71 Keyboard (single colour) | – | – | |
| 004f | G87RGB Wired Keyboard | – | – | |
| 0052 | G68 Keyboard | – | – | |
| 0053 | RK960 Keyboard | – | – | |
| 0054 | RK987 Single Color | – | – | |
| 0055 | RK-61 Keyboard | – | – | |
| 0056 | RK100RGB Keyboard | – | – | |
| 0057 | RK857 Single | – | – | |
| 0058 | RK SINK104 Keyboard | – | – | |
| 0059 | RK84RGB Keyboard | – | – | |
| 005a | RK71RGB Keyboard | – | – | |
| 005b | RK987RGB | – | – | |
| 005c | RK-G68RGB-UK Keyboard | – | – | |
| 005d | RK857 Keyboard | – | – | |
| 005e | RK68RGB Bluetooth Dual Mode | – | – | |
| 0060 | RK61 Keyboard | – | – | |
| 0064 | RK68RGB Wired Keyboard | – | – | |
| 0065 | RK61RGB ISO Return Keyboard | – | – | |
| 0066 | RK61ISO Return Keyboard | – | – | |
| 0067 | RK100PRO Keyboard | – | – | |
| 0068 | RK987RGB Wired Keyboard | – | – | |
| 0069 | RK71RGB Wireless | – | – | |
| 006a | RK71 Bluetooth Dual Mode | – | – | |
| 006b | RK87(882) Keyboard | – | – | |
| 006f | RK68Plus Keyboard | – | – | |
| 0070 | RK98 RGB Keyboard | – | – | |
| 0074 | RK87(882) Wired Keyboard | – | – | |
| 0075 | G68RGB ISO Return Keyboard | – | – | |
| 0078 | RK87 Keyboard | – | – | |
| 0079 | RK68Pro Keyboard | – | – | |
| 007a | RK61 RGB Bluetooth Dual Mode | – | – | |
| 007b | RK896 Keyboard | – | – | |
| 007c | RK87T RGB Wired Keyboard | – | – | |
| 007d | G87RGB Wired Keyboard | – | – | |
| 0089 | RK96 RGB Keyboard | – | – | |
| 008b | RK68 Bluetooth Dual Mode | – | – | |
| 008c | RK61RGB ISO Return Wired | – | – | |
| 008e | RK68 a switch Keyboard | – | – | |
| 008f | RK920RGB Keyboard | – | – | |
| 0093 | RK104 RGB three-mode | – | – | |
| 0094 | RK104 RGB Wired | – | – | |
| 009c | RK89RGB Keyboard | – | – | |
| 009e | RK92RGB N Keyboard | – | – | |
| 00a1 | RK932RGB Keyboard | – | – | |
| 00a2 | 68RGB Wired Keyboard | – | – | |
| 00a4 | RK96 Keyboard | – | – | |
| 00a5 | RK71RGB N Keyboard | – | – | |
| 00a6 | RK932 Keyboard | – | – | |
| 00a9 | RK68ISO Return Keyboard | – | – | |
| 00aa | RK750-100RGB Keyboard | – | – | |
| 00b3 | RK98Wired-100KRGB Keyboard | – | – | |
| 00b4 | RK937RGB Wired Keyboard | – | – | |
| 00b5 | RK71RGB N BT Keyboard | – | – | |
| 00b8 | RK61 Bluetooth Dual Mode | – | – | |
| 00c0 | RK857 Single | – | – | |
| 00c1 | RK98-100KRGB N Keyboard | – | – | |
| 00c3 | K87RGB N Keyboard | – | – | |
| 00c4 | RK87RGB N Wired Keyboard | – | – | |
| 00c5 | RK-S108RGB | – | – | |
| 00c6 | RK858 61 Keyboard | – | – | |
| 00c7 | RK61RGB N Wired Keyboard | – | – | |
| 00c8 | RK84N RGB Keyboard | – | – | |
| 00c9 | RK61 N RGB Bluetooth Dual Mode | – | – | |
| 00cd | RK89 Keyboard | – | – | |
| 00d6 | RK Round RGB Keyboard | – | – | |
| 00d7 | RK SPLIT70 three-mode | – | – | |
| 00d8 | RK98Wired-100K N RGB Keyboard | – | – | |
| 00da | RK68plus RGB N Keyboard | – | – | |
| 00de | RK883RGB N Wired Keyboard | – | – | |
| 00e0 | RK100RGB N Keyboard | – | – | |
| 00e1 | RK61RGB N Keyboard | – | – | |
| 00e7 | RKG68RGB N Keyboard | – | – | |
| 00ea | RK71RGB N Wired Keyboard | – | – | |
| 00ec | RK61RGB N ISO Return Keyboard | – | – | |
| 00ed | RK61 N RGB Bluetooth Dual Mode | – | – | |
| 00ef | RK-H87RGB Keyboard | – | – | |
| 00f2 | RK87RGB ISO Return Keyboard | – | – | |
| 00f3 | RK84Pro N RGB Keyboard | – | – | |
| 00f4 | RK84 RGB ISO Return Keyboard | – | – | |
| 00f6 | RK-R87RGB Wired Keyboard | – | – | |
| 00f7 | RK-R87 Wired Keyboard | – | – | |
| 00f8 | RK61plus RGB Keyboard | – | – | |
| 00f9 | RK987RGB N Keyboard | – | – | |
| 00ff | RK68RGB N Bluetooth Dual Mode | – | – | |
| 0102 | RK-H81RGB | `0001` | 1 | |
| 0103 | RK68 N ISO Return Keyboard Bluetooth | – | – | |
| 0106 | RK-S87 RGB Keyboard | – | – | |
| 010a | RK68RGB N Wired Keyboard | – | – | |
| 010d | RK84RGB N Wired Keyboard | – | – | |
| 010f | RK-S87 RGB Wired Keyboard | – | – | |
| 011c | RK-R104 Single | – | – | |
| 011e | RK-R104 RGB | – | – | |
| 0120 | R87RGB | `0011` | 1 | |
| 0129 | RK-R87S | – | – | |
| 013a | RKG68 RGB N Wired Keyboard | – | – | |
| 013e | RK-H81RGB N | `003e` | 1 | |
| 0143 | R98-RGB2.0 | `0053` | 1 | |
| 0147 | RK-M75 | `0005` | 1 | |
| 014a | RK-R65RGB | `006e` | 1 | |
| 014c | RK-G98 | `0071` | 1 | |
| 014d | RK868RGB Wired keyboard | – | – | |
| 014e | RK-F68 | – | – | |
| 014f | RK932RGB | – | – | |
| 0151 | R75RGB | `007f` | 1 | |
| 015b | RK-R75 | – | 0 | |
| 015d | R98 Single Color Wired | – | – | |
| 015e | R75RGB wired | `0000` | 1 | Psd `a,0,0,0,0,0` |
| 0163 | RK-M75RGB New layout | `00a7` | 1 | |
| 0166 | RK-G98 Single three-mode | – | – | |
| 0167 | R98 Single three-mode | – | – | |
| 0169 | RK-S75RGB | `00b1` | 1 | |
| 0171 | RK-H81RGB-N | `00b9` | 1 | |
| 0172 | RK-R65RGB Wired Keyboard | `006e` | 1 | |
| 0173 | RK98RGB ISO Keyboard | – | – | |
| 0174 | RK S98RGB | `0003` | 1 | P12 |
| 0175 | RK-M75 ISO Return Keyboard | `0004` | 1 | |
| 0176 | Sink87G | – | – | |
| 0177 | RK-R104 | – | – | |
| 017e | RK-R75 ISO Return Keyboard | `0133` | 1 | |
| 017f | RK-R75RGB Single mode | – | – | |
| 0183 | RK 61 | – | – | |
| 0184 | RK-R65RGB Single mode | – | – | |
| 0187 | RK N80 | `000c` | 1 | P12 |
| 0193 | RK S85 | `000f` | 1 | P12 |
| 019f | R87PRO | `0156` | 1 | |
| 01a2 | RK M87 | `002a` | 1 | P12 |
| 01ab | RK61plus ISO Return Keyboard | – | – | |
| 01ac | RK-M75N ISO Return Keyboard | `001e` | 1 | |
| 01ad | R65RGB ISO Keyboard | `012f` | 1 | |
| 01af | RK-S98RGB-New | `0023` | 1 | P12 |
| 01b8 | RK N99 | `0029` | 1 | P12 |
| 01be | R87PRO | `0180` | 1 | |
| 01bf | RK-S98RGB ISO Return Keyboard | `002c` | 1 | P12 |
| 01c4 | RK96 ISO Return Keyboard | – | – | |
| 01c5 | RK-R87 ISO Return Keyboard | – | – | |
| 01c6 | RK F75 three-mode (older build) | `0199` | 1 | |
| 01cb | R87PRO | `0004` | 2 | |
| 01d0 | RK F75 three-mode | `0006` | 2 | |
| 01d2 | RK F75 Wired | `01cc` | 1 | |
| 01d6 | RK M87 ISO Return Keyboard | `0039` | 1 | P12 |
| 01d9 | RK-S70 DE Keyboard | – | – | |
| 01dc | RK-R87 Wired Keyboard | – | – | |
| 01de | RK F75 Wired | `0006` | 2 | |
| 01e3 | RK-R87 Wired Keyboard | – | – | |
| 01e5 | RK L75 three-mode | `01fc` | 1 | R |
| 01f4 | RK T75 | `0015` | 2 | DebounceHW=0,4 |
| 01f5 | RK M87 Keyboard | `0049` | 1 | P12 |
| 01f7 | RK-R65 Keyboard | `0226` | 1 | |
| 01fa | RK S85 ISO Return Keyboard | `004c` | 1 | P12 |
| 01fb | RK L98 three-mode | `004e` | 1 | |
| 01fc | RK-R75 Keyboard | `0301` | 1 | R |
| 01fd | M65 | `0305` | 1 | R |
| 01fe | M70 | `0306` | 1 | R |
| 01ff | RK987RGB 2.4G N Keyboard | – | – | |
| 0200 | R98Pro Keyboard | `030f` | 1 | R |
| 0201 | RK L75 Keyboard | `0311` | 1 | R |
| 0202 | RK M65 Keyboard | `0316` | 1 | R |
| 0203 | RK M70 Keyboard | `031c` | 1 | R |
| 0207 | X87 Keyboard | `0021` | 2 | P30, Ts47, DebounceHW=0,4 |
| 020b | RK X87 Keyboard | – | – | |
| 020c | R98Pro Keyboard | `0022` | 2 | R, A55 |
| 020f | RK A70 Keyboard | `0056` | 1 | Ts47, R |
| 0210 | R98Pro Keyboard | `0020` | 2 | R |
| 0211 | RK M100 Keyboard | `0060` | 1 | P12 |
| 0214 | RK S108 Keyboard | – | – | |
| 0215 | R98Pro DE Keyboard | `0022` | 2 | R, A55 |
| 0216 | RK A72 Keyboard | `0025` | 2 | P30, DebounceHW=0,4 |
| 0218 | RK F99 | `0341` | 1 | R |
| 0220 | RK-S70 Keyboard | – | – | |
| 0222 | R98Pro FR Keyboard | `0022` | 2 | R, A55 |
| 0223 | RK-S98 TH Keyboard | `006d` | 1 | P12 |
| 0224 | RK-S98 DE Keyboard | `006e` | 1 | P12 |
| 0225 | R98Pro Keyboard | `0022` | 2 | R, A55 |
| 0227 | RK M70 FR Keyboard | `0352` | 1 | R |
| 0228 | RK M70 DE Keyboard | `0353` | 1 | R |
| 0229 | RK-S70 FR Keyboard | – | – | |
| 022b | RK-S98 ES Keyboard | `0072` | 1 | P12 |
| 022c | RK M65 FR Keyboard | `0354` | 1 | R |
| 022d | RK M65 DE Keyboard | `0355` | 1 | R |
| 022f | RK-S98 Keyboard | `0073` | 1 | P12 |
| 0230 | RK-S98 RU Keyboard | `0074` | 1 | P12 |
| 023d | RK G98 Keyboard | – | – | |
| 023e | RK100 Keyboard | – | – | |
| 023f | RK-S98 Keyboard | `0077` | 1 | P12 |
| 0240 | RK-S98 Keyboard | `0078` | 1 | P12 |
| 0241 | RK-S98 FR Keyboard | `0079` | 1 | P12 |
| 0249 | RK L75 RU Keyboard | `0395` | 1 | R |
| 024a | RK L75 TH Keyboard | `0396` | 1 | R |

Reading of the table (inferred, except where quoted):

- Wired / dongle / Bluetooth variants of one model are separate pids and often share one
  model id: RK F75 three-mode `01d0` and RK F75 Wired `01de` both carry `Psd=…,0,6`
  (gen 2), the R98Pro family `020c/0215/0222/0225` all carry `0022`, M65/M70/L75/R98Pro
  wired builds carry the `03xx` id block. A driver must therefore treat the model id, not
  the pid, as the protocol identity.
- The `Psd=` first byte takes `3` (formats like `3,0,0,0,<hi>,<lo>` — the same six-byte
  shape the by-relay family uses), `6` (all `00xx` ids with `PackageTime=12`), and
  `a`/`A` (every gen-2 row). Its meaning is not stated in the files.
- Gen 0 (`Fw=0`, `015b` RK-R75) exists once; gen 1 covers everything from `002a` to
  `024a`; gen 2 (`Fw=2`) covers exactly `01cb` R87PRO, `01d0`/`01de` RK F75, `01f4` T75,
  `0207` X87, `020c/0210/0215/0222/0225` R98Pro and `0216` A72 — all 2024–2025 boards.
  Gen-2 rows use `LightHW=0,5,10,15,20` brightness steps and drop `PackageTime=12`
  (two keep `P30`), while gen-1 RGB rows use `LightHW=0,4,8,12,16,20`.
- `CmdReset=1` marks the models whose UI exposes a factory-reset command: L75 three-mode
  `01e5`, the whole M65/M70/L75/R98Pro/F99 `03xx` wired block, A70 `020f`, the Fw-2
  R98Pro rows and L75 RU/TH `0249/024a`. No other KB.ini key names a dangerous command.

### Weikav

| Model | Program | USB ids | Protocol family |
| --- | --- | --- | --- |
| Weikav WK68 | OemDrv wk68 | cable `258a:019d`, dongle `258a:0150`; slot model id `0038` (`Psd=6,0,0,0,0,38`, `Fw=26`) | by-fw26 (BYCOMBO, `Appdir=BYCOMBO4`) |
| Weikav WK75 (new build) | OemDrv wk68 | same ids; slot model id `003a` (`Psd=6,0,0,0,0,3a`, `Fw=26`) | by-fw26 |
| Weikav "65" | OemDrv wk68 | `258a:010c` + dongle `3554:fa09`; slot model id `01ca` (`Psd=3,0,0,0,1,ca`, `Fw=24`) | by-relay (hardware-checked family) |
| Weikav K75 | OemDrv wk75 | `258a:010c` + dongle `3554:fa09`; model id `0061` (`Psd=3,0,0,0,0,61`, `Fw=24`) | by-relay (hardware-checked family) |
| Weikav Sugar65 (internal name **L66**) | Electron L66 Series | wired `05ac:024f`; `set` channel usage page `ff01` usage `0x01`, `get` channel `ff00:0001` (from `SupportDevice.db`) | Weikav "Strike" stack, not one of the known families |
| Weikav D75 | 3M Series installer | not established (installer did not unpack) | — |

Stated by the data:

- The wk68 program carries all three slots in one installer; the `Fw=26` slots state the
  same onboard effect table as the `Fw=24` slot (below), `LightHW=1,5,10,15,20`,
  `LedMask=0x22020` (`0x22120` on the Fw-24 slot), `KbLayout=0`, and each slot ships
  `Cartoon\*_unit.txt` (breath, fixon, flower, rotate, stream, wheel) and `ET\*.txt`
  (audiobar, flower, happy, stream_h) — host-rendered per-key effect unit tables.
- Onboard effect ids, identical for `Fw=24` and `Fw=26` (7-column `LedOpt<n>`:
  `idx, hw id, speed, brightness, direct, random, colour`): `1, 3, 2, 19, 15, 13, 20, 16,
  18, 5, 7, 17, 12, 8, 28, 30, 14, 29`, custom slot `21`. This is the BYCOMBO effect-id
  space already used by the g5kb family.
- The Sugar65 `SupportDevice.db` row states: `battery=False` (no battery command in this
  stack), `layerMaxNumber=3`, firmware update via an external `.exe` loader. `05ac:024f`
  is Apple's USB id, reused here exactly as it is reused by MCHOSE/Keychron-class boards
  elsewhere; the family is distinguishable only by the usage pages, so enumeration must
  match the collection, not just the id.

### Ajazz

One installer studied: `AJAZZ_AK820_Pro_Triple_mode_..._V1.0.0.5.zip` →
`DeviceDriver.exe` + `config.xml` + `layouts\rgb-keyboard.xml` + `language\*.lan` — the
**sonix04** program family (`DeviceDriver.exe` + `config.xml` + `device\` + `layouts\`,
as indexed in [`oem-keyboards.md`](oem-keyboards.md)).

| Model | USB ids (from `config.xml`) | Transport hints |
| --- | --- | --- |
| AJAZZ AK820 Pro, USB wired | `0c45:8009` and `0c45:800a`, interface `MI_00` | Sonix SN32 (`sonix04` family; `800a` is the same id the Aula F75 Max class uses) |
| AJAZZ AK820 Pro, 2.4 GHz dongle | `0c45:fdfd`, interface `MI_03` | not established (see Protocol families) |

Stated by the data files:

- `layouts\rgb-keyboard.xml`: 22 × 6 key matrix, 81 key items with HID usage codes and
  `light_index` 1–121, `default_mode="11"`, brightness 0–5 (`brightness_max=5`), speed
  0–5, `cmd_delaytime=35` ms between commands, 128 × 128 screen with a 256-byte gif
  header and ≤140 frames (the 0.85" screen from the product name), macro, user and custom
  per-key lighting, music mode, Fn layer, sleep time and key respond-time settings.
- `language\1033.lan` names the lighting modes: Rainbow, Reverse Rainbow, Spectrum Cycle,
  Ambilight, Starlight, Dynamic Breathing, Rainbow Wave, Gravitational Wave, Turn Off
  Lighting (plus "Real-time Lighting" = host-rendered per-key). Mode numbering is in the
  program, not the data; the family's mode table in
  [`oem-chipsets.md`](oem-chipsets.md) applies.
- `language\1033.lan` also states: "keyboard settings are not supported in Bluetooth mode"
  — the AK820 Pro exposes no Bluetooth configuration id at all.
- Report ids, lengths and opcodes: not stated in any data file; the wired protocol is the
  documented Sonix stock packet protocol of the sonix04 family.

### Epomaker — the shared Rongyuan driver table, now named per id

The 2.1.92 bundle names every id. Representative Epomaker-branded models per id
(full lists for every brand are in `main_c38c7efc.js`; `boot` = usage `01:06` interface 0,
`ffff` = `ffff:0002` interface 2, `BLE` = usage `0x202` on `ff55`/`ff66`, interface −1):

| VID:PID | Coll. | Representative models (displayName) |
| --- | --- | --- |
| `0461:4002` | boot | ~100 BT-era boards: TH100, EP84, EP68, Eclair 75, TH80, TH66, TH68, K87, MK87 V2, MOD007S, MOD006/008, LK67, IK75 (Feker), Akko 5108B/5087B/3098B/3084B |
| `0461:4003` | boot | ~120: 5075S/5075B Plus/5087B Plus family, 3068B Plus, MOD007 flex, ACR Pro68/75, G98, Royal Axe R87/Y68, TH-21, TH96 WAP, YZI108, NJ80, KiiBoom 81 |
| `05ac:024f` | boot | ~70: PC75B Plus+, PC98B Plus+, AG75W, SK5/SK6, TK68, K980, DAGK6068, Maxfit87/108, FL680/FL750/FL980, CMK98, AK816, MK68 |
| `0738:0a12`, `0738:bc11` | boot | Mad Catz S.T.R.I.K.E. 11 |
| `0c45:7044` | `fff3` | k68-group boards: HF68, VOYAGER68, LP87, Elite, Elite Pro, EK384/387W, VX6 (new family lead, see Protocol families) |
| `117f:4002`, `117f:4003` | boot | UP-MKGA75-A / -J |
| `25a7:2301` | boot | MonsGeek MG75W, MG108W, 3098RF, 3087RF, 3108RF (bk100 group) |
| `25a7:2420` | boot | ~110 Akko-class boards (5075B Plus family, ACR Alice+, G98, T98, C108, K9 Pro …) |
| `25a7:2422` | ffff | **YC400 generation**: D98, A84, Y87/Y98, P98, NJ68/NJ80 AP, DK67Pro, KM250, Royal Axe R87/Y68, K401T/K403T (R100/R108) |
| `25aa:2005-2008`, `25aa:4005-4008` | ffff | 18 further ids (2008/4008 flagged shared dongles) |
| `3151:4002` | boot | Akko 3098B, EP87, K84, CK88BT, MOD003/004, ROGUE, FK2102T, GT-6 |
| `3151:4003` | ffff | ~70: MonsGeek M1, MG108, MOD007 V2, TOP75, D84, EP108, 5075S/5087S family, ACR Pro75, AMICIS65, SPR75, Neon75, Noir Z1/Z2, KiiBoom 81 |
| `3151:4007` | ffff | YC400 generation (same group as `25a7:2422`) |
| `3151:4010` | ffff | ~200 (yc500/yc3121 mix): **TH80, TH80 SE, TH80 ISO**, RT100, EP64/EP84/EP84 PLUS, M1/M1 Pro, A75, X75/X76, TK75/TK96, Veil80, NJ68/NJ80/NJ81, MAXFIT67/81, MK84, GK S68Plus, K980, 5075S/5087S family, MG75/MG108, Shadow-X, B67, HF67, AQUA67 |
| `3151:4011` | ffff | mixed generations: AO98, AGK75, LUMINKEY98, 5075B Plus-S (yc3121 8 K HE) together with yc500 dongle models |
| `3151:4017` | ffff | MK870 PRO, MK PAD, VGN211, VGN811, AK600 Min/Max |
| `3151:4018` | ffff | **F75** (the Epomaker × Aula F75 co-brand, `yc500_f75_dm_single`), FD98P, KC68, K84, GX968/GX987, NT61, EP21/EP68, YZ68, K75RGB, MK3108 |
| `3151:401b`, `401e`, `4021`, `4022` | ffff | **YC3016A generation**: COLA98, FD98T, FG75/FG98, K431T/432T/433T, KGU-501, S100, V82, Hola98Pro, Airkey108, 5075B White, 3098B White, MK-791 |
| `3151:4026`, `4027`, `402a`, `402d`, `4031` | ffff | mice (pan1080/pan1076): AJAZZ AJ179/AJ159 APEX, KYSONA Mars/Uranus, Cosmic Byte ATLAS, Valkyrie M1, IFYOO, Tanto |
| `3151:402f` | ffff | MONO 8888 |
| `3151:4035`, `4038` | ffff | **yc3121 hall/HE 8 K generation**: MOD007B HE/ISO HE/V3 HE, M1W HE/ISO HE, 5075B HE, MG75B HE, MG75S HES, RT80, RT01, Titan 60, AGK75, K260–K266 Ditto HE / Magneton, TOP75 Magnetic, G87-HE, MK620 |
| `3151:403a`, `5008`, `5031`, `5032` | ffff | mice and one headset (ZH02) |
| `331a:5023` | ffff | SG8960 (hall) |
| `342d:e3e0-e3fd` | ffff/BLE | 36 rows: e3e0-e3e2, e3e6-e3e8, e3f5-e3f7, e3fb-e3fd ffff (shared dongles); e3e3-e3e5, e3f8-e3fa BLE |
| `374a:a205-a233` | ffff/BLE | 23 rows alternating ffff dongle / BLE |
| `3794:*` (18 rows), `347a:a301-a306`, `0687:012d`, `046a:012d/012f`, `2717:*`, `006f:fd10` | mixed | further shared-table rows; `046a:012f`, `25aa:2008`, `25aa:4008` and 16 `3151` ids flagged `dongle_common` |

v4.3.23 adds the ids listed under Software families (new vendor ids `39ab`, `391d`, `38a9`,
`379a`, `54ab`, `2ea8`, `3299`, `3121`, `3984`, `38ee`, `14a5`, `145f`, `0db0`); their model
lists are in `index.e985458e.js`.


## Protocol families

### Royal Kludge (`rk` family) — frame layout **not established**

The data files state no report ids, no report lengths and no opcode bytes anywhere
(`Cfg.ini`, all 195 `KB.ini`). What they do state:

- Two firmware generations, `Fw=1` and `Fw=2` (one `Fw=0`), with visibly different
  brightness scales (`LightHW=0,4,8,12,16,20` vs `0,5,10,15,20`), debounce defaults and
  package timing (`PackageTime=12` ms on gen-1 wireless rows, `30` ms on X87/A72; gen-2
  R98Pro rows instead state `AccessInter=55`). A driver for this family must branch on the
  model id, not the pid.
- Hardware LED effect ids for gen-2 boards from the `LedOpt<n>=` rows (columns per the
  ini's own comment: `hw id, has_speed, has_brightness, direction, random, colour count`),
  cross-checked with the GBK-encoded row comments:

  | hw id | Effect (comment translation) | UI row |
  | --- | --- | --- |
  | 1 | 常亮 static | 1 |
  | 2 | 呼吸 breathing | 2 |
  | 3 | 梦幻 dream | 3 |
  | 4 | 一触即发 one-touch trigger (reactive) | 4 |
  | 5–7 | (no comment) | 5–7 |
  | 8 | 繁星 starlight | 8 |
  | – (0) | 踏雪无痕 snow-trace, 左右扫描 left-right sweep: rendered by the host, hw id 0 | 9, 14 |
  | 9–12 | (no comment) | 10–13 |
  | 13 | 旋转风车 rotating pinwheel | 15 |
  | 14 | (no comment) | 16 |
  | 15 | 花开富贵 blooming | 17 |
  | 19 | 自定义 custom (stored user effect) | 18 |

  Gen-1 rows (e.g. `0174` RK S98RGB) carry hw id `0` in every row; whether the mode number
  is implicit (row index) or fetched another way is **not established**.
- Other stated per-model parameters: `SpeedParam=0x010500` (gen 1) / `0x030400` (gen 2),
  `LedMask`, `MusicMask=0x08` (music mode), `DefLedIndex=10`, `LayerNum=4` (gen 2),
  `DebounceUI/DebounceHW`, `ShowSleepTime=1`, `GaoshouKey` (game-key groups),
  `TsOffset=47` (X87 `0207`, A70 `020f`, A72 `0216`).
- Dangerous commands: only the `CmdReset=1` flag (factory reset) is stated, on the models
  flagged in the device table. No flash-save or bootloader entry is named in the data.
- Battery, polling-rate query, keep-alive: **not established** from the data files.
  The existing hypothesis in [`oem-chipsets.md`](oem-chipsets.md) §11 (Sinowealth
  feature-report channel on usage page `ff00`, as for the g5kb family) remains a
  hypothesis; a USB capture of any gen-1 and gen-2 board (descriptor plus one mode change)
  is needed before any driver work.

### Weikav

- **WK68 / WK75 / "65" (BYCOMBO program):** the transport is the g5kb/by-relay family
  already documented (`docs/protocols/aula.md`): 520-byte feature reports on `ff00:0001`
  for `Fw=24` cable builds, and for the dongle the 20-byte report `0x13` on `ff02:0002`.
  The `Fw=26` generation (cable `258a:019d`, dongle `258a:0150`) states the same effect
  ids and the same ini schema; whether its frame layout differs from `Fw=24` is **not
  established** from the data files. The by-fw26 row in the family index should gain the
  fact that both generations share one effect table and one ini schema.
- **Sugar65 / L66 (Electron "Strike" stack):** static reading of the asar gives:
  - Transport: HID **feature reports** through a bundled hidapi-based native module
    (`SetFeatureReport_Nolength(DeviceId, reportId, buf)`, `GetFeatureReport_Nolength`);
    writes go to the `ff01:0001` collection, reads to `ff00:0001` (per `SupportDevice.db`).
  - Report ids observed in the JavaScript: writes with report id **`0x1e`** (profile
    information; byte `0x4c` of the frame is the Win-Lock flag) and **`0x0a`** (profile
    read request: set `[2]=1`, write with id `0x0a`, then read back and iterate 256 bytes
    — a 256-byte profile block). Other command bytes are hidden behind the obfuscator and
    are **not established**.
  - `per-key RGB` and "sync program" (host-rendered) lighting exist (`SetLEDEffect`,
    `SendKeyMatrix2Device`, `SyncProgram` via a separate native module); the matrix length
    is read from the device (`KeyMatrixLength`). Frame layouts: not established.
  - Firmware update: `Strike6FWUpdate` opens the device (`FindDevice(usagepage, usage,
    vid, pid)`), sends feature reports to an "Intoloader" and launches an external updater
    executable — **dangerous; a driver must never touch this path**.
  - Battery: the device row states `battery=False` — this stack exposes no battery query.

### Ajazz

- Transport: the wired ids (`0c45:8009`, `0c45:800a`) speak the Sonix stock packet
  protocol already documented for the sonix04 family in
  [`oem-chipsets.md`](oem-chipsets.md); the AK820 Pro adds no new opcode data.
- The `0c45:fdfd` dongle on interface `MI_03` was not probed statically; whether it wraps
  the Sonix protocol the way the Aula `0c45:fefe` dongle wraps the hfd-aa one is
  **not established** — a passive descriptor capture of the dongle would settle it.

### Epomaker (rongyuan family ids, and the `F6 0A` wrapper)

- The `ffff:0002` interface-2 rows of the table above are the **rongyuan** family; the
  driver already matches them via `SHARED_TABLE_IDS`. This note adds what the family
  index lacked: per-id model names (table above) and three named command generations
  inside one id — `yc500` (TH80/RT100 era), `yc3121` 8 K hall (MOD007B HE era), `yc3016a`
  and `yc400` (2024–2025 boards) are served by the *same* PIDs (`3151:4010`, `4011`,
  `25a7:2422`, `3151:4021` …), so identity must come from the `8F` query, never the id.
  `3151:4011` alone mixes `yc500` and `yc3121` models.
- **`F6 0A` wrapper — which ids:** not stated byte-for-byte anywhere in the data. What the
  files do state: `iot_driver.exe`'s table flags exactly these ids `dongle_common = true`
  (the shared 2.4 GHz dongle rows, i.e. the rows a relay/wrapper would serve):
  `046a:012f`, `25aa:2008`, `25aa:4008`, `3151:4011`, `4014`, `4017`, `4021`, `4027`,
  `402d`, `4038`, `5006`, `5007`, `5008`, `5020`, `5026`, `502b`, `5031`, `5037`, `5038`,
  `342d:e3e0/e3e1/e3e2/e3e6/e3e7/e3e8/e3f5/e3f6/e3f7/e3fb/e3fc/e3fd`, `347a:a302`,
  `347a:a305`, `374a:a205/a217/a220/a223/a226/a229/a232`. Separately, `ble = true` flags
  Bluetooth vendor channels (`ff55:0202` / `ff66:0202`, interface −1) on `3151:4012`,
  `4013`, `401c`, `401d`, `401f`, `4020`, `4023`, `4024`, `4028`, `402c`, `4037`, `5004`,
  `5027`, `342d:e3e3-e3e5/e3f8-e3fa`, `347a:a303/a306`, `374a:a206/a207/a218/a221/a224/
  a227/a230/a233`, `0687:012d` — none of which the driver can open on Windows anyway.
  Consistent with [`rongyuan.md`](rongyuan.md): the wrapper concern is the
  `dongle_common` rows; the previously hardware-anchored examples (`3151:4010` TH80 Pro
  wired, `4013` BT) sit on rows this table lists as direct `ffff` and `BLE`
  respectively. Byte-level confirmation still needs a capture or the OpenRGB wrapper
  code path.
- New family lead from this table: **`0c45:7044`** (Sonix VID) carries a whole board group
  (`k68_*`: HF68, VOYAGER68, LP87, Elite, EK384 …) on usage page **`0xfff3`** — a vendor
  collection not described by any existing family note. Record for a future capture.
- Dangerous operations named by the bundle: firmware update always goes through the
  external loader service (`iot_driver.exe` / `iot_manager_rs.exe`), never plain reports;
  no flash/reset opcodes appear in any data file. The v4 `screen_capture_service.exe` /
  `rhythm_service.exe` features imply screen/music streaming channels exist on some
  models; their opcodes are **not established**.

## Confidence

"High" needs two independent sources; vendor files are one source even when several files
agree.

| Claim | Confidence | Why |
| --- | --- | --- |
| RK pid → model names, generations `Fw=0/1/2`, `Psd=` ids | High | The vendor's own v4.5 and v4.6 data agree; the ini schema matches the independently documented OemDrv engine (Redragon/Aula notes) |
| RK gen-2 board set (F75/T75/R98Pro/X87/A70/A72/R87PRO) | Medium-High | Single vendor source (v4.6 ini), but a clean, explicit `Fw=2` flag on every member |
| Weikav K75 `0061` / "65" `01ca` are by-relay boards | High | Vendor `Psd=3,…` rows + the family's hardware anchor and the model ids recorded independently in [`oem-keyboards.md`](oem-keyboards.md) |
| Weikav WK68/WK75 `Fw=26` slots share the `Fw=24` effect table | Medium | One vendor source; both slots state identical `LedOpt` rows |
| Sugar65 = L66, `05ac:024f`, `ff01:0001`/`ff00:0001` feature channels | Medium-High | `SupportDevice.db`, `HID.js` and `StrikeSeries.js` agree inside one vendor bundle; no second source |
| Sugar65 report ids `0x0a`/`0x1e` and 256-byte profile block | Medium | Read directly from the JavaScript call sites; obfuscated surroundings, no capture |
| Ajazz AK820 Pro ids `0c45:8009`/`800a` = sonix04 | High | Vendor `config.xml` + the family index (and its open-source base) list the same ids independently |
| `0c45:fdfd` AK820 Pro dongle protocol | Low | Not established; interface and vendor page unknown |
| Epomaker table lives in `iot_driver.exe` (2.1.92) / `index.e985458e.js` (v4) | High | The extract matches the embedded text; both bundles carry consistent id records |
| Epomaker per-id model names (2518 records, 84 ids) | High | Two independent bundle generations (2.1.92 and v4.3.23) overlap consistently |
| `F6 0A` applies to the `dongle_common` rows | Low | The flag is stated; the wrapper bytes are not — needs a capture or the OpenRGB wrapper path |
| RK frame hypothesis (Sinowealth `ff00` feature channel) | Low | Unchanged from [`oem-chipsets.md`](oem-chipsets.md) §11; no data-file evidence either way |
| `0c45:7044` `fff3` board group is its own family | Low | Single id row in one vendor table; descriptor capture needed |

## Implementation recommendation

- **Royal Kludge (`rk`)** — no driver yet; the frame is not established, so nothing may be
  listed beyond passive enumeration. Needed first: `lightsmith support enumerate` on any
  gen-1 and gen-2 board (usage page, report ids, lengths), then a read-only capture of one
  mode change and one battery poll. When implementing, branch on the `Psd` model id (not
  the pid), and never send anything on the `CmdReset=1` models. A data-driven protocol
  pack is the right shape once one capture exists per generation.
- **Weikav** — the K75/"65" by-relay rows are already covered by the existing by-relay
  battery pack and need nothing new. For by-fw26 (`258a:019d`/`258a:0150`, ids `0038`,
  `003a`), first enumerate passively; if the dongle exposes the same `ff02:0002`
  20-byte-report channel as `3554:fa09`, the read-only battery query may be tried with the
  model ids `38`/`3a` excluded from lighting until a key table exists. Sugar65 (L66):
  keep unsupported until its frames are established; any enumeration rule must match the
  `ff01:0001` collection, never the bare `05ac:024f` id. Never approach the
  `Strike6FWUpdate` loader path.
- **Ajazz (AK820 Pro)** — the wired ids are sonix04; the family's existing knowledge
  applies, but enable nothing until a descriptor check confirms the vendor collection and
  report lengths. The `0c45:fdfd` dongle is capture-first, and the capture must include
  which interface the vendor program opens (`MI_03`). The AK820 Pro's screen commands are
  out of scope.
- **Epomaker (rongyuan ids)** — `rongyuan_keyboard` already matches the `ffff:0002` rows;
  the safe extension is per-id metadata (the table above) plus the existing `8F`-gate.
  Because one id mixes command generations (`3151:4010`, `4011`), keep sending only the
  identify query and the LEDPARAM command. Boot-collection rows (`0461`, `05ac`, `0738`,
  `117f`, `25a7:2301/2420`) stay unmatched (Windows cannot open them). `dongle_common`
  rows stay out until the `F6 0A` wrapper is byte-confirmed. Record `0c45:7044`
  (`fff3`) as a future capture target; do not claim it.
- Nothing downloaded or extracted was committed; all facts above reference the vendor
  files by name and path under `D:\LightsmithRE\oem-a\`.
