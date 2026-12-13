# Redragon / Machenike / Compx (VID 3554) OEM keyboards — protocol notes

## Summary

Redragon and Machenike do not write their own keyboard software: both brands ship the same three OEM Windows configurator engines, and one of the two 2.4 GHz wireless families of each brand is the same firmware platform as the other brand's. Static unpacking of seven official installers (this note) shows (a) the **SinoWealth BYCOMBO4 / "G5KB"** app (`OemDrv.exe`, `Fw=24`, `CDevG5KB`) used by the Redragon K673 RGB PRO — whose vendor `KB.ini` declares **wired `258a:010c` + dongle `3554:fa09`**, i.e. exactly the owner's Aula F75 receiver layout — and (b) the **"K916 RGB" KeyboardDrv** app used by Redragon K629/K556 PRO/K618 and Machenike K500-B94/-B94W/-B108, all five matching **`258a:0049`** and sharing a byte-identical `InitSetup.dll` (`72F5CFE5…`) across both brands, with per-model disambiguation by a 6-byte `Psd` firmware password (model bytes `0x73` K673, `0xba` K673 MAX, `0x91` K629, `0x94` K556 PRO, `0x19` K500-B94W, `0xd4` K500E-B108); (c) the **HFD/Huafenda (Sonix SN32) "DeviceDriver"** app behind the Machenike KT68, whose opcodes are the same Sonix "04" family already documented for the Aula S75 Pro. On the Compx receiver ecosystem (VID 3554), the receiver classes split cleanly: `3554:fa09` hosts BYCOMBO4/G5KB keyboards (config via 520-byte feature reports, battery via the Compx 17-byte report-0x08 query on `ff02:0002` for the F75 class only), mouse receivers (`f5xx`, `373b`) speak the 17-byte class, and the 64-byte `0x72` class is mouse-only. The vendor packages also contain firmware updaters (SinoWealth/K916 `Update.exe`, HFD ISP Tool, K500E `Update_KB_…BYK916…exe`) that Lightsmith must never touch. Nothing here was run or executed; everything is static inspection plus public sources.

## Sources

### Official vendor downloads (never executed; extraction = static unpacking with innoextract / 7-Zip / WinRAR UnRAR)

Redragon — download pages `https://redragonshop.com/pages/software` (official US shop, Shopify CDN `cdn.shopify.com/s/files/1/0012/4957/4961/files/`) and `https://www.redragonzone.com/software.html` (official global site, JSON API `https://www.redragonzone.com/download/list?page=1&keyword=<model>`):

| File | Size (B) | SHA-256 | URL |
| --- | --- | --- | --- |
| `Redragon_K673RGB-PRO_Setup_v2.0_20240910.exe` | 4,642,058 | `59B278F0004FF14591DDECA1B39CBFD4B1E980BB0180C1670EDBC4CB9909FDB8` | `https://cdn.shopify.com/s/files/1/0012/4957/4961/files/Redragon_K673RGB-PRO_Setup_v2.0_20240910.exe?v=1739953996` |
| `redragonzone_UCAL_K673-RGB-PRO.zip` | 4,523,611 | `BC22FF7E5FAF1D38210AEB3F77D940118DD0E3E88C054488622FA7E17BB06FD3` | `https://www.redragonzone.com/fs/show/1763350473088354.zip` (inside: the identical K673 v2.0 installer, same SHA-256 as the row above) |
| `redragonzone_Horus_K618-RGB.zip` | 3,438,958 | `4F70A48F5AF011A4F6D4598F2C4B0FA3CFE58F5CC838CB5ADD9D658A98241C9F` | `https://www.redragonzone.com/fs/show/1781053924221129.zip` (inside: `Redragon_K618-RGB_Setup_V1.6.6(15).exe`) |
| `redragonzone_K556_PRO.zip` | 4,387,943 | `9667E52EF7E4BD215A87F5CCE40762D244BBBE481A9E8DCB730117435FABCB79` | `https://www.redragonzone.com/fs/show/1766375694727489.zip` |
| `redragonshop_K556_PRO_Software.zip` | 4,387,943 | `9667E52EF7E4BD215A87F5CCE40762D244BBBE481A9E8DCB730117435FABCB79` | `https://cdn.shopify.com/s/files/1/0012/4957/4961/files/K556_PRO_Software.zip?v=1678168178` — byte-identical to the redragonzone copy; inside: `Redragon K556RGB-PRO Setup V1.6.6 20230209(1).exe` + `UPDATE TOOL- 10 mins ECO.exe` |

Work copies under `D:\LightsmithRE\oem-c\redragon\` (installers and extracted payloads stay outside the repository). The earlier K629-RGB / M914 packages documented in [`redragon.md`](redragon.md) (`D:\LightsmithRE\redragon\k629x`, `m914x`) were re-used for hash comparison.

Machenike — download pages `https://global.machenike.com/pages/download` (selection widget backed by the official API `https://www.machenike.com/global/newdriver/getproduct|getseries|getmodel|getconfiguration|getDriverList`, files served from `https://driver.machenike.com/...` with time-limited signed URLs; also a "Mix Driver" at `https://aiupdate.thunderobot.com/mixdriver/mache/MixDrive.exe` — note the Thunderobot CDN hosts Machenike's driver infrastructure) and the WebHID web driver `https://webdriver.machenike.com/?lang=en`:

| File | Size (B) | SHA-256 | API record (`getDriverList`) |
| --- | --- | --- | --- |
| `Machenike_K500-B94W_TriMode.rar` (server name `K500_B94W9.rar`; saved with a `.zip` name, content is RAR5) | 1,555,497 | `5FFC7103D790A04FA14C3137A3DF9AE994E7B85B6CDCFF8A942BF37AB3E2E747` | id 5290, "K500-B94W Tri-Mode", config id 631 |
| `Machenike_K500E-B108_BYK916.rar` (server `K500E_B108_8935_BYK916_20230427.rar`) | 2,550,076 | `7FD217CDB6F5127569E4E9B8ED7A38FF9CB5EEB9789DCEA3AEDD1E5AF45AE4D3` | id 5306, "K500E-B108 Wired RGB", config id 631 |
| `Machenike_K500B-B87_V1.0.20230726.zip` | 1,410,435 | `D58D8A2D798986002B5B231310897E04B5448EAEB0001944A2DD0054C26AA5DC` | id 5298, "K500B-B87", config id 631 |
| `Machenike_MKK_App_K500-B94.RGB.exe` | 3,377,496 | `5BAC1A0BC30DC0AC1E1AE0C5401D5DDBFEDB0A9A467728BDB0CADB4D95CE493C` | id 5287, "K500-B94", config id 631 (not unpacked; named as the other per-model app) |
| `Machenike_KT68_SmartScreen_V2023.zip` (server `KT68V2023.zip`) | 13,874,966 | `72D6EFE88D544480375F23515F73DB7A0A6C86992E9B7F227A9A553EE2B1CCC8` | id 5291, "KT68 Smart Screen", config id 632 |

Web-driver artifacts saved as data under `D:\LightsmithRE\oem-c\compx\machenike-webdrv\`: `index.html` (9,030 B), `v2.html` (2,013 B), `boot.js` (XOR key `witmod-app-0x5a`, magic `WMJ1`), `app.js.enc` (2,915,942 B) and the decoded `app.js.decoded.js` (2,915,938 B). The redragonzone download-page bundle `redragonzone-software-bundle.js` (5,701 B, SHA-256 `2E9DFD8B7D711AF9325487A75062830E0533D3E3E81DFD5DDCAEB874D0EC6F56`) is saved under `D:\LightsmithRE\oem-c\redragon\`.

Unpacking notes: the two Machenike RAR5 archives are mislabelled `.zip` on the server; both unpack with WinRAR `UnRAR.exe` (GBK filenames display as `?`). All Inno Setup installers unpack with `innoextract`. The `MKK_App_K500-B94.RGB.exe` was left packed (per-model duplicate of the same engine family; skipped to bound the work).

### Open-source projects and public write-ups (facts only where unlicensed)

- BatteryHub (Rust recode) — https://github.com/ferloom/Wireless-Device-Battery-Monitor — **GPL-3.0** (checked via the GitHub API 2026-12-13). README supported/unsupported lists: `3554:FA09` keyboard receivers (AULA F75/F87 Pro/F99, MCHOSE, Cyberlynx RX75 Pro named "by the keyboard's device-info reply", PR #891 tested), the "does not answer the AULA read" list (AULA F65, some F75, **Redragon K673**, issues #17/#357/#459/#462/#529/#533/#554/#566/#594/#873), Redragon M916/K1NG `3554:F54F`/`F54D` (CompX report 8), `F55D` (Redragon, unconfirmed), Redragon M913/M915 on Areson `25a7:fa07/fa08/fa4a`, SinoWealth stock receiver `258a:002f` (M602-KS, M690 Pro), Redragon DITI K585RGB-KS `062a:38b3`/`062a:8555` (no documented read).
- BatteryHub (original C++) — https://github.com/krisgfx9/Wireless-Device-Battery-Monitor — **GPL-3.0** (account restored 2026-11-22; the Rust recode credits it for the protocols).
- HaloBattery — https://github.com/HeyOkay/HaloBattery — **GPL-3.0** (API-checked; BatteryHub's README labels some HaloBattery references "MIT", which is wrong). `docs/protocols.md`: MCHOSE G75 Pro / AULA F99 Pro on `3554:fa09` (20-byte class), Compx keyboard receivers list (`fa09` seen on F75 #247, LEOBOG Hi75C Pro #257), Machenike L7 mouse `248a:ff4c`/`ff4e` (feature 0x51, marker `8A 24 4E FF`, level byte 11, charging byte 12).
- webkeyboard-kt68 — https://github.com/iebb/webkeyboard-kt68 — **no licence file (facts only, no code reuse)**. `docs/KT68_PROTOCOL.md` — a fully documented, hardware-cross-checked KT68 protocol (see family D below); binary addresses cited for every claim; refuses to send opcodes outside the mapped table.
- K500LEDCONTROLLER — https://github.com/AkumaRyujin/K500LEDCONTROLLER — **no licence file on the API; README states MIT (facts only in this note)**. Machenike K500-B94 `258a:0049` Linux controller; documents the 382-byte direct-stream feature frame (family B below).
- Diverons/machenike-linux-keyboard — **MIT** (Machenike keyboard utility; consulted for the ecosystem survey only).
- machenike-l18/kbled-cachyos — **NOASSERTION** (survey only).
- Prior Lightsmith notes this file builds on (not repeated): [`compx.md`](compx.md) (compx17, compx-ff05, fa09 keyboard battery frames), [`aula.md`](aula.md) (G5KB 520-byte protocol, Sonix 04/AA families), [`oem-chipsets.md`](oem-chipsets.md) (Sinowealth/Sonix/EVision families, `05ac:024f` collisions), [`redragon.md`](redragon.md) (Redragon K629/M914 vendor packages, EVision/Holtek/Areson families).

## Software families

Three OEM engine families ship under both brands. The proof is shared file names, identical hashes and identical `Cfg.ini` schema (same key set: `Title`, `Appdir`, `VID/PID`, `PSD`, `ApplyNow`, `LEDParam`, `GaoshouKey*`, `LedOptN=idx, hw_id, has_speed, has_light, direct, random, color`, `[KEY]` rectangles with `0x02,<HID>,0x00,<led>[,<row>]` records, `[FN]`/`[FN1]` layers, `localappdata\<appdir>\lang.ini`).

### Family A — "BYCOMBO4" (`OemDrv.exe`, G5KB/G5MS device classes)

- Payload: `OemDrv.exe` + `Cfg.ini` (UTF-16LE) + `Dev\kb\<model>\KB.ini` + `InitSetup.dll` + `uninstall.dll`; per-model keymaps as `keyimg.png`/`ledimg.png`, animation tables as `ET\*.txt` / `Cartoon\*.txt`.
- RTTI strings in the Redragon K673 `OemDrv.exe` name the device classes `CDevG5KB`, `CDevG5MS`, `CDev916KB`, `CDev3632`, `CDevComboFilm`, `CDevList` — the same class set the Aula F75 driver names (documented in [`aula.md`](aula.md)). The K673 and Aula F75 packages are different builds of the same engine, not the same binary.
- `Cfg.ini` selects the app: `Appdir=BYCOMBO4`, `Ver=0x200`. The `KB.ini` carries the identity: `VID/PID` (wired), `VID_Wireless/PID_Wireless` (dongle), `Fw=24` (protocol class selector), `Psd=<6 hex bytes>` (the firmware "password" the driver reads back to identify the model), `ShowPower=0` (no vendor battery read), `LedMask`, `LedOpt1..20` (comment `//K916 RGB`).
- The K673 `KB.ini` `[OPT]` block, verbatim (10 lines):
  ```ini
  VID=0x258a
  PID=0x010c
  VID_Wireless=0x3554
  PID_Wireless=0xfa09
  Fw=24
  Psd=3,0,0,0,0,73
  Name=K673RGB-PRO Keyboard
  LayerNum=4
  ChannelMask=3
  ShowPower=0
  ```

