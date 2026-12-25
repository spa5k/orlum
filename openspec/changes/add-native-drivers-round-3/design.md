# Design

Background: docs/PLAN.md §18g (mechanisms and rules of round 1) and §18i (this round). The
decisions of `add-broad-device-support/design.md` (D1 gating, D3 pack format, D9 network lights)
apply unchanged.

## D1. Data first, again

A family gets a protocol pack when its lighting is "fixed packets, colours at fixed offsets,
optional checksum, replies that can be ignored". It gets Rust only when later packets depend on
what the device answered (Corsair Bragi endpoint handles and LED counts, Commander Core port
detection, iCUE LINK child enumeration), when the bus is not HID (LAN lights), or when the pack
format would need a feature used by one device only.

**Alternative considered:** grow the pack format until it can express handshakes. Rejected: a
format with reply-dependent control flow is a programming language, and the validator could no
longer prove a pack only writes what its examples show.

## D2. Pack format additions

Additions are made only when a helper's pack was blocked by a missing feature that several
devices share. Each is additive to schema 1, validated, documented in `docs/protocol-packs.md`
and covered by a unit test. The list is filled in as the packs land (see tasks 2.x).

- `direct.max_sum` (1 to 764): a per-LED limiter. A colour whose channels add up to more than
  the limit is scaled down to it before packets are built. Needed by the Lian Li UNI FAN hubs,
  whose LEDs must not run at full white (460 for SL V2 and SL Infinity, 459 for AL).
- RGB565 colour tokens `rgb565le[:N]` / `rgb565be[:N]`: two bytes per LED,
  `(R & 0xF8) << 8 | (G & 0xFC) << 3 | (B & 0xF8) >> 3`. Needed by Wooting V2/V3 frames.
- Per-LED entries: `direct.entry` (the tokens of one entry, with the entry variables `index`,
  `wire` and `slot`), `direct.entry_pad` and the `entries[:N]` token. Needed by `<id, R, G, B>`
  paint reports (Ducky One Series) and `R G B pad` style slots (Roccat Kone Aimo, Kone XP,
  Burst Pro Air).
- Zone `wire` tables (an LED index remap, integers and `a..=b` ranges): the `wire` id of an
  entry, or, without entries, the slot of each LED in a wire frame whose unlisted slots are
  sent black. Needed by Wooting keyboards, whose firmware addresses a 6 x 21 cell grid.
- `direct.first_chunk` and `direct.first_packet`: a first chunk of a different size with its
  own templates, for frames whose first report has a longer header.
- The `color_bytes:OFF:LEN` token: a byte window of the colour stream, for frames cut at byte
  offsets that are not LED boundaries (Ducky One 2 RGB / Shine 7: 40 colour bytes in the first
  report, 60 in the others).
- `interface.output_report` and `interface.feature_report`: the interface must declare this report
  (id, and length when given). Needed where the sources do not agree on the interface number (Sony
  controllers, which also use other reports over Bluetooth) or on the report framing (ITE 8291).
  Enumeration already reads the declared reports without opening the device.

## D3. Corsair code drivers

- `corsair_bragi`, `corsair_commander_core`, `corsair_icue_link`, `corsair_legacy` and
  `corsair_hydro_platinum` are code detectors in `hid/corsair/`, registered in
  `CODE_DETECTORS` ahead of the packs, all experimental. The legacy peripherals and Hydro
  Platinum coolers became code rather than packs (plane-outer streams with `07 28` commits,
  reply-dependent set-up, stride-4 mouse tuples, a rolling sequence counter with CRC-8); the
  Hydro driver sends lighting reports only, never the cooling command.
- Device tables (VID:PID, frame size, write command, lighting endpoint, payload style, LED count
  or layout) are static tables in Rust, one row per device, taken from the notes and checked
  against the primary sources.
- Every driver puts the device into software mode on open and back into hardware mode on close,
  because a Bragi device left in software mode stops handling its own keys' lighting and, on
  some keyboards, the volume wheel (notes, "Avoid").
- A process-wide mutex serialises Corsair HID traffic (the notes' `CorsairDeviceGuard` point):
  several Corsair devices misbehave under concurrent writes.
- No profile, onboard-memory, fan, pump or firmware command is implemented. The Commander Core
  port-configuration write that OpenRGB sends at open is a persistent setting and is not sent;
  colours are laid out by the LED counts the hub reports.
- Keyboards are one linear zone `Keys` in wire order; key positions are a later change.
- Sources: OpenRGB files tagged `GPL-2.0-or-later` and liquidctl (`GPL-3.0-or-later`) may be
  ported with attribution. OpenLinkHub (GPL-3.0; used for facts only) and ckb-next (GPL-2.0-only unless its
  headers say otherwise) are used for protocol facts only.

## D4. MSI legacy variants

The verified 761 path is not touched. A second detector, `msi_mysticlight_legacy`
(experimental), claims the `0x52` feature-report controllers (162, 185 and 112 byte variants) that
the verified detector publishes as `unsupported` today. It reads the current report, changes only
the zone colour and mode bytes for a direct/static colour, forces the save byte to 0 and writes
the report back. With the legacy driver switched off the behaviour is exactly as before.

## D5. Network lights

Same structure as round 1 (design D9): one module per vendor under `net/lights/`, one config
section each (`[lifx]`, `[wiz]`, `[yeelight]`, `[kasa]`, `[twinkly]`: `enabled`, `discovery`,
`[[<name>.device]] host`), driver names equal to the section names, all experimental. No socket is
opened and no discovery packet is sent unless the section is enabled and the driver is allowed.

- `lifx`: UDP 56700. One colour per bulb; extended multizone and matrix products get one LED per
  zone. Frames at most 20 per second.
- `wiz`: UDP 38899 JSON `setPilot`. One colour per bulb, 10 frames per second.
- `yeelight`: TCP 55443. Music mode is used for streaming when the bulb accepts it (no quota);
  otherwise frames are limited to one per second to stay inside the 60 commands per minute quota.
- `kasa`: the legacy port 9999 protocol only. KLAP and Tapo need account credentials and are out.
- `twinkly`: HTTP login, then real-time UDP 7777 frames, one LED per light.

## D6. What is deferred and why

Recorded in `docs/PLAN.md` §18i with the reason per family, so the next round can pick them up:
no transport (USB control or bulk, serial, WMI), needs round 2's I2C and SMBus layers, or no
public protocol source with a usable licence.

## D7. Verification

Golden bytes only: `[[example]]` vectors for packs, `RecordingTransport` for code drivers, and
in-process fake servers on 127.0.0.1 for network lights. Nothing was run against hardware; every
new driver is experimental until someone confirms it.
