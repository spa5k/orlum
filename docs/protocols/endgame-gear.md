# Endgame Gear protocol notes

Endgame Gear is not one protocol but at least four families plus an undocumented keyboard line. The XM1 / XM1 RGB mouse (`22d4:1803`) speaks a 64-byte command / 1041-byte blob protocol (usage page `0xFF01`) whose sensor fields (4 CPI slots, LOD, ripple) have been byte-verified by differential testing, but whose **lighting offsets are not publicly located**. The OP1 / OP1 RGB / XM1r family (`3367:1903/1905/1906/1910`, usage page `0xFFA1`) uses 64-byte packets with a 32-byte passphrase handshake and 54 commands, including lighting commands (`kComLight`, `kComSetLedEffect`, `kComSetLedGain`, `kComsaveSettings`); the profile structure (118 bytes, with per-CPI-slot colours and a device-level RGB block at offsets 112-117) has been reconstructed from the official Electron tool's source but has never been exercised on hardware. No per-LED direct-colour protocol is publicly known for any Endgame Gear device, and nothing is known for the KB65HE keyboard beyond where its official firmware repos live. All facts below are untested on hardware in this project.

## Sources

| Source | URL | Licence / SPDX | Used for |
| --- | --- | --- | --- |
| Janlhin/Endgame_Gear_Web_Configurator `README.en.md` | https://github.com/Janlhin/Endgame_Gear_Web_Configurator/blob/main/README.en.md | GPL-3.0-or-later (repo `LICENSE`) | Family overview table, XM1 VID/PID/usage/report layout, XM1 restricted-write field list, protocol quick reference, official tool download URLs |
| same repo, `re/XM1_NOTES.md` | https://github.com/Janlhin/Endgame_Gear_Web_Configurator/blob/main/re/XM1_NOTES.md | GPL-3.0-or-later | XM1 command table (`A1 03/04/07/08`, `A0 08`), 1024 B blob @ offset 16, differential field table (CPI/LOD/ripple offsets), blob reorder layer, polling-rate hardware switch, lighting offsets "not located" |
| same repo, `re/FAMILY4_NOTES.md` | https://github.com/Janlhin/Endgame_Gear_Web_Configurator/blob/main/re/FAMILY4_NOTES.md | GPL-3.0-or-later | OP1/XM1r family: device filter, packet offsets, 54-command `kCom*` table, 32-byte passphrase, retry counts, danger-command list, 118-byte profile struct |
| same repo, `docs/official-product-catalog.md` | https://github.com/Janlhin/Endgame_Gear_Web_Configurator/blob/main/docs/official-product-catalog.md | GPL-3.0-or-later | Firmware/tool versions for 16 mice, official CDN URLs, GitHub org repo list (KB65HE / KB65HE-8k), 8k-family PIDs |
| johanneszab/vole (4k wireless protocol RE, referenced as the 4k-family basis) | https://github.com/johanneszab/vole | open source (per repo) | 4k wireless family protocol (`0xA1`/`0xA0`, blob @16) — cited through the Janlhin notes; not independently fetched |
| qsxcv/UnofficialEGGWebConfig | https://github.com/qsxcv/UnofficialEGGWebConfig | AGPL-3.0 (per Janlhin MANIFEST notes) | 8k-series PIDs (`1964`/`1966`/`1976`/`1978`/`1980`) and CPI/LOD ranges |
| Endgame Gear official Electron tool **XM1r Configuration Software 1.2.2 beta** (downloaded, unpacked statically — see Vendor software) | https://img.endgamegear.com/products/xm1r/downloads/xmr1r-configuration-software-1.2.2_beta.zip | vendor software (facts only) | Direct verification of packet constants (`OS_PACKET_ADJUST` 1, command/packet-id/payload offsets, PAYLOAD_SIZE 59, retries 10), passphrase string, `kCom*` enum values, device filter `0x3367 / 0xFFA1 / 0x00A5` |
| EndgameGear GitHub org | https://github.com/EndgameGear | vendor repos | Official per-model firmware/tool repos; `KB65HE` and `KB65HE-8k` keyboard repos exist (contents not inspected further) |
| Endgame Gear downloads page | https://endgamegear.com/pages/downloads | vendor page (facts) | Tool/firmware index; curl is rate-limited (429), CDN `img.endgamegear.com` is not |

