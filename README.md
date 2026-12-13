# lightsmith

Open-source RGB lighting control, written in Rust.

- **One core, native UIs.** There's one daemon that owns your hardware, with
  native apps on top: WinUI 3 on Windows, SwiftUI on macOS, GTK4 on Linux.
- **Agent-controllable.** Everything can be driven from a JSON CLI, and AI
  agents can use the built-in MCP server (`lightsmith mcp`).
- **Interoperable.** Optionally speaks the OpenRGB SDK protocol, so existing
  tools can drive Lightsmith, and it can import devices from a running OpenRGB server.

> Status: **Windows 11 (service, CLI, MCP, WinUI 3 app)**. See [docs/PLAN.md](docs/PLAN.md).

## Screenshots

The native WinUI 3 app, shown connected to a dev daemon with virtual devices:

![Home: a greeting, the Lights switch and one tile per device, with the scene switcher at the bottom of the sidebar](docs/images/ui-home.png)

| Mouse | Lighting |
| --- | --- |
| ![Mouse page: a picture of the mouse with what each button does, then the button, pointer and lighting settings](docs/images/ui-device.png) | ![Lighting page: one look for every device, or a different one per device, with effect settings and brightness](docs/images/ui-lighting.png) |
| **Scenes** | **System health** |
| ![Scenes page: saved scenes with a preview of their colours; the current one is marked "On now"](docs/images/ui-scenes.png) | ![System health page: temperature, load and fan readings, each with a chart of the last minute](docs/images/ui-system-health.png) |
| **Settings** | |
| ![Settings page: start with Windows, keep running in the tray, theme, notifications and service details](docs/images/ui-settings.png) | |

## Install

> **Unsigned binaries:** MVP releases ship as unsigned `.zip` archives (no MSI yet). Windows SmartScreen or Mark-of-the-Web may warn or block the first run. Because the `Lightsmith` service runs as `LocalSystem`, **always verify the SHA-256 checksum before unblocking or installing**.

