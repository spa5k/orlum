# Orlum

![The Orlum app: a keyboard lit in sunset colours, with the profiles and home pages behind it](assets/release/release-hero.png)

Open-source RGB lighting control, written in Rust. Orlum was formerly called Lightsmith.

- **One core, native app.** One service owns your hardware, with a native WinUI 3 app on top.
  Linux and macOS are planned.
- **Agent-controllable.** Everything can be driven from a JSON CLI, and AI
  agents can use the built-in MCP server (`orlum mcp`).
- **Works with OpenRGB.** Orlum can show and control the devices of a running OpenRGB server.

> Status: **alpha, Windows 11 only** (service, CLI, MCP, WinUI 3 app). Expect bugs, and expect settings and
> commands to change between alpha versions. Most device drivers are marked **Experimental**: they were written
> from protocol notes and have not run on the real hardware yet. See [docs/PLAN.md](docs/PLAN.md).

## Screenshots

The native WinUI 3 app, shown connected to a dev daemon with virtual devices:

![Home: what your lights are doing, the profile, brightness for every light and your devices](docs/images/ui-home.png)

| Keyboard | Mouse |
| --- | --- |
| ![Keyboard page: the keyboard drawn key by key in its live colours, then its lighting settings](docs/images/ui-keyboard.png) | ![Mouse page: a picture of the mouse beside one row per button, then the pointer and lighting settings](docs/images/ui-device.png) |
| **Lighting** | **Profiles** |
| ![Lighting page: a tile for all devices and one per device in its live colours, then brightness and the effect](docs/images/ui-lighting.png) | ![Profiles page: the current profile on top, then your profiles as moving pictures, then ready-made ones to add](docs/images/ui-profiles.png) |
| **System** | **Settings** |
| ![System page: how the PC is doing in words, then load, temperature and fans, each with a chart](docs/images/ui-system.png) | ![Settings page: theme, start with Windows, keep running in the tray, notifications and service details](docs/images/ui-settings.png) |

## Install

> **Unsigned binaries:** Alpha releases ship as unsigned `.zip` archives (no MSI yet). Windows SmartScreen or Mark-of-the-Web may warn or block the first run. Because the `Orlum` service runs as `LocalSystem`, **always verify the SHA-256 checksum before unblocking or installing**.

