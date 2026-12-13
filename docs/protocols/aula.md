# Aula protocol notes

Aula (Wolf Teeth / 狼蛛) ships four distinct firmware families across its keyboards and mice: the **PixArt "8K wireless" / Incott** mouse platform (SC900 Pro — the owner's mouse, USB `093a:522c` dongle), the **SinoWealth BYCOMBO4 "G5KB"** keyboard platform (F75 / H108, wired `258a:010c`, 2.4 GHz dongle **`3554:fa09`** — the same Compx "BY" receiver documented in `compx.md`), the **Sonix "04"** keyboard platform (S75 Pro, L99), the **Sonix "AA"** platform (F87 Pro), plus two mouse-only families (YXT `0E` for the SC390 and a `55`-framed protocol for the SC620). Nothing Aula is supported by OpenRGB, libratbag, OpenRazer, liquidctl or HeadsetControl; the community knowledge lives in four small projects (AulaToolkit, open-aula, AulaSofwareLinux, OpenMouse) and is unusually complete. Implement first: the **SC900 Pro** (owner device, best-documented mouse protocol, verified on hardware by two projects) and the **F75/G5KB family** (owner keyboard receiver, vendor driver data in hand, open-source protocol implementation available).

## Sources

- AulaToolkit — https://github.com/livvaa/AulaToolkit — **GPL-3.0-or-later**. Files relied on: `src/shared/protocols/incott.ts`, `src/shared/protocols/aula04.ts`, `src/shared/protocols/g5kb.ts`, `src/shared/protocols/yxt.ts`, `src/main/hid/drivers/incottDriver.ts`, `src/main/hid/drivers/aula04Driver.ts`, `src/main/hid/drivers/g5kbDriver.ts`, `src/main/hid/transport.ts`, `src/shared/models/{sc900,f75,l99,s75pro,sc390}.ts` (all GPL-3.0-or-later, SPDX declared in repo LICENSE; per-file SPDX tags not present, licence stated in `LICENSE` and README).
- open-aula — https://github.com/paulcoding810/open-aula — **no licence file (untagged; facts only, no code reuse)**. Files relied on: `web/PROTOCOL.md`, `web/protocols/{aula04,g5kb,mouse55,aa}.js`, `web/models/{f75,f87pro,s75pro,sc620}.js`.
- AulaSofwareLinux — https://github.com/thought-train/AulaSofwareLinux — **MIT**. Files relied on: `src/proto.rs`, `assets/devices/*/device.ini` (vendor driver data repackaged by that project).
- OpenMouse Project — https://github.com/OpenMouse-Project/mouse-protocol — **AGPL-3.0-or-later**. Files relied on: `captures/incott-8k-wireless/README.md` and the capture files it describes (hardware-verified Incott/PixArt-8K protocol; same firmware family as the SC900 Pro).
- IncottHIDApp — https://github.com/romkazor/IncottHIDApp — **MIT**. Confirms USB ids `093a:522c` (wireless) / `093a:622c` (charging) are shared by the whole Incott mouse family (Ghero, G23, G24, G23V2, Zero 29, Zero 39), which is the same chipset family as the SC900 Pro.
- HaloBattery — https://github.com/HeyOkay/HaloBattery — **GPL-3.0-or-later**. `docs/protocols.md`, issue #360 (AULA F87 Pro on the `3554:fa09` receiver), issue #636 (AULA F99 Pro answers the MCHOSE frame), #247/#257 (F75 / LEOBOG Hi75C Pro answer the 17-byte Compx read), #402 (F108 Pro dongle battery frame).
- krisgfx9 / ferloom Wireless-Device-Battery-Monitor ("BatteryHub") — https://github.com/ferloom/Wireless-Device-Battery-Monitor — **GPL-3.0-or-later**. README supported/unsupported device lists (BY receiver `3554:fa09`, `3554:fb40`, `41e4:2001`; AULA F75 Max on Sonix `0c45:800a`).
- meitar/aula-driver (AulaKit) — https://github.com/meitar/aula-driver — licence not checked in depth here; only the `WirelessAulaDevice.swift` checksum/layout facts cited by HaloBattery PR #402 were used.
- Vendor web properties: AULA download pages https://www.aulastar.com/keyboard/, https://www.aulastar.com/mouse/, https://aulagear.com/blogs/software (official driver index pages), driver ZIP served from Aula's own Shopify CDN `https://cdn.shopify.com/s/files/1/0552/2803/9264/files/AULA_F75_Setup_v2.0_20240509.zip`, AULA HUB web driver `https://hub.aulacn.com/` (JS bundles read as data).
- OpenRGB — https://gitlab.com/CalcProgrammer1/OpenRGB — **no Aula support found** (grep of the whole `Controllers/` tree for `aula`, `3554`, `093a`, `248a`, `258a`, `0c45` found nothing); no SPDX tags recorded because no file was used. The local shallow clone at `D:\LightsmithRE\_src\OpenRGB` was checked. Same negative result for libratbag, openrazer, liquidctl, HeadsetControl and the VIA `keyboards` repo clones in `D:\LightsmithRE\_src\`.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
|---|---|---|---|---|---|
| AULA SC900 Pro mouse (wired/charging) | mouse | 093a:622c | USB HID feature | pixart8k (Incott) | AulaToolkit `sc900.ts`, IncottHIDApp |
| AULA SC900 Pro mouse (2.4 GHz dongle) | mouse | 093a:522c | 2.4 GHz receiver HID feature | pixart8k (Incott) | AulaToolkit `sc900.ts`; owner's unit |
| SC900-family alt wired id 1 | mouse | 248a:5b4a | USB HID feature | pixart8k (Incott) | AulaToolkit `sc900.ts` (from vendor driver `Aula SC900PRO.exe`) |
| SC900-family alt dongle id 1 | mouse | 248a:5b49 | 2.4 GHz receiver | pixart8k (Incott) | AulaToolkit `sc900.ts` |
| SC900-family alt wired id 2 | mouse | 379a:0cf0 | USB HID feature | pixart8k (Incott) | AulaToolkit `sc900.ts` |
| SC900-family alt dongle id 2 | mouse | 379a:0cef | 2.4 GHz receiver | pixart8k (Incott) | AulaToolkit `sc900.ts` |
| Incott Ghero / G23 / G24 / G23V2 / Zero 29 / Zero 39 (same firmware family, not Aula) | mouse | 093a:522c / 093a:622c | USB + 2.4 GHz | pixart8k (Incott) | IncottHIDApp README |
| AULA F75 keyboard (cable) | keyboard | 258a:010c | USB HID feature | g5kb (SinoWealth BYCOMBO4) | vendor `KB.ini`, open-aula PROTOCOL.md |
| AULA F75 keyboard (2.4 GHz dongle "Compx 2.4G Wireless Receiver") | keyboard | 3554:fa09 | 2.4 GHz receiver | g5kb config + Compx 17-byte battery **or** MCHOSE 20-byte battery (`13 4a 01`, report 0x13), by receiver | vendor `KB.ini` (`VID_Wireless=0x3554 PID_Wireless=0xfa09`); HaloBattery #247 (17-byte); owner's unit (20-byte, measured 2026-12-13, see compx.md) |
| AULA F75 KR variant | keyboard | 258a:010c / 3554:fa09 | USB + 2.4 GHz | g5kb | vendor driver `Dev/kb/F75KR/KB.ini` |
| AULA H108 keyboard | keyboard | 258a:010c / 3554:fa09 | USB + 2.4 GHz | g5kb | vendor data in AulaSofwareLinux `assets/devices/h108-1/device.ini` |
| AULA F75 Max (battery reports show a Sonix id; protocol undocumented) | keyboard | 0c45:800a | USB | sonix family (unconfirmed variant) | BatteryHub unsupported list |
| AULA F87 Pro (cable) | keyboard | 38a6:2710 / 38a6:2711 / 38a6:2712 / 38a6:2713 / 0c45:8803 | USB HID in/out | sonixAA | open-aula PROTOCOL.md |
| AULA F87 Pro (2.4 GHz dongles) | keyboard | 0c45:fefc (usage FF80) / 0c45:fefe (usage FF60) | 2.4 GHz receiver | sonixAA | open-aula PROTOCOL.md |
| AULA F87 Pro (Compx 2.4G receiver, some units) | keyboard | 3554:fa09 | 2.4 GHz receiver | own battery command (see compx.md) | HaloBattery issue #360 |
| AULA F99 Pro (2.4 GHz dongle) | keyboard | 3554:fa09 | 2.4 GHz receiver | MCHOSE-style 20-byte battery (see compx.md) | HaloBattery #636 |
| AULA S75 Pro (cable) | keyboard | 0c45:800a (config on MI_00) | USB HID feature | sonix04 | AulaToolkit `s75pro.ts`, open-aula |
| AULA S75 Pro (2.4 GHz dongle) | keyboard | 0c45:fefe (config on MI_03) | 2.4 GHz receiver | sonix04 wireless framing | AulaToolkit `s75pro.ts` |
| AULA S75 Pro (dongle revision) | keyboard | 05ac:024f (MI_03) | 2.4 GHz receiver | sonix04 wireless framing | AulaToolkit `s75pro.ts`; AULA HUB device list |
| AULA L99 (cable; product string "AULA L99") | keyboard | 0c45:800a | USB HID feature | sonix04 | AulaToolkit `l99.ts` (from vendor driver config) |
| AULA L99 (2.4 GHz dongle) | keyboard | 05ac:024f | 2.4 GHz receiver | sonix04 wireless framing | AulaToolkit `l99.ts` |
| AULA SC390 mouse (cable) | mouse | 32c2:0024 (interface 2) | USB HID output | yxt0e | AulaToolkit `sc390.ts` |
| AULA SC390 mouse (2.4 GHz dongle) | mouse | 32c2:0027 | 2.4 GHz receiver | yxt0e (claimed, not yet implemented) | AulaToolkit `sc390.ts` comment |
| AULA SC620 mouse (cable) | mouse | a8a4:2255 | USB HID output | sc620 (55-framed) | open-aula PROTOCOL.md |
| AULA SC620 mouse (2.4 GHz dongle, MI_02) | mouse | a8a5:2255 | 2.4 GHz receiver | sc620 (55-framed) | open-aula PROTOCOL.md |
| AULA F108 Pro dongle ("F108Pro Dongle") | keyboard | 05ac:024f (interface 3, FF60:0061) | 2.4 GHz receiver | own 33-byte battery frame | HaloBattery PR #402, meitar/aula-driver |
| AULA F108 Pro V2 dongle | keyboard | 0c45:fefc | 2.4 GHz receiver | Aula HUB keyboard family | AULA HUB JS device table |
| AULA NOVA98 dongle | keyboard | 0c45:fefe / 0c45:fefc / 0c45:fef9 | 2.4 GHz receiver | Aula HUB keyboard family | AULA HUB JS device table |

Driver-list-only models (no confirmed USB ids — drivers exist on the vendor download pages): F65, F65 Pro, F75 HE, F805, F815, F98, F98 Pro, F98 Pro V3, F98X, F99, F99 Max, F81, M75, S12, S20, T640, SC580, SC580X, SC590, SC590 Pro, SC660, SC680, SC800, V1, V3, V9, V9 Max+, X5, X9, G7/G7 Pro, King68, NOVA99, HERO 68/84 HE, WIN 60/68 HE, MINI 60HE, NEOS 75.

## Protocol families

### PixArt "8K wireless" / Incott family (SC900 Pro)

- **Transport:** HID **feature reports**, 9 bytes total including report id **0x09**, on the vendor collection **usage page 0xFF05**. On the owner's dongle (`093a:522c`) the vendor collection is **interface 3** (usage `ff05:0001`); the mouse exposes the same protocol when wired (`093a:622c`), where interface 2 can expose *two* identical `ff05` collections and only the one that accepts a feature write is real (OpenMouse wired capture). Reads and writes both use `send_feature(09 …)` / `get_feature(09, 64)`.
- **Framing:** `09 <cmd> <sub> <args…>` padded with zeros to 9 bytes. Query opcodes are the set opcode with bit 7 set (e.g. set polling `0x0d`, query polling `0x8d`).
- **The single most important quirk** (OpenMouse hardware finding, verified on an SC900 Pro by AulaToolkit): the device **latches one shared response buffer**. Discard whatever is latched (`get_feature`) before sending a request, then poll `get_feature` every ~50 ms (up to ~12 attempts) and accept a frame only if report id, command byte, and — for the sub-command-echoing queries `0x8c`, `0x8a`, `0x89`, `0x86` — the sub-command byte match the request. Two identical queries can otherwise return different payloads.
- **Command map** (verified on SC900 Pro hardware by AulaToolkit; numbers 0x0e… are Aula's firmware numbering, shared framing with Incott):

| Cmd | Set | Query | Meaning |
|---|---|---|---|
| polling | 0x0d | 0x8d | wire code 0=1000, 1=500, 2=250, 3=125, 4=8000, 5=4000, 6=2000 Hz; >1000 Hz only on 2.4 GHz |
| DPI stage value | 0x0c | 0x8c | `09 0c <stage> <lo> <hi> 0 0 0 <axis>`; wire = dpi/50 − 1 (u16 LE); axis 0 both, 1 X, 2 Y |
| DPI cycle block | 0x0b | 0x8b | `09 0b <count> <active> <dpiLed> <b4> <b5>` (5 bytes used); `dpiLed` 0 steady, 1 breathing, 2 off — this is the mouse's DPI-indicator LED effect; last two bytes read back first and preserved |
| sensor | 0x0a | 0x8a | sub 1 LOD (0=1 mm, 1=2 mm, 2=0.7 mm), sub 2 ripple, sub 3 angle snap, sub 4 motion sync, sub 5 performance mode (2=HP, 1=corded, 0=LP) |
| timing | 0x09 | 0x89 | sub 1 debounce (0–30 ms), sub 2 fire key (times ≤3, interval ms), sub 3 sleep (s, u16 LE) |
| button binding | 0x06 | 0x86 | 6 slots; 32-bit LE action word `09 06 <slot> b0 b1 b2 b3` |
| macro chunk | 0x07 | – | header `09 07 0a <chunkIndex> 0x20 <bufferId>` then a 32-byte **output** report chunk; 320-byte buffer, 10 buffers, "Macro" trailer at offset 288 |
| receiver LED | 0x08 | 0x88 | dongle LED mode: 0 connection & polling rate, 1 battery status, 2 battery warning only. Query gets no reply on SC900 Pro firmware — write-only |
| version / status | – | 0x80 / 0x81 | firmware version, status |
| identity | – | 0x8f | `09 8f <guard> <modelCode> <receiver8k> <s0> <s1>`; SC900 Pro dongle identity `09 8f 03 0c 02 f0 f0`; sensor byte `0xf1` ⇒ PAW3950, else PAW3395 |

- **Battery (read):** an **unsolicited input report**, report id 0x09, arrives on the same interface: byte 1 = percent if < 128, charging flag set when byte 1 > 100 (percent = byte1 − 128); byte 2 packs the active DPI stage (high nibble) and polling index (low nibble). Keep a listener open on the interface; do not poll for battery. Charging is always reported when on the cable.
- **Set one static colour:** the SC900 Pro has **no full-RGB lighting command** in this family. The only lighting controls are the DPI-indicator LED effect inside the DPI-cycle block (`0x0b`, byte 4: 0 steady / 1 breathing / 2 off) and the dongle's LED mode (`0x08`). Per-LED direct colours: not available.
- **Colour byte order:** n/a (no RGB payload).
- **Checksum:** none. Integrity comes from the echo discipline above and the `[v, 0x55−v]`-style field checks are absent here.
- **Keep-alive:** none required; the mouse falls asleep per the sleep timer and stops answering (treat no-reply as "asleep").
- **Flash/EEPROM:** no save-to-flash command is known. OpenMouse found the vendor app's "onboard profiles" are replayed by software, not stored on device. Writes take effect immediately.
- **Buttons:** 6 slots with 32-bit LE action words (mouse buttons `0x00f00001`-style, DPI cycle `0x00030007`, keyboard `key<<8|0x80`, media `usage<<16|0x0003`, macro `index<<16|0x0009`).
- **Other reads:** polling (0x8d), all six DPI stage values (0x8c per stage), LOD/toggles/performance (0x8a + sub), debounce/sleep/fire key (0x89 + sub), buttons (0x86 per slot). Serialise queries; the driver in AulaToolkit chains them.

### SinoWealth BYCOMBO4 / "G5KB" family (F75, H108; vendor class `CDevG5KB`)

- **Transport:** 520-byte **feature reports** (0x208 bytes incl. report id **6**) on the wired device `258a:010c` (vendor usage page 0xFF00) and on the 2.4 GHz dongle `3554:fa09` (the vendor driver registers the dongle in the same `KB.ini`; the same frames work over the receiver's vendor collection — AulaToolkit opens the best-scoring collection of the matching VID:PID and probes it; open-aula notes the vendor driver routes the dongle through a separate delegate class but the protocol is the same).
- **Frame:** `06 <cmd> <sub> 00 <total> <idx> <lenLo> <lenHi>` + up to 512 data bytes. Writes are split into 512-byte chunks; reads send the header with `cmd | 0x80` then `get_feature(6, 0x208)`, data at byte 8. ~20 ms pause per packet.
- **Commands** (vtable of `CDevG5KB`): matrix `03/83` (sub = layer, 128 × 4-byte entries, last entry `00 00 5A A5` when CRC=1), LED page `04/84` (128 bytes, signature `5A A5` at 126), macros `05/85`, colour group `06/86`, effect colour table `0A/8A` (21 bytes = 7 × RGB per effect slot, starting at offset 21, `5A A5` at 0x1FA), screen `0B`, reset `11` (⇒ **avoid**, factory reset), info `02/82` (read sub 1 = 6-byte firmware "password" used to identify the model: F75 3-mode `03 00 00 00 00 cd`, F75 wired `03 00 00 00 00 e1`), power `07`.
- **LED page (read-modify-write, 128 bytes):** byte 3 debounce, byte 10 active hardware effect, byte 0x18 sleep; per-effect slot *i*: `0x3A+2i` brightness 0–9, `0x3B+2i` = `speed<<4 | colourIndex` (0–6 fixed colours from the effect's table, 7 = firmware colour cycle).
- **Set one static colour:** write LED page with effect hw 1 (static) selected and the custom RGB in colour slot 0 of that effect's row of the `0A` table; colour byte order **RGB**. Per-LED "direct" colours are not exposed by this firmware (per-key custom is mode `0x80` on the Sonix family, not here).
- **Battery:** not implemented by the vendor driver for the dongle (`ShowPower=0` in `KB.ini`); the receiver answers the **Compx 17-byte report-0x08 power query on `ff02:0002`** — see `compx.md` (level byte 6, charging byte 7, millivolts bytes 8–9).
- **Keymap entries (4 bytes):** `00 mods hid 00` keyboard (modifiers E0–E7), `02 00 usageHi usageLo` consumer, `01 btn 01 00` mouse (1 left, 2 right, 3 middle, 4/5 side; `01 01 02 00` double click, `01 08/09` wheel), `03 mode count id` macro (mode 1 repeat-n, 2 while held, 4 until any key). Unset entries mean "no function", so write every key's factory default.
- **Macros:** table of `u16 addr, u16 size` per macro, then bodies: name length, UTF-16LE name, 4-byte events `type<<4 | up<<7 | delay[19:16], delay[15:8], delay[7:0], code` (types 1 key, 2 mouse, 5 wheel).
- **Keep-alive:** none. **Flash:** command `11` resets the keyboard (avoid); normal writes take effect immediately; the vendor driver's `END`/apply pattern for this family is not needed by the feature-report protocol.

### Sonix "04" family (S75 Pro, L99)

- **Transport (USB, `0c45:800a`, interface with the 64-byte feature report, report id 0):** control command `04 <op> <b2> 00 00 00 00 00 <countLo> <countHi>`, then `count` 64-byte data packets ending `AA 55`, then `04 02 …` (end/save) and `04 f0 …` (apply). Wait ~35 ms per step; the ack echoes op in byte 1; byte 3 `0xff` = busy, retry.
- **Ops:** begin `18`, end/save `02` (⇒ persists; the vendor driver sends it after every write — Lightsmith should avoid it when only temporarily changing lighting), apply `f0`, lighting `13` (1 packet: `mode r g b 0 0 0 0 colorful brightness speed direction … AA55`; modes 1–19 + 0 off + `0x80` per-key; brightness/speed 0–5; direction 0–3), settings `17` (b2=1; `00 01 winLock altF4 altTab fnSwitch sleep 00 response … AA55`), clock `28`, keymap `11`/`27` (9 packets, 4 bytes per key), per-key colours `23` (mode 0x80; 9 packets of `[lightIndex r g b]`), read per-key colours `f5`, live per-key `20` (8 packets, 512 bytes, no AA55, not stored — official driver sends one every ~47 ms), macros `19`+`15`, screen `72` (4096-byte chunks on a second interface with a 4096-byte output report; RGB565 LE frames behind a 256-byte header).
- **2.4 GHz (dongle `0c45:fefe` or `05ac:024f`, vendor collection on MI_03):** 32-byte output/input reports, frame `cmd len seq data[28] checksum`, **checksum = sum of the first 31 bytes mod 256**; the dongle echoes `cmd len seq`. Commands: `05` lighting (short payload: first 14 bytes of the USB lighting payload + `AA 55` at data[14]), `07` settings, `0c` clock, `10`/`12` keymap base/Fn (21 × 28-byte chunks), `14` per-key colours (21 chunks), `09` macros, **`20` battery** (len 1; reply byte 3 = percent).
- **Set one static colour (USB):** `18` → `13 count=1` → `mode=1 r g b … AA55` → `02` → `f0`; per-LED direct colours: mode `0x80` + `23` block of `[lightIndex r g b]` (9 packets) + `02` + `f0`. Colour order **RGB**.
- **Keep-alive:** none for config; the live-lighting channel needs the ~47 ms cadence but changes nothing stored.
- **Flash:** op `02` (end/save) persists the written section; avoid ending a session for temporary live colours (live op `20` has no save).

### Sonix "AA" family (F87 Pro)

- **Transport:** 32-byte (64-byte on usage page 0xFF68) **output/input** reports, report id 0, on the vendor-usage-page collection of `38a6:2710…2713` / `0c45:8803` (USB) or the dongles `0c45:fefc` (FF80) / `0c45:fefe` (FF60). Frame `AA <cmd> <len> <offLo> <offHi> … data[len]`; the keyboard answers every packet echoing `cmd`; reads carry data at byte 8. Multi-chunk transfers increment the offset by `packLen − 8`.
- **Commands:** info read `10`; settings `11`/`21` (`[3]` sleep minutes, `[4]` response 1–5, `[5]` polling 3=1K…6=8K, `[6]` OS mode); keymap `12`/`22` and Fn `16`/`26` (512 B = 128 × `[type a b c]`); lighting `13`/`23` (16 B: `mode r g b ff 0 0 0 colourful brightness speed direction 0 0 aa 55`; modes 1–19, `17` rainbow windmill, `18` colour gather, `19` neon overlay, `0x80` custom, 0 off); per-key `14`/`24` (512 B `[index r g b]`); macros `15`/`25`; 7×7 matrix `2A`; **save/commit `00`** (data `00 00 00 00`, sent after macros/settings — ⇒ flash commit, avoid for temporary changes); reset `0F` (`aa 0f 05` keys, `aa 0f ff` factory).

### YXT family (SC390)

- **Transport:** 32-byte **output** reports with report id **0x0E** on interface 2 of `32c2:0024`; replies on the same interface. **Lighting: none captured** — the official driver's recorded session contained no colour writes, and no lighting command is implemented; treat the SC390 as settings-only until a capture shows more. `0e 20 <section> …` writes and echoes the state. Section `0x00`: byte 3 nibble mask for byte 4; byte 4 = USB rate (bits 7-6), 2.4G rate (bits 5-4, 0..3 = 125/250/500/1000 Hz), active DPI stage (low nibble). Section `0x40`: byte 12 2.4G sleep, byte 13 BT sleep, byte 14 LOD (bits 1-0) + switches (bits 4-7: ultra-low delay 0x10, ultra-low power 0x20, ripple 0x40, move-wake 0x80). Mask 0 changes nothing (pure read). Settings-only; DPI/buttons/sleep were not in the captured traffic. Reconstructed from a USB capture of the official driver (SC390 driver issue #4 of AulaToolkit).

### SC620 "55" family

- **Transport:** 64-byte output/input reports, report id 0, on `a8a4:2255` (cable) and `a8a5:2255` (dongle MI_02). Frame `55 cmd flag chk len offLo offHi profile data[56]`, `flag` `A5` write / `AE` params, **chk = sum of bytes 4..63 mod 256**; replies start `AA cmd`. Feature report 0x51 (21 bytes) carries version strings only.
- **Commands:** `09` button map (11 × 4 bytes: `20 mask …` mouse, `21 38 01/ff` wheel, `21 55` DPI cycle, `10 mods hid` key, `30 lo hi` consumer, `70 idx n` macro, `00 00 00 00` disable), `0F` (len 46) parameter block (profile, lightMode, rate, 6, stage, dpi[6] u16 LE 50–26000, **rgb[6]** — the per-stage indicator colours, RGB order, 3 bytes each, this is the only colour control; no per-LED direct colours), scrollReverse, liftoff, sensor bits `10` ripple / `01` angle snap / `20` motion sync, debounce, sleep, esports), `21` light mode (0 wave, 1 neon, 2 cycling flash, 3 yoyo, 4 single flash, 5 breathing loop, 6 off — **a static single colour is not a mode on this firmware**; colour only via the `0F` stage colours), `22` active DPI stage, `23` polling (1=125…4=1000), **`30` battery** (reply byte 8 = %, byte 9 = charging), `0D`/`10` macro area + commit.

### Battery reads on the shared Compx receiver (`3554:fa09`)

The keyboard config protocols above run over the dongle's vendor collection, but battery comes from the **Compx vendor channel** documented in `compx.md`:

- **F75 / H108 / LEOBOG Hi75C Pro variants:** 17-byte report-0x08 query on `ff02:0002` (level byte 6, charging byte 7, mV bytes 8–9).
- **F99 Pro / MCHOSE G75 Pro:** 20-byte `13 4A …` frame on the same collection (level byte 5, flags byte 6, additive checksum byte 19).
- **F87 Pro:** answers a **different command** entirely (HaloBattery #360); not yet publicly documented.
- **F65, some F75 units, Redragon K673:** documented to answer nothing (BatteryHub unsupported list).
- **F108 Pro dongle (`05ac:024f`, FF60:0061):** 33-byte output `20 01 …` with additive checksum; reply percent from AulaKit layout.

## Vendor software

Downloaded (all under `D:\LightsmithRE\aula\vendor\`, never executed):

- **AULA F75 Setup v2.0 (20240509)** — `AULA_F75_Setup_v2.0_20240509.zip`, 2 279 975 bytes, from Aula's official CDN link published at `https://aulagear.com/blogs/software/aula-f75-driver-windows-only`. Zip containing an Inno Setup installer, unpacked with innoextract to `f75-driver\`: `app\OemDrv.exe` (2 633 216 bytes, the whole driver app — Delphi/Win32), `app\Cfg.ini` (app config: `Title=AULA F75`, `Ver=0x200`, `Appdir=BYCOMBO4`, languages, wired `VID/PID` and `Psd=3,0,0,0,0,e1`), `app\Dev\kb\1\KB.ini` (+`F75KR`, +`wired` copies) — **the device database**, plain INI: `VID=0x258a PID=0x010C`, `VID_Wireless=0x3554 PID_Wireless=0xfa09`, `Fw=24` (protocol class selector → `CDevG5KB`), `Psd` (6-byte firmware password), `CRC=1`, `MatrixLen=128`, key rectangle table `[KEY]` with default bindings, `[FN1]` layer, `LedOpt1..20` tables (UI index → hw effect, per-effect speed/light/direct/random flags), `SleepUI/SleepHW` maps, side-light `LedMask`. Screen assets (`keyimg.png`, `Cartoon/*.txt`, `ET/*.txt` music-visualiser frame data) and `skins\*.png`. Printable strings in `OemDrv.exe` name the device classes `CDevG5KB`, `CDevG5MS` (mouse sibling), `CDev916KB`, `CDev3632`, `CDevComboFilm`, `CDevList`, `CDevIcoDlg`. **No SDK DLLs** — the protocol lives inside `OemDrv.exe`; `InitSetup.dll`/`uninstall.dll` are installer helpers only. Licence terms: none stated in the package (proprietary).
- **AULA SC900 driver** (SC900 listing at `https://www.aulastar.com/mouse/`, aid 602) — `aula-sc900-driver.exe`, 2 844 765 bytes. Inno Setup 6.4.2 installer; **could not be unpacked statically** (innoextract 0.7.x rejects the 6.4.2 header format; 7-Zip 24.09 cannot open it). Skipped per the brief's rule; not executed.
- **AULA HUB web driver** — `https://hub.aulacn.com/` (linked from aulastar.com). JS bundles downloaded as data (`index-DMkxgLyk.js`, `DPk7Oogo.js`, `CIRMQpxL.js`, `DziNxeDg.js`, ~9.4 MB total, partially obfuscated). Extracted facts: WebHID `VALID_USAGE_PAGES = [0xFF48, 0xFF60, 0xFF40, 0xFF00, 0xFF01, 0xFF1B]`; `NEED_FULL_DEVICE_IDS` dongle table (`1452:591`, `1452:592` = `05ac:024f`/`0250` receivers; `3141:65278` = `0c45:fefe`; `3141:65276` = `0c45:fefc` incl. "AULA F108ProV2 Dongle"; `3141:65274` = `0c45:fefa`; `3141:65273` = `0c45:fef9` incl. "AULA NOVA98 Dongle", "BOOM68Ultra-2.4G"); keyboard command surface functions (`getLEDEffect/setLEDEffect`, `getAllLightsRGB`, `getAllLightsRGB24G(64Byte)`, `setMusicData`, `setGifLighting`, `setDotMatrixMode`, per-key/Fn matrix, lightbox, side light). **No SC900/mouse support in the hub** — the only `0x38a6` entries are Aula microphones/speakers. International driver downloads route to a Google Drive linked from `aulastar.com/downloas`; Chinese users are directed to `aulacn.com`.

## Confidence

| Claim | Confidence | Why |
|---|---|---|
| SC900 Pro = PixArt-8K/Incott protocol on 093a:522c, interface 3, ff05 feature reports id 0x09 | high | Owner's interface map matches; AulaToolkit implements it and marks the SC900 Pro "tested on hardware"; IncottHIDApp shares the exact ids; OpenMouse captures the same protocol from `093a:522c` hardware |
| Incott command set, battery input report, latched-response discipline | high | Verified by writes + read-back on hardware (AulaToolkit on SC900 Pro; OpenMouse write-roundtrip session on an Incott) |
| SC900 Pro has no full-RGB command (only DPI LED effect + receiver LED) | medium | No such command in AulaToolkit (which mirrors the vendor driver), the OpenMouse query sweep 0x80–0x8F found no lighting block; not absolutely proven absent |
| F75/H108 = G5KB 520-byte feature protocol; dongle = 3554:fa09 | high | Vendor `KB.ini` in hand states both ids and `Fw=24`; open-aula decompiled `CDevG5KB` and verified on a real F75 (LED block signature read); AulaToolkit drives the dongle the same way |
| G5KB frames work over the fa09 dongle | medium | AulaToolkit attaches over the dongle with the same code and reads the firmware password; open-aula did not verify the dongle path itself |
| Sonix 04 / AA / YXT / SC620 details | high for S75 Pro (hardware-tested), medium for AA (WebHID bundle reading + community tests), medium for SC390/SC620 (single USB captures) | open-aula and AulaToolkit document provenance per family |
| F99 Pro answers the MCHOSE 20-byte frame; F87 Pro answers a different command; F65/some F75 answer nothing on fa09 | high (behaviour), low (F87 Pro command bytes) | HaloBattery hardware reports #636, #360; the F87 Pro command itself is not public |
| Vendor driver `KB.ini` LedOpt hw numbering matches firmware effect ids | high | Same table appears in vendor `KB.ini` (this download) and AulaToolkit's F75 model; cross-checked by open-aula decompilation |
| SC900 V2/Max ids (`38a6:…`) | low | Only a prose note in AulaToolkit; the `0x38a6` ids in the AULA HUB bundle are microphones; left out of the device table |

## Implementation recommendation

- **Data-driven protocol pack (fixed templates, colour bytes at fixed offsets):** the Sonix **04** family (S75 Pro/L99) lighting payload `mode r g b … colorful brightness speed direction` is a perfect fit — one template, one AA 55 tag, optional dongle framing; also the SC620 `21/22/23` light/rate/stage writes and the g5kb LED-page patch (byte offsets with read-modify-write, still expressible as templates plus a small RMW step).
- **Needs real code:** the **PixArt-8K/Incott family** (transaction discipline, latched-buffer discard, echo matching, battery listener — ~300 lines of Rust, no vendor code needed; GPL-3.0-or-later AulaToolkit is a clean-room-compatible reference for behaviour, AGPL-3.0 OpenMouse must be fact-only); the **G5KB** family (chunked 520-byte feature exchange + read-modify-write LED page + macro encoding); the Sonix **AA** family (streaming offset-based in/out exchange with per-packet acks); and the Compx battery readers shared with `compx.md`.
- **Avoid:** G5KB reset `11`, Sonix 04 end/save op `02` and apply `f0` inside live loops, Sonix AA save command `00`, any firmware-update path. Never write to an `05ac:024f` receiver whose product string is not an Aula dongle (Apple uses that id, and Lofree receivers share it).
