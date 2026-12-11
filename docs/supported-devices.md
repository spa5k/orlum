# Supported Devices

> Note: This list is currently hand-written for the MVP. It will be generated from the driver detector tables once vendor-specific HID drivers are added.

## Summary

| Bus | Driver | Devices matched | Direct | Hardware modes | RGBW | Verification |
| --- | --- | --- | --- | --- | --- | --- |
| `virtual` | `virtual` | Opt-in demo devices (disabled by default) | Yes | Yes | Strip optional | Automated tests |
| `hid` | `lamparray` | Generic HID Usage Page `0x59` (LampArray) | Yes | No | No | Compile & golden-tested only (no hardware test yet) |
| `net` | `wled` | WLED controllers (DDP over UDP `4048`) | Yes | No | Yes (auto-detected) | Unit & fake-controller tested (no ESP32 hardware test yet) |

## Virtual devices (`virtual` bus)

Virtual devices are **disabled by default** so production installs only show real hardware. Enable them for local development or testing in one of three ways:

- Foreground daemon: `lightsmithd run --virtual`
- Standalone CLI: `lightsmith --standalone --virtual devices`
- `config.toml`:
  ```toml
  [virtual]
  enabled = true
  ```

By default, enabling the virtual bus creates 7 devices:

- `virtual:0000:0001:strip0` — Virtual LED Strip (`led_strip`, 60 LEDs, resizable `1..=300`)
- `virtual:0000:0002:kbd0` — Virtual Keyboard (`keyboard`, 104-key ANSI matrix)
- `virtual:0000:0003:dimm0`..`dimm3` — 4× Virtual DRAM (`dram`, 8 LEDs each)
- `virtual:0000:0004:mouse0` — Virtual Mouse (`mouse`, 1 LED `Logo` zone)

## Generic HID LampArray (`hid` bus)

The `lamparray` driver claims any HID device exposing a **HID Usage Page `0x59` (Lighting and Illumination), Usage `0x01` (LampArray)** top-level collection that is not claimed earlier by a vendor-specific detector.

- Reads `LampArrayAttributes` and per-lamp attributes, excludes non-programmable lamps, maps `LampArrayKind` to Lightsmith's device kind, and exposes all programmable lamps as a `Lamps` zone with normalized 2D coordinates.
- Switches `AutonomousMode` off on acquire and back on when released (close, unplug, or daemon shutdown).
- Writes frames using `LampMultiUpdate` (or `LampRangeUpdate` when all lamps share level counts and the frame is uniform).
- **Current status:** Always driven when matched. **Compile-verified and golden-packet tested only — not yet tested on physical LampArray hardware** (no `0x59` device was attached to the development machine; see [docs/hardware-inventory.md](hardware-inventory.md)).

### Windows Dynamic Lighting interplay

When Windows Dynamic Lighting is enabled for the active console user, Windows may compete with Lightsmith for LampArray devices:

- `lightsmithd` reads the active console user's Dynamic Lighting state (`HKEY_USERS\<SID>\Software\Microsoft\Lighting`) and watches for changes without polling.
- `lightsmith devices` adds a `dynamic_lighting_enabled` warning and `diagnostics.conflicts` reports `dynamic_lighting.state = "enabled"` with affected LampArray device ids.
- `lightsmith fix dynamic-lighting --yes` is provided to turn off Dynamic Lighting for the current user account without elevation or the daemon. In the current build (pending the registry verification spike), it writes nothing, prints the exact manual steps (`Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my devices'`), and exits `8` (`unsupported`).

## WLED network controllers (`net` bus)

The `wled` driver controls ESP8266/ESP32 devices running WLED over the local network:

