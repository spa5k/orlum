# Rongyuan / YZW 64-byte feature protocol (`rongyuan_keyboard` driver)

Protocol notes for the experimental `rongyuan_keyboard` code driver
(`crates/lightsmith-drivers/src/hid/rongyuan/`), covering the Rongyuan / YZW OEM keyboard
protocol family shared by Akko, MonsGeek, and Attack Shark. Written from protocol facts in
the sources below; no code was copied.

**Nothing in this driver or document has been verified on real hardware yet.** The driver is
marked `Experimental` and stays off until opted into via `[drivers] enable = ["rongyuan_keyboard"]`
(or `experimental = true`).

## Transport

| Item | Value |
| --- | --- |
| Bus | USB HID |
| Collection | Vendor configuration top-level collection: usage page `0xFFFF`, usage `0x0002` |
| Reports | HID **feature** reports, 64 payload bytes, report id `0x00` (65 bytes on the wire: `[0x00, payload[0..64]]`) |
| Request / reply | `send_feature_report`, pause ~10 ms, then `get_feature_report` (up to 4 retries to skip stale buffered replies), correlated by the echoed command byte at payload offset `0` |
| Detection | Strictly passive: matches VID:PID + collection `0xFFFF:0x0002` (sends and reads nothing). On Windows open, the report descriptor is checked for a 64-byte feature report (id `0`) when available before any `0x8F` probe is sent |

## Frame layout and checksums

Every command lives in the 64-byte payload after leading report id `0x00` (wire byte `0` =
`0x00`, wire byte `1` = payload byte `0`, ..., wire byte `64` = payload byte `63`). Unused
trailing bytes are zero-padded.

- **Bit7 checksum** (`0x8F`, `0x82`): `payload[7] = 0xFF - (sum(payload[0..7]) & 0xFF)` (wire byte `8`).
- **Bit8 checksum** (`0x07` LEDPARAM): `payload[8] = 0xFF - (sum(payload[0..8]) & 0xFF)` (wire byte `9`).

## Commands used (strict allow-list)

The single `send_feature` helper enforces exact length (65), report id `0x00`, and a
three-opcode allow-list. No other opcode can leave the driver.

| Opcode | Checksum | Direction | Layout (payload bytes, wire offset `+1`) |
| --- | --- | --- | --- |
| `0x8F` | Bit7 | Query (open gate) | Request: `[0x8F, 0, 0, 0, 0, 0, 0, 0x70, 0…]` → Reply: `[0x8F, model_id u32 LE, …]`. Required before any other command; failure stops open with `unsupported` (`reason: "identify_failed"`), setting `model` to `model 0x%08x` on success |
| `0x07` | Bit8 | Write (LEDPARAM) | `[0x07, mode, max_speed - speed, brightness, (dir << 4) \| color_flag, R, G, B, ck8, 0…]` |
| `0x82` | Bit7 | Query (gen2 battery) | Request: `[0x82, 0, 0, 0, 0, 0, 0, 0x7D, 0…]` → Reply: `[0x82, percent, state, low_power, …]` (`percent` `0..=100`, `state`: `0` discharging, `1` charging, `2` full). Issued only on gen2 wireless-capable rows (`3151:5026/502d/502f/5030`); invalid or missing replies make `battery.level` / `battery.charging` unavailable |

### LEDPARAM (`0x07`) fields

- **Colour byte order:** RGB.
- **Brightness:** `0..=4` (defaults to `4` on lit modes, `0` on `Off`).
- **Speed:** UI `0..=4` (slowest to fastest), inverted on the wire as `max_speed - speed` (`max_speed = 5` on `yc500`/`yc3121` `40xx` rows → wire `5..=1`; `max_speed = 4` on gen2 `ry5088`/`pan1086` `50xx` rows → wire `4..=0`).
- **Options byte `(dir << 4) | color_flag`:**
  - Low nibble (`color_flag`): default `0x07` = fixed RGB colour, `0x08` = rainbow/dazzle cycle. Modes with optional colour (`0..=1` colours) send fixed colour when 1 colour is provided and rainbow when 0 colours are provided. Some boards swap `0x07` and `0x08`; override per VID:PID in `config.toml`:

    ```toml
    [rongyuan]
    swap_color_flag = ["3151:4015"]
    ```

  - High nibble (`dir`): for `Wave` (`0x04`), `0x00` = right, `0x10` = left, `0x20` = down, `0x30` = up. `0x00` for all other modes.
- **Hardware modes exposed** (no Direct / per-LED mode):

