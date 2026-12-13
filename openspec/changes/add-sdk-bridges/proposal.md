# Proposal

## Why

The owner asked (2026-12-13) to "start next round with SDK bridges". Many brands ship an
application that already drives every device they make, and expose a public SDK to it: Corsair
iCUE, Razer Chroma, Logitech G HUB, SteelSeries GG, ASUS Armoury Crate and MSI Center. A bridge lets Lightsmith light all devices of such a brand through the vendor's own
application while that application is installed and running, including devices Lightsmith has no
native driver for.

Two things make this harder than another driver:

- The Lightsmith service runs as LocalSystem in session 0. The vendor SDKs talk to an application
  in the signed-in user's session (local COM servers, per-user pipes, per-user HTTP endpoints,
  DLLs that check the caller's session). They do not work from session 0.
- A device may now be reachable twice: through a native Lightsmith driver and through a bridge.
  Two writers make lights flicker.

## What Changes

- **Bridge host.** A new command `lightsmith bridge run` runs in the user's session. It loads the
  enabled vendor SDKs at run time from the user's install, lists their devices and offers them to
  the Lightsmith daemon over the existing named-pipe IPC. The daemon never loads a vendor SDK.
- **IPC.** Four new methods (`bridge.config`, `bridge.attach`, `bridge.poll`, `bridge.status`), a
  new client kind `bridge` and the `daemon.hello` capability `bridges`. The host polls the daemon
  for frames; the daemon never connects to a user process.
- **`sdk` bus.** Devices offered by the host are published on a new bus named `sdk`, with ids
  `sdk:0000:0000:<bridge>-<hash>`. They take frames like any other device (Direct mode only).
- **Six bridge drivers**, each experimental and off by default, gated by `[drivers]` like any
  other driver: `sdk_icue`, `sdk_chroma`, `sdk_logitech`, `sdk_gamesense`, `sdk_aura`,
  `sdk_mysticlight`. (A Wooting bridge was planned and dropped: the Wooting RGB SDK is plain HID
  with no vendor application, so Wooting keyboards get a native driver instead; design D6.)
- **Ownership.** One writer per physical device. `[bridges.<name>] prefer = "native" | "bridge"`
  (default `native`), `skip` and `include` (name globs) decide between a native driver and a bridge.
- **Status.** `lightsmith bridge status`, daemon warnings and device hints say what is missing:
  no host, vendor app not installed, vendor app not running, SDK switched off in the vendor app.
- **Autostart.** `lightsmith bridge autostart enable|disable|status` manages a per-user Run entry
  that starts the host at sign-in through a window-less launcher, `lightsmith-bridge.exe`. No elevation.
- **Docs.** `docs/protocols/sdk-bridges.md` (the SDK facts and licences), `docs/supported-devices.md`,
  `docs/cli.md`, `docs/protocol.md`, `docs/PLAN.md` §18h.

Capabilities added: `sdk-bridge-host`, `sdk-bridge-ownership`, `sdk-bridge-drivers`.

### Out of scope

- Calling any vendor SDK, or writing to any device, while developing this change. Verification is
  by unit tests on pure code, a loopback bridge and in-process fakes.
- Bundling vendor SDK DLLs. Every SDK is loaded from the user's own install at run time.
- Hardware modes, properties (battery, DPI) and key input through SDKs. Bridges carry colours only.
- Starting the host from the Windows UI. The UI may do so later; this change ships the command and
  the per-user autostart entry.
- Bridges in `lightsmith --standalone` (there is no pipe for the host to connect to).
- Native drivers: see `add-native-drivers-round-3`.
