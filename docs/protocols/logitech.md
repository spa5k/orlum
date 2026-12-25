# Logitech HID++ 2.0 (`logitech_hidpp` driver)

Protocol notes for the experimental `logitech_hidpp` driver
(`crates/orlum-drivers/src/hid/logitech_hidpp/`, openspec change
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
| Solaar `lib/logitech_receiver/` at `e7304c4c` | GPL-2.0-or-later | Function numbers and layouts of the settings features (see [Settings](#settings)), receivers and their slots, battery voltage curve, the 0x8071 persistence byte, Bluetooth replies with index `0` |

No capture submission. Nothing here is confirmed on hardware yet.

## Message layout

Request and reply (long): `[0x11, device index, feature index, function << 4 | sw id, 16 parameter bytes]`.

- Device index: `0xFF` for a wired or Bluetooth-direct device; `1`..`6` for devices paired to
  a receiver. The driver tries `0xFF`, then `0x01`.
- Software id: the low nibble of byte 3, fixed to `0xA` by Orlum. Replies echo it.
- A reply matches when report id is `0x11` (or `0x10`), and device index, feature index and
  byte 3 equal the request's. Some Bluetooth devices answer a request to `0xFF` with index
  `0x00`; that counts too.
- HID++ 2.0 error: `[0x11, device, 0xFF, feature index, function|sw id, error code, ...]`.
  Codes: 1 unknown, 2 invalid argument, 3 out of range, 4 hardware error, 5 internal,
  6 invalid feature index, 7 invalid function, 8 busy, 9 unsupported. Mapped to `device_io`
  errors naming the code.
- HID++ 1.0 error (receivers): `[0x10/0x11, device, 0x8F, sub id, address, error code, ...]`.
  Codes include 1 invalid sub id (the target is HID++ 1.0), 8 unknown device, 9 resource
  error.

Every request waits up to 1 s for its reply (the ping that looks for a device: 500 ms); other reports (notifications, replies to other
software) are dropped.

## Features used

| Feature | Function | Request params | Reply params used |
| --- | --- | --- | --- |
| `0x0000` Root (always index 0) | 0 getFeature | feature id (BE16) | [0] index (0 = absent), [1] type, [2] version |
| | 1 getProtocolVersion (ping) | `00 00 5A` | [0] major (>= 2 means HID++ 2.0), [1] minor, [2] ping echo |
| `0x0005` Device name and type | 0 getCount | - | [0] name length |
| | 1 getDeviceName | [0] offset | up to 16 name bytes |
| | 2 getDeviceType | - | [0] type: 0 keyboard, 3 mouse, 4 trackpad, 5 trackball, 8 headset (others: kind from HID usages) |
| `0x1000` Battery level status | 0 getBatteryLevelStatus | - | [0] level % (0 = not known), [1] next level %, [2] status: 0 discharging, 1 recharging, 2 charging (final stage), 3 complete, 4 recharging slowly, 5+ errors |
| `0x1001` Battery voltage | 0 getBatteryVoltage | - | [0..1] millivolts (BE16), [2] flags. Percent comes from a discharge curve |
| `0x1F20` ADC measurement | 0 | - | [0..1] millivolts (BE16), [2] flags; percent as for `0x1001` |
| `0x1004` Unified battery | 0 getCapabilities | - | [0] supported level flags, [1] flags: bit 0 rechargeable, bit 1 state of charge in percent |
| | 1 getStatus | - | [0] state of charge %, [1] level flags (1 critical, 2 low, 4 good, 8 full), [2] charging status: 0 discharging, 1 charging, 2 charging slowly, 3 complete, 4 error, [3] external power |
| `0x8070` Color LED effects | 0 getInfo | - | [0] zone count, [1..2] NV caps, [3..4] extended caps |
| | 1 getZoneInfo | [0] zone | [0] zone, [1..2] location (BE16), [3] effect count, [4] persistence caps |
| | 2 getZoneEffectInfo | [0] zone, [1] effect index | [2..3] effect id (BE16; `0x0001` = fixed colour), [4..5] caps, [6..7] period |
| | 3 setZoneEffect | see below | - |
| `0x8071` RGB effects | 0 getInfo | `FF FF 00` | [2] cluster count |
| | 0 getInfo | [0] cluster, `FF 00` | [2..3] location, [4] effect count |
| | 0 getInfo | [0] cluster, [1] effect index, `00` | [2..3] effect id |
| | 1 setRgbClusterEffect | see below | - |

The settings features have a table of their own under [Settings](#settings).

LED location codes: 1 primary, 2 logo, 3 left, 4 right, 5 combined, 6-11 primary 1-6. Zone
names use these; unknown locations become "Zone N".

### Set fixed colour (0x8070 function 3, 0x8071 function 1)

Parameters: `[zone, fixed-colour effect index, R, G, B, 0x02, 0 x6, persistence]`.

- Byte 1 is the index of the fixed-colour effect in that zone's effect list (found with the
  effect info requests at open), not the effect id.
- Byte 5 `0x02` is the fixed-colour "no ramp" option: the colour changes at once.
- Byte 12 is persistence. For `0x8070` Orlum always sends `0` (RAM only); `1` would also store
  the effect in the device's flash and is never sent.
- For `0x8071` Orlum sends `1`. With `0` the device answers but may not show the colour
  (OpenRGB). OpenRGB's older and newer drivers and Solaar all send `1` for every colour, live
  updates too. Solaar calls this not stored, OpenRGB calls it stored; not settled without
  hardware. After a close the firmware shows its own effect again either way.

Example, wired device, 0x8070 at feature index `0x0B`, zone 0 with fixed colour at effect
index 1, red: `11 FF 0B 3A 00 01 FF 00 00 02 00 00 00 00 00 00 00 00 00 00`.

## Settings

Added by the openspec change `add-logitech-razer-features`. The device says which features it
has, so there is no table of models: a G PRO X Superlight 2 gets speed, lift-off distance and
8000 Hz because it answers for `0x2202` and `0x8061`, a Superstrike gets the click settings
because it answers for `0x1B0C`. Everything is written to the device's RAM and kept by the
daemon, which sends it again after a reconnect.

| Feature | Read / write function | Property |
| --- | --- | --- |
| `0x8100` Onboard profiles | 2 / 1 `[mode]`: 1 own memory, 2 software | `pointer.settings_source`. Only on devices with a pointer speed |
| `0x2202` Extended DPI | 5 / 6 `[sensor, X, Y (BE16), lift-off]` | `pointer.dpi`, `pointer.lift_off` |
| `0x2201` Adjustable DPI | 2 / 3 `[sensor, dpi (BE16)]` | `pointer.dpi` |
| `0x8061` Extended report rate | 2 / 3 `[index]`: 125, 250, 500, 1000, 2000, 4000, 8000 Hz | `pointer.polling_rate_hz` |
| `0x8060` Report rate | 1 / 2 `[milliseconds]` | `pointer.polling_rate_hz` |
| `0x2111`, `0x2110` Smart shift | 1 / 2, 0 / 1 `[mode, threshold, force]` | `pointer.wheel_mode`, `pointer.wheel_free_spin_at`, `pointer.wheel_force` |
| `0x2121` Hi-res wheel | 1 / 2 `[mode]`, bit 2 | `pointer.wheel_inverted` |
| `0x2150` Thumb wheel | 1 / 2 `[mode, inverted]` | `pointer.thumb_wheel_inverted` |
| `0x2205` Pointer speed | 0 / 1 `[speed (BE16)]`, 256 = 100 % | `pointer.speed` |
| `0x1B0C` Analog buttons | 2 / 1 `[button, press depth, rapid trigger, haptics]`, levels in bits 2-7 | `buttons.<n>.actuation`, `.rapid_trigger`, `.haptics` |
| `0x8300` Sidetone | 0 / 1 `[level]` | `audio.sidetone_level` |
| `0x1F20` version 2 | 1 / 2 `[minutes]` | `power.auto_off_minutes` |
| `0x8040` Brightness | 1 / 2 `[level (BE16)]`, 3 / 4 on and off | `lighting.brightness` |
| `0x1982` Backlight | 0 / 1 | `lighting.backlight_mode`, `lighting.brightness` |
| `0x40A3`, `0x40A2`, `0x40A0` Fn inversion | 0 / 1 | `keys.media_first` |
| `0x4521` Disable keys | 1 / 2 `[mask]` | `keys.disable_<key>` |

**Speed and rate need the right source.** A mouse on its own memory may accept a speed or a rate
and then ignore it. After such a write the driver reads the value back; if the mouse kept its own,
the write fails with a hint to set `pointer.settings_source` to `software`. While the source is
`device`, kept speeds and rates are not sent.

Not done: the equalizer (`0x8310`; the owner does not want it for now), `0x8090` mode status and `0x80E0` (jump assist), for which no open source was found;
button remapping; the onboard profiles themselves.

## Sequences the driver uses

Open (reads only):

1. Root ping at `0xFF`; on a receiver (`C52B`, `C532`, `C534`, `C548`) also slots `1` to `6`, and
   the first device that answers is used. No HID++ 2.0 answer from either (timeout or HID++ 1.0
   error) -> error with reason `offline`: the device is published offline and retried.
2. Root getFeature for `0x0005`, `0x1000`, `0x1001`, `0x1004`, `0x1F20`, `0x8070`, `0x8071`
   and the settings features.
3. Lighting: 0x8070 if present, else 0x8071; zones and their fixed-colour effect index.
   Zones without a fixed-colour effect are left out.
4. Battery: 0x1004 (getCapabilities) if present, else 0x1000, else 0x1001 or 0x1F20.
5. No zones, no battery and no setting -> not published (error without a status reason).
6. 0x0005 type and name, when present (name falls back to the HID product string; kind falls
   back to the HID usages: mouse collection -> mouse, keyboard collection -> keyboard).

Lighting claim: before the first frame the driver takes the lights from the firmware (0x8070
function 8 `[1, 1]`, 0x8071 function 5 `[1, 3, 5]`), and at close gives them back (`[0, 0]`,
`[1, 0, 0]`). A device with per-key lighting (`0x8080`) is not claimed.

Frames: one single-LED zone per colour zone, mode `Direct`; each zone whose colour changed
gets one set-fixed-colour request, at most every 100 ms.

Properties (read on request; polled every 30 s while watched when a battery is present):
`battery.level` (0x1004 with state of charge, or 0x1000), `battery.charging` (0x1004 status 1
or 2; 0x1000 status 1, 2 or 4), and the settings. A timeout or
HID++ error leaves the value out (the engine reports it unavailable).

Close: the lights go back to the firmware if they were claimed. Settings stay until the device
resets.

## Never sent

- `0x8070` set-effect requests with persistence other than `0`.
- 0x8071 NV config and power mode functions (`0x30`, `0x70`, `0x80`).
- Writes to the onboard profiles (`0x8100` other than the mode), any DFU or firmware feature, any HID++ 1.0 register write to a receiver (pairing, unpairing).

## Confidence

| Fact | Confidence | Basis |
| --- | --- | --- |
| Long report framing, sw id echo, error reply layouts | High | libratbag, OpenRGB agree |
| Root getFeature / getProtocolVersion | High | libratbag |
| 0x8070 getInfo / getZoneInfo / getZoneEffectInfo offsets | High | libratbag, OpenRGB agree |
| set-effect byte 1 is the effect index | Medium-high | OpenRGB (newer, hardware-tested comments); libratbag passes the mode id, which equals the index when "fixed" is entry 1 |
| Byte 5 `0x02` (no ramp) for fixed colour | Medium | OpenRGB, from captures |
| `0x8070` persistence byte 12: `0` volatile, `1` flash | Medium-high | libratbag comment (1 = RAM and flash) and OpenRGB (0 for live updates) |
| `0x8071` persistence byte 12 must be `1` | Medium-high | OpenRGB (two drivers) and Solaar send it; what the device stores is unclear |
| 0x8070 and 0x8071 software-control claim before the first frame | Medium | OpenRGB and Solaar both send it; not seen on hardware |
| Settings features: function numbers and layouts | Medium-high | Solaar, and libratbag where it has them; tested against a simulated device only |
| 0x8071 cluster discovery and set layout | Medium | libratbag (discovery), OpenRGB (set). Power-mode handling that OpenRGB performs is not implemented |
| 0x1000 fields | High | libratbag |
| 0x1004 capabilities flag and status bytes | Medium-high | OpenRGB (status bytes 2-3) and public descriptions |
| 0x2201 getSensorDpi offsets | High | libratbag |
| 0x0005 function numbers and type codes 0/3/4/5/8 | Medium | Public descriptions |
| Receiver: slots 1 to 6, HID++ 1.0 errors arrive on the short collection (seen here as a timeout) | Medium | libratbag, Solaar; only the first answering device is used |
| Behaviour on real devices | Unconfirmed | Needs owner testing |
