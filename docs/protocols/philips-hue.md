# Philips Hue protocol notes

Research notes for Lightsmith (clean-room; written from public documentation and
open-source implementations; nothing has been tested on hardware, no Signify software was
downloaded, and no Hue bridge was contacted — the one cloud-discovery request made while
researching returned an empty list). Hue is fundamentally **bridge-mediated**: Lightsmith
never talks to a bulb directly (they are Zigbee Light Link devices); it talks to the Hue
Bridge over the LAN. Four protocol families exist: (1) **bridge discovery** — mDNS
`_hue._tcp`, the cloud endpoint `https://discovery.meethue.com`, and (legacy) SSDP;
(2) **link-button pairing** — unauthenticated `POST /api` with `devicetype` and
`generateclientkey`, which mints an application key (username) and, on request, a
`clientkey`; (3) **CLIP v1 / CLIP v2 REST** — `PUT` state to lights at ~10 commands/s
(v1 groups ~1/s), v2 over HTTPS with the `hue-application-key` header and an SSE event
stream; and (4) the **Entertainment streaming API** — DTLS 1.2 with PSK
(`TLS_PSK_WITH_AES_128_GCM_SHA256`) on UDP 2100 carrying binary "HueStream" v1/v2 frames at
25–60 Hz, where v2 addresses channels of an entertainment configuration with 16-bit RGB
per channel. Entertainment streaming is the only path that gives per-light, real-time
colours suitable for Lightsmith effects; the REST APIs are for state, discovery and
starting/stopping streams. Best first implementation: discovery + pairing + CLIP v2 state
(read-only) + v2 entertainment streaming; CLIP v1 only as a fallback for the 2015 round
bridge.

## Sources

No OpenRGB files are involved for this brand (the licensing/SPDX rule therefore has no
OpenRGB rows here). Everything below is public documentation or open-source code used for
**facts only** (byte layouts, endpoints, limits); nothing was copied.

| Source | Licence / notes | Used for |
| --- | --- | --- |
| `https://discovery.meethue.com` | Signify public endpoint | fetched live during research: returns a JSON array of bridge IPs behind the caller's public IP (`[]` observed on a network with none); rate-limited per caller |
| `https://developers.meethue.com/` (Hue API v2, Hue Entertainment sections) | Signify developer portal | canonical reference; all deep pages redirect to a login for anonymous fetches, so details below were corroborated from the mirrors listed next |
| IoTech blog, "Philips Hue Entertainment API" (`https://iotech.blog/posts/philips-hue-entertainment-api`) | blog post | pairing command, v2 start/stop calls, DTLS cipher + PSK identity mapping, HueStream v2 example bytes, 50–60 Hz vs 25 Hz Zigbee rate |
| diyHue `BridgeEmulator/services/entertainment.py` (github.com/diyhue/diyHue, master @ 2026-12) | repository licence is custom ("Other"/NOASSERTION on GitHub) — facts only | DTLS server flags (`-dtls1_2 -psk <hex> -psk_identity <username> -nocert`), inactivity timeouts, stop/restore semantics, v1 stream start/stop REST calls |
| diyHue `BridgeEmulator/services/entertainment_stream.py` | same | exact HueStream frame reader: `parse_v1` (16-byte header, 9-byte entries), `parse_v2` (52-byte header, 7-byte entries), colour-space byte positions |
| Hue Essentials forum, thread "Gradient lightstrip not working anymore", post by vchlum (`https://community.hueessentials.com/t/gradient-lightstrip-not-working-anymore/1807/17`) | forum post | v1.0 message header byte dump and gradient-strip segment entries (device type `0x01`, ids `0x00`–`0x06`) |
| music-assistant/hue-entertainment (github.com/music-assistant/hue-entertainment) | open-source client | cross-check: DTLS-PSK + HueStream v2, duplicated-byte RGB16 encoding, gamut/colour-mode notes, Zigbee 25 Hz decimation |
| Apollon77/artnet-bridge `packages/protocol-hue/README.md` | open-source README | cross-check: cipher suite, ~50 Hz pacing, v2 "16-byte header + 36-byte UUID + 7 bytes/channel", area limits |
| enginkirmaci/lumux `src/lumux/entertainment.py` | open-source client | cross-check: header size constants (9/2/1/2/1/1 → 16), UUID 36 bytes, channel 7 bytes, max-20-channels |
| "Philipps Hue API" notes, `https://notes.nicolasdeville.com/helpers/philips-hue-api` | notes page | CLIP v1/v2 rate limits (~10/s lights, ~1/s groups), transitiontime units, self-signed bridge certificate, SSE batching |
| openHAB Philips Hue binding docs (`https://www.openhab.org/addons/bindings/hue/doc/readme_v1.html`) | open-source docs | v1 thing/modelid landscape |
| Domotic Project "Controlling Philips Hue lights with Raspberry Pi" (`https://domoticproject.com/...`) and Home Assistant issue #106937 | articles/issue | mDNS `_hue._tcp` TXT records (`modelid`, `bridgeid`), service port 80 |
| LumaSync pairing docs (`https://lumasync.app/docs/hue/pairing`) | vendor-neutral app docs | Hue Bridge Pro serves the local API over HTTPS only (port 80 closed); mDNS + cloud fallback discovery flow |

