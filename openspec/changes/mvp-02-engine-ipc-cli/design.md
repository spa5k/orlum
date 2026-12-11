# Design

## Context

See proposal.md (Why). The repo is greenfield. This change builds on what mvp-01-foundation delivers in `lightsmith-core` and `lightsmith-drivers`:

- the device model (`DeviceInfo`, `Zone`, `ModeInfo`, `Caps`, `min_frame_interval`, `keepalive_interval`, `DeviceStatus`)
- the `Source` enum (serde-tagged by `kind`)
- the color and selector parsers (grammar only) and the name-glob matcher
- `lightsmith_core::Error`, with the stable codes and exit-code mapping
- the `paths` module and the `logging` helper
- the `Device` / `Detector` / `Bus` traits
- the `virtual` driver, with a `[virtual]` config table, fault injection and frame recording

Binding wire and naming contracts come from `openspec/config.yaml`. Background comes from docs/PLAN.md §2, §5, §8, §10 and §11.1, as overridden by §18b items 4, 6, 7, 9, 11, 12, 15 and 17, and by §18c (the daemon is a LocalSystem service; 18b item 3 is reversed).

What this change relies on from mvp-01 (all specified there):

- `virtual` fault injection can express all of these: an open delay, an open failure, per-write latency, "fail the next N writes", a device without Direct mode, and a keepalive interval.
- `DeviceKind`, `DeviceStatus` and `Source` serialize as snake_case tagged values, and `Source::HardwareMode` has the fields `mode_name` and `params` (config contract).
- `ErrorCode` includes `already_exists` (exit 9) and `rate_limited` (exit 10).
- `paths` resolves a service root (`%ProgramData%\Lightsmith`) and a user root (`%LOCALAPPDATA%\Lightsmith`), both overridden by `LIGHTSMITH_HOME`.
- Frame recording is readable in-process through mvp-01's `lightsmith_drivers::virt::recording(&DeviceId)`, even after the device has moved into a worker.

## Goals / Non-Goals

**Goals:**
- One engine library with no async runtime, usable unchanged by the service, run mode, standalone CLI, MCP (mvp-05) and the effect host (mvp-04).
- One request handler, so daemon and standalone behavior can't drift.
- A LocalSystem service whose attack surface for standard users is exactly the pipe protocol: no squatting, no remote access, no writable binary or config.
- Deterministic tests for pacing, keepalive and backoff logic, and end-to-end tests that need no hardware and no elevation (except one CI-only service test).

**Non-Goals:**
- A Unix-socket transport. It is kept possible behind a transport trait, but not built.
- `state.toml` and profiles (mvp-04). Rate limiting (mvp-05, MCP-side).
- Request cancellation, and concurrent request execution within one connection.
- Hotplug notifications. Rescan is explicit in this change; mvp-03 adds `CM_Register_Notification`.
- Per-user features in the service (screen capture, audio, Dynamic Lighting provider). They come later through a user-session helper.

## Decisions

### D1. Threads in the engine, tokio only at the IPC edge
`lightsmith-engine` uses plain `std::thread`s, one per device worker and one per in-flight device open, plus `crossbeam-channel`. `lightsmithd`, `lightsmith-client` and `lightsmith-cli` use tokio for pipe I/O, timeouts and signals. `Engine::handle` is synchronous and non-blocking apart from the bounded `wait` options. Async callers run it on the runtime directly, and run waiting calls (`wait: true`, `wait_scan`) through `spawn_blocking`.

- *Why:* driver I/O (hidapi, PawnIO later) is blocking. Per-device threads give natural isolation (§5, §18b.7) and precise pacing with `recv_deadline`. Keeping tokio out of the engine keeps standalone start-up cheap and lets the effect host (mvp-04) own its own tick thread.
- *Alternatives:*
  - All-tokio, with `spawn_blocking` per write. This adds blocking-pool contention and imprecise timers, and a slow device can starve the pool.
  - One I/O thread for all devices. A slow device then stalls the others, which violates the isolation requirement.

### D2. Worker = latest-frame slot + bounded command channel + deadline loop
Each worker owns:

- `slot: Arc<Mutex<Option<Frame>>>`, plus a wake signal
- `cmds: crossbeam_channel::bounded(32)`, used with `try_send`, which maps to `device_io/queue_full`
- a small pure scheduler, `next_action(now, &WorkerState) -> Action { WriteFrame | RunCommand | Keepalive | Reopen | SleepUntil(t) }`