No OpenRGB file was used — OpenRGB has no Endgame Gear controller. libratbag, openrazer, liquidctl and HeadsetControl have no Endgame Gear support either (grep-verified).

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Endgame Gear XM1 / XM1 RGB | mouse | 22d4:1803 | HID feature reports, usage page 0xFF01 usage 0x0002 (interface 1 collection) | egg_xm1_blob | Janlhin XM1_NOTES (hardware-verified) |
| Endgame Gear XM1r | mouse | 3367:1903 | HID feature reports 64 B, usage page 0xFFA1 usage 0x00A5 | egg_family4 | Family4 notes + official app source |
| Endgame Gear OP1 / OP1 RGB | mouse | 3367:1903, 3367:1905, 3367:1906, 3367:1910 | HID feature reports 64 B, usage page 0xFFA1 usage 0x00A5 | egg_family4 | Family4 notes + official app source (OP1 and OP1 RGB share the PIDs; `1910` = wireless-capable variant) |
| Endgame Gear OP1 8k / Purple Frost | mouse | 3367:1964 (Purple Frost: 1976 per qsxcv) | HID feature reports, usage page 0xFF01 | egg_4k_8k | Janlhin catalog + qsxcv |
| Endgame Gear XM2 8k | mouse | 3367:1966 | HID feature reports, usage page 0xFF01 | egg_4k_8k | Janlhin catalog + qsxcv |
| Endgame Gear OP1 8k v2 / Raw Input | mouse | 3367:1978 | HID feature reports, usage page 0xFF01 | egg_4k_8k | qsxcv + Janlhin catalog |
| Endgame Gear XM2 8k v2 | mouse | 3367:1980 | HID feature reports, usage page 0xFF01 | egg_4k_8k | qsxcv |
| Endgame Gear XM2w 4k / OP1w 4k (v1) | mouse | 3367:1968/1969 (mouse), 3367:1970 (dongle); OP1w 4k mouse 22d4:1972 | HID feature reports, usage page 0xFF01 | egg_4k_8k | Janlhin README/catalog |
| Endgame Gear XM2w 4k v2 / OP1w 4k v2 | mouse | 3367:1982/1981, 1984; dongle 1970 | HID feature reports, usage page 0xFF01 | egg_4k_8k | Janlhin README |
| Endgame Gear XM2we / OP1we | mouse | 3367:1960 (cable) / 3367:1962 (OP1we) / 3367:1961 (dongle) | HID feature reports 17 B, usage page 0xFF02 | egg_we_eeprom | Janlhin README + okms/xm2we-linux (cited) |
| Endgame Gear KB65HE | keyboard | not confirmed | USB HID (proprietary) | egg_kb65he (unpublished) | EndgameGear/KB65HE repo exists; no protocol docs |
| Endgame Gear KB65HE 8k | keyboard | not confirmed | USB HID (proprietary) | egg_kb65he (unpublished) | EndgameGear/KB65HE-8k repo exists; no protocol docs |
| Endgame Gear XSTRM | microphone | not confirmed | USB | unknown | catalog lists it; no data |

Note on the OP1 8k PID table: qsxcv lists OP1 8k `0x1964`, XM2 8k `0x1966`, OP1 8k Purple Frost `0x1976`, OP1 8k v2 `0x1978`, XM2 8k v2 `0x1980`; the Janlhin README matches. VID `0x22D4` is documented both for XM1 and (per the catalog) for the original OP1w 4k; `0x3367` covers XM2we/4k/8k/family4. VID/PID confidence is Medium-High except XM1 (`22d4:1803`, hardware-confirmed by the Janlhin project).

## Protocol families

### 1. `egg_xm1_blob` — XM1 / XM1 RGB (`22d4:1803`, firmware 2.29)

Config channel: two HID **feature** reports on the `0xFF01:0002` collection of interface 1.

- `0xA1` — 64-byte command/short reports. First bytes of the report as sent: `A1 <cmd> 00 00`.
- `0xA0` — 1041-byte bulk report (16-byte header + 1024-byte config blob at **offset 16** + report id accounting). Writes go through `HidD_SetFeature` (1041 bytes); reads issue a 64-byte `A1 07` request and then read 1041 bytes back with `HidD_GetFeature`.

