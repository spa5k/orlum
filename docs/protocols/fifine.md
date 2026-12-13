# Fifine protocol notes

Fifine's USB products (VID `0x3142`) expose a vendor HID interface, and unlike most of this research,
the microphone RGB protocol **is** publicly documented — but only for part of the range, and the
picture has an important firmware-shaped hole:

- **Documented and working over USB:** the AmpliGame "modern" generation — AM8 Pro (`3142:01a8`,
  verified on hardware by the source project), AM9, A9, A8 Plus, AM68, and the BM88 Pro boom-arm
  light — all share one `A5 5A FE …` HID protocol on usage page `0xFF00`/usage `0x55AA` with
  per-LED colour frames (up to 12 LEDs) and built-in effect selection.
- **Documented as NOT controllable over USB:** the classic AM8 (`3142:a010`) with `bcdDevice 1.00` —
  black-box testing plus SDK analysis show the lighting is driven by firmware logic the USB protocol
  cannot reach on that revision. Newer AM8 revisions (different `bcdDevice`) accept the same command
  set as the modern models.
- **Not documented anywhere (as of this research):** the classic **A6, A6V and A8** microphones named
  in the research brief. No open-source project, capture or protocol note for their RGB was found, so
  per the brief this note stops there for those three models and records only what the *family*
  protocol looks like for the siblings that are documented.

There is one more documented Fifine lighting protocol from a different product line: the HT6 wireless
headset dongle (HeadsetControl project) — listed below because it contains a **save-to-flash**
command Lightsmith must never send. Recommended action for Lightsmith: implement the `A5 5A FE`
mic protocol for AM8 Pro and friends behind a strict PID + `bcdDevice` gate; do not attempt A6/A6V/A8
until a real capture exists.

## Sources

| Source | URL | Licence / SPDX |
| --- | --- | --- |
| Holorigg/fifine-lite (`src/profile.rs`, `src/protocol.rs`, `src/device.rs`) — mic HID protocol, per-model tables | https://github.com/Holorigg/fifine-lite | GPL-3.0-only (declared in `Cargo.toml`) — porting into Lightsmith's GPL-3.0-or-later is permitted |
| Austrum-lab/fifine-am8 (`PROTOCOL.md`, `am8-cli.py`) — AM8 transport/ACP research, RGB-unreachable proof | https://github.com/Austrum-lab/fifine-am8 | MIT |
| HeadsetControl (`lib/devices/fifine_ht6.hpp`, `tests/test_fifine.cpp`) — HT6 wireless headset lighting/battery | https://github.com/CodeWhite7479/HeadsetControl (upstream: https://github.com/CodeWhite7479/HeadsetControl) | GPL-3.0-or-later |
| ZoutMax/FifineControlDeck — Fifine Stream Dock (not a microphone; identity cross-reference only) | https://github.com/ZoutMax/FifineControlDeck | MIT |

OpenRGB, openrazer, liquidctl, libratbag and the Linux kernel contain no Fifine support (checked by
grep against the local read-only clones). The protocol facts above come from projects that recovered
them from USB captures of the vendor app (fifine Genie / SoundLink) and, in the AM8 Pro case,
verified them on hardware.

## Device table

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| AmpliGame AM8 Pro microphone | microphone | `3142:01a8` | USB HID (`FF00:55AA`) | fifine-acp-mic | fifine-lite (hardware-verified profile) |
| AmpliGame AM9 microphone | microphone | `3142:a009` | USB HID (`FF00:55AA`) | fifine-acp-mic | fifine-lite (unverified) |
| AmpliGame A9 microphone | microphone | `3142:02a9` | USB HID (`FF00:55AA`) | fifine-acp-mic | fifine-lite (unverified) |
| AmpliGame A8 Plus microphone | microphone | `3142:0a80` | USB HID (`FF00:55AA`) | fifine-acp-mic (lighting-only) | fifine-lite (unverified) |
| AmpliGame AM68 microphone | microphone | `3142:0a68` | USB HID (`FF00:55AA`) | fifine-acp-mic | fifine-lite (unverified) |
| AmpliGame AM8 microphone (fw rev ≠ 1.00) | microphone | `3142:a010` | USB HID (`FF00:55AA`) | fifine-acp-mic (legacy codes) | fifine-lite; Austrum-lab |
| AmpliGame AM8 microphone (bcdDevice 1.00) | microphone | `3142:a010` | USB HID vendor interface | **RGB not reachable over USB** | Austrum-lab PROTOCOL.md |
| BM88 Pro boom arm (LED strip) | led_strip | `3142:0088` | USB HID (two 64-byte reports per frame) | fifine-bm88pro | fifine-lite (unverified) |
| AmpliGame A6 microphone | microphone | unknown | unknown | — | **no public source found** |
| AmpliGame A6V microphone | microphone | unknown | unknown | — | **no public source found** |
| AmpliGame A8 microphone (classic, non-Plus) | microphone | unknown | unknown | — | **no public source found** |
| HT6 wireless headset (dongle vendor interface) | headset | `3142:00c3` | USB HID (`FF90:0001`, report id `0x55`) | fifine-ht6-dongle | HeadsetControl |
| Fifine Stream Dock | other | `3142:0060` | USB HID | (Stream Dock protocol, out of scope) | FifineControlDeck |

