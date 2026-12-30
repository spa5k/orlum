# Spec Delta

## Purpose

A native macOS app that lets a user see and control Orlum without a terminal, with the layout of macOS System Settings.

## ADDED Requirements

### Requirement: Socket client
The app SHALL talk to the daemon over the Unix domain socket `~/Library/Application Support/Orlum/orlum.sock`, or
`orlum-<instance>.sock` when `ORLUM_INSTANCE` is set, using u32 little-endian length-prefixed UTF-8 JSON-RPC 2.0 frames of
at most 1 MiB. Its first call SHALL be `daemon.hello {protocol: 1, client: {name: "Orlum UI", kind: "ui"}}`, followed by
`events.subscribe`. It SHALL ignore unknown fields and unknown notifications.

#### Scenario: Connect and list
- **WHEN** the app starts while the daemon is running
- **THEN** it sends `daemon.hello` first, subscribes to events, and shows the devices from `devices.list`

#### Scenario: Test instance
- **WHEN** `ORLUM_INSTANCE=dev` is set and `orlumd run --virtual --instance dev` is running
- **THEN** the app connects to `orlum-dev.sock` and shows the virtual devices

#### Scenario: Unknown notification
- **WHEN** the daemon sends a notification the app does not know
- **THEN** the app ignores it and stays connected

### Requirement: Server trust check
Before sending any data the app SHALL check that the socket's server runs as the app's own user or as root. Otherwise it
SHALL close the socket without sending anything and report `permission_denied` with reason `untrusted_server`.

#### Scenario: Daemon of the same user
- **WHEN** the socket is served by `orlumd` started by the same user
- **THEN** the check passes and the app connects

### Requirement: Daemon not running
When the daemon is unavailable the app SHALL say so in the detail area, offer "Turn On Orlum", which installs or starts
the launchd agent with the bundled `orlumd` without asking for a password, retry by itself with backoff, and reload its
data when the connection returns. Sidebar rows that need the daemon SHALL be disabled meanwhile.

#### Scenario: First launch
- **WHEN** the app starts and no daemon is installed
- **THEN** it shows "Orlum is turned off" with the "Turn On Orlum" button, and after the user clicks it the devices appear

#### Scenario: Daemon restarts
- **WHEN** the daemon stops and starts again while the app is open
- **THEN** the app reconnects without user action and shows current devices again

### Requirement: System Settings layout
The window SHALL be a split view: a sidebar with a search field on top and rows with a coloured rounded icon, and a detail
area made of grouped forms with the label on the left and the control on the right. A row that opens another page SHALL
show a chevron, and the toolbar SHALL offer back and forward. The app SHALL use system colours, the user's accent colour
and SF Symbols, and follow light, dark and increased-contrast appearance without a restart.

#### Scenario: Appearance switch
- **WHEN** macOS switches between light and dark appearance
- **THEN** the app follows at once

#### Scenario: Search
- **WHEN** the user types "bright" in the sidebar search field
- **THEN** the sidebar lists the pages that have a brightness setting, and choosing one opens that page

#### Scenario: Small window
- **WHEN** the window is at its minimum size
- **THEN** no control is cut off and every page scrolls

### Requirement: Sidebar
The sidebar SHALL hold Overview; one row per device from `devices.list` under "Devices", with the device's name and an
icon for its kind; Lighting and Profiles; and General, Service & Diagnostics and About. Device rows SHALL be added,
removed and renamed as `device.*` notifications arrive. Lighting SHALL be present only while a device with lights is known.

#### Scenario: Device plugged in
- **WHEN** the daemon sends `device.added`
- **THEN** a row for the device appears in the sidebar without a manual refresh

#### Scenario: Open device removed
- **WHEN** the device whose page is open is removed
- **THEN** the app shows Overview

### Requirement: Overview page
Overview SHALL show how many devices are connected and whether any needs attention, the active profile with a picker
that loads another one, one switch that turns every light off (`state.off` with selector `all`) and back on, and one
brightness slider for every light.

#### Scenario: Turn everything off and on
- **WHEN** the user turns the switch off and later on
- **THEN** every light goes dark, and then shows what it showed before

### Requirement: Device page
A device page SHALL show a header with the device's name, kind, connection state and hint; a lighting editor; the device's
properties grouped by their `group`; and "About This Device" with the id, vendor, driver, firmware version and light
counts. A device without lights SHALL have no lighting editor. Per-device failures from a mutation result SHALL be shown
on the page, and the page SHALL stay usable.