- **Streaming:** Sends frames using **DDP over UDP port `4048`** (8-bit RGB or RGBW, up to 480 RGB pixels / 1440 bytes per packet, push flag on the final packet of each frame). Resends the latest frame every `1 s` (configurable per manual device via `keepalive_ms`) to stay inside WLED's 2.5 s realtime timeout.
- **Introspection & lifecycle:** Queries `/json/info`, `/json/state`, and `/json/cfg` over HTTP (2 s timeout). Maps non-overlapping WLED segments to zones (or a single `Strip` zone if there are none or they overlap). Records original `on`/`bri` on acquire, exits realtime mode (`{"live":false}`) and restores changed fields on clean release.
- **Offline handling:** Health-checks `/json/info` every `10 s`, marks a controller `offline` after 3 consecutive failures (or an immediate unreachable send error), pauses streaming, and retries with backoff until it returns. Commands sent while `offline` are recorded and return outcome `deferred`.
- **WLED prerequisite:** **Sync Interfaces → Realtime → Receive UDP realtime** must be enabled in WLED's settings; otherwise acquiring the controller fails with a hint pointing to that option.

### mDNS discovery, firewall rule, and query-only fallback

- Enabled by default (`[buses] wled = true`, `[wled] discovery = true`). Browses `_wled._tcp.local.` in the background without blocking startup.
- Discovered controllers receive stable MAC-based ids (`net:0000:0000:<mac12>`), so DHCP IP address changes do not change the device id.
- **`Lightsmith (mDNS)` firewall rule:** `lightsmithd install` creates one inbound Windows Firewall rule named **`Lightsmith (mDNS)`** scoped to `%ProgramFiles%\Lightsmith\lightsmithd.exe`, UDP local port `5353`, remote scope `LocalSubnet`, on Private and Domain profiles. `lightsmithd uninstall` removes it.
- **Fallback without the rule:** If the firewall rule is deleted or blocked, passive mDNS announcements from WLED devices may be dropped, but Lightsmith still finds controllers through active mDNS queries (and manually configured hosts are completely unaffected).

### Manual WLED hosts

You can configure WLED hosts explicitly in `config.toml` (works even with `discovery = false` or across subnets where mDNS does not reach):

```toml
[wled]
discovery = true

[[wled.device]]
host = "192.168.1.50"
name = "Desk Strip"      # optional
keepalive_ms = 1000      # optional (default 1000)
```

Manual entries receive deterministic ids (`net:0000:0000:h<hash>` derived from the lowercased host string), are published immediately as `offline` if unreachable at startup, and are deduplicated against mDNS discoveries by MAC address (keeping the manual entry's id).

## Vendor-specific HID drivers

No vendor-specific HID drivers are included yet. Vendor detectors sit ahead of the generic LampArray detector in `HID_DETECTORS` and are only shipped once they pass golden-packet tests, a physical hardware checklist, and Lightsmith's `GPL-2.0-or-later` provenance rule. See [docs/hardware-inventory.md](hardware-inventory.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

## Operational notes

### `busy` devices held by vendor software

If another RGB application holds a HID lighting interface exclusively, Lightsmith still lists the device with status `busy` (or `access_denied` if Windows refuses access) and attaches a hint naming any detected conflicting software (Corsair iCUE, ASUS Armoury Crate, SignalRGB, OpenRGB, MSI Center / Mystic Light, Logitech G HUB, Razer Synapse, NZXT CAM, Lian Li L-Connect).

- Commands targeting a `busy` device record the desired state and return outcome `deferred` (exit `0`). Lightsmith retries opening with backoff and applies the desired state automatically once the competing software exits.
- Commands targeting an `access_denied` device report outcome `failed` with code `permission_denied`.

### Serial-less HID device IDs

HID device ids use the format `hid:<vid4>:<pid4>:<discriminator>` (lowercase hex VID/PID). Lightsmith selects the discriminator from the first usable identifier in order:

1. **USB serial number** (empty, whitespace-only, and all-zero serials are ignored; serials with unsafe characters are hashed to 12 hex digits).
2. **Windows device Container ID** (ignored if it equals the shared "this computer" container used by internal motherboard devices).
3. **USB port chain** (`DEVPKEY_Device_LocationPaths`, hashed to 12 hex digits).

If two identical devices would still collide (for example identical vendor dummy serials), `#2`, `#3`, … suffixes are appended in location-path order. For serial-less devices that fall back to the USB port chain, plugging the device into a different USB port changes its device id (and saved profiles targeting the old id will list it as `absent`).
