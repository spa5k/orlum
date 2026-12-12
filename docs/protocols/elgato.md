# Elgato protocol notes

Elgato (USB vendor id `0FD9`, a Corsair subsidiary) splits into three clean worlds: (1) **LAN lighting** — Key Light, Key Light Air, Key Light Mini, Ring Light, Key Light Neo and the Light Strips speak an unauthenticated plain-HTTP/JSON API on TCP port **9123** (`GET/PUT /elgato/lights`, `/elgato/accessory-info`, `/elgato/lights/settings`, `POST /elgato/identify`), discovered via mDNS service **`_elg._tcp`**; this is by far the easiest lighting integration in the whole industry and should be implemented first. (2) **Stream Deck** — USB HID with an official public protocol spec (output report `0x02` for JPEG button images, feature reports `0x03/0x04/0x05/0x06/0x07/0x08/0x0A` for brightness/firmware/serial); interesting for Lightsmith mainly as a brightness/display surface, not an RGB device. (3) **Wave microphones** — USB Audio Class plus a vendor control interface (`FF/F0/01`) carrying a small config block (mute, headphone volume, dial mode, mute-ring RGB, LED brightness) via endpoint-0 control transfers. A 2026 caution: the **Key Light Air MK.2 and newer lights move to a mutual-TLS WebSocket/JSON-RPC transport** on the same port, so the plain HTTP path must not be assumed for future models. Nothing in any Elgato protocol writes to flash except the display-name / power-on settings PUTs, which are user-visible settings and easy to avoid.

## Sources

OpenRGB (read-only clone at `D:\LightsmithRE\_src\OpenRGB`) — every file listed was checked for its SPDX tag; **all are `GPL-2.0-or-later`**:

- `Controllers/ElgatoKeyLightController/ElgatoKeyLightController.cpp` / `ElgatoKeyLightControllerDetect.cpp` — `SPDX-License-Identifier: GPL-2.0-or-later`
- `Controllers/ElgatoLightStripController/ElgatoLightStripController.cpp` / `ElgatoLightStripControllerDetect.cpp` — `GPL-2.0-or-later`
- `Controllers/StreamDeckController/ElgatoStreamDeckController.cpp` / `.h` / `ElgatoStreamDeckControllerDetect.cpp` — `GPL-2.0-or-later` (Stream Deck MK.2, PID `0x0080`)
- Upstream: https://gitlab.com/CalcProgrammer1/OpenRGB

Elgato official documentation:

- **Stream Deck HID API** (official, public): https://docs.elgato.com/streamdeck/hid/intro , `/hid/general` , `/hid/stream-deck-classic` , `/hid/stream-deck-xl` , `/hid/stream-deck-plus-xl` , `/hid/stream-deck-neo` — report tables, image sizes, rotations.
- Elgato help centre, mDNS service strings: https://help.elgato.com/hc/en-us/articles/4413403384845-mDNS-Service-Strings-for-Elgato-Devices (`_elg._tcp` for all lighting products).
- Elgato downloads / update feed: https://www.elgato.com/downloads and https://updates.elgato.com (JSON index of installer URLs, versions, minimum OS).
- Control Center release notes (Windows): https://help.elgato.com/hc/en-us/articles/360028242831 and per-release articles (1.7, 1.9, 1.9.1).

Community protocol documentation:

- `schlarpc/elgato-key-light-mini-firmware-re` — `docs/03-http-api.md` (full endpoint table incl. `/elgato/battery-info`, `/elgato/wifi-info`, settings schema, `Origin`-header 403 rule): https://github.com/schlarpc/elgato-key-light-mini-firmware-re/blob/main/docs/03-http-api.md
- `passtas/matterbridge-elgato` — `docs/elgato-protocol.md` and `docs/how-it-works.md` (mDNS record shapes with `dt=` values, endpoint probing, Key Light Air MK.2 mTLS-WebSocket finding): https://github.com/passtas/matterbridge-elgato
- `adamesch/elgato-key-light-api` (MIT) — Wireshark-derived API reference (Control Center 1.1.2): https://github.com/adamesch/elgato-key-light-api
- `abcminiuser/python-elgato-streamdeck` (LGPL-3.0) — per-model PID/image-format matrix (`Devices/StreamDeckOriginal.py`, `StreamDeckOriginalV2.py`), summarised on DeepWiki: https://deepwiki.com/abcminiuser/python-elgato-streamdeck/5.1-streamdeck-original
- `cliffrowley` gist "Notes on the Stream Deck HID protocol" — original-model 8191-byte BMP packet layout: https://gist.github.com/cliffrowley/d18a9c4569537b195f2b1eb6c68469e0
- Den Delimarsky, "Reverse Engineering The Stream Deck" — V2-era 1024-byte JPEG chunking: https://den.dev/blog/reverse-engineering-stream-deck
- Wave:3 protocol: `LukasParke/wave3-research` (`native-linux/docs/protocol-notes.md`, `wavelink/README.md` — config block, UAC feature units, Wave Link internals; licence not stated upstream), `KailasMahavarkar/elgato-wave3-ubuntu` (`research/dump/PROTOCOL.md` — static-analysis offsets), `davidboulay/Pipemic` (`docs/wave3-protocol.md`)
- Wave XLR / Dock / MK.2: `rikkichy/openwave` (`docs/protocol.md` — 34-byte Wave XLR block, Dock variants) and `emaspa/openxlr` (device/PID table for Wave XLR MK.2 `0x00b6`, Wave:3 MK.2 `0x00ca`, Wave Neo `0x0098`, XLR Dock MK.2 `0x00c7`)

Vendor software inspected (static only, nothing executed — see §Vendor software):

