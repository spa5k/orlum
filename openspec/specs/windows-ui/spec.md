# windows-ui Specification

## Purpose

A native Windows app that lets a user see and control Orlum lighting through the
service's existing local IPC, without a terminal.

## Requirements

### Requirement: Direct pipe client
The app SHALL talk to the daemon over the named pipe `\\.\pipe\orlum`, or
`\\.\pipe\orlum-<instance>` when `ORLUM_INSTANCE` is set, using u32
little-endian length-prefixed UTF-8 JSON-RPC 2.0 frames of at most 1 MiB. Its first call
SHALL be `daemon.hello {protocol: 1, client: {name: "Orlum UI", kind: "ui"}}`,
followed by `events.subscribe`. It SHALL ignore unknown fields and unknown notifications.

#### Scenario: Connect and list
- **WHEN** the app starts while the service is running
- **THEN** it sends `daemon.hello` first, subscribes to events, and shows the devices from `devices.list`

#### Scenario: Test instance
- **WHEN** `ORLUM_INSTANCE=dev` is set and `orlumd run --virtual` serves `\\.\pipe\orlum-dev`
- **THEN** the app connects to that pipe and shows the virtual devices

#### Scenario: Unknown notification
- **WHEN** the daemon sends a notification the app does not know
- **THEN** the app ignores it and stays connected

### Requirement: Server trust check
Before sending any data the app SHALL verify the pipe server process: it must run as
LocalSystem, or as the current user, or (when its token cannot be read and no instance
is set) be the running `Orlum` service whose configured account is LocalSystem.
Otherwise the app SHALL close the pipe without sending anything and report
`permission_denied` with reason `untrusted_server`.

#### Scenario: Service as LocalSystem
- **WHEN** the pipe is served by the installed `Orlum` service
- **THEN** the check passes and the app connects

#### Scenario: Dev daemon as same user
- **WHEN** the pipe is served by `orlumd run` started by the same user
- **THEN** the check passes

#### Scenario: Impostor
- **WHEN** the pipe is served by a process of another non-system account
- **THEN** the app sends nothing, and the Disconnected page shows the `untrusted_server` error

### Requirement: Disconnected state and reconnect
When the daemon is unavailable the app SHALL show a Disconnected page that tells the
user to run `orlumd install` from an elevated prompt, offers Retry, and retries
automatically with backoff. When the connection returns it SHALL reload its data.

#### Scenario: Service not installed
- **WHEN** the app starts and the pipe does not exist
- **THEN** the Disconnected page is shown with the install instruction and a Retry button

#### Scenario: Service restarts
- **WHEN** the service stops and starts again while the app is open
- **THEN** the app shows Disconnected, reconnects without user action, and shows current devices again

### Requirement: Shell
The main window SHALL use a Mica backdrop and a `NavigationView` with Devices, Effects,
Profiles and Status/Settings, and SHALL follow the system light or dark theme.

#### Scenario: Theme switch
- **WHEN** Windows switches between light and dark mode
- **THEN** the app follows without restart

### Requirement: Devices page
The Devices page SHALL show one card per device from `devices.list` with its name, kind,
status and hint, current source and a colour swatch, and SHALL update on `device.*` and
`state.changed` notifications. Selecting a card SHALL open the device detail.

#### Scenario: Live update
- **WHEN** another client changes a device's colour
- **THEN** that card's source text and swatch update without a manual refresh

#### Scenario: No devices
- **WHEN** `devices.list` is empty
- **THEN** the page shows an empty state with a Rescan action that calls `devices.rescan`

### Requirement: Device detail page
The device detail SHALL list the device's zones and offer: a colour picker that applies
`state.set_color` live (debounced) to the device or a selected zone, a brightness
slider, a hardware mode picker with the mode's params applying `state.set_mode`, an
effect picker applying `state.set_effect`, and an Off button calling `state.off`.
Per-device failures from the mutation result SHALL be shown to the user.

#### Scenario: Dragging the colour picker
- **WHEN** the user drags the colour picker
- **THEN** `state.set_color` calls are sent at a bounded rate and the final colour is always sent

#### Scenario: Zone colour
- **WHEN** the user selects a zone and picks a colour
- **THEN** the app calls `state.set_color` with selector `zone:<device-id>/<zone-name>`

#### Scenario: Unsupported operation
- **WHEN** a mutation returns outcome `failed` or an `unsupported` error
- **THEN** the page shows the message and stays usable

### Requirement: Effects page
The Effects page SHALL list effects from `effects.list`, generate a parameter editor
from each effect's `ParamSpec` list (bool, number with range/step, color, color_list,
enum), and apply the effect to a chosen selector (all, a kind, or one device) with
`state.set_effect`.

#### Scenario: Apply rainbow-wave
- **WHEN** the user picks `rainbow-wave`, sets `period_s` and applies to all
- **THEN** the app calls `state.set_effect` with selector `all`, the effect id and the edited params