1. **Download and verify the checksum.** Download `orlum-<tag>-windows-x64.zip` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/spa5k/orlum/releases), then verify the archive hash in PowerShell:

   ```pwsh
   Get-FileHash .\orlum-v0.1.0-alpha.1-windows-x64.zip -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

   Confirm the SHA-256 hashes match before continuing.

2. **Unblock and unzip anywhere.** Clear Mark-of-the-Web on the downloaded zip (right-click → **Properties** → check **Unblock**, or run `Unblock-File`) and extract it anywhere (for example `%USERPROFILE%\Downloads\orlum`):

   ```pwsh
   Unblock-File .\orlum-v0.1.0-alpha.1-windows-x64.zip
   Expand-Archive .\orlum-v0.1.0-alpha.1-windows-x64.zip -DestinationPath .\orlum
   ```

   If you unzipped before unblocking, run `Unblock-File .\orlum.exe, .\orlumd.exe` inside the extracted folder.

3. **Install the service (elevated).** Open a terminal **as Administrator** in the extracted folder and run:

   ```pwsh
   .\orlumd.exe install
   ```

   `orlumd install` copies `orlumd.exe`, `orlum.exe`, and (when present) the `ui\` folder into `%ProgramFiles%\Orlum`, creates the all-users Start Menu shortcut (`Orlum`), adds `%ProgramFiles%\Orlum` to the machine `PATH`, creates `%ProgramData%\Orlum` with administrator-only write ACLs, creates the inbound `"Orlum (mDNS)"` Windows Firewall rule, registers the `Orlum` Windows service (`LocalSystem`, automatic start), and starts it.

   If you run `orlumd install` (or `uninstall`, `start`, `stop`) without Administrator rights, it fails with `permission_denied` (exit code `5`) — reopen the terminal as Administrator and retry.

4. **Launch the Windows app or use `orlum` from a new normal prompt.** Open **Orlum** from the Start Menu, or open a new non-elevated terminal and run:

   ```pwsh
   orlum devices
   ```

   Everyday app and `orlum` usage needs no elevation, and you can delete the extracted unzip folder afterwards.

### Upgrade and uninstall

- **Upgrade from the old name:** `orlumd install` moves an existing install made under the old name: it stops and removes the old service, shortcut, firewall rule, `PATH` entry and program folder, and copies your settings to the new data folders. The old data folders are kept.
- **Upgrade:** Download, verify, unblock, and unzip the new release anywhere, then run from an elevated prompt in the new folder:

  ```pwsh
  .\orlumd.exe install --force
  ```

  This stops the service, replaces both executables and the `ui\` folder in `%ProgramFiles%\Orlum` (printing a warning without blocking the service upgrade if `Orlum.UI.exe` is running), refreshes the Start Menu shortcut, updates the service registration, and starts the service while keeping your config, state, and profiles in `%ProgramData%\Orlum`. Running `orlumd install` without `--force` when the service is already installed fails with `already_exists` (exit code `9`) and hints to pass `--force`.

- **Start / stop (elevated):** `orlumd start` and `orlumd stop`.

- **Uninstall (elevated):**

  ```pwsh
  orlumd uninstall
  ```

  This stops and removes the `Orlum` service, removes the `"Orlum"` Start Menu shortcut, removes the `"Orlum (mDNS)"` firewall rule, removes `%ProgramFiles%\Orlum` from the machine `PATH`, and deletes `%ProgramFiles%\Orlum` (including `ui\`; files still in use are scheduled for deletion at the next reboot). `%ProgramData%\Orlum` is kept unless you pass `--purge`:

  ```pwsh
  orlumd uninstall --purge
  ```

## Where Orlum runs from

The folder where you unzip the release does not matter (unzipping into `Downloads` is fine, and you can delete that folder once installed). `orlumd install` copies both executables and the `ui\` folder into `%ProgramFiles%\Orlum` — an administrator-only directory — and registers the `LocalSystem` service strictly from `%ProgramFiles%\Orlum\orlumd.exe`. The service never runs from a user-writable path.

## Windows app

Orlum includes a native WinUI 3 desktop app (`Orlum.UI.exe`) that looks and works like Windows 11 Settings. It uses your Windows accent colour and light or dark mode.

- **Home:** what your lights are doing, anything that needs attention, the profile, brightness for every light, and your devices.
- **Devices:** everything connected. Each kind of device has its own page: a keyboard you paint key by key, a mouse with a setting beside each button, a headset's microphone and battery, a USB microphone you mute or make louder, a graphics card's temperature and fans, a motherboard's light connectors, memory stick by stick, a light strip in its live colours. Only what the device can do is shown.
- **Add a device** (on Devices): look again for devices, see apps that get in the way, and what to do when a device isn't listed.
- **Lighting:** one look for all devices, or pick a device to give it its own. 18 effects, from a plain colour to fire, rain, northern lights and a comet.
- **Profiles:** saved looks for all your lights. Switch, save, update, rename, pick an icon, reorder (drag, or Alt+arrow keys) and delete. 20 ready-made ones, such as Fireplace, Ocean and Movie night, are one click away.
- **System:** how warm and busy the PC is, with a chart of the last minutes for each reading.
- **Settings:** theme, **Start with Windows**, **Keep running in the tray**, notifications (low battery, device disconnected), and service details and picture credits under **About**.

Ctrl+E searches every page and setting. Ctrl+Shift+S goes to your profiles. The notification-area icon lists your profiles and has **Turn all lights off**; with **Keep running in the tray** on, closing the window keeps the app running there.

The app shows how many lights each strip has but does not change it. If a strip has more or fewer lights than Orlum thinks (colours and effects don't line up), set the count from a terminal, elevated when Orlum runs as a service (**Wrong number of lights?** on the strip's or motherboard's page shows the command with your device and zone filled in):

```pwsh
orlum devices                                   # find the device id
orlum info <device>                             # zone names and the allowed range
orlum zone resize <device> <zone> <count>       # e.g. orlum zone resize kind:led_strip Main 42
orlum zone resize <device> <zone> --default     # back to the driver default
```

- **Launch after install:** open **Orlum** from the Start Menu, or run `%ProgramFiles%\Orlum\ui\Orlum.UI.exe`.
- **Service connection:** the app connects to the `Orlum` service over the same local named pipe as the CLI and requires the service to be installed (`orlumd install` from an elevated prompt).
- **Build from source:** requires the .NET 11 SDK and Visual Studio Build Tools with the Windows SDK (no Visual Studio IDE needed):

  ```pwsh
  dotnet build ui/windows/Orlum.sln
  dotnet publish ui/windows/Orlum.App -c Release -r win-x64 -o <out>
  ```

- **Development mode (virtual devices):** run a user-mode daemon and the app against an isolated instance:

  ```pwsh
  $env:ORLUM_HOME = "$env:TEMP\orlum-dev"; $env:ORLUM_INSTANCE = "dev"
  orlumd run --virtual        # terminal 1
  .\Orlum.UI.exe              # terminal 2, same two env vars set
  ```

## Usage

```pwsh
# Inspect devices, details, and state
orlum devices
orlum info kind:keyboard
orlum state
orlum daemon status