| Wire ID | Mode | Speed | Brightness | Colour | Directions |
| --- | --- | --- | --- | --- | --- |
| `0x00` | Off | — | — | none | — |
| `0x01` | Static | — | `0..=4` | required (1) | — |
| `0x02` | Breathing | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x03` | Spectrum | `0..=4` | `0..=4` | none (rainbow) | — |
| `0x04` | Wave | `0..=4` | `0..=4` | optional (0–1) | right, left, down, up |
| `0x05` | Ripple | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x06` | Raindrop | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x07` | Snake | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x08` | Reactive | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x09` | Converge | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x0A` | Sine Wave | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x0B` | Kaleidoscope | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x0C` | Line Wave | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x0E` | Laser | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x0F` | Circle Wave | `0..=4` | `0..=4` | optional (0–1) | — |
| `0x10` | Dazzle | `0..=4` | `0..=4` | optional (0–1) | — |

Note on wire IDs `0x0D..=0x10`: `oem-keyboards-mchose-akko-attackshark.md` listed `13 laser, 14 circle wave, 15 dazzle, 16 user picture`, whereas all primary firmware and open-source references (Open-Akko, akko-5075-rgb, OpenRGB `RoyuanKeyboardController.h`, sharkfin firmware analysis, monsgeek-akko-linux, and the vendor web bundle) agree that `0x0D` (13) is **User Picture** (per-key stored custom profile), `0x0E` (14) is Laser, `0x0F` (15) is Circle Wave, and `0x10` (16) is Dazzle. The driver skips `0x0D` and uses the primary-source wire IDs `0x0E..=0x10`.

### Why polling rate is omitted

Report-rate GET opcodes collide across command generations (`0x84` is `GET_REPORT` on yc500
but `GET_PROFILE` on gen2; `0x83` is `GET_REPORT` on gen2 but `GET_BATTERY` on legacy
firmware; `0x81` on legacy firmware uses a different code scale). Because `0x8F` returns only
a numeric model id without a generation tag, polling rate cannot be read unambiguously and is
left out.

## What is never sent (and out of scope)

- **Bootloader entries:** `0x7F` (`SET_BOOTLOATER` / USB boot), `0x30`/`0x31` (OLED/MLED bootloader).
- **Factory reset:** `0x01` (gen2), `0x02` (yc500), `0x0A` (legacy).
- **Flash erase:** `0x2C`, `0xAC`.
- **Magnetism / Hall-effect calibration and writes:** `0x1C`, `0x1E`, `0x1F`, `0x65`.
- **Per-key / persistent profile mutations:** `0x0C` (`SET_USERPIC` — writes to onboard custom profile flash), profile switching (`0x04`/`0x05`), key-matrix / Fn writes (`0x09`/`0x0A`/`0x10`/`0x13`/`0x15`), macro writes (`0x0B`/`0x16`), debounce/sleep/report-rate writes (`0x03`/`0x04`/`0x06`/`0x11`/`0x12`), RF pairing (`0x7A`/`0xF8`).
- **Epomaker `F6 0A` wrapper / 2.4 GHz relay variant:** out of scope (`0xF6`/`0xF7`/`0xFC` are not in the allow-list; boards or receivers requiring the `F6 0A` relay do not echo a direct `0x8F` query and fail open safely with `identify_failed`).

## Device table

| VID:PID | Speed base | `0x82` battery | Models in research note |
| --- | --- | --- | --- |
| `3151:4010` | `5` (yc500) | no | MonsGeek MG108 (wired, newer build) |
| `3151:4011` | `5` (yc500) | no | Akko MOD007B HE, MonsGeek M1W / MG108B, Attack Shark K86 / X65 / X85PRO |
| `3151:4015` | `5` (yc500) | no | Akko MOD007B HE, MonsGeek M1W / MG108B, Attack Shark K86 / X65 / X85PRO |
| `3151:4035` | `5` (yc500) | no | Akko MOD007B HE / ISO HE, MonsGeek M1W HE / ISO HE (8K) |
| `3151:5026` | `4` (gen2) | yes | MonsGeek FUN60 PRO / Ultra / MAX, Attack Shark X65PRO / X85PRO |
| `3151:502d` | `4` (gen2) | yes | MonsGeek FUN60 PRO / Ultra / MAX, Attack Shark X65HE / X85 (Rongyuan rev) |
| `3151:502f` | `4` (gen2) | yes | MonsGeek FUN60 PRO / Ultra / MAX, Attack Shark X65PRO |
| `3151:5030` | `4` (gen2) | yes | MonsGeek FUN60 PRO / Ultra / MAX, MonsGeek M1 V5 HE (wired) |

