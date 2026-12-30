# Orlum IPC Protocol (v1)

Wire contract between `orlumd` and all clients (CLI, MCP, native UIs).

## Transport & Security

- **Windows named pipe:** `\\.\pipe\orlum` (or `\\.\pipe\orlum-<instance>` when `ORLUM_INSTANCE` is set).
- Created with `FILE_FLAG_FIRST_PIPE_INSTANCE` and `PIPE_REJECT_REMOTE_CLIENTS`.
- **DACL:** Service mode grants `SYSTEM` and `Administrators` full access and `Interactive Users` (`S-1-5-4`) read/write (without `FILE_CREATE_PIPE_INSTANCE`). Foreground `run` mode is owner-only.
- **Client trust check:** Before sending any bytes, clients verify via `GetNamedPipeServerProcessId` that the server runs as `LocalSystem` (or matches the running `Orlum` service PID) or the same user; otherwise they fail locally with `permission_denied` / `untrusted_server`.
- **Hardware ownership (Windows):** the process that drives hardware holds the named mutex `Global\Orlum.HardwareOwner` (`-<instance>` appended for an instance).

On macOS the daemon is a per-user launchd agent and the transport is a Unix domain socket. Framing, handshake, methods, notifications and limits (64 connections) are the same as on the pipe.

- **Unix domain socket (macOS):** `~/Library/Application Support/Orlum/orlum.sock` (or `orlum-<instance>.sock` when `ORLUM_INSTANCE` is set). The folder is `0700`, the socket `0600`. The path does not follow `ORLUM_HOME`. A path longer than the 103 bytes `sun_path` allows fails with `usage`.
- **Binding:** a socket file with a live server makes the daemon fail with `permission_denied` / `pipe_name_taken`; a socket nobody listens on is stale and removed. The daemon removes its socket when it stops.
- **Peer check (server):** the daemon closes any connection whose peer user id is not its own.
- **Client trust check (macOS):** before sending any bytes, clients check that the server's user id is their own or `0` (root); otherwise they fail locally with `permission_denied` / `untrusted_server`.
- **Hardware ownership (macOS):** an exclusive lock on `orlum.lock` (or `orlum-<instance>.lock`) next to the socket. The file stays; the lock ends with the process.
- **Privilege (macOS):** the daemon runs as `orlumd run` for its one user, so every client counts as elevated: `devices.resize_zone`, `drivers.set` and `packs.*` never fail with `not_elevated`.

## Framing

Every message in either direction is one length-prefixed frame:

- **Header:** 4-byte unsigned little-endian integer `N`.
- **Payload:** `N` bytes of UTF-8 JSON encoding a single JSON object.
- **Bounds:** `1 <= N <= 1,048,576` (1 MiB, `MAX_FRAME`).

Receivers validate `N` before allocating:

- `N == 0` → server replies with `id: null`, JSON-RPC code `-32600`, `data.code: "invalid_params"`, `data.reason: "empty_frame"`, then closes the connection.
- `N > 1 MiB` → server replies with `id: null`, JSON-RPC code `-32600`, `data.code: "invalid_params"`, `data.reason: "frame_too_large"`, then closes the connection.
- Senders refuse locally to write payloads `> 1 MiB` with `invalid_params`.
- Clean EOF before a header closes the connection cleanly; EOF mid-frame discards the partial frame and closes.

## JSON-RPC 2.0 Envelope

- **Request:** `{"jsonrpc":"2.0","id":<number|string>,"method":"<name>","params":{...}}` (`params` optional, defaults to `{}`).
- **Response:** `{"jsonrpc":"2.0","id":<echoed>,"result":...}` or `{"jsonrpc":"2.0","id":<echoed>,"error":{code,message,data}}`.
- **Notification (server → client):** `{"jsonrpc":"2.0","method":"<name>","params":{...}}` (no `id`).
- Batch arrays are rejected with `-32600` (`invalid_params`). Client-sent notifications (no `id`) are ignored.
- Requests on one connection are processed in order; responses are returned in the same order. Notifications may be interleaved.

## Handshake & Versioning

The first request on every connection MUST be `daemon.hello` (within 5 s, else the server closes the connection):

```json
{"jsonrpc":"2.0","id":1,"method":"daemon.hello","params":{"protocol":1,"client":{"name":"orlum-cli","kind":"cli"}}}
```