Commands (4 total; byte 1 of the `0xA1` report):

| Command | Direction | Meaning |
| --- | --- | --- |
| `0x03` | read | Read one status byte (payload-free; reply value used as the blob write's `buf[5]` parameter; value equals `blob[0]` of the read-back data) |
| `0x04` | write | Write that single byte back (`A1 04 00 00 00 <value>`, then 1500 ms settle) |
| `0x07` | read | Trigger the 1024 B blob read (`A1 07 00 00` + zeros; no payload — harmless) |
| `0x08` | write | Blob write: 1041-byte `0xA0` report, `buf[5]` = the byte from `0x03`, blob at offset 16; followed by `Sleep(80)` |

The official transaction is: `03` (read byte) → `07` (read blob) → [modify] → `08` (write blob) → `04` (write byte). Blob bytes not covered by the vendor's write-reordering table are zeroed by the official writer itself, so a read-modify-write that keeps every unmodified byte at its read-back value is provably lossless.

Field offsets inside the 1024 B blob (wire layout, byte-verified by differential captures on hardware):

| Offset | Meaning | Encoding |
| --- | --- | --- |
| 0x00 | Status/`buf[5]` byte (echoed by cmd `03`/`04`) | unknown semantics; must be round-tripped unchanged |
| 0x032 | Active CPI slot index | 0-based 0-3 |
| 0x033 / 0x03C / 0x051 / 0x05B | CPI slot 1/2/3/4 enabled | `0x00` = on, `0xFF` = off (inverted) |
| 0x034-0x037 / 0x03D-0x040 / 0x052-0x055 / 0x05C-0x05F | Slot 1/2/3/4 CPI X,Y | u16 LE, raw values (1150 DPI = `7E 04`); firmware reads X only — Y is stored but unused |
| 0x046 | Lift Cut-Off | `value = 5×mm − 4` (3 mm = `0x0B`, 2 mm = `0x06`) |
| 0x057 | Ripple control | `0x00` off / `0x01` on |

All 23 bytes above (0x032, 0x033, 0x03C, 0x046, 0x051, 0x057, 0x05B, and the 16 CPI bytes) are the only fields with verified semantics.

- **Lighting: not located.** The vendor UI has a Lights page (Mode / Speed / Strength + wheel/logo/bottom LED colours + per-CPI-slot indicator LEDs), but the corresponding blob offsets were never found; differential tests never moved them (the `0x06B + 7n` 6-entry table with values 2/4/16/8 is a candidate but unconfirmed). **No per-LED direct-colour protocol is known for XM1 RGB.**
- Polling rate: a 3-position hardware slide switch on the underside (250/500/1000 Hz; no 125 Hz), read via GPIO — not in the blob, not software-settable. Changing it leaves the blob byte-identical.
- Colour byte order: n/a (lighting fields unknown). Checksum: none. Keep-alive: none.
- **Save to flash:** blob writes update the device's active configuration and persist (the project documented a real incident where an all-zero blob write wiped a user's DPI permanently). There is no separate save command; the `0x08`+`0x04` pair **is** the save. Never send any payload-bearing `0xA0` on this platform without a full read-back echo.
- Non-lighting: debounce/angle-snap/smoothing offsets unknown; sensor = PixArt PMW3360-generation (XM1).

### 2. `egg_family4` — OP1 / OP1 RGB / XM1r (`3367:1903/1905/1906/1910`, usage page `0xFFA1`, usage `0x00A5`)

