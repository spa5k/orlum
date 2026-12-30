# Orlum for macOS

The native macOS app for Orlum, laid out like System Settings: a sidebar with search, a page per device, Lighting,
Profiles, General, Service & Diagnostics and About, and a menu bar item. It talks to `orlumd` over its Unix socket.

## Requirements

- macOS 14 or later; Xcode 26 or later (Swift 6). Built and checked with Xcode 27 on macOS 27.
- To run against real or virtual devices: the Rust workspace (`orlumd` and `orlum`), see the root `README.md`.

## Build and test

```sh
cd ui/macos
swift build
swift test
```

Targets: `OrlumKit` (socket, framing, JSON-RPC, wire types), `OrlumAppCore` (stores, navigation, search, wording;
no SwiftUI), `Orlum` (the SwiftUI app).

## Run

Against a test daemon with virtual devices (nothing is installed, nothing touches your real setup):

```sh
# from the repository root
ORLUM_HOME="$(mktemp -d)" cargo run -p orlumd -- run --virtual --instance dev   # one terminal
ORLUM_INSTANCE=dev swift run --package-path ui/macos Orlum                       # another
```

Without `ORLUM_INSTANCE` the app uses the normal socket (`~/Library/Application Support/Orlum/orlum.sock`). When no
daemon answers it shows "Orlum is turned off" with **Turn On Orlum**, which runs `orlumd install` (or `orlumd start`)
from the bundle's `Contents/Helpers`, `ORLUM_DAEMON_PATH`, next to the app, or `PATH`. That installs a per-user
launchd agent; `orlumd uninstall` removes it again.

Preview mode runs the app on an in-memory fake daemon with sample devices, no daemon needed:

```sh
ORLUM_PREVIEW=1 swift run --package-path ui/macos Orlum
```

## Bundle

```sh
ui/macos/tools/bundle.sh          # release builds
ui/macos/tools/bundle.sh --debug  # debug builds of the app and the helpers (faster)
open ui/macos/build/Orlum.app
```

It builds `ui/macos/build/Orlum.app` with `Contents/MacOS/Orlum`, `Contents/Helpers/orlumd`,
`Contents/Helpers/orlum`, the icon made from `assets/brand/orlum/app-icon`, and an `Info.plist` with the workspace
version, then signs everything ad hoc. "Open at login" works only from the bundle.

## Screenshots and checks (debug builds only)

Debug builds have a snapshot runner that renders the window into PNGs and quits; it needs no screen-recording
permission:

```sh
.build/debug/Orlum --snapshot /tmp/shots                                   # every page on the fake daemon, light and dark
ORLUM_INSTANCE=dev .build/debug/Orlum --snapshot /tmp/shots --live         # the same against a running daemon
ORLUM_INSTANCE=dev ORLUM_CLI=../../target/debug/orlum \
  .build/debug/Orlum --exercise /tmp/check --live                         # changes lights, profiles and a setting through
                                                                           # the app's model and checks each with the CLI
ORLUM_INSTANCE=dev .build/debug/Orlum --reconnect-check /tmp/check         # stop and restart the daemon while it waits
build/Orlum.app/Contents/MacOS/Orlum --turn-on-check /tmp/check            # Turn On Orlum for real (installs the agent;
                                                                           # run `orlumd uninstall` afterwards)
```

Run the snapshot runner from inside the bundle (`build/Orlum.app/Contents/MacOS/Orlum`) to get the window drawn as the
active window; a binary started from a shell may not take the focus, and then switches and selections draw grey.

`docs/screenshots/` holds the current set, each in `light-` and `dark-`:

| File | Shows |
| --- | --- |
| `overview` | Overview against the virtual daemon: status, all lights, brightness, profile, devices |
| `device-mouse` | A mouse: button mapping, pointer speed, smoothness, battery, sleep, lighting |
| `device-headset` | A headset: battery, connection, sound and equaliser settings |
| `device-pc` | A device without lights: temperature, load and fan readings |
| `device-keyboard-mode` | A keyboard running one of its own modes, with speed and direction |
| `device-strip` | A light strip with a colour, quick colours, zone choice and brightness |
| `device-needs-permission` | A keyboard macOS did not let Orlum open, with the Input Monitoring hint |
| `about-this-device` | The About This Device sub-page |
| `lighting-effect` | Lighting for all lights with an effect and its colour list, direction and speed |
| `profiles` | Saved profiles with colour previews |
| `ready-made-profiles` | The ready-made profiles sub-page |
| `general` | Open at login and Show in menu bar |
| `service` | Service & Diagnostics with a daemon warning, connected apps and who changed the lights |
| `about` | About with versions, licence and the source code link |
| `search` | The sidebar search for "bright" with a result opened |
| `minimum-size` | A device page at the minimum window size |
| `turned-off` | No daemon on the real system: "Orlum is turned off" with Turn On Orlum |
