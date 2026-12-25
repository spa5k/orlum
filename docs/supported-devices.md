# Supported Devices

> Note: The summary below is hand-written. The list of devices covered by protocol packs is generated: see [supported-devices-packs.md](supported-devices-packs.md).

## Summary

| Bus | Driver | Devices matched | Direct | Hardware modes | RGBW | Properties | Verification |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `virtual` | `virtual` | Opt-in demo devices (disabled by default) | Yes | Yes | Strip optional | Mouse, headset, PC (synthetic) | Automated tests |
| `hid` | `msi_mysticlight` | MSI Mystic Light motherboard controller `0db0:0076` (761 protocol variant) | Yes (per-LED) | No | No | — | Smoke-tested on MAG X870E TOMAHAWK WIFI; 60 LEDs per header by default, change with `orlum zone resize` |
| `hid` | `lamparray` | Generic HID Usage Page `0x59` (LampArray) | Yes | No | No | — | Compile & golden-tested only (no hardware test yet) |
| `net` | `wled` | WLED controllers (DDP over UDP `4048`) | Yes | No | Yes (auto-detected) | — | Unit & fake-controller tested (no ESP32 hardware test yet) |
| `os` | `host` | This PC (Windows): processor and memory load | — | — | — | `load.cpu`, `load.memory` (read-only) | Verified as a user on the owner's PC |
| `os` | `nvml` | NVIDIA GPUs through the driver's `nvml.dll` | — | — | — | `temp.gpu`, `load.gpu`, `load.gpu_memory`, `fan.<n>.duty`, `fan.<n>.rpm` (read-only) | Verified as a user on the owner's PC; service (LocalSystem) check pending |
| `hid` | protocol packs (one driver per pack) | See [supported-devices-packs.md](supported-devices-packs.md) | Per pack | Per pack | No | Per pack (battery and similar, read-only) | **Experimental**: golden-byte tested only, no hardware test |
| `hid` | `qmk_via` | Any keyboard exposing the VIA raw HID interface (usage page `0xFF60`, usage `0x61`), VIA protocol 9 and later with RGB matrix or rgblight | One colour for the whole keyboard | No | No | — | **Experimental**: golden-byte tested only |
| `hid` | `logitech_hidpp` | Logitech (`046d`) devices that speak HID++ 2.0 with colour LED zones (`0x8070`/`0x8071`), a battery or settings: G and MX mice, keyboards, headsets | One colour per LED zone | No | No | `battery.*`, pointer speed, polling rate, lift-off, wheel, click feel (Superstrike), sidetone, equalizer, sleep, brightness, Fn and lock keys: [what the device has](protocols/logitech.md#settings) | **Experimental**: golden-byte tested only |
| `openrgb` | `openrgb` | Every controller an OpenRGB SDK server exposes (off unless `[openrgb] enabled = true`) | Yes (per-LED) | No | No | — | **Experimental**: tested against an in-process fake server only |
| `net` | `govee` | Govee lights with "LAN Control" switched on in the Govee Home app | One colour per light | No | No | — | **Experimental**: loopback tested only |
| `net` | `elgato` | Elgato Key Light family and Light Strip (HTTP port 9123) | One colour per light (Key Lights: brightness and colour temperature) | No | No | — | **Experimental**: fake-HTTP tested only |
| `net` | `nanoleaf` | Nanoleaf panels (OpenAPI, needs a pairing token) | One colour per panel | No | No | — | **Experimental**: fake-server tested only |
| `os` | `nvapi_illum` | NVIDIA GPUs with illumination zones, through the driver's `nvapi64.dll` (mostly Founders Edition cards) | One colour per zone, added to the GPU's `os:` device | No | RGBW zones written with W = 0 | Board partner as `model` | **Experimental**: struct layouts unit-tested, never run against a GPU |
| `os` | `gigabyte_gpu` | Gigabyte graphics cards with RGB Fusion 2 at I2C address `0x75` (NVIDIA through `nvapi64.dll`, Radeon through ADLX); unknown Gigabyte subsystem ids get the all-zones layout | One colour per zone | Yes | No | — | **Experimental**: golden-byte tested only. Detection is a PCI id match plus one I2C read |
| `os` | `adlx` | AMD GPUs through the driver's `amdadlx64.dll` (`[sensors] adlx`, default on) | — | — | — | Name and board partner as `model` | Enumeration run once on the owner's PC (integrated GPU); no lighting of its own |
| `os` | `sapphire_nitro_glow` | Sapphire Nitro+ Radeon cards (Nitro Glow V1 at `0x55`, V3 at `0x28`) through ADLX I2C | One colour for the card | Yes | No | — | **Experimental**: golden-byte tested only |
| `smbus` | `ene_smbus`, `tforce_xtreem_dram`, `kingston_fury_dram`, `corsair_vengeance_dram` | Memory modules and ASUS Aura motherboard controllers on the chipset SMBus, through PawnIO (off unless `[smbus] enabled = true`) | Per-LED where the controller has it | Yes | No | — | **Experimental**: fake-bus tested only. See "SMBus lighting" below |
| `net` | `hue` | Philips Hue bridges (off unless `[hue] enabled = true`): lights over the local REST API, entertainment areas over the Entertainment API | One colour per light; per-channel streaming for entertainment areas | No | No | — | **Experimental**: fake-bridge and loopback DTLS tested only |
| `hid` | `corsair_bragi`, `corsair_legacy` | Corsair keyboards, mice and mousepads: the current "Bragi" protocol (42 ids) and the older K/M-series protocol with the K55 RGB PRO XT (36 ids) | Yes (per-LED; keyboards as one `Keys` zone) | No | No | — | **Experimental**: golden-byte tested only. Returns the device to hardware mode on close |
| `hid` | `corsair_commander_core`, `corsair_icue_link` | Corsair Commander Core / Core XT / ST (7 ids) and the iCUE LINK System Hub with 34 child device types | Yes (per-LED, one zone per port or child) | No | No | — | **Experimental**: golden-byte tested only. Lighting only: no fan or pump command is sent |
| `hid` | `corsair_hydro_platinum` | Corsair Hydro Platinum, Pro XT and Elite RGB coolers (13 ids) | Yes (pump and fan LEDs) | No | No | — | **Experimental**: golden-byte tested only. Lighting only: the cooling command is never sent |
| `hid` | `msi_mysticlight_legacy` | Older MSI boards whose Mystic Light controller uses the 112, 162 or 185 byte report (109 board ids under `1462`, and `0db0:0076` controllers without the interface the verified driver uses) | One colour per zone | No | No | — | **Experimental**: golden-byte tested only. Never saves to the board. The verified `msi_mysticlight` driver is unchanged |
| `net` | `lifx`, `wiz`, `yeelight`, `kasa`, `twinkly` | LAN lights (see [LAN lights](#lan-lights-net-bus)) | One colour per light; LIFX strips and tiles and Twinkly per-LED | No | Twinkly RGBW | — | **Experimental**: loopback tested only |
| `sdk` | `sdk_icue`, `sdk_chroma`, `sdk_logitech`, `sdk_gamesense`, `sdk_aura`, `sdk_mysticlight` | Devices of a running vendor app, through its SDK (see [Vendor SDK bridges](#vendor-sdk-bridges-sdk-bus)) | Yes | No | No | — | **Experimental**: tested against fakes only, never against the vendor software |
| `hid` | `by_relay_keyboard` | Keyboards behind the Compx 2.4 GHz receiver `3554:fa09` with the 20-byte report `0x13` (Aula F75 and its family) | Per-key on the Aula F75; other models battery only | No | No | `battery.level`, `battery.charging` (read-only) | **Verified** on the owner's Aula F75 (2026-12-13): model `0xcd`, battery and per-key live lighting. On by default; other models on this receiver are battery only |
| `hid` | `rongyuan_keyboard` | Akko, MonsGeek, Attack Shark, Epomaker and other keyboards of the Rongyuan OEM family that expose the vendor collection `ffff:0002` (126 USB ids; see [protocols/rongyuan.md](protocols/rongyuan.md)) | No | Yes (16 modes, colour, speed, brightness) | No | `battery.level`, `battery.charging` on four ids (read-only) | **Experimental**: golden-byte tested only. The board is identified by a query before anything else is sent |

## Experimental drivers

A driver is **verified** when someone has confirmed it on real hardware, and **experimental**
when it was written from protocol notes only. Both are on: plug a device in and Orlum drives
it. A device with an experimental driver is marked **Experimental** in the app and in
`orlum devices`. Where two drivers know the same device, the verified one gets it.

If an experimental driver misbehaves, switch it off: in the app with **Experimental support** on
the device's page, or from an elevated terminal. That works at once, without a restart; the
device stays in the list, so you can switch it on again:

```sh
orlum driver disable razer_chroma_ext
orlum driver enable razer_chroma_ext
```

The choice is saved in `config.toml`. You can also edit it there and restart Orlum:

```toml
[drivers]
# disable = ["razer_chroma_ext"]  # never use these drivers (verified ones too)
# experimental = false     # only verified drivers, and the ones named in `enable`
# enable = ["aula_sc900"]  # use these, also before a verified driver for the same device
# user_packs = false       # do not load your own packs from <data root>\protocols\*.toml
```

Things to know:

- Close the vendor's own software while Orlum drives the device.
- Orlum never sends save-to-flash, firmware or profile-store commands, so a wrong lighting
  packet is normally ignored by the device or fixed by replugging it. This is still untested
  code talking to your hardware, at your own risk.
- AMD graphics cards are off in the Windows service, because AMD's library crashes it. To try
  it anyway: `orlum driver enable adlx`. See [protocols/amd-adlx.md](protocols/amd-adlx.md).
- The Corsair Commander Core, iCUE LINK hub and Hydro Platinum drivers talk to the controller
  that also runs fans and the pump. They send lighting only, never a fan or pump speed, but the two
  hubs switch to software mode while Orlum lights them. Watch your temperatures the first time,
  or switch off `corsair_commander_core`, `corsair_icue_link` or `corsair_hydro_platinum`.
- If it works, or does not, please report it (`docs/device-support/README.md`), so the driver
  can be promoted to verified or fixed.

Sources that search your network or need another program have a switch of their own, off by
default:

```toml
[openrgb]            # devices of a running OpenRGB SDK server
enabled = true
host = "127.0.0.1"
port = 6742

[govee]              # also [elgato] and [nanoleaf]
enabled = true
# [[nanoleaf.device]]
# host = "192.168.1.50"
# token = "<pairing token>"

[sensors]
nvapi = true         # default; NVIDIA illumination and Gigabyte cards
```

### SMBus lighting

Memory modules and some motherboard lights sit on the chipset SMBus next to the SPD chips of
the memory, where a wrong write can damage a module. Orlum therefore:

- needs [PawnIO](https://pawnio.eu) installed by you, and the module files `SmbusPIIX4.bin`
  and `SmbusI801.bin` from PawnIO.Modules release 0.2.12 in `<data root>\pawnio\` (other
  builds are refused). Without them the bus reports `pawnio_missing` or
  `pawnio_modules_missing` with a hint and does nothing. Orlum never installs PawnIO;
- scans with reads only, at the addresses known for lighting controllers, and never writes
  to SPD or paging addresses, nor to DDR5 module ranges unless the machine is positively DDR4;
- does nothing until you set `[smbus] enabled = true`; then its drivers light what they know
  (`orlum driver disable ene_smbus` keeps one away);
- refuses to write while another lighting or SMBus tool is running.

```toml
[smbus]
enabled = true          # off by default
# allow_remap = false   # let ene_smbus give each module its own address (DDR4 only)
# piix4_aux_port = false

[hue]
enabled = true
# [[hue.bridge]]
# host = "192.168.1.20"
```

Pair a Hue bridge with `orlum hue pair` (press the link button when asked). The key is
kept in `<data root>\hue\` and is never logged.

How packs are written: [protocol-packs.md](protocol-packs.md). What is known about each brand,
including devices that have no driver yet: the brand notes in [protocols/](protocols/).

## Vendor SDK bridges (`sdk` bus)

A bridge drives devices through the vendor's own app. Use one when Orlum has no native
driver for a device, or when the native driver does not work for you. The Orlum service
cannot load vendor SDKs (they need a signed-in Windows session), so a small user program, the
bridge host, does it: run `orlum bridge run`, or `orlum bridge autostart enable` once.
See [cli.md](cli.md#sdk-bridges) for the steps.

**None of the bridges has been tested against the vendor software yet.** All are experimental.
They start with the bridge host; `orlum driver disable <driver>` keeps one out.

| Driver | Vendor app that must be running | Extra setup | Devices you get |
| --- | --- | --- | --- |
| `sdk_icue` | Corsair iCUE 4.31 or later, not as administrator, with its SDK switch on | `[bridges.icue] library` must name `iCUESDK.x64_2019.dll` from Corsair's SDK download (Orlum may not ship it) | One device per Corsair device iCUE lists, per-LED |
| `sdk_chroma` | Razer Synapse with Chroma apps allowed | — | One device per Chroma class: `keyboard` (6×22), `mouse` (9×7), `mousepad`, `headset`, `keypad`, `chromalink`. A class is listed even when no such hardware is connected |
| `sdk_logitech` | Logitech G HUB with "allow programs to control lighting" on | — | `perkey-keyboard` (6×21) and zone devices for keyboard, mouse, mousemat, headset and speaker |
| `sdk_gamesense` | SteelSeries GG (Engine) | — | One device per GameSense device type: per-key keyboard (6×22), `mouse`, `headset`, and `rgb-N-zone` types |
| `sdk_aura` | ASUS Armoury Crate with the Aura lighting service | — | One device per Aura device, per-LED |
| `sdk_mysticlight` | MSI Center with Mystic Light | `[bridges.mysticlight] library` must name `MysticLight_SDK_x64.dll`; the host must run as administrator with `orlum bridge run --allow-elevated` | One device per MSI device type, one colour per LED area |

Chroma, GameSense and Logitech address "the keyboard" or "the mouse", not one device. With two
Razer keyboards, both show the same colours.

There is no Wooting bridge: the Wooting SDK talks to the keyboard directly, without a vendor
app, so Wooting keyboards are covered by protocol packs (`wooting_rgb_frame`, `wooting_rgb`).

### How ownership works

A device is never driven by a native driver and a bridge at the same time.

- By default (`prefer = "native"`) a bridge device is hidden while an enabled native driver
  claims a device of the same brand and kind. A native driver that is switched off does not
  count.
- `[bridges.<name>] prefer = "bridge"` turns it around: while the bridge is healthy, the
  brand's native USB devices are released; they return about 30 s after the bridge is lost.
- `skip` and `include` (name patterns with `*`) hide or select single bridge devices.
- When the bridge host or the vendor app stops, bridge devices go `offline` with a hint and
  come back, with their last state, when it returns.

## LAN lights (`net` bus)

Five more families of network lights, each with its own section in `config.toml` and its own
experimental driver of the same name:

```toml
[lifx]                 # also: [wiz], [yeelight], [kasa], [twinkly]
enabled = true
discovery = true       # default; false: only the hosts listed below
[[lifx.device]]
host = "192.168.1.40"
name = "Desk lamp"     # optional
```

Nothing is sent on the network for a section that is not enabled.

| Driver | Lights | Notes |
| --- | --- | --- |
| `lifx` | LIFX bulbs, strips and tiles (UDP 56700) | Strips: one LED per zone. Tiles of up to 64 pixels as a grid; larger ones as one colour |
| `wiz` | WiZ bulbs (UDP 38899) | One colour and brightness; white channels are not used |
| `yeelight` | Yeelight bulbs (TCP 55443) | Needs "LAN Control" switched on in the Yeelight app. Uses music mode when the bulb accepts it; otherwise one colour change per second |
| `kasa` | TP-Link Kasa colour bulbs and light strips (TCP 9999) | One colour. Newer firmware (KLAP) and Tapo devices need a TP-Link account and are reported `unsupported` |
| `twinkly` | Twinkly strings (HTTP and UDP 7777) | Per-LED, RGB and RGBW |

## Sensors (`os` bus)

Read-only devices for readings that come from Windows rather than a lighting controller. They
have no lights, take no lighting requests and never write anything.

- `os:0000:0000:host` — **This PC** (kind `system`): processor load (from `GetSystemTimes`) and
  memory load (`GlobalMemoryStatusEx`). The name, vendor and BIOS version come from the
  registry's BIOS description.
- `os:10de:<pid4>:gpu<n>` — one per **NVIDIA GPU** (kind `gpu`), read through the NVIDIA
  driver's own `nvml.dll`, loaded at run time from `System32` only. Orlum ships no NVIDIA
  binary. Without the NVIDIA driver nothing is published and an info line is logged. Only the
  readings that work when the GPU is opened are published; fan readings are absent on GPUs
  without fans or without NVML fan support. Three failed reads in a row set the device status to
  `error`; the next good read clears it.

Turn the bus off, or keep only the host device, in `config.toml`:

```toml
[sensors]
enabled = true   # false: no os devices
nvml = true      # false: no GPU devices
interval_ms = 2000
```

A `ORLUM_INSTANCE` test run scans the `os` bus only when `[sensors] enabled = true` is set
explicitly.

## USB microphones (Windows app only)

The Windows app lists USB microphones, with a page to mute them, set their volume and test them. It needs no driver: mute and volume are the standard Windows controls, so the page and Windows Settings always show the same.

- The service and the command line don't know these microphones. Their volume belongs to the signed-in user's Windows session, and the service runs outside of it.
- Not listed: the motherboard's own microphone and line-in sockets, "Stereo Mix", virtual microphones (voice changers), and the microphone of a device that has a page already, such as a headset.
- Checked on real hardware with a Razer Seiren V3 Mini (`1532:056a`): it has no lighting to control, only a red and green mute light.
- Many microphones have a mute button that works inside the microphone, and Windows isn't told. The app can show that mute for the Seiren V3 Mini, from the first tap after the app started or the microphone was plugged in. For other microphones the page says that it can't see it.

## Virtual devices (`virtual` bus)

Virtual devices are **disabled by default** so production installs only show real hardware. Enable them for local development or testing in one of three ways:

- Foreground daemon: `orlumd run --virtual`
- Standalone CLI: `orlum --standalone --virtual devices`
- `config.toml`:
  ```toml
  [virtual]
  enabled = true
  ```

By default, enabling the virtual bus creates 9 devices:

- `virtual:0000:0001:strip0` — Virtual LED Strip (`led_strip`, 60 LEDs, resizable `1..=300`)
- `virtual:0000:0002:kbd0` — Virtual Keyboard (`keyboard`, 104-key ANSI matrix)
- `virtual:0000:0003:dimm0`..`dimm3` — 4× Virtual DRAM (`dram`, 8 LEDs each)
- `virtual:0000:0004:mouse0` — Virtual Mouse (`mouse`, 1 LED `Logo` zone; battery, connection, DPI, polling rate, five button mappings, sleep timer)
- `virtual:0000:0005:headset0` — Virtual Headset (`headset`, 2-LED `Ear cups` zone; battery, connection, sidetone, 10-band equalizer, microphone level/mute/monitor, sleep timer)
- `virtual:0000:0006:system0` — Virtual PC (`system`, no lights; slowly varying processor/graphics temperatures, loads and two fans)

The virtual devices keep written property values in memory and record each write.

## MSI Mystic Light (`hid` bus)

The `msi_mysticlight` driver claims VID `0x0DB0` / PID `0x0076` on its vendor collection (usage page `0xFF00` usage `0x01`, or `0x0001`/`0x00`) and opens nothing else. It is ported from OpenRGB (`GPL-2.0-or-later` files, see [hardware-inventory.md](hardware-inventory.md)).

- **Variant:** chosen from the report descriptor. Only the 761 variant (feature `0x50` setup 290 bytes, `0x51` per-LED 727 bytes) is driven. Legacy 112/162/185-byte controllers (report `0x52`) and unknown layouts are published as `unsupported` with a hint; nothing is written.
- **Board config:** from `HKLM\HARDWARE\DESCRIPTION\System\BIOS\BaseBoardProduct`, matched against the upstream 761 board table. Unknown boards, and boards with an IO Shield (JPIPE 1) zone, are published as `unsupported` with the board name in the hint.
- **Zones:** `JAF`, `JARGB 1`, `JARGB 2`, `JARGB 3`: linear, resizable `0..=240`, **60 LEDs each by default** (see [Default LED counts](#default-led-counts)). Set the real count with `orlum zone resize`.
- **Modes:** `Direct` only (per-LED). The 761 protocol has no hardware effects upstream.
- **Safety:** opening is read-only. Writes are built from the setup report read at open (only the header rows' direct-mode bytes and LED counts change; the trailing presumed save byte is forced to 0), sent only when they differ, and every report's id and exact length are checked before sending. `save_to_flash` returns `unsupported`. Close restores nothing; a power cycle brings back the board's own lighting.
- **Conflicts:** MSI Center, OpenRGB and SignalRGB drive the same controller; quit them first.
- **Current status:** read-only probe verified on the owner's MAG X870E TOMAHAWK WIFI; **live writes not yet tested**.

## Default LED counts

Addressable zones cannot report how many lights are attached, so each driver with resizable
zones has a default. Change a count with `orlum zone resize <device> <zone> <count>` (see
[cli.md](cli.md#zones)); it is saved as `[zones."<device-id>"]` in `config.toml`.

| Driver | Zones | Default | Range |
| --- | --- | --- | --- |
| `msi_mysticlight` | `JAF`, `JARGB 1`, `JARGB 2`, `JARGB 3` | 60 | `0..=240` |
| `virtual` | strip `Main` | the strip's configured length (60 unless set in `[virtual]`) | `1..=300` |
| `wled` | — | not resizable (the controller reports its own count) | — |
| `lamparray` | — | not resizable (the device reports its lamps) | — |

The count is chosen in this order: `[zones."<device-id>"]`, the older `[hid.msi_mysticlight]`
section (still honoured; `[zones]` wins when both name the zone), the driver default, then the
count the controller reports. 60 is often not the real length; lights beyond the configured
count stay dark, and a count above the real strip only lays effects out over lights that are
not there. On the 761 Mystic Light variant the per-LED report has a fixed size, so the count
costs nothing on the wire.

## Generic HID LampArray (`hid` bus)

The `lamparray` driver claims any HID device exposing a **HID Usage Page `0x59` (Lighting and Illumination), Usage `0x01` (LampArray)** top-level collection that is not claimed earlier by a vendor-specific detector.

- Reads `LampArrayAttributes` and per-lamp attributes, excludes non-programmable lamps, maps `LampArrayKind` to Orlum's device kind, and exposes all programmable lamps as a `Lamps` zone with normalized 2D coordinates.
- Switches `AutonomousMode` off on acquire and back on when released (close, unplug, or daemon shutdown).
- Writes frames using `LampMultiUpdate` (or `LampRangeUpdate` when all lamps share level counts and the frame is uniform).
- **Current status:** Always driven when matched. **Compile-verified and golden-packet tested only — not yet tested on physical LampArray hardware** (no `0x59` device was attached to the development machine; see [docs/hardware-inventory.md](hardware-inventory.md)).

### Windows Dynamic Lighting interplay

When Windows Dynamic Lighting is enabled for the active console user, Windows may compete with Orlum for LampArray devices:

- `orlumd` reads the active console user's Dynamic Lighting state (`HKEY_USERS\<SID>\Software\Microsoft\Lighting`) and watches for changes without polling.
- `orlum devices` adds a `dynamic_lighting_enabled` warning and `diagnostics.conflicts` reports `dynamic_lighting.state = "enabled"` with affected LampArray device ids.
- `orlum fix dynamic-lighting --yes` is provided to turn off Dynamic Lighting for the current user account without elevation or the daemon. In the current build (pending the registry verification spike), it writes nothing, prints the exact manual steps (`Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my devices'`), and exits `8` (`unsupported`).

## WLED network controllers (`net` bus)

The `wled` driver controls ESP8266/ESP32 devices running WLED over the local network:

- **Streaming:** Sends frames using **DDP over UDP port `4048`** (8-bit RGB or RGBW, up to 480 RGB pixels / 1440 bytes per packet, push flag on the final packet of each frame). Resends the latest frame every `1 s` (configurable per manual device via `keepalive_ms`) to stay inside WLED's 2.5 s realtime timeout.
- **Introspection & lifecycle:** Queries `/json/info`, `/json/state`, and `/json/cfg` over HTTP (2 s timeout). Maps non-overlapping WLED segments to zones (or a single `Strip` zone if there are none or they overlap). Records original `on`/`bri` on acquire, exits realtime mode (`{"live":false}`) and restores changed fields on clean release.
- **Offline handling:** Health-checks `/json/info` every `10 s`, marks a controller `offline` after 3 consecutive failures (or an immediate unreachable send error), pauses streaming, and retries with backoff until it returns. Commands sent while `offline` are recorded and return outcome `deferred`.
- **WLED prerequisite:** **Sync Interfaces → Realtime → Receive UDP realtime** must be enabled in WLED's settings; otherwise acquiring the controller fails with a hint pointing to that option.

### mDNS discovery, firewall rule, and query-only fallback

- Enabled by default (`[buses] wled = true`, `[wled] discovery = true`). Browses `_wled._tcp.local.` in the background without blocking startup.
- Discovered controllers receive stable MAC-based ids (`net:0000:0000:<mac12>`), so DHCP IP address changes do not change the device id.
- **`Orlum (mDNS)` firewall rule:** `orlumd install` creates one inbound Windows Firewall rule named **`Orlum (mDNS)`** scoped to `%ProgramFiles%\Orlum\orlumd.exe`, UDP local port `5353`, remote scope `LocalSubnet`, on Private and Domain profiles. `orlumd uninstall` removes it.
- **Fallback without the rule:** If the firewall rule is deleted or blocked, passive mDNS announcements from WLED devices may be dropped, but Orlum still finds controllers through active mDNS queries (and manually configured hosts are completely unaffected).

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

No vendor-specific HID drivers are included yet. Vendor detectors sit ahead of the generic LampArray detector in `HID_DETECTORS` and are only shipped once they pass golden-packet tests, a physical hardware checklist, and Orlum's `GPL-2.0-or-later` provenance rule. See [docs/hardware-inventory.md](hardware-inventory.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

## Operational notes

### `busy` devices held by vendor software

If another RGB application holds a HID lighting interface exclusively, Orlum still lists the device with status `busy` (or `access_denied` if Windows refuses access) and attaches a hint naming any detected conflicting software (Corsair iCUE, ASUS Armoury Crate, SignalRGB, OpenRGB, MSI Center / Mystic Light, Logitech G HUB, Razer Synapse, NZXT CAM, Lian Li L-Connect).

- Commands targeting a `busy` device record the desired state and return outcome `deferred` (exit `0`). Orlum retries opening with backoff and applies the desired state automatically once the competing software exits.
- Commands targeting an `access_denied` device report outcome `failed` with code `permission_denied`.

### Serial-less HID device IDs

HID device ids use the format `hid:<vid4>:<pid4>:<discriminator>` (lowercase hex VID/PID). Orlum selects the discriminator from the first usable identifier in order:

1. **USB serial number** (empty, whitespace-only, and all-zero serials are ignored; serials with unsafe characters are hashed to 12 hex digits). If a device answers with only a part of the serial that Windows saved for it, Orlum uses the whole one: some MSI boards do this now and then.
2. **Windows device Container ID** (ignored if it equals the shared "this computer" container used by internal motherboard devices).
3. **USB port chain** (`DEVPKEY_Device_LocationPaths`, hashed to 12 hex digits).

If two identical devices would still collide (for example identical vendor dummy serials), `#2`, `#3`, … suffixes are appended in location-path order. For serial-less devices that fall back to the USB port chain, plugging the device into a different USB port changes its device id (and saved profiles targeting the old id will list it as `absent`).
