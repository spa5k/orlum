# Spec Delta

## Purpose

Lets Lightsmith drive lighting controllers on the local network, starting with WLED. It
covers discovery, introspection, low-latency realtime streaming, and clean behavior when
a device comes and goes, without permanently changing the controller's own settings.

## ADDED Requirements

### Requirement: WLED discovery via mDNS
When the `wled` bus is enabled (`[buses] wled`, default true) and `[wled] discovery` is
true in config.toml (the default), the daemon SHALL browse
for `_wled._tcp` services on the local network continuously, in the background. Each
resolved service SHALL be probed through the WLED JSON API and published as a device.
Discovery SHALL NOT delay IPC startup or other buses.

#### Scenario: WLED controller on the LAN
- **WHEN** a WLED controller announces `_wled._tcp` and its JSON API answers
- **THEN** a device with bus `net`, kind `led_strip` and the controller's WLED name is published with `device.added`

#### Scenario: Discovery disabled
- **WHEN** `[wled] discovery = false`
- **THEN** no mDNS traffic is sent, and only manually configured hosts are used

#### Scenario: mDNS answer that is not WLED
- **WHEN** a host announces `_wled._tcp` but `/json/info` fails or does not identify WLED
- **THEN** no device is published and a debug log line records the host

#### Scenario: Discovery from the service
- **WHEN** the daemon runs as the LocalSystem service in session 0 with the mDNS firewall rule installed, and a WLED controller is powered on
- **THEN** the controller is published within about 10 seconds, with no prompt shown to any user

### Requirement: mDNS firewall rule
`lightsmithd install` SHALL add one inbound Windows Firewall rule named "Lightsmith
(mDNS)" for the installed `%ProgramFiles%\Lightsmith\lightsmithd.exe`, limited to UDP
local port 5353, remote scope local subnet, and the private and domain profiles. `lightsmithd uninstall` SHALL remove
it. Without the rule, discovery SHALL still find controllers through active mDNS
queries, and manual hosts SHALL work unchanged.

#### Scenario: Install adds the rule
- **WHEN** `lightsmithd install` runs from an elevated prompt
- **THEN** exactly one firewall rule named "Lightsmith (mDNS)" exists afterwards with the scope above, even if a stale rule of that name was left behind earlier

#### Scenario: Uninstall removes the rule
- **WHEN** `lightsmithd uninstall` runs from an elevated prompt
- **THEN** the "Lightsmith (mDNS)" rule no longer exists

#### Scenario: Rule missing
- **WHEN** the rule has been deleted and a WLED controller is on the LAN
- **THEN** the controller is still discovered through a query response, and a debug log line notes that passive announcements may be blocked

### Requirement: Manually configured WLED hosts
The daemon SHALL accept WLED controllers listed in config.toml as `[[wled.device]]`
entries with a required `host` (an IP or hostname) and an optional `name`. Each manual
entry SHALL be published as a device even when it is unreachable.

#### Scenario: Manual host reachable
- **WHEN** config.toml has `[[wled.device]] host = "192.168.1.50"` and the controller answers
- **THEN** the device is published with status `ok`

#### Scenario: Manual host unreachable at startup
- **WHEN** the configured host does not answer within the 2-second HTTP timeout
- **THEN** the device is published with status `offline` and hint "WLED at 192.168.1.50 is not reachable; check power and network"
- **AND** daemon startup and other devices are not delayed

#### Scenario: Same controller discovered and configured
- **WHEN** an mDNS-discovered controller has the same MAC address as a reachable manual entry
- **THEN** only one device is published, under the manual entry's id

### Requirement: WLED device identity
WLED device ids SHALL follow the shared device-id format as `net:0000:0000:<discriminator>`:
- for a discovered controller, `net:0000:0000:<mac12>`, the MAC address as 12 lowercase
  hex digits;
- for a manual entry, `net:0000:0000:h<hash>`, where `<hash>` is the core discriminator
  hash of the configured host string in lowercase.

These ids stay stable across IP changes for discovered devices, and across reachability
for manual ones.

#### Scenario: DHCP address change
- **WHEN** a discovered controller with MAC `a8:03:2a:11:22:33` comes back with a new IP address
- **THEN** its id stays `net:0000:0000:a8032a112233` and its desired state is reapplied

