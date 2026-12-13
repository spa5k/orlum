# Design

Background: docs/PLAN.md §2 (why a daemon), §18g (experimental drivers), §18h (this round).
Contracts: `openspec/config.yaml`, "SDK bridge contracts".

## D1. Where the SDKs run: a user-session bridge host

**Decision.** Vendor SDKs are loaded only by `lightsmith bridge run`, a process in the signed-in
user's session, at the user's integrity level. It is a client of the daemon on the existing pipe.
The daemon (session 0, LocalSystem) holds no vendor code and makes no call into a user process.

The same path is used when the daemon is `lightsmithd run` in the user's session, so there is one
code path to test. `lightsmith --standalone` has no pipe and does not support bridges.

**Why the host connects to the daemon and not the other way round.** A LocalSystem process that
opens a pipe created by a user process can be impersonated by that process unless every open is
done with an identification-level impersonation flag, and one mistake is a local privilege
escalation. The existing direction (user connects to the service pipe, service checks nothing but
the DACL) is already reviewed and adds no new trust: any interactive user may already set every
light.

**Alternatives considered.**
- *Load the SDKs in the service.* Does not work: iCUE, Chroma, G HUB, GG and Aura are reachable
  only from the user's session, and vendor DLLs would run as LocalSystem.
- *Host the bridges in the WinUI app.* The app is not always running, a vendor DLL crash would
  take the UI down, and CLI-only users would have no bridges. The UI may start the host later.
- *`CreateProcessAsUser` from the service into the console session.* Works, but the service would
  start vendor-facing code with a token it duplicated; a per-user Run entry does the same job
  without the service handling user tokens.
- *Push frames as notifications on the host's connection.* Needs a second outbound queue in the
  pipe server and couples frame delivery to the event queue's overflow rule. Long-polling uses
  the request path that exists.

**Crash and hang isolation.**
- `lightsmith bridge run` is a supervisor. It starts `lightsmith bridge run --worker` as a child
  and restarts it with backoff (1 s doubling to 60 s, reset after 5 minutes up) when it exits
  abnormally. A vendor DLL that crashes kills only the worker.
- In the worker every bridge has its own thread. SDK calls are made only on that thread. The
  main thread watches a per-bridge "busy since" stamp; a call that runs longer than 10 s marks
  the bridge `error` ("the vendor SDK stopped answering") and the worker exits with a restart
  code once, so the supervisor starts a clean process. A bridge that hangs twice in a row is left
  out until the host is restarted by the user.
- The daemon only queues frames. Nothing in the daemon waits on the host: `bridge.poll` waits on
  a condition variable for at most the `wait_ms` the host asked for (capped at 2000).

## D2. IPC

All four methods need the `bridges` capability. A daemon without it answers `unsupported`.

```
bridge.config {}                       -> {bridges: [{name, driver, enabled, prefer, skip: [glob]}],
                                           poll_wait_ms, stale_after_ms}
bridge.attach {host: {pid, version}, generation?,
               bridges: [{name, state, message?, hint?, devices: [BridgeDevice]}]}
                                       -> {token, generation,
                                           devices: [{bridge, key, id, state, reason?}]}
bridge.poll   {token, wait_ms, results?: [{bridge, key, seq, ok, message?}]}
                                       -> {commands: [BridgeCommand], reattach: bool}
bridge.status {}                       -> {host: {attached, pid?, version?, since?},
                                           bridges: [{name, driver, enabled, prefer, state,
                                                      message?, hint?, devices: [...]}]}
```

