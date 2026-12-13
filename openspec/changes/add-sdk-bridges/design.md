# Design

Background: docs/PLAN.md §2 (why a daemon), §18g (experimental drivers), §18h (this round).
Contracts: `openspec/config.yaml`, "SDK bridge contracts". This design was reviewed by Claude
Opus 5.5 before any code was written; the review's blockers are folded in below and marked
"(review)".

## D1. Where the SDKs run: a user-session bridge host

**Decision.** Vendor SDKs are loaded only by the bridge host, a process in the signed-in user's
session at the user's integrity level. It is a client of the daemon on the existing pipe, through
`lightsmith-client` (so it opens the pipe with identification-level impersonation and verifies
the server like every client). The daemon (session 0, LocalSystem) holds no vendor code and makes
no call into a user process.

The same path is used when the daemon is `lightsmithd run` in the user's session, so there is one
code path to test. `lightsmith --standalone` has no pipe and does not support bridges.

**Why the host connects to the daemon and not the other way round.** A LocalSystem process that
opens a pipe created by a user process can be impersonated by that process unless every open is
done with an identification-level flag, and one mistake is a local privilege escalation. The
existing direction adds no new trust: any interactive user may already set every light.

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

**Processes.**
- `lightsmith bridge run` is the **supervisor**. It holds no daemon connection and loads no SDK.
  It starts `lightsmith bridge run --worker` in a job object with kill-on-close, with the
  worker's stdout as an anonymous pipe.
- The **worker** holds the one daemon connection, used only for `bridge.*` calls (it never
  subscribes to events). Every bridge has its own thread; SDK calls are made only there. Each
  bridge thread keeps one pending frame per device (newest wins), so a slow SDK cannot grow memory.
- **Watchdog (review).** The worker writes one line to the supervisor pipe every second
  (heartbeat) and one before and after every vendor call (`enter <bridge>`, `leave <bridge>`).
  When a bridge has been inside a call for 10 s, or heartbeats stop for 10 s, the supervisor
  terminates the worker (`TerminateProcess`: a process stuck in a vendor call cannot exit
  cleanly) and starts a new one. A kill is attributed to the bridge that hung; a crash (an
  exit code that is an NTSTATUS error, 0xC0000000 and above) to the bridge that was inside a
  call. The supervisor reads the worker's output to its end before it handles the exit, so a
  `leave` written just before the exit counts. Ordinary exit codes (1-10) blame no bridge.
  A bridge with two crashes or hangs within 10 minutes is passed to the next worker as
  `--without <bridge>` and reported as `error` ("the vendor SDK crashed or stopped answering")
  until the supervisor is restarted.
- Restart backoff: 1 s doubling to 60 s, reset after 5 minutes up.
- **Giving control back.** The worker releases every device and disconnects every SDK on Ctrl+C,
  on the console logoff and shutdown events, when it loses the daemon connection for more
  than 5 s, and on every other way out of the worker (an error such as another host being
  attached). The release runs on a blocking thread so the worker keeps serving signals. After a kill nothing can be released; `docs/protocols/sdk-bridges.md` says per SDK
  what the vendor app does when its client dies.
- **Sleep and vendor app restarts (review).** On resume from sleep and on any SDK error the
  bridge thread reconnects its SDK, lists devices again and the worker re-attaches. A device
  that stayed reachable gets its last frame again on that attach; a device that went offline
  gets its state back from its worker re-applying on reopen (D3).
- **Elevation.** The host refuses to start elevated unless `--allow-elevated` is given. The
  Mystic Light SDK needs an elevated caller, so `sdk_mysticlight` works only in a host the user
  started elevated with that flag; in a normal host it reports `error` with that hint. Autostart
  never elevates.
- The daemon only queues frames. Nothing in the daemon waits on the host.

## D2. IPC

All four methods need the `bridges` capability; a daemon without it answers `unsupported`. An
older daemon rejects client kind `bridge` at hello; the host reports "the Lightsmith service is
older than this bridge host" and exits. `bridge.attach` and `bridge.poll` are accepted only from
a client of kind `bridge` (review): an attach from another kind is `invalid_params`, reason
`bridge_client_kind`; a poll from another kind is `bridge_not_attached`. The daemon reads the
caller's process, session and user only for a `bridge` client after its hello, on a blocking
thread.

