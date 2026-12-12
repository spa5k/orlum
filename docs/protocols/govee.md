# Govee LAN API

Driver: `govee` (`crates/lightsmith-drivers/src/net/lights/govee.rs`), experimental, off by
default. Enable with `[govee] enabled = true` and the driver gate (`[drivers] enable =
["govee"]`).

## Device identification

- Manufacturer: Govee. Wi-Fi lights (bulbs, strips, light bars, floor lamps) whose "LAN Control"
  switch is turned on in the Govee Home app. Model codes are `H` followed by digits (the `sku`).
- Bus: IP network, UDP only. No USB ids.
- Identity: the scan reply carries a `device` id written like a MAC address. Lightsmith uses
  the last six bytes (or the whole value when it has six) as the MAC, so discovered devices get
  `net:0000:0000:<mac12>`. Configured hosts get `net:0000:0000:h<hash>` over `govee:<host>`.

## Sources

- Govee Developer Platform, "LAN API" guide (official, public), the user manual section
  "WLAN guide" on govee.com and developer.govee.com.
- These notes were written from the official guide's message formats; they were not
  re-checked against a second source or a capture in this change. No code was copied.

## Confirmed vs. candidate

Nothing below has been run against a real Govee device by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| Scan: JSON to multicast `239.255.255.250`, UDP port 4001 | high | official guide |
| Replies arrive on UDP port 4002 of the scanning host | high | official guide |
| Control commands go to UDP port 4003 of the device | high | official guide |
| Command shapes `turn`, `brightness`, `colorwc`, `devStatus` | high | official guide |
| `colorwc` with `colorTemInKelvin` 0 uses the RGB value | medium | guide shows both fields; 0 meaning "use RGB" is not stated outright |
| Replies to the scan are unicast to the sender (no group join needed) | medium | guide names port 4002 only; Lightsmith does not join a group |
| The last six bytes of the 8-byte `device` id are the MAC | medium | inferred from the id format; only used to build a stable id |
| Devices accept about ten commands per second | low | no published limit; Lightsmith caps itself at ten |

## Messages

Every message is one UDP datagram holding a JSON object of the form
`{"msg": {"cmd": <name>, "data": {...}}}`.

- Scan request (to `239.255.255.250:4001`):
  `{"msg":{"cmd":"scan","data":{"account_topic":"reserve"}}}`
- Scan reply (to port 4002): `data` holds `ip`, `device`, `sku`, `bleVersionHard`,
  `bleVersionSoft`, `wifiVersionHard`, `wifiVersionSoft`.
- `turn`: `{"msg":{"cmd":"turn","data":{"value":1}}}` (1 on, 0 off).
- `brightness`: `{"msg":{"cmd":"brightness","data":{"value":100}}}` (1 to 100 percent).
- `colorwc`: `{"msg":{"cmd":"colorwc","data":{"color":{"r":0,"g":0,"b":255},"colorTemInKelvin":0}}}`.
- `devStatus`: `{"msg":{"cmd":"devStatus","data":{}}}`; the reply (to port 4002) reports
  `onOff`, `brightness`, `color` and `colorTemInKelvin`. Lightsmith does not use it yet.

## What Lightsmith does

- Discovery (only while `[govee] enabled = true`, `discovery = true` and the gate allows the
  driver): binds UDP port 4002, sends the scan every 60 s and collects replies for 3 s. The
  thread stops when the bus is dropped. If port 4002 is taken, discovery is off and configured
  hosts still work.
- Each light is kind `light` with one single-LED zone. A frame sends `colorwc`; black sends
  `turn` 0; the first non-black colour after off (or after opening) sends `turn` 1, and
  `brightness` 100 is sent once.
- Rate: frames at most every 100 ms, unchanged colours are skipped, and a sliding window
  allows at most ten commands per second. A frame held back by the window is sent by the
  engine's 1 s re-apply.
- Close sends nothing.

## Safety notes

All commands are volatile runtime state. The LAN API has no save, firmware or configuration
commands, and Lightsmith sends none.