The A6/A6V/A8 rows are intentionally left without invented PIDs. Community references to "A8 RGB"
in product marketing describe the on-device button cycling, not USB control.

## Protocol families

### Fifine microphone ACP/HID protocol (`A5 5A FE`, usage page `FF00`, usage `55AA`)

- Transport: HID writes to the vendor collection (interface 4 on the AM8; report-ID-prefixed 257-byte
  transfers for the mic frames, i.e. report id `0x00` + 256-byte payload). On the AM8 the same channel
  is class SET_REPORT/GET_REPORT with 256-byte reports and no numbered report id; hidapi works for
  both.
- Colour byte order: RGB, one RGB triple per LED, LED count byte before the colours.
- Checksum: none; every packet ends with a `0x16` terminator byte.
- Keep-alive: **yes, for custom colours** — some microphones drop computer-sent colours when frames
  stop arriving; the source app repeats the last frame every 150 ms and streams animations at 30 fps
  (33 ms interval). The BM88 Pro arm uses 50 ms frames with a 500 ms keep-alive.

Packet framing: `A5 5A <CTRL> <LEN> <body…> 16` (LEN = body length; `0x16` terminator).

| Packet | Bytes (after the leading report-id `0x00`) | Meaning |
| --- | --- | --- |
| Setting write | `A5 5A FE 02 <code> <value> 16` | set one setting (per-model command codes) |
| State query | `A5 5A FE 00 16` | ask the mic to refresh its state report |
| Factory reset | `A5 5A FE 01 20 16` | reset settings |
| Colour frame | `A5 5A FE <2+3·n> 0B <n> <R,G,B>×n 16` | per-LED colours for n LEDs (max 12 on mics), padded to 256 bytes |

Per-model command codes (the byte after `A5 5A FE 02`), from the per-model tables: modern models
(AM8 Pro/AM9/A9) use `0x11` light on/off, `0x00` light pattern, `0x01` mute, `0x02` noise, `0x04`
voice effect, `0x05` voice realtime apply, `0x0C` volume-mode select, `0x0D` input volume, `0x0E`
headphone volume, `0x0F` monitor mix; the classic AM8/AM68 use `0x00` light switch, `0x01` mute,
`0x12` noise, `0x0F` monitor mix, `0x0C` volume select, plus `0x15` mid-boost / `0x16` low-cut on
the AM8. Light pattern `16` (`0x10`) is the "custom/computer" slot: writing it makes the last colour
frame stick on the AM8 Pro; lower values (`0x00`–`0x0E`, 15 built-ins) run onboard effects. Static
colour for the whole ring = one colour frame with all 12 RGB triples equal (plus pattern `16` where
supported). Per-LED direct = the same frame with distinct triples.

State report (input, polled ~once a second by the source app): starts `A5`, with per-model field
offsets — e.g. AM8 Pro: pattern at 4, mute at 5, noise at 8, voice at 9, volumes at 12–14, LED-count
byte at 15 followed by LED colours and an EQ block, light-switch flag one byte after the EQ block.
Lighting state and mute are readable; battery is not part of the mic protocol (these are bus-powered).