### Family B — "K916 RGB" `KeyboardDrv` / `OemDrv` on `258a:0049`

- Payload: `KeyboardDrv.exe` (or `OemDrv.exe`) + `Cfg.ini` (ANSI/GBK or UTF-16LE) + `InitSetup.dll` + `uninstall.dll`, sometimes `Lowerdev.dll` (57,856 B thin HID wrapper exporting `FindHidDevice, OpenHidDevice, SetFeature, GetFeature, SetOutputReport, GetInputReport, GetProductID, …`) + `MenuEx.dll` + a `Update.exe` updater.
- The MFC build path string `d:\OEM\Beiying\Src\Keyboard\K916` appears in the Redragon K556 PRO, Machenike K500-B94W and Machenike K500E `KeyboardDrv.exe` alike — one OEM software house ("Beiying") builds the engine for both brands; per-model behaviour is entirely in `Cfg.ini` (device identity: `VID`, `PID`, `PSD=<6 hex bytes>`; effect table commented `//K916 RGB`, 21 rows, hardware effect ids 0–31).
- Byte-identical shared files across all six Family A/B packages: `InitSetup.dll` 56,320 B, SHA-256 `72F5CFE575253EAFF31E27CE8F70B4CAAA079D2C42A4130515EECF7F0967115D` (Redragon K673 v2.0, K556 PRO v1.6.6, K618 v1.6.6; Machenike K500-B94W v1.6.7, K500E-B108 v1.6.6, K500B-B87 v1.0). `uninstall.dll` 84,992 B, `92FCF01ADA5CDB2F8A44D0220B2FCD75B1BE7C2C935759C2C51AC607C11C1C53`, identical in the three Redragon packages. `Lowerdev.dll` 57,856 B has two builds: `22A86300E4549180D2900FAF6B802FD92A47A5DBDA0B4EBF0971AFF98039BD45` ships with Redragon K629X **and** Machenike K500-B94W and K500B-B87 (cross-brand identical); the K618 package carries a different build (`F565B735…`).
- `KeyboardDrv.exe` sizes cluster tightly (2,078,720–2,144,176 B) but hashes differ per model — same engine, per-model builds.

### Family C — older BYK901 engine (Machenike K500B-B87)

