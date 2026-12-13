# LIFX LAN protocol

Driver: `lifx` (`crates/lightsmith-drivers/src/net/lights/lifx.rs`), experimental, off by
default. Enable with `[lifx] enabled = true` and the driver gate (`[drivers] enable =
["lifx"]`).

## Device identification

- Manufacturer: LIFX (LiFi Labs). Wi-Fi bulbs, strips (Z, Lightstrip, Beam), tiles, Candle,
  Ceiling and similar.
- Bus: IP network, UDP port 56700 only. No USB ids.
- Identity: every reply header carries the device's 6-byte serial (its MAC) in `target`.
  Discovered devices get `net:0000:0000:<mac12>`. Configured hosts get `net:0000:0000:h<hash>`
  over `lifx:<host>`; their MAC is learnt from the `StateVersion` reply.

## Sources

- LIFX LAN protocol documentation (official, `lan.developer.lifx.com`): packet encoding,
  header, device, light, multizone and tile messages. Terms: LIFX Developer Terms. Facts
  only; no text or code was copied.
- OpenRGB `Controllers/LIFXController` (`GPL-2.0-or-later`, commit
  `fbe93df29f3362c0b9b787700989ee6106deb1b6`): read to confirm header offsets and message
  numbers. Nothing was ported.
- The LIFX `products.json` registry has no open-source licence, so Lightsmith does not ship
  it; capabilities are probed with messages instead (below).

## Confirmed vs. candidate

Nothing below has been run against a real LIFX device by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| 36-byte little-endian header; protocol 1024, addressable 1, origin 0 | high | official docs, OpenRGB |
| `tagged` 1 with an all-zero target for broadcast, 0 with the MAC otherwise | high | official docs |
| A unicast request to the IP with `tagged` 1 and target zero is answered | medium | the documented broadcast form; not stated for unicast |
| Message numbers and payloads listed below | high | official docs |
| Devices without a feature answer `StateUnhandled` (223) | medium | official docs; older firmware may stay silent (Lightsmith then times out) |
| At most 20 messages per second per device | medium | widely repeated LIFX guidance; not found on the current docs pages |

## Messages

Header (36 bytes): size u16; protocol (12 bits) / addressable (bit 12) / tagged (bit 13) /
origin (bits 14-15) u16; source u32; target 8 bytes; 6 reserved; flags byte (bit 0
`res_required`, bit 1 `ack_required`); sequence u8; 8 reserved; type u16; 2 reserved.
Lightsmith uses source `0x4C530001`.

| Message | Type | Payload |
| --- | --- | --- |
| GetService / StateService | 2 / 3 | - / service u8 (1 = UDP), port u32 |
| SetPower (device) | 21 | level u16 (0 or 65535) |
| GetLabel / StateLabel | 23 / 25 | - / label 32 bytes |
| GetVersion / StateVersion | 32 / 33 | - / vendor u32, product u32, reserved u32 |
| SetColor | 102 | reserved u8, HSBK (4 x u16), duration u32 ms (13 bytes) |
| StateUnhandled | 223 | unhandled type u16 |
| SetExtendedColorZones | 510 | duration u32, apply u8, zone index u16, count u8, 82 x HSBK (664 bytes) |
| GetExtendedColorZones / State | 511 / 512 | - / zones count u16, zone index u16, count u8, 82 x HSBK |
| GetDeviceChain / StateDeviceChain | 701 / 702 | - / start u8, 16 x 55-byte tile (width at 16, height at 17), count u8 |
| Set64 | 715 | tile u8, length u8, frame buffer u8, x u8, y u8, width u8, duration u32, 64 x HSBK (522 bytes) |

HSBK: hue and saturation scaled from HSV to 0-65535, brightness = largest RGB channel x 257,
kelvin 3500.

## What Lightsmith does

- Discovery (only while enabled, `discovery = true` and allowed by the gate): broadcasts
  `GetService` to `255.255.255.255:56700` every 60 s from an OS-assigned port and lists the
  devices that answer with `StateService`.
- Open: `GetVersion` (3 tries, 300 ms each; no answer means `offline`), then `GetLabel`,
  then `GetDeviceChain` and `GetExtendedColorZones` to choose the layout:
  - matrix chain whose tiles have at most 64 pixels each: one matrix zone per tile, `Set64`
    per tile;
  - extended multizone with more than one zone: one linear zone, one LED per zone,
    `SetExtendedColorZones` in chunks of 82 (apply on the last chunk);
  - otherwise one colour with `SetColor`.
- The first frame sends `SetPower` on. Black is sent as brightness 0 (the light stays on).
- Rate: frames at most every 50 ms, unchanged frames skipped, at most 20 messages per
  second (sliding window); a held-back frame goes out with the 1 s re-apply.

Left out: tiles larger than 64 pixels (Ceiling 13x26 needs frame buffer copy) fall back to
one colour; legacy multizone devices without the extended messages get one colour; the
`_lifx._udp` mDNS advertisement is not used.

## Safety notes

All messages used are volatile runtime state. No label, location, Wi-Fi, firmware or
configuration message is sent.
