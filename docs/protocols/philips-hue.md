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

Three discovery paths; Lightsmith should run mDNS first and the cloud endpoint as a
fallback, then verify each candidate by reading `GET /api/config` (v1, plain HTTP) or
`GET /clip/v2/resource/bridge` (v2, HTTPS).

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