1. **Download and verify the checksum.** Download `lightsmith-<tag>-windows-x64.zip` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/spa5k/lightsmith/releases), then verify the archive hash in PowerShell:

   ```pwsh
   Get-FileHash .\lightsmith-v0.1.0-windows-x64.zip -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

   Confirm the SHA-256 hashes match before continuing.

2. **Unblock and unzip anywhere.** Clear Mark-of-the-Web on the downloaded zip (right-click → **Properties** → check **Unblock**, or run `Unblock-File`) and extract it anywhere (for example `%USERPROFILE%\Downloads\lightsmith`):

   ```pwsh
   Unblock-File .\lightsmith-v0.1.0-windows-x64.zip
   Expand-Archive .\lightsmith-v0.1.0-windows-x64.zip -DestinationPath .\lightsmith
   ```

   If you unzipped before unblocking, run `Unblock-File .\lightsmith.exe, .\lightsmithd.exe` inside the extracted folder.

3. **Install the service (elevated).** Open a terminal **as Administrator** in the extracted folder and run:

   ```pwsh
   .\lightsmithd.exe install
   ```

   `lightsmithd install` copies `lightsmithd.exe`, `lightsmith.exe`, and (when present) the `ui\` folder into `%ProgramFiles%\Lightsmith`, creates the all-users Start Menu shortcut (`Lightsmith`), adds `%ProgramFiles%\Lightsmith` to the machine `PATH`, creates `%ProgramData%\Lightsmith` with administrator-only write ACLs, creates the inbound `"Lightsmith (mDNS)"` Windows Firewall rule, registers the `Lightsmith` Windows service (`LocalSystem`, automatic start), and starts it.

   If you run `lightsmithd install` (or `uninstall`, `start`, `stop`) without Administrator rights, it fails with `permission_denied` (exit code `5`) — reopen the terminal as Administrator and retry.

4. **Launch the Windows app or use `lightsmith` from a new normal prompt.** Open **Lightsmith** from the Start Menu, or open a new non-elevated terminal and run:

   ```pwsh
   lightsmith devices
   ```

   Everyday app and `lightsmith` usage needs no elevation, and you can delete the extracted unzip folder afterwards.

### Upgrade and uninstall

- **Upgrade:** Download, verify, unblock, and unzip the new release anywhere, then run from an elevated prompt in the new folder:

  ```pwsh
  .\lightsmithd.exe install --force
  ```

  This stops the service, replaces both executables and the `ui\` folder in `%ProgramFiles%\Lightsmith` (printing a warning without blocking the service upgrade if `Lightsmith.UI.exe` is running), refreshes the Start Menu shortcut, updates the service registration, and starts the service while keeping your config, state, and profiles in `%ProgramData%\Lightsmith`. Running `lightsmithd install` without `--force` when the service is already installed fails with `already_exists` (exit code `9`) and hints to pass `--force`.

- **Start / stop (elevated):** `lightsmithd start` and `lightsmithd stop`.

- **Uninstall (elevated):**

  ```pwsh
  lightsmithd uninstall
  ```

  This stops and removes the `Lightsmith` service, removes the `"Lightsmith"` Start Menu shortcut, removes the `"Lightsmith (mDNS)"` firewall rule, removes `%ProgramFiles%\Lightsmith` from the machine `PATH`, and deletes `%ProgramFiles%\Lightsmith` (including `ui\`; files still in use are scheduled for deletion at the next reboot). `%ProgramData%\Lightsmith` is kept unless you pass `--purge`:

  ```pwsh
  lightsmithd uninstall --purge
  ```

## Where Lightsmith runs from

The folder where you unzip the release does not matter (unzipping into `Downloads` is fine, and you can delete that folder once installed). `lightsmithd install` copies both executables and the `ui\` folder into `%ProgramFiles%\Lightsmith` — an administrator-only directory — and registers the `LocalSystem` service strictly from `%ProgramFiles%\Lightsmith\lightsmithd.exe`. The service never runs from a user-writable path.

## Windows app

Lightsmith includes a native WinUI 3 desktop app (`Lightsmith.UI.exe`). The sidebar only lists what you have:

- **Home:** a greeting, how many devices are connected, a **Lights** switch for everything, and one tile per device.
- **Devices** (Mouse, Keyboard, Headset, Microphone, Graphics card, and one item per other kind such as Memory or Light strip): a picture of the device with its current values, then its settings (buttons, pointer, sound, battery, power) and its lighting. Several devices of one kind share a page with a device picker.
- **This PC:** **Cooling & lights** (motherboard, coolers, fan hubs and their light strips) and **System health** (temperatures, load and fans, each with a chart of the last minute).
- **Lighting:** one colour or effect for every device, or turn off **Sync all devices** to give each its own.
- **Scenes:** saved looks for all your lights. Switch, save, rename, pick an icon, reorder (drag, or Alt+Up / Alt+Down) and delete. With no scenes yet, it offers starter scenes.
- **Add a device:** look again for devices, see apps that get in the way, and what to do when a device isn't listed.
- **Settings:** theme, **Start with Windows**, **Keep running in the tray**, notifications (low battery, device disconnected), service details and artwork credits.

The **scene switcher** at the bottom of the sidebar shows the current scene; click it, or press Ctrl+Shift+S, to switch to another or save the current lighting as a new scene. Ctrl+E searches every page and setting. The notification-area icon lists your scenes and has **Turn all lights off**; with **Keep running in the tray** on, closing the window keeps the app running there.

The app shows how many lights each strip has but does not change it. If a strip has more or fewer lights than Lightsmith thinks (colours and effects don't line up), set the count from a terminal, elevated when Lightsmith runs as a service (**Cooling & lights → Wrong number of lights?** shows the command with your device and zone filled in):

```pwsh
lightsmith devices                                   # find the device id
lightsmith info <device>                             # zone names and the allowed range
lightsmith zone resize <device> <zone> <count>       # e.g. lightsmith zone resize kind:led_strip Main 42
lightsmith zone resize <device> <zone> --default     # back to the driver default
```

- **Launch after install:** open **Lightsmith** from the Start Menu, or run `%ProgramFiles%\Lightsmith\ui\Lightsmith.UI.exe`.
- **Service connection:** the app connects to the `Lightsmith` service over the same local named pipe as the CLI and requires the service to be installed (`lightsmithd install` from an elevated prompt).
- **Build from source:** requires the .NET 10 SDK and Visual Studio Build Tools with the Windows SDK (no Visual Studio IDE needed):

  ```pwsh
  dotnet build ui/windows/Lightsmith.sln
  dotnet publish ui/windows/Lightsmith.App -c Release -r win-x64 -o <out>
  ```

- **Development mode (virtual devices):** run a user-mode daemon and the app against an isolated instance:

  ```pwsh
  $env:LIGHTSMITH_HOME = "$env:TEMP\lightsmith-dev"; $env:LIGHTSMITH_INSTANCE = "dev"
  lightsmithd run --virtual        # terminal 1
  .\Lightsmith.UI.exe              # terminal 2, same two env vars set
  ```

## Usage

```pwsh
# Inspect devices, details, and state
lightsmith devices
lightsmith info kind:keyboard
lightsmith state
lightsmith daemon status