Commands are always drained before frames, so a mode change and the frame that follows it stay ordered. Before a frame is written, the worker converts it to linear light (static colors are sRGB `Rgb`; effect frames are already `LinearRgb`), multiplies by the device entry's `brightness` (0.0–1.0), applies the sRGB OETF and quantizes to the device's `OutputFormat` (config contract). The scheduler compares quantized frames to skip unchanged writes, unless a `force` flag (resume, reopen) is set. It tracks `last_write` for pacing and keepalive, and `backoff` for reopen (500 ms × 2ⁿ ≤ 30 s, ±20% jitter). It takes an injected `Clock`, so the scheduler gets exhaustive unit tests with a manual clock, and only coarse timing is checked in real-time tests.

- *Alternatives:*
  - One unified queue for frames and commands. This builds the backlog that §5 forbids.
  - Unbounded commands. A runaway client could then grow memory without limit.

### D3. Ownership mutex on a dedicated thread, with a service DACL and no fallback name
Win32 mutex ownership is per-thread, and tokio threads are not stable owners. So an `OwnershipGuard` spawns a thread that:

1. calls `CreateMutexW(Global\Lightsmith.HardwareOwner[-<instance>])` with a security descriptor: in service mode `D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100000;;;IU)` (Interactive Users get `SYNCHRONIZE` only); in run mode and standalone the token's default DACL
2. on `ERROR_ACCESS_DENIED` (the object exists with a stricter DACL, typically the service's), calls `OpenMutexW(SYNCHRONIZE)`
3. calls `WaitForSingleObject(h, 0)`, treating `WAIT_ABANDONED` as acquired with a warning and `WAIT_TIMEOUT` as `ownership_conflict`

The thread then parks until the guard is dropped and calls `ReleaseMutex`. The guard is created before any bus is scanned, in the service, run mode and standalone (§18b.17). On conflict the host asks the SCM whether the `Lightsmith` service is running, so the message can name the owner.

- *Why no `Local\` fallback:* the earlier design fell back to `Local\` on access denied. With the service holding a restricted `Global\` mutex, a user process would always get access denied, fall back, and become a second hardware owner. Opening with `SYNCHRONIZE` keeps one name machine-wide. Creating a mutex in `Global\` needs no special privilege (unlike file mappings).
- *Alternatives:*
  - Using pipe existence as the guard. That has races, and it does not cover standalone vs standalone.
  - A lock file. Stale locks after a crash need heuristics, and abandoned-mutex semantics give us that for free.

### D4. Pipe transport: tokio named pipes + `windows` crate, with mode-specific DACLs
PLAN §8/§16 named `interprocess`. We instead use `tokio::net::windows::named_pipe`:

- **Server:** `ServerOptions` with `first_pipe_instance(true)` on the first instance, `reject_remote_clients(true)`, and `create_with_security_attributes_raw`.
- **Security descriptor (service):** `O:SYG:SYD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x0012019b;;;IU)`. The Interactive Users mask is `FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES`, i.e. `FILE_GENERIC_WRITE` without `FILE_APPEND_DATA`. On a pipe that bit is `FILE_CREATE_PIPE_INSTANCE`, and granting it ("GW") would let any user add server instances to our pipe and impersonate the service to later clients.
- **Security descriptor (run mode):** `D:P(A;;GA;;;<user-SID>)`.
- **Client:** `ClientOptions` with `security_qos_flags(SECURITY_IDENTIFICATION)`, then the trust check in D14.

The server keeps one spare listening instance at all times, the usual tokio accept loop. Interactive Users (S-1-5-4) covers console and RDP logons; SSH and other network logons are deliberately not admitted in the MVP.

- *Why:* each hardening flag in §18b.4 is a first-class tokio option, and we need the async read/write anyway.
- *Alternatives:*
  - `interprocess`. Its Windows listener does not clearly expose FIRST_PIPE_INSTANCE, REJECT_REMOTE and a raw security descriptor, and we would still need `windows` for the checks. Reconsidered when the Unix-socket transport is added behind the same `Transport` trait.
  - Granting Authenticated Users instead of Interactive Users. This would admit service accounts and network logons, which have no reason to drive lighting.
  - Raw `CreateNamedPipeW` plus our own overlapped I/O. This is the fallback if a tokio option proves insufficient: create the handle with Win32 and wrap it via `NamedPipeServer::from_raw_handle`.

### D5. JSON-RPC 2.0 with hand-written serde types
The wire format is length-prefixed JSON-RPC 2.0 (config contract, §18b.9). Decoding has two stages, so errors can still echo the `id`:

1. Deserialize a raw envelope `{jsonrpc, id, method, params: Box<RawValue>}`.
2. Dispatch `method` to a typed `Request` enum, `#[serde(tag = "method", content = "params")]`, with one params struct per method.