```
bridge.config {protocol: 1}  -> {protocol: 1, bridges: [{name, driver, enabled}],
                                 poll_wait_ms, stale_after_ms}
bridge.attach {protocol: 1, host: {version},
               bridges: [{name, state, message?, hint?, devices: [BridgeDevice]}]}
                             -> {devices: [{bridge, key, id, state, reason?}]}
bridge.poll   {wait_ms, results?: [{bridge, key, seq, ok, message?}]}
                             -> {commands: [BridgeCommand]}
bridge.status {}             -> {host: {attached, pid?, user?, version?, since?},
                                 bridges: [{name, driver, enabled, prefer, state, message?,
                                            hint?, devices: [{key, id?, name, kind, led_count,
                                                              state, reason?}]}]}
```

- A `protocol` other than 1 is `unsupported`, reason `bridge_protocol`.
- **The host is its connection (review).** `bridge.attach` binds the host to the pipe connection
  it arrived on. `bridge.poll` is accepted only on that connection; elsewhere it is
  `invalid_params`, reason `bridge_not_attached`. When the connection closes the host is detached
  at once. A connection that stays open but has not polled for `stale_after_ms` (10 000) is
  treated as detached too. There is no token. To make this possible `ClientInfo` gains the
  daemon-assigned connection id, and the session guard tells the hub when it drops.
- **One host, and it belongs to the console user (review).** In service mode `bridge.attach` is
  accepted only from a client whose session (`GetNamedPipeClientSessionId`) is the active console
  session; otherwise `permission_denied`, reason `bridge_not_console_session`. When the console
  session changes, the hub detaches the old host. A second attach while a host is attached is
  `already_exists`, reason `bridge_host_attached`. In `run` mode the pipe is owner-only and no
  session check is made. The host's pid and user in `bridge.status` come from the pipe
  (`GetNamedPipeClientProcessId`), never from the params, and are returned only to the host's
  own connection and to an elevated administrator (service mode) or the pipe owner (`run`
  mode); other callers get the bridge states without them.
- **Rate limit.** `bridge.attach` is accepted at most once per second and ten times per minute per
  daemon; more is `rate_limited`.
- **`BridgeDevice`:** `{key, name, vendor, kind, model?, usb?: {vid, pid}, serial?,
  min_frame_interval_ms?, zones: [{name, leds} | {name, rows, cols}]}`.
- **Limits (review), all `invalid_params`:** at most 6 bridges, names unique and enabled; at most
  64 devices per bridge; `key` 1–64 characters of `[A-Za-z0-9._-]`, unique in its bridge; device
  name at most 128 characters, zone name at most 64; at most 64 zones per device, each at least
  1 LED; matrix rows and columns at most 64; at most 4096 LEDs per device and 32 768 per attach;
  `min_frame_interval_ms` 16–1000 (default 33). Control and Unicode format characters are removed
  from every text field before it is stored.
- Bridge `state` from the host: `ok`, `app_missing`, `app_not_running`, `sdk_disabled`, `error`.
  The daemon adds `disabled` (driver gated off) and `no_host`.
- **`BridgeCommand`:** `{bridge, key, seq, kind: "frame", colors}` or `{bridge, key, seq, kind:
  "release"}`. `colors` is lowercase hex, exactly 6 characters per LED, LEDs in the order of the
  offered zones (matrix zones row-major). `seq` increases per device. A `frame` after a `release`
  takes control again.
- **Poll.** `wait_ms` is clamped to 2000. The call returns as soon as a command is pending, after
  waiting up to 8 ms more to batch other devices' frames. An answer carries at most 768 KiB,
  counting the colour data and 256 bytes per command (frame or release); commands that do not
  fit stay pending and are served first next time, so no answer can exceed the 1 MiB frame
  limit. The daemon keeps one pending frame per device (newest wins).
- **Results.** At most one per device per poll; a result for an older `seq` is ignored. `ok:
  false` sets the device to `error` with the message; the next `ok: true` clears it. For `sdk`
  devices the mutation outcome `applied` means "handed to the host".