**Excluded rows from `oem-keyboards-mchose-akko-attackshark.md`:**
- `05ac:024f` (Apple's VID:PID, Mac mode): never claimed (shared across unrelated Apple, Keychron, and MCHOSE devices; also uses `01:06`).
- `25a7:2301` (MonsGeek MG108W / MG75W): protocol lives on boot-keyboard collection `01:06`, which Windows blocks applications from opening.
- `3151:4002` / `0461:4002` (Akko 3098B) and `3151:4003` / `0461:4003` / `25a7:2420` (older `yc300` builds): boot-keyboard collection `01:06`.
- `0c45` / `0c45:8006` (original FUN60, Attack Shark X85 Sonix rev): Sonix SN32 firmware, not Rongyuan.
- QMK/VIA models (Akko 5075B VIA, MonsGeek M1W VIA, Attack Shark X75): `ff60:0061` handled by `qmk_via`.
- `3151:4013` (Epomaker TH80 Pro BT): Bluetooth / Epomaker `F6 0A` variant.
- `3151:5025` (secondary `pan1086` PID mentioned parenthetically for X85PRO): not yet added pending verification.
- Bootloader identities (`3141:504a`, `3141:404a`, `3151:502a`, `046a:012e`, `046a:0130`): never touched.

## Sources

| Source | Licence | Used for |
| --- | --- | --- |
| [`oem-keyboards-mchose-akko-attackshark.md`](oem-keyboards-mchose-akko-attackshark.md) | Repo doc | Device table, transport, Bit7/Bit8 checksums, LEDPARAM, gen2 battery, dangerous commands |
| [Yuxis445/Open-Akko](https://github.com/Yuxis445/Open-Akko) | MIT | `0x8F` identify, Bit7/Bit8 checksums, LEDPARAM mode IDs and speed inversion (facts only) |
| [roziscoding/akko-5075-rgb](https://github.com/roziscoding/akko-5075-rgb) | MIT | LEDPARAM byte layout, swapped options nibble `0x07`/`0x08`, buffered reply retries (facts only) |
| [OpenRGB `RoyuanKeyboardController`](https://gitlab.com/CalcProgrammer1/OpenRGB/-/tree/master/Controllers/RoyuanKeyboardController) | GPL-2.0-or-later | Mode IDs (`0x0D` Custom vs `0x0E..=0x10`), wave direction nibbles, Epomaker `F6 0A` distinction (facts only) |
| [dniminenn/sharkfin](https://github.com/dniminenn/sharkfin) | GPL-3.0-or-later | Command-generation collisions, firmware-verified `0x0D` User Picture and per-board `7`/`8` swap, `max_speed` 5 vs 4 (facts only) |
| [echtzeit-solutions/monsgeek-akko-linux](https://github.com/echtzeit-solutions/monsgeek-akko-linux) | Unlicensed (no LICENSE file) | Interface 2 descriptor (`0xFFFF:0x0002`, 64-byte feature id 0) and gen2 battery facts only; no code used |
| MonsGeek / Attack Shark Rongyuan web-driver bundles (`main_a0d0dd2d.js`, `main_a9c2014d.js`, static inspection only) | Proprietary | Confirmation of `0x82` battery reply offsets, `WAVEOP`, and `0x0D` User Picture wire ID; no code copied |

## Read-only checks for hardware owners (before enabling writes)

1. Run passive enumeration (`lightsmith support enumerate --vid 3151`) and confirm your keyboard exposes usage page `0xFFFF`, usage `0x0002` with a 64-byte feature report (id 0).
2. Enable `[drivers] enable = ["rongyuan_keyboard"]` in `config.toml` and inspect `lightsmith devices`: verify the `0x8F` identify succeeds and records `model 0x%08x` (if it fails with `identify_failed`, the board may be behind a `F6 0A` relay or speak another variant; nothing was written).
3. On `5026`/`502d`/`502f`/`5030` boards, run `lightsmith prop get kind:keyboard` to verify whether `battery.level` and `battery.charging` return valid values or `unavailable`.
4. Test `Static` mode with a solid colour (e.g. `#ff0000`): if the board plays rainbow instead of solid red, add its `"vid:pid"` to `[rongyuan] swap_color_flag` and restart Lightsmith.

## Further ids from the shared driver table

Epomaker's official driver is the same Rongyuan program (see
[`oem-keyboards.md`](oem-keyboards.md)). Its device table lists 118 further ids on the
`ffff:0002` vendor collection, under the vendor ids `3151`, `342d`, `374a`, `3794`, `347a`,
`25aa`, `25a7`, `046a`, `2717` and `331a`. The driver matches them too
(`SHARED_TABLE_IDS`), with conservative settings because their models and command
generation are not known per id: speed 0 to 4 and no battery read. As for every row, the
identify query is the only thing sent until it has answered. Boards that need the Epomaker
`F6 0A` wrapper are not covered; whether they answer the plain identify query is not known.
None of these ids was checked on hardware.