#### Scenario: Manual id before first contact
- **WHEN** config.toml lists `[[wled.device]] host = "Desk-Strip.local"` and the host has never answered
- **THEN** the device is listed as `net:0000:0000:h<hash>`, with `<hash>` the core hash of `desk-strip.local`, and the id is the same after the host first answers

### Requirement: WLED introspection
On acquire, the driver SHALL read `/json/info` and `/json/state`. It publishes one linear
zone per WLED segment, using the segment name or `Segment <id>` and the segment's LED
range. It publishes a single zone `Strip` when there are no segments, or when segments
overlap. RGBW controllers are published as RGBW-capable.

#### Scenario: Two segments
- **WHEN** WLED reports 150 LEDs with segment 0 named "Desk" covering 0..90 and segment 1 covering 90..150
- **THEN** the device has zones "Desk" (90 LEDs) and "Segment 1" (60 LEDs), in strip order

#### Scenario: LED count changed on the controller
- **WHEN** a later acquire finds a different LED count or segment layout than before
- **THEN** the zones are updated and a `device.changed` notification is emitted

### Requirement: DDP realtime streaming
The WLED driver SHALL send frames as DDP packets to UDP port 4048. It uses RGB (or RGBW)
8-bit data, sends at most 480 RGB pixels (1440 bytes) per packet, increments the
sequence number, and sets the push flag only on the last packet of a frame. LEDs outside
every zone are sent as black.

#### Scenario: Strip longer than one packet
- **WHEN** a 600-LED RGB frame is written
- **THEN** two DDP packets are sent: offset 0 with 1440 bytes and no push flag, then offset 1440 with 360 bytes and the push flag

### Requirement: WLED realtime keepalive
While a WLED device has a non-Off source, its worker SHALL resend the latest frame at a
keepalive interval of 1 s. This is shorter than WLED's default 2.5 s realtime timeout,
so WLED does not fall back to its own effect even when the frame does not change.

#### Scenario: Static color held for minutes
- **WHEN** `lightsmith color <wled-id> red` is applied and nothing changes for 5 minutes
- **THEN** the strip stays red the whole time, because the frame is resent about every second

### Requirement: WLED state restore on release
On acquire, the driver SHALL record WLED's `on` and `bri` values. It turns the
controller on, at brightness 255, only if they differ. On release (source becomes Off,
the device is disabled, or the daemon shuts down) it SHALL stop streaming, exit realtime
mode, and restore exactly the values it changed.

#### Scenario: Daemon shuts down
- **WHEN** the daemon exits cleanly while streaming to a WLED controller that was originally on, at brightness 128, running its own preset
- **THEN** streaming stops, WLED is told to leave realtime mode, `bri` is set back to 128, and WLED resumes its own preset

#### Scenario: Daemon crashes
- **WHEN** the daemon is killed while streaming
- **THEN** WLED returns to its own effect by itself after its realtime timeout
- **AND** any `on` or `bri` value Lightsmith changed stays changed, a documented limitation, until Lightsmith next acquires and releases the device

### Requirement: WLED offline handling
While streaming, the driver SHALL health-check a WLED device every 10 s with
`/json/info`. It SHALL mark the device `offline` after 3 failed health checks in a row,
or immediately when the network reports it unreachable. It keeps the device listed and its
desired state stored, stops sending frames, and probes again with backoff from 2 s to
60 s. When the device answers again, it re-acquires it and reapplies the state.

#### Scenario: WLED unreachable while streaming
- **WHEN** the controller loses power while an effect is streaming to it
- **THEN** within about 30 seconds the device's status becomes `offline`, and `device.error` (code `device_io`) and `device.changed` notifications are emitted
- **AND** no further DDP frames are sent until a probe succeeds
- **AND** other devices keep their frame rate

#### Scenario: WLED comes back
- **WHEN** the controller answers a probe again
- **THEN** the status returns to `ok`, a `device.changed` notification is emitted, introspection runs again, and the stored desired state is streamed

#### Scenario: Command to an offline WLED
- **WHEN** a client sets a color on an offline WLED device
- **THEN** the desired state is stored and applied when the device comes back, and the device's outcome in the result is `deferred` while its status is `offline`

#### Scenario: Invalid manual host
- **WHEN** config.toml has a `[[wled.device]]` entry with an empty `host`
- **THEN** the daemon still starts, a `config_invalid` warning naming the entry appears in `daemon.status`, that entry is skipped, and the other entries are still used