- `client.name`: 1–64 characters, no control characters.
- `client.kind`: `"ui" | "cli" | "mcp" | "bridge" | "other"`. `bridge` is the SDK bridge host (see [SDK bridges](#sdk-bridges-bridgeconfig-bridgeattach-bridgepoll-bridgestatus)).
- `protocol`: highest version supported by the client. Server replies with `min(client, 1)` if `>= 1`, otherwise fails with `unsupported` (`reason: "protocol_version"`, `data.supported: {"min":1,"max":1}`).
- Any other method before `daemon.hello` fails with `-32600`, `invalid_params`, `reason: "handshake_required"`.
- A repeated `daemon.hello` fails with `invalid_params`.
- Result: `{"protocol":1,"daemon_version":"<semver>","capabilities":[...]}`.

### Capabilities

`devices`, `state.static`, `state.mode`, `state.off`, `state.effect`, `effects`, `profiles`, `events`, `diagnostics.conflicts`, `properties`, `scene_meta`, `ready_made_profiles`, `hue`, `bridges` (not in standalone mode).

Calling a contract method whose capability is not advertised fails with `-32006` (`unsupported`).

## Methods

| Method | Params | Result |
| --- | --- | --- |
| `daemon.hello` | `{protocol, client: {name, kind}}` | `{protocol, daemon_version, capabilities}` |
| `daemon.status` | `{}` | `StatusResult` (see below) |
| `devices.list` | `{selector?, wait_scan?}` | `{devices: [DeviceSummary]}` |
| `devices.get` | `{id}` | `{device: DeviceDetail}` |
| `devices.rescan` | `{}` | `{added, removed, opening}` |
| `state.get` | `{selector?}` | `{devices: [{id, source, brightness, status}], active_profile?}` |
| `state.set_color` | `{selector, color, brightness?, wait?}` | `MutationResult` |
| `state.set_mode` | `{selector, mode_name, params?: {speed?, brightness?, colors?, direction?}, brightness?, wait?}` | `MutationResult` |
| `state.set_effect` | `{selector, effect_id, params?: {<key>: <value>}, brightness?, wait?}` | `MutationResult` |
| `state.off` | `{selector, wait?}` | `MutationResult` |
| `effects.list` | `{}` | `{effects: [EffectInfo]}` |
| `profiles.list` | `{}` | `{profiles: [{name, modified, device_count?, valid?, error?, display_name?, icon?, order?, preview?}]}` |
| `profiles.load` | `{name, wait?}` | `MutationResult` |
| `profiles.save` | `{name, overwrite, selector?, display_name?, icon?, order?}` | `{name, overwritten}` |
| `profiles.delete` | `{name}` | `{}` |
| `profiles.set_meta` | `{name, display_name?, icon?, order?}` (`null` clears) | profile summary (a `profiles.list` entry) |
| `profiles.ready_made` | `{}` | `{profiles: [{name, display_name, description, icon, source, brightness}]}` |
| `profiles.add` | `{names, overwrite?}` | `{created: [name], skipped: [name]}` |
| `events.subscribe` | `{events?: [string]}` | `{subscribed: [string]}` |
| `properties.get` | `{selector?, ids?}` | `{devices: [{id, values, unavailable}]}` (see [Device properties](#device-properties-propertiesget-propertiesset)) |
| `properties.set` | `{selector, values}` | `MutationResult` |
| `diagnostics.conflicts` | `{}` | `{conflicts: [{kind, name, detail}], checked_at?, software?, dynamic_lighting?, hint?}` |
| `hue.discover` | `{timeout_ms?}` | `{bridges: [HueBridge]}` |
| `hue.pair` | `{host?, bridge_id?}` | `{bridge: HueBridge, warnings?: [Warning]}` |
| `hue.list` | `{}` | `{bridges: [HueBridge]}` |
| `hue.forget` | `{bridge_id}` | `{bridge_id, removed}` |
| `bridge.config` | `{protocol}` | `{protocol, bridges: [{name, driver, enabled, library?}], poll_wait_ms, stale_after_ms}` |
| `bridge.attach` | `{protocol, host: {version}, bridges: [BridgeOffer]}` | `{devices: [{bridge, key, id, state, reason?}]}` |
| `bridge.poll` | `{wait_ms, results?: [{bridge, key, seq, ok, message?}]}` | `{commands: [{bridge, key, seq, kind, colors?}]}` |
| `bridge.status` | `{}` | `{host: {attached, pid?, user?, version?, since?}, bridges: [BridgeStatusEntry]}` |

### Key Result Shapes

- **`DeviceSummary`:** `{id, kind, vendor, name, location, serial, status, hint, zones: [{name, shape, led_count, resizable: {min, max}|null}], modes: [string], caps, min_frame_interval_ms, keepalive_interval_ms}`.
- **`DeviceDetail`:** flattens `DeviceSummary` and adds `mode_params: [ModeInfo]` and `zone_leds: [{zone, leds: [{name, local_pos: {x, y}}]}]`.
- **`Source`:** internally tagged by `kind`: `{"kind":"off"}`, `{"kind":"static","colors":["#rrggbb",...]}`, `{"kind":"hardware_mode","mode_name":"...","params":{...}}`, `{"kind":"effect","effect_id":"...","params":{...}}`, `{"kind":"external"}`, or `null` when unmanaged.
- **`MutationResult`:** `{devices: [{id, outcome, code?, message?}]}` where `outcome` is `applied | deferred | skipped | absent | failed`. Exit code is `0` if any device is `applied` or `deferred`, otherwise the first failure's code.

### `daemon.status` Fields

```json
{
  "daemon_version": "0.1.0",
  "protocol": 1,
  "pid": 1234,
  "mode": "service",
  "started_at": "2026-01-01T00:00:00Z",
  "uptime_s": 42,
  "instance": null,
  "data_dir": "C:\\ProgramData\\Orlum",
  "log_dir": "C:\\ProgramData\\Orlum\\logs",
  "scan": "complete",
  "devices": {"total": 5, "by_status": {"ok": 4, "error": 1}},
  "clients": [{"name": "orlum-cli", "kind": "cli", "connected_at": "2026-01-01T00:00:40Z"}],
  "last_changes": [{"device_id": "virtual:0000:0000:strip", "client": "mcp:claude-code", "method": "state.set_color", "at": "2026-01-01T00:00:41Z"}],
  "warnings": [{"code": "config_unknown_key", "message": "...", "hint": "..."}]
}
```

`mode` is `service | run | standalone` (on macOS always `run` or `standalone`: the launchd agent runs `orlumd run`); `scan` is `running | complete`; all timestamps are RFC 3339 UTC strings.

## Zone resize (`devices.resize_zone`)

Advertised as the `zone_resize` capability in `daemon.hello`.

| Params | Result |
| --- | --- |
| `{id, zone, led_count}` or `{id, zone, default: true}` | `{id, zone, led_count, previous, source, warnings?}` |

- `id` is an exact device id (never a selector). `zone` matches a zone name
  case-insensitively; the result carries the canonical name. Exactly one of `led_count` and
  `default: true` must be given, otherwise `invalid_params`.
- `source` is `config` (the count comes from `config.toml`) or `default` (the driver default).
  `warnings` is present only when non-empty, e.g. `device_offline` when the device has no open
  handle: the count is saved and applied at its next open.
- Errors: unknown device or zone `not_found`; a zone without a resizable range `unsupported`;
  `led_count` outside the range `invalid_params` with reason `out_of_range` (the hint states the
  range); `config.toml` unreadable, unparseable or not replaceable `internal` (the hint names
  the path; nothing is applied).
- **Privilege:** the first method that needs elevation. In service scope the daemon checks the
  pipe client's token (impersonate, open the thread token, revert) and accepts the call only
  from an elevated member of Administrators; anyone else gets `permission_denied` with reason
  `not_elevated` and nothing changes. In `orlumd run` (owner-only pipe) and standalone mode
  the current user may call it. The methods that change drivers follow the same rule (below).
- **Persistence:** written to `config.toml` in the data directory as
  `[zones."<device-id>"]` `"<zone>" = <count>` (`default: true` removes the key, and the table
  when it is empty). The rest of the file, comments included, is preserved, and the file is
  replaced atomically. Besides this, the daemon writes only `[drivers]` (below).
- **Apply:** the resize goes through the device's ordered command queue, so it never
  interleaves with a frame. A `static` per-LED colour list is refitted (the zone's part is
  truncated, or padded by repeating its last colour), a running effect is restarted over the
  new LED positions, and `device.changed` (plus `state.changed` when colours were refitted) is
  emitted. A saved state or profile applied to a device of another length is refitted the same
  way.
- **Count precedence at device open:** `[zones."<device-id>"]`, the legacy driver section
  (`[hid.msi_mysticlight]`), the driver default, then the count the controller reports, clamped
  to the zone's range (a clamped value adds a `config_invalid` warning to `daemon.status`).

## Drivers and protocol packs (`drivers.*`, `packs.*`)

Advertised as the `drivers` and `packs` capabilities in `daemon.hello`. `packs` is absent when the
HID bus is off and in standalone mode.

| Method | Params | Result |
| --- | --- | --- |
| `drivers.list` | `{}` | `{drivers: [driver]}`: every driver of the buses that are on |
| `drivers.set` | `{name, enabled}` | `{driver, previous, warnings?}` |
| `packs.list` | `{}` | `{packs: [pack]}`: user packs, the one on trial first |
| `packs.try` | `{content}` | `{pack, warnings?}` |
| `packs.keep` | `{id}` | `{pack, warnings?}` |
| `packs.remove` | `{id}` | `{id, state}` with the state before |

- `driver`: `{name, bus, stability: verified | experimental, enabled, needs_restart?, devices}`.
  `devices` are the connected devices it drives, or would drive if it were on, as
  `{id, name, status, hint?}`.
- `pack`: `{id, name, vendor, state: trial | kept, enabled, notes, hash, file?, seconds_left?,
  usb_ids, devices}`. `hash` is the SHA-256 of its text. `notes` is what its author says about the
  source of the bytes; Orlum does not verify it.
- `packs.try` takes the pack's **text**, at most 256 KiB, never a path: the service must not read
  a file that a normal user controls.
- **Privilege:** `drivers.set`, `packs.try`, `packs.keep` and `packs.remove` follow
  `devices.resize_zone`: in service scope only an elevated member of Administrators, otherwise
  `permission_denied` with reason `not_elevated`.
- **Persistence:** `drivers.set` edits `enable` and `disable` under `[drivers]` in `config.toml`.
  `packs.keep` writes `<data_root>\protocols\<id>.toml`, sets `user_packs = true` and adds the id
  to `enable`; `packs.remove` undoes the file and the entry. A trial is never written.
- **Apply:** the change and a rescan run together. A device whose claim changed is closed and
  opened (`device.removed`, then `device.added`); every other device keeps its handle.
- **End of a trial:** ten minutes after `packs.try`, `packs.remove`, another `packs.try`, or the end
  of the daemon.
- **Errors of `packs.try`**, all before anything is sent: `invalid_params` (the file, its test
  vectors, or a bootloader's USB id), `not_found` (no connected device matches), `already_exists`
  (the id is taken, or the device has a verified driver or one named in `enable`), `unsupported`
  (no HID bus, or standalone mode).
- Warning codes: `restart_required` (the driver takes full effect after a restart),
  `driver_switched_off` (a built-in driver knows the device but is off), `driver_replaced` (the pack
  took the device from an untested driver), `undeclared_report` (the matched interface does not
  declare a report of the pack with that id and length; it is sent all the same).
- **Defaults:** experimental drivers are on (`[drivers] experimental = true`); verified drivers and
  those in `enable` come first for a device that several know. `devices.list` and `devices.get`
  carry `experimental: true` for a device whose driver is untested, `driver` with the name that
  `drivers.set` takes (for a graphics card the driver of its lights), and `switched_off: true` while
  that driver is off. The two booleans are absent when false.
- Switching off a pack on trial with `drivers.set` ends the trial; nothing is saved.

## Profile metadata (`profiles.set_meta`)

Advertised as the `scene_meta` capability in `daemon.hello`: the app once called a profile a
"scene", and the capability and the icon id `scene` keep that name.

- **Profile file:** an optional `[meta]` table with `display_name` (1-48 characters after
  trimming, no control characters), `icon` (one of `scene`, `power`, `work`, `moon`, `sun`,
  `game`, `film`, `music`, `focus`, `party`, `sleep`, `heart`,
  `fire`, `water`, `star`, `leaf`, `cloud`) and `order` (32-bit integer).
  All three are optional. An invalid value is dropped with a daemon warning; the profile stays
  valid. Daemons older than this change ignore the table (the profile loader only reads
  `schema`, `description` and `devices`).

  ```toml
  schema = 1

  [meta]
  display_name = "Evening"
  icon = "moon"
  order = 30

  [devices."virtual:0000:0001:strip0"]
  ...
  ```

- **`profiles.list`** entries gain optional `display_name`, `icon`, `order` and, for valid
  profiles, `preview: {colors: ["#rrggbb", ...], lights_on, look?}`. Entries are sorted by `order`,
  then `name`, with entries lacking `order` last. The preview holds 1-16 colours: every saved
  device in device-id order (`static`: its zone colours; `effect`: the effect rendered by the
  daemon's own effect code at t = 0 across 16 positions; `hardware_mode`: the mode's colour
  params, else grey), with the desired-state brightness applied (not to hardware modes, which
  it does not scale), then sampled evenly down to 16. When nothing is lit it is
  `{colors: ["#000000"], lights_on: false}`. Invalid profiles have no preview. `look: {source,
  brightness}` is present when every lit device is saved with the same source (`brightness` is the
  first one's), so a UI can draw the effect moving. Previews never touch a device and are cached per file
  modification time.
- **`profiles.save`** accepts optional `display_name`, `icon` and `order`. When it overwrites a
  profile, a metadata field that is not given keeps its stored value.
- **`profiles.set_meta`** `{name, display_name?, icon?, order?}` returns the updated profile
  summary (a `profiles.list` entry). A field that is present is set, `null` clears it, and an
  absent field is left alone. The saved sources and `active_profile` do not change.
  `profile.changed` is emitted with action `updated`. Errors: unknown profile `not_found` (the
  hint lists the existing names); a bad value `invalid_params` (an unknown icon's hint lists
  the ids) and nothing is written; a profile file that no longer validates fails with its load
  error.
- **Current profile** (for UIs): the `active_profile` from `state.get`. When it is null the
  lighting was changed since the last load and UIs show "Custom". Switching is one
  `profiles.load`; `absent` devices are normal, only `failed` is an error.

### Ready-made profiles (`profiles.ready_made`, `profiles.add`)

Advertised as the `ready_made_profiles` capability. The daemon carries a fixed list of looks.

- **`profiles.ready_made`** returns the list in the order UIs show it. Each entry has one `source`
  and `brightness` for every light. Entries stay in the list after they were added.
- **`profiles.add`** `{names, overwrite?}` writes the named ones as profiles for every light
  connected now, with their display name and icon, after the existing profiles in order. It never
  writes to a device and does not change `active_profile`. All names are checked first: an unknown
  one fails with `not_found` and nothing is written; so does the call with no light connected. A
  profile that exists is left alone and reported in `skipped`, unless `overwrite` is true.
  `profile.changed` is emitted for each profile written.

## Device properties (`properties.get`, `properties.set`)

Settings and readings that are not lighting (battery, connection, DPI, button mapping, audio,
microphone, temperatures, loads, fan speeds) are **device properties**. Daemons that support them
advertise the hello capability `properties`.

**Descriptors.** `DeviceSummary` (in `devices.list`, `devices.get`, `device.added`,
`device.changed`) gains `properties: [PropertySpec]` (empty for lighting-only devices) and
`firmware_version?`. A `PropertySpec` is:

```json
{"id": "pointer.dpi", "group": "pointer", "label": "Pointer speed", "access": "read_write",
 "type": "number", "min": 400, "max": 6400, "step": 400, "unit": "dpi",
 "volatile": false, "persistence": "device"}
```

| Field | Values |
| --- | --- |
| `group` | `battery`, `connection`, `pointer`, `buttons`, `audio`, `microphone`, `sensors`, `fans`, `power` |
| `access` | `read`, `read_write` |
| `type` | `bool`, `number` (`min`, `max`, `step?`, `unit?`), `enum` (`options: [{value, label}]`) |
| `unit` | `percent`, `celsius`, `rpm`, `hz`, `dpi`, `db`, `minutes` |
| `volatile` | `true` for readings that change on their own (sensors, battery) |
| `persistence` | `device` (the device stores it), `daemon` (Orlum stores it in `state.toml` and writes it back after every open and resume), `none` |
| `hint` | optional help text |

Values are the same untagged JSON as effect parameters: a boolean, a number, or an option
`value` string. A string sent where a bool or number belongs is converted; a number sent for an
`enum` property is matched against the option values (`1000` → `"1000"`).

| Method | Params | Result |
| --- | --- | --- |
| `properties.get` | `{selector?, ids?}` (default `all`, every property) | `{devices: [{id, values: {<id>: value}, unavailable: [id], last?: {<id>: {value, at}}}]}` |
| `properties.set` | `{selector, values: {<id>: value}}` | `MutationResult` |

- `properties.get` never changes a device. Values come from a short-lived cache or one read on
  the device worker; ids that cannot be read right now are listed in `unavailable`. For those
  read earlier since the daemon started, `last` gives that value and when it was read (RFC 3339),
  so a client can show "67%, 5 min ago". A property with nothing to report (an idle wireless
  mouse, a headset that is switched off) is not a device error. An id that no
  matched device has fails with `not_found`, `reason: "unknown_property"`.
- `properties.set` validates every value against its descriptor before anything is written and
  is all-or-nothing per device. Rejections are `invalid_params` with `reason` `read_only` or
  `out_of_range` and a hint stating what the property accepts; when every targeted device rejects
  the values, the whole call fails with that error. Under a broad selector, devices that lack one
  of the ids are `skipped` (`not_found`); an exact device id without the property fails the call.
  A mouse must keep at least one button mapped to `click`.
- A device that is not available: if every value has persistence `daemon`, the values are stored
  and the outcome is `deferred`; otherwise the device's outcome is `failed` (`device_io`).
- Changes are attributed in `daemon.status` `last_changes` with method `properties.set`.

**`property.changed` `{id, values: {<id>: value}}`.** Sent for written values and for
non-volatile values that change. Volatile readings are **opt-in**: they are polled only while a
subscriber named `property.changed` explicitly in `events.subscribe`, at most once per second per
device, and they are dropped first when a subscriber's queue fills. Subscribing with no `events`
list receives only non-volatile property changes.

**Zoneless devices.** Devices with properties but no lights (for example `kind:system`) are not
lighting targets: broad selectors in `state.*` and profiles leave them out silently, and an exact
id fails with `unsupported`.

**`os` bus (read-only sensors).** On Windows the daemon also publishes
`os:0000:0000:host` (kind `system`: `load.cpu`, `load.memory`) and one
`os:10de:<pid4>:gpu<n>` per NVIDIA GPU (kind `gpu`, read through the driver's own `nvml.dll`:
`temp.gpu`, `load.gpu`, `load.gpu_memory`, `fan.<n>.duty`, `fan.<n>.rpm`, only those that read
at open). Their sensors are read-only; lighting requests never reach them, except that with
the experimental `nvapi_illum` driver allowed in `[drivers]` a GPU that reports NVAPI
illumination zones gets one single-LED zone per zone and `model` set to its board partner and
PCI subsystem id (see `docs/protocols/gpu-lighting.md`). Configure them in `config.toml`:

```toml
[sensors]
enabled = true      # default true; a ORLUM_INSTANCE test run needs it set explicitly
nvml = true         # look for NVIDIA GPUs
nvapi = true        # GPU lighting and board partner through nvapi64.dll (needs nvapi_illum)
interval_ms = 2000  # poll interval while someone watches; minimum 1000
```

**Id stability.** `os:0000:0000:host` never changes. GPU ids use the NVML index, which follows
the PCI order and can change when GPUs are added or removed.

## Hue bridges (`hue.discover`, `hue.pair`, `hue.list`, `hue.forget`)

Philips Hue lights are reached through their bridge, which admits only paired applications.
Advertised as the `hue` capability in `daemon.hello`. The four methods work in service, `run`
and standalone mode and need no elevation: the daemon writes the key store (`<data_root>\hue\`),
not the caller. Results never contain a key; the application and client keys of a paired
bridge stay in that store.

**`HueBridge`:** `{bridge_id, host, name?, model?, paired}`. `bridge_id` is 16 lowercase hex
digits and stays the same when the bridge's address changes; `host` is the address it was last
reached at; `paired` is whether the daemon holds a key for it.

| Method | Params | Result |
| --- | --- | --- |
| `hue.discover` | `{timeout_ms?}` | `{bridges: [HueBridge]}` |
| `hue.pair` | `{host?, bridge_id?}` | `{bridge: HueBridge, warnings?}` |
| `hue.list` | `{}` | `{bridges: [HueBridge]}` |
| `hue.forget` | `{bridge_id}` | `{bridge_id, removed}` |

- **`hue.discover`** looks for bridges on the local network for `timeout_ms` milliseconds
  (default `3000`, clamped to `500..=10000`): through mDNS, at the `[[hue.bridge]]` hosts of
  `config.toml` and among the bridges already in the key store. It sends nothing but discovery
  queries and an unauthenticated config read. The call blocks for up to that long: a client
  whose own request timeout is shorter gets a local timeout instead of the result.
- **`hue.pair`** is one attempt. A success returns the paired bridge (`paired: true`) and is
  followed by the same rescan as `devices.rescan`, so the bridge's lights open without a
  restart. Which bridge:
  - `host`: the bridge at that address. With `bridge_id` as well, the bridge that answers there
    is expected to have that id; another one is paired anyway and the result carries a
    `bridge_id_mismatch` warning.
  - `bridge_id` alone: the bridge with that id, wherever discovery finds it now.
  - neither: the only bridge `hue.discover` finds that is not paired yet. None gives
    `not_found` with reason `no_bridge` (also when every bridge found is paired already);
    several give `invalid_params` with reason `ambiguous_bridge` and a hint listing their
    hosts.
- Ids are matched case-insensitively, ignoring surrounding blanks. A blank `host` or
  `bridge_id` is `invalid_params`. A bridge that is already paired is never chosen by the last
  rule; name it to pair it again.
- **The link button.** Until its round link button has been pressed, the bridge refuses
  pairing with `permission_denied`, reason `link_button_not_pressed`. The daemon passes the
  code, reason and hint through unchanged and never retries by itself; the client retries
  about once per second.
- **`hue.list`** returns the paired bridges from the key store.
- **`hue.forget`** removes the stored key of `bridge_id` and returns `{bridge_id, removed}`,
  with the id as the daemon stores it (lowercase). An unknown id is `not_found` with reason
  `no_bridge` and nothing changes. A removed key is followed by a rescan, so the bridge's
  lights leave the device list without a restart.
- **`warnings`** is present only when it is not empty. `hue_disabled`: the bridge is paired but
  its lights are not driven, because `[hue] enabled` is `false` or the `hue` driver is not
  allowed in `[drivers]`; the hint names the lines to add and whether to restart Orlum.
- **`config.toml`:** `[hue]` has `enabled` (default `false`: scan for and drive bridges) and
  `discovery` (default `true`: find bridges with mDNS); `[[hue.bridge]]` entries have `host`.
  A wrong type gives a `config_invalid` warning and the default, an unknown key
  `config_unknown_key`. Pairing works while `enabled` is `false`.

  ```toml
  [hue]
  enabled = true
  discovery = true

  [[hue.bridge]]
  host = "192.168.1.2"
  ```

## SDK bridges (`bridge.config`, `bridge.attach`, `bridge.poll`, `bridge.status`)

The bridge host is a user-session process that loads vendor SDKs and connects to the daemon
like any client, with `client.kind = "bridge"`. The daemon never connects to it. All four
methods need the `bridges` capability.

- **`bridge.config`**: what the host should run. `protocol` must be `1` (else `unsupported`,
  reason `bridge_protocol`). `enabled` is true when the bridge's `sdk_<name>` driver is allowed
  by `[drivers]`. `library` is `[bridges.<name>] library` (only `icue` and `mysticlight`).
- **`bridge.attach`**: the host's offer. Calling it again replaces the previous offer. A
  `BridgeOffer` is `{name, state, message?, hint?, devices: [BridgeDevice]}`; a `BridgeDevice`
  is `{key, name, vendor, kind, model?, usb?: {vid, pid}, serial?, min_frame_interval_ms?,
  zones}` and a zone is `{name, leds}` or `{name, rows, cols}` (row-major). The result says,
  per device, its Orlum id (`sdk:0000:0000:<bridge>-<hash>`) and whether it was
  `published`, `suppressed` (a native driver owns the hardware) or `skipped` (config).
- **`bridge.poll`**: a long poll, at most 2000 ms (`wait_ms` is clamped). It returns commands
  for the host: `kind` is `frame` (with `colors`, lowercase hex, 6 characters per LED in zone
  order) or `release` (give the device back to the vendor app). Only the newest frame per
  device is kept. The host reports the outcome of earlier commands in `results`. A host that
  stops polling for 10 s is detached.
- **`bridge.status`**: for any client. `host.pid` and `host.user` are returned only to the host
  itself and to privileged callers.

Bridge states: `disabled`, `no_host`, `ok`, `app_missing`, `app_not_running`, `sdk_disabled`,
`error`. Only a bridge in state `ok` can add devices.

Who may attach: one host at a time, identified by its pipe connection. The daemon reads the
caller's process, session and account from the pipe, never from the request. The service
accepts a host only from the active console session.

| Reason | Code | Meaning |
| --- | --- | --- |
| `bridge_protocol` | `unsupported` | The host and the daemon do not share a bridge protocol version |
| `bridge_client_kind` | `invalid_params` | `bridge.attach` from a client that is not of kind `bridge` |
| `bridge_not_console_session` | `permission_denied` | The caller is not in the active console session (service mode) |
| `bridge_host_attached` | `already_exists` | Another connection is the host |
| `bridge_not_attached` | `invalid_params` | `bridge.poll` from a connection that is not the host |

Limits per attach: 64 devices per bridge, device keys of 1 to 64 characters from
`[A-Za-z0-9._-]`, 64 zones and 4096 LEDs per device, 32768 LEDs in total, and at most one
attach per second and ten per minute (`rate_limited`). A poll answer stays below the 1 MiB
frame limit; what does not fit comes with the next poll.

## Notifications

Connections receive notifications only after `events.subscribe`. Omitting `events` subscribes to all; unknown names are ignored; repeated calls replace the subscription set. Each subscriber has a bounded queue (capacity 256) that coalesces `state.changed` and `device.changed` per device at >=75% full and disconnects on overflow.

| Notification | Params |
| --- | --- |
| `device.added` | `{device: DeviceSummary}` |
| `device.changed` | `{device: DeviceSummary}` |
| `device.removed` | `{id}` |
| `device.error` | `{id, code, message}` |
| `state.changed` | `{id, source, brightness}` |
| `profile.changed` | `{name, action: "loaded" \| "saved" \| "deleted" \| "updated"}` |
| `property.changed` | `{id, values}` (volatile readings only for explicit subscribers; see [Device properties](#device-properties-propertiesget-propertiesset)) |

## Error Codes

Clients MUST branch on `error.data.code` only. `daemon_unavailable` and `untrusted_server` are client-local and never appear on the wire.

| `error.data.code` | JSON-RPC `code` | CLI Exit | Notes |
| --- | --- | --- | --- |
| `invalid_params` | `-32602` (`-32700` parse, `-32600` invalid request) | `2` | `reason`: `parse_error`, `invalid_request`, `handshake_required`, `frame_too_large`, `empty_frame`, `ambiguous_bridge` |
| `not_found` | `-32001` | `3` | `reason`: `no_bridge` (`hue.pair`, `hue.forget`) |
| `permission_denied` | `-32003` | `5` | `reason`: `link_button_not_pressed` (`hue.pair`), `not_elevated` |
| `device_io` | `-32004` | `6` | |
| `ownership_conflict` | `-32005` | `7` | |
| `unsupported` | `-32006` (`-32601` unknown method) | `8` | `reason`: `method_not_found`, `protocol_version` (with `data.supported`) |
| `already_exists` | `-32009` | `9` | |
| `rate_limited` | `-32010` | `10` | Optional `data.retry_after_ms` |
| `internal` | `-32603` | `1` | |

## Forward Compatibility

- Servers ignore unknown fields in request `params`.
- Clients ignore unknown fields in results and notifications, and skip notifications with unknown method names.
- Clients treat unknown enum strings (e.g. a new `kind`, `status`, or warning `code`) as opaque values without failing.
- New fields may only be added as optional; removing or retyping a field requires incrementing `PROTOCOL_VERSION`.