- `bridge.attach` replaces everything this host offered before. The host calls it at start and
  whenever a bridge's state or device list changes.
- **Bounded growth (review).** Only a bridge offered as `ok` adds devices. A bridge offered in
  another state updates the devices it offered before and adds none; they stay listed,
  `offline`. The devices of a bridge the attach leaves out are removed. The hub never holds more
  than 64 devices per bridge, so at most 64 times the number of bridges in the table.

## D3. Daemon side: the `sdk` bus

- `lightsmith-drivers::sdk` holds everything portable: the `SdkBackend` trait (D6), the wire
  conversion to `DeviceInfo`, the proxy `Device` and the `SdkLink` trait the proxy writes to. A
  new `Candidate::Sdk` variant carries one offered device.
- `lightsmith-engine::bridge` holds the hub: the host connection, pending frames, ownership (D4),
  status, and the `Bus` implementation named `sdk`, which the engine adds next to the buses from
  `lightsmith_drivers::buses()` (also under a test instance). Its detector table has one static
  detector per bridge driver, all `Stability::Experimental`, so `[drivers]` gates them.
- Device ids: `sdk:0000:0000:<bridge>-<hash12>`. `<bridge>` comes from the daemon's fixed list,
  the hash is over the bridge name and the device key; two keys with the same hash get `-2`,
  `-3` suffixes in key order.
- Device shape: Direct only, per-LED, RGB, no hardware modes, no properties, no resizable zones.
- **Lock order:** `rescan_lock`, then `devices`, then the hub lock. The hub lock is never held
  while calling into the engine; `Bus::scan` copies a snapshot under it and returns.
- **Lifecycle (review).** The engine did not behave as the first draft assumed; these changes make
  the requirement true:
  - The hub keeps every device of the last attach while the host is away, so `scan` still returns
    them and they are not removed as "gone". A device that fails its first open with reason
    `offline` is published with its real zones (new `Detector::offline_info`).
  - When the host detaches, goes stale or a bridge leaves `ok`, the hub asks the affected workers
    to re-apply. The proxy write fails with `device_io`, reason `offline`, and the worker
    publishes `offline` with the hint and no `device.error` event (`Worker::fail` now classifies
    the error with `classify_open_error`).
  - The proxy's reopen asks the hub for the device's current record by id, so a re-attach with a
    new layout is not opened with the old one. When a bridge stays `ok` but reports new zones or
    a new LED count for a known key, the hub drops its pending frame and asks the worker to
    close and reopen the device (as for a lost link, hint "new layout"); the hub refuses a
    frame whose length differs from the record's LED count with the same `offline` error.
  - A device that went offline closed its proxy, which cleared its last frame; its state comes
    back from the worker re-applying on reopen. The hub queues the last frame again on attach
    only for devices that stayed reachable (the host reconnected its SDK without leaving `ok`).
  - A state change while the device is `offline` is recorded and returns `deferred`, as for any
    offline device.
  - An attach whose `ok` bridge no longer offers a device, or that leaves the bridge out,
    removes it (the `sdk` scan no longer returns it).
  - A native open that finishes after its brand was handed to the bridge (R3) is not published:
    the open thread checks `blocks_native` under the devices lock just before it inserts the
    device (lock order devices, then hub), so the removal pass either sees the device or the
    open sees the hand-over.
- **Scans.** Attach and bridge state changes trigger a scan of the `sdk` bus only, plus the
  ownership pass; they do not rescan HID or the network.
- **Shutdown (review).** The pipe server closes connections before the engine stops, so the
  daemon cannot deliver a release at shutdown. `on_exit` for `sdk` devices is therefore always
  "release", and it is the host that performs it when it loses the daemon (D1). The hub wakes
  waiting polls at shutdown.
- With an `sdk_*` driver enabled and no host attached, `daemon.status` carries the warning
  `bridge_host_missing`. Its hint is "no user is signed in" when there is no console session, and
  otherwise names `lightsmith bridge run` and `lightsmith bridge autostart enable`.

## D4. One writer per device