# Set colors, hardware modes, or turn devices off
lightsmith color all ff0080 --brightness 0.5
lightsmith color kind:keyboard 2700k
lightsmith mode kind:keyboard Rainbow --speed 50
lightsmith off all

# Software effects (applied via the daemon)
lightsmith effect list
lightsmith effect apply rainbow-wave all --param period_s=4 --param direction=right

# Named profiles
lightsmith profile save gaming
lightsmith profile load gaming
lightsmith profile list
lightsmith profile delete gaming

# Stream live daemon events (NDJSON until Ctrl+C)
lightsmith watch
```

### JSON output (`--json`)

Every command supports `--json`, never prompts, and never reads stdin. Success writes one `lightsmith.v1` JSON document to **stdout** (`warnings` is omitted when empty):

```json
{"schema":"lightsmith.v1","ok":true,"data":{"devices":[{"id":"virtual:0000:0002:kbd0","outcome":"applied"}]},"warnings":[{"code":"device_skipped","message":"..."}]}
```

Failure writes nothing to stdout and one JSON document to **stderr**:

```json
{"schema":"lightsmith.v1","ok":false,"error":{"code":"not_found","message":"...","hint":"..."}}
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
| `7` | `ownership_conflict` | Another Lightsmith process owns the hardware mutex |
| `8` | `unsupported` | Operation unsupported by the device, daemon, or build |
| `9` | `already_exists` | Profile already exists (use `--force`) or service already installed |
| `10` | `rate_limited` | Too many lighting changes in an MCP session |

### Selectors and colors

- **Selectors** (comma-separated union, resolved by the engine): `all`, an exact device id (`<bus>:<vid4>:<pid4>:<discriminator>`), `kind:<kind>` (`keyboard`, `mouse`, `mousepad`, `headset`, `led_strip`, `dram`, `gpu`, `motherboard`, `cooler`, `fan_hub`, `light`, `speaker`, `other`), `name:<glob>` (case-insensitive `*`/`?` glob; quote values containing commas), and `zone:<device-id>/<zone-name>` (supported by `color`).
- **Colors:** `#rgb`, `#rrggbb`, bare `rrggbb`, `rgb(...)`, `hsl(...)`, CSS named colors (`red`, `hotpink`), `off`, and Kelvin white temperatures (`1000k`–`40000k`, e.g. `2700k`).

### Standalone mode and local development

