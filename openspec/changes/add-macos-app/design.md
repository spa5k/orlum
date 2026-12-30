# Design

## Context

The Windows build has one daemon (`orlumd`, a LocalSystem service), one IPC transport (a named pipe), one ownership
primitive (a named mutex) and one app (WinUI). The engine, the effects, the wire protocol and most drivers are portable
already. This change adds the macOS counterparts of the four OS-bound parts and a SwiftUI app. It changes no wire shape.

## Decisions

- **D1: The daemon is a per-user launchd agent, not a root daemon.** macOS lets a normal user open vendor HID collections,
  and the permission it does ask for (Input Monitoring, for keyboard and mouse collections) is granted per user session, so
  a root daemon could not be granted it. The agent runs `orlumd run`, so the daemon reports `mode: "run"`, uses the user
  data directory, and treats its one user as privileged (`devices.resize_zone` and the driver methods need no elevation).
  `DaemonMode::Service` is not used on macOS. Label: `io.github.spa5k.orlum.daemon`. Two users logged in at once would each
  run a daemon; that is not handled (see Risks).
- **D2: `orlumd install|uninstall|start|stop` manage that agent and need no elevation.** `install` writes
  `~/Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist` pointing at the `orlumd` binary that was invoked (no copy:
  the app bundle or the build folder stays the single place; symbolic links are not resolved, so a link that an upgrade
  repoints keeps working) with `RunAtLoad`, `KeepAlive { SuccessfulExit = false }`, stderr sent to
  `<data root>/logs/launchd.log`, `ORLUM_AGENT=1`, and `ORLUM_HOME` when the installing shell had one, then
  `launchctl bootstrap gui/<uid>`. With `ORLUM_AGENT` set the daemon logs to its rotating log files only, because nothing
  rotates `launchd.log`. An existing plist fails with `already_exists`; `--force` boots out, rewrites and bootstraps
  again. `uninstall` boots out and removes the plist. `--purge` also deletes `~/Library/Application Support/Orlum`, and
  only that: never a folder named by `ORLUM_HOME`, and not while another process holds a lock file in it
  (`ownership_conflict`). `start` bootstraps or kickstarts the agent, `stop` sends `SIGTERM`; they and `uninstall` fail
  with `not_found` when the agent is not installed, and `start` also when the plist names a binary that is gone.
- **D3: IPC is a Unix domain socket in a fixed, user-private place.** macOS:
  `~/Library/Application Support/Orlum/orlum.sock`, or `orlum-<instance>.sock`. Other Unix (not tested):
  `$XDG_RUNTIME_DIR/orlum/…`, else `/tmp/orlum-<uid>/…`. The folder is created `0700` and the socket `0600`. The path does
  not follow `ORLUM_HOME`, so that a client needs no knowledge of the daemon's data root, as on Windows. A path over the
  `sun_path` limit is a `usage` error. Framing, handshake, method set and the 64-connection limit are unchanged.
  `orlum_client::pipe_name` gains `endpoint(instance)` that returns the pipe name on Windows and the socket path on Unix;
  the daemon's `pipe_name()` keeps its name and returns that string.
- **D4: Binding the socket.** The daemon takes the ownership lock first (D6). If the socket path exists it tries to
  connect: a live server means `permission_denied` with reason `pipe_name_taken`; a refused connection means a stale file,
  which is removed. The daemon removes its socket at shutdown.
- **D5: Trust is the peer's user id.** The server drops a connection whose peer uid (`peer_cred`) is not its own. The
  client checks the same before sending anything: the server's uid must be the client's own uid or root, else
  `permission_denied` with reason `untrusted_server`.
- **D6: Hardware ownership is an exclusive, non-blocking file lock** on `orlum.lock` (or `orlum-<instance>.lock`) next to
  the socket, taken with `File::try_lock` (no `unsafe`). The file is never deleted. A held lock is `ownership_conflict`.
  The lock belongs to the file and not to its name, so after locking, the process checks that the name still leads to
  the file it locked, and starts again if someone replaced it.
  `mutex_name()` keeps returning the Windows name; a new `ownership::lock_path(instance)` gives the Unix path.
- **D7: Data root.** User scope on macOS is `~/Library/Application Support/Orlum` (not the `directories` default, which
  would be `Orlum.Orlum`). Service scope on macOS resolves to `/Library/Application Support/Orlum` and is unused.
  `ORLUM_HOME` still overrides both.
- **D8: Host events.** `SIGINT` and `SIGTERM` (and `SIGHUP`) stop the daemon; the handlers are in place before the daemon
  starts, so a signal during startup still stops it cleanly. Sleep and wake are found without IOKit: a task
  compares the wall clock with the monotonic clock every 2 s, and a wall-clock jump of more than 5 s over the monotonic
  time means the Mac slept, so it sends `HostEvent::Resume` (reopen and reapply). There is no `Suspend` event; devices lose
  power or are re-enumerated on sleep anyway.