A bridge device and a native device may be the same hardware. Most SDKs do not give USB ids, and
three of them (Chroma, Logitech, GameSense) address a whole device class at once: their one
"keyboard" writes every keyboard of the brand. The first draft matched by vendor id and kind and
required the native device to be `ok`; the review showed that this flaps and leaves two writers.
The rules are now deliberately coarse and never depend on a native device's momentary status.

Every bridge has a fixed list of USB vendor ids (iCUE `1b1c`; Chroma `1532`; Logitech `046d`;
GameSense `1038`; Aura `0b05`; Mystic Light `1462`, `0db0`). A native device "belongs to the brand" when its id carries one of them. Kinds
are compared in groups: {keyboard}, {mouse}, {mousepad}, {headset, speaker, microphone},
{motherboard, dram, gpu, cooler, fan_hub, led_strip, light, other, system}.

- **R1, exact match.** When the SDK gives a USB vendor and product id and a native device has the
  same ids, the two are one device and `prefer` picks the writer.
- **R2, `prefer = "native"` (default).** Without an exact match, a bridge device is published
  only when the brand has no native device in the same kind group, in any status in which an
  enabled native driver claims it, including one that is still opening or is `busy`. A device
  only a switched-off driver claims (`unsupported`) does not count. A device that has not opened
  yet counts with the kind its detector knows without opening (device packs know it), otherwise
  for every kind group. Otherwise it is `suppressed` and `bridge.status` names the native device.
- **R3, `prefer = "bridge"`.** The whole brand goes to the bridge: after the bridge has been `ok`
  with at least one device for 10 s, native devices of the brand on the `hid` bus are closed and
  removed (explicit `remove_device`) and not opened again. The brand is given back, by a rescan,
  30 s after the bridge stopped being `ok` or the host was lost. The delays stop flapping.
- **R4, per-device overrides.** `skip = [name globs]` never publishes matching bridge devices.
  `include = [name globs]` publishes matching bridge devices whatever R1 and R2 say; the user
  takes responsibility for a double writer there.

So the answer to "the vendor app holds my device, native shows `busy`" is one line:
`[bridges.<name>] prefer = "bridge"`. The `busy` hint for a brand whose bridge driver is enabled
says exactly that instead of "quit the vendor app".

Ownership is re-evaluated on attach, on every rescan and whenever a native device of a bridge
brand is added or removed. The bridge's own non-HID devices (DRAM and GPU lighting reached
through iCUE, Aura or Mystic Light) have no native twin today; when SMBus and I2C drivers land
they join R2 through their kind group.

The two device ids have separate desired states; when ownership flips, the hint of the newly
published device says that its state was last set under the other id.

**Alternatives considered:** match by USB serial (only iCUE gives serials, and not for all
devices); a `yielded` device status that parks a native worker while the vendor app holds the
device (a new wire status for one case; `prefer = "bridge"` covers it).

## D5. What the user sees

- `lightsmith bridge status` prints the host, each bridge's state with a hint, and each device
  with `published`, `suppressed (native: <id>)` or `skipped`.
- Hints, by state:
  - `disabled`: add `"sdk_<name>"` to `[drivers] enable`.
  - `no_host`: run `lightsmith bridge run`, or `lightsmith bridge autostart enable` once.
  - `app_missing`: names the vendor application to install.
  - `app_not_running`: names the application to start.
  - `sdk_disabled`: names the setting in the vendor application.
- Nothing a bridge does can stop the daemon from starting or answering: with no host there is no
  `sdk` device and one warning.

## D6. Backends

`SdkBackend` (in `lightsmith-drivers::sdk`): `name`, `connect` (errors carry the state as the
error reason and a hint), `devices`, `write(key, colours)`, `flush`, `tick` (heartbeat),
`release(key)`, `disconnect`. Windows FFI is behind `cfg(windows)`; request builders, JSON bodies,
struct layouts and device mapping are pure and tested on every OS. Device keys must be stable
across restarts; each backend documents what its key is.

