# Twinkly xled protocol

Driver: `twinkly` (`crates/lightsmith-drivers/src/net/lights/twinkly.rs`), experimental, off
by default. Enable with `[twinkly] enabled = true` and the driver gate (`[drivers] enable =
["twinkly"]`).

## Device identification

- Manufacturer: Twinkly (Ledworks). Wi-Fi LED strings, curtains, Flex, Squares and similar.
- Bus: IP network. HTTP port 80 (`/xled/v1/…`), UDP 7777 (real-time frames), UDP 5555
  (discovery).
- Identity: `gestalt` reports `mac`. Discovered devices get `net:0000:0000:<mac12>`;
  configured hosts get `net:0000:0000:h<hash>` over `twinkly:<host>`.

## Sources

- xled-docs (`xled/xled-docs`, MIT, © 2017 Pavol Babinčák): `protocol_details` and
  `rest_api`. Facts only; no text was copied.
- xled (`scrool/xled`, MIT, same author): `xled/control.py`, read to confirm the token
  handling. No code was copied.
- OpenRGB has no Twinkly controller.

## Confirmed vs. candidate

Nothing below has been run against a real Twinkly by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| `POST /xled/v1/login` with a base64 32-byte `challenge` returns `authentication_token` (base64 of 8 bytes), `challenge-response`, `authentication_token_expires_in` | high | xled-docs |
| `POST /xled/v1/verify` with header `X-Auth-Token` and `{"challenge-response": …}` | high | xled-docs |
| `GET /xled/v1/gestalt` (no auth) has `number_of_led`, `led_profile` (`RGB`/`RGBW`), `mac`, `device_name`, `product_code` | high | xled-docs |
| `GET /xled/v1/fw/version` returns `{"version":"x.y.z"}` | high | xled-docs |
| `POST /xled/v1/led/mode` `{"mode":"rt"}` selects real-time mode | high | xled-docs, xled |
| RGBW LEDs take bytes in the order W, R, G, B | high | xled-docs |
| Frame version 1 below firmware 2.0.0, version 2 up to 2.4.6, version 3 from 2.4.14 | medium | xled-docs; 2.4.7-2.4.13 are not documented (Lightsmith uses version 2 there) |
| The device leaves real-time mode when frames stop | medium | xled-docs (no duration given) |
| Discovery reply: IP (last octet first), 2 bytes, device name, `0x00` | high | xled-docs (the 2 bytes are `yu`, not `OK` as the text says) |

## Messages

Real-time datagrams to UDP 7777 (token = the 8 decoded bytes):

- Version 1: `0x01`, token, LED count (1 byte), all LED bytes.
- Version 2: `0x02`, token, `0x00`, all LED bytes.
- Version 3: `0x03`, token, `0x00 0x00`, fragment number (from 0), up to 900 LED bytes; a
  frame is split over as many datagrams as needed.

Discovery: `0x01` + `discover` broadcast to UDP 5555.

## What Lightsmith does

- Discovery (only while enabled, `discovery = true` and allowed by the gate): the discovery
  broadcast every 60 s; each answering device is asked for `gestalt` to learn its MAC.
- Open: `gestalt` and `fw/version` (unreachable means `offline`), then login, verify and
  `led/mode` `rt`. The frame version comes from the firmware version.
- One linear zone with one LED per light; RGBW devices take RGBW frames (W first on the
  wire).
- Every frame is sent (no change check), at most every 40 ms, and re-sent every second so
  the device stays in real-time mode. Real-time mode is asserted again every 30 s, and the
  login is renewed 5 minutes before the token expires.
- Close sends nothing; the device returns to its own effect when frames stop.

Left out: LED layout coordinates (`/xled/v1/led/layout/full`), movies and effects, and
version 1 devices with more than 255 LEDs (reported `unsupported`).

## Safety notes

Only login, verify, mode and real-time frames are used. No movie upload, network
configuration, device name, firmware or reset endpoint is called.