# Set colors, hardware modes, or turn devices off
orlum color all ff0080 --brightness 0.5
orlum color kind:keyboard 2700k
orlum mode kind:keyboard Rainbow --speed 50
orlum off all

# Software effects (applied via the daemon)
orlum effect list
orlum effect apply rainbow-wave all --param period_s=4 --param direction=right

# Named profiles
orlum profile save gaming
orlum profile load gaming
orlum profile list
orlum profile delete gaming

# Stream live daemon events (NDJSON until Ctrl+C)
orlum watch
```

### JSON output (`--json`)

Every command supports `--json`, never prompts, and never reads stdin. Success writes one `orlum.v1` JSON document to **stdout** (`warnings` is omitted when empty):

```json
{"schema":"orlum.v1","ok":true,"data":{"devices":[{"id":"virtual:0000:0002:kbd0","outcome":"applied"}]},"warnings":[{"code":"device_skipped","message":"..."}]}
```

Failure writes nothing to stdout and one JSON document to **stderr**:

```json
{"schema":"orlum.v1","ok":false,"error":{"code":"not_found","message":"...","hint":"..."}}
```

### Exit codes

| Exit | Error code | Meaning |
| --- | --- | --- |
| `0` | *(success)* | Command succeeded (or at least one device `applied`/`deferred` on mutations) |
| `1` | `internal` | Unexpected internal error |
| `2` | `invalid_params` / `usage` | Bad CLI flag, color, selector, brightness, or parameter |
| `3` | `not_found` | Unknown device, mode, effect, or profile, or selector matched nothing |
| `4` | `daemon_unavailable` | Service/daemon not running, pipe busy, or request timed out |
| `5` | `permission_denied` | Access denied, not elevated, or untrusted pipe server (`untrusted_server`) |
| `6` | `device_io` | Device read or write failed |
| `7` | `ownership_conflict` | Another Orlum process owns the hardware mutex |
| `8` | `unsupported` | Operation unsupported by the device, daemon, or build |
| `9` | `already_exists` | Profile already exists (use `--force`) or service already installed |
| `10` | `rate_limited` | Too many lighting changes in an MCP session |

### Selectors and colors

- **Selectors** (comma-separated union, resolved by the engine): `all`, an exact device id (`<bus>:<vid4>:<pid4>:<discriminator>`), `kind:<kind>` (`keyboard`, `mouse`, `mousepad`, `headset`, `led_strip`, `dram`, `gpu`, `motherboard`, `cooler`, `fan_hub`, `light`, `speaker`, `other`), `name:<glob>` (case-insensitive `*`/`?` glob; quote values containing commas), `zone:<device-id>/<zone-name>` and `led:<device-id>/<zone-name>/<led-name>` (one light, e.g. one key; quote names with `/`, `,` or quotes; both supported by `color`).
- **Colors:** `#rgb`, `#rrggbb`, bare `rrggbb`, `rgb(...)`, `hsl(...)`, CSS named colors (`red`, `hotpink`), `off`, and Kelvin white temperatures (`1000k`–`40000k`, e.g. `2700k`).