| Driver | SDK | Transport | Notes |
| --- | --- | --- | --- |
| `sdk_icue` | iCUE SDK v4 | `iCUESDK.x64_2019.dll` from the iCUE SDK download, path in `[bridges.icue] library` | per-LED; exclusive control, the shared layer when iCUE forbids exclusive; key = SDK device id |
| `sdk_chroma` | Razer Chroma SDK | local REST | one device per Chroma class; heartbeat |
| `sdk_logitech` | Logitech LED SDK | engine DLL named by `CLSID\{A6519E67-7632-4375-AFDF-CAA889744403}\ServerBinary` (G HUB / LGS) | per-key bitmap and zones; one device per class |
| `sdk_gamesense` | SteelSeries GameSense | local HTTP, address from `coreProps.json` | per-key bitmap and zone events; heartbeat |
| `sdk_aura` | ASUS Aura SDK | COM `aura.sdk.1`, late bound through `IDispatch`; the in-process server DLL is signer-checked before activation | one device per Aura device; `SwitchMode` and `Enumerate` at connect, `ReleaseControl` until the first frame; empty device list = `app_not_running`; key = type, name and ordinal |
| `sdk_mysticlight` | MSI Mystic Light SDK | `MysticLight_SDK_x64.dll` from the SDK download, path in `[bridges.mysticlight] library` | elevated host only (D1); minimal: one device per type string, one `MLAPI_SetLedColor` per LED area; key = type string |

**Decision: no Wooting bridge.** The first draft had a seventh bridge, `sdk_wooting`, over the
Wooting RGB SDK. That SDK is an open-source DLL that talks HID to the keyboard itself; there is no
vendor application behind it to share the device with. A bridge would add nothing a native driver
cannot do, and it would be a second writer fighting the native driver for the same HID interface.
Wooting keyboards will get a native driver (`docs/protocols/wooting.md`); the bridge, its
`[bridges.wooting]` table and its brand entry were removed (task 6.8, dropped).

**Loading vendor code safely (review).**
- A library is loaded only by absolute path from the vendor's install location, with
  `LoadLibraryExW` and `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`, never
  through the current directory or `PATH`. The iCUE and Mystic Light DLLs come with the
  vendors' SDK downloads, not with their applications, and no installed copy is documented:
  their absolute path is set by the user in `[bridges.<name>] library`; without it the bridge
  reports `app_missing` with a hint naming that setting.
- Before loading, the file's Authenticode signature is verified (`WinVerifyTrust`) and the signer
  name is compared with the vendor's. After loading, the module's file (`GetModuleFileNameW`)
  must be the verified file (same volume serial and file index); otherwise it is unloaded and
  the bridge reports `error`. A failure is state `error` and nothing is loaded.
- HTTP bridges talk to loopback only: the Chroma session URI and the GameSense address must
  resolve to `localhost`, `127.0.0.1` or `::1`, otherwise state `error`.

A loopback backend `sdk_loopback` (keeps frames in memory and appends them to the file named by
`LIGHTSMITH_BRIDGE_LOOPBACK`) exists for tests and for checking the path end to end on a machine
with no vendor app. It exists only when `LIGHTSMITH_INSTANCE` is set, in the daemon and the host.

## D7. Autostart

`lightsmith bridge autostart enable` writes the per-user value `Lightsmith Bridge` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the full path of
`lightsmith-bridge.exe`, a small window-less launcher built from the `lightsmith-cli` package and
installed next to `lightsmith.exe`. It starts `lightsmith.exe bridge run` with no console window
and waits for it. (The first draft used `conhost.exe --headless`, which is undocumented.)
`disable` deletes the value; `status` reports it, and reports `stale` when the named file no
longer exists. Per-user, no elevation, nothing machine-wide. The host exits with code 0 when the
daemon reports no enabled bridge and waits with backoff while the daemon is not running.

## D8. Risks

- **SDK facts are from public documentation only.** Every bridge is experimental. Struct layouts
  are unit-tested against the documented sizes; none was run against a vendor app.
- **Vendor apps change.** Each backend checks the SDK's version call where one exists and reports
  `error` instead of calling into an unknown version.
- **Class-based SDKs cannot address one device.** With Chroma, Logitech and GameSense, two
  keyboards of the brand show the same colours. Documented in `docs/supported-devices.md`.