### Requirement: Profiles page
The Profiles page SHALL list profiles, load one with `profiles.load`, save with
`profiles.save` (asking for confirmation before sending `overwrite: true` when the name
exists), and delete with `profiles.delete` after confirmation. It SHALL mark the
`active_profile` from `state.get`.

#### Scenario: Save over an existing profile
- **WHEN** the user saves under an existing name
- **THEN** the app asks for confirmation and only then sends `overwrite: true`

### Requirement: Status and settings page
The Status/Settings page SHALL show `daemon.status` (version, mode, uptime, data
directory, warnings), connected clients, last changes with their attribution (for
example `mcp:Claude`), and conflicts from `diagnostics.conflicts` (vendor software,
Dynamic Lighting). It SHALL offer a "Start with Windows" toggle that adds or removes the
app's own `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value and touches no
other registry value.

#### Scenario: OpenRGB running
- **WHEN** OpenRGB is running
- **THEN** the page lists it as a conflict with the daemon's hint

#### Scenario: Autostart toggle
- **WHEN** the user turns "Start with Windows" on and later off
- **THEN** the Run value `Orlum` is created pointing at the app with `--tray`, and then removed

### Requirement: Tray icon
The app SHALL show a tray icon with a menu offering Open, the list of profiles (loading
one on click), Off all (`state.off` with selector `all`) and Exit. Closing the main
window SHALL hide it to the tray; Exit SHALL quit. A second launch SHALL activate the
running instance instead of starting another. Started with `--tray`, the app SHALL start
hidden.

#### Scenario: Close to tray
- **WHEN** the user closes the main window
- **THEN** the app keeps running in the tray and Open restores the window

#### Scenario: Quick profile switch
- **WHEN** the user clicks a profile in the tray menu
- **THEN** the app calls `profiles.load` for it

### Requirement: Profiles page offers ready-made profiles
The Profiles page SHALL show the current profile, the user's profiles and the ready-made profiles the user does not have
yet. Choosing a ready-made profile SHALL add it and switch to it. "Add all" SHALL add the rest and leave the lights as
they are. The ready-made part SHALL be absent when nothing is left to add or the service does not offer it.

#### Scenario: One click
- **WHEN** the user chooses Fireplace under "Ready-made profiles"
- **THEN** the lights show it, and Fireplace moves to "Your profiles" and is marked as the current one

#### Scenario: Add all
- **WHEN** the user presses "Add all"
- **THEN** every ready-made profile is among the user's, and the lights do not change

### Requirement: Moving pictures of profiles
A profile with the same look on every light SHALL be drawn as a picture that moves like the lights. Pictures SHALL stand
still when animation effects are off in Windows.

#### Scenario: Animation effects off
- **WHEN** animation effects are off in Windows and the user opens Profiles
- **THEN** every tile shows a still picture

### Requirement: Grouped effect list
The Effect list SHALL be divided under short headings. An effect with colours of its own SHALL start with those; any other
effect SHALL keep the colour the lights had.

#### Scenario: Fire after blue
- **WHEN** the lights are blue and the user picks Fire
- **THEN** the flames are red, orange and yellow

#### Scenario: Comet after blue
- **WHEN** the lights are blue and the user picks Comet
- **THEN** the comet is blue

### Requirement: Updates in Settings
Settings SHALL have an Updates section with the installed version, a button that looks for a newer one or installs it, a link to what is new, and a switch "Check automatically" (on by default). While it is on, the app SHALL look once a day. It SHALL NOT install a version without being asked, and SHALL use `orlum update` of its own installation, never an `orlum.exe` from the PATH.

#### Scenario: A newer version is found
- **WHEN** the daily check finds a newer version
- **THEN** Home shows that it is available, Settings offers "Update now", and nothing is downloaded

#### Scenario: Found while the window is hidden
- **WHEN** the daily check finds a newer version and the app is only in the tray
- **THEN** one notification says so, and no other one for the same version

#### Scenario: Test instance
- **WHEN** the app runs with `ORLUM_INSTANCE` set
- **THEN** it does not look for updates by itself

#### Scenario: Update now
- **WHEN** the person chooses "Update now" and agrees to the Windows prompt
- **THEN** the installer closes the app, installs the new version and opens the app again

#### Scenario: No connection
- **WHEN** GitHub cannot be reached
- **THEN** Settings says so and offers to try again, and no message appears elsewhere

### Requirement: Close for the installer
The app SHALL exit when Windows Installer asks it to close, also when "Keep running in the tray" is on, and SHALL register to be opened again the way it was: with its window, or only in the tray.

#### Scenario: Upgrade while the app is in the tray
- **WHEN** an upgrade replaces the app while it runs in the tray
- **THEN** the app exits, its files are replaced without a restart of the PC, and it runs in the tray again
