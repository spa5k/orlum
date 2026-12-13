# TP-Link Kasa legacy protocol (port 9999)

Driver: `kasa` (`crates/lightsmith-drivers/src/net/lights/kasa.rs`), experimental, off by
default. Enable with `[kasa] enabled = true` and the driver gate (`[drivers] enable =
["kasa"]`).

## Device identification

- Manufacturer: TP-Link. Kasa colour bulbs (KL130, KL135, LB130, ...) and light strips
  (KL400, KL420, KL430) on firmware that still answers the legacy protocol.
- Bus: IP network, TCP 9999 (control) and UDP 9999 (discovery). No USB ids.
- Identity: `get_sysinfo` has `mac` (plugs) or `mic_mac` (bulbs). Discovered devices get
  `net:0000:0000:<mac12>`; configured hosts get `net:0000:0000:h<hash>` over `kasa:<host>`.

## Sources

- python-kasa (`python-kasa/python-kasa`, GPL-3.0-or-later; LICENSE starts with the pyHS100
  copyright): `kasa/transports/xortransport.py`, `kasa/iot/iotbulb.py`,
  `kasa/iot/iotlightstrip.py`, `kasa/discover.py`, `kasa/device_factory.py`, read for facts.
  No code was copied.
- OpenRGB `Controllers/KasaSmartController` (`GPL-2.0-or-later`, commit
  `fbe93df29f3362c0b9b787700989ee6106deb1b6`): read to confirm the command shapes and the
  strip service. Nothing was ported.

## Confirmed vs. candidate

Nothing below has been run against a real Kasa device by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| XOR autokey cipher with initial key 171 | high | python-kasa, OpenRGB |
| TCP: 4-byte big-endian plaintext length, then the cipher text | high | python-kasa |
| UDP discovery: the encrypted `get_sysinfo` without the length prefix | high | python-kasa |
| Type in `mic_type` or `type`; bulbs contain `SMARTBULB`; `is_color` 1 for colour | high | python-kasa, OpenRGB |
| Strips: `length` in sysinfo, model `KL4…`, service `smartlife.iot.lightStrip` / `set_light_state` | high | python-kasa, OpenRGB |
| Bulb hue 0-360, saturation and brightness 0-100 | high | python-kasa |
| Newer firmware (KLAP) and Tapo devices refuse port 9999 | medium | python-kasa docstring ("legacy devices ... 9999, newer devices on 20002") |
| Five commands per second are safe | low | no published limit; Lightsmith caps itself at five |

Known vector: `{"system":{"get_sysinfo":{}}}` (29 bytes) encrypts to
`d0 f2 81 f8 8b ff 9a f7 d5 ef 94 b6 d1 b4 c0 9f ec 95 e6 8f e1 87 e8 ca f0 8b f6 8b f6`.

## Messages

- `{"system":{"get_sysinfo":{}}}`
- Bulb: `{"smartlife.iot.smartbulb.lightingservice":{"transition_light_state":{"on_off":1,"hue":0,"saturation":100,"brightness":100,"color_temp":0,"ignore_default":1,"transition_period":0}}}`;
  off: `{"…lightingservice":{"transition_light_state":{"on_off":0,"transition_period":0}}}`.
- Strip: `{"smartlife.iot.lightStrip":{"set_light_state":{"on_off":1,"hue":240,"saturation":100,"brightness":50,"color_temp":0,"transition":0}}}`;
  off: `{"smartlife.iot.lightStrip":{"set_light_state":{"on_off":0,"transition":0}}}`.

## What Lightsmith does

- Discovery (only while enabled, `discovery = true` and allowed by the gate): the encrypted
  `get_sysinfo` broadcast to `255.255.255.255:9999` every 60 s; only colour bulbs and strips
  are listed.
- Open: TCP connect to 9999 (3 s timeout). A refused connection is reported `unsupported`
  with a hint that KLAP and Tapo devices need a TP-Link cloud account, which Lightsmith does
  not use; no answer means `offline`. Non-colour devices are `unsupported`.
- One single-LED zone (strips are one colour). Black turns the light off. The connection is
  kept and reopened once if the device closed it. Every command's reply is read.
- Rate: frames at most every 200 ms, unchanged colours skipped, at most five commands per
  second.

Left out: per-segment strip colours (`groups`; no source the driver could rely on), KLAP,
Tapo and the UDP 20002 discovery (all need account credentials). Lightsmith never asks for,
stores or sends TP-Link credentials.

## Safety notes

Only light-state commands are sent. No schedule, cloud binding, alias, reboot, reset or
firmware command is used.
