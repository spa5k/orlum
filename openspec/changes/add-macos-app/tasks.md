# Tasks

## 1. Daemon, IPC and ownership on macOS

- [x] 1.1 Paths: user scope `~/Library/Application Support/Orlum` on macOS (D7). Verify with unit tests.
- [x] 1.2 `orlum_client::pipe_name::endpoint`, the socket path rule and its length check (D3). Verify with unit tests.
- [x] 1.3 Ownership file lock on Unix (D6). Verify with a test that a second acquire fails and a drop frees it.
- [x] 1.4 Unix socket server in `orlumd`: bind with stale-socket handling, modes, peer uid check, the shared session loop (D3 to D5). Verify with daemon tests over a real socket.
- [x] 1.5 Unix socket client in `orlum-client` with the trust check and the macOS "not running" hint (D5). Verify with tests.
- [x] 1.6 `orlumd run` on Unix: signals, sleep detection, graceful shutdown (D8). Verify by running `orlumd run --virtual` and the CLI against it.
- [x] 1.7 `orlumd install|uninstall|start|stop` for the launchd agent (D2). Verify the plist with unit tests and the commands on the development Mac.
- [x] 1.8 `orlum --standalone` on macOS and Windows-only features that say so (D12). Verify with the CLI.

## 2. Devices on macOS

- [x] 2.1 hidapi for macOS, shared open, `HidTransport` and the open-error mapping (D9, D10). Verify with unit tests of the mapping.
- [x] 2.2 Enumeration: IORegistry location and report descriptor, grouping, ids (D9). Verify with unit tests on recorded data and by listing the development Mac. (listed the built-in devices only; no USB device was attached)
- [x] 2.3 Hotplug by polling (D9). Verify with a unit test of the comparison.
- [x] 2.4 `net` bus without the `windows` crate off Windows; Hue key files (D11). Verify with the existing network tests on macOS.
- [x] 2.5 The whole workspace builds, and `cargo test --workspace` and clippy pass on macOS.

## 3. macOS app

- [x] 3.1 Swift package `ui/macos` with `OrlumKit`: socket transport, trust check, framing, JSON-RPC, wire types, reconnect (D13). Verify with unit tests against an in-process socket server.
- [x] 3.2 `OrlumAppCore`: device, lighting, profile and property stores, navigation and search model, wording, drag throttle (D16). Verify with unit tests.
- [x] 3.3 Shell: split view, sidebar with search and device rows, back and forward, the "turned off" state and Turn On Orlum (D14, D15, D17).
- [x] 3.4 Lighting editor, device page with properties, Lighting page (D16).
- [x] 3.5 Overview, Profiles, General, Service & Diagnostics, About.
- [ ] 3.6 Menu bar item and open at login (D18). (written; not yet seen working: the menu was not opened and the login item was not switched on)
- [x] 3.7 `tools/bundle.sh` builds `Orlum.app` with the icon and the helpers (D13).
- [x] 3.8 Run the app against `orlumd run --virtual`: every page in light and dark, at the minimum window size, with and without the daemon. (images in `ui/macos/docs/screenshots`, drawn by the app's own snapshot mode)
- [ ] 3.9 Keyboard and VoiceOver pass over every page.

## 4. Finish

- [x] 4.1 macOS contracts in `openspec/config.yaml`; macOS sections in `AGENTS.md`, `README.md`, `docs/protocol.md` and `docs/cli.md`.
- [x] 4.2 macOS job in `.github/workflows/ci.yml`: Rust build, clippy and tests, `swift build`, `swift test`. (the same commands pass on the development Mac; the job has not run on GitHub yet)
- [x] 4.3 All repository checks that can run on macOS pass. (`tools/check-windows.sh` lints the workspace for Windows; the two `pwsh` scripts were not run)
- [ ] 4.4 Light a real USB device on a Mac. (needs hardware that was not attached to the development Mac)