Params structs do not use `deny_unknown_fields`, for forward compatibility. Notifications use a `Notification` enum with a `#[serde(other)] Unknown` arm on the client side. Errors are a single `ProtoError { code: ErrorCode, message, hint, reason, data }` that maps both ways to JSON-RPC numeric codes (-32009 `already_exists`, -32010 `rate_limited` added to the earlier set). `daemon_unavailable` and `untrusted_server` are client-local and never encoded.

- *Alternatives:*
  - A custom string-tagged envelope, the earlier §18b.9 wording. It is equivalent in power, but JSON-RPC gives C#/Swift/TS clients off-the-shelf libraries and matches MCP's vocabulary.
  - CBOR (§8). Superseded by §18b.9, because it is harder to debug and to use from non-Rust clients.
  - gRPC/protobuf. Too heavy for a local pipe, and it needs codegen in every UI.
  - `jsonrpsee`. It assumes HTTP/WS transports and its own framing, while our framing, subscriber queues and hello gating are custom anyway.

### D6. Session layer vs engine handler; clients and attribution
`Engine::handle(&ClientCtx, Request) -> Result<Response, ProtoError>` covers every method except the two session concerns:

- `daemon.hello`: version negotiation, client name and kind validation, gating.
- `events.subscribe`: attaching a subscriber queue to a connection.

These live in a small `Session` type in `lightsmith-proto`, reused by the daemon (one per pipe connection) and by the embedded backend (`lightsmith-client` feature `embedded`, which runs a `Session` in-process and passes typed values without serializing). After a successful hello the session calls `engine.register_client(name, kind) -> ClientGuard`. The guard carries the `ClientCtx` and unregisters on drop, which gives `daemon.status.clients`. `Engine::handle` records `last_change[device] = {client: "<kind>:<name>", method, at}` on every committed mutation and logs it, which gives `last_changes` (mvp-05 attribution, §18c "advisory").

`lightsmith-client` exposes `Client` over a `Backend` trait (`PipeBackend`, `EmbeddedBackend`), so `lightsmith-cli` and later `lightsmith-mcp` choose a backend once and share all command code. The embedded backend also round-trips through serde in debug builds, so wire-shape bugs are caught in standalone tests too.

- *Alternatives:*
  - Standalone spawns a private daemon on a temporary pipe. This adds a second process, a second security surface and slower start.
  - Standalone calls engine APIs directly. Two code paths would drift, which is exactly what §18b.17 forbids.
  - Attribution kept in the daemon only. Standalone and the embedded MCP path would then report nothing.

### D7. Event fan-out with per-subscriber coalescing queues in the engine
`Engine::subscribe(filter, waker)` returns a `Subscription` holding:

- a `Mutex<VecDeque<Notification>>` with capacity 256
- coalescing at ≥75% full, keyed by (method, device id), for `state.changed` and `device.changed`
- an `overflowed` flag, set when a notification arrives at a full queue

`waker` is a `Fn()` supplied by the host. The daemon passes `tokio::sync::Notify::notify_one`, and the embedded backend does the same. Publishing is `O(subscribers)` and never blocks a worker. The daemon's writer task drains the queue to the pipe and closes the connection when it sees `overflowed`.

- *Alternatives:*
  - `tokio::sync::broadcast`. Its lagging receivers lose the oldest items silently, with no per-device coalescing, and it would pull tokio into the engine.
  - Per-subscriber unbounded channels. A stalled UI could then exhaust memory.