### Standalone mode and local development

- **`--standalone`** runs an in-process engine as the current user using `%LOCALAPPDATA%\Orlum\` (or `ORLUM_HOME`). It takes the machine-wide hardware ownership mutex (exiting `7` with `ownership_conflict` if the service or daemon is running), never reads or writes `state.toml`, and skips on-exit behavior. Static colors and hardware modes stay on devices after exit; software effects run only while `orlum --standalone effect run <effect> <selector>` stays running.
- **Virtual devices (development):** Virtual devices are disabled by default. Run a foreground user-mode daemon with demo devices via `orlumd run --virtual`, test standalone commands with `orlum --standalone --virtual devices`, or set `[virtual] enabled = true` in `config.toml`.

## Use with AI agents

Register the built-in MCP server in Claude Code, or script any command with `--json`:

```pwsh
claude mcp add orlum -- orlum mcp
orlum --json color kind:keyboard 2700k --brightness 0.5
```

Orlum also carries skills for your agent: one to control your lights, one to get a device working that Orlum does not light yet. Install them once, then just ask:

```pwsh
orlum skill install --agent claude     # or: --agent codex, --dir <skills folder>
```

See [docs/agents.md](docs/agents.md) for the JSON contract, MCP tools, and examples.

## Supported hardware

- **Virtual devices** — opt-in demo set (strip, 104-key keyboard, 4 DRAM modules, mouse) for development and testing.
- **Generic HID LampArray** — USB/Bluetooth devices exposing HID Usage Page `0x59` (compile-verified; no physical hardware test yet).
- **WLED controllers** — networked strips over UDP DDP (`4048`), with automatic `_wled._tcp` mDNS discovery or manual `[[wled.device]]` hosts in `config.toml`.
- **Experimental drivers** — on by default and marked "Experimental" in the app; written from public protocol notes and not yet confirmed on real hardware:
  - **Protocol packs:** 112 TOML-described HID drivers covering 689 device ids (Razer, SteelSeries, NZXT, Corsair, HyperX, ASUS, Lian Li, Thermaltake, Lenovo Legion, Alienware monitors and keyboards, ITE laptop keyboards, Sony controllers over USB, Wooting, Cooler Master, Roccat, Ducky, Gigabyte and ASRock boards, Logitech/Astro and other headset battery readings). Full list: [docs/supported-devices-packs.md](docs/supported-devices-packs.md).
  - **Generic keyboards and mice:** QMK/VIA keyboards, and Logitech HID++ devices with their settings (speed, polling rate, wheel, sidetone, backlight and more).
  - **OpenRGB bridge:** devices from a running OpenRGB SDK server.
  - **Vendor SDK bridges:** devices of a running iCUE, Razer Synapse, G HUB, SteelSeries GG, Armoury Crate or MSI Center, through `orlum bridge run` in your Windows session.
  - **Corsair native drivers:** current and older keyboards and mice, Commander Core, iCUE LINK hub, Hydro Platinum coolers (lighting only).
  - **Older MSI Mystic Light boards** (112, 162 and 185 byte variants).
  - **Network lights:** Govee (LAN control), Elgato Key Light, Nanoleaf, LIFX, WiZ, Yeelight, TP-Link Kasa, Twinkly.
  - **NVIDIA graphics card lighting** through the installed NVIDIA driver (NVAPI).
  - **Gigabyte and Sapphire graphics card lighting** over the card's I2C bus (NVAPI or AMD ADLX; AMD is off in the Windows service until `orlum driver enable adlx`, because AMD's library crashes it).
  - **Memory and motherboard SMBus lighting** (ENE / ASUS Aura, T-Force Xtreem, Kingston FURY, Corsair Vengeance) through PawnIO, if you have installed it and set `[smbus] enabled = true`.
  - **Philips Hue** through the bridge: `orlum hue pair`, then lights and entertainment areas.
  - **OEM wireless keyboards:** Aula F75 per-key lighting and battery on the Compx 2.4 GHz receiver; Akko / MonsGeek / Attack Shark / Epomaker boards of the Rongyuan family (hardware modes). See [docs/protocols/oem-keyboards.md](docs/protocols/oem-keyboards.md).

  Network lights, Hue, OpenRGB and SMBus need their section in `config.toml`. Switch a driver that misbehaves off with `orlum driver disable <driver>` from an administrator terminal; no restart needed.

See [docs/supported-devices.md](docs/supported-devices.md) for details, conflict detection, and limitations.

When Windows Dynamic Lighting is enabled, `orlum devices` emits a `dynamic_lighting_enabled` warning. Running `orlum fix dynamic-lighting --yes` currently leaves registry settings unchanged, prints the exact manual Settings steps (`Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my devices'`), and exits `8` (`unsupported`) while automatic registry writes await verification.

