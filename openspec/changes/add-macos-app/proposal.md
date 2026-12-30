# Proposal

## Why

Orlum runs only on Windows. On macOS the workspace compiles, but every part that touches the operating system is a stub:
`orlumd run` fails with `unsupported`, `orlum` cannot reach a daemon, and the HID bus finds nothing. The owner asked for a
native macOS app that looks like macOS System Settings, and for Orlum to work on macOS under it.

## What Changes

- **A macOS platform layer for the daemon and the clients.** `orlumd` runs on macOS as a per-user launchd agent (or in the
  foreground with `orlumd run`). Clients reach it over a Unix domain socket with the same framing, handshake and methods as
  the Windows named pipe. Hardware ownership is a locked file. Data lives under `~/Library/Application Support/Orlum`.
- **HID devices on macOS.** The HID bus lists, groups and opens devices through hidapi's IOKit backend, without seizing them,
  and notices plug and unplug. The network bus (WLED, Hue and the other network lights) and virtual devices work as on
  Windows.
- **A native macOS app** (`ui/macos`, SwiftUI) with the layout of System Settings: a sidebar with search, one page per
  device, grouped forms, a menu bar item, and a page that starts the daemon when it is not running.
- **A macOS CI job** that builds and tests the Rust workspace and the Swift package.

### Out of scope

- A system-wide (root) daemon on macOS, code signing with a Developer ID, notarisation, a `.dmg` or Homebrew formula.
- Buses that exist only for PC hardware: SMBus (PawnIO), vendor SDK bridges, the `os` sensor bus, Windows Dynamic Lighting.
- The device support kit's capture control (USBPcap) on macOS. Its portable parts keep working.
- In the macOS app: painting single keys, microphone controls read from the operating system, device pictures from the
  catalog, and "Add a device" (protocol packs). The app shows these devices and their lights and properties, but has no
  special page for them yet.
- Linux. Code that is the same on every Unix is written as `cfg(unix)`, but nothing is tested or promised there.

## Impact

- New specs: `macos-platform`, `macos-ui`.
- Affected code: `crates/orlum-core` (paths), `crates/orlum-client` (socket transport, trust), `crates/orlum-engine`
  (ownership), `crates/orlumd` (server, runtime, launchd install), `crates/orlum-drivers` (HID and network on macOS),
  `crates/orlum-cli` (hints), new `ui/macos`, `.github/workflows/ci.yml`, `openspec/config.yaml`, `AGENTS.md`, `docs/`.
- New dependencies: hidapi's macOS backend. Any IOKit binding the HID bus needs must pass `cargo deny check`.
- No change to the wire protocol, to Windows behaviour, or to the Windows app.