- **`--standalone`** runs an in-process engine as the current user using `%LOCALAPPDATA%\Lightsmith\` (or `LIGHTSMITH_HOME`). It takes the machine-wide hardware ownership mutex (exiting `7` with `ownership_conflict` if the service or daemon is running), never reads or writes `state.toml`, and skips on-exit behavior. Static colors and hardware modes stay on devices after exit; software effects run only while `lightsmith --standalone effect run <effect> <selector>` stays running.
- **Virtual devices (development):** Virtual devices are disabled by default. Run a foreground user-mode daemon with demo devices via `lightsmithd run --virtual`, test standalone commands with `lightsmith --standalone --virtual devices`, or set `[virtual] enabled = true` in `config.toml`.

## Use with AI agents

Register the built-in MCP server in Claude Code, or script any command with `--json`:

```pwsh
claude mcp add lightsmith -- lightsmith mcp
lightsmith --json color kind:keyboard 2700k --brightness 0.5
```

See [docs/agents.md](docs/agents.md) for the JSON contract, MCP tools, and examples.

## Supported hardware

- **Virtual devices** — opt-in demo set (strip, 104-key keyboard, 4 DRAM modules, mouse) for development and testing.
- **Generic HID LampArray** — USB/Bluetooth devices exposing HID Usage Page `0x59` (compile-verified; no physical hardware test yet).
- **WLED controllers** — networked strips over UDP DDP (`4048`), with automatic `_wled._tcp` mDNS discovery or manual `[[wled.device]]` hosts in `config.toml`.
- **Experimental drivers (off until you turn them on)** — written from public protocol notes and not yet confirmed on real hardware:
  - **Protocol packs:** 104 TOML-described HID drivers covering 564 device ids (Razer, SteelSeries, NZXT, Corsair, HyperX, ASUS, Lian Li, Thermaltake, Lenovo Legion, Alienware monitors, Wooting, Cooler Master, Roccat, Ducky, Gigabyte and ASRock boards, Logitech/Astro and other headset battery readings). Full list: [docs/supported-devices-packs.md](docs/supported-devices-packs.md).
  - **Generic keyboards and mice:** QMK/VIA keyboards and Logitech HID++ devices.
  - **OpenRGB bridge:** devices from a running OpenRGB SDK server.
  - **Vendor SDK bridges:** devices of a running iCUE, Razer Synapse, G HUB, SteelSeries GG, Armoury Crate or MSI Center, through `lightsmith bridge run` in your Windows session.
  - **Corsair native drivers:** current and older keyboards and mice, Commander Core, iCUE LINK hub, Hydro Platinum coolers (lighting only).
  - **Older MSI Mystic Light boards** (112, 162 and 185 byte variants).
  - **Network lights:** Govee (LAN control), Elgato Key Light, Nanoleaf, LIFX, WiZ, Yeelight, TP-Link Kasa, Twinkly.
  - **NVIDIA graphics card lighting** through the installed NVIDIA driver (NVAPI).
  - **Gigabyte and Sapphire graphics card lighting** over the card's I2C bus (NVAPI or AMD ADLX).
  - **Memory and motherboard SMBus lighting** (ENE / ASUS Aura, T-Force Xtreem, Kingston FURY, Corsair Vengeance) through PawnIO, if you have installed it. Each driver is enabled by name.
  - **Philips Hue** through the bridge: `lightsmith hue pair`, then lights and entertainment areas.
  - **OEM wireless keyboards:** Aula F75 per-key lighting and battery on the Compx 2.4 GHz receiver; Akko / MonsGeek / Attack Shark / Epomaker boards of the Rongyuan family (hardware modes). See [docs/protocols/oem-keyboards.md](docs/protocols/oem-keyboards.md).

  Enable one with `[drivers] enable = ["<driver>"]` in `config.toml`, or all with `experimental = true`.

See [docs/supported-devices.md](docs/supported-devices.md) for details, conflict detection, and limitations.

When Windows Dynamic Lighting is enabled, `lightsmith devices` emits a `dynamic_lighting_enabled` warning. Running `lightsmith fix dynamic-lighting --yes` currently leaves registry settings unchanged, prints the exact manual Settings steps (`Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my devices'`), and exits `8` (`unsupported`) while automatic registry writes await verification.

## Help us support your device

Own an unsupported keyboard, mouse, headset, or RGB controller? Use the built-in **device support kit** — by hand or guided by your own AI coding agent — to gather redacted descriptors and optional vendor-app captures safely on your machine:

```pwsh
# List connected USB HID devices passively (sends nothing to any device)
lightsmith support enumerate

# Start a local session, build a redacted bundle, inspect it, and render an issue draft
lightsmith support session start --vid <vid> --pid <pid>
lightsmith support bundle
lightsmith support review
lightsmith support report --template device-request
```

AI agents connected to `lightsmith mcp` can load the built-in `device_support` prompt (or read [docs/agents/device-support.md](docs/agents/device-support.md)) to walk through the workflow step by step while keeping every risky or outward action under your explicit control. Raw USB captures never leave your machine, personal data is redacted and fail-closed scanned, and nothing is submitted until you review and approve the bundle.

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