#### Scenario: Mouse
- **WHEN** the user opens a mouse that reports `pointer.dpi` and `battery.level`
- **THEN** the page shows a pointer speed control that calls `properties.set`, and the battery level

#### Scenario: Read-only reading
- **WHEN** a property has access `read`
- **THEN** it is shown as a value, not as a control, and is updated by `property.changed`

#### Scenario: Device needs attention
- **WHEN** a device has status `access_denied`
- **THEN** the header shows the daemon's hint

### Requirement: Lighting editor
The lighting editor SHALL be one control used on device pages and on the Lighting page. It SHALL offer Off, a colour, an
effect from `effects.list` with its settings built from the effect's `ParamSpec` list (bool, number with range and step,
color, color_list, enum), and the device's hardware modes; and a brightness slider. On a device page it SHALL also let the
user choose one zone and give it a colour with selector `zone:<device-id>/<zone-name>`.

#### Scenario: Effect settings
- **WHEN** the user picks `rainbow-wave` and moves the speed slider
- **THEN** the app calls `state.set_effect` with the effect id and the edited params

#### Scenario: Zone colour
- **WHEN** the user chooses the zone "Logo" of a mouse and a colour
- **THEN** the app calls `state.set_color` with selector `zone:<device-id>/Logo`

### Requirement: Choices apply at once
A choice in the lighting editor or in a property control SHALL apply at once, without an Apply button. Dragging a colour or
a slider SHALL send calls at a bounded rate, and the last value SHALL always be sent.

#### Scenario: Dragging the colour
- **WHEN** the user drags in the colour picker
- **THEN** `state.set_color` calls are sent at a bounded rate and the final colour is always sent

### Requirement: Lighting editor follows the daemon
The lighting editor SHALL show what the daemon reports and update on `state.changed`.

#### Scenario: Changed elsewhere
- **WHEN** another client changes the device's colour
- **THEN** the editor shows the new colour without a manual refresh

### Requirement: Lighting page
The Lighting page SHALL apply the lighting editor to every light at once (selector `all`), or to one kind of device.

#### Scenario: All keyboards
- **WHEN** the user chooses "Keyboards" and a colour
- **THEN** the app calls `state.set_color` with selector `kind:keyboard`

### Requirement: Profiles page
The Profiles page SHALL list the saved profiles with their display names and a preview of their colours, mark the
`active_profile`, load one with `profiles.load`, save the current lights with `profiles.save` (asking before it sends
`overwrite: true`), rename one with `profiles.set_meta`, delete one with `profiles.delete` after confirmation, and offer
the ready-made profiles from `profiles.ready_made`, added with `profiles.add`.

#### Scenario: Save over an existing profile
- **WHEN** the user saves under an existing name
- **THEN** the app asks for confirmation and only then sends `overwrite: true`

#### Scenario: Add a ready-made profile
- **WHEN** the user adds "Fireplace" from the ready-made profiles
- **THEN** it appears in the list, and the lights do not change until it is loaded

### Requirement: General, Service & Diagnostics, About
General SHALL offer "Open at login" (`SMAppService.mainApp`) and "Show in menu bar". Service & Diagnostics SHALL show
`daemon.status` (version, uptime, data folder with "Show in Finder", warnings), the connected clients, the last changes
with their attribution, the conflicts from `diagnostics.conflicts`, a Rescan action (`devices.rescan`), and Turn Off
Orlum, which stops the agent. About SHALL show the app and daemon versions and the licence.

#### Scenario: Warning from the daemon
- **WHEN** `daemon.status` carries a warning
- **THEN** Service & Diagnostics shows its message and hint

### Requirement: Menu bar item
While "Show in menu bar" is on, the app SHALL show a menu bar item with the profiles (loading one on click), a switch for
every light, Open Orlum and Quit. Closing the main window SHALL keep the app and the menu bar item running.

#### Scenario: Load a profile from the menu bar
- **WHEN** the user picks a profile in the menu bar item
- **THEN** the app calls `profiles.load`, and the item marks that profile as active

### Requirement: Accessibility
Every control SHALL have a VoiceOver label, the whole app SHALL be usable with the keyboard, and state SHALL never be
shown by colour alone.

#### Scenario: VoiceOver on a colour well
- **WHEN** VoiceOver focuses the colour control of a device
- **THEN** it reads the device's name and what the control changes
