# Phanteks protocol notes

Phanteks is unlike the other brands in this survey: the majority of its RGB portfolio — D30/T30/M25 fans, Glacier waterblocks, Neon strips, case lighting kits, and the PH-PWHUB_02 RGB/D-RGB Expansion Hub — has **no USB transport at all**. These are analog 5 V addressable-LED passthrough products that are lit by whatever drives their 3-pin D-RGB input, which in practice is a motherboard ARGB header (or a NexLinq Hub output); there is no packet protocol for Lightsmith to implement, and OpenRGB (checked: zero Phanteks references in the entire source tree) does not support the brand. The USB-controllable Phanteks products are the **NexLinq family**: the NexLinq Hub (PH-NLHUB_01/_02, fan PWM + lighting + Windows Dynamic Lighting passthrough, controlled by the Phanteks NexLinq Windows app) and the Matrix 600/900 LED curtain displays and LCD6/7/10-HD screens. Only one Phanteks protocol is publicly documented to implementation quality: the **Matrix900** USB HID protocol, reverse-engineered by the MIT-licensed NexTuxLinq project (device `2e3c:6500`, usage page `FF1B`, 64-byte reports, 51-report framebuffer transactions). The NexLinq Hub's own lighting/fan packets are not publicly documented — the vendor app is a .NET 8 application whose device library would have to be captured against real hardware. Best first position for Lightsmith: treat Phanteks hardware as motherboard-ARGB passthrough (covered by motherboard vendors), optionally implement the Matrix900 display protocol from the verified open-source notes, and gather captures for the NexLinq Hub before writing any code for it.

## Sources