### D8. Desired state in memory, with a persistence provider hook
`StateStore` holds a `BTreeMap<DeviceId, DesiredEntry>` behind a `RwLock`, where `DesiredEntry { source: Option<Source>, brightness: f32 }` (brightness 0.0–1.0, default 1.0) is the config contract's desired-state entry. A mutation that omits `brightness` keeps the device's current value. For a `hardware_mode` source the brightness is stored and reported but does not scale anything, because the hardware renders the mode; the mode's own `params.brightness` controls that. The store also holds `active_profile: Option<String>`, reported by `state.get`; this change never sets it (mvp-04 sets it on `profiles.load` and clears it on later `state.*` mutations). Transitions are computed as a validated plan first (D15), then committed. Committing:

1. updates the map
2. stops any effect via the `EffectProvider` hook
3. enqueues worker actions (SetMode, then a frame)
4. records attribution and publishes `state.changed`
5. calls `StatePersistence::changed(&snapshot)` if a provider is installed

The hooks are traits passed to `Engine::new`:

```rust
trait StatePersistence: Send + Sync {
    fn load(&self) -> Result<BTreeMap<DeviceId, DesiredEntry>>; // at start; warnings go to daemon.status
    fn changed(&self, snapshot: &DesiredSnapshot);              // after each commit, must not block
    fn flush(&self, deadline: Instant);                          // during shutdown
}
trait EffectProvider { list, start(targets, id, params, sinks), stop(targets) }
```

Loaded entries for devices not yet published are kept and applied on publish. `FrameSink` is a per-device handle into the latest-frame slot. mvp-04 implements both hooks (debounced atomic `state.toml`, the effect host). Here they are exercised only by test providers. The daemon from this change installs no persistence provider, and standalone never does (config contract).

- *Why move persistence out:* the shared contract assigns `state.toml` to mvp-04's `state-persistence`, which also owns profiles (named snapshots of the same structure), backups and schema migration. One owner avoids two writers with different corruption rules.
- *Alternatives:*
  - Persisting in the daemon. The embedded MCP path (mvp-05) would then need a second implementation.
  - Shipping a minimal `state.toml` saver here. mvp-04 would have to replace its file format and corruption handling in the next change.

### D9. Configuration and paths
`EngineConfig` is loaded from `config.toml` by a section registry: each section (`[buses]`, `[engine]`, `[daemon]`, `[on_exit]`, mvp-01's `[virtual]`, later `[hid]`, `[wled]` and `[effects]`) registers a typed struct plus a `validate()` that returns per-key warnings. Loading never fails: a bad value falls back to its default with `config_invalid`, unknown keys (via `serde_ignored`) give `config_unknown_key`, a parse error gives `config_parse_error` and all defaults, and `schema > 1` gives `config_unsupported_schema`. Warnings are logged and kept for `daemon.status`. The file is read once at start (§18c / config contract: changes take effect on service restart). The result is overlaid with host overrides: `--virtual`, `--log-level`, and the test instance.

Paths come from `lightsmith_core::paths`: the service root `%ProgramData%\Lightsmith\` in service mode, the user root `%LOCALAPPDATA%\Lightsmith\` in run mode and standalone, and `LIGHTSMITH_HOME` overriding both. A test instance (`--instance` / `LIGHTSMITH_INSTANCE`, `[a-z0-9-]{1,32}`) suffixes the pipe and mutex names with `-<instance>` and force-disables every bus except `virtual`, so tests can run beside a developer's service and never touch hardware.

- *Why lenient validation:* the service starts at boot with no console. Refusing to start over a typo would leave the user with no lighting and only a log file to explain it. Defaults plus a `daemon.status` warning are visible from `lightsmith daemon status`.
- *Alternatives:*
  - Fail on invalid config (the earlier design, exit 2). Acceptable for a foreground tool, not for a boot-time service.
  - A separate test-only binary instead of instances. It would diverge from what ships.

### D10. Service host and daemon lifecycle
`lightsmithd` is one console-subsystem binary with subcommands: `service` (hidden; the registered command line), `run`, `install`, `uninstall`, `start`, `stop`. Both `service` and `run` call `Daemon::start(opts)`:

1. Load config and init `tracing` (file appender, daily, 7 files; plus stderr in run mode).
2. Take the `OwnershipGuard` (D3). On conflict, name the holder and exit 7.
3. Bind the first pipe instance. If the name exists, exit 5 (squatting).
4. Spawn the accept loop. In service mode, report `Running` here.
5. Build the engine and start scan (and provider restore when present).

**Service mode** uses `windows-service`: `define_windows_service!` + `service_dispatcher::start("Lightsmith", ..)`. If the dispatcher fails with `ERROR_FAILED_SERVICE_CONTROLLER_CONNECT`, the process was not started by the SCM: exit 2 with the `lightsmithd run` hint. The control handler accepts `STOP | SHUTDOWN | POWER_EVENT | SESSION_CHANGE` and forwards into one `HostEvent` channel. `SERVICE_CONTROL_SESSIONCHANGE` becomes `HostEvent::SessionChange { session_id, reason }`, which maps to `engine.session_changed(..)`: the engine republishes it to registered session listeners (mvp-03's console-user tracking for Dynamic Lighting detection) and does nothing else. In run mode no session events are delivered; listeners read the current user directly. After registering, the service calls `RegisterPowerSettingNotification(status_handle, GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_SERVICE_HANDLE)` for Modern Standby (§18b.12). Power events map as: `PBT_APMSUSPEND` → suspend; `PBT_APMRESUMEAUTOMATIC`/`PBT_APMRESUMESUSPEND` → resume; `PBT_POWERSETTINGCHANGE` display on → resume. Stop reports `StopPending` (wait hint 5 s) and then `Stopped` with exit code 0; a startup failure reports `ServiceSpecific(<contract exit code>)`.

**Run mode** uses `PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK)` (the callback form of `RegisterSuspendResumeNotification`) and `PowerSettingRegisterNotification(GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_CALLBACK)`, plus console control events through `tokio::signal::windows`. Both modes feed the same `HostEvent` channel, which maps to `engine.suspend()`, `engine.resume()` (forced reapply that bypasses unchanged-frame skipping) and `engine.shutdown(on_exit, 3s)`. Logoff and session end are not handled in run mode; it is a development tool and the service covers real shutdowns.

- *Alternatives:*
  - A hidden top-level window for `WM_POWERBROADCAST`/`WM_ENDSESSION` (the earlier per-user design). A service in session 0 gets these through the control handler instead, and run mode no longer needs session-end handling.
  - Two binaries (service and dev daemon). They would drift; one `Daemon::start` with a mode flag keeps them identical.
  - `#![windows_subsystem = "windows"]`. Unnecessary: the SCM creates no console for services, and run mode wants a console.

