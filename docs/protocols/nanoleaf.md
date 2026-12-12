# Nanoleaf OpenAPI and external control

Driver: `nanoleaf` (`crates/lightsmith-drivers/src/net/lights/nanoleaf.rs`), experimental, off
by default. Enable with `[nanoleaf] enabled = true`, a `[[nanoleaf.device]]` entry with `host`
and `token`, and the driver gate (`[drivers] enable = ["nanoleaf"]`).

## Device identification

- Manufacturer: Nanoleaf. Wi-Fi panel controllers: Light Panels (Aurora), Canvas, Shapes
  (hexagons, triangles, mini triangles), Elements, Lines. Model codes `NL22`, `NL29`, `NL42`,
  `NL47`, `NL52`, `NL59` and similar.
- Bus: IP network. HTTP on TCP port 16021, external control streaming on UDP port 60222.
- Discovery: mDNS service `_nanoleafapi._tcp`, TXT keys `id` (MAC-like device id), `md`
  (model), `srcvers` (firmware).
- Ids: `net:0000:0000:<mac12>` from the mDNS `id`; configured hosts get
  `net:0000:0000:h<hash>` over `nanoleaf:<host>`.

## Sources

- Nanoleaf OpenAPI documentation (official; available to registered developers at
  nanoleaf.me "Developer" pages): authorization, `panelLayout/layout`, `effects`,
  external control (Streaming) v1/v2 sections.
- These notes were written from the official OpenAPI's formats; they were not re-checked
  against a second source or a capture in this change. No code was copied.

## Confirmed vs. candidate

Nothing below has been run against a real Nanoleaf controller by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| HTTP API on port 16021, paths under `/api/v1/<token>/` | high | official OpenAPI |
| Pairing: hold power 5-7 s, then `POST /api/v1/new` returns `auth_token` | high | official OpenAPI |
| `GET /api/v1/<token>/panelLayout/layout` returns `positionData` with `panelId`, `x`, `y`, `o`, `shapeType` | high | official OpenAPI |
| `PUT /api/v1/<token>/effects` with `write.command = display`, `animType = extControl`, `extControlVersion = v2` starts streaming | high | official OpenAPI |
| v2 stream on UDP 60222: u16 BE count, per panel u16 BE id, r, g, b, w, u16 BE transition (100 ms units) | high | official OpenAPI |
| Shape types 1, 12, 16, 19, 20 (Rhythm module, Shapes controller, Lines connector, controller cap, power connector) carry no light | medium | official shape table; newer types may be missing |
| mDNS TXT `id` is the controller MAC | medium | MAC-like value; not stated as a MAC in the docs |
| Streaming at 20 fps is safe | medium | docs recommend not exceeding roughly 10-20 updates per second |
| HTTP 401/403 means a wrong or revoked token | high | official OpenAPI |

## Messages

- Info: `GET /api/v1/<token>/` returns `name`, `serialNo`, `manufacturer`, `firmwareVersion`,
  `model`, `state`, `effects`, `panelLayout`.
- Layout: `GET /api/v1/<token>/panelLayout/layout` returns `numPanels`, `sideLength` and
  `positionData`. Coordinates grow to the right (`x`) and upwards (`y`).
- External control: `PUT /api/v1/<token>/effects` with
  `{"write":{"command":"display","animType":"extControl","extControlVersion":"v2"}}`.
  The reply has no body for v2.
- v2 frame (one UDP datagram to port 60222):

  | Bytes | Field |
  | --- | --- |
  | 0-1 | number of panels, u16 big-endian |
  | then per panel: 0-1 | panel id, u16 big-endian |
  | 2, 3, 4 | red, green, blue |
  | 5 | white (0) |
  | 6-7 | transition time in 100 ms units, u16 big-endian |

## What Lightsmith does

- Without `token` the device is published with status `access_denied` and a hint that
  explains pairing (hold the power button 5 to 7 seconds, then `POST /api/v1/new`, put the
  token in config.toml). Nothing is sent to the device. Lightsmith does not pair by itself.
- With a token: reads the info and the layout, publishes kind `light` with one zone
  "Panels" holding an LED per light panel at its layout position (y flipped so it grows
  downwards), and skips controllers and connectors.
- The first frame switches the controller to external control v2 (once); every frame is one
  v2 datagram with transition time 0. Frames at most every 50 ms (20 fps).
- Close sends nothing; external control ends when the controller gets another command (app,
  button or power cycle). Nothing persistent is changed.

## Safety notes

External control and colour streaming are volatile. Lightsmith never sends `POST
/api/v1/new`, never deletes tokens (`DELETE /api/v1/<token>`), and never writes effects,
names or settings to the controller.