**SAVE / dangerous operations:**
- Settings live in device RAM and are lost on unplug (AM8 research: "Settings live in the
  microphone's RAM"); no flash-save command is documented for the mic protocol.
- The classic-AM8 firmware exposes a **feature report that arms the bootloader**: SET_REPORT(Feature)
  with first byte `0x55` or `0xAA` arms `pc_upgrade`, and `CTRL 0x11` with body `0x01` writes SPI
  flash sectors. Lightsmith must never send feature reports to Fifine devices, and never send
  control byte `0x11`. This is a firmware-flash surface, not lighting.
- BM88 Pro arm frames use command byte `0x41` with a per-frame terminator — different from the mic
  frame command `0x0B`.

### Classic AM8 (`3142:a010`, bcdDevice 1.00) — RGB not reachable

Verified findings (MIT project, black-box + SDK cross-check): the USB ACP dispatcher never touches
the LED/keystack logic (no GPIO handler in the firmware family), polling all blocks and nodes while
cycling LED modes produces no change, and no flash-read exists over USB. The mute button's LED does
not follow software mute either. Conclusion: on this revision the RGB ring is hardware-only. Newer
AM8 hardware revisions (different `bcdDevice`) accept the modern command set — Lightsmith should key
on `bcdDevice`, not just PID.

### Fifine HT6 wireless headset dongle (`3142:00c3`) — documented but flash-saving

Different product line, documented by HeadsetControl (recovered from the SoundLink app): usage page
`0xFF90`, usage `0x01`, 64-byte reports with report id `0x55`. Lighting sequence:
`55 0C 01` (enable RGB) → `55 02 00` (stop engine) → `55 03 <mode> <count> <lo> <hi> 00` (mode +
colour count + interval) → `55 04 <idx lo> <idx hi> <4×RGB>` (colour table, 128 entries for
breathing/rhythm fades) → `55 05 00` (**save to flash**) → `55 01 00` (start engine). Modes: `0x00`
static, `0x01` cycle, `0x02` breathing, `0x03` rhythm, `0x04` off, `0x05` local random. Battery and
inactive-time queries share the channel (`55 65 01 00` state query).

**SAVE TO FLASH:** `55 05 00` persists the lighting configuration in the headset. If Lightsmith ever
supports the HT6, it must omit that step and accept that colours revert on power cycle.

## Vendor software

Nothing was downloaded. The vendor app (fifine Genie for mics, SoundLink for the HT6) is distributed
through the vendor's site and the Microsoft Store, but every protocol fact above was already
recovered and published by the open-source projects listed, so no installer was fetched or unpacked.
The sources describe Genie's behaviour only as protocol context (its `configData()`/`Render()` calls
map to the packet shapes documented above).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| `A5 5A FE` framing, setting/query/frame packets, terminator `0x16` | high | Two independent projects agree; one is hardware-verified |
| AM8 Pro profile (PIDs, codes, 12 LEDs, pattern 16 custom) | high | Marked hardware-verified by fifine-lite |
| AM9/A9/A8 Plus/AM68/BM88 Pro profiles | medium | Documented from Genie tables, not verified on hardware |
| Classic AM8 bcdDevice 1.00 has no USB RGB | high | Black-box verified plus SDK reasoning (MIT project) |
| Feature report `0x55/0xAA` arms bootloader; `CTRL 0x11` writes flash | high | SDK-sourced and documented; treat as forbidden regardless |
| A6/A6V/A8 RGB over USB | — | No public documentation exists; not researched beyond that (per brief) |
| HT6 dongle sequence incl. save `55 05 00` | high | Documented protocol, hardware-verified by HeadsetControl |

## Implementation recommendation

The microphone family is a good fit for Lightsmith's data-driven HID packs with two caveats:

- **Protocol pack**: the setting/frame packets are fixed templates — header `A5 5A FE`, per-model
  command codes, LED-count byte, RGB triples, `0x16` terminator, 256-byte padding. The pack must
  include the keep-alive rule (repeat last frame ≥ every 150 ms, 30 fps while animating) and must pin
  pattern selection to values the target model supports.
- **Needs real code**: per-model profile gating on PID **and** `bcdDevice` (the AM8 trap), and the
  state-report parser if Lightsmith exposes mute/gain status. Both are small.
- **Hard exclusions**: never send HID feature reports to `3142:*` devices (bootloader arming), never
  send control byte `0x11` (flash write), and never implement the HT6 `55 05 00` save step.
- **A6/A6V/A8**: stop here. No public source documents their RGB; implementing them would require a
  Lightsmith capture submission from real hardware.