### D11. CLI structure
The CLI uses `clap` derive with global flags `--json`, `--standalone`, `--virtual`, `--timeout <ms>` and a hidden `--instance`. Each command:

1. parses and validates input locally (color and selector grammar)
2. builds a typed `Request`
3. calls `Client`
4. renders through one `Output` type that writes either the `lightsmith.v1` envelope (with optional `warnings`) or human text, and maps `ErrorCode` to the exit code

The exit-code table lives in `lightsmith-core` (mvp-01). Clap errors are intercepted and turned into `usage` (exit 2). Mutations set `wait: true` unless `--no-wait` is given. The exit code of a mutation follows the config contract: 0 if any device is `applied` or `deferred`, otherwise the code of the first `failed` device. `skipped` outcomes become `device_skipped` warnings, and standalone keepalive devices add `keepalive_required`. `watch` writes NDJSON with a flush per line. On `daemon_unavailable` the client asks the SCM (query-only, no elevation) whether `Lightsmith` is installed and running, to pick the hint.

### D12. Test strategy
All tiers are hardware-free and run in CI on windows-latest:

1. **Engine tests** (`lightsmith-engine/tests`): the virtual bus, with frames read back through `virt::recording(&DeviceId)`; a manual-clock scheduler for pacing, skipping, keepalive and backoff; real-thread tests with tolerances for isolation, queue-full, reopen, selectors and skipping, transitions, atomic validation, attribution, and the effect and persistence hooks (test providers).
2. **In-process daemon tests** (`lightsmithd/tests`): `lightsmithd::Daemon::start(opts)` on a unique instance with a temporary `LIGHTSMITH_HOME`, connected with `lightsmith-client` over the real pipe. These cover the handshake, framing limits (raw pipe writer), subscriptions and overflow, concurrent clients, squatting (pre-created pipe name), `daemon.status` clients/last_changes/warnings, and host events (`Stop`, `Shutdown`, `Suspend`, `Resume`, `DisplayOn`) injected into the `HostEvent` channel. The service-mode pipe and mutex DACLs are created in-process and read back with `GetSecurityInfo`.
3. **Out-of-process end-to-end tests** (`lightsmith-cli/tests`, `assert_cmd`): spawn `lightsmithd run --virtual --instance it-<n>` with an isolated `LIGHTSMITH_HOME`, wait for the pipe, and drive the real `lightsmith` binary, asserting exit codes and envelopes (daemon not running 4, unknown selector 3, bad color 2, standalone conflict 7, single instance 7, graceful stop via `CTRL_BREAK_EVENT` to a `CREATE_NEW_PROCESS_GROUP` child).
4. **Service test (CI only):** GitHub's windows runners are elevated, so one `#[ignore]`d test (enabled by `LIGHTSMITH_SERVICE_TEST=1` in CI) runs `lightsmithd install`, checks the SCM config, the data-directory ACLs and a client connection to the LocalSystem server, then `stop` and `uninstall`. It refuses to run if a `Lightsmith` service already exists. Elevation checks use an injected `ElevationProbe` in unit tests and a child started with a restricted (LUA) token in the CI test.