- `Install iCUE.exe` (Corsair; Elgato's parent, listed here only as background)
- `Elgato.ControlCenter_1.9.1.878_x64.msi` (24,584,192 bytes) — extracted
- `Stream_Deck_8.0.0.24582.msi` (211.6 MB) — extracted via the 4 embedded CABs
- `iCUESDK_4.0.84.zip` (Corsair side; documented in `corsair.md`)

## Device table

LAN lighting devices have no USB ids (Wi-Fi/Ethernet); their identity is the mDNS `dt=` (== `hardwareBoardType` in `/elgato/accessory-info`). USB devices use VID `0fd9`.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Elgato Key Light | light | (LAN) `dt=53` | TCP 9123, HTTP/JSON | Elgato LAN lighting | apihandyman + schlarpc |
| Elgato Key Light Air | light | (LAN) `dt=200` | TCP 9123, HTTP/JSON | Elgato LAN lighting | matterbridge-elgato |
| Elgato Key Light Mini | light | (LAN) `dt=202` | TCP 9123, HTTP/JSON (+battery) | Elgato LAN lighting | schlarpc |
| Elgato Ring Light | light | (LAN) | TCP 9123, HTTP/JSON | Elgato LAN lighting | Control Center compat list |
| Elgato Key Light Neo | light | (LAN) | TCP 9123, HTTP/JSON | Elgato LAN lighting | Control Center compat list |
| Elgato Light Strip | light | (LAN) `dt=70` | TCP 9123, HTTP/JSON (hue/sat) | Elgato LAN lighting (colour) | matterbridge-elgato |
| Elgato Light Strip Pro | light | (LAN) | TCP 9123, HTTP/JSON + scenes (120 LEDs) | Elgato LAN lighting (multizone) | Control Center 1.7 notes |
| Elgato Key Light Air MK.2 | light | (LAN) `dt=214` | TCP 9123, **mTLS WebSocket JSON-RPC** | Elgato LAN lighting (MK.2) | matterbridge-elgato issue #1 |
| Elgato Key Light MK.2 | light | (LAN) | TCP 9123, HTTP/JSON | Elgato LAN lighting | Control Center 1.8.2 notes |
| Stream Deck Original | other | 0fd9:0060 | HID | Stream Deck (classic, BMP) | python-elgato-streamdeck |
| Stream Deck Mini | other | 0fd9:0063 | HID | Stream Deck (classic, BMP) | python-elgato-streamdeck |
| Stream Deck XL | other | 0fd9:006c | HID | Stream Deck (JPEG, 96×96) | official HID API |
| Stream Deck Original V2 | other | 0fd9:006d | HID | Stream Deck (JPEG, 1024-byte chunks) | python-elgato-streamdeck |
| Stream Deck Mini V2 | other | 0fd9:0074 | HID | Stream Deck (JPEG) | python-elgato-streamdeck |
| Stream Deck MK.2 | other | 0fd9:0080 | HID | Stream Deck (JPEG) | OpenRGB detector (verified locally) |
| Stream Deck Pedal | other | 0fd9:0086 | HID | Stream Deck (keys only, no LCD) | python-elgato-streamdeck |
| Stream Deck + | other | 0fd9:00a5 | HID | Stream Deck (JPEG + touch strip) | official HID API + python-elgato-streamdeck |
| Stream Deck Neo | other | 0fd9:(n/a) | HID | Stream Deck (JPEG + infobar) | official HID API |
| Wave:1 | microphone | 0fd9:006e | USB vendor iface (FF/F0/01) + UAC1 | Wave config block | openxlr |
| Wave:3 | microphone | 0fd9:0070 | USB vendor iface 3 + UAC1 | Wave config block (16 B) | wave3-research (verified multiple sources) |
| Wave:3 bootloader/DFU | microphone | 0fd9:0071 | USB DFU | — | wave3-ubuntu PROTOCOL.md |
| Wave Neo | microphone | 0fd9:0098 | USB vendor iface | Wave config block | openxlr |
| Wave XLR | microphone | 0fd9:007d | USB vendor iface | Wave config block (34 B) | openwave |
| Wave XLR MK.2 | microphone | 0fd9:00b6 | USB vendor iface | Wave MK.2 config | openxlr |
| XLR Dock | microphone | 0fd9:00a6 | USB vendor iface | Wave config block (34 B) | openwave |
| XLR Dock MK.2 | microphone | 0fd9:00c7 | USB vendor iface | Wave MK.2 config (38 B + 2 B + 6 B) | openwave |
| Wave:3 MK.2 | microphone | 0fd9:00ca | USB vendor iface | Wave MK.2 config | openxlr |

## Protocol families

### 1. Elgato LAN lighting (Key Light family, Light Strips, Ring Light, Neo)

- **Transport:** HTTP/1.1, **no TLS**, **no authentication**, TCP port **9123**. JSON bodies. The device rejects any request carrying an `Origin` header with HTTP 403 (browser-reachability guard) — a native client must simply not send that header.
- **Discovery:** mDNS/Bonjour service **`_elg._tcp.local`**, port 9123. TXT records: `pv=1.0` (protocol version), `md=<product name + model code, e.g. "Elgato Key Light Air 20LAB9901">`, `id=<MAC-like id>`, `dt=<hardware board type>`, `mf=Elgato`. Hostname pattern `elgato-key-light-air-XXXX.local`. Newer MK.2 units add a `tls` key in the TXT record.
- **Endpoints:**
  - `GET /elgato/lights` → current state; `PUT /elgato/lights` → set state (returns the new state).
  - `GET /elgato/accessory-info` → `productName`, `hardwareBoardType`, `firmwareBuildNumber`, `firmwareVersion`, `serialNumber`, `displayName`, `features` (e.g. `["lights"]`), `macAddress`, `wifi-info` (on wireless models); `PUT` with `{"displayName": ...}` renames the light.
  - `GET/PUT /elgato/lights/settings` → `powerOnBehavior`, `powerOnBrightness`, `powerOnTemperature`, switch/color-change durations, battery settings (Mini).
  - `POST /elgato/identify` → light flashes for identification.
  - `GET /elgato/battery-info` (Mini), `PUT /elgato/wifi-info` (provisioning, encrypted payload) — Lightsmith should not need either.
- **State document:** `{"numberOfLights": 1, "lights": [ { "on": 1, "brightness": 12, "temperature": 200 } ]}`. A PUT may carry a subset of fields; unspecified fields keep their value. Partial updates return `200 OK`; malformed JSON returns `400 Bad Request`. `Content-Type` is optional.
- **Field semantics:**
  - `on`: 0/1.
  - `brightness`: 0–100 (percent).
  - `temperature`: **mireds** (micro-reciprocal kelvin), range **143–344**; 143 ≈ 7000 K (cold), 344 ≈ 2900 K (warm). Kelvin = 1e6 / mired. OpenRGB's HSV→K mapping is a crude 5-step table; Lightsmith should instead use the repository's own kelvin→mired conversion.
  - `hue` (0–360) and `saturation` (0–100): only on colour models (Light Strip family), replacing `temperature`.
  - `durationMs`: optional per-change transition time.
  - `scene`: Light Strip Pro scene array (multi-LED; Control Center drives the 120-LED strip through this).
- **(a) Static colour (whole device):** one `PUT /elgato/lights` with the document above. That is the entire "protocol".
- **(b) Per-LED "direct":** not available on Key Lights (they are white-only, single zone). Light Strip Pro exposes per-zone colouring through Control Center's scene API (`scene` field, layout driven by the ClearScript effect scripts the app ships); this is undocumented beyond that and should be treated as out of scope for a first implementation.
- **Colour byte order:** n/a (no RGB bytes anywhere; temperature is mireds, colour models are H/S).
- **Checksum:** none (HTTP). **Keep-alive:** none — settings persist in the device.
- **Flash/EEPROM-equivalent writes to avoid:** `PUT /elgato/lights/settings` and `PUT /elgato/accessory-info` persist to the device; skip both in a lighting controller. `PUT /elgato/lights` does not persist anything.
- **Rate limiting:** none documented; community integrations poll at 5 s and set state freely. The 150 ms settle delay OpenRGB adds before colour writes on the Light Strip exists to escape stuck onboard effects.
- **MK.2 generation (Key Light Air MK.2, `dt=214`, shipped July 2026; expected for later lights):** still advertises `_elg._tcp` and still listens on 9123, but the port now expects a **mutual-TLS WebSocket carrying JSON-RPC**, with a client certificate chaining to Elgato's root CA. Not usable by third parties until someone documents the provisioning chain; detect and skip gracefully (HTTP probe will connect and then hang up).

### 2. Stream Deck (USB HID)

Officially documented by Elgato (docs.elgato.com "Stream Deck HID API") — the tables below merge that spec with OpenRGB and python-elgato-streamdeck facts.

- **Transport:** USB HID. Output reports: report id `0x02`, `[1]` = command, payload from `[2]`, padded to the frame size (1024 bytes on V2-era models; 8191 bytes on the 2018 original). Feature reports: report id `0x03` (setters), `0x04`–`0x0A` (getters).
- **Setter feature reports:** `03 02` show logo/reset; `03 05 <R G B>` fill LCD with colour; `03 06 <key> <R G B>` fill one key; `03 08 <brightness>` set backlight brightness (0–100); `03 0D <d>` sleep-mode duration; `03 13` show background by index (XL).
- **Getter feature reports:** `0x04`/`0x05`/`0x07` firmware version (device-generation dependent), `0x06` serial number (ASCII from byte 6), `0x08` unit information, `0x0A` sleep duration.
- **Button images (output `02 07`):** `[2]`=button index, `[3]`="transfer is done" flag (1 = last chunk), `[4..5]`=chunk payload length (LE), `[6..7]`=chunk index, `[8..]`=JPEG data. The original 2018 model is different: two 8191-byte reports per image, 16-byte header (`02 01 <seq> 00 <prev-seq> <1-based key> 00…`), payload = raw 24-bit **BMP** (54-byte BITMAPINFOHEADER + 72×72×3 BGR), halves of 7749/7803 bytes.
- **Full-LCD images:** command `02 08` (XL 1024×600; Plus 1280×800), partial window updates `02 0C` on Plus/Neo.
- **Image prep per model:** Classic/MK.2 72×72, XL 96×96, Plus 112×112 — all JPEG; classic-family rotates 180°, Plus/XL-new rotate 90° CCW. Original (V1) is BMP without rotation.
- **(a) "Static colour":** feature `03 05 <RGB>` fills the whole LCD; `03 06` per key. This is the closest analogue to a lighting write.
- **(b) Per-key content:** `02 07` JPEG chunks per button.
- **Brightness:** feature `03 08` — this is what Lightsmith would expose (the OpenRGB MK.2 driver implements exactly `03 08` and nothing else).
- **Keep-alive:** none. **Flash:** none of these reports persist anything; `03 02` (show logo) is the safe reset on close.
- **Non-lighting features worth exposing:** key/encoder/touch events arrive as HID input reports (documented officially); serial + firmware via getters — useful for a device list, not for lighting.

### 3. Wave microphones (Wave:1, Wave:3, Wave Neo, Wave XLR, XLR Dock, MK.2 variants)

- **Transport:** standard USB Audio Class 1.0 for the audio paths, plus a **vendor control interface** (class `0xFF`, subclass `0xF0`; interface 3 on the Wave:3) with **no endpoints** — everything runs over endpoint-0 control transfers:
  - `bmRequestType` `0xA1` (read) / `0x21` (write)
  - `bRequest` `0x85` (read) / `0x05` (write)
  - `wIndex` `0x3303` (firmware only checks the `0x33` prefix; the low byte must name an interface the OS audio driver has not claimed)
  - `wValue` selects the block: `0x0000` = config, `0x0001` = status, `0x000A` = version info; MK.2 devices use separate selectors (`0x0004` input settings 38 B, `0x0005` headphone 2 B, `0x0001` monitor 6 B).
- **Wave:3 config block (16 bytes, first generation).** Two independent research projects document the same block with different offset readings; the byte-4 mute, byte-5 Clipguard and the Q8.8 dB encoding are agreed, the rest is not settled — capture-verify before use:
  - *Mapping A* (wave3-research live probing): 0–1 dial value; 4 mic mute; 5 Clipguard; 8 headphone volume (signed dB, `0x00`=0 dB, `0xC4`≈−60 dB); 9 headphone mute; 10/11/13 mute-ring R/G/B (11 doubles as the monitor-mix value 0–100 in mix mode); 12 dial mode (1 gain, 2 headphone, 3 mix); 14 software direct-monitor mix (`0x00`=mic, `0xFF`=PC); 15 LED brightness (`0x00`–`0xFF`); 2, 3, 6, 7 reserved/flag.
  - *Mapping B* (elgato-wave3-ubuntu static analysis of Wave Link): 0–1 input gain Q8.8 (0…40 dB); 4 input mute; 5 Clipguard; 6 low-cut; 7–8 headphone volume Q8.8 (−60…0 dB); 9 headphone mute; 10–11 direct-monitor mix Q8.8 percent; 12 dial mode enum; 13–15 LED flags/gain lock. The same author later noted byte 13 (`all_leds_off`) had **no visible effect** on firmware 1.2.2.
- **UAC feature units:** entity 5 = headphone (selector 1 mute, 2 volume), entity 6 = microphone (selector 1 mute, 2 gain, gain is read-only — physical dial). Raw values are signed 16-bit Q8.8 (dB = raw / 256). Ranges verified on hardware by the community: HP −60…0 dB, mic gain 0…40 dB.
- **(a) "Static colour":** the only lighting on a Wave mic is the mute ring — write the RGB bytes in the config block. That is the whole lighting surface.
- **(b) Per-LED:** not applicable.
- **Keep-alive:** none. **Flash:** config writes are runtime state; nothing persists user settings except via the app's own store — no flash-avoidance concerns.
- **Other features worth exposing (Lightsmith property table):** mic mute (config byte 4 + UAC), headphone volume (UAC), clipguard, dial mode, input/playback meters (class control `wValue=0x0001`), device version block (serial at offsets 36–47 of the 52-byte version message).

### 4. Elgato vendor apps as protocol carriers

- **Control Center** is the app for all lights; it contains the per-model firmware `.bin` files and drives Light Strip Pro scenes via JavaScript effect scripts (ClearScript). Details in §Vendor software.
- **Stream Deck app** is the reference client for the HID protocol; Elgato now publishes the protocol itself, so the app is not needed as a spec source.
- **Wave Link** talks to Wave hardware through the vendor interface described above (its `waveapi.dll`, internally "LWT/Lewitt", is the OEM library); mixer/EQ/low-cut/voice effects are host-side DSP and never touch the device config block.

## Vendor software

All downloads from official vendor hosts (elgato.com / edge.elgato.com / corsair.com / github.com/CorsairOfficial); nothing was executed; extraction with 7-Zip only.

- **Elgato Control Center 1.9.1.878 (Windows x64)** — file `Elgato.ControlCenter_1.9.1.878_x64.msi`, **24,584,192 bytes**, from `https://edge.elgato.com/egc/windows/eccw/1.9.1/Elgato.ControlCenter_1.9.1.878_x64.msi` (linked from elgato.com/downloads; winget `Elgato.ControlCenter` 1.9.1.878, SHA-256 `C1B7…A360`, signed by Corsair Memory, Inc.). Packaging: WiX MSI, per-machine, silent-install properties documented (`INSTALL_DIR_COMPANY`, `USAGE_STATISTICS_ACCEPTED_VALUE`, …). Extracted contents (73 files): a WPF/.NET app (`MainExe`, managed, strings show `hardwareBoardType` property bindings and the model names Key Light / Key Light MK.2 / Key Light Air / Key Light Air MK.2 / Key Light Mini / Key Light Neo / Light Strip / Eve Light Strip), a native networking library blob containing the literal strings `_elg._tcp`, `Rename service to "%s"._elg._tcp.local.`, `hardwareBoardType` and `Elgato Key Light Air MK.2 20LAM9901`, ClearScript V8 runtime, **per-model firmware images** `Firmware_Key_Light.bin` (698,901 B), `Firmware_Key_Light_Air.bin` (697,909 B), `Firmware_Key_Light_Mini.bin`, `Firmware_Key_Light_Neo.bin`, `Firmware_Ring_Light.bin`, `Firmware_Light_Strip.bin`, `Firmware_Light_Strip_Pro.bin` (995,488 B), `Firmware_Key_Light_Mk2.bin`, and **lighting-effect scripts** (`rainbow.js`, `comet.js`, `glitch.js`, `spectrum.js`, `siren.js`, `stargazer.js`, `trailblazer.js`, `trickle.js`, `pendulum.js`, `kaleidoscope.js`, `fusion.js`, `flow.js`, `dynamic.js` — each builds `sceneData` arrays via a `ScenesCommon` helper; these are the Light Strip Pro "scene" payloads). Device database: **no JSON/SQLite device table**; model knowledge is compiled into the managed app (property names only — static strings, not a data file). Root/intermediate CA `.pem` files ship in the MSI — consistent with the MK.2 mutual-TLS pairing path.
- **Elgato Stream Deck 8.0.0 (Windows)** — file `Stream_Deck_8.0.0.24582.msi`, **211.6 MB**, from `https://edge.elgato.com/egc/windows/sd/Stream_Deck_8.0.0.24582.msi` (URL obtained from the official `https://updates.elgato.com` JSON index, key `sd-win`; minimum OS Windows 11). Packaging: WiX MSI whose payload sits in 4 CABs (cab1–cab4, ~209 MB). Extracted payload: a Qt-based native app (`AppExecutable`, ~30 MB; C++ symbols show `ESDHWCommHIDMiniImp`, `ESDHWCommHIDXLImp`, `ESDHWCommCoraMiniImp`, `ESDHWCommCoraXLImp` — HID and USB-composite backends — plus `ESDDeviceNeo`, `ESDDeviceSDPlus` classes and an embedded WebUI). **No plaintext PID/device database** was found in strings (device tables are compiled in or fetched from Elgato's marketplace backend); the authoritative public PID list remains python-elgato-streamdeck plus the official HID API docs. Loadable vendor DLLs: none relevant for a lighting controller (Qt/plugin runtime only; the plugin SDK is a JavaScript API, not a redistributable lighting DLL).
- **iCUE (Corsair) 5 bootstrapper** — `Install iCUE.exe`, 3.4 MB, from `https://www3.corsair.com/software/CUE_V5/public/modules/windows/installer/Install%20iCUE.exe`. Online installer (modules fetched from `https://www3.corsair.com/software/CUE_V5/public/modules`); no statically extractable device data. Documented fully in `corsair.md`.
- **iCUE SDK 4.0.84** — documented in `corsair.md`; irrelevant to Elgato devices (the SDK covers Corsair hardware only).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Key Light HTTP API: port 9123, endpoints, JSON fields, mired range 143–344, no auth | high | Four independent public sources agree (schlarpc firmware notes, matterbridge captures, adamesch Wireshark doc, OpenRGB driver); OpenRGB code implements PUT `/elgato/lights` |
| mDNS `_elg._tcp` TXT keys (`pv`, `md`, `id`, `dt`, `mf`) and `dt` values 53/200/202/70/214 | high/medium | Official Elgato article names the service; `dt` numbers come from live captures in two community repos; 214 (Air MK.2) is from a 2026 capture |
| `Origin` header → 403 rejection | high | Documented from live firmware testing (schlarpc) |
| Key Light Air MK.2 (and successors) switch to mTLS WebSocket JSON-RPC | medium | Single-source (matterbridge maintainer, 2026) but specific and consistent with the CA certs found in the Control Center MSI |
| Light Strip colour fields `hue`/`saturation` 0–360 / 0–100 | high | OpenRGB Light Strip driver implements exactly this; community docs agree |
| Light Strip Pro per-LED `scene` API | low | Confirmed only as shipped effect scripts + release notes; no independent spec |
| Stream Deck feature report ids and `03 08` brightness | high | Official Elgato HID API documentation + OpenRGB MK.2 driver agree |
| Stream Deck `02 07` JPEG chunk layout (8-byte header, 1024-byte frames) | high | Official docs + two independent reverse-engineering write-ups + python-elgato-streamdeck |
| Stream Deck Original (2018) 8191-byte two-page BMP layout | medium | One detailed gist + python-elgato-streamdeck implementation; consistent but hardware-unverified here |
| Stream Deck PIDs (0060/0063/006c/006d/0074/0080/0086/00a5) | high (0080 verified locally in OpenRGB) / medium for the rest | python-elgato-streamdeck is the de-facto reference; OpenRGB confirms 0x0080 |
| Wave:3 config block layout and UAC ranges | high (core bytes: mute, clipguard, Q8.8 dB) / low (LED ring byte positions) | Three independent community projects with code; two document different offsets for the ring/brightness bytes and one author retracted `all_leds_off` |
| Wave XLR/Dock 34-byte block and MK.2 selectors | medium | openwave/openxlr implementations; single-codebase lineage |
| Nothing here has been executed against hardware in this task | — | Research-only constraint |

## Implementation recommendation

- **Perfect fit for a tiny dedicated driver, not a protocol pack:** Elgato LAN lighting needs no HID templates at all — a small HTTP client + mDNS browse (`_elg._tcp`) + a kelvin↔mired conversion. Map `brightness` 0–100 to the Lightsmith brightness scale, expose `temperature` (mireds) as the colour input, `on` as power state, `identify` as a nice extra. Treat `PUT /elgato/lights/settings` and accessory-info PUTs as out of scope (persistent settings). Detect `tls` in the mDNS TXT record (MK.2) and report `unsupported` instead of hanging.
- **Stream Deck:** worth supporting *only* as a brightness/display surface (feature `03 08` + optionally `03 05` colour fill) behind a data-driven entry for the JPEG-era models; the Original-2018 BMP path needs real code if anyone ever asks. Never write button images from a lighting daemon by default.
- **Wave microphones:** a small vendor-control driver (endpoint-0 transfers, one 16/34-byte config block) would cover mute sync, headphone volume and the mute-ring colour. Needs real code (libusb/WinUSB with interface claiming quirks) and capture verification of the ring-LED bytes before shipping colour control.
- **No Elgato vendor DLL/SDK is needed or appropriate** at run time: everything above is documented protocol, and Elgato's plugin SDKs (Stream Deck JS SDK) target their own app rather than device control.