## Help us support your device

Does an experimental driver cover your device? Try it and send a **Driver report**: most of them have never run on the real hardware. [CONTRIBUTING.md](CONTRIBUTING.md) lists the other ways to help, with or without an AI agent.

Own an unsupported keyboard, mouse, headset, or RGB controller? Use the built-in **device support kit** — by hand or guided by your own AI coding agent — to gather redacted descriptors and optional vendor-app captures safely on your machine:

```pwsh
# List connected USB HID devices passively (sends nothing to any device)
orlum support enumerate

# Start a local session, build a redacted bundle, inspect it, and render an issue draft
orlum support session start --vid <vid> --pid <pid>
orlum support bundle
orlum support review
orlum support report --template device-request
```

AI agents connected to `orlum mcp` can load the built-in `device_support` prompt (or read [docs/agents/device-support.md](docs/agents/device-support.md)) to walk through the workflow step by step while keeping every risky or outward action under your explicit control. Raw USB captures never leave your machine, personal data is redacted and fail-closed scanned, and nothing is submitted until you review and approve the bundle.

See the [Device support user guide](docs/device-support/README.md) and the [Maintainer guide](docs/device-support/maintainers.md).

## Building from source

Requires Windows 11 and a stable Rust toolchain (configured via `rust-toolchain.toml`):

```pwsh
cargo build --workspace
```

## Documentation

- [CLI reference](docs/cli.md)
- [Agent and MCP guide](docs/agents.md)
- [IPC protocol](docs/protocol.md)
- [Supported devices](docs/supported-devices.md)
- [Help us support your device](docs/device-support/README.md)
- [Device support agent playbook](docs/agents/device-support.md)
- [Device support maintainer guide](docs/device-support/maintainers.md)
- [Accepted protocol notes](docs/protocols/README.md)
- [Device catalog and art](docs/assets.md)
- [Contributing](CONTRIBUTING.md)

## License

Licensed under `GPL-3.0-or-later`. See [LICENSE](LICENSE) for the full text.

Artwork credits: the device illustrations and catalog data are credited in
[assets/devices/ATTRIBUTION.md](assets/devices/ATTRIBUTION.md).