## Device table

Hue devices have no USB VID:PID — the bridge is Ethernet, and lights are Zigbee end
devices reached only through it, so `VID:PID` is `n/a` throughout. The bridge model ids
below come from mDNS TXT records observed in public captures.

| Device | Kind | VID:PID | Transport | Protocol family | Source |
| --- | --- | --- | --- | --- | --- |
| Hue Bridge (round, 2015, modelid BS001) | other | n/a | LAN HTTP :80 | CLIP v1 (no entertainment API) | Signify docs / public docs |
| Hue Bridge (square, modelid BS002) | other | n/a | LAN HTTP :80 + HTTPS :443 + UDP 2100 | CLIP v1 + CLIP v2 + Entertainment | Signify docs / mDNS captures |
| Hue Bridge (current square, modelid BSB002) | other | n/a | LAN HTTP :80 + HTTPS :443 + UDP 2100 | CLIP v1 + CLIP v2 + Entertainment | mDNS TXT (`modelid=BSB002`) |
| Hue Bridge Pro | other | n/a | LAN **HTTPS :443 only** (port 80 closed) + UDP 2100 | CLIP v2 + Entertainment | LumaSync pairing docs |
| Hue White & Color Ambiance bulbs (several generations, Zigbee) | light | n/a | via bridge (CLIP light state / streaming channel) | CLIP light state; HueStream channel | Signify product lines |
| Hue White Ambiance / White bulbs | light | n/a | via bridge | CLIP light state (no colour) | Signify product lines |
| Hue gradient lightstrip (modelids LCX001, LCX002, LCX003, LCX004, 915005987201) | led_strip | n/a | via bridge | HueStream segments (v1 type `0x01`) or v2 channels | diyHue gradient-strip modelid list |
| Hue Play lightbar / Go / Iris / Bloom (colour lights) | light | n/a | via bridge | HueStream channel | Signify product lines |
| Hue outdoor lighting (Lily, Econic, Impress families) | light | n/a | via bridge | CLIP light state; HueStream channel | Signify product lines |