- Payload: `OemDrv.exe` (1,959,424 B) + `Lowerdev.dll` + `KBGetKey.dll` (42,496 B, key-capture helper) + `MenuEx.dll` + `InitSetup.dll`.
- `Cfg.ini`: `Appdir=BYK901` — the appdir literally names the SinoWealth MCU label (SH68F90 = "BYK901" in sinowisp's table, see [`oem-chipsets.md`](oem-chipsets.md)); `VID= 0x258A`, `PID= 0x013B`; `PSD=0,0,0,0,0,0`; a simpler 13-row `LedOpt` table (`mode,speed,light` only).

### Family D — HFD/Huafenda "DeviceDriver" (Sonix SN32) — Machenike KT68

- Payload (from `KT68V2023.zip`): `DeviceDriver.exe` (1,938,432 B) + `device.xml` (device database) + `KeyboardLayout.xml` + `db\ledlayer_v1.data` (3,829,760 B animation database) + `mui.dll` + LibreHardwareMonitorLib (host-side screen rendering) + `language\*.lan`.
- `device.xml` lists **RK GK890 RGB** (`vid="0c45" pid="8006"`), **HS 98T RGB / HS 108T / HS 108T RGB** (`vid="05ac" pid="0256"`), and links its support pages to **`http://www.hfdic.com/`** — Huafenda (HFD), the Sonix rebrand house documented in [`oem-chipsets.md`](oem-chipsets.md). The companion tool in the same zip is the **HFD ISP Tool** (`UISettings.ini`: `ISPTitle=HFD ISP Tool`, `CheckDeviceCmd=AA42895AFF7162CC`, `SpecialPID` table `0x0C45:0x8006`, `0x05AC:0x024F`, `0x05AC:0x0256`, all `ChipName=SN32F24xB`, `FWName=SN32F240B_32.hex`, `CodeSecurity=1`) — a firmware flasher, never to be run or imitated.
- The KT68 family therefore sits on Sonix SN32F24xB silicon, next to the Aula S75 Pro / L99 (same "04" opcode family, [`aula.md`](aula.md)) and the RK GK890 / HS 98T boards.

### Brand × family table

| Installer (downloaded) | Engine family | Main binary | `Cfg.ini`/`KB.ini` identity | Wireless entry | Evidence |
| --- | --- | --- | --- | --- | --- |
| Redragon K673RGB-PRO Setup v2.0 | A — BYCOMBO4 | `OemDrv.exe` 2,642,944 B | `258a:010c` + `3554:fa09`, `Fw=24`, Psd `3,0,0,0,0,73` / `…ba` (PRO-MAX) | dongle in `KB.ini` | this note |
| Redragon K618-RGB Setup V1.6.6 | B — K916 | `OemDrv.exe` 2,078,720 B | `258a:0049`, `Appdir=BY-K816-106`, Psd `46,52,38,35,33,36` | not stated in Cfg.ini | this note |
| Redragon K556RGB-PRO Setup V1.6.6 | B — K916 | `KeyboardDrv.exe` 2,137,600 B | `258a:0049`, `appdir=RedragonKB`, Psd `2,0,0,0,0,94` | not stated in Cfg.ini | this note |
| Redragon K629-RGB (prior download, `redragon.md`) | B — K916 | `KeyboardDrv.exe` 2,134,528 B | `258a:0049`, `appdir=K622RGB`, Psd `2,0,0,0,0,91` | — | [`redragon.md`](redragon.md) |
| Machenike K500-B94W Setup V1.6.7 | B — K916 | `KeyboardDrv.exe` 2,134,528 B | `258a:0049`, `appdir=K500B94`, Psd `2,0,0,0,1,19` | "Tri-Mode" per name; ids not in Cfg.ini | this note |
| Machenike K500E-B108 Setup V1.6.6 | B — K916 | `KeyboardDrv.exe` 2,128,384 B | `258a:0049`, `appdir=RedragonKB`(!), Psd `2,0,0,0,1,d4` | — | this note |
| Machenike K500B-B87 Setup V1.0 | C — BYK901 | `OemDrv.exe` 1,959,424 B | `258a:013b`, `Appdir=BYK901`, Psd `0,0,0,0,0,0` | — | this note |
| Machenike KT68 Smart Screen V2023 | D — HFD/Sonix | `DeviceDriver.exe` 1,938,432 B | `device.xml`: `0c45:8006`, `05ac:0256`; ISP tool adds `05ac:024f` | — | this note; webkeyboard-kt68 |
| Machenike MKK_App_K500-B94.RGB.exe | B — K916 (named variant) | not unpacked | — | — | API record only |

The Machenike web driver (`webdriver.machenike.com`) is a **white-label WebHID platform ("witmod")**, not a Machenike-only product: the version-policy payload (base64 + XOR `witmod-config-0x5a`, decoded and saved) lists versions `v1`/`v2` and the customer domains `downloads.nsycagaming.com`, `keycool.vip`, `wraith.software`, `varosoftware.com`, `tryhard-software.com`, `glick.illumipc.com`, `silvermonkey.com`, with brand titles also mapped for **AULA online device**, Qwerty, FANTECH, Cidoo, Press Play HE, buruberi, Storia, ZF APP, 4FAN, kbdiy, itavaro, millersoftware, maroc4gaming. The app bundle is string-table-obfuscated (`vendorId`/`usagePage` symbols present, literal VID tables not extractable without deeper de-obfuscation — not established here).

## Device tables

### Family A — BYCOMBO4 / G5KB (`Fw=24`, 520-byte feature protocol; frame detail in [`aula.md`](aula.md))

| Brand | Model | Wired | Dongle | Interface / reports | Features | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Redragon | K673 RGB PRO (UCAL, 81-key 75%) | `258a:010c` | `3554:fa09` | vendor collection on both ids; 520-byte feature report id 6 | ~20 onboard effects (hw ids 0–31 per `LedOpt`), per-key custom (mode 0x80 class), 4 layers, knob (mute), `ShowPower=0` (no vendor battery read) | vendor `KB.ini` (this note) |
| Redragon | K673 RGB PRO MAX | `258a:010c` | `3554:fa09` | same | same | vendor `KB.ini` PRO-MAX folder (this note) |
| Redragon | K673 units reported in the wild | — | `3554:fa09` | — | does **not** answer the AULA/MCHOSE battery reads | BatteryHub unsupported list (#17 … #873) |
| Aula | F75 / H108 / F75 KR | `258a:010c` | `3554:fa09` | 520-byte feature id 6 | G5KB config; battery via Compx 17-byte query | [`aula.md`](aula.md); owner's unit |
| LEOBOG | Hi75C Pro | `258a:010c` | `3554:fa09` | same | same | [`oem-chipsets.md`](oem-chipsets.md) |
| Kreo | Swarm 75 | `258a:010c` | — | same | same | [`oem-chipsets.md`](oem-chipsets.md) |
| Cyberlynx | RX75 Pro | — | `3554:fa09` | G5KB device-info reply names it | battery via the shared fa09 read | BatteryHub PR #891 (tested) |

Model disambiguation on the shared ids: read the 6-byte firmware password (G5KB `info 02/82`); vendor `Psd` values state the expected bytes — `3,0,0,0,0,73` K673 PRO, `3,0,0,0,0,ba` K673 PRO MAX, `3,0,0,0,0,e1` Aula F75 (app config; the 3-mode unit read back `03 00 00 00 00 cd`, see [`aula.md`](aula.md)), `0x0b` F87 Pro, `0xa4` F99, `0xa3` Hi75C Pro, `0xbe` Kreo Swarm (identity probe byte 13, [`oem-chipsets.md`](oem-chipsets.md)). The last byte is the per-model/variant discriminator; it varies with connection mode on the F75, so read it, never assume it.

### Family B — "K916 RGB" keyboards on `258a:0049` (direct stream + 21 onboard effects)

| Brand | Model | Wired | Dongle | Interface / reports | Features | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Redragon | K629-RGB | `258a:0049` | not stated | HID feature (vendor page); direct stream per model | 21 effects (hw ids 0–31), per-key custom, `MaxEftKeyIndex=104` | vendor `Cfg.ini` (prior download) |
| Redragon | K556 RGB PRO (aluminium, wireless) | `258a:0049` | not stated (only `VID/PID` in Cfg.ini) | same | 21 effects, 104 keys, `ShowMusic=1`, ships a separate `Update.exe` | vendor `Cfg.ini` (this note) |
| Redragon | K618-RGB (Horus, 3-mode) | `258a:0049` | not stated | same | 21 effects, 10 brightness levels (`LightHW=0..9`), G-keys M1/M2 macro block (`MacroBufferNum=12`) | vendor `Cfg.ini` (this note) |
| Machenike | K500-B94 (wired) / K500-B94W (tri-mode) | `258a:0049` | not stated | interface 1 vendor **feature** report, 382 B (descriptor 381) | 21 effects (`LEDParam=07,23,…`), 5 WASD/gamer groups, 94-key ISO map, 126-LED matrix (indices 0–101 used) | vendor `Cfg.ini` (this note); K500LEDCONTROLLER |
| Machenike | K500E-B108 (8935 / BYK916 board) | `258a:0049` | — | same family | 21 effects, 108 keys, ships a SinoWealth firmware updater `Update_KB_…8935_USB_BYK916_20230425_V0105.exe` | vendor `Cfg.ini` + RAR payload (this note) |
| FL·ESPORTS | F11 | `258a:0049` | — | — | — | [`oem-chipsets.md`](oem-chipsets.md) (OpenRGB, disabled upstream) |

`258a:0049` is now documented on keyboards of four brands (Redragon ×3, Machenike ×2+, FL·ESPORTS) — the PID-reuse hazard that disabled OpenRGB's 0049/0016 detectors is real and growing. The 258a:010c and 258a:0049 lists must never be probed blindly; gate on the model byte / password.

### Family C — Machenike K500B-B87

| Brand | Model | VID:PID | Interface / reports | Features | Source |
| --- | --- | --- | --- | --- | --- |
| Machenike | K500B-B87 (87-key, wired) | `258a:013b` | feature reports via `Lowerdev.dll` (`SetFeature`/`GetFeature`) | 12 onboard effects (mode/speed/light only), 4 macro buffers | vendor `Cfg.ini` (this note) |

### Family D — Machenike KT68 (Sonix SN32F24xB, HFD DeviceDriver)

| Brand | Model | VID:PID | Interface / reports | Features | Source |
| --- | --- | --- | --- | --- | --- |
| Machenike | KT68 (classic, "KT68 RGB", strings `SONiX`) | `05ac:024f` (Apple VID clone; bcdDevice 0x0102) | iface 0: boot keyboard + **64-byte feature report id 0 = config channel**; iface 1: consumer/sys/NKRO/mouse + 3-byte input id 5 notifications (`ffff:0001`) | 19 effects + off + per-key custom (0x80), per-key colour table 144×4, 65×5 RGB smart screen (live + stored), key remap, macros, settings | webkeyboard-kt68 (hardware-cross-checked); ISP tool `SpecialPID` (this note) |
| Machenike | KT68 Smart Screen | driven by the same app; `device.xml` ids `0c45:8006` / `05ac:0256` | same family | screen layers (boot logo, CPU/GPU/net/clock/music host-rendered) | `device.xml` (this note) |
| Royal Kludge | GK890 RGB | `0c45:8006` | same app | same | `device.xml` (this note) |
| (other) | HS 98T RGB, HS 108T (RGB) | `05ac:0256` | same app | same | `device.xml` (this note) |
| Aula | S75 Pro, L99 | `0c45:800a` | 64-byte feature, same opcode family | same protocol class | [`aula.md`](aula.md) |

`05ac:024f` now hosts, besides Apple hardware: Keychron K3 v2, Valkyrie VK99, NuPhy Air60, Aula F108 Pro / S75 Pro / L99 dongles, Lofree receivers **and the Machenike KT68** — the single worst identity collision in this space. Match on product string + interface + an identity read before any write.

### Compx receiver ecosystem (VID 3554) — who answers what

Full mouse tables and the compx17/ff05 register protocols are in [`compx.md`](compx.md); this table adds only what this note changes or extends.

| Receiver / device class | VID:PID | Product kinds | Protocol class on the vendor collection | Notes |
| --- | --- | --- | --- | --- |
| "Compx 2.4G Wireless Receiver" (BYCOMBO4 dongle) | `3554:fa09` | keyboards: Aula F75/H108/F99 Pro/F87 Pro, LEOBOG Hi75C Pro, MCHOSE G75 Pro, **Redragon K673 (vendor-confirmed)**, Cyberlynx RX75 Pro | config: G5KB 520-byte feature frames (F75 class); battery: 17-byte report 0x08 (F75/Hi75C class), 20-byte `13 4a` frame (F99 Pro/G75 Pro class); K673 answers no known battery read | vendor `KB.ini` + BatteryHub + HaloBattery |
| Lofree receivers | `3554:fa0a`, `05ac:024f` | keyboards | 17-byte class with keyboard flag `0x80` at index 5 | [`compx.md`](compx.md) |
| Mouse receivers (VXE/VGN/LAMZU/Scyrox/ATK/…) | `3554:f5xx/fbxx`, `373b:xxxx` | mice | 17-byte report 0x08 class (`ff02:0002`); newer NK/8K models 64-byte `0x72` class (`ff05:0001`) | [`compx.md`](compx.md); 0x72 class is mouse-only in every source surveyed |
| Redragon Compx mice (M916/K1NG) | `3554:f54f` (dongle), `f54d` (cable) | mice | compx17 (report 8) | BatteryHub (MouseBatteryIndicator read); `f55d` receiver unconfirmed |
| Redragon Areson-family mice (M913/M915 and friends) | `25a7:fa07/fa08/fa4a` (+`fa0f`, `fa59`, `fa3f`, `fa99`, `fa61`) | mice | Areson 17-byte feature 0x08 ([`redragon.md`](redragon.md) family 5) — different VID, same "17-byte report 0x08" *shape* | BatteryHub; note `25a7:fa09` (Redragon M801P-RGB mouse) is an easy typo-collision with the `3554:fa09` keyboard dongle |
| Machenike mice on other silicon | `248a:ff4c`/`ff4e` (L7 Mix), `372e:101f`/`1020`/`104f` (L9 X1) | mice | L7: 21-byte feature 0x51, marker `8A 24 4E FF`; L9: EWEADN-style feature read with sequence number 2 | HaloBattery; BatteryHub (#207, #809) |
| Machenike G5 Pro | `2345:e02f` | mouse | no documented read | BatteryHub #460 |
| MCHOSE "GLW"/"QHW" receivers | `3837:3033`, `3837:1015`, `41e4:2001/2004` | keyboards/mice | 20-byte class / FF80 func-config reads | BatteryHub |

## Protocol families

Families A and B write to Sinowealth/SinoWealth "BYCOMBO" hardware; their common frame shapes were already established from OpenRGB/AulaToolkit/open-aula ([`aula.md`](aula.md), [`oem-chipsets.md`](oem-chipsets.md)). This note adds the vendor-package cross-links and the one newly documented frame (K500-B94 direct stream). Nothing here was measured on hardware by us.

### Family A — G5KB config over `258a:010c` and the `3554:fa09` dongle

- Transport, frame, commands, battery: exactly the BYCOMBO4/G5KB protocol of [`aula.md`](aula.md) (520-byte feature reports id 6, `06 <cmd> <sub> 00 <total> <idx> <lenLo> <lenHi>` + data, ~20 ms pacing; `03/83` matrix, `04/84` LED page, `0A/8A` effect colour table, `02/82` info/password, `11` reset (**avoid**)).
- What this note adds: the **K673** is a member. Its driver registers both `258a:010c` and `3554:fa09` with `Fw=24`, so the config protocol runs over the dongle exactly as AulaToolkit does for the F75. The `LedOpt` table (comment `//K916 RGB`, 20 rows: hw ids 1,3,2,19,15,13,20,16,18,5,7,17,12,8,28,30,14,29,0) selects onboard effects; `LedMask=0x22000`, `MaxEftKeyIndex=81`, `KeyNotToSet=81` (the knob).
- Battery: the vendor app reads none (`ShowPower=0`). Community evidence says the F75-class units answer the Compx 17-byte report-0x08 query on `ff02:0002` ([`compx.md`](compx.md)), while K673 units answer no documented battery read — probe order in [`compx.md`](compx.md) applies, and "no answer" must stay "no reading".
- Lighting capabilities: hardware modes + per-key custom (matrix page `03`, LED page `04`), colour order RGB, no direct software stream in this family.

### Family B — "K916 RGB" direct stream on `258a:0049`

- Transport: HID **feature** reports on the vendor collection of interface 1 (381-byte descriptor on the K500-B94; the K916/010c-class keyboards use larger descriptors — 520-byte class on the 010c boards). Windows writes pass a buffer of descriptor length + 1 with the report id first.
- Direct-stream frame (K500-B94, from K500LEDCONTROLLER, hardware-tested by its author; report id counted in):

| Offset | Value | Meaning |
| --- | --- | --- |
| 0 | `0x08` | report id |
| 1 | `0x0A` | command: real-time data stream (direct per-key colours) |
| 2 | `0x7A` | length low (378 & 0xFF) |
| 3 | `0x01` | length high (378 >> 8) |
| 4… | RGB ×126 | one triplet per LED, RGB order, LED indices 0–101 mapped on a 6×17 matrix |

  This is the same frame shape as the 010c direct report of [`oem-chipsets.md`](oem-chipsets.md) (`[1]=0x08, [6]=0x7A, [7]=0x01`, RGB from a fixed offset) — one Sinowealth BYCOMBO direct-stream template, per-model report id/offsets/LED count. The K500-B94 stores static colours on board (no daemon needed after a static write, per the project's README); treat any write as potentially persistent until proven otherwise.
- Onboard effects: 21 rows in every `Cfg.ini` of this family (`LedOptN=idx, hw_id, has_speed, has_light, direct, random, color`, hw ids 0–31, comment `//K916 RGB`); `LEDParam` gives the per-effect defaults (`07,44` = brightness 7, colour 44 on most models). Effect **selection** frames are not documented publicly — not established; a capture of the vendor app selecting an effect is needed (record: report id, command byte, effect index position, and whether a commit/apply frame follows).
- Model gating: the `PSD` 6-byte password (vendor values in the device tables above) is the discriminator between the five+ keyboards sharing `258a:0049`. Which command reads it back on 0049-class boards is not established (on the 010c/G5KB boards it is `06 82 …`, model byte at reply byte 13).
- Battery / polling rate: no public frame for any Family B keyboard (BatteryHub lists none). Not established.
- Dangerous: every package of this family ships an updater — Redragon K556 PRO `Update.exe` (2,140,176 B, MFC, `\UpdateTool_1.0\`) and Machenike `Update_KB_…8935_USB_BYK916_20230425_V0105.exe`. Do not execute, do not imitate their frames.

### Family C — Machenike K500B-B87 (`258a:013b`, BYK901)

- Frames not established (no public protocol; `Lowerdev.dll` exposes only generic `SetFeature/GetFeature/SetOutputReport/GetInputReport`). The `Cfg.ini` confirms 12 onboard effects and 4 macro buffers exist on board. A capture of the vendor app is required before any driver work.

### Family D — Machenike KT68 (Sonix "04" opcode family)

- Transport: 64-byte **feature** reports, report id 0, on interface 0's keyboard collection; every packet ACKed by a feature read whose `payload[3]` is `0x01` (ok) / `0xFF` (retry) / other (fail); 15 ms inter-packet gap. Transactions: `04 18` begin → `04 <op> [8]=blockcount` → data blocks (each 64 B, `AA 55` terminator at the payload end) → `04 02` end/commit → `04 F0` apply (lighting/keymap only; the live-screen path `0x35` skips `0xF0`).
- Opcodes (from webkeyboard-kt68, binary addresses cited there; confidence per its table): keymap `0x11`/`0x27` (9 blocks, 144 × 4-byte entries `00 factory | 02 mod,usage`), lighting parameters `0x13` (mode 0x00–0x13/0x80 custom, RGB bytes 1–3, colour-source byte 8, brightness byte 9, speed byte 10, direction byte 11, `AA 55` at 14–15; vendor slider range 0–30), per-key colours `0x23` (9 blocks, 144 × `[i, r, g, b]`, `AA 55` on top of entry 143) and read-back `0xF5`, custom live lighting `0x20` (8 blocks), screen live frame `0x35` (16 blocks, 325 × RGB + `AA 55`, volatile), stored animations `0x31`/`0x33` (frame count u16 LE, delay = `102 − speed`), macros `0x19`/`0x15` (medium confidence), settings `0x17` (game mode, alt-tab/alt-f4/win locks, layer toggle, light sleep, screen brightness), status/battery `0x61` (reply value in `payload[3]`; read once on one unit — inference).
- Effect names 1–19 from the driver's own English resources; factory reset walks 1–19. Colour order RGB (indirect but strong evidence; one red frame would settle it).
- This is the same opcode set as the Aula S75 Pro "Sonix 04" family ([`aula.md`](aula.md)): `18` begin, `02` end/save, `f0` apply, `13` lighting, `23` per-key, `f5` read per-key, `20` live, `11`/`27` keymap, `17` settings, `19`/`15` macros — one family across Aula and Machenike, with KT68-specific screen ops `0x31/0x33/0x35`.
- Dangerous: `0x02` persists the written section and `0xF0` applies it (avoid inside live loops, as with the Aula family); the sibling **HFD ISP Tool** in the same zip flashes `SN32F240B_32.hex` over the Sonix bootloader to `0c45:8006` / `05ac:024f` / `05ac:0256` with `CheckDeviceCmd=AA 42 89 5A FF 71 62 CC` — never send that command or anything like it; the KT68's own firmware update runs over the separate Sonix ISP path, which this protocol does not document.

### Compx receiver battery frames (recap for driver writers)

The per-class probe order and byte layouts are fully documented in [`compx.md`](compx.md) (17-byte report 0x08 class; 20-byte `13 4a` MCHOSE class; the Lofree `fa0a` variant; the silent-device rule). Additions from this note's sources: the Cyberlynx RX75 Pro on `fa09` is identified by the G5KB device-info reply (BatteryHub PR #891), and the Redragon `M801P-RGB` mouse enumerates as `25a7:fa09` — one hex digit away from the keyboard dongle `3554:fa09`, so never match on PID alone.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| K673 RGB PRO = BYCOMBO4/G5KB on `258a:010c` + `3554:fa09`, `Fw=24` | high | Read from the vendor's own `KB.ini` in two independent official downloads (redragonshop CDN and redragonzone zip, byte-identical installers) |
| K673 answers no documented battery read on `fa09` | high (behaviour) | BatteryHub issues #17…#873 list it as non-answering; consistent with `ShowPower=0` |
| Five+ keyboards of two brands share `258a:0049` with per-model `Psd` bytes | high (identities) | Vendor `Cfg.ini` files read directly (K629, K618, K556 PRO, K500-B94W, K500E-B108) + FL·ESPORTS F11 (OpenRGB) + K500-B94 (K500LEDCONTROLLER) |
| `InitSetup.dll` hash equality proves one installer lineage across brands | high | SHA-256 `72F5CFE5…` identical in six packages; hashes computed here |
| K500-B94 direct-stream frame (`08 0A 7A 01` + 126×RGB) | high | K500LEDCONTROLLER implements and tests it on hardware; consistent with the 010c-class frame shape (OpenRGB) |
| K618/K556 PRO/K500 wireless dongle PIDs | low | Not stated in any read `Cfg.ini`; must come from captures or device inventories |
| Family B onboard-effect selection frames | not established | Effect tables exist in `Cfg.ini` but no public frame layout; needs a vendor-app capture |
| Family C (K500B-B87 `258a:013b`) protocol | not established | Only the app's shape is known |
| KT68 protocol (transport, opcodes, screen) | high (as published) | webkeyboard-kt68 cross-checked against hardware; we add only the vendor-package corroboration (HFD ISP tool, device.xml) |
| KT68 colour order, `0x61` battery, direction encoding | medium | Indirect evidence in the source project; one-frame hardware tests would settle |
| Witmod web driver serves the listed brands | high | Policy payload decoded (XOR key read from the delivered JS) |
| BatteryHub/HaloBattery licence labels | high | GitHub API, checked 2026-12-13: both GPL-3.0 (BatteryHub's "MIT" labels for HaloBattery are wrong) |
| BYCOMBO4 writes persist on device | medium | F75 evidence in [`aula.md`](aula.md); not re-verified here |

## Implementation recommendation

- **Do not write a per-brand driver.** The Redragon/Machenike keyboards covered here belong to the families already planned: Family A = the G5KB pack/driver of [`aula.md`](aula.md) (add `258a:010c`+`3554:fa09` rows gated by model byte `0x73`/`0xba`), Family B = a small SinoWealth "BYCOMBO direct-stream" driver covering both the 010c class (existing OpenRGB knowledge) and the 0049 class (`08 0A 7A 01` 382-byte template), Family D = the Sonix "04" pack of [`aula.md`](aula.md) extended with the KT68 screen ops if a KT68 appears.
- **Protocol-pack candidates**: Family B static/per-key colours (fixed template + per-model report id/length/LED-count + `Psd` gate); Family D lighting parameters (`0x13`) and per-key table (`0x23`, `AA 55` sentinel) — both are fixed layouts with a one-checksum-free structure the pack format can express.
- **Needs real code**: G5KB config over the dongle (already planned for the F75); Family B effect *selection* (blocked until a capture); the KT68 ACK/retry discipline.
- **Safe to list** (read-only, gated): `258a:010c` (K673/Aula/LEOBOG/Kreo, model-byte gated), `3554:fa09` (config interface only, keyboard-class gated by the G5KB info reply), `258a:0049` only with a proven identity read (none published yet — until then keep experimental and read-only), `0c45:8006` / `05ac:0256` / `05ac:024f` only with product-string + interface matching (`SONiX`/`KT68 RGB`).
- **Verify on hardware first, read-only**: (1) read the 6-byte password/model byte on a real K673 over the dongle; (2) confirm whether any Family B keyboard answers a battery query (none documented); (3) one red frame on a KT68 to fix colour order; (4) passive listen on a `fa09` dongle with a K673 attached to see whether it pushes unsolicited battery frames like some keyboards do.
- **Never**: send the HFD ISP `CheckDeviceCmd` (`AA 42 89 5A FF 71 62 CC`) or anything to Sonix/SinoWealth bootloaders; run or imitate `Update.exe`, `UPDATE TOOL- 10 mins ECO.exe`, `Update_KB_…BYK916…exe`, or the Mix Driver's firmware path; write to any `05ac:024f`/`258a:0049`/`3554:fa09` device whose identity read does not match the pack; probe a `25a7:fa09` mouse with keyboard frames or vice versa.
