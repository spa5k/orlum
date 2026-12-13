# WiZ local UDP API

Driver: `wiz` (`crates/lightsmith-drivers/src/net/lights/wiz.rs`), experimental, off by
default. Enable with `[wiz] enabled = true` and the driver gate (`[drivers] enable =
["wiz"]`).

## Device identification

- Manufacturer: WiZ (Signify; also sold as Philips Smart LED "WiZ Connected"). Wi-Fi bulbs,
  strips and lamps.
- Bus: IP network, UDP port 38899 only. No USB ids.
- Identity: `getSystemConfig` and the discovery reply carry `mac` (12 hex digits).
  Discovered devices get `net:0000:0000:<mac12>`; configured hosts get
  `net:0000:0000:h<hash>` over `wiz:<host>`.

## Sources

- pywizlight (`sbidy/pywizlight`, MIT): `bulb.py`, `discovery.py` and the README, read for
  message shapes and ranges. No code was copied.
- OpenRGB `Controllers/PhilipsWizController` (`GPL-2.0-or-later`, commit
  `fbe93df29f3362c0b9b787700989ee6106deb1b6`): read to confirm `setPilot` fields. Nothing was
  ported.
- WiZ publishes no official local API document.

## Confirmed vs. candidate

Nothing below has been run against a real WiZ light by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| JSON datagrams to UDP 38899; replies come back to the sender's port | high | pywizlight, OpenRGB |
| `getSystemConfig` reply has `mac`, `moduleName`, `fwVersion` | high | pywizlight (`moduleName` missing on firmware 1.8.0) |
| `setPilot` with `r`, `g`, `b`, `c`, `w` (0-255), `dimming` (%), `state` | high | pywizlight, OpenRGB |
| Lowest accepted `dimming` is 10 by default | medium | pywizlight default `minDimLevel` |
| Broadcast `registration` with `register` false is answered with `result.mac` | high | pywizlight discovery |
| Ten commands per second are safe | low | no published limit; Lightsmith caps itself at ten |

## Messages

- `{"method":"getSystemConfig","params":{}}`; reply
  `{"method":"getSystemConfig","env":"pro","result":{"mac":"…","moduleName":"…","fwVersion":"…",…}}`.
- `{"method":"setPilot","params":{"state":true,"r":255,"g":128,"b":0,"c":0,"w":0,"dimming":50}}`.
- Off: `{"method":"setPilot","params":{"state":false}}`.
- Discovery: `{"method":"registration","params":{"phoneMac":"AAAAAAAAAAAA","register":false,"phoneIp":"1.2.3.4","id":"1"}}`
  broadcast to `255.255.255.255:38899`; the placeholder phone values are what pywizlight
  sends and register nothing.

## What Lightsmith does

- Discovery (only while enabled, `discovery = true` and allowed by the gate): the
  registration broadcast every 60 s from an OS-assigned port.
- Open: `getSystemConfig` (3 tries, 300 ms each; no answer means `offline`).
- One single-LED zone. A colour is scaled so its largest channel is 255 and its brightness
  goes into `dimming` (10-100 %); black sends `state` false.
- Rate: frames at most every 100 ms, unchanged colours skipped, at most ten commands per
  second.

Left out: the cool and warm white channels (`c`, `w` stay 0), scenes, and signed requests.

## Safety notes

`setPilot` is volatile runtime state. No Wi-Fi, firmware, reset or `registration` with
`register` true is sent.