- `BridgeDevice`: `{key, name, vendor, kind, model?, usb?: {vid, pid}, serial?, zones: [{name,
  leds} | {name, rows, cols}]}`. `key` is the host's stable name for the device inside one bridge
  (the SDK's device id, hashed if it is long). At most 64 devices per bridge and 4096 LEDs per
  device; more is `invalid_params`.
- Bridge `state`: `ok`, `app_missing` (the vendor app or its SDK library is not installed),
  `app_not_running`, `sdk_disabled` (the app is running but refuses third-party control),
  `error`. The daemon adds `disabled` (driver gated off) and `no_host`.
- `BridgeCommand`: `{bridge, key, seq, kind: "frame", colors: "<hex, 6 digits per LED>"}` or
  `{bridge, key, seq, kind: "release"}` (give the device back to the vendor app).
- `bridge.attach` replaces everything this host offered before. The host calls it at start and
  whenever a bridge's state or device list changes. `token` is a random 128-bit hex string; a
  poll with an unknown token gets `reattach: true` and no commands.
- **One host.** A second `bridge.attach` while another host is live is refused with
  `already_exists`, reason `bridge_host_attached`. A host is live while it polls: it is stale
  when no poll arrived for `stale_after_ms` (10 000). A stale host is replaced silently.
- **Frames are coalesced.** The daemon keeps one pending frame per device, the newest. A slow SDK
  drops frames; it never builds a queue.
- **Who may attach.** Any client that passes the pipe DACL, as for `state.set_color`. A host can
  publish device records and receive colours; it cannot read or change anything else. Names are
  length-capped and stripped of control characters before they are published.
- Client kind `bridge` is added to `daemon.hello`. `daemon.status` lists the host like any client.

## D3. Daemon side: the `sdk` bus

- `lightsmith-drivers::sdk` holds everything portable: the `SdkBackend` trait (D6), the wire
  conversion to `DeviceInfo`, the proxy `Device` and the `SdkLink` trait the proxy writes to. A
  new `Candidate::Sdk` variant carries one offered device.
- `lightsmith-engine::bridge` holds the hub: host session, pending frames, ownership (D4),
  status, and the `Bus` implementation named `sdk`. Its detector table has one static detector
  per bridge driver, all `Stability::Experimental`, so `[drivers]` gates them like any driver.
- Device ids: `sdk:0000:0000:<bridge>-<hash12>` where the hash is over the bridge name and the
  device key. Ids stay the same across host restarts as long as the SDK's device id does.
- Device shape: Direct only, per-LED, RGB, no hardware modes, no properties, no resizable zones,
  `min_frame_interval` 33 ms (50 ms for `sdk_chroma` and `sdk_gamesense`, which are HTTP).
- **Lifecycle.**
  - Host attaches: the hub records the devices and fires the bus change notifier; the engine's
    ordinary rescan opens them.
  - Host goes stale or its bridge reports a state other than `ok`: the proxy's writes fail with
    `device_io`, reason `offline`. The devices stay listed as `offline` with a hint, keep their
    desired state and take it again when the host is back (the existing deferred path).
  - Host attaches without a device it offered before: the device is removed.
  - Daemon shutdown or `on_exit`: the hub queues `release` for every device.
- With an `sdk_*` driver enabled and no live host, `daemon.status` carries the warning
  `bridge_host_missing` with the command that starts the host.

## D4. One writer per device

A bridge device and a native device may be the same hardware. The SDKs mostly do not give USB
ids, so the rule works on the brand and the device kind, and on exact ids when the SDK has them.

Every bridge has a fixed list of USB vendor ids (iCUE `1b1c`; Chroma `1532`; Logitech `046d`;
GameSense `1038`; Aura `0b05`; Mystic Light `1462`, `0db0`; Wooting `31e3` and the Wooting
product ids under `03eb`).

`[bridges.<name>] prefer` decides, per bridge:

- **`native` (default).** A bridge device is *suppressed* (not published, listed by
  `bridge.status` with the native device's id) while a native device with status `ok` exists
  that has the same USB vendor and product id when the bridge device has them, otherwise one of
  the bridge's vendor ids and the same kind. A native device that is `busy` or `access_denied`
  (the vendor app holds it) does not suppress: then the bridge is the only writer that works.
- **`bridge`.** While the host is live and the bridge is `ok`, HID candidates with one of the
  bridge's vendor ids are not opened by native drivers, and ones already open are closed and
  removed. They come back on the next rescan after the bridge stops being `ok`.

`[bridges.<name>] skip = ["<name glob>", ...]` never publishes matching bridge devices, whatever
`prefer` says. `[drivers] disable` already switches a native driver off. Together these give
per-brand and per-device control.

Ownership is re-evaluated on every rescan and on every attach. A change removes one device and
publishes the other; the desired state is keyed by device id, so the two are separate entries.

**Alternative considered:** match by USB serial. Only iCUE gives serials, and not for all devices.

The vendor app itself still drives its own effects. That is the existing
`diagnostics.conflicts` case and is not changed: with a bridge the vendor app is expected to run,
so its conflict entry is reported with severity lowered to information for brands whose bridge is
`ok`. (Implemented as a hint text change only; the entry stays.)

## D5. What the user sees

- `lightsmith bridge status` prints the host, each bridge's state with a hint, and each device
  with `published`, `suppressed (native: <id>)` or `skipped`.
- Hints, by state:
  - `disabled`: add `"sdk_<name>"` to `[drivers] enable`.
  - `no_host`: run `lightsmith bridge run`, or `lightsmith bridge autostart enable` once.
  - `app_missing`: names the vendor application to install.
  - `app_not_running`: names the application to start.
  - `sdk_disabled`: names the setting in the vendor application (for example iCUE: Settings,
    "Enable SDK").
- Nothing a bridge does can stop the daemon from starting or answering: with no host there is no
  `sdk` device and one warning.

## D6. Backends

`SdkBackend` (in `lightsmith-drivers::sdk`): `name`, `connect` (errors carry the state as the
error reason and a hint), `devices`, `write(key, colours)`, `flush`, `tick` (heartbeat),
`release(key)`, `disconnect`. Windows FFI is behind `cfg(windows)`; request builders, JSON bodies,
struct layouts and device mapping are pure and tested on every OS.

| Driver | SDK | Transport | Notes |
| --- | --- | --- | --- |
| `sdk_icue` | iCUE SDK v4 | `iCUESDK.x64_2019.dll` from the iCUE install | per-LED with positions; exclusive control requested, released on exit |
| `sdk_chroma` | Razer Chroma SDK | local REST `http://localhost:54235/razer/chromasdk` | one device per Chroma device class (keyboard grid 6x22, mouse 9x7, mousepad 15, headset 5, keypad 4x5, Chroma Link 5); heartbeat every 5 s |
| `sdk_logitech` | Logitech LED SDK | `LogitechLedEnginesWrapper.dll` from G HUB / LGS | per-key bitmap 21x6 and zone lighting; one device per device class |
| `sdk_gamesense` | SteelSeries GameSense | local HTTP, address from `coreProps.json` | per-key bitmap 22x6 and zone events; heartbeat under the 15 s timeout |
| `sdk_aura` | ASUS Aura SDK | COM `aura.sdk`, late bound | one device per Aura device, one LED per light |
| `sdk_mysticlight` | MSI Mystic Light SDK | `MysticLight_SDK_x64.dll` | the SDK needs an elevated caller: in a normal host it reports `error` with that hint |
| `sdk_wooting` | Wooting RGB SDK | `wooting-rgb-sdk64.dll` if present | 6x21 grid per keyboard |

Library search is limited to the vendor's install folder (from the registry or the documented
path) and an absolute path is loaded: never the current directory or `PATH`.

A loopback backend `sdk_loopback` (keeps frames in memory, writes them to a file when
`LIGHTSMITH_BRIDGE_LOOPBACK` names one) exists for tests and for checking the path end to end on
a machine with no vendor app. It is offered only when `LIGHTSMITH_INSTANCE` is set.

## D7. Autostart

`lightsmith bridge autostart enable` writes the per-user value `Lightsmith Bridge` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`:
`conhost.exe --headless "<full path>\lightsmith.exe" bridge run`. `disable` deletes it; `status`
reports it. Per-user, no elevation, nothing machine-wide. The host exits quietly with code 0
when the daemon reports no enabled bridge, and waits with backoff while the daemon is not running.

## D8. Risks

- **SDK facts are from public documentation only.** Every bridge is experimental. Struct layouts
  are unit-tested against the documented sizes; none was run against a vendor app.
- **Vendor apps change.** Each backend checks the SDK's version call where one exists and reports
  `error` instead of calling into an unknown version.
- **A host other than ours attaches.** It can only offer fake devices to the user who started it.
