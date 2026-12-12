# Logitech HID++ 2.0 (`logitech_hidpp` driver)

Protocol notes for the experimental `logitech_hidpp` driver
(`crates/lightsmith-drivers/src/hid/logitech_hidpp/`, openspec change
`add-broad-device-support`, design D6). Written in our own words; no code was copied.

## Device identification

| Item | Value |
| --- | --- |
| Devices | Logitech mice, keyboards, headsets and receivers that speak HID++ 2.0 |
| Vendor id | `0x046D` (any PID) |
| Bus | USB HID (wired, or a Unifying / Lightspeed / Bolt receiver) |
| Interface | HID++ long-report collection: usage page `0xFF00` usage `0x0002`, or usage page `0xFF43` usage `0x0202` on newer devices. The short-report collection (`0xFF00`/`0x0001`) is not opened |
| Reports | Long report id `0x11`, 20 bytes including the id. Short report id `0x10` (7 bytes) is only recognised when read, for error replies |

## Sources

| Source | Licence | Used for |
| --- | --- | --- |
| libratbag `src/hidpp20.c`, `src/hidpp20.h`, `src/hidpp-generic.c` at `f77322f9c8fa3d6ef27685628a5bed8080954ac9` | MIT | Message layout, Root, 0x1000, 0x1001, 0x2201, 0x8070 and 0x8071 function numbers and field offsets, error code names, LED location codes |
| OpenRGB `Controllers/LogitechController/LogitechHIDPP20Controller/LogitechHIDPP20Controller.cpp` at `fbe93df29f3362c0b9b787700989ee6106deb1b6` (tagged `GPL-2.0-or-later`) | GPL-2.0-or-later | set-effect byte 1 is the effect *index*, the fixed-colour byte after R, G, B, the persistence byte (`0` = volatile), 0x1004 GetStatus bytes 2-3, 0x8070 software-control claim |
| Public knowledge of 0x1004 GetCapabilities / GetStatus (state-of-charge flag, byte 0 = percent), 0x0005 function numbers and device type codes | - | Unified battery level, device name and type |

No capture submission. Nothing here is confirmed on hardware yet.

## Message layout

Request and reply (long): `[0x11, device index, feature index, function << 4 | sw id, 16 parameter bytes]`.

- Device index: `0xFF` for a wired or Bluetooth-direct device; `1`..`6` for devices paired to
  a receiver. The driver tries `0xFF`, then `0x01`.
- Software id: the low nibble of byte 3, fixed to `0xA` by Lightsmith. Replies echo it.
- A reply matches when report id is `0x11` (or `0x10`), and device index, feature index and
  byte 3 equal the request's.
- HID++ 2.0 error: `[0x11, device, 0xFF, feature index, function|sw id, error code, ...]`.
  Codes: 1 unknown, 2 invalid argument, 3 out of range, 4 hardware error, 5 internal,
  6 invalid feature index, 7 invalid function, 8 busy, 9 unsupported. Mapped to `device_io`
  errors naming the code.
- HID++ 1.0 error (receivers): `[0x10/0x11, device, 0x8F, sub id, address, error code, ...]`.
  Codes include 1 invalid sub id (the target is HID++ 1.0), 8 unknown device, 9 resource
  error.

Every request waits up to 500 ms for its reply; other reports (notifications, replies to other
software) are dropped.

## Features used

| Feature | Function | Request params | Reply params used |
| --- | --- | --- | --- |
| `0x0000` Root (always index 0) | 0 getFeature | feature id (BE16) | [0] index (0 = absent), [1] type, [2] version |
| | 1 getProtocolVersion (ping) | `00 00 5A` | [0] major (>= 2 means HID++ 2.0), [1] minor, [2] ping echo |
| `0x0005` Device name and type | 0 getCount | - | [0] name length |
| | 1 getDeviceName | [0] offset | up to 16 name bytes |
| | 2 getDeviceType | - | [0] type: 0 keyboard, 3 mouse, 4 trackpad, 5 trackball, 8 headset (others: kind from HID usages) |
| `0x1000` Battery level status | 0 getBatteryLevelStatus | - | [0] level %, [1] next level %, [2] status: 0 discharging, 1 recharging, 2 charging (final stage), 3 complete, 4 recharging slowly, 5+ errors |
| `0x1001` Battery voltage | 0 getBatteryVoltage | - | [0..1] millivolts (BE16), [2] flags. **Not used**: no documented voltage-to-percent curve |
| `0x1004` Unified battery | 0 getCapabilities | - | [0] supported level flags, [1] flags: bit 0 rechargeable, bit 1 state of charge in percent |
| | 1 getStatus | - | [0] state of charge %, [1] level flags (1 critical, 2 low, 4 good, 8 full), [2] charging status: 0 discharging, 1 charging, 2 charging slowly, 3 complete, 4 error, [3] external power |
| `0x2201` Adjustable DPI | 2 getSensorDpi | [0] sensor 0 | [1..2] current DPI (BE16), [3..4] default DPI (used when current is 0) |
| `0x8070` Color LED effects | 0 getInfo | - | [0] zone count, [1..2] NV caps, [3..4] extended caps |
| | 1 getZoneInfo | [0] zone | [0] zone, [1..2] location (BE16), [3] effect count, [4] persistence caps |
| | 2 getZoneEffectInfo | [0] zone, [1] effect index | [2..3] effect id (BE16; `0x0001` = fixed colour), [4..5] caps, [6..7] period |
| | 3 setZoneEffect | see below | - |
| `0x8071` RGB effects | 0 getInfo | `FF FF 00` | [2] cluster count |
| | 0 getInfo | [0] cluster, `FF 00` | [2..3] location, [4] effect count |
| | 0 getInfo | [0] cluster, [1] effect index, `00` | [2..3] effect id |
| | 1 setRgbClusterEffect | see below | - |