A shared `test-support` module provides `TestDaemon` (spawn, wait-ready, stop, logs on failure).

### D13. Install: copied binaries, machine PATH, protected data directory, hooks, explicit elevation check
`install|uninstall|start|stop` first check `TokenElevation` (and Administrators membership) and fail with `permission_denied`/`not_elevated` (exit 5) before touching anything. `install` then:

1. Fails with `already_exists` (exit 9) if a `Lightsmith` service exists, unless `--force` is given (see below).
2. Copies `lightsmithd.exe` and `lightsmith.exe` from the folder of the running executable to `%ProgramFiles%\Lightsmith\` (inheriting Program Files' admin-only ACL). A missing `lightsmith.exe` beside `lightsmithd.exe` fails with `not_found` before any change.
3. Adds `%ProgramFiles%\Lightsmith` to the machine `Path` (`HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`, `REG_EXPAND_SZ`, no duplicate entry) and broadcasts `WM_SETTINGCHANGE`, so new terminals find `lightsmith`.
4. Creates `%ProgramData%\Lightsmith\{profiles,logs}`, sets owner Administrators and the protected DACL `D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)`, and resets child ACLs to inherit, even if the directory existed.
5. Runs the registered install hooks in order. Later changes register them in `lightsmithd` (mvp-03: the inbound "Lightsmith (mDNS)" firewall rule through `lightsmith_drivers::net::firewall::install`). A hook failure is fatal and rolls back steps 2–4.
6. Creates the service (own process, auto start, LocalSystem, command line `"%ProgramFiles%\Lightsmith\lightsmithd.exe" service`, description) and sets failure actions (restart after 5 s, twice, reset after 1 day).
7. Starts it and polls for `Running` for up to 10 s.

`install --force` on an existing service upgrades in place: stop the service (with on-exit behavior), replace both binaries, re-run steps 3–5 (all idempotent), update the service configuration, and start it again. Without an existing service, `--force` is a plain install.

`uninstall` stops the service (waiting for on-exit), deletes the service, runs the uninstall hooks (mvp-03 removes the firewall rule), removes the `Path` entry, and deletes `%ProgramFiles%\Lightsmith\`. If it runs from the installed copy, its own executable and the folder are scheduled for deletion at reboot (`MoveFileExW(MOVEFILE_DELAY_UNTIL_REBOOT)`) and the output says so. It keeps `%ProgramData%\Lightsmith\` and prints its path, unless `--purge` is given, which deletes it too.

- *Why copy the binaries:* a LocalSystem service whose executable sits in a user-writable folder (for example Downloads, where a release zip is unpacked) lets any user replace it and run code as SYSTEM. Copying makes the unzip location irrelevant, and copying `lightsmith.exe` alongside gives users one PATH entry for the CLI.
- *Why reset an existing data directory:* `%ProgramData%` lets users create subfolders, so a user could pre-create `Lightsmith\` with a writable `config.toml` before install.
- *Why hooks:* the firewall rule belongs to mvp-03's network capability, but must be created by the elevated install. A hook list in `lightsmithd` keeps install one command without this change knowing about mDNS.
- *Alternatives:*
  - Register the service at the path it was run from and only warn about user-writable folders. Leaves the privilege-escalation footgun to documentation.
  - Refuse to install from a user-writable location. Correct, but checking every ancestor ACL is fragile, and users would have to move files by hand.
  - An MSI. Out of the MVP (§18c).
  - Idempotent `install` that silently re-registers. Hides mistakes; `--force` makes the upgrade explicit and still non-interactive.
  - Per-user PATH. The service install is machine-wide and elevated, and every interactive user should find `lightsmith`.

### D14. Client trust check: same user, LocalSystem token, or the SCM's Lightsmith service
After connecting, `PipeBackend` calls `GetNamedPipeServerProcessId` and `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, then:

1. If `OpenProcessToken(TOKEN_QUERY)` succeeds, the token user must be the client's own SID or `S-1-5-18`.
2. If the token cannot be opened (a standard user cannot query a SYSTEM process's token), the server pid must equal the pid of the running `Lightsmith` service from `QueryServiceStatusEx` (`SERVICE_QUERY_STATUS` is granted to interactive users by default), and `QueryServiceConfigW` must report the account `LocalSystem`. Only an administrator can register or change that service.
3. Anything else fails with `permission_denied`, reason `untrusted_server`, before any byte is written.

For a test instance the service step is skipped (test daemons always run as the same user).

- *Alternatives:*
  - Token check only (the config wording). It fails for every standard user against the real service, so step 2 is the practical form of the same rule.
  - Checking the pipe's owner SID. Owner defaults differ between SYSTEM and admin tokens, and the check says nothing about which process serves the pipe.

### D15. Plan-then-commit with skip semantics for broad selectors
The planner resolves the selector, then evaluates each target device to either an action or a rejection `{code, message}`. If any rejected device was matched by an exact id or `zone:` term, the whole request fails with that code and nothing is committed (atomic validation). Rejected devices matched only by `all`, `kind:` or `name:` become `skipped`. If nothing is left to commit, the request fails with the first rejection's code. Input errors (bad color, bad selector, unknown param names) always fail the request.

- *Why:* `lightsmith color all red` is the most common command, and failing it because one DIMM has no Direct mode would make it useless on real machines. mvp-04's `state.set_effect` and `profiles.load` need the same per-device skip outcome.
- *Alternative:* fully atomic for every selector (the earlier design). Simple, but hostile on mixed hardware.

## Risks / Trade-offs

- [A LocalSystem service is a privilege boundary: any pipe parsing bug is reachable by every interactive user] → Frames are capped before allocation, params are typed, `unsafe` is confined to the security module, and no MVP method touches files chosen by the client (§18c). Fuzzing the frame and envelope decoder is a follow-up.
- [Every interactive user, including a second user on the same machine, can change the lighting] → Intended: lighting is machine-wide. Attribution in `daemon.status` shows who changed what; it is advisory (§18c).
- [The trust check depends on the SCM fallback when the token is unreadable] → Covered by the CI service test, run as a restricted child token.
- [Service-mode behavior can only be tested end-to-end when elevated] → Host events are injected in-process; one CI-only test installs the real service.
- [Timing-based tests are flaky on loaded CI runners] → Scheduling logic is tested with a manual clock. Real-time tests assert only coarse bounds with ≥2× margins.
- [`create_with_security_attributes_raw` is `unsafe` FFI] → The descriptor lifetime is kept in one small module with a unit test that reads the DACL back with `GetSecurityInfo`.
- [Devices that need keepalive revert after a standalone command exits] → The CLI warns, and the docs recommend the service.
- [`wait` makes CLI mutations take up to 2 s on slow devices] → `--no-wait` exists, and a device whose write has not finished within the bound is reported `deferred`, which is not an error.
- [The protocol shapes for `profiles.*`, `effects.list` and `diagnostics.conflicts` are fixed before their implementers (mvp-03/04) exist] → Only optional fields may be added. Any required change goes back through an update to this change's specs before archive.
- [Without mvp-04, the service forgets the lighting at every reboot] → Accepted for this intermediate step; devices stay unmanaged rather than being written with stale data.
- [An unmanaged device (source `null`) is a small extension of "exactly one Source"] → It avoids writing to devices the user never touched, and keeps restored state honest.

## Migration Plan

There is nothing to migrate: this change is greenfield. `config.toml` carries an optional `schema = 1`, so later changes can migrate it. Rollback is `lightsmithd uninstall` from an elevated prompt (service, copied binaries, PATH entry and hook artifacts removed, `%ProgramData%\Lightsmith\` kept unless `--purge` is given) and reverting the change.
