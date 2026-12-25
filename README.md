<div align="center">

<img src="assets/brand/orlum/app-icon/orlum-256.png" width="96" alt="Orlum logo">

# Orlum: RGB lighting your AI agent can control

**One Windows 11 app for all your RGB. Click it yourself, or just ask Claude Code, Codex or any MCP client.**
Free, open source, and no vendor software running in the background.

[![Download for Windows 11](https://img.shields.io/badge/Download-Windows%2011%20(.msi)-f2a33a?style=for-the-badge&labelColor=1a1714)](https://github.com/spa5k/orlum/releases/latest/download/Orlum-x64.msi)

[![CI](https://github.com/spa5k/orlum/actions/workflows/ci.yml/badge.svg)](https://github.com/spa5k/orlum/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
[![Status: alpha](https://img.shields.io/badge/status-alpha-orange)](#status)
[![950+ USB device ids](https://img.shields.io/badge/USB_device_ids-950%2B-8a2be2)](#supported-devices)
[![Made with Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](Cargo.toml)

[Install](#install) · [AI agents](#ask-your-ai-agent) · [Supported devices](#supported-devices) · [Command line](#command-line) · [Contributing](CONTRIBUTING.md)

</div>

![The Orlum app: a keyboard lit in sunset colours, with the profiles and home pages behind it](docs/images/hero.png)

## Ask your AI agent

Orlum has an MCP server built in. With Orlum installed, one command connects Claude Code:

```pwsh
claude mcp add orlum -- orlum mcp
```

Then say what you want:

![Claude Code in a terminal. Asked to make the desk look like a sunset, it calls Orlum and sets the light strip, keyboard, memory, mouse, graphics card and headset to sunset colours](docs/images/claude-sunset.png)

It reads your devices too, not only their lights:

![Claude Code in a terminal. It dims every light to 30%, then reports the graphics card's temperature and the mouse's battery](docs/images/claude-status.png)

- **Claude Desktop:** download [Orlum-x64.mcpb](https://github.com/spa5k/orlum/releases/latest/download/Orlum-x64.mcpb) and open it.
- **Codex, Cursor and others:** add a stdio MCP server with the command `orlum` and the argument `mcp`.
- **No MCP?** `orlum skill install --agent claude` (or `codex`) teaches your agent the `orlum` command instead.
- **Device not supported yet?** One of the skills helps your agent add it.

All tools and settings: [docs/agents.md](docs/agents.md).

## Why Orlum

- **Every light in one place.** Keyboards, mice, headsets, fans, coolers, memory, graphics cards, motherboards and the lamps in your room.
- **A real Windows app.** Native WinUI 3, light and dark, no browser engine. Lights keep running when the app is closed.
- **More than colours.** Mouse speed, polling rate, battery, sidetone, temperatures and fan speeds, where the device offers them.
- **18 effects and 20 ready-made profiles**, and you can paint a keyboard key by key.
- **Made for scripts.** Everyday control works from the `orlum` command, with JSON output.
- **Private.** No account and no telemetry. The only thing it asks the internet is whether there is a new version, and you can turn that off.

## Install

1. Download **[Orlum-x64.msi](https://github.com/spa5k/orlum/releases/latest/download/Orlum-x64.msi)**, always the latest version.
2. Open it and choose **Install**.
3. Open **Orlum** from the Start menu.

That is all: the app, the `orlum` command and the service that drives your lights are set up for you.
Close other lighting software (iCUE, Synapse, Armoury Crate, OpenRGB) first, so they do not fight over the same devices.

> [!NOTE]
> The installer is not signed yet, so Windows may show "Windows protected your PC". Before you choose **More info > Run anyway**,
> compare the file with `SHA256SUMS.txt` from the [same release](https://github.com/spa5k/orlum/releases/latest), because it installs a service that runs as `LocalSystem`:
> `Get-FileHash .\Orlum-x64.msi`

| | |
| --- | --- |
| **Update** | In the app: **Settings > Updates**. In a terminal: `orlum update`. Opening a newer `.msi` works too. |
| **Start with Windows** | On by default, quietly in the tray. Switch it off in **Settings**. Your lights work either way: the service starts with the PC. |
| **Uninstall** | Windows **Settings > Apps > Installed apps > Orlum**. Your profiles stay in `%ProgramData%\Orlum`; delete that folder to remove them too. |
| **Where it is** | `%ProgramFiles%\Orlum`, which only administrators can change. |

## Supported devices

[![Razer](https://img.shields.io/badge/Razer-240-00FF00?logo=razer&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Corsair](https://img.shields.io/badge/Corsair-125-FFD200?logo=corsair&logoColor=white&labelColor=222)](docs/supported-devices.md)
[![MSI](https://img.shields.io/badge/MSI-111-FF0000?logo=msi&logoColor=white&labelColor=222)](docs/supported-devices.md)
[![SteelSeries](https://img.shields.io/badge/SteelSeries-105-FF5200?logo=steelseries&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Thermaltake](https://img.shields.io/badge/Thermaltake-51-E31B23?labelColor=222)](docs/supported-devices-packs.md)
[![ASUS](https://img.shields.io/badge/ASUS-45-00539B?logo=asus&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![HyperX](https://img.shields.io/badge/HyperX-40-E21836?logo=hyperx&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Wooting](https://img.shields.io/badge/Wooting-38-FFC800?labelColor=222)](docs/supported-devices-packs.md)
[![NZXT](https://img.shields.io/badge/NZXT-19-8A2BE2?logo=nzxt&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Lenovo](https://img.shields.io/badge/Lenovo-12-E2231A?logo=lenovo&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Cooler Master](https://img.shields.io/badge/Cooler_Master-11-8E44AD?logo=coolermaster&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Roccat](https://img.shields.io/badge/Roccat-11-00A1E0?labelColor=222)](docs/supported-devices-packs.md)
[![Lian Li](https://img.shields.io/badge/Lian_Li-9-5C7CFA?labelColor=222)](docs/supported-devices-packs.md)
[![Gigabyte](https://img.shields.io/badge/Gigabyte-5-FF6600?labelColor=222)](docs/supported-devices.md)
[![Sony](https://img.shields.io/badge/Sony-5-0070D1?logo=playstation&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Alienware](https://img.shields.io/badge/Alienware-4-541BAE?logo=alienware&logoColor=white&labelColor=222)](docs/supported-devices-packs.md)
[![Logitech](https://img.shields.io/badge/Logitech-HID%2B%2B-00B8FC?labelColor=222)](docs/protocols/logitech.md)
[![Akko](https://img.shields.io/badge/Akko_·_MonsGeek_·_Epomaker_·_Attack_Shark-126-2ECC71?labelColor=222)](docs/protocols/oem-keyboards.md)
[![NVIDIA](https://img.shields.io/badge/NVIDIA-GPUs-76B900?logo=nvidia&logoColor=white&labelColor=222)](docs/supported-devices.md)
[![QMK / VIA](https://img.shields.io/badge/QMK_%2F_VIA-keyboards-4B8BBE?labelColor=222)](docs/supported-devices.md)
[![Philips Hue](https://img.shields.io/badge/Philips_Hue-lights-0065D3?logo=philipshue&logoColor=white&labelColor=222)](docs/cli.md#philips-hue)
[![Govee](https://img.shields.io/badge/Govee-lights-00A8E1?labelColor=222)](docs/supported-devices.md)
[![Nanoleaf](https://img.shields.io/badge/Nanoleaf-panels-3BB54A?labelColor=222)](docs/supported-devices.md)
[![LIFX](https://img.shields.io/badge/LIFX-lights-5B2C8A?logo=lifx&logoColor=white&labelColor=222)](docs/supported-devices.md)
[![Elgato](https://img.shields.io/badge/Elgato-Key_Light-204CFE?logo=elgato&logoColor=white&labelColor=222)](docs/supported-devices.md)
[![WLED](https://img.shields.io/badge/WLED-strips-F39C12?labelColor=222)](docs/supported-devices.md)

The numbers are USB ids: one product can have two, such as cable and wireless. **More than 950 in total.**

| | Number | What |
| --- | ---: | --- |
| **Keyboards** | 380+ | Razer, Corsair, ASUS ROG, Wooting, SteelSeries, HyperX, Lenovo Legion, Cooler Master, Ducky, Alienware, Akko, MonsGeek, Epomaker, Attack Shark, Aula, and any QMK / VIA board |
| **Mice** | 210+ | Razer, SteelSeries, HyperX, Roccat, ASUS ROG, Cooler Master, Corsair, Logitech G and MX |
| **Headsets and microphones** | 85 | SteelSeries, Corsair, HyperX, Logitech ASTRO, EPOS, MCHOSE: battery and settings, lights where it has them |
| **Motherboards** | 120+ | MSI Mystic Light, ASUS Aura, Gigabyte RGB Fusion, ASRock Polychrome |
| **Fans, coolers and hubs** | 95+ | Thermaltake Riing, Corsair iCUE LINK, Commander and Hydro, NZXT, Lian Li Uni Hub, ASUS Ryuo and Ryujin |
| **Graphics cards** | by brand | NVIDIA Founders Edition, Gigabyte, Sapphire Nitro+; temperature, load and fans for NVIDIA |
| **Memory** | by chip | ASUS Aura (ENE), Kingston FURY, Corsair Vengeance, T-Force, with [PawnIO](docs/supported-devices.md#smbus-lighting) |
| **Room lights** | by brand | Philips Hue, WLED, Govee, Nanoleaf, LIFX, Elgato, WiZ, Yeelight, TP-Link Kasa, Twinkly |
| **Anything else** | | Windows Dynamic Lighting (HID LampArray) devices, whatever a running [OpenRGB](https://openrgb.org) server knows, and devices of iCUE, Synapse, G HUB, SteelSeries GG, Armoury Crate or MSI Center through their SDKs |

**Look yours up:** [every device by name and id](docs/supported-devices-packs.md) · [all drivers in detail](docs/supported-devices.md) · [not listed?](#help-us-support-your-device)

> [!IMPORTANT]
> Most of these are **experimental**: written from protocol notes and tested against recorded bytes, not on the real device.
> The app marks them, and you can switch one off on the device's page or with `orlum driver disable <driver>`.
> Orlum never sends firmware or save-to-flash commands. Tried one? A
> [driver report](https://github.com/spa5k/orlum/issues/new?template=driver-report.yml) is the most useful thing you can send.

## Screenshots

| Keyboard | Mouse |
| --- | --- |
| ![Keyboard page: the keyboard drawn key by key in its live colours, then its lighting settings](docs/images/ui-keyboard.png) | ![Mouse page: a picture of the mouse beside one row per button, then the pointer and lighting settings](docs/images/ui-device.png) |
| **Lighting** | **Profiles** |
| ![Lighting page: a tile for all devices and one per device in its live colours, then brightness and the effect](docs/images/ui-lighting.png) | ![Profiles page: the current profile on top, then your profiles as moving pictures, then ready-made ones to add](docs/images/ui-profiles.png) |
| **System** | **Home** |
| ![System page: how the PC is doing in words, then load, temperature and fans, each with a chart](docs/images/ui-system.png) | ![Home: what your lights are doing, the profile, brightness for every light and your devices](docs/images/ui-home.png) |

## Command line

The installer puts `orlum` on the `PATH`. Everyday use needs no administrator.

```pwsh
orlum devices                                  # what is connected
orlum color all ff0080 --brightness 0.5        # one colour everywhere
orlum color kind:keyboard 2700k                # warm white on the keyboard
orlum effect apply rainbow-wave all            # one of 18 effects
orlum profile save gaming                      # remember this look
orlum profile load gaming
orlum update                                   # install the latest version
```

Add `--json` to any command for one stable JSON document, with [documented exit codes](docs/cli.md#exit-codes).
Full reference: [docs/cli.md](docs/cli.md).

## Help us support your device

- **An experimental driver covers it?** Try it and send a [driver report](https://github.com/spa5k/orlum/issues/new?template=driver-report.yml).
- **Not supported yet?** `orlum support enumerate` lists what is connected without sending anything to it. The
  [device support guide](docs/device-support/README.md) takes you from there, and removes personal data before you share anything.
- **Know the protocol?** A new device is often [one TOML file](docs/protocol-packs.md), no Rust needed.

## Build from source

Needs Windows 11, [Rust](https://rustup.rs) and, for the app, the .NET 11 SDK with the Visual Studio Build Tools.

```pwsh
cargo build --release                                                   # orlum.exe and orlumd.exe
dotnet publish ui/windows/Orlum.App -c Release -r win-x64 -o target/release/ui
target\release\orlumd.exe install --force                               # as administrator
```

No hardware? `orlumd run --virtual` starts Orlum with demo devices. See [CONTRIBUTING.md](CONTRIBUTING.md) for the
checks and the workflow, and the [installer project](installer/Orlum.wixproj) for the `.msi`.

## Status

Orlum is in **alpha**, for Windows 11 on x64. Expect bugs, and expect settings and commands to change between versions.
There is no Linux or macOS version yet.

## Documentation

[Command line](docs/cli.md) · [Agents and MCP](docs/agents.md) · [Supported devices](docs/supported-devices.md) ·
[Protocol packs](docs/protocol-packs.md) · [Protocol notes](docs/protocols/README.md) · [IPC protocol](docs/protocol.md) ·
[Device art](docs/assets.md)

## License

[GPL-3.0-or-later](LICENSE). Device drawings are credited in [ATTRIBUTION.md](assets/devices/ATTRIBUTION.md).

Orlum is an independent project. It is not made, approved or sponsored by any of the companies named here; their names
and logos belong to them and only say which devices Orlum works with.