(The Zigbee light modelid space is large and changes per generation; the LCX00x gradient
modelids above are the ones this research verified verbatim. Lightsmith enumerates actual
lights from the bridge's own API rather than a local table.)

## Protocol families

### 1. Bridge discovery

Three discovery paths exist; any candidate can be verified by reading `GET /api/config`
(unauthenticated) or `GET /clip/v2/resource/bridge` (v2, HTTPS). What Lightsmith uses (mDNS
and configured hosts, no cloud endpoint) is in "Lightsmith implementation" below.

- **mDNS/DNS-SD:** browse service type `_hue._tcp` (domain `local`). Bridges announce on
  IPv4 and IPv6 with SRV port **80**, hostname `Philips-hue.local`, and TXT records
  `modelid` (e.g. `BSB002`) and `bridgeid` (`001788fffe` + MAC, 16 hex chars). The service
  instance name carries a device identifier. No additional TXT keys are needed for pairing.
- **Cloud nupnp endpoint:** `GET https://discovery.meethue.com` returns a JSON array of
  IPv4 address strings — the bridges registered behind the caller's current public IP.
  There is no authentication; the endpoint rate-limits per caller address (non-200 answers
  when over-polled). Observed live: `[]` where no bridge is registered. A legacy variant at
  `https://www.meethue.com/api/nupnp` is defunct.
- **SSDP (legacy):** M-SEARCH `ssdp:all` on `239.255.255.250:1900`; round-era bridges
  answer with a UPnP description (`/description.xml`); not all current firmware answers.

Bridge Pro caveat: discovery via mDNS and the cloud endpoint still works, but port 80 is
closed — CLIP v1 (plain HTTP) calls will fail at the transport layer and pairing must go
over HTTPS.

### 2. Link-button pairing (application key minting)

Transport: `POST http://<bridge-ip>/api` (or `https://…` with certificate verification
disabled — the bridge certificate is self-signed and per-device). Body:

```json
{"devicetype": "lightsmith#<hostname>", "generateclientkey": true}
```

- `devicetype` is `appname#username` (free text, shown in the bridge's app list);
  `generateclientkey: true` additionally returns the entertainment PSK.
- Until the physical link button (or app-side authorisation) is pressed, the bridge
  answers with an error object of type **101** ("link button not pressed") — the client
  should poll with a delay of about 1 s until success.
- On success the bridge answers (HTTPS, cert unchecked) with
  `[{"success": {"username": "<app key>", "clientkey": "<client key>"}}]`.
  The `username` authenticates CLIP v1 URLs and is sent as the `hue-application-key`
  header for CLIP v2; the `clientkey` (32 hex characters = 16 bytes) is the DTLS PSK for
  entertainment streaming and cannot be retrieved again later — losing it means re-pairing.
- One application key per `devicetype` instance is the normal pattern; keys can be
  deleted via `DELETE /api/<key>/config/whitelist/<key>` (v1) or the v2 `auth` resources.

Non-lighting note: pairing is the only step that requires physical user interaction.

### 3. CLIP v1 (local REST, HTTP :80)

Transport: plain HTTP, resources under `/api/<username>/…`. JSON bodies; the response to
every write is an array of `{"success": {...}}` / `{"error": {...}}` objects (error type
101 = link button not pressed). Relevant resources: `/lights`, `/lights/<id>/state`,
`/groups`, `/groups/<id>/action`, `/scenes`, `/config`, `/capabilities`.

Light state `PUT /api/<key>/lights/<id>/state` fields:

| Field | Type / range | Meaning |
| --- | --- | --- |
| `on` | bool | on/off |
| `bri` | 1–254 (255 = restore previous) | brightness |
| `hue` | 0–65535 | hue (0–360° × 182.04) |
| `sat` | 0–254 | saturation |
| `xy` | [0.0–1.0, 0.0–1.0] | CIE 1931 colour coordinates (preferred over hue/sat) |
| `ct` | 153–500 | colour temperature in mirek |
| `effect` | `"none"` / `"colorloop"` | bulb-side colour loop |
| `alert` | `"none"` / `"select"` / `"lselect"` | one/two flash(es) |
| `transitiontime` | integer ×100 ms (default 4) | fade duration; `1` ≈ instant |

**Rate limits (the reason Lightsmith must not "stream" over CLIP v1):** keep to roughly
**10 commands per second to `/lights` and 1 command per second to `/groups`**; above that
the bridge queues or silently drops commands (official guidance, reproduced by several
independent implementations). This is the documented, hardware-enforced behaviour — for
animation use the Entertainment API instead. There is no keep-alive and no flash/EEPROM
concept (bulb state is volatile for streaming; normal state persists on the bulb).

Non-lighting features readable via v1: `/lights/<id>` reports reachable, battery (sensors),
swupdate state, and the model/manufacturer identifiers Lightsmith can use for gamut data.

### 4. CLIP v2 (local REST, HTTPS :443)

Transport: HTTPS with the bridge's **self-signed certificate** (clients must skip
verification or pin the per-device certificate). Authentication is the header
`hue-application-key: <app key>` (no URL key). Resources live under
`/clip/v2/resource/<type>[/<id>]` with `GET` (list/one), `PUT` (update), `POST` (create),
`DELETE`. Every response is `{"errors": [...], "data": [...]}` with `id` (v2 UUID, e.g.
`6eaf3b98-418d-48f3-89e4-a374cf9ef290`) and `id_v1` links. Events: `GET
/eventstream/clip/v2` is a server-sent-event feed (changes batched at roughly 1
message/s — good for state sync, not for animation). Key resource types: `bridge`,
`device`, `light`, `grouped_light`, `room`, `zone`, `scene`, `entertainment`,
`entertainment_configuration`. The same ~10/s per-light rate guidance applies.

Entertainment resources:

- `GET /clip/v2/resource/entertainment_configuration` lists areas; each has `status`
  (`inactive`/`active`), `configuration_type`, `channels[]` (each with `channel_id`,
  `position`, `members[].service.rid` → the light service) and `locations` (relative
  positions used by Hue Sync).
- **Start streaming:** `PUT /clip/v2/resource/entertainment_configuration/<id>` with
  `{"action": "start"}`. **Stop:** the same with `{"action": "stop"}`. Only one stream per
  area; starting an area another client is streaming fails. The area stops by itself
  within seconds if no streaming data arrives, so Lightsmith should start the stream and
  connect in the same code path.

### 5. Entertainment streaming (DTLS-PSK + HueStream, UDP 2100)

Transport: UDP to bridge port **2100**, wrapped in **DTLS 1.2** with pre-shared key
ciphersuite **`TLS_PSK_WITH_AES_128_GCM_SHA256`** (OpenSSL name
`PSK-AES128-GCM-SHA256`). PSK identity = the application key (`username`), PSK value = the
`clientkey` (hex-decoded to 16 raw bytes). No certificates are used on this connection.
The bridge's DTLS handshake is only active for an area after the REST "start" above; a
client that connects while no stream is active cannot complete the handshake.

#### HueStream message format (both versions share the first 16 bytes)

All multi-byte values are big-endian. Offsets are from the start of the UDP payload.

| Offset | Length | Meaning |
| --- | --- | --- |
| 0 | 9 | ASCII `"HueStream"` |
| 9 | 1 | protocol version major: `0x01` (v1) or `0x02` (v2) |
| 10 | 1 | protocol version minor: `0x00` |
| 11 | 1 | sequence number (increment per frame; currently ignored by the bridge) |
| 12 | 2 | reserved — write `0x00 0x00` |
| 14 | 1 | colour mode: `0x00` = RGB, `0x01` = xy + brightness |
| 15 | 1 | reserved — write `0x00` |
| 16 | 36 | **v2 only:** entertainment configuration id, 36 ASCII characters (UUID with dashes) |

v1 entries start at offset 16; v2 entries start at offset 52.

#### v1 entries (9 bytes each, up to 10 per message)

| Offset (within entry) | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | device type: `0x00` = light, `0x01` = gradient-lightstrip segment |
| 1 | 2 | device id, u16 big-endian: type `0x00` — v1 light number (1…n); `0x0000` addresses **all** lights in the area; type `0x01` — segment index `0x0000`–`0x0006` |
| 3 | 2 | channel 1, u16: RGB mode = red; xy mode = x (65535 ↔ 1.0) |
| 5 | 2 | channel 2, u16: RGB mode = green; xy mode = y |
| 7 | 2 | channel 3, u16: RGB mode = blue; xy mode = brightness |

8-bit values are carried as **duplicated bytes** (e.g. 8-bit 255 → `FF FF`, 0 → `00 00`).
Colour byte order is R, G, B. All-black entries switch the light off.

#### v2 entries (7 bytes each, up to 20 per message)

| Offset (within entry) | Length | Meaning |
| --- | --- | --- |
| 0 | 1 | channel id — the `channel_id` from the area's `entertainment_configuration.channels[]` |
| 1 | 2 | channel 1, u16: red (RGB mode) / x (xy mode) |
| 3 | 2 | channel 2, u16: green (RGB mode) / y |
| 5 | 2 | channel 3, u16: blue (RGB mode) / brightness |

Same duplicated-byte RGB16 convention. A frame is sized `52 + 7·n` bytes (v2) or
`16 + 9·n` bytes (v1).

#### Session flow and pacing

1. `PUT … {"action":"start"}` (v2) or `PUT /api/<key>/groups/<gid>` with
   `{"stream": {"active": true}}` (v1, group must be of type `Entertainment`).
2. Complete the DTLS handshake to `ip:2100` (identity = app key, PSK = clientkey).
3. Send frames at **25–60 Hz**; the recommended steady rate is ~50 Hz (20 ms per frame).
   The bridge decimates to **25 Hz** over Zigbee regardless, so sending above 60 Hz adds
   nothing; sending unchanged frames repeatedly is *desirable* because UDP loss is
   compensated by the next duplicate.
4. Stop by sending `{"action":"stop"}` / `{"stream":{"active":false}}`; the stream also
   ends by itself after roughly 10 s without frames (community-observed; open-source
   emulators reproduce 10 s), and Lightsmith should treat an abrupt handshake/stream loss
   as "stop and restore".

**Flash-save behaviour:** none — streaming is purely volatile; when the stream stops,
lights return to their pre-stream state (the bridge snapshots and restores automatically).

Non-lighting features: none on this transport (state/battery/etc. come from CLIP).

### 6. What a Rust implementation needs (DTLS-PSK capable library)

(Lightsmith does not use OpenSSL; it has its own DTLS 1.2 PSK client, see "Lightsmith
implementation" below.)

- **DTLS 1.2 client with PSK** — the hard requirement. `rustls` does **not** support PSK
  key exchange (no upstream support as of late 2026), so it cannot be used for port 2100.
  The practical choice is OpenSSL through the `openssl` crate: `SslMethod::dtls()`,
  `SslContextBuilder::set_psk_client_callback` (return identity = application key, secret =
  clientkey hex-decoded), cipher list `PSK-AES128-GCM-SHA256`, security level lowered
  (`@SECLEVEL=0` — PSK suites sit below the default level), `set_verify(SslVerifyMode::NONE)`.
  Drive it over a connected `UdpSocket` in non-blocking mode (OpenSSL DTLS needs
  BIO/mem callbacks or the tokio-openssl adapter; set a sane DTLS MTU).
  A pragmatic fallback used by open-source projects is shelling out to
  `openssl s_client -dtls1_2 -psk <hex> -psk_identity <appkey> -cipher
  PSK-AES128-GCM-SHA256:@SECLEVEL=0 -connect ip:2100` and writing frames to its stdin —
  workable on Linux, but Windows does not ship an `openssl.exe`, so Lightsmith should link
  the `openssl` crate (optionally `vendored`) instead.
- **HTTPS client with certificate checking disabled or pinned** — `reqwest` (rustls
  backend) with `danger_accept_invalid_certs(true)` for CLIP v2 and pairing over HTTPS;
  optionally pin the bridge certificate by `bridgeid`.
- **mDNS** — an `mdns-sd`-style crate to browse `_hue._tcp`; plus a plain HTTPS `GET` to
  `discovery.meethue.com` as fallback.
- **Rate limiting** — a token bucket (~10/s) shared by all CLIP writes.
- **Frame builder** — trivial: the HueStream layouts above are fixed templates; channel
  ids come from the fetched `entertainment_configuration`.

## Vendor software

Per the task instructions, **no vendor installers were downloaded or inspected for this
file** (section B of the brief was skipped; open-source and public documentation only).
The relevant vendor software would be the Philips Hue apps and Hue Sync (mobile/desktop);
their device databases and DLLs were not examined and no vendor SDK DLL exists for
third-party lighting control (the bridge API is the SDK).

## Confidence

| Claim | Confidence | Why |
| --- | --- | --- |
| Discovery endpoints and mDNS TXT shape | High | multiple independent public captures; cloud endpoint fetched live |
| Pairing body, error 101, username/clientkey semantics | High | consistent across official docs (as mirrored), blog and open-source clients |
| DTLS 1.2 PSK, cipher suite, identity = username, PSK = clientkey | High | shown by both a client (node-dtls-client example) and a bridge emulator (`openssl s_server -psk … -psk_identity …`) and the artnet-bridge README |
| HueStream v2: 16-byte header + 36-byte UUID + 7-byte channels, RGB16 big-endian | High | byte-exact agreement of four independent implementations |
| HueStream v1: 16-byte header + 9-byte entries (type, u16 id, RGB16) | High | diyHue parser + vchlum's byte dump incl. gradient segments; independent of v2 sources |
| v1 max 10 entries / v2 max 20 channels per message | Medium | community-documented limits; not re-verified against official docs |
| 25–60 Hz streaming, 25 Hz Zigbee decimation, ~50 Hz recommended | High | official guidance as mirrored; several implementations use 20 ms pacing |
| ~10 s no-data auto-stop | Medium | community/diyHue value; exact bridge timeout not documented |
| CLIP v1 rate limits (10/s lights, 1/s groups) | High | official guidance quoted by multiple projects; observable in the field |
| CLIP v2 resource model and start/stop actions | High | official API reference (login-gated) matches open-source clients |
| Bridge Pro is HTTPS-only | Medium | single third-party doc (LumaSync); consistent with Signify's security hardening |
| Self-signed bridge certificate | High | every implementation skips verification or pins the cert |

## Implementation recommendation

- **Real code (generic, brand-wide):** a small Hue module with three parts — discovery
  (mDNS + cloud + verify), pairing (poll `POST /api` until the user presses the link
  button), and a CLIP client (v1 URLs + v2 HTTPS/SSE). Everything is JSON over HTTP(S);
  no packet-level work.
- **Data-driven streaming:** the HueStream frame builder is a pure template
  (constant header + variable-size channel array), ideal for Lightsmith's engine: one
  `entertainment_configuration` fetched per area maps Lightsmith zones → channel ids;
  the driver then writes 7-byte channel records at 50 Hz. v1 framing is only worth
  supporting if the 2015 round bridge matters (it has no entertainment API at all — so in
  practice: **implement v2 only**).
- **Needs a dependency decision, not protocol work:** the DTLS-PSK client (`openssl`
  crate) is the only genuinely new infrastructure; everything else is HTTP.
- **Do not build:** CLIP v1 streaming (rate limit makes it useless for effects), Zigbee
  direct control, Hue Sync Box integration (separate API, out of scope here).

## Lightsmith implementation

Driver `hue` (experimental) in `crates/lightsmith-drivers/src/net/hue/`. It has not been
run against a real bridge; every test uses in-process fakes on 127.0.0.1.

### Enabling and gating

- Active only with `[hue] enabled = true`. Bridges are contacted only when `[drivers]`
  allows the experimental `hue` driver. While it is switched off, each paired bridge
  appears as one placeholder device (`unsupported`, reason `experimental_disabled`, with
  the enable hint); nothing is sent to the bridge.
- Unpaired bridges produce no device.

### Discovery (`discover`)

- Sources: mDNS `_hue._tcp` (only when `[hue] discovery = true`), the `[[hue.bridge]]`
  hosts, and the hosts stored with paired bridges. Each is verified with the
  unauthenticated `GET https://<ip>/api/config`; the bridge id is the lower-cased
  `bridgeid`.
- The cloud endpoint `discovery.meethue.com` is not used: it would send the user's public
  address to a third party.
- A paired bridge that answers at another address and no longer at its stored one gets its
  stored host updated. While the driver runs, an mDNS watch does the same (after checking
  the old address no longer answers as that bridge) and triggers a rescan.

### Pairing (`pair`)

- Sends `GET /api/config`, then one `POST https://<ip>/api` with
  `{"devicetype": "lightsmith#<client name>", "generateclientkey": true}`. The client name
  keeps ASCII letters, digits, space, `-`, `_`, `.`, at most 19 characters (`pc` when
  empty).
- Bridge error 101 → `permission_denied`, reason `link_button_not_pressed`, hint: press the
  link button, then run the pairing command again within 30 seconds. A host that does not
  answer as a bridge → `not_found`, reason `no_bridge`.
- The host must be, or resolve to, an RFC 1918 private, 169.254/16 link-local,
  fc00::/7 unique-local or fe80::/10 link-local address. Anything else (public addresses,
  loopback, a port, a URL) is refused with `invalid_params` before any packet is sent.
  Requests go to the resolved address, not to the name.

### Key store

- One TOML file per bridge: `<data_root>\hue\<bridge_id>.toml` with `bridge_id`, `host`,
  `name`, `model`, `application_key`, `client_key`. Written to a temporary file, then
  renamed. The folder is created on first write.
- Windows: a folder created under `%ProgramData%` (service scope) gets a protected DACL
  `D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)` (SYSTEM, Administrators, owner), so
  the Users read access of the service data root does not reach the keys. Elsewhere
  (`%LOCALAPPDATA%`, `LIGHTSMITH_HOME`) the folder inherits its parent's ACL. Other
  systems: folder 0700, files 0600.
- Keys never appear in logs, errors, `Debug` output, device records or hints; a key file
  that does not parse is skipped without quoting it. Key strings and derived DTLS keys are
  zeroized when dropped.

### CLIP v2 client

- HTTPS to port 443 with certificate verification turned off for this client only: the
  bridge certificate is self-signed or issued by Signify's private CA for the bridge id,
  and the bridge is reached by IP address, so normal verification cannot succeed. Limits:
  local addresses only, proxies from the environment ignored, redirects not followed, 3 s
  timeout, the application key sent only to the address stored with it (header
  `hue-application-key`; never in a URL).
- Rate limit: one token bucket per bridge (10 requests/s, burst 10) shared by every
  request to that bridge; a request waits up to 2 s for a token, then fails with
  `rate_limited`.
- Each rescan sends three reads per paired bridge: `GET /clip/v2/resource/light`,
  `.../entertainment_configuration` and `.../entertainment`. If they fail, the bridge's
  last known devices are kept.

### Devices (bus `net`)

- Ids: `net:0000:0000:h<hash>` over `hue:<bridge_id>:<resource type>:<resource id>`
  (stable across address changes; resource type `entertainment_configuration` or
  `light`). The switched-off placeholder uses `hue:<bridge_id>`.
- **Entertainment configuration** → one device (kind `light`), zone `Channels`, one LED
  per channel in `channel_id` order. LED name: the name of the light behind the channel's
  first member (`entertainment` → `renderer_reference`, else the light of the owner
  device), numbered `(<channel id>)` when one light has several channels. LED position: top
  view, `x + 1` and `1 - y` of the channel position (z is not used).
  `min_frame_interval` 20 ms (50 Hz); `keepalive_interval` 100 ms (the engine repeats the
  last frame, which repairs lost datagrams and keeps the stream alive).
- Streaming: the first frame sends `PUT /clip/v2/resource/entertainment_configuration/<id>`
  `{"action": "start"}`, then the DTLS handshake to UDP 2100 (identity = application key,
  PSK = the 16 bytes of the client key), then HueStream v2 RGB frames (sequence number +1
  per frame; more than 20 channels are split into several messages). Before each frame the
  socket is checked, without blocking, for close_notify, a fatal alert or ICMP "port
  unreachable"; any of them fails the write and the engine reopens the device, which starts
  the stream again. Closing sends close_notify, then `{"action": "stop"}`. A failed
  handshake also sends `stop`.
- **Light in no entertainment configuration** (membership from `light_services` and from
  channel members) → one device with one LED, written with
  `PUT /clip/v2/resource/light/<id>`: black → `{"on": {"on": false}}`; otherwise
  `on: true`, `dimming.brightness` = brightest channel in percent (if the light dims),
  `color.xy` from sRGB with the D65 sRGB matrix (if it has colour). An unchanged colour is
  not sent again. `min_frame_interval` 1 s, no streaming.
- Errors: HTTP 401/403 and a rejected PSK → `permission_denied`, reason `access_denied`,
  hint to pair again with `lightsmith hue pair`.

### DTLS 1.2 PSK client

- Own implementation (`dtls.rs`) of DTLS 1.2 for `TLS_PSK_WITH_AES_128_GCM_SHA256` only,
  written from RFC 6347, 5246, 4279, 5487, 5288 and 7627. OpenSSL was not used because a
  vendored OpenSSL build needs Perl and NASM on Windows; `rustls` has no PSK.
- Supported: HelloVerifyRequest cookie exchange (or none), PSK key exchange (the
  ServerKeyExchange identity hint is accepted and ignored), SHA-256 PRF, extended master
  secret when the server echoes it (offered in ClientHello along with the renegotiation
  SCSV), Finished verification both ways, AES-128-GCM records with the 8-byte explicit
  nonce = epoch ‖ sequence number, handshake reassembly, retransmission timer (500 ms
  initial, doubling, 6 s limit) including resending the last flight when the server
  repeats its own, close_notify, sending application data.
- Rejected or dropped: other cipher suites, certificates, compression, renegotiation,
  resumption; incoming application data and records that fail authentication are dropped
  (no replay window, the client only sends).
- Primitives: RustCrypto `aes-gcm` 0.11, `hmac` 0.13, `sha2` 0.11; `getrandom` 0.4 for the
  client random; `zeroize`.
- Checked by tests: the published TLS 1.2 SHA-256 PRF test vector (also reproduced with
  `openssl kdf ... TLS1-PRF`); record protection round trip and tamper checks; full
  handshakes against an in-process DTLS-PSK test server (cookie on/off, extended master
  secret on/off, wrong PSK, wrong identity, lost client flight, lost server flight, silent
  server); a streamed HueStream frame received by that server through the driver. Checked
  by hand once: interoperability with OpenSSL 4.1.0
  `s_server -dtls1_2 -nocert -psk <hex> -psk_identity <id> -cipher
  PSK-AES128-GCM-SHA256:@SECLEVEL=0` on 127.0.0.1, with and without `-no_ems` (handshake,
  application data received, close_notify) — the `#[ignore]` test `openssl_interop`.