- **NexTuxLinq** (MIT licence; independent Linux implementation of the Phanteks NexLinq app for Matrix900) — https://github.com/anoraknophobia/NexTuxLinq, in particular `docs/protocol.md`, whose Matrix900 USB protocol notes are marked Verified/Inferred/Unknown per claim. All Matrix900 byte-level facts below come from that document.
- **KLand Studio** Phanteks LCD6-HD Linux reverse engineering (independent, methodology credit to NexTuxLinq): https://klandstudio.net/labs/phanteks-lcd6-linux/ — separate hardware, separate protocol; listed for completeness.
- **Phanteks official** — NexLinq Hub product page https://phanteks.com/product/nexlinq-hub-black (hub specifications, ports, software links), NexLinq software page https://phanteks.com/nexlinq/, manual https://phanteks.com/manuals/NexLinq_Hub_Manual_v1.0.pdf and https://phanteks.com/manuals/NexLinq_Hub_V2_Manual_v1.0.pdf, software zip https://phanteks.com/NexLinq/Phanteks_NexLinq_Software.zip (v1.5.1.3, downloaded and statically unpacked), End-of-life list https://phanteks.com/eol/ (documents the RGB/D-RGB Expansion Hub PH-PWHUB_02 as hub/retail product).
- **OpenRGB** (read-only clone at `D:\LightsmithRE\_src\OpenRGB`, commit `fbe93df`, 2026-12-12): grep for `Phanteks` across the whole tree returns **no matches** — there is no Phanteks controller, no detector, and no SPDX-tagged Phanteks file. Nothing in OpenRGB may be cited for Phanteks.
- libratbag, openrazer, HeadsetControl, VIA keyboards, liquidctl clones (all in `D:\LightsmithRE\_src\`): no Phanteks devices.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Phanteks Matrix900 LED curtain display (90×10) | other | 2e3c:6500 | USB HID vendor page `FF1B`, report id `0x01`, 64-byte reports | Matrix900 (NexLinq) | NexTuxLinq docs/protocol.md |
| Phanteks Matrix600 display / Matrix 600 Upgrade Kit | other | 2e3c:???? (unverified) | USB HID (assumed) | Matrix-family (unverified) | Phanteks product page; PID not published |
| LCD6-HD 5.5″ display | other | 2e3c:???? (unverified) | USB HID | LCD6-HD (separate protocol) | KLand Studio; Phanteks product page |
| LCD7-HD display | other | 2e3c:???? (unverified) | USB HID | LCD7-HD | NexLinq release notes (app supports it) |
| LCD10-HD display (EX6/EX6 Ultra) | other | 2e3c:???? (unverified) | USB HID | LCD10-HD | NexLinq release notes (app supports it) |
| NexLinq Hub (PH-NLHUB_01, PH-NLHUB_02) | fan_hub | 2e3c:???? (unverified) | USB HID (app + Windows Dynamic Lighting input) | NexLinq Hub (undocumented) | Phanteks product page specs |
| Glacier One M25 LCD / M25G2 / D30 / D30 X2 AIOs | cooler | — (pump/fan control via NexLinq Hub; head LCD via own USB where present) | mixed | Undocumented | Phanteks product pages |
| D30 / T30 / M25 / M25G2 fans | fan_hub→led_strip | — | none (5 V D-RGB passthrough, Linq6 daisy-chain) | — (analog ARGB) | Phanteks manual/product pages |
| Glacier D-RGB waterblocks/reservoirs/distro plates | led_strip | — | none (5 V D-RGB passthrough) | — (analog ARGB) | Phanteks product pages |
| Neon D-RGB strip, case lighting kits (NV5/NV7/NV9) | led_strip | — | none (5 V D-RGB passthrough) | — (analog ARGB) | Phanteks product pages |
| RGB/D-RGB Expansion Hub (PH-PWHUB_02) | light | — | none (SATA power; D-RGB + RGB header passthrough, remote) | — (analog passthrough) | Phanteks EOL list, manual |
| WireView II (Phanteks Edition power/thermal card) | other | 0483:5740 | USB CDC serial (STMicroelectronics) | WireView (telemetry only, no lighting) | `WireViewDeviceLib.dll` strings in vendor app |
| Enthoo 719 / Evolv X2 / XT cases with D-RGB | light | — | none (D-RGB passthrough inputs) | — (analog ARGB) | Phanteks product pages |

Rows with `????` mean the USB product id exists but was not extractable from the vendor app binaries by static string inspection (numeric HID ids are IL constants, and the app was not decompiled per the ground rules). Do not guess them; obtain them from a live enumeration before use.

## Protocol families

### Family 1 — Matrix900 display (`2e3c:6500`) — the only fully documented Phanteks protocol

All facts from NexTuxLinq `docs/protocol.md` (each claim hardware-verified there against a physical device; this survey adds nothing unverified).

Transport: USB HID, vendor-defined usage page `0xFF1B`, usage `0x91`; report id `0x01`; total numbered report size 64 bytes (63 payload); interrupt OUT `0x01`, interrupt IN `0x82`, 64-byte endpoint packets, 1 ms polling; USB 2.0 high speed. **The device echoes every accepted report on the IN endpoint** — a transaction is only complete when all echoes arrived. No checksum/integrity field is known.

Commands (byte 0 = report id `0x01`, byte 1 = command):

| Cmd | Purpose | Layout |
| --- | --- | --- |
| `0x01` | Live telemetry | `[5]=0x14 length marker, [6]=CPU temp °C, [7]=GPU temp °C, [9-10]=RPM big-endian, [21-24]=Unix timestamp big-endian, [25]=0x07 marker` |
| `0x02` | Free-text data for Time/Date widget | `[5]=len+1, [6]=0x00, [7…]=ASCII, padded `0xFF`` |
| `0x03` | Widget slot configuration | `[2]=slot count, [4]=slot index, [5]=0x22 (unknown constant), [6]=layout id, [7]=widget category, [8]=widget id, [9…]=widget options` |
| `0x04` | Brightness | `[5]=0x01, [6]=value`; value = `round(60 + (pct−1)·120/99)`, e.g. 10 % → `0x47`, 100 % → `0xB4`; applies immediately |
| `0x05` | Framebuffer transfer | init report `01 05 FF 00 00 01 01 00…`, then 49 data chunks, each `[2-3]=chunk index big-endian, [5]=payload length+2 (0x3A, last 0x0E), [6]=0x5A (width 90), [7]=0x0A (height 10), [8…]=up to 56 RGB888 bytes` |
| `0x03` (final) | Activation/commit | exact captured frame `01 03 01 00 00 22 01 04 01 01 02 FF FF FF 00 00 00 FF 00 64 00` |

A complete display update is exactly **51 reports: 1 init + 49 chunks + 1 activation** (2700 bytes = 90×10 RGB888, row-major, mirrored horizontally relative to the physical case). Partial/chunked updates are unknown — send complete transactions only. Nothing here is persistent storage; the display keeps the last frame but brightness/framebuffer interaction after `0x04` is not guaranteed.

Widget/layout catalogue (slot layout ids `0x01`–`0x0B`, widget categories `0x01` time/date, System Data widget ids `0x00` variant-one, `0x01` bar, `0x03` background bar, `0x04` overview, `0x05` pump, `0x06` graph; CPU/GPU/FAN source selectors `0x01/0x02/0x04`) is tabulated in the NexTuxLinq document — reuse it verbatim rather than re-deriving.

### Family 2 — NexLinq Hub (`PH-NLHUB_01`/`_02`) — USB HID, undocumented

Vendor facts (product page + manual): 79×45×15 mm, 2× SATA power (12 V 9 A, 5 V 9 A, 100 W); inputs are Linq6 mainboard adapter, USB (NexLinq app), USB (Windows Dynamic Lighting); outputs are 2× Linq6 ports (12 V 1.5 A each) and 1× combined 4-pin PWM + D-RGB 3-pin JST port (5 V 3 A). The app provides PWM fan curves (CPU/GPU temperature sources), curated lighting effects, and dynamic preset themes. **No byte-level protocol is public**: NexTuxLinq explicitly does not target the hub, and static inspection of the vendor app found no readable device tables (the app's device ids are compiled constants). It supports a Windows Dynamic Lighting passthrough input, meaning hub-connected D-RGB accessories can be driven indirectly through Windows Dynamic Lighting rather than a Phanteks protocol. Until a capture campaign exists, Lightsmith should not write to this device.

### Family 3 — Legacy D-RGB / Glacier / Expansion-Hub passthrough — no protocol

Glacier blocks, D30/T30/M25 fans, Neon strips, case lighting kits, and the PH-PWHUB_02 Expansion Hub are electrically transparent: LEDs are fed from the 3-pin D-RGB input (5 V, data, ground) or, on the hub, from one of its two upstream headers. There is no USB endpoint, no firmware command, nothing to save to flash. The Lightsmith-side lever is the *motherboard* vendor driver (Aura/Pollux/Mystic Light/Polychrome headers) already covered by other protocol notes, plus optionally the NexLinq Hub in Dynamic Lighting passthrough mode.

## Vendor software

Downloaded and statically inspected (nothing was executed):

- **Phanteks NexLinq Software v1.5.1.3** (2026-12-10 build) — `Phanteks_NexLinq_Software.zip`, 72,562,410 bytes, from https://phanteks.com/NexLinq/Phanteks_NexLinq_Software.zip (official site). Contains: `Phanteks_Setup_1.5.1.3.exe` (71,859,120 bytes), `Manual_NexLinq1.5.x.x_v1.0.pdf` (6.9 MB), `NexLinq_ReleaseNotes_v1.5.1.3.pdf`. The installer is an NSIS-style package (`$PLUGINSDIR` present; not Inno Setup — innoextract rejects it; 7-Zip lists it) that unpacks a **self-contained .NET 8 Windows Desktop application**: `PhanteksNexLinq.exe`/`.dll` (26 MB managed UI), `startApp.exe/.dll`, plus vendor libraries:
  - `LibPhanteks.dll` — Phanteks' own managed device library; UTF-16 strings reveal classes `Lcd6hdMaster`, `Lcd7hdMaster`, `Lcd10hdMaster`, `LedMaster600`, `LedMaster900`, `WvpManager`, HID verbs `HidWrite`, `GetHidDevices`, `GetMax[Input|Output]ReportLength`, video upload verbs `WriteVideo`/`WriteFctVideo`/`SetLcdInfo`/`SetLcdDataAsync`, and debug strings for page-wise LCD media upload with acks (`lcd6/7/10 write page:`, `ignore stale … ack page`, `media retry`). Source paths reference `D:\WorkSpace\PhanteksControlPanel\LibPhanteks\…`. No numeric VID/PID constants were recoverable by string inspection.
  - `HidSharp.dll` (OSS HID wrapper), `LibUsbDotNet.LibUsbDotNet.dll` (OSS USB wrapper), `HWiNFO32/64.dll` (HWiNFO sensor bridge), `WireViewDeviceLib.dll` (contains the only plaintext USB ids in the package: `VID_0483`, `PID_5740` — the STMicroelectronics CDC device of the WireView II card), FFmpeg video libraries, WebView2, AntdUI.
- **Device database:** none found as data files — no JSON/XML/SQLite device tables ship in the installer; device capability data is compiled into the managed assemblies. Preset/profile data is created at runtime under the user profile (not inspected further).
- **Loadable-by-third-party DLLs:** `SDKDLL`-style proprietary hardware DLLs do not exist for Phanteks; the closest is `LibPhanteks.dll` (proprietary, managed, no stated licence for reuse — do not redistribute; only LoadLibrary/reflect at runtime if ever needed). The OSS wrappers it bundles (HidSharp, LibUsbDotNet) are publicly available upstream and should be taken from there, not extracted from the vendor package; their exact licences were not verified from the package.

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Matrix900 `2e3c:6500` transport + full command set | high | NexTuxLinq documents it as hardware-verified with echo-level checks; internally consistent |
| Matrix900 brightness encoding and 51-report transaction shape | high | Verified values (10 %–100 %) and transaction structure published with test evidence |
| LCD6/7/10-HD and Matrix600 are separate protocols on the same VID | medium | Vendor app class structure + KLand reference; PIDs and bytes unverified |
| NexLinq Hub = USB HID with fan + lighting + Dynamic Lighting input | high (facts), low (protocol) | Official spec sheet; no byte-level documentation exists publicly |
| Classic D-RGB/Glacier/Expansion-Hub products have no USB | high | Product specs/manuals; consistent with the absence of any OSS driver and with OpenRGB's empty Phanteks coverage |
| WireView II identity `0483:5740` | medium–high | Plaintext strings in vendor app; telemetry card, not lighting |
| Vendor app internals (class names, upload verbs) | medium | Printable-string inspection only; nothing decompiled, numeric constants not recovered |
| Nothing here tested on hardware | — | Static research only |

## Implementation recommendation

Nothing Phanteks fits the generic data-driven HID "protocol pack" today, because the only documented packet protocol (Matrix900) is a *display* framebuffer protocol — worth implementing as a kind `other` display device using the verified NexTuxLinq tables (init `0x05`, 49×56-byte chunks, activation `0x03`, brightness `0x04` with the linear encoding), but it is not lighting. The practical recommendation for Phanteks lighting is: **no dedicated Phanteks driver**; serve D30/Glacier/Neon/case lighting through motherboard ARGB headers, and treat the NexLinq Hub as (a) a passthrough target via Windows Dynamic Lighting and (b) a future capture target — a device-support-kit session against the hub would likely yield a simple HID fan/PWM + D-RGB-index protocol, at which point a small dedicated driver (real code, not a template) becomes worthwhile. Avoid: any write to the NexLinq Hub or LCD devices before captures exist; the vendor app performs firmware updates (`lcd* upgrade`, boot writes) that must never be triggered blindly.
