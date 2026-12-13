# Yeelight Inter-Operation protocol

Driver: `yeelight` (`crates/lightsmith-drivers/src/net/lights/yeelight.rs`), experimental,
off by default. Enable with `[yeelight] enabled = true` and the driver gate (`[drivers]
enable = ["yeelight"]`).

## Device identification

- Manufacturer: Yeelight. Wi-Fi colour bulbs, strips and lamps with "LAN Control" turned on
  in the Yeelight app.
- Bus: IP network. TCP 55443 for commands, UDP multicast `239.255.255.250:1982` for search.
- Identity: the search reply carries a 64-bit `id` but no MAC. Lightsmith uses the low 48
  bits of `id` as the identity of discovered devices (`net:0000:0000:<12 hex>`). Configured
  hosts get `net:0000:0000:h<hash>` over `yeelight:<host>`.

## Sources

- Yeelight WiFi Light Inter-Operation Specification (official PDF, yeelight.com): search,
  command format, `set_rgb`, `set_bright`, `set_power`, `set_music` and the quota. Facts
  only; no text was copied.
- OpenRGB `Controllers/YeelightController` (`GPL-2.0-or-later`, commit
  `fbe93df29f3362c0b9b787700989ee6106deb1b6`): read to confirm music mode use. Nothing was
  ported.
- python-yeelight (BSD-2-Clause) was not needed.

## Confirmed vs. candidate

Nothing below has been run against a real Yeelight by Lightsmith yet.

| Fact | Confidence | Basis |
| --- | --- | --- |
| Commands are JSON objects `{"id","method","params"}` ending in `\r\n` on TCP 55443 | high | spec |
| `set_rgb` 0-16777215, `set_bright` 1-100, `set_power` "on"/"off", effect "sudden" with a duration | high | spec |
| `set_power` mode 2 turns the light on in RGB mode | high | spec |
| 60 commands per minute per device (144 for all devices) outside music mode | high | spec |
| After `set_music [1, host, port]` the bulb connects to that TCP server; commands on it have no quota and no replies | high | spec |
| Search: `M-SEARCH` with `ST: wifi_bulb`; reply headers `Location`, `id`, `model`, `name`, `support` | high | spec |

## Messages

- Search (UDP to `239.255.255.250:1982`):
  `M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1982\r\nMAN: "ssdp:discover"\r\nST: wifi_bulb\r\n`.
  The reply is unicast to the sender and starts `HTTP/1.1 200 OK`;
  `Location: yeelight://<ip>:55443`.
- `{"id":1,"method":"set_power","params":["on","sudden",30,2]}`
- `{"id":2,"method":"set_rgb","params":[16711680,"sudden",30]}`
- `{"id":3,"method":"set_bright","params":[50,"sudden",30]}`
- `{"id":4,"method":"set_music","params":[1,"192.168.0.2",54321]}`
- Replies: `{"id":1,"result":["ok"]}` or `{"id":1,"error":{"code":-1,"message":"…"}}`;
  property changes arrive as `{"method":"props","params":{…}}`.

## What Lightsmith does

- Discovery (only while enabled, `discovery = true` and allowed by the gate): one search
  every 60 s from an OS-assigned port.
- Open: TCP connect to 55443 (refused or unreachable means `offline`; a refusal adds a hint
  to turn on LAN Control). Then music mode: listen on the address of the control connection
  with an OS-assigned port, send `set_music`, and wait 2 s for the bulb to connect.
- One single-LED zone. A colour is scaled so its largest channel is 255 (`set_rgb`) with its
  brightness in `set_bright` (sent only when it changes). The first colour sends `set_power`
  on in RGB mode; black sends `set_power` off.
- Music mode accepted: commands go over the bulb's connection, frames every 50 ms.
- Music mode refused: commands go over the control connection, at most one colour command
  per second and at most 60 commands in any minute; a held-back frame goes out with the 1 s
  re-apply. Replies on the control connection are read and dropped.
- Close drops the music connection, which ends music mode.

## Safety notes

All commands used are volatile. `set_default` (save state), `set_name`, `cron_*` and any
Wi-Fi setup are never sent.