Framing (64-byte feature reports; WebHID offsets, i.e. without the report-id byte — the vendor's own constants are one higher because they include the report id slot):

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | Report id slot (`0x00` when written via node-hid-style buffers) |
| 1 | 1 | Command (`COMTYPE`/`kCom*` id) |
| 2 | 1 | Packet sequence id |
| 3-63 | 61 | Payload (vendor constant PAYLOAD_SIZE = 59 with their offset scheme; firmware chunks are 57 bytes) |

Handshake (mandatory before any other command succeeds): command `kComSetPasswd` (19) with the 32-byte passphrase `GEGJGYIKDCGBE9DWDKB27EAA7K9Z5J1P` copied into the payload, then `kComQueryFirmwareVersion` (17) → major/minor/build at payload bytes 0-2. Retries: up to 10 sends, 10 reads (looser timing than the 4k family's 4 retries).

Command table (54 ids; the ones relevant to lighting/settings are bolded): 1 **kComLight**, 2 **kComQueryLight**, 3 kComMouse, 4 kComQueryMouse, 5 kComKeyboard, 6 kComQueryKeyboard, 7 kComLCD, 8-11 firmware/macro download, 12 kComActivateProfile, 13 kComQueryProfile, 14/15 macro key, 16/27/28 exe-path (PC-side profiles), 17 kComQueryFirmwareVersion, 18 kComResetFirmware, 19 kComSetPasswd, 20 kComAck, 21 kComResponse, 22 kComWriteFlash, 23/26/33/34 name, 29/30 serial time, 31/32 macro, 35 kComclearFlash, **36 kComsaveSettings**, 37 kComresetMouse, 38 kComcloseMouse, 39 kComQueryMemoryData, **40 kComSetLedEffect**, 41/42 scan/measurement data, **43 kComSetLedGain**, **44 kComSetBackgroundEffect**, **45 kComSetSyncronizeLEDStart**, 46 kComGetSupporters, 47 kComGetInfo, 48 kComFirmwareUpgrade, 49 kComFirmwareSetup, 50 kComFirmwareUpload, **51 kComQueryProfileData**, 52 kComSetProfileData, 53 kComQueryAnalogData, 54 kComLast.

Profile structure returned by `kComQueryProfileData` (118 bytes, reconstruction from the official tool's JS; never verified on hardware):

| Offset | Field | Notes |
| --- | --- | --- |
| 0 | transferFlags | |
| 1 | profileIndex | |
| 2 | activeProfile | |
| 3 | maxProfile | |
| 4-11 | cpi | 4 × u16 LE |
| 12-15 | profileFlags (u32 LE) | bit 3 angle snapping, bit 5 motion sync smooth, bit 6 ripple control, **bit 12 RGB enabled**, bit 14 motion sync responsive, bit 15 slam-click filter |
| 16 | cpiIndex | |
| 17 | pollrateIndex | 0=1000, 1=500, 2=250, 3=125 Hz |
| 18-20 | pollRates | 3 × u8 |
| 21-22 | sensitivity X / Y | |
| 23 | dcuThreshold | lift-off distance |
| 24 | acceleration | |
| 25 | angleSnap | |
| 26 | jitterCorrection | |
| 27-38 | per-slot CPI colour | 4 × (R,G,B) at 27/31/35 (R at 27, G at 31, B at 35 blocks) |
| 39-45 | buttonRemap | 7 × u8 |
| 46-47 | lcdBrightness / lcdContrast | |
| 48-49 | winPointerSpeed | |
| 50-63 | hidUsage | 7 × u16 LE |
| 64-70 | modifier | 7 × u8 |
| 71-102 | profileName | 32 bytes UTF-16, NUL padded |
| 103-110 | cpiY | 4 × u16 LE |
| 111 | wirelessMode | |
| 112-117 | **rgbMode / R / G / B / brightness / speed** | OP1 RGB only |

- Lighting capability in this family: **device-level only** — one RGB mode + one colour + brightness + speed in the profile, plus `kComSetLedEffect`/`kComSetLedGain`/`kComSetBackgroundEffect`/`kComLight` commands whose payload layouts are not decoded. No per-LED direct-colour protocol is known.
- Colour byte order: R/G/B blocks per the struct above (unverified on hardware).
- Checksum: none. Keep-alive: none observed in the tool (sleeps of ~10 ms between packets; retries on failure).
- **Save to flash:** `kComsaveSettings` (36) persists settings; `kComWriteFlash` (22), `kComclearFlash` (35), `kComFirmwareUpgrade/Setup/Upload` (48-50), `kComResetFirmware` (18) and `kComExePath*` (16/24/25/27) are dangerous device-modifying commands — never send them. `kComSetProfileData` (52) writes the profile (persisting not confirmed).
- Non-lighting: battery + charging via wireless telemetry (block-4 replies: payload[4] = mode, payload[5] = battery raw with bit 7 charging, payload[6]/[7] = mouse/dongle level), polling rate index, CPI 4 slots (XM1r up to 19000, OP1 up to 26000), LOD 1/2 mm, button remap 7 buttons.

### 3. `egg_4k_8k` — XM2w/OP1w 4k (v1/v2) and the 8k wired family (summary)

Documented fully by the vole project and reimplemented by the Janlhin tool; summarised here because it shares the XM1 frame and confirms the lineage (the 8k tools' PDB paths literally continue the same MFC template: `K26_046_config_v1.12_8k_motion_jjitter`):

- Usage page `0xFF01`; 64-byte `0xA1` command channel with 13 commands (`0x0F` probe/wake, `0x0D`/`0x0E` firmware info, `0xB4` battery, `0x12` read blob, `0x13` factory default, `0x14` sensor block, `0x15` performance block, `0x16` key block ×2, `0x70`/`0x71`/`0x72` pairing, `0x11` whole-blob write on 8k), status byte at report byte 1/2 (`0x01` ok, `0x03` busy — retry, `0x07` n/a, `0x08`/`0x11` asleep), 1024-byte config blob at offset 16 of the 1041-byte `0xA0` report.
- Blob offsets verified against the official tool: CPI slots at `0x23 + 5n` (5 bytes: XY-enable + X:u16 + Y:u16), keys at `0x37 + 7n` (4k) / `0x3D + 7n` (8k), glass mode `0x6F`. Writes persist.
- Lighting: the 4k tool v1.02 has an LED tab that is template-only with no protocol implementation — i.e. lighting is unimplemented even in the official tool, and no public capture-based lighting documentation exists for this family either.

### 4. `egg_we_eeprom` — XM2we / OP1we (summary)

17-byte feature reports `0x08` (out) / `0x09` (in) on usage page `0xFF02` with a `(0x55 − Σ) & 0xFF` checksum; configuration lives in EEPROM `0x00-0xB4` (181 bytes), CPI 8 slots, polling 125-1000 Hz one-hot mask, key matrix records. Verified on hardware by the XM2we-linux project and (2026-11) by the Janlhin project on cable and dongle. Lighting: not covered by any source used here (XM2we has a logo LED; its control bytes were not documented in the consulted notes).

### 5. KB65HE keyboard — unknown

The KB65HE / KB65HE 8k hall-effect keyboards are controlled by Endgame Gear's desktop software; no open-source implementation, capture or protocol description exists (searched: OpenRGB, libratbag, openrazer, GitHub, the Janlhin project). The vendor hosts `EndgameGear/KB65HE` and `EndgameGear/KB65HE-8k` GitHub repos (firmware/tools per the product-catalog survey). Per-key RGB protocol: unknown.

## Vendor software

- **XM1r Configuration Software 1.2.2 beta** — downloaded from the official CDN (`https://img.endgamegear.com/products/xm1r/downloads/xmr1r-configuration-software-1.2.2_beta.zip`, 74,505,144 bytes zip → 75,072,003 byte Inno Setup exe). Extracted statically with innoextract (no execution): an **Electron/Angular app with unpacked sources** at `app/resources/app/main-es2015.js` (554 KB) plus a `.map`. Facts verified directly in the source: packet constants (`OS_PACKET_ADJUST=1`, command offset, packet-id offset, payload offset, `PAYLOAD_SIZE=59`, `REPORT_LENGTH=64`, 10 retries), the passphrase string, the full `COMTYPE` enum (kComLight=1 … kComLast=54, kComsaveSettings=36, kComSetLedEffect=40, kComSetLedGain=43, kComSetBackgroundEffect=44, kComSetSyncronizeLEDStart=45, kComQueryProfileData=51), and the device filter (VID `0x3367`, usage page `0xFFA1`, usage `0x00A5`, PIDs `0x1903`/`0x1905`/`0x1906`/`0x1910`). No proprietary DLL: the protocol lives in the JS.
- **XM1 Configuration Software v1.09** — not downloaded here (InstallShield Basic MSI with a proprietary `ISSetupStream` overlay; needs the dedicated `pawstas80/Unpacker` tool). The Janlhin project's static analysis documents its contents: `XM1 Configuration Software.exe` (1,988,608 B, MFC, PDB `K25AB V0.25 - K25B`), firmware `xm1_fw_v2.29.fub` (22,568 B, encrypted payload), `Resources\Config.ini` (AutoStartAP/DataPath only), no vendor DLL (protocol in the main exe).
- **OP1 / OP1 RGB Configuration Software 1.6.400** — not downloaded (same Inno/Electron family as the XM1r tool; its constants were recovered from the XM1r app and cross-documented in FAMILY4_NOTES; URL: `https://img.endgamegear.com/downloads/Endgame-Gear-Configuration-Software-OP1-and+OP1-RGB-1.6.400.exe`).
- **XM2 8k Configuration Tool v1.12** — not downloaded here; catalogued with SHA256 `580a47db…` (2,146,304 B) by the Janlhin project, identified as the same MFC/`0xA1` framework as the 4k tools.
- Official per-model firmware/tool repos exist under github.com/EndgameGear (XM2w-4k, XM2w-4k-v2, XM2-8k, OP1-8k, OP1-8k-v2, OP1w-4k/-v2, OP1-8k-Purple-Frost-LE, **KB65HE**, **KB65HE-8k**); the 2020-era products (XM1/XM1r/XM2we/OP1we) have no repos. Downloads require EULA consent on the website but the CDN is direct.
- No loadable third-party SDK DLL is shipped by any Endgame Gear tool examined (hidapi is statically linked in the 4k tools; the Electron tools use node-hid/WebHID).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| XM1 VID/PID, usage page, 4-command set, blob layout, field table | High | Hardware-verified by differential testing in the Janlhin project (23 fields), reproduced here with their documentation |
| XM1 lighting offsets unknown | High | Explicit, repeatedly-tested negative result (lighting diffs never located) |
| XM1 polling rate is a hardware switch | High | Physical device label photos + zero-blob-change differential |
| XM1 blob writes persist (flash-like) | High | Documented zero-blob incident that wiped a user's config |
| Family4 packet framing, passphrase, 54-command enum | High for constants | Read directly from the official Electron app source (also extracted here); Medium for behaviour — zero hardware contact ("recognition-grade, not hardware-verified" per the second RE project) |
| Family4 118-byte profile struct incl. RGB fields at 112-117 | Medium | Reconstructed from minified-but-sourcemapped JS by two same-source projects; never exercised on hardware |
| `kComsaveSettings` (36) persists settings | Medium-High | Name + flash-family commands around it; not hardware-verified |
| 4k/8k family blob offsets and status codes | High (as reported) | Byte-verified against the official v1.02 tool by the Janlhin project; taken from their notes, not independently verified here |
| XM2we 17-byte checksummed EEPROM protocol | Medium-High | Two independent implementations (xm2we-linux, daviddwtwk/xm2we-util) + hardware verification reported; not read in full here |
| KB65HE protocol unknown | High | No public source found in any project searched |
| OP1 RGB per-key direct colours do not exist publicly | High | No evidence anywhere; profile struct shows device-level RGB only |

## Implementation recommendation

- **Not implementable today for lighting, except possibly family 4.** No Endgame Gear family has a documented per-LED direct-colour path. The only plausible near-term lighting target is **OP1 RGB** (`egg_family4`): the handshake + `kComQueryProfileData`/`kComSetProfileData`/`kComsaveSettings` path with the rgb fields at offsets 112-117 would give device-level static colour — but it needs a real owner-hardware verification pass first (the profile struct is same-source reconstruction, never hardware-tested), and Lightsmith must whitelist only `SetPasswd`/`QueryFirmwareVersion`/`QueryProfileData` (+ optionally a carefully reviewed `SetProfileData`) while blocking `kComWriteFlash`/`kComclearFlash`/`kComFirmware*`/`kComExePath*` outright.
- **XM1 (`egg_xm1_blob`)** is attractive for non-lighting properties (4 CPI slots, LOD, ripple — the field table is hardware-verified) but delivers no lighting. If Lightsmith ever implements it, follow the echo-write discipline (write back only bytes read from the device, `0x03`→`0x07`→patch→`0x08`→`0x04`) and treat every `0xA0` write as a config flash.
- **4k/8k and WE families**: document-only; they solve sensor/battery/polling, not RGB. The vole/xm2we implementations are the reference if Lightsmith wants pointer properties on those models.
- **KB65HE**: requires an owner-supplied USB capture (the vendor's Electron software would be the capture target). No implementation path until then.
- A generic "protocol pack" does not fit any Endgame Gear family: all of them need handshakes, retries, read-modify-write blobs or session state — real drivers, not fixed packet templates.