- **D9: HID through hidapi's IOKit backend, never exclusive.** The dependency is added for `cfg(target_os = "macos")` with
  the `macos-shared-device` feature, so opening a keyboard never takes it away from the system. Enumeration groups the
  IOHIDDevice entries of one physical device by the USB `LocationID` (port chain) read from the IORegistry, and reads each
  entry's `ReportDescriptor` property to fill the declared report lists without opening the device. Device ids follow the
  existing rule: serial, else a hash of the location, with `#<n>` for identical siblings. Plug and unplug are found by
  listing the devices every 2 s and comparing, which needs no run loop. IOKit calls live in one
  module with `// SAFETY:` comments. hidapi's macOS backend ties its one `IOHIDManager` to the run loop of the thread
  that first used it and is not thread-safe, so every hidapi enumeration and open runs on one thread that lives as long
  as the process; callers wait for it at most 10 s. A device with no `LocationID` (Bluetooth) is grouped by its serial.
- **D10: Open errors.** `kIOReturnNotPermitted` and `kIOReturnNotPrivileged` map to `permission_denied`, reason
  `access_denied`, with the hint "allow Orlum in System Settings › Privacy & Security › Input Monitoring";
  `kIOReturnExclusiveAccess` maps to `busy`; `kIOReturnNoDevice` and `kIOReturnNotAttached` map to `offline`.
- **D11: Network bus on macOS.** The `net` feature must not need the `windows` crate off Windows. The Windows firewall rule
  stays `cfg(windows)`. Hue keys are stored in a `0700` folder with `0600` files (the code path exists).
- **D12: Features that stay Windows-only keep failing with `unsupported`**, with a message that no longer claims the whole
  daemon is Windows-only: SMBus, SDK bridges, the `os` bus, `orlum fix dynamic-lighting`, capture control.
- **D13: The app is a Swift package, not an Xcode project.** `ui/macos/Package.swift` (swift-tools 6, macOS 14 or later)
  with three targets, mirroring the Windows solution: `OrlumKit` (socket, framing, JSON-RPC, wire types; no UI),
  `OrlumAppCore` (stores, navigation and search model, wording; no SwiftUI views, unit-tested) and `Orlum` (the SwiftUI
  app). `ui/macos/tools/bundle.sh` builds `Orlum.app`: Info.plist, the icon made from `assets/brand/orlum/app-icon`, and
  `orlumd` and `orlum` under `Contents/Helpers`, signed ad hoc. The app is not sandboxed (it must reach the socket and
  start the agent). Bundle id: `io.github.spa5k.orlum`.
- **D14: System Settings as the reference.** `NavigationSplitView`; a sidebar with the search field on top and rows that
  carry a coloured rounded-square icon; detail pages that are grouped forms (`Form` with `.formStyle(.grouped)`) with the
  label on the left and the control on the right; a header block (large icon, name, one line of description) at the top
  of a page; sub-pages opened by a chevron row inside a `NavigationStack`; back and forward in the toolbar. System colours,
  system accent, system fonts and SF Symbols only, so light, dark, increased contrast and the user's accent just work.
- **D15: Devices are sidebar rows.** System Settings lists connected things (AirPods, a second display) directly in its
  sidebar. Sidebar: Overview; a Devices section with one row per device; Lighting, Profiles; General, Service & Diagnostics,
  About. This replaces the Windows app's separate Devices list page.
- **D16: Controls come from the daemon's descriptors.** Effect settings are built from `ParamSpec`, device settings from
  `PropertySpec` grouped by `group`, with the app's own words for the well-known ids (ported from `EffectWords`,
  `DeviceWording` and `ReadingWords` in the Windows app) and the daemon's labels for the rest. A choice applies at once;
  colour and slider drags are sent at a bounded rate and the last value is always sent.
- **D17: Starting the daemon from the app.** With no daemon, the detail area shows what is wrong and one button, "Turn On
  Orlum", which runs the bundled `orlumd install` (or `orlumd start` when the agent exists). When the agent's plist names
  another `orlumd` than the app's own (the app was moved), it runs `orlumd install --force` instead. No password is asked.
  The app retries with backoff and reloads when the connection returns.
- **D18: Menu bar item** (`MenuBarExtra`): profiles, all lights on/off, Open Orlum, Quit. "Open at login" uses
  `SMAppService.mainApp`.

## Risks

- **No HID hardware was attached to the development Mac.** HID on macOS is checked by unit tests on recorded IORegistry data
  and by enumeration on the live machine, not by lighting a real device. Network and virtual devices are tested live.
- **Input Monitoring.** A device whose lighting goes through its keyboard or mouse collection needs the user to allow
  `orlumd` in System Settings. With ad hoc signing the grant is tied to the binary's hash and is lost on every rebuild.
- **Two logged-in users** each run a daemon with a lock in their own folder, so both could drive the same USB device.
- **One macOS HID handle is a whole USB interface.** Windows gives a handle per top-level collection; macOS gives one per
  interface, so a driver that opened a vendor collection also receives the input reports of its sibling collections. The
  drivers filter by report id, but none was run against hardware on a Mac.
- **A home folder on a network share** may refuse the lock or the socket. The daemon then fails to start with a clear
  error; moving both to a local per-user folder is a later change.
- **A startup failure under launchd is retried about every 10 s** (`KeepAlive`), for example while `orlum --standalone`
  holds the hardware. It ends when the cause ends.
- **Sleep detection by clock jump** can fire after a large manual clock change. The cost is one extra reapply.
- **The socket's folder is user-private, not machine-wide**, so a daemon of another user is never found. That is intended.
