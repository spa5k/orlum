# MCHOSE, Akko / MonsGeek, Attack Shark — OEM keyboard protocol notes

MCHOSE and the Akko / MonsGeek / Attack Shark group ship two entirely different OEM stacks.
MCHOSE boards run the **M HUB** stack: the G75 Pro / GX87 / K87 mechanical class (wired
`258a:010c`, dongle **`3554:fa09`**, K87 wired `05ac:024f`) is the SinoWealth **BYCOMBO /
"G5KB"** settings-blob family already documented from the AULA F75 in
[`aula.md`](aula.md) — the vendor app stores per-model settings blobs that end in the
`5A A5` signature — while the newer MCHOSE boards (Ace/Jet/GT hall series, G87 V2, G98 V2,
UT98, K99, G75 V2) use MCHOSE's own VID `3837` or `41e4` receivers and a "cizhou" frame
protocol with report id `0x4D`, a 7-byte header and an XOR checksum. The owner's anchor
receiver `3554:fa09` (20-byte `13 4a` battery frame on `ff02:0002`, 8-byte feature report 6
on `ff04:0002`) is M HUB's dongle for the whole G75 Pro / GX87 / K87 class: M HUB matches
`3554:fa09` on usage page **0xFF04** and names the keyboard behind the dongle from the
product string ("MCHOSE 2.4G Wireless-…"), and the battery frame is the one documented in
[`compx.md`](compx.md). Akko, MonsGeek and Attack Shark share **one byte-identical OEM
program** — the Rongyuan (容圆) "YZW" web/desktop driver (same bundle served from
`web.monsgeek.com`, `iotdriver.qmk.top`, the brand web drivers, and inside the Akko Cloud
Driver / MonsGeek Driver / Attack Shark Driver v4 Electron installers; Akko's and
MonsGeek's installers even ship an identical `akkoReleases.json` and `PawnIO_setup.exe`).
Its keyboards enumerate mostly on VID `3151` (older wired variants on `0461`, Mac-mode
variants on `05ac:024f`, some 2.4 GHz on `25a7`) and speak a 64-byte **feature-report**
protocol with two command-table generations whose opcodes collide, built on Yichip
YC300/YC500/YC3121 and Rongyuan-5088 / Panorama-pan1086 silicon. Implement first: the
Rongyuan LEDPARAM family (one pack covers Akko/MonsGeek/Attack Shark/Epomaker across
hundreds of boards, GPL/MIT reference code exists) and the MCHOSE anchor battery frame;
treat the G5KB and cizhou families as code drivers, and never write to a board whose
identity (`0x8F` model id or G5KB firmware password) has not been read first.

## Sources

Vendor software and web bundles (all static inspection only; nothing was executed; all
under `D:\LightsmithRE\oem-b\`; installers unpacked with 7-Zip, NSIS payloads only):

| Artifact | URL (official host) | Size (B) | SHA-256 |
| --- | --- | --- | --- |
| M HUB Desktop installer | `https://cdn.mchose.com.cn/MCHOSE_HUB_installer.zip` | 160 910 506 | `DFB0B3E86A8714BD7AAC9D0CEB4BA159DFC412EA59B78E22C483DE81723AA2E7` |
| M HUB web app shell | `https://www.mchose.com.cn/assets/main-BBxym8L7.js` | 10 929 | `98AE62E6D2A310ED8AD4DCA64AFDA84BE5BF8AC222B6D7F439BD34AEC9922683` |
| M HUB app main (protocol) | `https://www.mchose.com.cn/assets/main-BJ5gWLeC.js` | 6 311 502 | `3338ECADB4C8B976876B224DF313B3209DAFCB0D42C99F7A6C1E7CE2D3FBBBC3` |
| M HUB cizhou SDK (keyboard frames) | `https://www.mchose.com.cn/cizhou/CZ_SHARED_DATA/main.2c247b5e78bcb6c0ce1b.js` | 789 294 | `596C3EDECB15875ECBA979B1E912D0691BE6C070170E29AAF7C47D938582DFDD` |
| M HUB cizhou manifest | `https://www.mchose.com.cn/cizhou/CZ_SHARED_DATA/asset-manifest.json` | 4 055 | `5FFDD620BF23259046BB116DE7BEF067FCE355A0F3D01F514F3CFBD8072ACC47` |
| M HUB async chunks (HID4D) | `https://www.mchose.com.cn/cizhou/CZ_SHARED_DATA/async-chunks.890325ea8cec82a85753.js` | 117 193 | `E49A2A0EA02DA5D83A86FD547BBE7B86C3EFEDEBBDBE8FA8BAB8D4EC7F2E5CF4` |
| M HUB config loader | `https://cdn.mchose.com.cn/configCenter/config/globalLoader.js` | 32 780 | `90F5A1D4D0C524AFC83E201493C0D80976D40F6B91A6528D05A4F2A39B1A8C20` |
| M HUB per-model keymaps | `…/default-keys-{g75_v2,g87_v3,k87_v3,g98_v3}.js`, `…/layout-{g75_v2,g87_v3,k87_v3,g98_v3}.js` (8 files) | 246–9 841 each | see local copies (`mchose\mhub-js\`) |
| Akko Cloud Driver v4 (Win) | `https://file.akkogear.com/Akko_Cloud_v4_setup_372.2.46_WIN2026125.zip` | 89 889 156 | `908A6C6E557685FDFE6B360766682CC6C0BE7D8EC2F14EF6498D03A3ECB962A5` |
| Akko Cloud Driver legacy (Win) | `https://file.akkogear.com/Akko_Cloud_setup_370.1.54(WIN2025073).zip` | 126 769 662 | `D2775B7FC0A478DACEA3E0ABA6E836C0752D5EAC4D9E7FCAB78C6A06626F8C03` |
| MonsGeek Driver v4 (Win) | `https://files.monsgeek.com/MonsGeek_v4_setup_500.3.11_WIN2026125.zip` | 88 489 792 | `4B7260FD3B192EFC32A14D8B85FF6E643A263907F62A97910A1CE38EC99C5F82` |
| MonsGeek Cloud Driver legacy (Win) | `https://file.monsgeek.com/MonsGeek_Driver_500.1.113(WIN20250712).zip` | 91 535 439 | `E3EB6F93D1A698C7C24E411CAE8775F6EE0B37D9376AF9C0835DB2337CD794C1` |
| MonsGeek/Akko Rongyuan web driver | `https://web.monsgeek.com/static/js/main_a0d0dd2d.js` | 17 485 296 | `867926EF8E9977E29C3CC741CD7F9A43B653D046EB184C844A0328E64AA9F644` |
| Attack Shark Rongyuan web driver | `https://iotdriver.qmk.top/static/js/main_a9c2014d.js` | 27 100 238 | `81B78857A30D509A79C7A71A601E8E0B40891C1A884E46DCD43C495552087131` |
| Attack Shark driver core shell | `https://www.xvalleyinno.top/AttackShark/static/js/index-1e70e4b0.js` | 1 669 462 | `610565F0E25215DF8413165E6D360201EE18F0DBFAEE77757F0688493B39530E` |
| Attack Shark X85 software | `https://download.attackshark.pro/ATTACKSHARK/X85/ATTACKSHARKX85.zip` | 112 700 273 | `FF94AFF8DB038BA198B7E5E5812589C030628A779F88917902BDD3D476ACA824` |
| Attack Shark X85 software (rev 2) | `https://download.attackshark.pro/ATTACKSHARK/X85/ATTACKSHARKX85-1.zip` | 4 968 204 | `E14EF8D04E820F0F86C75F47001EA7F307DA3FC0EA25DD052CD6AB2E542C3CBC` |
| Attack Shark K86 software | `https://download.attackshark.pro/ATTACKSHARK/K86/ATTACKSHARKK86.zip` | 101 813 500 | `2FA62A26B987F0EB033F638FEF94B11A903AA3F1BEF727EB5676ED74D957EE30` |
| Attack Shark X65 HE software | `https://download.attackshark.pro/ATTACKSHARK/X65HE/ATTACKSHARKX65.zip` | 101 813 500 | `43A7474F33C8C27E0955DB7975B2333E8CDD982B97F707E93E33BCEA8D3902DF` |

Shared installer payload files (read directly from the unpacked NSIS payloads):
`PawnIO_setup.exe` (3 410 960 B, SHA-256 prefix `1F519A22E47187F70A13…`) is byte-identical
in the Akko v4, MonsGeek v4 and Attack Shark X85 v4 packages; `akkoReleases.json`
(3 469 B, SHA-256 prefix `9A3556270F1A6904…`) is byte-identical between the Akko v4 and
MonsGeek v4 packages and lists the desktop helper services (`iot_manager_rs.exe`,
`common_hid_rs.exe`, `keyboard_monitor_service.exe`, `rhythm_service.exe`,
`screen_capture_service.exe`, `system_info_hid_rs.exe`, HidSharp, LibreHardwareMonitor).

Open-source projects (facts only; licences checked via the GitHub API on 2026-12-13):

- Yuxis445/Open-Akko — https://github.com/Yuxis445/Open-Akko — **MIT**. Protocol tables for
  YC3121/YC500 boards on VID 0x3151 (usage page 0xFFFF, 64-byte feature reports, Bit7/Bit8
  checksums, full command map).
- sharkfin — https://github.com/dniminenn/sharkfin — **GPL-3.0-or-later**.
  `docs/PROTOCOL.md` and `docs/protocols.md`-style material: the two Rongyuan command
  families and their colliding opcodes, LED-flags-per-board evidence (`data/led-flags.json`,
  firmware-derived), transport quirks (0xFFFF:0002, 05ac:024f Mac-mode exception, Akko
  3098B `3151:4002` interface map, HE travel input stream), X85 revisions
  (ROYUAN `3151:502d`, SONIX `0c45:8006`), per-board write support (Attack Shark X65/X85
  families, MonsGeek FUN60/M1W rows).
- roziscoding/akko-5075-rgb — https://github.com/roziscoding/akko-5075-rgb — **MIT**.
  Akko 5075 (HE) byte-level LEDPARAM/SLEDPARAM layout, options-nibble semantics (preset
  palette 0–6, 0x07 rainbow, 0x08 custom RGB), buffered-reply discipline.
- echtzeit-solutions/monsgeek-akko-linux — https://github.com/echtzeit-solutions/monsgeek-akko-linux — **no licence file (facts only)**. MonsGeek M1 V5 HE `3151:5030`
  descriptors (interface 2 = 0xFFFF:0002, 64-byte feature reports, report id 0), interface
  map, LED response layout, unsolicited `05 xx` LED-change events, cross-brand VID table.
- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — `RoyuanKeyboardController/*` —
  `GPL-2.0-or-later` (Akko 3068B Plus / PC75B Plus `3151:4003`, Epomaker TH80 Pro
  `3151:4010/4011/4013`, Attack Shark K86 `3151:4015`; upstream table also cited in
  [`oem-chipsets.md`](oem-chipsets.md)). The kmiit OpenRGB fork commit `d431f884`
  (EpomakerController) documents the `F6 0A` wrapper variant with the
  `filler = 2^ceil(log2(sum)) − sum − 1` checksum — GPL-2.0-or-later.
- OpenRGB merge request !3198 "New device: Akko 5075B" — adds `5075B` modes/per-key custom
  to a Royuan-family controller.
- SonixQMK docs — https://sonixqmk.github.io/SonixDocs/ — Akko 3061S = SN32F248B; the
  original MonsGeek FUN60 is a known SonixQMK target (SN32 family). Facts only.
- HaloBattery — https://github.com/HeyOkay/HaloBattery — **GPL-3.0-or-later** (already the
  source of the MCHOSE `13 4a` 20-byte battery frame and the `41e4:2001/2004` receiver
  rows in [`compx.md`](compx.md); re-cited here as the cross-check for M HUB's `41e4`
  receivers).

Brand web properties: `mchose.com.cn` (M HUB web, official), `mchose.store` /
`maicong.cn` (official international/Chinese sites; `mchose.com` is Cloudflare-gated and
could not be fetched), `en.akkogear.com/download/` (official Akko downloads,
`file.akkogear.com`), `akkogear.eu`/`monsgeek.eu` download centres (official EU mirrors),
`monsgeek.com/download/` + `web.monsgeek.com` (official), `attackshark.com` +
`download.attackshark.pro` (official downloads), `attackshark.cn` (official Chinese site,
names `iotdriver.qmk.top` as its web driver host), `akko.rongyuan.tech` (Akko web driver
on the OEM's own domain — TLS certificate expired at fetch time, not downloaded), `getsharkfin.com` (sharkfin project site).

## Software families

| Brand | Program | Engine | Shared evidence |
| --- | --- | --- | --- |
| MCHOSE | M HUB Web (`mchose.com.cn`) + M HUB Desktop (Electron, NSIS 7z-SFX) | Vue app + "cizhou" HID SDK + per-model config chunks | one bundle drives all M HUB models; desktop payload `app-64.7z` reuses the same web runtime |
| Akko | Akko Cloud Driver v4 (372.x) and legacy Cloud Driver (370.x) | Rongyuan "YZW" Electron app | `company/company_akko/CONFIG.json` selects branding; `CurrentCompany.json` = "akko" |
| MonsGeek | MonsGeek Driver v4 (500.3.x) and legacy Cloud Driver (500.1.x) | same Rongyuan app | ships byte-identical `akkoReleases.json` and `PawnIO_setup.exe` with Akko v4; web driver bundle is the same app (`main_a0d0dd2d.js`) |
| Attack Shark | Attack Shark Driver v4 (3.2.x) + per-model legacy "SOFT" exes | same Rongyuan app (`main_a9c2014d.js` on `iotdriver.qmk.top`; desktop `app-32.7z`) | ships the same `PawnIO_setup.exe`; web driver HTML shell is byte-similar to `web.monsgeek.com` (same Rongyuan meta keywords); per-model legacy exes (K86/X65 "SOFT") are separate NSIS Electron payloads |
| (context) Epomaker, Hator, ikbc, NOPPOO, MEETION, Ajazz, DrunkDeer, Feker, Womier … | same Rongyuan driver under other brandings | same engine | sharkfin: "the same manufacturer builds boards sold as Epomaker, Akko, Hator, ikbc, NOPPOO and MEETION … a registry of more than five hundred" boards |

The Attack Shark K86 and X65 HE installers have equal size but different hashes (both
101 813 500 B): same NSIS/Electron skeleton, different branding payload. The K86/X65 legacy
"SOFT" exes are the older generation of the same OEM program family.

## Device tables

Receivers are shared across models; a dongle PID names a receiver, not a keyboard (M HUB
splits them by product string: `"MCHOSE 2.4G Wireless-<Model>"`,
`"2.4G Wireless Receiver-<Model>"`). Rongyuan-class boards sharing `0x4011/0x4015` are
told apart by the `0x8F` identify reply (model id), never by USB ids.

### MCHOSE (M HUB) — read from the M HUB bundle

| Device | VID:PID | Transport (usage page:usage) | Family | Source |
| --- | --- | --- | --- | --- |
| G75 Pro / GX87 (wired) | `258a:010c` | `ff00` vendor config | mchose-g5kb | M HUB matchers + model map (`268` + name "G75_Pro"/"GX87") |
| G75 Pro / GX87 / K87 (2.4 GHz dongle) | `3554:fa09` | `ff04` vendor (8-byte feature report 6) + `ff02` (20-byte battery frames) | mchose-g5kb + compx20 battery | M HUB matchers (`13652:64009` on `65284`); anchor layout |
| K87 (wired) | `05ac:024f` | `ff00`/`ff04` | mchose-g5kb | M HUB matchers (`1452:591` on `65280`/`65284`); model map `[591,64009]+"K87"` |
| G98 Pro / Z75-class wired | `258a:01b9`, `258a:01bb` | `ff00` | mchose-g5kb (assumed class) | M HUB matchers (`9610:[441,443]`) |
| K99 (wired) | `05ac:024f` | `ff00` | mchose-g5kb | M HUB model map `[591]+"K99"` |
| K99 V2 / X75 / X75 V2 / GX87 V2 / G98 (wired or dongle) | `258a:010c` / `3554:fa09` by product string | `ff00` wired | mchose-g5kb | M HUB model map (`[268,64009]` rows) |
| G75 V2 (wired) | `3837:3016` | `ff00` | mchose-g5kb-style blob (V2 generation) | M HUB matchers/model map (`14391:12310`) |
| G75 V2 / G87 / G87 V2 / G98 V2 (dongle) | `41e4:2001` | `ff04` | mchose-g5kb-style + compx20 battery | M HUB (`16868:8193` on `65284`); compx.md #378 battery |
| G87 / G98 V2 / UT98 (dongle, 0xFF00 class) | `41e4:2201`, `41e4:2203`, `41e4:2004` | `ff00` | mchose-cizhou | M HUB matchers (`16868:[8705,8707,8196]`) |
| G87 V2 (wired, "MCHOSE G87 V2 (1K)") | `41e4` (PID not isolated) | `ff00` | mchose-cizhou | M HUB product-string branch |
| Ace 60/68 series, Jet 75, GT 75, ZERO 75X, Mix 87 (hall boards) | `41e4:1001`, `41e4:1003`, `41e4:2201`, … | `ff00:0001` (boot-capable vendor collection) | mchose-cizhou | cizhou SDK device configs (`hidFilters usagePage:65280,usage:1,boot:true`; WebHID filter table `16868:4097/4099/8705/8707`) |
| Ace 60 / Ace 68 (firmware-update identity) | `41e4:2102`, `41e4:2104` | bootloader | — (never touch) | cizhou SDK `bootUpdateMode:"0x41E4_0x2102"` etc. |
| 3837-generation boards (G75 V2 wired etc., firmware-update identity) | `3837:200F/2019/2022/2024/202A/3009/300B/301A/301F/3022/3025/3027/3029/302A/302B/302C/302F/303D` | bootloader | — (never touch) | cizhou SDK `bootUpdateMode:"0x3837_…"` |
| 19F5-generation bootloader identity | `19f5:ff0f`, `19f5:ff1b` | bootloader | — (never touch) | cizhou SDK `bootUpdateMode:"0x19F5_…"` |
| MCHOSE K87 / G98 Pro receivers (battery only) | `41e4:2001`, `41e4:2004` | `ff02:0002` 20-byte | compx20 battery | compx.md (HaloBattery #378) |

### Akko / MonsGeek / Attack Shark (Rongyuan driver) — read from the web-driver bundles

All rows: 65-byte feature reports (report id 0), device-identifying `0x8F` exchange.
"collection" = where the vendor collection lives; older wired boards expose it on the
boot-keyboard collection (`01:06`), newer/wireless boards on `ffff:0002` (some on
`ffff:0001`).

| Device | VID:PID | Collection | Chip (from internal name) | Source |
| --- | --- | --- | --- | --- |
| Akko 3098B | `3151:4002` (also `0461:4002` builds) | iface 0 boot keyboard `01:06`; iface 1 `ffff:0001` input id 5 (HE travel) | `YZWCommon` (yc500 class per sharkfin reads) | Rongyuan bundle; sharkfin [HW] |
| Akko 5075B Plus / 5075B Plus-S | `3151:4003` (also `0461:4003`, `25a7:2420` Mac-mode, `05ac:024f` Mac mode) | `01:06` (older) / `ffff:0002` (newer) | `yc300_5075b_plus_s` | Rongyuan bundle; OpenRGB Royuan (4003) |
| Akko 5075B (VIA population) | (not isolated here) | VIA raw HID (`ff60:0061` convention) | QMK/VIA firmware | Akko download page (VIA JSON); OpenRGB MR !3198 adds a Royuan-protocol 5075B |
| Akko MOD007 / MOD007 V2 / MOD007 flex (non-HE) | `3151:4003` / `0461:4003` | `01:06` | `yc300_mod007*` | Rongyuan bundle |
| Akko MOD007B HE / MOD007B ISO HE (magnetic, 8K) | `3151:4011`, `3151:4015`, `3151:4035` | `ffff:0002` | `yc3121_mod007b*_he_soc_8k` | Rongyuan bundle |
| Akko 5075S / 5087S / 5087SEU / 3068B Plus / PC75B Plus+ / MG108 (wired) | `3151:4003` / `0461:4003` / `25a7:2420` | `01:06` | `yc300_*` | Rongyuan bundle |
| MonsGeek M1W (wired) | `3151:4011`, `3151:4015` | `ffff:0002` | `yc500_m1w_soc`, `yc500_m1wnosled_soc` | Rongyuan bundle |
| MonsGeek M1W ISO HE / M1W HE | `3151:4011`, `3151:4015`, `3151:4035` | `ffff:0002` | `yc3121_m1wisohe_hall_uk_8k` | Rongyuan bundle |
| MonsGeek M1W VIA / M1W V3 VIA (VIA population) | (same hardware, other firmware) | VIA raw HID | QMK/VIA | MonsGeek download pages ("M1W VIA … cannot be customized using this driver"); VIA JSON published |
| MonsGeek MG108B | `3151:4011`, `3151:4015` | `ffff:0002` | `yc500_mg108b_soc` (firmware package names "YC3121_SOC") | Rongyuan bundle; monsgeek.cn firmware row |
| MonsGeek MG108W / MG75W (2.4 GHz) | `25a7:2301` | `01:06` | `bk100_mg108w_24_2m` | Rongyuan bundle |
| MonsGeek MG108 (wired, newer build) | `3151:4010` | `ffff:0002` | `yc500_mg108w_dm_single` | Rongyuan bundle |
| MonsGeek FUN60 (original, Sonix population) | `0c45` family | Sonix stock protocol | SN32F248B | SonixQMK; sharkfin notes FUN60 revisions |
| MonsGeek FUN60 PRO / Ultra / MAX (8K magnetic) | `3151:5026`, `3151:502d`, `3151:502f`, `3151:5030` | `ffff:0002` | `ry5088_fun60pro*_8k` | Rongyuan bundle; monsgeek-akko-linux (M1 V5 HE = `3151:5030` descriptor dump) |
| MonsGeek M1 V5 HE wired | `3151:5030` | iface 2 `ffff:0002`, feature 64 B id 0 | ry5088 class | monsgeek-akko-linux |
| Attack Shark K86 / K86RGB | `3151:4011`, `3151:4015` | `ffff:0002` (web driver); OpenRGB Royuan uses `3151:4015` | `yc500_sg8967_soc` | Rongyuan bundle; OpenRGB |
| Attack Shark X65 / X65 (yc3121 hall) | `3151:4011`, `3151:4015` | `ffff:0002` | `yc3121_sg8992_hall` | Rongyuan bundle |
| Attack Shark X65PRO | `3151:5026`, `3151:502f` | `ffff:0002` | `r5088_sg9006_8k_002` | Rongyuan bundle |
| Attack Shark X65HE | `3151:502d` | `ffff:0002` | `ry5088_sg9023_dm_8k_rt002` | Rongyuan bundle |
| Attack Shark X85PRO | `3151:4011/4015` (yc3121 rev) and `3151:5026/5025` (pan1086 rev) | `ffff:0002` | `yc3121_sg8995_soc`, `pan1086_sg8995_soc` | Rongyuan bundle |
| Attack Shark X85 (ROYUAN rev) | `3151:502d` (per sharkfin; the Rongyuan bundle hosts X65HE/X85PRO rows on these PIDs) | `ffff:0002` | ry5088 class | sharkfin; note: same PID row hosts several models — identify by `0x8F`, not PID |
| Attack Shark X85 (SONIX revision — unsupported by sharkfin) | `0c45:8006` | Sonix stock protocol | Sonix (likely the "sonix04" family of [`aula.md`](aula.md)) | sharkfin (maintainer-confirmed) |
| Attack Shark X75 | — | VIA (X75 VIA zip on the official download page) | QMK/VIA | attackshark.com download page |
| Attack Shark K85 | `3151:40xx` class (web driver keyboard list includes K85) | `ffff:0002` | — | attackshark.cn web-driver list |
| Epomaker TH80 Pro (same OEM, context row from [`oem-chipsets.md`](oem-chipsets.md)) | `3151:4010` wired / `3151:4011` dongle / `3151:4013` BT | feature 64 B | Epomaker `F6 0A` wrapper variant | OpenRGB/kmiit EpomakerController |

Rongyuan chip census inside the two web bundles (`name:` prefixes): Yichip `yc3121` (866
rows), `yc500` (749), `yc300` (368), `yc200` (108), `yc3016a` (60), `yc3123` (27),
`yc400` (22); Rongyuan `ry5088` (347), `ry5008`, `r5088`; Panorama `pan1080`/`pan1086`;
plus one-off OEM VIDs (`0738` Mad Catz, `347a` Feker, `379a` DrunkDeer, `145f` Akko alt).

## Protocol families

### 1. Rongyuan / YZW 64-byte feature protocol (`3151` and friends) — Akko, MonsGeek, Attack Shark

- **Transport:** HID **feature** reports, 64 data bytes (65 on the wire with report id 0),
  request = `send_feature`, reply = `get_feature` after ~10 ms, replies correlated by the
  echoed command byte; the device buffers replies, so stale reads are possible (short
  retry). Collection: **usage page `0xFFFF`, usage `2`** on newer/wireless boards (one
  ACR75 v2 unit reports usage `1`; the vendor driver accepts both); **older wired boards
  expose the protocol on the boot-keyboard collection `01:06`** (interface 0), e.g. Akko
  3098B `3151:4002` (settings) and the Mac-mode `05ac:024f` 5075B Plus-S which has no
  vendor collection at all (sharkfin hardware evidence; Chromium only passes feature
  reports on a keyboard collection). Some boards add an interface-1 `ffff:0001`
  **input-only** report id 5 stream (Hall-effect travel data) — never needed for lighting.
- **Checksum:** two modes. *Bit7*: byte 7 = `0xFF − (sum of bytes 0..7) & 0xFF`. *Bit8*
  (LED writes only): byte 8 = `0xFF − (sum of bytes 0..8) & 0xFF`, so bytes 1..7 are all
  payload. Non-checksummed frames are padded to ≥ 9 bytes.
- **Two command-table generations with colliding opcodes** (sharkfin, confirmed in the
  vendor bundle): identify `0x8F` and LEDPARAM/SLEDPARAM `0x07/0x87`, `0x08/0x88` are the
  same in both; profile is `0x05/0x85` on the Yichip (yc500) generation but `0x04/0x84` on
  gen2; report rate `0x04/0x84` (yc500) vs `0x03/0x83` (gen2); debounce `0x11` vs `0x06`;
  sleep `0x12` vs `0x07`. A misaddressed write lands on a live register — resolve the
  generation from the `0x8F` identify reply, never from the USB PID. A third legacy
  generation (command base `0x01` set/`0x81` get, LEDPARAM `0x04`, bootloader `0x7F`)
  exists in the vendor bundle for older models.
- **Commands (Yichip generation, from Open-Akko MIT + vendor bundle):**

| Cmd | Set/Get | Meaning | Payload |
| --- | --- | --- | --- |
| `0x8F` | get | identify: reply `[8F, model id u32 LE]` — the only safe identity probe | – |
| `0x80`/`0xF0` | get | firmware version, u16 LE at reply byte 1 (zeros on some boards) | – |
| `0x07`/`0x87` | set/get | LEDPARAM (main keys): `[mode, MAXSPEED(5)−speed, brightness, (option<<4)\|(0x07 fixed / 0x08 rainbow), R, G, B]` + Bit8 checksum | 8 B |
| `0x08`/`0x88` | set/get | SLEDPARAM (side light bars), same layout, raw speed | 8 B |
| `0x05`/`0x85` (yc500) · `0x04`/`0x84` (gen2) | set/get | profile 0–3 (vendor app waits ~500 ms after a switch) | 1 B |
| `0x06`/`0x86` (yc500) | set/get | KBOPTION: `[profile, flags, fnSwap, powerSave]` | 4 B |
| `0x04`/`0x84` (yc500) | set/get | report rate: `[0, code]` — 0=8k, 1=4k, 2=2k, 3=1k, 4=500, 5=125 | 2 B |
| `0x01`/`0x81` (legacy gen) | set/get | report rate `[profile, code]` — 1=1000, 2=500, 4=250, 8=125, other=err | 2 B |
| `0x11`/`0x91` (yc500) · `0x06`/`0x86` (gen2) | set/get | debounce ms | 2 B |
| `0x12`/`0x92` | set/get | sleep times u16 LE ×4 (BT, 2.4G, deep BT, deep 2.4G) | 8 B |
| `0x89`/`0x90` | get | key matrix / Fn matrix: `[layer, page 0..7]` → 64 B pages, 4 B per key | 2 B |
| `0x13`/`0x15` | set | KEYMATRIX_SIMPLE / FN_SIMPLE: `[layer, slot, 0×5, a0..a3]` | 8 B |
| `0x0C`/`0x8C` | set/get | USERPIC — per-key RGB, 3 B per matrix slot, chunked 56 B/packet (9 packets of `[9?, profile, 0xF8, 1, page, 0, 0, ck7, 56 B]` shape in the vendor code) | 56 B/packet |
| `0x03`/`0x83` (legacy gen) | get | battery (below) | – |

- **Battery (gen2 class, vendor bundle + monsgeek-akko-linux):** request `[0x82]` (or
  `[0x83]` on the legacy mapping), Bit7 checksum; reply `[cmd, percent, state, lowPower]`
  with state 1 = charging, 2 = full, else discharging. The legacy wired classes return no
  battery (stubbed in the vendor code).
- **Colour byte order:** RGB. Brightness 0–4 (some boards wider). **Speed is inverted**
  (wire = MAXSPEED − UI value; yc500 MAXSPEED 5, gen2 4, and 0 is fastest, not slowest).
- **Options nibble:** low nibble = colour source — `0x00–0x06` preset palette index,
  `0x07`/`0x08` = fixed/rainbow — **but the 7/8 meaning swaps per board** (33 of 133
  firmware images have 7=rainbow/8=fixed, mostly Akko/MonsGeek; sharkfin publishes
  `data/led-flags.json` and a vendor-derived table of 1074 boards). High nibble =
  direction/variant (wave directions `0x00/0x10/0x20/0x30` right/left/down/up in the
  Epomaker variant; snake z/return `0/16` in SLED).
- **Mode ids (LEDPARAM, akko-5075-rgb + OpenRGB Epomaker enum):** 0 off, 1 always-on
  (static), 2 breathing, 3 spectrum/neon, 4 wave, 5 ripple, 6 raindrop, 7 snake,
  8 press/reactive, 9 coverage, 10 sine wave, 11 kaleidoscope, 12 line wave, 13 laser,
  14 circle wave, 15 dazzle, 16 user picture (per-key), 18–20 music follow; up to 25 on
  some firmware. The vendor UI names 17–18 effects per board ("LightOff, LightAlwaysOn,
  LightBreath, LightNeon, LightWave, LightRipple, LightRaindrop, LightSnake,
  LightPressAction, LightConverage, LightSineWave, LightKaleidoscope, LightLineWave,
  LightLaser, LightCircleWave, LightDazzing, LightUserPicture, LightMusicFollow").
- **Keep-alive:** none. **Flash:** the vendor app treats LEDPARAM/KBOPTION writes as
  onboard-profile state (they survive mode switches; per-board persistence is
  profile-scoped). Per-key "custom" (USERPIC) writes land in the stored custom profile —
  restore on exit.
- **Dangerous commands — never send:** bootloader entries (`0x7F` SET_BOOTLOATER legacy
  gen; `SET_OLEDBOOTLOADER`/`SET_MLEDBOOTLOADER` + boot-start/checksum commands on screen
  models), factory reset `SET_RESERT` (opcode 1/2/10 depending on generation — also
  collides with harmless commands), `SET_FLASHCHIPERASSE` (flash erase), magnetism
  calibration (`0x1C/0x1E/0x1F` family), macro/keymatrix bulk writes during probing.
- **Epomaker wrapper variant** (TH80 Pro class, OpenRGB GPL-2.0-or-later): two feature
  reports per update — outer `[0xF6, 0x0A]` then the LEDPARAM-shaped buffer
  `[0x07, mode, speed, brightness, flags, R, G, B, filler]` where
  `filler = 2^ceil(log2(sum(bytes 0..7))) − sum(bytes 0..7) − 1`. Same mode/brightness
  scales; direction nibble values `0x00/0x10/0x20/0x30`.

### 2. mchose-g5kb — SinoWealth BYCOMBO settings-blob family (G75 Pro / GX87 / K87; the anchor family)

**Matches the owner's anchor layout.** Wired `258a:010c` (`ff00:0001`, 520-byte feature
reports) and the dongles `3554:fa09` (M HUB matches it on **`ff04:0002`**, the 8-byte
feature report id 6 collection) and `05ac:024f` (K87). M HUB identifies the model from the
product string behind the dongle and from per-model settings blobs.

- Frame transport, chunking, LED page, matrix, macros, colour-group and info commands
  (`06 <cmd|0x80> …`, signatures `5A A5`, CRC flag, reset `11` ⇒ avoid) are documented in
  full in [`aula.md`](aula.md) family "SinoWealth BYCOMBO4 / G5KB" — that note applies to
  these boards unchanged (the AULA F75 shares both the wired PID and the dongle).
- **New M HUB evidence (this note):** the per-model settings blob continues past the
  128-byte LED page of the F75 generation. The G75 Pro blob layout read by M HUB
  (`settingCommonParser`, field names as stored in the vendor bundle): `space1`,
  `rateVal` (polling rate), `space2`, `latencySwitch`, `space3[5]`, `lightType`,
  `lightMode`, `space4[4]`, `winKeySwitch`, `space5[8]`, `sleepTimeVal`, `space6[2]`,
  `macSwitch`, `space7[30]`, then per-effect slots of `brightness<n>` +
  4-bit `multiColor<n>` + 4-bit `speed<n>` (slots 1–8, 10–13, 15–17), tail arrays and the
  `5A A5` marker (`fix:[90,165]` = 0x5A 0xA5) at the end; each model (G75_Pro, GX87, K87,
  G87_V2, K99, …) has its own blob length/space layout and default table. The blob is read
  and written through the same chunked 520-byte feature exchange; the write wrapper byte
  and command id for this generation are **not established** from the web bundle alone
  (the M HUB code path that serialises the blob into `06 …` frames is in the desktop
  runtime; a USB capture of M HUB writing lighting on a G75 Pro would fix them).
- **Battery:** the `13 4a` 20-byte frame on `ff02:0002` (see family 4) — not the G5KB
  channel; the vendor driver's `ShowPower=0` for the F75-class dongle matches.
- **Polling rate:** carried in the settings blob (`rateVal`) — exact encoding **not
  established**; verify by reading the blob before/after a rate change in M HUB.
- **Dangerous:** G5KB reset `11` (factory reset), any firmware-update path; the wired PID
  `258a:010c` is shared with AULA/LEOBOG/Kreo boards — gate every write on the 6-byte
  firmware password / info read (`02/82`, F75 = `03 00 00 00 00 cd|e1` per aula.md).

### 3. mchose-cizhou — MCHOSE "cizhou SDK" frame protocol (Ace/Jet/GT hall boards, G87 V2, G98 V2, UT98, K99 V2/V3, X75-class)

- **Transport:** vendor collection usage page `0xFF00` usage `1` (Ace60 descriptor
  `hidFilters {usagePage:65280, usage:1, boot:true}`); frames sent as HID reports with
  **report id `0x4D` (77)**; normal packets 31 bytes, boot/update packets 63 bytes
  (`NORMAL_MAX_PACKET_LENGTH=31`, `BOOT_MAX_PACKET_LENGTH=63`), i.e. **23 data bytes per
  normal packet** (`length − 7 − 1`).
- **Frame layout (64-byte report class used by the keyboard channel, `QhwKeyboard`):**

| Offset | Meaning |
| --- | --- |
| 0 | report id `0x4D` |
| 1 | version = `0x01` |
| 2 | flags = `0x03` |
| 3 | payload length (bytes 8..7+len) |
| 4 | command id low byte |
| 5 | command id high byte (LE u16) |
| 6 | bizCode = `0x00` |
| 7 | sequence id (u8 counter) |
| 8… | payload (≤ 56 B per packet; get/read packets carry a `{offset, size}` request, packing of the offset prefix not established — a capture would fix it) |
| 8+len | checksum = XOR of bytes 1..(8+len−1) (everything after the report id) |

- **Music lighting** uses a separate report id `0x4E` (78) with the filler data
  `AA 55 AA 55 AA 55`.
- **Commands (LE u16 ids, from the SDK's command table):** `0x0003` getInfo,
  `0x0004` read base config (56 B: charge status, battery %, link status, profile index,
  light colour index/speed/brightness/direction, effect config, main/side brightness,
  layer mode, win lock, RGB at reply bytes 20–22, plus a change-mask u16 at bytes 0–1),
  `0x0005/0x0006` read/write fn config and side-light config, `0x0009` user key matrix,
  `0x000A` read key custom light, `0x000B` set key colours (also the per-zone variants
  **221** main light, **223** side light, **220** side light 2, addressed by LED offset ×3
  with `chunkSize 3`), `0x000C/0x000D` macro read/write (56 B chunks),
  `0x000E` write base, `0x00A0` read key trigger, `0x00A1` key travel,
  `0x00A3` DKS records (768×layer + 24×key addressing), `0x00A5` mod-tap,
  `0x00A7` toggle keys, `0x00A8/0x00A9/0x00B1` calibration start/end/restart,
  `0x00DE` read realtime light colour, `0x0906` switch profile, `0x0911` set profile info,
  **`0x00EE` (238) restore factory settings**, plus OTA entry in the HID4D channel.
- **Battery:** read from the base-config reply (byte 3 = percent, byte 2 = charge state —
  0 none, 1 charging; byte 4 = link state), with change-mask semantics for event-driven
  updates; a notify frame (message type `[0,4]`) carries the same shape.
- **Audio devices** (MCHOSE headsets) use two more framed protocols in the same bundle:
  the **"MC frame"** (report id `0x55`: `AA <ver 01> <check flag> <len> <type0> <type1>
  <subcmd> <body> <chk>` with `chk = flags^len^type0^type1^subcmd^body…`, battery subcmd
  11 request / 34 notify, reply body `[asleep?, percent|charging<<7]`) and **HID4D**
  (report id `0x4D`, header `01 <flags> <len> <cmdLo> <cmdHi> <biz> <seq>`, XOR checksum
  over bytes 1..data-end, command `0x0900` = read serial number) — the `4d 01 … 0900`
  device-info frame also seen on MCHOSE mice/keyboards (compx.md).
- **Dangerous:** `0x00EE` factory reset; calibration commands `0x00A8/0x00A9/0x00B1`
  (hall calibration — recalculate travel); profile switch `0x0906` (re-enumeration risk);
  the OTA/update path; and every bootloader identity in the device table (`41e4:21xx`,
  `3837:20xx/30xx`, `19f5:ff0f/ff1b`) — recognise and refuse.

### 4. compx20 — the 20-byte `13 4a` battery frame on the MCHOSE/BY receiver (anchor)

Already documented in [`compx.md`](compx.md) ("Keyboard battery frames on the Compx BY
receiver", item 2); this note confirms it as the MCHOSE-family frame and ties it to the
anchor layout:

| Field | Value |
| --- | --- |
| Collection | `ff02:0002` (interface 1) of `3554:fa09` / `41e4:2001` / `41e4:2004` |
| Type | output report, report id `0x13`, 20 bytes (Windows-reported output length 20 — never send to a 17-byte collection) |
| Request | `13 4A 01 00 00 … 00 5E` — `0x4A` sub-command, trailing byte = checksum |
| Checksum | last byte = low byte of the sum of bytes 0..18 (`0x5E` for the all-zero request) |
| Reply | `13 4A 01 00 02 <level> <flags> … <chk>` — level at byte 5 (0x55 = 85 %), flags low nibble full-status / high nibble charge state (0x10 seen charging), checksum = low byte of sum(bytes 0..18) |
| Sources | HaloBattery `MchoseProvider` + #636/#378 (hardware), old M HUB bundle (recorded by HaloBattery PR #403), compx.md |
| Confidence | high |

What a driver must not assume: the meaning of reply bytes 7–18 (only bytes 5–6 are
established), and anything about the **8-byte feature report id 6 on `ff04:0002`** — its
contents are **not established** by any public source; it may be a status/keep-alive
register. A read-only capture (get_feature id 6 at connect, before and after M HUB
operations) is the required first step; do not write to it.

### 5. VIA/QMK populations (not OEM-protocol targets)

Akko 5075B (VIA JSON published by Akko), MonsGeek M1W VIA / M1W V3 VIA and M1/M2/M3/M5/M6/
M7/M1 V3/M1 V5 VIA international versions ("cannot be customized using this driver" per the
vendor), Attack Shark X75 (VIA zip on the official download page), MonsGeek FUN60 original
(Sonix SN32, SonixQMK target), Attack Shark X85 SONIX revision `0c45:8006`. Treat as
QMK/VIA raw-HID devices (`qmk_via` driver) or Sonix stock firmware; the same USB PIDs can
host both VIA and stock firmware populations, so detect by usage page (`ff60:0061` = VIA)
before claiming.

## Frame summary (brief report format)

```
rongyuan   | LEDPARAM set      | ffff:0002 or 01:06 | feature, id 0 | 65 | 07 <mode> <5-speed> <bright> <dir<<4|07/08> <R> <G> <B> <FF-(sum 0..8)> | Open-Akko MIT; akko-5075-rgb MIT; sharkfin; vendor web driver | high
rongyuan   | SLEDPARAM set     | ffff:0002 or 01:06 | feature, id 0 | 65 | 08 <mode> <speed> <bright> <dir<<4|flag> <R> <G> <B> <ck8> | Open-Akko; akko-5075-rgb; vendor bundle | high
rongyuan   | identify          | ffff:0002 or 01:06 | feature, id 0 | 65 | 8F .. .. .. .. .. .. .. <ck7> -> [8F, model u32 LE] | Open-Akko; sharkfin; vendor bundle | high
rongyuan   | battery (gen2)    | ffff:0002          | feature, id 0 | 65 | 82 ... -> [82 <percent> <1=chg|2=full> <lowPower>] | vendor bundle; monsgeek-akko-linux | medium
rongyuan   | report rate yc500 | ffff:0002          | feature, id 0 | 65 | 04 00 <0=8k|1=4k|2=2k|3=1k|4=500|5=125> <ck7> | Open-Akko; vendor bundle | high
rongyuan   | keymatrix page    | ffff:0002 or 01:06 | feature, id 0 | 65 | 89 <layer> <page 0..7> -> 64 B, 4 B/key | Open-Akko; vendor bundle | high
rongyuan   | per-key RGB       | ffff:0002 or 01:06 | feature, id 0 | 65 | 0C <slot...> 56-B chunks, 3 B RGB per matrix slot | Open-Akko; vendor bundle (9×56 writer) | medium
epomaker   | LED update (F6 wrapper) | feature, id 0 | 65 | F6 0A then 07 <mode> <speed> <bright> <flags> <R> <G> <B> <2^ceil(log2(sum))-sum-1> | OpenRGB/kmiit GPL-2.0-or-later | high
mchose-g5kb| settings/LED blob | ff00:0001 (wired 258a:010c) | feature, id 6 | 521 | 06 <cmd|80> <sub> 00 <total> <idx> <lenLo> <lenHi> <data..> (LED page 04, sig 5A A5; blob tail 5A A5) | aula.md (open-aula, AulaToolkit, vendor KB.ini); M HUB blob schema | high (frames) / medium (MCHOSE blob field map)
mchose-g5kb| dongle config relay | ff04:0002 (3554:fa09) | feature, id 6 | 8+ | (8-byte feature report exists; contents not established) | owner's descriptor; M HUB matcher | low — capture first
compx20    | battery query     | ff02:0002 (fa09 / 41e4) | output, id 0x13 | 20 | 13 4A 01 00 00 ... 00 <chk=sum(0..18)> -> 13 4A 01 00 02 <level> <flags> ... <chk> | HaloBattery (hardware); compx.md | high
mchose-cizhou | command frame  | ff00:0001 (41e4/3837 boards) | output+input, id 0x4D | 32/64 | 4D 01 03 <len> <cmdLo> <cmdHi> 00 <seq> <data..> <xor(bytes 1..end)> | M HUB cizhou SDK | medium-high (framing high; per-command payload packing medium)
mchose-cizhou | music lighting | ff00:0001 | output, id 0x4E | 64 | 4E <AA 55 AA 55 AA 55 filler> <RGB frame data> | M HUB cizhou SDK | medium
mchose-mc  | MC frame (audio)  | vendor page | feature, id 0x55 | 64 | 55 AA <chk?1> <len> <t0> <t1> <sub> <body..> <xor-flags^len^t0^t1^sub^body> ; battery sub 11/34 | M HUB bundle | medium (audio-only)
mchose-hid4d | device info/SN  | vendor page | feature, id 0x4D | 64 | 01 <flags> <len> <cmdLo> <cmdHi> <biz> <seq> <data..> <xor(1..end)> ; cmd 0900 = read SN | M HUB bundle; compx.md (old M HUB) | medium
```

## Confidence

| Claim | Confidence | Why (two-source rule) |
| --- | --- | --- |
| Rongyuan 64-byte feature protocol (transport, Bit7/Bit8 checksums, LEDPARAM/SLED layout, colliding generations) | high | four independent open-source implementations (Open-Akko MIT, akko-5075-rgb MIT, sharkfin GPL-3.0, OpenRGB GPL-2.0-or-later) agree with the vendor web-driver bundle; hardware-verified per sharkfin/Open-Akko |
| Options-nibble 7/8 meaning is per-board, not per-family | high | sharkfin firmware census (133 images) + vendor constant pairs (1074 boards) + owner-confirmed Akko 3098B exception |
| Battery reply `[%, state, lowPower]` on gen2 | medium | vendor bundle parser + monsgeek-akko-linux; not hardware-confirmed here per board |
| Akko 3098B `3151:4002` on boot-keyboard collection; `05ac:024f` Mac-mode exception | high | sharkfin hardware tests + vendor driver exception + bundle rows |
| Shared Rongyuan program across Akko/MonsGeek/Attack Shark | high | byte-identical `akkoReleases.json`/`PawnIO_setup.exe` in official installers; same bundle served from `web.monsgeek.com` and `iotdriver.qmk.top`; identical FEA_CMD tables in the Attack Shark and MonsGeek bundles |
| Rongyuan device table rows (this file) | high for VID:PID+chip names | read directly from the vendor's own web bundles (`3151`/`0461`/`25a7`/`05ac` rows with `yc*`/`ry5088`/`pan108*` names) |
| MCHOSE G75 Pro/GX87 = `258a:010c` wired + `3554:fa09` dongle; K87 = `05ac:024f` + `fa09` | high | M HUB model-detection code (read directly) + aula.md vendor `KB.ini` for the same dongle + compx.md |
| M HUB matches `3554:fa09` on usage page 0xFF04 (the anchor's 8-byte feature-6 collection) | high | vendor matcher code + owner's descriptor |
| 20-byte `13 4a` battery frame and reply layout | high | HaloBattery hardware reports (#636, #378) + old M HUB bundle (compx.md) |
| Contents of the `ff04:0002` 8-byte feature report 6 | **not established** | no public source; capture needed |
| G5KB frame transport for G75 Pro/GX87/K87 | high (protocol) / medium (MCHOSE-specific blob write wrapper) | aula.md (vendor KB.ini + open-aula verified on F75) + M HUB blob schemas; the exact `06 …` write wrapper for the MCHOSE extended blob needs one capture |
| MCHOSE settings-blob field map (rateVal, lightType, lightMode, brightness/speed/multicolor slots) | medium | vendor bundle parser only; no open-source cross-check yet |
| cizhou frame layout (0x4D, header, XOR checksum, 23/55-byte payloads, command table) | medium-high | single vendor source (cizhou SDK) read byte-level; no independent implementation yet |
| cizhou = Ace/Jet/GT/G87 V2/G98 V2/UT98/K99 class | high | SDK device configs + M HUB matchers agree on which VID:PID/class each model uses |
| MCHOSE bootloader identities (`41e4:21xx`, `3837:20xx/30xx`, `19f5:ff0f/ff1b`) | high | read directly from the vendor's `bootUpdateMode` fields |
| Attack Shark X85 revisions (ROYUAN `3151:502d` vs SONIX `0c45:8006`) | medium-high | sharkfin maintainer-confirmed; vendor bundle hosts sibling PIDs (X65HE/X85PRO) on the same `502d/5026/502f` block |
| VIA populations (5075B, M1W VIA, X75, FUN60) | high | vendor download pages/manuals + VIA JSON files + SonixQMK |

Nothing in this file was verified against hardware by us; nothing was executed, installed
or decompiled, and no hardware was touched.

## Implementation recommendation

- **Protocol pack (data-driven) — rongyuan_ledparam:** fixed templates for LEDPARAM/
  SLEDPARAM/identify/report-rate/battery with per-device rows carrying the command
  generation (yc500 vs gen2 vs legacy), the LED-flags swap flag (from sharkfin's
  `led-flags.json`), speed inversion and brightness range. Covers Akko 5075B Plus/
  MOD007/3098B/5075S, MonsGeek M1W/MG108B/FUN60 Pro-class, Attack Shark K86/X65-class,
  Epomaker TH-class and dozens more — the highest-value pack in this group. Pack safety:
  no bootloader/reset/flash opcodes; `0x8F` identify gating is a code-driver concern, so
  the pack should ship wired-VID rows only after a code driver provides the gate, or start
  with rows whose PID+collection uniquely identify the family (`3151:40xx` on
  `ffff:0002`).
- **Small code driver — rongyuan identity gate + battery:** `0x8F` identify, generation
  resolution, battery read; then hand writes to the pack. ~200 lines, GPL/MIT-compatible
  references only.
- **Code driver — mchose anchor battery (compx20):** one output-report template + checksum
  verifier, shared with `compx.md`'s plan; gate on the Windows-reported 20-byte output
  length of the `ff02:0002` collection. Safe to list `3554:fa09`, `41e4:2001`, `41e4:2004`
  for battery reads only, rate-limited and after-link-idle (wakes sleeping keyboards).
- **Code driver — mchose-g5kb:** extend the existing G5KB plan from
  [`aula.md`](aula.md) to the MCHOSE models (`258a:010c` + `3554:fa09` + `05ac:024f`),
  gated on the info/password read; needs the blob write wrapper confirmed by one capture
  of M HUB on a G75 Pro. Do not implement before that capture: the wired PID is shared
  with AULA/LEOBOG/Kreo.
- **Code driver — mchose-cizhou:** only if an Ace/Jet/GT/G87-V2-class MCHOSE board arrives;
  frame codec is small (header + XOR), but the get/read offset packing, per-command payload
  layouts and the calibration/reset surface need one USB capture each before any write.
  List `41e4`/`3837` boards as read-only (base-config read = battery/lighting state) first.
- **Refuse / never:** all bootloader identities (`41e4:21xx`, `3837:20xx/30xx`,
  `19f5:ff0f/ff1b`, Rongyuan boot commands `0x7F`/OLED/MLED bootloader, G5KB reset `11`,
  cizhou `0x00EE` factory reset, `SET_FLASHCHIPERASSE`, magnetism calibration), any
  `05ac:024f` device whose product string is not a known dongle (Apple uses the id), and
  `3151:4011/4015` writes without a successful `0x8F` identify (the PIDs are shared across
  Akko/MonsGeek/Attack Shark models).
- **Verify on hardware first (read-only):** `0x8F` identify replies per board (build the
  model-id table); one `get_feature(6, 8)` on the anchor receiver before and after M HUB
  activity; one M HUB lighting-write capture on a G75 Pro (fixes the G5KB blob wrapper and
  the cizhou offset packing in one session); battery-reply byte 7–18 semantics of the
  20-byte frame.