LED location codes: 1 primary, 2 logo, 3 left, 4 right, 5 combined, 6-11 primary 1-6. Zone
names use these; unknown locations become "Zone N".

### Set fixed colour (0x8070 function 3, 0x8071 function 1)

Parameters: `[zone, fixed-colour effect index, R, G, B, 0x02, 0 x6, persistence]`.

- Byte 1 is the index of the fixed-colour effect in that zone's effect list (found with the
  effect info requests at open), not the effect id.
- Byte 5 `0x02` is the fixed-colour "no ramp" option: the colour changes at once.
- Byte 12 is persistence; Lightsmith always sends `0` (RAM only). `1` would also store the
  effect in the device's flash and is never sent.

Example, wired device, 0x8070 at feature index `0x0B`, zone 0 with fixed colour at effect
index 1, red: `11 FF 0B 3A 00 01 FF 00 00 02 00 00 00 00 00 00 00 00 00 00`.

## Sequences the driver uses

Open (reads only):

1. Root ping at `0xFF`, then `0x01`. No HID++ 2.0 answer from either (timeout or HID++ 1.0
   error) -> error with reason `offline`: the device is published offline and retried.
2. Root getFeature for `0x0005`, `0x1000`, `0x1001`, `0x1004`, `0x2201`, `0x8070`, `0x8071`.
3. Lighting: 0x8070 if present, else 0x8071; zones and their fixed-colour effect index.
   Zones without a fixed-colour effect are left out.
4. Battery: 0x1004 (getCapabilities) if present, else 0x1000.
5. No zones and no battery -> not published (error without a status reason).
6. 0x0005 type and name, when present (name falls back to the HID product string; kind falls
   back to the HID usages: mouse collection -> mouse, keyboard collection -> keyboard).

Frames: one single-LED zone per colour zone, mode `Direct`; each zone whose colour changed
gets one set-fixed-colour request, at most every 100 ms.

Properties (read on request; polled every 30 s while watched when a battery is present):
`battery.level` (0x1004 with state of charge, or 0x1000), `battery.charging` (0x1004 status 1
or 2; 0x1000 status 1, 2 or 4), `pointer.dpi` (0x2201 sensor 0, read only). A timeout or
HID++ error leaves the value out (the engine reports it unavailable).

Close: nothing is sent. The volatile colour stays until the device resets or other software
changes it.

## Never sent

- Set-effect requests with persistence other than `0`.
- 0x8070 function 8 / 0x8071 function 5 software-control claims, 0x8071 NV config and power
  mode functions (`0x30`, `0x70`, `0x80`).
- 0x2201 setSensorDpi, onboard profile (`0x8100`) writes, report rate writes, any DFU or
  firmware feature, any HID++ 1.0 register write to a receiver (pairing, unpairing).

## Confidence

| Fact | Confidence | Basis |
| --- | --- | --- |
| Long report framing, sw id echo, error reply layouts | High | libratbag, OpenRGB agree |
| Root getFeature / getProtocolVersion | High | libratbag |
| 0x8070 getInfo / getZoneInfo / getZoneEffectInfo offsets | High | libratbag, OpenRGB agree |
| set-effect byte 1 is the effect index | Medium-high | OpenRGB (newer, hardware-tested comments); libratbag passes the mode id, which equals the index when "fixed" is entry 1 |
| Byte 5 `0x02` (no ramp) for fixed colour | Medium | OpenRGB, from captures |
| Persistence byte 12: `0` volatile, `1` flash | Medium-high | libratbag comment (1 = RAM and flash) and OpenRGB (0 for live updates) |
| 0x8070 zone colours apply without a software-control claim | Low-medium | OpenRGB claims with 0x8070 function 8 `[1, 1]` on zone-only devices; Lightsmith does not, because the meaning of the second byte is not documented. If colours do not change on hardware, this is the first thing to check |
| 0x8071 cluster discovery and set layout | Medium | libratbag (discovery), OpenRGB (set). 0x8071 devices may additionally need the software-control claim and power-mode handling that OpenRGB performs; not implemented |
| 0x1000 fields | High | libratbag |
| 0x1004 capabilities flag and status bytes | Medium-high | OpenRGB (status bytes 2-3) and public descriptions |
| 0x2201 getSensorDpi offsets | High | libratbag |
| 0x0005 function numbers and type codes 0/3/4/5/8 | Medium | Public descriptions |
| Receiver: device index `0x01`, HID++ 1.0 errors arrive on the short collection (seen here as a timeout) | Medium | libratbag behaviour; only slot 1 is handled |
| Behaviour on real devices | Unconfirmed | Needs owner testing |
